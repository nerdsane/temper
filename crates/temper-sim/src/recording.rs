//! What the program did, in the protocol's words: each thing the store did, the executor reported and
//! the production nodes said on a step of the run becomes the protocol step it is. This is the only
//! place that reads the runtime for the trace check (C-11). It reads, and it changes nothing.
//!
//! What the store did is read from the store, not from what any node says of it: a landed write is an
//! object in the bucket that was not there before. What a caller hears is read from the router, which
//! is where it hears it: `Output::Respond` and `Output::Finish`, not only Execution's `Reply`.
use crate::protocol::{Down, EpochRecord, Heard, Hold, Holder, LetGo, Load, ProtocolStep, ReadId, Says, Sent};
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::exec::SimActor;
use temperd_dst::replay::{FileKey, parse_file_key, read_rows_apart, rebuild_commit, rebuild_image};
use temperd_dst::{Cluster, Harm, IoId, Notice, Row, Step};
use temperd_execution::engine::{Done, Output as EngineOutput, Work};
use temperd_execution::{Outcome, Outgoing};
use temperd_messaging::SendError;
use temperd_messaging::router::Output;
use temperd_messaging::wire::answer::Kind;
use temperd_ownership::store::Operation;
use temperd_ownership::{Activation, Effect, Owner, Process, RequestId};

/// What it takes to name a step across the run: the nodes that were up, and what each run has said.
#[derive(Debug, Default)]
pub struct Recording {
    nodes_up: BTreeSet<u64>,
    /// The hold each run belongs to, by node and work.
    runs: BTreeMap<(u64, u64), Hold>,
    /// What each run returned to send, by node and work, until it commits.
    returned: BTreeMap<(u64, u64), Vec<Sent>>,
    /// Nodes whose disk a fault has changed where it lay, by the harness's record of what landed, until each is
    /// lost with its disk. No commit did that, so what such a database shows says nothing about S-COMMIT-01. A step
    /// that meant to damage a disk and changed nothing leaves the node judged as every other.
    damaged: BTreeSet<u64>,
    /// The streams a wake's frame came in on, which no node has answered yet. That answer says the wake
    /// got here, comes from no run, and its sender tells no caller of it, so it is nobody's reply.
    wakes_read: BTreeSet<u64>,
    /// Each area's files, by actor prefix and epoch, each as it landed, read from the bucket then. Pruning deletes an
    /// old epoch's files (t-v2-old-epoch-pruning), and a replaced holder's file may land in that area after, so what
    /// the bucket holds now says nothing of that file's pages, nor of whether a put landed it: the files that landed
    /// before it in its area do. This is how temperd's audit, which judges every delete, reads what landed.
    areas: BTreeMap<(String, u64), BTreeMap<u64, Vec<u8>>>,
}

/// What shows only before a step runs: what is on its way, and the store as it stood.
#[derive(Debug, Default)]
pub struct Before {
    store: Option<AtTheStore>,
    report: Option<Report>,
    /// A commit about to run: its hold, and what the database shows with the run still open.
    commit: Option<(Hold, u64)>,
    /// The stream a wake's frame gets, if this step reads one.
    wake_stream: Option<u64>,
    /// How many faults the harness had seen land before this step.
    landed: usize,
}

/// A bucket request this step applies.
#[derive(Debug)]
enum AtTheStore {
    ReadsEpochRecord { request: RequestId, actor: String },
    WritesEpochRecord { actor: String, was: Option<Owner> },
    PutsFile { request: RequestId, key: String },
}

/// What a work reports in this step.
#[derive(Debug)]
enum Report {
    Returned(Vec<Sent>),
    /// Its transaction ended, at this commit.
    Ended(u64),
}

