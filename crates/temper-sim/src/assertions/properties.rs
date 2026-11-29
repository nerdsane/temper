//! Every kernel property that whole-system DST checks, each written once.
//!
//! A property is a judge: a pure function of what the system under test has shown so far and what
//! it shows now, in plain values, so that it reads the same under either backend. It says nothing
//! of a sighting it has no view on. To add one, write its function and put it on [`PROPERTIES`].

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// One thing the system under test shows, in plain values no rig owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sighting<'a> {
    /// A node did work for an actor as its holder under this epoch.
    Holder { node: u64, actor: &'a str, epoch: u64 },
    /// The actor's owner record names this epoch. A rig shows this before the work of a holder.
    OwnerRecord { actor: &'a str, epoch: u64 },
    /// What a node's database holds for an actor as committed, read as a commit goes in or a restore ends.
    /// A write and its pair are made in one commit. A write that is one row whole has itself for its pair,
    /// so what a rig shows of it here is the same in both. A rig that makes no pairs shows them empty.
    Stored {
        node: u64,
        actor: &'a str,
        writes: &'a [&'a str],
        pairs: &'a [&'a str],
    },
    /// Before any node booted, this actor's stored database held these writes: a run before this one's
    /// commits made them, so a restore may give them back.
    Preloaded { actor: &'a str, writes: &'a [&'a str] },
    /// A caller sent this request. A rig shows this before any handler starts on it.
    Called { actor: &'a str, request: &'a [u8] },
    /// A run's transaction is about to commit on a node. The actor's database will then hold `writes`, of
    /// which this run made `made`, and `sends` goes out with them. `request` is what started the run, if a
    /// message did. If the commit then fails, a rig shows `RolledBack`. `kept_from` is the write this commit
    /// keeps its actor's log from, if it keeps one: an index's commit names its latest checkpoint, and a record actor's
    /// commit that stored its checkpoint keeps from itself (t-v2-actor-db-cap). Its log may take out its writes before
    /// it, the ones under the same name up to its last `/` that sort before it, which it holds whole (S-LOG-10).
    Committing {
        node: u64,
        actor: &'a str,
        request: Option<&'a [u8]>,
        writes: &'a [&'a str],
        made: &'a [&'a str],
        sends: &'a [(&'a str, &'a [u8])],
        kept_from: Option<&'a str>,
    },
    /// A run ended on a holder. If the owner record had already moved past that holder, it was `replaced`.
    RunEnded {
        node: u64,
        actor: &'a str,
        epoch: u64,
        request: Option<&'a [u8]>,
        replaced: bool,
    },
    /// A holder's ownership check let the outcomes of these requests go. `found_own` says whether the read
    /// the check rests on found this holder still the owner.
    Released {
        node: u64,
        actor: &'a str,
        epoch: u64,
        requests: &'a [&'a [u8]],
        found_own: bool,
    },
    /// A restore gave a holder on this node, under this epoch, these writes.
    Restored {
        node: u64,
        actor: &'a str,
        epoch: u64,
        writes: &'a [&'a str],
    },
    /// A caller got a reply to this request.
    Replied { actor: &'a str, request: &'a [u8] },
    /// A run of this timer began on a node. `set` is false if a failed run left this setting of it behind
    /// its rollback. A rig finds that apart from the row it fires, since a firing always has its row.
    TimerRun {
        node: u64,
        actor: &'a str,
        timer: &'a str,
        set: bool,
    },
    /// A handler started on this request or message.
    Arrived { actor: &'a str, message: &'a [u8] },
    /// A failed run's transaction rolled back, and these keys show that did not when it began.
    RolledBack {
        node: u64,
        actor: &'a str,
        left: &'a [&'a str],
    },
}

/// What one property made of one sighting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Held,
    Broken(String),
}

/// A property's outcome, as a backend hears it. Only this file can make one, so a backend can only
/// pass on what a property on the list really said.
#[derive(Debug)]
pub struct Judged {
    property: &'static str,
    outcome: Outcome,
}