const fn holder(process: Process) -> Holder {
    Holder {
        node: process.node,
        boot: process.boot,
    }
}
fn hold(activation: &Activation) -> Hold {
    Hold {
        holder: holder(activation.holder),
        actor: activation.actor.clone(),
        epoch: activation.epoch,
    }
}
pub(crate) const fn read_id(request: RequestId) -> ReadId {
    ReadId {
        reader: holder(request.process),
        sequence: request.sequence,
    }
}
/// Whether this is the record of this very hold: its holder, under its epoch.
pub(crate) fn is_own_record(record: EpochRecord, activation: &Activation) -> bool {
    record.owner == Some(holder(activation.holder)) && record.epoch == activation.epoch
}
/// The actor a key's `actors/<segment>` names, as the simulator's cluster reads it back.
fn actor_named<A: SimActor>(prefix: &str, written: Option<&[u8]>, cluster: &Cluster<A>) -> Option<String> {
    cluster.actor_in_key(prefix, written)
}
fn sent(message: &Outgoing) -> Sent {
    Sent {
        to: message.to.clone(),
        id: message.id,
    }
}
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
fn says_reply(reply: &[u8]) -> Says {
    Says {
        error: false,
        digest: digest(reply),
    }
}
fn says_error(error: &str) -> Says {
    Says {
        error: true,
        digest: digest(error.as_bytes()),
    }
}
fn says_outcome(outcome: &Outcome) -> Option<Says> {
    match outcome {
        Outcome::Ok(reply) => Some(says_reply(reply)),
        Outcome::HandlerError(error) => Some(says_error(error)),
        // A typed unknown says nothing took effect for certain, so it needs no check to leave.
        Outcome::Unknown(_) => None,
    }
}
fn says_result(result: &Result<Vec<u8>, SendError>) -> Option<Says> {
    match result {
        Ok(reply) => Some(says_reply(reply)),
        Err(SendError::Handler(error)) => Some(says_error(error)),
        // These say it never ran, or that nobody knows.
        Err(SendError::NeverRan(_) | SendError::Unknown(_)) => None,
    }
}

/// What this step is about to do, read before it runs.
pub fn before_step<A: SimActor>(step: &Step, cluster: &Cluster<A>) -> Before {
    let mut before = Before {
        landed: cluster.landed.len(),
        ..Before::default()
    };
    match step {
        Step::Apply(id) => {
            let op = cluster.operations().find_map(|(on, op, _)| (on == *id).then_some(op));
            before.store = op.and_then(|op| at_the_store(*id, op, cluster));
        }
        Step::Report(node, work) => {
            before.report = cluster.report_on_its_way(*node, *work).and_then(|done| match done {
                Done::Returned { sends, .. } => Some(Report::Returned(sends.iter().map(sent).collect())),
                Done::Committed { seq, .. } | Done::RolledBack { seq, .. } => Some(Report::Ended(*seq)),
                _ => None,
            });
        }
        // A commit under a torn read is still a commit: a commit writes, and only reads fail.
        Step::Work(node, work) | Step::TearDiskWork(node, work) => {
            before.commit = cluster.commit_on_its_way(*node, *work).and_then(|activation| {
                let rows = cluster.rows_digest(*node, &activation.actor)?;
                Some((hold(activation), rows))
            });
        }
        Step::NetCarry(frame) | Step::NetPass(frame) => {
            let is_wake = cluster
                .net
                .frames
                .get(frame)
                .is_some_and(|frame| frame.wake_entry().is_some());
            before.wake_stream = is_wake.then(|| cluster.net.next_stream_id());
        }
        _ => {}
    }
    before
}

fn at_the_store<A: SimActor>(id: IoId, op: &Operation, cluster: &Cluster<A>) -> Option<AtTheStore> {
    match (id, op) {
        (IoId::Core(request), Operation::Get { key }) => {
            let actor = actor_named(key.strip_suffix("/owner.json")?, None, cluster)?;
            Some(AtTheStore::ReadsEpochRecord { request, actor })
        }
        (IoId::Core(_), Operation::Put { key, bytes, .. }) => {
            let actor = actor_named(key.strip_suffix("/owner.json")?, Some(bytes.as_slice()), cluster)?;
            let was = cluster.owner_of(&actor);
            Some(AtTheStore::WritesEpochRecord { actor, was })
        }
        (IoId::Storage(request), Operation::Put { key, .. }) => Some(AtTheStore::PutsFile {
            request,
            key: key.clone(),
        }),
        _ => None,
    }
}

impl Recording {
    /// Whether a put of the file at `key` landed it, and if so the commit its area's own pages say they hold, with it
    /// kept beside the files that landed before it. Only its first landing does: a retry that lands it again is the
    /// same file, whether it found it there or pruning had deleted it since.
    fn landed<A: SimActor>(&mut self, cluster: &Cluster<A>, key: &str, file: &FileKey) -> Option<Option<u64>> {
        let (_, bytes) = cluster.stored_objects(key).find(|(at, _)| *at == key)?;
        let area = self.areas.entry((file.actor_prefix.clone(), file.epoch)).or_default();
        if area.contains_key(&file.txid) {
            return None;
        }
        area.insert(file.txid, bytes.to_vec());
        Some(rebuild_commit(area).ok().flatten().map(|(_, commit)| commit))
    }
}

/// A tool that starts an actor from an image writes straight to the bucket, as the holder of the first
/// epoch would: it claims it, stores a snapshot as the area's first file, and leaves a record that names
/// nobody, so the next claim takes the next epoch and restores from that file. It is no node.
fn outside_did<A: SimActor>(
    operations: &[Operation],
    cluster: &Cluster<A>,
    recording: &mut Recording,
    steps: &mut Vec<ProtocolStep>,
) {
    let keys = || operations.iter().map(Operation::key);
    let Some(actor) = keys().find_map(|key| actor_named(key.strip_suffix("/owner.json")?, None, cluster)) else {
        return;
    };
    let Some(record) = cluster.owner_of(&actor).as_ref().map(found_of) else {
        return;
    };
    const TOOL: Holder = Holder { node: 0, boot: 0 };
    let hold = Hold {
        holder: TOOL,
        actor: actor.clone(),
        epoch: record.epoch,
    };
    steps.push(ProtocolStep::EpochWritten {
        actor: actor.clone(),
        record: EpochRecord {
            owner: Some(TOOL),
            ..record
        },
    });
    steps.push(ProtocolStep::Acquire { hold: hold.clone() });
    steps.push(ProtocolStep::Recover {
        hold: hold.clone(),
        load: Load::New,
    });
    for (key, file) in keys().filter_map(|key| Some((key, parse_file_key(key)?))) {
        let commit = recording.landed(cluster, key, &file).flatten();
        steps.push(ProtocolStep::StageFile {
            hold: hold.clone(),
            file: file.txid,
            snapshot: file.snapshot,
            commit: commit.unwrap_or_default(),
        });
        steps.push(ProtocolStep::StoreReceive {
            hold: hold.clone(),
            file: file.txid,
            snapshot: file.snapshot,
            commit,
        });
    }
    steps.push(ProtocolStep::EpochWritten {
        actor: actor.clone(),
        record,
    });
    steps.push(ProtocolStep::Unload {
        node: TOOL.node,
        actor,
        how: LetGo::HandedOff,
    });
}

/// What a stored bucket holds before any node boots, for each actor with a record: its record, how many
/// files each of its epochs' areas holds, and the rows its newest area's files rebuild to. The recording starts
/// from these files, as landed before the run.
pub fn preloaded<A: SimActor>(cluster: &Cluster<A>, recording: &mut Recording) -> Vec<(ProtocolStep, Vec<Row>)> {
    let mut areas: BTreeMap<String, BTreeMap<u64, BTreeMap<u64, Vec<u8>>>> = BTreeMap::new();
    for (key, bytes) in cluster.stored_objects("") {
        if let Some(file) = parse_file_key(key) {
            let landed = recording.areas.entry((file.actor_prefix.clone(), file.epoch));
            landed.or_default().insert(file.txid, bytes.to_vec());
            let area = areas
                .entry(file.actor_prefix)
                .or_default()
                .entry(file.epoch)
                .or_default();
            area.insert(file.txid, bytes.to_vec());
        }
    }
    let owners = cluster
        .stored_objects("")
        .filter_map(|(key, _)| key.strip_suffix("/owner.json"));
    let prefixes: Vec<String> = owners.map(str::to_owned).collect();
    prefixes
        .into_iter()
        .filter_map(|prefix| {
            let actor = actor_named(&prefix, None, cluster)?;
            let record = found_of(cluster.owner_of(&actor).as_ref()?);
            let held = areas.remove(&prefix).unwrap_or_default();
            let newest = held.values().rfind(|files| files.contains_key(&1));
            let image = newest.and_then(|files| rebuild_image(files).ok().flatten());
            let rows = image.and_then(|image| read_rows_apart(image).ok()).unwrap_or_default();
            let areas = held.iter().map(|(epoch, files)| (*epoch, files.len() as u64)).collect();
            Some((ProtocolStep::Preloaded { actor, record, areas }, rows))
        })
        .collect()
}