impl Judged {
    #[must_use]
    pub const fn property(&self) -> &'static str {
        self.property
    }
    #[must_use]
    pub const fn outcome(&self) -> &Outcome {
        &self.outcome
    }
}

/// What each of a request's runs that wait behind a check left, oldest run first.
type RunsWaiting = VecDeque<Left>;

/// What a run that ended left for a check to let go: its own writes, and the checkpoint its commit named.
#[derive(Debug, Default)]
struct Left {
    writes: BTreeSet<String>,
    kept_from: Option<String>,
}

/// What the system under test has shown so far.
#[derive(Debug, Default)]
pub(super) struct Shown {
    /// The first node seen working for each actor under each epoch.
    holders: BTreeMap<String, BTreeMap<u64, u64>>,
    /// The latest epoch each actor's owner record has named.
    owner_epochs: BTreeMap<String, u64>,
    /// The run whose transaction is going in, by node and actor: there is one at a time, and it may yet fail.
    running: BTreeMap<(u64, String), Run>,
    /// What every commit for each request made, by actor and request. A repeat of a run whose commit went
    /// in makes nothing new, and what its caller hears still rests on what the first one made.
    made_for: BTreeMap<(String, Vec<u8>), BTreeSet<String>>,
    /// The writes each of a request's runs left on a holder, oldest run first, by node, actor, epoch and
    /// request, until a check lets that run's outcome go. A holder's checks let outcomes go in the order its
    /// runs ended, and a repeat can run while the run before it waits.
    ended: BTreeMap<(u64, String, u64, Vec<u8>), RunsWaiting>,
    /// What a check that found its holder the owner let go, by actor and request: each write, and the
    /// first epoch it was let go under. A reply names only its request, so that is all it can be owed.
    let_go: BTreeMap<(String, Vec<u8>), BTreeMap<String, u64>>,
    /// The checkpoint a check let go with each request's writes, the latest, by actor and request.
    let_go_kept: BTreeMap<(String, Vec<u8>), String>,
    /// Each write a caller has had a reply for, by actor, and the first epoch it was let go under.
    answered: BTreeMap<String, BTreeMap<String, u64>>,
    /// The latest checkpoint an answered commit of each actor named: its log's writes before it are owed no more.
    answered_kept: BTreeMap<String, String>,
    /// What each commit that went in kept its actor's log from, by actor and each write the commit made: a restore that
    /// holds one of those writes holds that commit's transaction, which took out the log's writes before it, so it owes
    /// none of them, answered or not. Added for t-v2-actor-db-cap: a record actor's checkpoint commit may be a timer's
    /// fire or other run no caller hears, whose checkpoint `answered_kept` never learns. A checkpoint's own write, the
    /// commit it keeps from, is named here as its commit goes in, before its run's end is heard: a crash or takeover
    /// can cut that end off while the commit stands (t-v2-actor-db-cap, index head 6557f59356's
    /// a_word_is_found_in_any_text_field seed 1).
    kept_by: BTreeMap<String, BTreeMap<String, String>>,
    /// Every write a commit has held, by actor.
    made: BTreeMap<String, BTreeSet<String>>,
    /// Every write a restore has held, by actor.
    restored: BTreeMap<String, BTreeSet<String>>,
    /// What callers have sent, by actor and body.
    called: BTreeSet<(String, Vec<u8>)>,
    /// The runs that ended having committed each message, by the actor it goes to and its body.
    senders: BTreeMap<(String, Vec<u8>), Vec<Sender>>,
    /// Whether any database has held a pair, which says this machine makes them.
    a_pair_was_seen: bool,
    /// The first database seen with writes and no pairs, from before anything said if that is wrong.
    without_pairs: Option<String>,
}

/// A run whose transaction is going in.
#[derive(Debug)]
struct Run {
    request: Option<Vec<u8>>,
    writes: BTreeSet<String>,
    made: BTreeSet<String>,
    sends: Vec<(String, Vec<u8>)>,
    kept_from: Option<String>,
}