const fn found_of(owner: &Owner) -> EpochRecord {
    EpochRecord {
        owner: match owner.holder {
            Some(process) => Some(holder(process)),
            None => None,
        },
        epoch: owner.epoch,
    }
}

impl Recording {
    fn rows_of<A: SimActor>(&self, node: u64, actor: &str, cluster: &Cluster<A>) -> Option<u64> {
        // On a node whose disk a fault changed, a read held to what the node's process wrote, which shows nothing
        // where it met anything else (`Cluster::rows_digest_held`), so a database that reads as written is judged.
        if self.damaged.contains(&node) {
            cluster.rows_digest_held(node, actor)
        } else {
            cluster.rows_digest(node, actor)
        }
    }
    /// The protocol steps of one step of the run: what the store did, then what the executor's report
    /// ended, then what the nodes said, in order. A node that dies does so after whatever it said on
    /// the way. A node that is no longer up has died, by whichever step took it.
    pub fn steps_of<A: SimActor>(
        &mut self,
        taken: &Step,
        before: Before,
        said: &[(u64, Output)],
        nodes_up: BTreeSet<u64>,
        cluster: &Cluster<A>,
    ) -> Vec<ProtocolStep> {
        let mut steps = vec![ProtocolStep::Transition];
        if let Some(store) = before.store {
            self.store_did(store, cluster, &mut steps);
        }
        if let Step::Outside(operations) = taken {
            outside_did(operations, cluster, self, &mut steps);
        }
        let landed = cluster.landed.get(before.landed..).unwrap_or_default();
        for record in landed.iter().filter(|record| record.harm == Harm::DiskCorrupted) {
            self.damaged.insert(record.node);
        }
        if let Step::LoseNode(node) = taken {
            self.damaged.remove(node);
        }
        // Only a step that read the frame gave it this stream.
        if let Some(stream) = before
            .wake_stream
            .filter(|stream| cluster.net.next_stream_id() > *stream)
        {
            self.wakes_read.insert(stream);
        }
        let ended = self.report(taken, before.report, said, &mut steps);
        if let (Some((hold, in_run)), Step::Work(node, work) | Step::TearDiskWork(node, work)) = (before.commit, taken)
            && cluster.commit_went_through(*node, *work)
            && let Some(after) = cluster.rows_digest(*node, &hold.actor)
        {
            steps.push(ProtocolStep::Commit { hold, in_run, after });
        }
        for (node, output) in said {
            match output {
                Output::Engine(output) => self.note(*node, output, ended.as_ref(), cluster, &mut steps),
                Output::Respond { stream, .. } if self.wakes_read.remove(stream) => {}
                Output::Respond { stream, answer } => {
                    let says = match &answer.kind {
                        Some(Kind::Ok(reply)) => Some(says_reply(reply)),
                        Some(Kind::HandlerError(error)) => Some(says_error(error)),
                        _ => None,
                    };
                    steps.extend(says.map(|says| ProtocolStep::WireAnswer {
                        node: *node,
                        stream: *stream,
                        says,
                    }));
                }
                Output::Finish { result, .. } | Output::DeliveryEnded { result, .. } => {
                    let from = match taken {
                        Step::NetAnswer(stream) => Heard::Wire(*stream),
                        _ => Heard::Here,
                    };
                    steps.extend(says_result(result).map(|says| ProtocolStep::CallerHears {
                        node: *node,
                        says,
                        from,
                    }));
                }
                _ => {}
            }
        }
        let gone: Vec<u64> = self.nodes_up.difference(&nodes_up).copied().collect();
        for node in gone {
            self.forget(node);
            steps.push(ProtocolStep::Crash { node, how: Down::Died });
        }
        self.nodes_up = nodes_up;
        steps
    }