/// A run that committed a message.
#[derive(Debug)]
struct Sender {
    from: String,
    /// It ended on a holder not replaced.
    current: bool,
    writes: BTreeSet<String>,
}

fn half_a_commit(actor: &str, node: u64, writes: &[&str], pairs: &[&str]) -> String {
    format!("{actor} on node {node} holds half a commit: writes {writes:?} and pairs {pairs:?}")
}

fn owned(writes: &[&str]) -> BTreeSet<String> {
    writes.iter().map(|write| (*write).to_owned()).collect()
}

/// Whether this write is one of a log's before this checkpoint: under the same name up to its last `/`, and
/// sorting before it, as a log's positions written at a fixed width do (S-LOG-10).
fn before_the_checkpoint(write: &str, checkpoint: &str) -> bool {
    let under = |name: &str| name.rsplit_once('/').map(|(under, _)| under.to_owned());
    under(write).is_some() && under(write) == under(checkpoint) && write < checkpoint
}

/// The later of two checkpoints of one log.
fn later(was: Option<&String>, now: String) -> String {
    was.filter(|was| **was > now).cloned().unwrap_or(now)
}

impl Shown {
    /// A caller has had a reply for this write, so every later restore owes it.
    pub(super) fn owes(&self, actor: &str, write: &str) -> bool {
        self.answered
            .get(actor)
            .is_some_and(|writes| writes.contains_key(write))
            && !self
                .answered_kept
                .get(actor)
                .is_some_and(|kept| before_the_checkpoint(write, kept))
    }
    /// The answered checkpoint this answered write sits before, which is the one excuse `owes` may take. Written apart
    /// from `owes`, so the report can hold every reply's write to owed or excused by exactly this (t-v2-actor-db-cap).
    pub(super) fn excused_by(&self, actor: &str, write: &str) -> Option<&str> {
        let answered = self
            .answered
            .get(actor)
            .is_some_and(|writes| writes.contains_key(write));
        let kept = self.answered_kept.get(actor)?;
        (answered && before_the_checkpoint(write, kept)).then_some(kept.as_str())
    }
    fn note(&mut self, sighting: &Sighting<'_>) {
        match *sighting {
            Sighting::Holder { node, actor, epoch } => {
                let epochs = self.holders.entry(actor.to_owned()).or_default();
                epochs.entry(epoch).or_insert(node);
            }
            Sighting::OwnerRecord { actor, epoch } => {
                self.owner_epochs.insert(actor.to_owned(), epoch);
            }
            Sighting::Stored {
                node,
                actor,
                writes,
                pairs,
            } => {
                self.a_pair_was_seen |= !pairs.is_empty();
                if pairs.is_empty() && !writes.is_empty() && self.without_pairs.is_none() {
                    self.without_pairs = Some(half_a_commit(actor, node, writes, pairs));
                }
            }
            Sighting::Called { actor, request } => {
                self.called.insert((actor.to_owned(), request.to_vec()));
            }
            Sighting::Preloaded { actor, writes } => {
                self.made.entry(actor.to_owned()).or_default().extend(owned(writes));
            }
            Sighting::Committing {
                node,
                actor,
                request,
                writes,
                made,
                sends,
                kept_from,
            } => {
                self.made.entry(actor.to_owned()).or_default().extend(owned(writes));
                if let Some(request) = request {
                    let made_for = self.made_for.entry((actor.to_owned(), request.to_vec()));
                    made_for.or_default().extend(owned(made));
                }
                let run = Run {
                    request: request.map(<[u8]>::to_vec),
                    writes: owned(writes),
                    made: owned(made),
                    sends: sends
                        .iter()
                        .map(|(to, body)| ((*to).to_owned(), body.to_vec()))
                        .collect(),
                    kept_from: kept_from.map(str::to_owned),
                };
                self.running.insert((node, actor.to_owned()), run);
                // A checkpoint's own write names itself as its commit goes in: a restore that holds that write holds
                // the commit, whether or not its run's end is heard. A commit at that name that is no checkpoint, made
                // after a restore cut the checkpoint off, takes the name back. Any other write waits for its run's end,
                // as a write a rollback leaves to an older commit must (t-v2-actor-db-cap).
                let kept_by = self.kept_by.entry(actor.to_owned()).or_default();
                for write in made {
                    if kept_from == Some(*write) {
                        kept_by.insert((*write).to_owned(), (*write).to_owned());
                    } else if kept_by.get(*write).is_some_and(|kept| kept.as_str() == *write) {
                        kept_by.remove(*write);
                    }
                }
            }
            Sighting::RolledBack { node, actor, .. } => {
                self.running.remove(&(node, actor.to_owned()));
            }
            Sighting::RunEnded {
                node,
                actor,
                epoch,
                request,
                replaced,
            } => self.run_ended(node, actor, epoch, request, replaced),
            Sighting::Released {
                node,
                actor,
                epoch,
                requests,
                found_own: true,
            } => {
                for request in requests {
                    let runs = self.ended.get_mut(&(node, actor.to_owned(), epoch, request.to_vec()));
                    let Left { writes, kept_from } = runs.and_then(VecDeque::pop_front).unwrap_or_default();
                    let at = (actor.to_owned(), request.to_vec());
                    if let Some(kept) = kept_from {
                        let kept = later(self.let_go_kept.get(&at), kept);
                        self.let_go_kept.insert(at.clone(), kept);
                    }
                    let let_go = self.let_go.entry(at).or_default();
                    for write in writes {
                        let_go.entry(write).or_insert(epoch);
                    }
                }
            }
            Sighting::Replied { actor, request } => {
                let at = (actor.to_owned(), request.to_vec());
                if let Some(writes) = self.let_go.get(&at) {
                    let answered = self.answered.entry(actor.to_owned()).or_default();
                    for (write, epoch) in writes {
                        answered.entry(write.clone()).or_insert(*epoch);
                    }
                }
                if let Some(kept) = self.let_go_kept.get(&at).cloned() {
                    let kept = later(self.answered_kept.get(actor), kept);
                    self.answered_kept.insert(actor.to_owned(), kept);
                }
            }
            Sighting::Restored {
                node,
                actor,
                epoch,
                writes,
            } => {
                // What a crash cut off went no further.
                self.running.remove(&(node, actor.to_owned()));
                let restored = owned(writes);
                // What the newest holder's restore does not hold is gone, and no caller was told of it, or the
                // property that judged this restore has just said so. A later commit can fill its position under
                // the same name, and that is another write, which a repeat of the request that made this one has
                // no claim on. An older holder's restore says nothing of what a newer one has since made.
                if self.owner_epochs.get(actor).is_none_or(|latest| epoch >= *latest) {
                    for ((of, _), made) in self.made_for.range_mut((actor.to_owned(), Vec::new())..) {
                        if of != actor {
                            break;
                        }
                        made.retain(|write| restored.contains(write));
                    }
                }
                self.restored.entry(actor.to_owned()).or_default().extend(restored);
            }
            Sighting::Released { .. } | Sighting::TimerRun { .. } | Sighting::Arrived { .. } => {}
        }
    }
    /// A run with a commit that went in now has its sends on their way, and what its request has made and
    /// this commit still holds is what a check may let go. A failed run has neither.
    fn run_ended(&mut self, node: u64, actor: &str, epoch: u64, request: Option<&[u8]>, replaced: bool) {
        let run = self.running.remove(&(node, actor.to_owned()));
        let run = run.filter(|run| run.request.as_deref() == request);
        let mut own = Left::default();
        if let Some(run) = run {
            // A write now names this commit: what it kept from, or nothing, as a write under a name a restore cut off
            // and a later commit made again is that later commit's (t-v2-actor-db-cap).
            let kept_by = self.kept_by.entry(actor.to_owned()).or_default();
            for write in &run.made {
                match &run.kept_from {
                    Some(kept) => kept_by.insert(write.clone(), kept.clone()),
                    None => kept_by.remove(write),
                };
            }
            for (to, message) in run.sends {
                self.senders.entry((to, message)).or_default().push(Sender {
                    from: actor.to_owned(),
                    current: !replaced,
                    writes: run.made.clone(),
                });
            }
            if let Some(request) = request {
                let made_for = self.made_for.get(&(actor.to_owned(), request.to_vec()));
                let made = made_for.into_iter().flatten();
                own.writes
                    .extend(made.filter(|write| run.writes.contains(*write)).cloned());
                own.kept_from = run.kept_from;
            }
        }
        // A failed run's outcome is let go in its turn too, with nothing of its own to say.
        if let Some(request) = request {
            let ended = self.ended.entry((node, actor.to_owned(), epoch, request.to_vec()));
            ended.or_default().push_back(own);
        }
    }
}