    fn forget(&mut self, node: u64) {
        self.runs.retain(|(on, _), _| *on != node);
        self.returned.retain(|(on, _), _| *on != node);
    }

    fn store_did<A: SimActor>(&mut self, store: AtTheStore, cluster: &Cluster<A>, steps: &mut Vec<ProtocolStep>) {
        match store {
            AtTheStore::ReadsEpochRecord { request, actor } => {
                let found = cluster.owner_of(&actor).as_ref().map(found_of);
                steps.push(ProtocolStep::ReadEpochRecord {
                    read: read_id(request),
                    actor,
                    found,
                });
            }
            AtTheStore::WritesEpochRecord { actor, was } => {
                let now = cluster.owner_of(&actor);
                if let (true, Some(record)) = (now != was, now.as_ref().map(found_of)) {
                    steps.push(ProtocolStep::EpochWritten { actor, record });
                }
            }
            AtTheStore::PutsFile { request, key } => {
                let file = parse_file_key(&key);
                let actor = file
                    .as_ref()
                    .and_then(|file| actor_named(&file.actor_prefix, None, cluster));
                if let (Some(file), Some(actor)) = (file, actor)
                    && let Some(commit) = self.landed(cluster, &key, &file)
                {
                    steps.push(ProtocolStep::StoreReceive {
                        hold: Hold {
                            holder: holder(request.process),
                            actor,
                            epoch: file.epoch,
                        },
                        file: file.txid,
                        snapshot: file.snapshot,
                        commit,
                    });
                }
            }
        }
    }

    /// What the executor reported in this step. A run's transaction that ended with nothing left
    /// waiting ended the run. Returns the commit it ended at, and what it sends, for its `Held`.
    fn report(
        &mut self,
        taken: &Step,
        report: Option<Report>,
        said: &[(u64, Output)],
        steps: &mut Vec<ProtocolStep>,
    ) -> Option<(u64, Vec<Sent>)> {
        let Step::Report(node, work) = taken else {
            return None;
        };
        let key = (*node, *work);
        match report? {
            Report::Returned(sends) => {
                self.returned.insert(key, sends);
                None
            }
            Report::Ended(commit) => {
                let sends = self.returned.remove(&key).unwrap_or_default();
                let run = self.runs.remove(&key)?;
                let held = said
                    .iter()
                    .any(|(_, output)| matches!(output, Output::Engine(EngineOutput::Held { .. })));
                if !held {
                    steps.push(ProtocolStep::RunEnds { hold: run });
                }
                Some((commit, sends))
            }
        }
    }