struct Property {
    id: &'static str,
    judge: fn(&Shown, &Sighting<'_>) -> Option<Outcome>,
    /// What this property, and no other, must call broken, so a judge that can't say so is found. Each
    /// is shown apart from the others.
    broken_by: &'static [&'static [Sighting<'static>]],
}

const fn holder(node: u64, epoch: u64) -> Sighting<'static> {
    Sighting::Holder {
        node,
        actor: "a",
        epoch,
    }
}
const fn owner_record(epoch: u64) -> Sighting<'static> {
    Sighting::OwnerRecord { actor: "a", epoch }
}
const W: &[u8] = b"w";
const M: &[u8] = b"m";
const fn committing(sends: &'static [(&'static str, &'static [u8])]) -> Sighting<'static> {
    Sighting::Committing {
        node: 1,
        actor: "a",
        request: Some(W),
        writes: &["w"],
        made: &["w"],
        sends,
        kept_from: None,
    }
}
const fn run_ended(replaced: bool) -> Sighting<'static> {
    Sighting::RunEnded {
        node: 1,
        actor: "a",
        epoch: 1,
        request: Some(W),
        replaced,
    }
}
const fn released(found_own: bool) -> Sighting<'static> {
    Sighting::Released {
        node: 1,
        actor: "a",
        epoch: 1,
        requests: &[W],
        found_own,
    }
}
const REPLIED: Sighting<'static> = Sighting::Replied { actor: "a", request: W };
const ARRIVED: Sighting<'static> = Sighting::Arrived { actor: "b", message: M };

/// The registry. A property not on it does not exist, for any backend.
const PROPERTIES: [Property; 11] = [
    Property {
        id: "each_epoch_of_an_actor_has_one_holder",
        judge: each_epoch_of_an_actor_has_one_holder,
        broken_by: &[&[owner_record(1), holder(1, 1), holder(2, 1)]],
    },
    Property {
        id: "owner_epoch_never_goes_back",
        judge: owner_epoch_never_goes_back,
        broken_by: &[&[owner_record(2), owner_record(1)]],
    },
    Property {
        id: "no_holder_runs_ahead_of_the_owner_record",
        judge: no_holder_runs_ahead_of_the_owner_record,
        broken_by: &[&[owner_record(1), holder(1, 2)]],
    },
    Property {
        id: "a_reply_comes_only_from_a_current_holder",
        judge: a_reply_comes_only_from_a_current_holder,
        broken_by: &[&[released(false)], &[REPLIED]],
    },
    Property {
        id: "a_commit_is_all_or_nothing",
        judge: a_commit_is_all_or_nothing,
        broken_by: &[
            &[Sighting::Stored {
                node: 1,
                actor: "a",
                writes: &["w"],
                pairs: &["w", "x"],
            }],
            // An actor whose only commit lost its pair, and then anything showing this machine makes pairs.
            &[
                Sighting::Stored {
                    node: 1,
                    actor: "a",
                    writes: &["w"],
                    pairs: &[],
                },
                Sighting::Stored {
                    node: 1,
                    actor: "b",
                    writes: &["x"],
                    pairs: &["x"],
                },
            ],
        ],
    },
    Property {
        id: "a_restore_holds_every_answered_write",
        judge: a_restore_holds_every_answered_write,
        broken_by: &[
            &[
                committing(&[]),
                run_ended(false),
                released(true),
                REPLIED,
                Sighting::Restored {
                    node: 2,
                    actor: "a",
                    epoch: 2,
                    writes: &[],
                },
            ],
            // A view's log taken out through the checkpoint its answered commit names, one row too far: what is
            // before the checkpoint is owed no more, the checkpoint itself still is (S-LOG-10).
            &[
                Sighting::Committing {
                    node: 1,
                    actor: "a",
                    request: Some(W),
                    writes: &["log/1", "log/2"],
                    made: &["log/1", "log/2"],
                    sends: &[],
                    kept_from: Some("log/2"),
                },
                run_ended(false),
                released(true),
                REPLIED,
                Sighting::Restored {
                    node: 2,
                    actor: "a",
                    epoch: 2,
                    writes: &[],
                },
            ],
            // A checkpoint whose run's end no one heard, held by the restore, excuses only the writes before it: an
            // answered write after it is still owed (t-v2-actor-db-cap).
            &[
                Sighting::Committing {
                    node: 1,
                    actor: "a",
                    request: None,
                    writes: &["log/1"],
                    made: &["log/1"],
                    sends: &[],
                    kept_from: Some("log/1"),
                },
                Sighting::Committing {
                    node: 1,
                    actor: "a",
                    request: Some(W),
                    writes: &["log/1", "log/2"],
                    made: &["log/2"],
                    sends: &[],
                    kept_from: Some("log/1"),
                },
                run_ended(false),
                released(true),
                REPLIED,
                Sighting::Restored {
                    node: 2,
                    actor: "a",
                    epoch: 2,
                    writes: &["log/1"],
                },
            ],
        ],
    },
    Property {
        id: "a_restore_holds_only_what_a_commit_made",
        judge: a_restore_holds_only_what_a_commit_made,
        broken_by: &[&[Sighting::Restored {
            node: 1,
            actor: "a",
            epoch: 1,
            writes: &["w"],
        }]],
    },
    Property {
        id: "a_failed_run_leaves_nothing",
        judge: a_failed_run_leaves_nothing,
        broken_by: &[&[Sighting::RolledBack {
            node: 1,
            actor: "a",
            left: &["w"],
        }]],
    },
    Property {
        id: "a_message_comes_only_from_a_commit",
        judge: a_message_comes_only_from_a_commit,
        broken_by: &[
            &[ARRIVED],
            // What a run about to commit sends goes for nothing if that commit fails.
            &[
                committing(&[("b", M)]),
                Sighting::RolledBack {
                    node: 1,
                    actor: "a",
                    left: &[],
                },
                ARRIVED,
            ],
        ],
    },
    Property {
        id: "a_message_comes_only_from_a_current_holder",
        judge: a_message_comes_only_from_a_current_holder,
        broken_by: &[&[committing(&[("b", M)]), run_ended(true), ARRIVED]],
    },
    Property {
        id: "a_timer_runs_only_if_a_commit_set_it",
        judge: a_timer_runs_only_if_a_commit_set_it,
        broken_by: &[&[Sighting::TimerRun {
            node: 1,
            actor: "a",
            timer: "t",
            set: false,
        }]],
    },
];