    fn note<A: SimActor>(
        &mut self,
        node: u64,
        output: &EngineOutput,
        ended: Option<&(u64, Vec<Sent>)>,
        cluster: &Cluster<A>,
        steps: &mut Vec<ProtocolStep>,
    ) {
        let step = match output {
            EngineOutput::Owner(Effect::Restore(activation)) => ProtocolStep::Acquire { hold: hold(activation) },
            EngineOutput::Notice(Notice::Installed {
                activation,
                reused,
                plan,
            }) => {
                let load = match (reused, plan) {
                    (true, _) => Load::Reused,
                    (false, None) => Load::New,
                    (false, Some(plan)) => Load::Restored {
                        from: plan.epoch,
                        through: plan.objects.last().map_or(0, |name| name.txid),
                    },
                };
                ProtocolStep::Recover {
                    hold: hold(activation),
                    load,
                }
            }
            EngineOutput::Notice(Notice::Built { activation, name, seq }) => ProtocolStep::StageFile {
                hold: hold(activation),
                file: name.txid,
                snapshot: name.snapshot,
                commit: *seq,
            },
            EngineOutput::Work(Work::Start {
                work,
                activation,
                message,
            }) => {
                self.runs.insert((node, *work), hold(activation));
                ProtocolStep::Request {
                    hold: hold(activation),
                    message: message.id,
                    rows: self.rows_of(node, &activation.actor, cluster),
                }
            }
            EngineOutput::Work(Work::StartTimer {
                work,
                activation,
                now_ms,
            }) => {
                self.runs.insert((node, *work), hold(activation));
                steps.push(ProtocolStep::StartFire {
                    hold: hold(activation),
                    rows: self.rows_of(node, &activation.actor, cluster),
                });
                // Which timer it is shows in its own transaction, which has just begun.
                let Some(firing) = cluster.firing_of(node, *work) else {
                    return;
                };
                let rows = cluster.timers_now(node, &activation.actor).unwrap_or_default();
                let row = rows
                    .iter()
                    .find(|row| row.name == firing.name && row.generation == firing.generation);
                ProtocolStep::Fires {
                    hold: hold(activation),
                    timer: firing.name.clone(),
                    deadline: row.map(|row| row.deadline_ms),
                    now: *now_ms,
                }
            }
            // A library run has no author code: it spends a timer's retry or tidies a timer's entry.
            EngineOutput::Work(Work::StartLibrary { work, activation, .. }) => {
                self.runs.insert((node, *work), hold(activation));
                ProtocolStep::StartFire {
                    hold: hold(activation),
                    rows: self.rows_of(node, &activation.actor, cluster),
                }
            }
            EngineOutput::Held {
                activation,
                ticket,
                message,
                ..
            } => {
                let (commit, sends) = ended.cloned().unwrap_or_default();
                ProtocolStep::Stage {
                    hold: hold(activation),
                    ticket: *ticket,
                    message: *message,
                    commit,
                    database: cluster.commit_now(node, &activation.actor),
                    sends,
                }
            }
            EngineOutput::Notice(Notice::Bound {
                activation,
                reply,
                txid,
            }) => ProtocolStep::Bind {
                hold: hold(activation),
                ticket: *reply,
                file: *txid,
            },
            EngineOutput::Notice(Notice::Durable { activation, txid, .. }) => ProtocolStep::Durable {
                hold: hold(activation),
                file: *txid,
            },
            EngineOutput::Owner(Effect::Release {
                check,
                activation,
                replies,
            }) => ProtocolStep::Recheck {
                hold: hold(activation),
                read: read_id(*check),
                tickets: replies.clone(),
            },
            EngineOutput::Reply { message, outcome } => {
                let Some(says) = says_outcome(outcome) else {
                    return;
                };
                ProtocolStep::Answer {
                    node,
                    message: *message,
                    says,
                }
            }
            EngineOutput::Deliver { from, message } => ProtocolStep::SendLeaves {
                node,
                actor: from.clone(),
                sent: sent(message),
            },
            EngineOutput::Owner(Effect::Unload { actor, .. }) => ProtocolStep::Unload {
                node,
                actor: actor.clone(),
                how: LetGo::Lost,
            },
            EngineOutput::Owner(Effect::Evicted(activation)) => ProtocolStep::Unload {
                node,
                actor: activation.actor.clone(),
                how: LetGo::Evicted,
            },
            EngineOutput::Owner(Effect::HandedOff(activation)) => ProtocolStep::Unload {
                node,
                actor: activation.actor.clone(),
                how: LetGo::HandedOff,
            },
            // A process that stopped holds nothing and answers nothing, as after a crash.
            EngineOutput::Owner(Effect::Stopped(_)) => {
                self.forget(node);
                ProtocolStep::Crash {
                    node,
                    how: Down::Stopped,
                }
            }
            _ => return,
        };
        steps.push(step);
    }
}