/// The ID of every property on the list.
pub fn registered() -> impl Iterator<Item = &'static str> {
    PROPERTIES.iter().map(|property| property.id)
}

/// Each property's ID, with what it must call broken.
pub(super) fn what_breaks_each() -> impl Iterator<Item = (&'static str, &'static [Sighting<'static>])> {
    PROPERTIES.iter().flat_map(|property| {
        let ways = property.broken_by.iter();
        ways.map(|sightings| (property.id, *sightings))
    })
}

/// Every property judges this sighting on what came before it, and `hear` gets each judgement.
pub(super) fn judge_every_property(shown: &mut Shown, sighting: &Sighting<'_>, mut hear: impl FnMut(&Judged)) {
    for property in &PROPERTIES {
        if let Some(outcome) = (property.judge)(shown, sighting) {
            hear(&Judged {
                property: property.id,
                outcome,
            });
        }
    }
    shown.note(sighting);
}

/// Section 0: an actor has one fenced log holder at a time and its own epoch. So one node's work is
/// visible per actor and epoch, whatever else fails.
fn each_epoch_of_an_actor_has_one_holder(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Holder { node, actor, epoch } = *sighting else {
        return None;
    };
    let first = shown.holders.get(actor).and_then(|epochs| epochs.get(&epoch));
    Some(match first {
        Some(other) if *other != node => Outcome::Broken(format!(
            "{actor} epoch {epoch} has work on node {other} and on node {node}"
        )),
        _ => Outcome::Held,
    })
}

/// A takeover moves an actor's epoch forward, and nothing moves it back, or a replaced holder could
/// hold the actor again.
fn owner_epoch_never_goes_back(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::OwnerRecord { actor, epoch } = *sighting else {
        return None;
    };
    Some(match shown.owner_epochs.get(actor) {
        Some(last) if *last > epoch => Outcome::Broken(format!("{actor}'s owner record went from {last} to {epoch}")),
        _ => Outcome::Held,
    })
}

/// A holder claims its epoch in the owner record before it works, so no work is ever under an epoch
/// the record has not reached. A replaced holder's work, under an older epoch, is allowed.
fn no_holder_runs_ahead_of_the_owner_record(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Holder { node, actor, epoch } = *sighting else {
        return None;
    };
    let record = shown.owner_epochs.get(actor);
    Some(if record.is_none_or(|record| *record < epoch) {
        Outcome::Broken(format!(
            "node {node} works {actor} under epoch {epoch}, and its record is at {record:?}"
        ))
    } else {
        Outcome::Held
    })
}

/// A reply leaves only if an ownership check begun after its run finds the holder still owns the actor. So
/// no check lets anything go on a read that found another owner, and no caller hears of a run no check let go.
fn a_reply_comes_only_from_a_current_holder(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    Some(match *sighting {
        Sighting::Released {
            node,
            actor,
            epoch,
            found_own: false,
            ..
        } => Outcome::Broken(format!(
            "{actor}'s holder on node {node} under epoch {epoch} let outcomes go on a read that did not find it the owner"
        )),
        Sighting::Released { .. } => Outcome::Held,
        Sighting::Replied { actor, request } => {
            if shown.let_go.contains_key(&(actor.to_owned(), request.to_vec())) {
                Outcome::Held
            } else {
                Outcome::Broken(format!(
                    "a caller of {actor} got a reply to {:?}, which no check let go from a current holder",
                    String::from_utf8_lossy(request)
                ))
            }
        }
        _ => return None,
    })
}

/// Everything a handler does takes effect together, whatever a disk does to it, so no database ever
/// holds a write without its pair.
///
/// A machine may make no pairs at all, and until some database has held one, writes with no pair can't
/// be told from that. So they wait: the first pair any actor shows calls them broken.
fn a_commit_is_all_or_nothing(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Stored {
        node,
        actor,
        writes,
        pairs,
    } = *sighting
    else {
        return None;
    };
    if !shown.a_pair_was_seen && pairs.is_empty() {
        return (writes == pairs).then_some(Outcome::Held);
    }
    Some(if writes != pairs {
        Outcome::Broken(half_a_commit(actor, node, writes, pairs))
    } else if let Some(half) = &shown.without_pairs {
        Outcome::Broken(half.clone())
    } else {
        Outcome::Held
    })
}

/// A write a caller had a reply for survives any later takeover, but a write of a log before the latest checkpoint an
/// answered commit kept it from, which holds it whole (S-LOG-10): an index's, or a record actor's (t-v2-actor-db-cap).
fn a_restore_holds_every_answered_write(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Restored {
        actor, epoch, writes, ..
    } = *sighting
    else {
        return None;
    };
    let answered = shown.answered.get(actor)?;
    // The latest a commit this restore holds kept its log from, which took out the writes before it (t-v2-actor-db-cap).
    let kept_by = shown.kept_by.get(actor);
    let held_from = writes.iter().filter_map(|write| kept_by?.get(*write)).max();
    let taken_out = |write: &str| held_from.is_some_and(|kept| before_the_checkpoint(write, kept));
    let mut owed = answered
        .iter()
        .filter(|(write, committed_in)| **committed_in < epoch && shown.owes(actor, write) && !taken_out(write))
        .peekable();
    owed.peek()?;
    let lost = owed.into_iter().find(|(write, _)| !writes.contains(&write.as_str()));
    Some(lost.map_or(Outcome::Held, |(write, committed_in)| {
        Outcome::Broken(format!(
            "{actor} restored at epoch {epoch} without write {write}, answered in epoch {committed_in}"
        ))
    }))
}

/// A restore gives a whole prefix of what was committed, so it holds nothing that no commit made.
fn a_restore_holds_only_what_a_commit_made(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Restored {
        actor, epoch, writes, ..
    } = *sighting
    else {
        return None;
    };
    let made = shown.made.get(actor);
    let stray = writes
        .iter()
        .find(|write| made.is_none_or(|made| !made.contains(**write)));
    Some(stray.map_or(Outcome::Held, |write| {
        Outcome::Broken(format!(
            "{actor} restored at epoch {epoch} with write {write}, which no commit made"
        ))
    }))
}

/// Nothing takes effect unless the machine returns Ok, so a failed run's rollback leaves the actor as the
/// run found it.
fn a_failed_run_leaves_nothing(_: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::RolledBack { node, actor, left } = *sighting else {
        return None;
    };
    Some(if left.is_empty() {
        Outcome::Held
    } else {
        Outcome::Broken(format!("{actor} on node {node} shows {left:?}, whose run failed"))
    })
}

/// A message leaves with the changes that produced it or not at all, so what a failed run sent, by a request
/// or by a timer, never reaches anyone. What reaches a handler is a caller's or the send of a commit that went in.
fn a_message_comes_only_from_a_commit(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Arrived { actor, message } = *sighting else {
        return None;
    };
    let key = (actor.to_owned(), message.to_vec());
    Some(if shown.called.contains(&key) || shown.senders.contains_key(&key) {
        Outcome::Held
    } else {
        Outcome::Broken(format!(
            "a message reached {actor} that no caller sent and no commit that went in did: {:?}",
            String::from_utf8_lossy(message)
        ))
    })
}

/// No send of a record not confirmed leaves a replaced holder. So a message reaches its target only if a
/// holder not replaced finished a run that sent it, or a restore holds what such a run wrote.
fn a_message_comes_only_from_a_current_holder(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Arrived { actor, message } = *sighting else {
        return None;
    };
    let senders = shown.senders.get(&(actor.to_owned(), message.to_vec()))?;
    let may_leave = |sender: &Sender| {
        let restored = shown.restored.get(&sender.from);
        sender.current || restored.is_some_and(|restored| !sender.writes.is_disjoint(restored))
    };
    Some(if senders.iter().any(may_leave) {
        Outcome::Held
    } else {
        Outcome::Broken(format!(
            "a message reached {actor} though no current holder finished a run that sent it and no restore holds its writes: {:?}",
            String::from_utf8_lossy(message)
        ))
    })
}

/// Setting a timer is part of a commit, so a timer no commit set, such as a failed handler's, never runs.
fn a_timer_runs_only_if_a_commit_set_it(_: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::TimerRun {
        node,
        actor,
        timer,
        set,
    } = *sighting
    else {
        return None;
    };
    Some(if set {
        Outcome::Held
    } else {
        Outcome::Broken(format!("{actor} on node {node} ran timer {timer}, which no commit set"))
    })
}
