//! Record facts from a real run of routers on the simulated network, for
//! `models/messaging_observations.qnt`. Model expectations never enter this path: a fact comes from
//! what a router put out, what a sender's core shows of a send, what Execution shows of the actor, or
//! a step the schedule took.
//!
//! The model's world moves one step at a time, and three real nodes do not. So a tour here runs the
//! bucket and every load to quiet between its choices, which makes a lookup, a load or a write of the
//! record one step, as they are in the model. The journal can say nothing about two of those racing.
//! `models/messaging_observations.qnt` lists what else a journal cannot express.
use super::exec::{self, ExecTuning, JobKind, Op};
use super::messaging::MessagingTuning;
use super::{Cluster, Schedule, Step, Tuning};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use temperd_execution::Outcome;
use temperd_execution::RefuseReason;
use temperd_execution::actor::Actor;
use temperd_execution::core::Stage as ExecStage;
use temperd_execution::engine::{Done, Output as EngineOutput, Work};
use temperd_messaging::core::{SendView, Stage, Target};
use temperd_messaging::router::Output;
use temperd_messaging::wire::{Answer, answer};
use temperd_messaging::{GiveUpResult, NeverRan, SendError};
use temperd_ownership::store::Operation;
use temperd_ownership::{
    Effect as OwnerEffect, LEASE_MS, Lease, Owner, RENEW_MS, lease_key, owner_key,
};
use temperd_storage::node::IoId;

type Result<T = ()> = std::result::Result<T, String>;

const ACTOR: &str = "a";
const SENDER: u64 = 3;
const NODES: [u64; 3] = [1, 2, 3];
/// Messages outside the model start here. They only make work and change the world.
const FOREIGN: u64 = 100;
/// The model's `RETRY_LIMIT`, with a budget of 300 ms: 100 ms and 200 ms fit, and 400 ms does not.
const RETRY_LIMIT: u32 = 2;
const BUDGET_MS: u64 = 300;
const LOADED_LIMIT: usize = 2;
const IDLE_MS: u64 = 6_000;
const ROOM_WAIT_MS: u64 = 5_000;
/// The model's `MAX_EPOCH` is 6, and at that the model refuses a claim for its own reasons.
const LAST_EPOCH: u64 = 5;

const fn is_model(id: u64) -> bool {
    id == 1 || id == 2
}

/// One fact. A field a kind does not use stays at its default, and Quint gets every field.
#[derive(Clone, Debug, Default, Serialize)]
struct Record {
    step: usize,
    kind: &'static str,
    m: u64,
    a: u64,
    n: u64,
    w: bool,
    p: u64,
    named: u64,
    epoch: u64,
    st: &'static str,
    why: &'static str,
    to: u64,
    outcome: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// The node reads the record, or waits to know if it has room.
    Reading,
    /// Execution has it, and has not said what becomes of it.
    Pending,
    /// Execution has it, and it waits for room.
    RoomWait,
    /// The model has been told where it stands.
    Told,
}

#[derive(Clone, Debug)]
struct Arrival {
    node: u64,
    fate: Fate,
    order: usize,
}

#[derive(Debug, Serialize)]
pub struct MessagingJournal {
    format: &'static str,
    steps: usize,
    observations: Vec<Record>,
    #[serde(skip)]
    next_sequence: u64,
    /// The core's sequence for each model message on the sender.
    #[serde(skip)]
    sequences: BTreeMap<u64, u64>,
    /// The attempts reported so far, by message.
    #[serde(skip)]
    attempts: BTreeMap<u64, u64>,
    /// A send on this node has an attempt out that Execution has not been handed.
    #[serde(skip)]
    here: BTreeSet<u64>,
    /// A capacity refusal the sender is picking a node for, by message.
    #[serde(skip)]
    placing: BTreeMap<u64, u64>,
    #[serde(skip)]
    arrivals: BTreeMap<(u64, u64), Arrival>,
    #[serde(skip)]
    streams: BTreeMap<u64, (u64, u64)>,
    /// The epoch the model has been told each node holds, or 0.
    #[serde(skip)]
    holding: BTreeMap<u64, u64>,
    /// What the model has been told of each node's room.
    #[serde(skip)]
    room: BTreeMap<u64, bool>,
    #[serde(skip)]
    down: BTreeSet<u64>,
    /// Dead, and its lease has not run out, so to anyone else it is still there.
    #[serde(skip)]
    dying: BTreeSet<u64>,
    /// Standing still, and its lease has not run out.
    #[serde(skip)]
    lapsing: BTreeSet<u64>,
    /// Connections the model has used. Rust can open one for a send that has since ended.
    #[serde(skip)]
    conns: BTreeSet<u64>,
    /// The record's epoch, as far as the model has been told.
    #[serde(skip)]
    told_epoch: u64,
    /// The last send's retries, for a budget that ends with its delay unpaid.
    #[serde(skip)]
    retries: BTreeMap<u64, u32>,
    #[serde(skip)]
    order: usize,
}

fn peer_of(target: Option<&Target>) -> u64 {
    match target {
        Some(Target::Here) => SENDER,
        Some(Target::Peer { node, .. }) => *node,
        None => 0,
    }
}

impl MessagingJournal {
    pub(super) fn new() -> Self {
        Self {
            format: "temperd-messaging-observations-v1",
            steps: 0,
            observations: vec![],
            next_sequence: 0,
            sequences: BTreeMap::new(),
            attempts: BTreeMap::new(),
            here: BTreeSet::new(),
            placing: BTreeMap::new(),
            arrivals: BTreeMap::new(),
            streams: BTreeMap::new(),
            holding: BTreeMap::new(),
            room: NODES.iter().map(|n| (*n, true)).collect(),
            down: BTreeSet::new(),
            dying: BTreeSet::new(),
            lapsing: BTreeSet::new(),
            conns: BTreeSet::new(),
            told_epoch: 0,
            retries: BTreeMap::new(),
            order: 0,
        }
    }
    fn add(&mut self, kind: &'static str, record: Record) {
        self.observations.push(Record {
            step: self.steps,
            kind,
            ..record
        });
    }
    fn attempt_of(&self, m: u64) -> u64 {
        self.attempts.get(&m).copied().unwrap_or(0)
    }
    fn message_of(&self, sequence: u64) -> Option<u64> {
        self.sequences
            .iter()
            .find(|(_, s)| **s == sequence)
            .map(|(m, _)| *m)
    }
    fn views<A: Actor>(&self, c: &Cluster<A>) -> BTreeMap<u64, SendView> {
        let Some(core) = c
            .nodes
            .get(&SENDER)
            .and_then(|h| h.node.router())
            .map(|r| r.messaging())
        else {
            return BTreeMap::new();
        };
        self.sequences
            .iter()
            .filter_map(|(m, s)| Some((*m, core.send_view(*s)?)))
            .collect()
    }
    pub(super) fn record_step<A: Actor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        self.steps = c.trace.len() + 1;
        self.run_step(c, step)
            .map_err(|e| format!("step {} {step:?}: {e}", self.steps))
    }
    fn run_step<A: Actor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        let before = self.views(c);
        let answered = match step {
            Step::NetAnswer(stream) => c.net.answers.get(stream).cloned(),
            _ => None,
        };
        self.before_step(c, step);
        c.router_log = Some(vec![]);
        let result = c.apply_step(step.clone());
        let log = c.router_log.take().unwrap_or_default();
        result?;
        let after = self.views(c);

        for (node, output) in &log {
            let lost = match output {
                Output::Engine(EngineOutput::Owner(OwnerEffect::Stopped(_))) => true,
                Output::Engine(EngineOutput::Reply {
                    message,
                    outcome: Outcome::Unknown(_),
                }) => is_model(*message),
                Output::Engine(EngineOutput::Refuse {
                    message,
                    reason: RefuseReason::Fenced,
                }) => is_model(*message),
                _ => false,
            };
            if lost && self.holding.get(node).copied().unwrap_or(0) != 0 {
                self.add(
                    "fence",
                    Record {
                        n: *node,
                        ..Record::default()
                    },
                );
                self.holding.insert(*node, 0);
                self.tell_all_on(*node);
            }
        }
        if let Some(a) = answered
            && let Some(m) = self.message_of(a.sequence)
            && a.to.node == SENDER
        {
            self.heard(m, &a.answer, after.get(&m));
        }
        for (&m, b) in &before {
            let unknown = log.iter().any(|(_, output)| {
                matches!(output, Output::Finish { call, result: Err(SendError::Unknown(_)) } if *call == m)
            });
            if matches!(step, Step::Timer(SENDER))
                && matches!(b.stage, Stage::Waiting { .. })
                && unknown
            {
                let a = self.attempt_of(m);
                self.add(
                    "wait_limit",
                    Record {
                        m,
                        a,
                        ..Record::default()
                    },
                );
            }
            self.stage_changed(m, b, after.get(&m));
            self.retries.insert(m, b.retries);
        }
        self.read_log(c, &log, &after)?;
        self.attempts_here(&before, &after, &log);
        self.refused_at_the_table(&before, &after, &log);
        for (_, output) in &log {
            if let Output::Finish { call, result } = output
                && is_model(*call)
            {
                self.finished(*call, result);
            }
        }
        self.look_at_nodes(c);
        Ok(())
    }
    /// Everything on a node the model has just fenced has been decided.
    fn tell_all_on(&mut self, node: u64) {
        for arrival in self.arrivals.values_mut() {
            if arrival.node == node && arrival.fate != Fate::Reading {
                arrival.fate = Fate::Told;
            }
        }
    }
    fn before_step<A: Actor>(&mut self, c: &Cluster<A>, step: &Step) {
        match step {
            Step::Send {
                node: SENDER,
                id,
                has_caller,
                retry_ms,
                ..
            } => {
                self.next_sequence += 1;
                if is_model(*id) {
                    self.sequences.insert(*id, self.next_sequence);
                    let kind = if retry_ms.is_some() {
                        "send_with_budget"
                    } else {
                        "send"
                    };
                    self.add(
                        kind,
                        Record {
                            m: *id,
                            w: *has_caller,
                            ..Record::default()
                        },
                    );
                }
            }
            Step::Crash(n) => {
                self.dying.insert(*n);
            }
            Step::Boot(n) if self.down.remove(n) => {
                self.add(
                    "restart",
                    Record {
                        n: *n,
                        ..Record::default()
                    },
                );
            }
            Step::Pause(n) => {
                self.lapsing.insert(*n);
            }
            Step::NetBreak(SENDER, n) => {
                if self.conns.remove(n) {
                    self.add(
                        "break_conn",
                        Record {
                            n: *n,
                            ..Record::default()
                        },
                    );
                }
            }
            Step::NetLose(frame) => {
                if let Some(f) = c.net.frames.get(frame)
                    && let Some(m) = self.message_of(f.envelope.sequence)
                    && !self.down.contains(&f.to.node)
                {
                    let a = self.attempt_of(m);
                    self.add(
                        "drop_wire",
                        Record {
                            m,
                            a,
                            ..Record::default()
                        },
                    );
                }
            }
            Step::NetCarry(frame) => {
                if let Some(f) = c.net.frames.get(frame)
                    && let Some(m) = self.message_of(f.envelope.sequence)
                    && f.link.0 == SENDER
                {
                    let a = self.attempt_of(m);
                    self.streams.insert(c.net.next_stream_id(), (m, a));
                    self.new_arrival(m, a, f.to.node, Fate::Reading);
                }
            }
            _ => {}
        }
    }
    fn new_arrival(&mut self, m: u64, a: u64, node: u64, fate: Fate) {
        self.order += 1;
        self.arrivals.insert(
            (m, a),
            Arrival {
                node,
                fate,
                order: self.order,
            },
        );
    }
    /// An answer reaches the sender.
    fn heard(&mut self, m: u64, heard: &Answer, after: Option<&SendView>) {
        let a = self.attempt_of(m);
        match &heard.kind {
            Some(answer::Kind::Ok(_)) => {
                self.add(
                    "reply_arrive",
                    Record {
                        m,
                        a,
                        ..Record::default()
                    },
                );
            }
            Some(answer::Kind::Unknown(_)) => {
                self.add(
                    "unknown_arrive",
                    Record {
                        m,
                        a,
                        ..Record::default()
                    },
                );
            }
            Some(answer::Kind::Refused(_)) => self.refusal_heard(m, a, after),
            _ => {}
        }
    }
    /// A refusal the sender has acted on. A pick takes reads, and the model has the pick and the
    /// refusal as one step.
    fn refusal_heard(&mut self, m: u64, a: u64, after: Option<&SendView>) {
        if after.is_some_and(|y| matches!(y.stage, Stage::Placing { .. })) {
            self.placing.insert(m, a);
        } else {
            self.refusal_arrive(m, a, after);
        }
    }
    fn refusal_arrive(&mut self, m: u64, a: u64, after: Option<&SendView>) {
        self.add(
            "refusal_arrive",
            Record {
                m,
                a,
                p: peer_of(after.and_then(|y| y.target.as_ref())),
                w: after.is_some_and(|y| y.may_wait),
                ..Record::default()
            },
        );
    }
    fn stage_changed(&mut self, m: u64, before: &SendView, after: Option<&SendView>) {
        let same = |stage: &Stage| after.is_some_and(|y| y.stage == *stage);
        if same(&before.stage) {
            return;
        }
        match before.stage {
            Stage::Opening { .. } => {
                let waiting = after.is_some_and(|y| matches!(y.stage, Stage::Waiting { .. }));
                if !waiting {
                    self.add(
                        "open_fail",
                        Record {
                            m,
                            ..Record::default()
                        },
                    );
                }
            }
            Stage::Resolving => {
                let named = peer_of(after.and_then(|y| y.target.as_ref()));
                self.add(
                    "lookup",
                    Record {
                        m,
                        named,
                        ..Record::default()
                    },
                );
            }
            Stage::Backoff { .. } if after.is_some() => {
                self.add(
                    "backoff_end",
                    Record {
                        m,
                        ..Record::default()
                    },
                );
            }
            Stage::Placing { .. } => {
                if let Some(a) = self.placing.remove(&m) {
                    self.refusal_arrive(m, a, after);
                }
            }
            _ => {}
        }
    }
    fn read_log<A: Actor>(
        &mut self,
        c: &Cluster<A>,
        log: &[(u64, Output)],
        after: &BTreeMap<u64, SendView>,
    ) -> Result {
        for (node, output) in log {
            let node = *node;
            match output {
                Output::Transmit { peer, envelope } => {
                    if let Some(m) = self.message_of(envelope.sequence) {
                        let a = self.attempt_of(m) + 1;
                        self.attempts.insert(m, a);
                        self.conns.insert(*peer);
                        self.add(
                            "transmit",
                            Record {
                                m,
                                a,
                                n: *peer,
                                ..Record::default()
                            },
                        );
                    }
                }
                Output::Received(message) => {
                    let (id, _) = exec::read_body(&message.body)?;
                    if !is_model(id) {
                        continue;
                    }
                    if node == SENDER {
                        if !self.here.remove(&id) {
                            let a = self.attempt_of(id) + 1;
                            self.attempts.insert(id, a);
                            self.add(
                                "transmit",
                                Record {
                                    m: id,
                                    a,
                                    n: SENDER,
                                    ..Record::default()
                                },
                            );
                        }
                        self.new_arrival(id, self.attempt_of(id), node, Fate::Pending);
                    } else if let Some(x) = self.arrivals.get_mut(&(id, self.attempt_of(id))) {
                        x.fate = Fate::Pending;
                    }
                }
                Output::Engine(EngineOutput::Work(Work::Start {
                    activation,
                    message,
                    ..
                })) if message.actor == ACTOR => {
                    self.claimed(node, activation.epoch);
                    if is_model(message.id) {
                        let (m, a) = (message.id, self.attempt_of(message.id));
                        self.add(
                            "start",
                            Record {
                                m,
                                a,
                                ..Record::default()
                            },
                        );
                    }
                }
                Output::Engine(EngineOutput::Held {
                    message: Some(message),
                    ..
                }) if is_model(*message) => {
                    let (m, a) = (*message, self.attempt_of(*message));
                    self.add(
                        "finish",
                        Record {
                            m,
                            a,
                            ..Record::default()
                        },
                    );
                }
                Output::Engine(EngineOutput::Reply { message, outcome }) if is_model(*message) => {
                    let (m, a) = (*message, self.attempt_of(*message));
                    if matches!(outcome, Outcome::Ok(_)) {
                        self.add(
                            "release",
                            Record {
                                m,
                                a,
                                ..Record::default()
                            },
                        );
                    }
                    if node == SENDER {
                        let kind = if matches!(outcome, Outcome::Ok(_)) {
                            "reply_arrive"
                        } else {
                            "unknown_arrive"
                        };
                        self.add(
                            kind,
                            Record {
                                m,
                                a,
                                ..Record::default()
                            },
                        );
                    }
                }
                Output::Engine(EngineOutput::Refuse { message, reason }) if is_model(*message) => {
                    let (m, a) = (*message, self.attempt_of(*message));
                    self.refused(c, m, a, reason)?;
                    if node == SENDER {
                        self.refusal_heard(m, a, after.get(&m));
                    }
                }
                Output::Engine(EngineOutput::GaveUp { actor, result }) if actor == ACTOR => {
                    self.gave_up(c, node, *result, after)?;
                }
                Output::Respond { stream, answer } => {
                    let Some(&(m, a)) = self.streams.get(stream) else {
                        continue;
                    };
                    if let Some(answer::Kind::Refused(r)) = &answer.kind
                        && self
                            .arrivals
                            .get(&(m, a))
                            .is_some_and(|x| x.fate == Fate::Reading)
                    {
                        self.refused(c, m, a, &r.refuse_reason())?;
                    }
                    if c.net.answers.contains_key(stream) {
                        self.answer_left(m, a, answer);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    /// What a node said of a message it holds, compared with what the model has for that attempt.
    fn answer_left(&mut self, m: u64, a: u64, left: &Answer) {
        let (st, why, to) = match &left.kind {
            Some(answer::Kind::Ok(_)) => ("reply", "", 0),
            Some(answer::Kind::Unknown(_)) => ("unknown", "", 0),
            Some(answer::Kind::Refused(r)) => {
                let (why, to) = why_of(&r.refuse_reason());
                ("refused", why, to)
            }
            _ => ("", "", 0),
        };
        self.add(
            "answer",
            Record {
                m,
                a,
                st,
                why,
                to,
                ..Record::default()
            },
        );
    }
    /// A node decided this message never runs here.
    fn refused<A: Actor>(
        &mut self,
        c: &Cluster<A>,
        m: u64,
        a: u64,
        reason: &RefuseReason,
    ) -> Result {
        let fate = self.arrivals.get(&(m, a)).map(|x| x.fate);
        if let Some(x) = self.arrivals.get_mut(&(m, a)) {
            x.fate = Fate::Told;
        }
        let base = Record {
            m,
            a,
            ..Record::default()
        };
        match (fate, reason) {
            // Fenced, and the model has moved it already.
            (Some(Fate::Told), _) => {}
            (Some(Fate::RoomWait), RefuseReason::AtCapacity) => self.add("room_out", base),
            (_, RefuseReason::MailboxFull) => self.add("arrive_full", base),
            (_, RefuseReason::LoadFailed) => {
                // Rust claims before the hook fails, and the model does not. The record still names
                // this node afterward, which is an eviction after a claim.
                self.claim_without_a_holder(c);
                self.add("arrive_hook", base);
            }
            (_, RefuseReason::Moved { .. } | RefuseReason::Fenced | RefuseReason::AtCapacity) => {
                let (why, to) = why_of(reason);
                self.add(
                    "arrive",
                    Record {
                        st: "refused",
                        why,
                        to,
                        ..base
                    },
                );
            }
            (_, other) => return Err(format!("a refusal outside the model: {other:?}")),
        }
        Ok(())
    }
    /// The record's epoch rose and no load came of it: Rust claims before a hook fails, and the
    /// model does not. The record still names the node, which is an eviction after a claim.
    fn claim_without_a_holder<A: Actor>(&mut self, c: &Cluster<A>) {
        let (n, epoch) = c.record_now(ACTOR);
        if epoch > self.told_epoch {
            self.told_epoch = epoch;
            self.add(
                "other_claim",
                Record {
                    n,
                    epoch,
                    ..Record::default()
                },
            );
            self.add(
                "evict",
                Record {
                    n,
                    ..Record::default()
                },
            );
        }
    }
    /// The message this node is writing the record for, which came to the table first.
    fn first_reading(&self, node: u64) -> Option<(u64, u64)> {
        let here = self
            .here
            .iter()
            .find(|_| node == SENDER)
            .map(|m| (*m, self.attempt_of(*m)));
        here.or_else(|| {
            self.arrivals
                .iter()
                .filter(|(_, x)| x.node == node && x.fate == Fate::Reading)
                .min_by_key(|(_, x)| x.order)
                .map(|(key, _)| *key)
        })
    }
    fn gave_up<A: Actor>(
        &mut self,
        c: &Cluster<A>,
        node: u64,
        result: GiveUpResult,
        after: &BTreeMap<u64, SendView>,
    ) -> Result {
        let Some((m, a)) = self.first_reading(node) else {
            return Ok(());
        };
        let epoch = c.record_now(ACTOR).1;
        self.add(
            "arrive",
            Record {
                m,
                a,
                st: "giving",
                epoch,
                ..Record::default()
            },
        );
        let base = Record {
            m,
            a,
            ..Record::default()
        };
        match result {
            GiveUpResult::Stored => {
                self.add(
                    "give_up",
                    Record {
                        st: "refused",
                        why: "capacity",
                        ..base
                    },
                );
            }
            GiveUpResult::Changed => {
                self.add("give_up", Record { st: "wire", ..base });
                return Ok(());
            }
            GiveUpResult::Unknown => {
                let w = c.record_now(ACTOR).0 == 0;
                self.add(
                    "give_up_unknown",
                    Record {
                        w,
                        st: "refused",
                        why: "fenced",
                        ..base
                    },
                );
            }
        }
        if let Some(x) = self.arrivals.get_mut(&(m, a)) {
            x.fate = Fate::Told;
        }
        if node == SENDER {
            self.here.remove(&m);
            self.refusal_heard(m, a, after.get(&m));
        }
        Ok(())
    }
    /// A send on this node has an attempt out, with nothing handed to Execution yet.
    fn attempts_here(
        &mut self,
        before: &BTreeMap<u64, SendView>,
        after: &BTreeMap<u64, SendView>,
        log: &[(u64, Output)],
    ) {
        for (&m, y) in after {
            if u64::from(y.attempts) > self.attempt_of(m) && y.target == Some(Target::Here) {
                let a = self.attempt_of(m) + 1;
                self.attempts.insert(m, a);
                self.add(
                    "transmit",
                    Record {
                        m,
                        a,
                        n: SENDER,
                        ..Record::default()
                    },
                );
                self.here.insert(m);
            }
        }
        // It went to this node and ended there in the same step.
        for (node, output) in log {
            if let Output::Finish {
                call,
                result: Err(SendError::NeverRan(NeverRan::Refused(_))),
            } = output
                && *node == SENDER
                && is_model(*call)
                && !after.contains_key(call)
                && before.get(call).is_some_and(|y| {
                    !matches!(y.stage, Stage::Waiting { .. } | Stage::Backoff { .. })
                })
                && !self.here.contains(call)
            {
                let a = self.attempt_of(*call) + 1;
                self.attempts.insert(*call, a);
                self.add(
                    "transmit",
                    Record {
                        m: *call,
                        a,
                        n: SENDER,
                        ..Record::default()
                    },
                );
                self.here.insert(*call);
            }
        }
    }
    /// The table on this node refused a send on this node, which leaves no output: the core takes
    /// its own answer in the same step. What the send does next says what the answer was.
    fn refused_at_the_table(
        &mut self,
        before: &BTreeMap<u64, SendView>,
        after: &BTreeMap<u64, SendView>,
        log: &[(u64, Output)],
    ) {
        let waiting: Vec<u64> = self.here.iter().copied().collect();
        for m in waiting {
            let y = after.get(&m);
            if y.is_some_and(|y| {
                matches!(
                    y.stage,
                    Stage::Waiting {
                        target: Target::Here
                    }
                )
            }) {
                continue;
            }
            self.here.remove(&m);
            let a = self.attempt_of(m);
            let finish = log.iter().find_map(|(_, output)| match output {
                Output::Finish {
                    call,
                    result: Err(SendError::NeverRan(why)),
                } if *call == m => Some(why),
                _ => None,
            });
            let refusals = before.get(&m).map_or(0, |b| b.refusals);
            let (why, to) = match (y, finish) {
                (_, Some(NeverRan::Refused(reason))) => why_of(reason),
                (Some(y), None) if matches!(y.stage, Stage::Placing { .. }) => ("capacity", 0),
                // With no target left, the refusal named this node, and the send looks up again.
                (Some(y), None) if y.refusals > refusals => match peer_of(y.target.as_ref()) {
                    0 => ("moved", SENDER),
                    node => ("moved", node),
                },
                _ => ("fenced", 0),
            };
            self.add(
                "arrive",
                Record {
                    m,
                    a,
                    st: "refused",
                    why,
                    to,
                    ..Record::default()
                },
            );
            self.refusal_heard(m, a, y);
        }
    }
    fn finished(&mut self, m: u64, result: &std::result::Result<Vec<u8>, SendError>) {
        let retries = self.retries.get(&m).copied().unwrap_or(0);
        if matches!(result, Err(SendError::NeverRan(NeverRan::BudgetUsed))) && retries < RETRY_LIMIT
        {
            // The model paid for one more delay. Rust saw that it would pass the budget.
            self.add(
                "budget_end",
                Record {
                    m,
                    ..Record::default()
                },
            );
        }
        let outcome = match result {
            Ok(_) => "ok",
            Err(SendError::NeverRan(_)) => "neverRan",
            Err(_) => "unknown",
        };
        self.add(
            "finished",
            Record {
                m,
                outcome,
                ..Record::default()
            },
        );
    }
    /// This node holds the actor under this epoch, as Execution says.
    fn claimed(&mut self, node: u64, epoch: u64) {
        let waiting: Vec<(u64, u64)> = self.pending_on(node, Fate::Pending);
        let first_claim = self.holding.get(&node).copied().unwrap_or(0) != epoch;
        if first_claim && waiting.is_empty() {
            self.add(
                "other_claim",
                Record {
                    n: node,
                    epoch,
                    ..Record::default()
                },
            );
        }
        self.holding.insert(node, epoch);
        self.told_epoch = self.told_epoch.max(epoch);
        for (m, a) in waiting {
            self.add(
                "arrive",
                Record {
                    m,
                    a,
                    st: "box",
                    epoch,
                    ..Record::default()
                },
            );
            if let Some(x) = self.arrivals.get_mut(&(m, a)) {
                x.fate = Fate::Told;
            }
        }
    }
    fn pending_on(&self, node: u64, fate: Fate) -> Vec<(u64, u64)> {
        let mut found: Vec<((u64, u64), usize)> = self
            .arrivals
            .iter()
            .filter(|(_, x)| x.node == node && x.fate == fate)
            .map(|(key, x)| (*key, x.order))
            .collect();
        found.sort_by_key(|(_, order)| *order);
        found.into_iter().map(|(key, _)| key).collect()
    }
    /// What each node's Execution shows now.
    /// A lease that has run out, read the way any other node reads it.
    fn lease_gone<A: Actor>(c: &Cluster<A>, node: u64) -> bool {
        let now = c.nodes.get(&SENDER).map_or(0, |h| h.now().wall_ms);
        c.bucket
            .peek::<Lease>(&lease_key(node))
            .is_none_or(|lease| lease.expires_ms <= now)
    }
    fn leases_ran_out<A: Actor>(&mut self, c: &Cluster<A>) {
        let lapsing: Vec<u64> = self.lapsing.iter().copied().collect();
        for n in lapsing {
            if Self::lease_gone(c, n) {
                self.lapsing.remove(&n);
                self.add(
                    "lapse",
                    Record {
                        n,
                        ..Record::default()
                    },
                );
            }
        }
        let dying: Vec<u64> = self.dying.iter().copied().collect();
        for n in dying {
            if Self::lease_gone(c, n) {
                self.dying.remove(&n);
                self.lapsing.remove(&n);
                self.down.insert(n);
                self.conns.remove(&n);
                self.holding.insert(n, 0);
                self.arrivals.retain(|_, x| x.node != n);
                self.add(
                    "crash",
                    Record {
                        n,
                        ..Record::default()
                    },
                );
            }
        }
    }
    fn look_at_nodes<A: Actor>(&mut self, c: &Cluster<A>) {
        self.leases_ran_out(c);
        let (holder, epoch) = c.record_now(ACTOR);
        if epoch > self.told_epoch
            && c.engine(holder).is_none_or(|e| {
                e.execution()
                    .view(ACTOR)
                    .is_none_or(|v| v.stage == ExecStage::Waiting)
            })
        {
            self.claim_without_a_holder(c);
        }
        for node in NODES {
            let Some(engine) = c.engine(node) else {
                continue;
            };
            let core = engine.execution();
            let view = core.view(ACTOR);
            let waiting_for_room = view.as_ref().is_some_and(|v| v.waiting_for_room);
            for (m, a) in self.pending_on(node, Fate::RoomWait) {
                if !waiting_for_room {
                    // It got room. Whatever Execution has done with that room since, the wait ended
                    // because there was some.
                    if !self.room.get(&node).copied().unwrap_or(true) {
                        self.add(
                            "set_room",
                            Record {
                                n: node,
                                ..Record::default()
                            },
                        );
                        self.room.insert(node, true);
                    }
                    self.add(
                        "room_freed",
                        Record {
                            m,
                            a,
                            ..Record::default()
                        },
                    );
                    if let Some(x) = self.arrivals.get_mut(&(m, a)) {
                        x.fate = Fate::Pending;
                    }
                }
            }
            let pending = self.pending_on(node, Fate::Pending);
            if waiting_for_room {
                for (m, a) in &pending {
                    self.add(
                        "arrive",
                        Record {
                            m: *m,
                            a: *a,
                            st: "roomwait",
                            ..Record::default()
                        },
                    );
                    if let Some(x) = self.arrivals.get_mut(&(*m, *a)) {
                        x.fate = Fate::RoomWait;
                    }
                }
            }
            match &view {
                Some(v) if v.stage == ExecStage::Ready => {
                    if let Some(activation) = &v.activation {
                        self.claimed(node, activation.epoch);
                    }
                }
                None if self.holding.get(&node).copied().unwrap_or(0) != 0 => {
                    // An unload leaves the record as it was, and a lost actor does not.
                    let held = self.holding.get(&node).copied().unwrap_or(0);
                    let kind = if c.record_now(ACTOR) == (node, held) {
                        "evict"
                    } else {
                        "fence"
                    };
                    self.add(
                        kind,
                        Record {
                            n: node,
                            ..Record::default()
                        },
                    );
                    self.holding.insert(node, 0);
                }
                _ => {}
            }
            // A message on its way into Execution has what room there was, so room changes after it.
            if self.pending_on(node, Fate::Pending).is_empty() {
                let room = core.has_room();
                if self.room.get(&node) != Some(&room) {
                    self.add(
                        "set_room",
                        Record {
                            n: node,
                            ..Record::default()
                        },
                    );
                    self.room.insert(node, room);
                }
            }
        }
    }
}

fn why_of(reason: &RefuseReason) -> (&'static str, u64) {
    match reason {
        RefuseReason::Moved { node, .. } => ("moved", *node),
        RefuseReason::Fenced => ("fenced", 0),
        RefuseReason::AtCapacity => ("capacity", 0),
        RefuseReason::MailboxFull => ("full", 0),
        RefuseReason::LoadFailed => ("hook", 0),
        _ => ("other", 0),
    }
}

impl<A: Actor> Cluster<A> {
    /// The record as it stands in the bucket: the node it names, and its epoch.
    #[must_use]
    pub fn record_now(&self, actor: &str) -> (u64, u64) {
        self.bucket
            .peek::<Owner>(&owner_key(actor))
            .map_or((0, 0), |o| (o.holder.map_or(0, |p| p.node), o.epoch))
    }
    #[must_use]
    pub fn messaging_core(&self, node: u64) -> Option<&temperd_messaging::core::Messaging> {
        Some(self.nodes.get(&node)?.node.router()?.messaging())
    }
}

// ---- Tours ----

/// How a send asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asks {
    Caller,
    NoWaiter,
    Budget,
}

/// A tour's picture of the world, from the steps it took. It only decides what to do next.
struct Tour {
    rng: Schedule,
    foreign: u64,
    sent: u64,
    down: BTreeSet<u64>,
    lapsed: BTreeSet<u64>,
    stopped: BTreeSet<u64>,
    /// Handlers holding a node full, by node.
    fillers: BTreeMap<u64, Vec<u64>>,
    /// Handlers in the way on the actor's own node.
    blockers: BTreeMap<u64, Vec<u64>>,
    /// The next load on this node fails.
    fail_hook: Option<u64>,
    /// The next give-up on this node ends unknown, after its write landed or did not.
    give_up_fails: Option<(u64, bool)>,
    /// A crash left the model without a route that Rust still has.
    no_more_sends: bool,
    /// A lookup named this node, so the model holds a route to it. Rust keeps no such route, and a
    /// later send of its own looks up, which has to find the same thing.
    named_here: bool,
}

impl Tour {
    fn new(c: &mut Cluster, seed: u64) -> Result<Self> {
        c.step(Step::Configure(Tuning {
            peers_look_dead: false,
            ..Tuning::MODEL
        }))?;
        c.step(Step::UseEngine(ExecTuning {
            mailbox_limit: 1,
            loaded_limit: LOADED_LIMIT,
            loading_limit: LOADED_LIMIT,
            room_wait_ms: ROOM_WAIT_MS,
            room_waiters: 1_024,
            idle_ms: IDLE_MS,
            close_retry_ms: 0,
            hook_limit_ms: 1 << 40,
            log_limit_frames: 1 << 40,
            scanner: false,
            wake_limit: None,
            scan_ms: None,
            seam: false,
            start_after_snapshot: false,
            waits_for_its_lease: false,
        }))?;
        c.step(Step::UseRouter(Some(MessagingTuning {
            refusal_limit: 3,
            open_limit: 2,
            handler_budget_ms: BUDGET_MS,
            first_delay_ms: 100,
            most_delay_ms: 2_000,
            lease_copy_ms: 0,
            // Longer than a lease, so a tour says when an open ends.
            open_ms: 60_000,
            ..MessagingTuning::default()
        })))?;
        let mut tour = Self {
            rng: Schedule::seeded(seed),
            foreign: FOREIGN,
            sent: 0,
            down: BTreeSet::new(),
            lapsed: BTreeSet::new(),
            stopped: BTreeSet::new(),
            fillers: BTreeMap::new(),
            blockers: BTreeMap::new(),
            fail_hook: None,
            give_up_fails: None,
            no_more_sends: false,
            named_here: false,
        };
        for node in NODES {
            c.step(Step::Boot(node))?;
        }
        tour.settle(c)?;
        Ok(tour)
    }
    fn up(&self, c: &Cluster, node: u64) -> bool {
        c.booted(node)
            && !self.down.contains(&node)
            && !self.lapsed.contains(&node)
            && !self.stopped.contains(&node)
    }
    /// Steps a real node takes with no one's say: the bucket, and everything but a handler's work.
    fn background(&self, c: &Cluster) -> Vec<Step> {
        let mut steps = c.io_steps();
        for node in NODES {
            for step in c.executor_steps(node) {
                let keep = match &step {
                    Step::Poll(n, w) | Step::Unblock(n, w) | Step::Wake(n, w) => {
                        c.task_message(*n, *w).is_none()
                    }
                    Step::Work(n, w) => !matches!(
                        c.job_kind(*n, *w),
                        Some(JobKind::Commit | JobKind::Rollback)
                    ),
                    Step::Report(n, w) => !matches!(
                        c.next_report(*n, *w),
                        Some(
                            Done::Returned { .. }
                                | Done::Committed { .. }
                                | Done::CommitFailed { .. }
                                | Done::RolledBack { .. }
                                | Done::RollbackFailed { .. }
                        )
                    ),
                    _ => false,
                };
                if keep {
                    steps.push(step);
                }
            }
        }
        steps
    }
    /// The record's write, or a read of it for the same give-up, that has to fail.
    fn give_up_failure(&self, c: &Cluster) -> Option<Step> {
        let (node, lands) = self.give_up_fails?;
        let key = owner_key(ACTOR);
        for (id, operation, done) in c.operations() {
            if id.process().node != node || matches!(id, IoId::Messaging(_)) {
                continue;
            }
            match operation {
                Operation::Put { key: k, .. } if *k == key => {
                    return Some(match (lands, done) {
                        (true, false) => Step::Apply(id),
                        (true, true) => Step::Lose(id),
                        (false, _) => Step::Drop(id),
                    });
                }
                Operation::Get { key: k } if *k == key && !done => return Some(Step::Drop(id)),
                _ => {}
            }
        }
        None
    }
    fn settle(&mut self, c: &mut Cluster) -> Result {
        for _ in 0..50_000 {
            if let Some(step) = self.give_up_failure(c) {
                c.step(step)?;
                continue;
            }
            if let Some(node) = self.fail_hook {
                let hook = c.outstanding(node).tasks.into_iter().find(|w| {
                    c.task_message(node, *w).is_none()
                        && !c.task_cancelled(node, *w)
                        && c.task_actor(node, *w).as_deref() == Some(ACTOR)
                });
                if let Some(work) = hook {
                    self.fail_hook = None;
                    c.step(Step::FailHook(node, work))?;
                    continue;
                }
            }
            let options = self.background(c);
            if options.is_empty() {
                // A close goes on at a timer, and it is one step to the model.
                let closing = NODES.into_iter().find(|n| {
                    self.up(c, *n)
                        && c.engine(*n)
                            .and_then(|e| e.execution().view(ACTOR))
                            .is_some_and(|v| v.stage == ExecStage::Closing)
                });
                let Some(node) = closing else {
                    return Ok(());
                };
                c.step(Step::Timer(node))?;
                continue;
            }
            let step = options[self.rng.choose(options.len())].clone();
            c.step(step)?;
        }
        Err("the tour did not settle".into())
    }
    fn handler_steps(&self, c: &Cluster) -> Vec<Step> {
        let mut steps = vec![];
        for node in NODES {
            for step in c.executor_steps(node) {
                let keep = match &step {
                    Step::Poll(n, w) | Step::Unblock(n, w) => c.task_message(*n, *w).is_some(),
                    Step::Work(n, w) => matches!(
                        c.job_kind(*n, *w),
                        Some(JobKind::Commit | JobKind::Rollback)
                    ),
                    Step::Report(n, w) => matches!(
                        c.next_report(*n, *w),
                        Some(
                            Done::Returned { .. }
                                | Done::Committed { .. }
                                | Done::CommitFailed { .. }
                                | Done::RolledBack { .. }
                                | Done::RollbackFailed { .. }
                        )
                    ),
                    _ => false,
                };
                if keep {
                    steps.push(step);
                }
            }
        }
        steps
    }
    /// Frames and answers that can move, to nodes that can read them.
    fn net_steps(&self, c: &Cluster) -> Vec<Step> {
        c.net_steps()
            .into_iter()
            .filter(|step| match step {
                Step::NetOpen(..) | Step::NetAnswer(_) => true,
                Step::NetCarry(frame) => c
                    .net
                    .frames
                    .get(frame)
                    .is_some_and(|f| self.up(c, f.to.node)),
                _ => false,
            })
            .collect()
    }
    fn tick(&mut self, c: &mut Cluster, ms: u64, skip: Option<u64>) -> Result {
        let mut left = ms;
        while left > 0 {
            let slice = left.min(250);
            left -= slice;
            c.step(Step::Advance(slice))?;
            for node in NODES {
                if self.up(c, node) && Some(node) != skip {
                    c.step(Step::Timer(node))?;
                }
            }
            self.settle(c)?;
        }
        Ok(())
    }
    /// The record's holder is gone by what a lookup would read now, or there is none.
    fn claimable(&self, c: &Cluster, node: u64) -> bool {
        let (holder, _) = c.record_now(ACTOR);
        holder == 0
            || holder == node
            || self.down.contains(&holder)
            || self.lapsed.contains(&holder)
            || self.stopped.contains(&holder)
    }
    /// What a lookup would name now.
    fn named_now(&self, c: &Cluster) -> u64 {
        let (holder, _) = c.record_now(ACTOR);
        if holder == 0 || holder == SENDER || !self.up(c, holder) {
            SENDER
        } else {
            holder
        }
    }
    fn holds(c: &Cluster, node: u64) -> bool {
        c.engine(node).is_some_and(|e| e.execution().holds(ACTOR))
    }
    fn nobody_full(&self) -> bool {
        self.fillers.is_empty()
    }
    fn everyone_up(&self, c: &Cluster) -> bool {
        NODES.iter().all(|n| self.up(c, *n))
    }

    // ---- Things a tour can do ----

    fn send(&mut self, c: &mut Cluster, asks: Asks) -> Result {
        self.sent += 1;
        let (has_caller, retry_ms) = match asks {
            Asks::Caller => (true, None),
            Asks::NoWaiter => (false, None),
            Asks::Budget => (true, Some(BUDGET_MS)),
        };
        c.step(Step::Send {
            node: SENDER,
            actor: ACTOR.into(),
            id: self.sent,
            program: vec![Op::Write],
            limit_ms: None,
            wait_ms: None,
            has_caller,
            retry_ms,
        })?;
        self.settle(c)
    }
    fn can_send(&self, c: &Cluster) -> bool {
        self.sent < 2
            && !self.no_more_sends
            && (!self.named_here || Self::holds(c, SENDER) || self.named_now(c) == SENDER)
    }
    fn foreign_send(
        &mut self,
        c: &mut Cluster,
        node: u64,
        actor: &str,
        program: Vec<Op>,
    ) -> Result<u64> {
        self.foreign += 1;
        let id = self.foreign;
        c.step(Step::Send {
            node,
            actor: actor.into(),
            id,
            program,
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms: None,
        })?;
        self.settle(c)?;
        Ok(id)
    }
    /// Another sender's message loads the actor on this node.
    fn other_claim(&mut self, c: &mut Cluster, node: u64) -> Result {
        self.foreign_send(c, node, ACTOR, vec![Op::Write])?;
        Ok(())
    }
    fn can_claim(&self, c: &Cluster, node: u64) -> bool {
        self.up(c, node)
            && !Self::holds(c, node)
            && self.claimable(c, node)
            && c.engine(node).is_some_and(|e| e.execution().has_room())
    }
    /// Run this handler until it waits on its outside call, or ends.
    fn run_handler(&mut self, c: &mut Cluster, node: u64, id: u64) -> Result {
        for _ in 0..1_000 {
            let work = c
                .outstanding(node)
                .tasks
                .into_iter()
                .find(|w| c.task_message(node, *w) == Some(id) && c.task_runnable(node, *w));
            let Some(work) = work else {
                return Ok(());
            };
            c.step(Step::Poll(node, work))?;
            self.settle(c)?;
        }
        Err("a handler did not stop".into())
    }
    /// Two handlers that wait on an outside call fill a node, and a lease says so once it renews.
    fn fill(&mut self, c: &mut Cluster, node: u64) -> Result {
        let mut ids = vec![];
        for _ in 0..LOADED_LIMIT {
            let actor = format!("filler-{}", self.foreign);
            let id = self.foreign_send(c, node, &actor, vec![Op::Await])?;
            self.run_handler(c, node, id)?;
            ids.push(id);
        }
        self.fillers.insert(node, ids);
        self.tick(c, RENEW_MS + 1, None)
    }
    fn can_fill(&self, c: &Cluster, node: u64) -> bool {
        self.everyone_up(c)
            && !self.fillers.contains_key(&node)
            && c.engine(node)
                .is_some_and(|e| e.execution().actors().next().is_none())
    }
    /// The handlers end and unload, and a lease says so.
    fn free(&mut self, c: &mut Cluster, node: u64) -> Result {
        let ids = self.fillers.remove(&node).unwrap_or_default();
        self.wake(c, node, &ids)?;
        self.tick(c, IDLE_MS + 1, None)
    }
    fn wake(&mut self, c: &mut Cluster, node: u64, ids: &[u64]) -> Result {
        for id in ids {
            let work = c
                .outstanding(node)
                .tasks
                .into_iter()
                .find(|w| c.task_message(node, *w) == Some(*id));
            if let Some(work) =
                work.filter(|w| !c.task_cancelled(node, *w) && !c.task_runnable(node, *w))
            {
                c.step(Step::Wake(node, work))?;
                self.run_handler(c, node, *id)?;
                // Whatever else has work on this node gets it done too.
                for _ in 0..1_000 {
                    let Some(step) = self.handler_steps(c).into_iter().find(|s| {
                        matches!(s, Step::Poll(n, _) | Step::Report(n, _) | Step::Work(n, _) if *n == node)
                    }) else {
                        break;
                    };
                    c.step(step)?;
                    self.settle(c)?;
                }
            }
        }
        Ok(())
    }
    /// Handlers on the actor's own node leave its mailbox full.
    fn block_mailbox(&mut self, c: &mut Cluster, node: u64) -> Result {
        let mut ids = vec![];
        for _ in 0..2 {
            let id = self.foreign_send(c, node, ACTOR, vec![Op::Await])?;
            self.run_handler(c, node, id)?;
            ids.push(id);
        }
        self.blockers.insert(node, ids);
        Ok(())
    }
    fn unblock_mailbox(&mut self, c: &mut Cluster, node: u64) -> Result {
        let ids = self.blockers.remove(&node).unwrap_or_default();
        self.wake(c, node, &ids)
    }
    fn lapse(&mut self, c: &mut Cluster, node: u64) -> Result {
        c.step(Step::Pause(node))?;
        self.lapsed.insert(node);
        self.tick(c, LEASE_MS + 1, None)
    }
    fn crash(&mut self, c: &mut Cluster, node: u64) -> Result {
        let connected = c
            .messaging_core(SENDER)
            .is_some_and(|core| core.connected(node));
        let stale_route = c
            .messaging_core(SENDER)
            .and_then(|core| core.route(ACTOR).cloned())
            .is_some_and(|t| peer_of(Some(&t)) == node);
        if stale_route && !connected {
            self.no_more_sends = true;
        }
        c.step(Step::Crash(node))?;
        self.down.insert(node);
        self.lapsed.remove(&node);
        self.stopped.remove(&node);
        self.blockers.remove(&node);
        if connected {
            c.step(Step::NetBreak(SENDER, node))?;
        }
        let lost: Vec<u64> = c
            .net
            .frames
            .iter()
            .filter(|(_, f)| f.to.node == node && f.link.0 == SENDER)
            .map(|(id, _)| *id)
            .collect();
        for frame in lost {
            if c.net.frames_on_broken().any(|f| f == frame) {
                c.step(Step::NetLose(frame))?;
            }
        }
        self.settle(c)?;
        self.tick(c, LEASE_MS + 1, None)
    }
    fn can_crash(&self, c: &Cluster, node: u64) -> bool {
        node != SENDER && c.booted(node) && !self.down.contains(&node) && self.nobody_full()
    }
    fn restart(&mut self, c: &mut Cluster, node: u64) -> Result {
        c.step(Step::Boot(node))?;
        self.down.remove(&node);
        self.settle(c)
    }
    /// A node whose lease ran out while it stood still runs again, and hears that it lost the lease.
    fn fence(&mut self, c: &mut Cluster, node: u64) -> Result {
        c.step(Step::Resume(node))?;
        self.lapsed.remove(&node);
        self.stopped.insert(node);
        self.tick(c, LEASE_MS + 1, Some(node))?;
        c.step(Step::Timer(node))?;
        self.settle(c)
    }
    fn can_fence(&self, c: &Cluster, node: u64) -> bool {
        let (holder, epoch) = c.record_now(ACTOR);
        let holds = c
            .engine(node)
            .and_then(|e| e.execution().view(ACTOR))
            .and_then(|v| v.activation)
            .map_or(0, |a| a.epoch);
        self.lapsed.contains(&node) && (holds == 0 || holder != node || epoch != holds)
    }
    /// A break, and each frame on it either was read first or was not.
    fn break_conn(&mut self, c: &mut Cluster, node: u64) -> Result {
        c.step(Step::NetBreak(SENDER, node))?;
        let lost: Vec<u64> = c
            .net
            .frames_on_broken()
            .filter(|f| c.net.frames.get(f).is_some_and(|x| x.to.node == node))
            .collect();
        for frame in lost {
            if self.rng.choose(2) == 0 {
                c.step(Step::NetLose(frame))?;
            } else if self.up(c, node) {
                c.step(Step::NetCarry(frame))?;
            } else {
                c.step(Step::NetLose(frame))?;
            }
        }
        self.settle(c)
    }
    fn connected_to(c: &Cluster, node: u64) -> bool {
        c.messaging_core(SENDER)
            .is_some_and(|core| core.connected(node))
    }
    fn holder(c: &Cluster) -> Option<u64> {
        NODES.into_iter().find(|n| {
            c.engine(*n)
                .and_then(|e| e.execution().view(ACTOR))
                .is_some_and(|v| v.stage == ExecStage::Ready)
        })
    }
    fn one_of(&mut self, steps: &[Step]) -> Option<Step> {
        (!steps.is_empty()).then(|| steps[self.rng.choose(steps.len())].clone())
    }
    /// One choice of the walk.
    fn act(&mut self, c: &mut Cluster, may_send: bool) -> Result {
        let node = 1 + self.rng.choose(3) as u64;
        let roll = self.rng.choose(100);
        match roll {
            0..=24 => {
                let steps = self.net_steps(c);
                if let Some(step) = self.one_of(&steps) {
                    c.step(step)?;
                }
            }
            25..=49 => {
                let steps = self.handler_steps(c);
                if let Some(step) = self.one_of(&steps) {
                    c.step(step)?;
                }
            }
            50..=59 if may_send && self.can_send(c) => {
                let asks = match self.rng.choose(3) {
                    0 => Asks::Caller,
                    1 => Asks::NoWaiter,
                    _ => Asks::Budget,
                };
                self.send(c, asks)?;
            }
            60..=63 => {
                let steps: Vec<Step> = c
                    .net_steps()
                    .into_iter()
                    .filter_map(|s| match s {
                        Step::NetOpen(from, to) => Some(Step::NetRefuseOpen(from, to)),
                        _ => None,
                    })
                    .collect();
                if let Some(step) = self.one_of(&steps) {
                    c.step(step)?;
                }
            }
            64..=66 if node != SENDER && Self::connected_to(c, node) => self.break_conn(c, node)?,
            67..=72 => self.tick(c, 100, None)?,
            73..=75 if node != SENDER && self.up(c, node) && self.nobody_full() => {
                self.lapse(c, node)?;
            }
            76..=78 if self.can_crash(c, node) => self.crash(c, node)?,
            79..=82 if self.down.contains(&node) => self.restart(c, node)?,
            83..=84 if self.can_fence(c, node) => self.fence(c, node)?,
            85..=88 if self.can_claim(c, node) => self.other_claim(c, node)?,
            89..=90 if self.can_fill(c, node) => self.fill(c, node)?,
            91..=92 if self.fillers.contains_key(&node) => self.free(c, node)?,
            93..=94 => self.tick(c, IDLE_MS + 1, None)?,
            95 => {
                if let Some(holder) = Self::holder(c)
                    && !self.blockers.contains_key(&holder)
                    && self.up(c, holder)
                {
                    self.block_mailbox(c, holder)?;
                }
            }
            96 if self.blockers.contains_key(&node) => self.unblock_mailbox(c, node)?,
            97 if self.can_claim(c, node) => self.fail_hook = Some(node),
            _ => {}
        }
        self.settle(c)
    }
    fn looked_here(&mut self, c: &Cluster) {
        if self.named_now(c) == SENDER && self.sent > 0 {
            self.named_here = true;
        }
    }
}

/// A seeded walk through what the model can express.
pub fn messaging_tour(c: &mut Cluster, seed: u64) -> Result {
    const STEPS: usize = 400;
    let mut tour = Tour::new(c, seed)?;
    let quiet = seed % 11;
    for i in 0..STEPS {
        tour.looked_here(c);
        if c.record_now(ACTOR).1 >= LAST_EPOCH {
            break;
        }
        if tour.sent == 2 && c.sends.unfinished().iter().all(|id| !is_model(*id)) {
            break;
        }
        tour.act(c, i >= quiet as usize)?;
    }
    Ok(())
}

impl Tour {
    /// Frames move, and answers, and handlers run, until none can.
    fn drive(&mut self, c: &mut Cluster) -> Result {
        for _ in 0..10_000 {
            let mut steps = self.net_steps(c);
            steps.extend(self.handler_steps(c));
            let Some(step) = self.one_of(&steps) else {
                return Ok(());
            };
            c.step(step)?;
            self.settle(c)?;
        }
        Err("a schedule did not end".into())
    }
    /// Handlers run, and nothing crosses the network.
    fn run_handlers(&mut self, c: &mut Cluster) -> Result {
        for _ in 0..10_000 {
            let steps = self.handler_steps(c);
            let Some(step) = self.one_of(&steps) else {
                return Ok(());
            };
            c.step(step)?;
            self.settle(c)?;
        }
        Err("a handler did not end".into())
    }
    /// Connections open and frames arrive, with no answer or handler moving.
    fn open_and_carry(&mut self, c: &mut Cluster) -> Result {
        for _ in 0..1_000 {
            let step = self
                .net_steps(c)
                .into_iter()
                .find(|s| matches!(s, Step::NetOpen(..) | Step::NetCarry(_)));
            let Some(step) = step else {
                return Ok(());
            };
            c.step(step)?;
            self.settle(c)?;
        }
        Err("frames did not end".into())
    }
    /// Connections open, so a frame is on its way.
    fn open(&mut self, c: &mut Cluster) -> Result {
        for _ in 0..100 {
            let step = self
                .net_steps(c)
                .into_iter()
                .find(|s| matches!(s, Step::NetOpen(..)));
            let Some(step) = step else {
                return Ok(());
            };
            c.step(step)?;
            self.settle(c)?;
        }
        Err("opens did not end".into())
    }
    fn refuse_opens(&mut self, c: &mut Cluster) -> Result {
        for _ in 0..100 {
            let step = c.net_steps().into_iter().find_map(|s| match s {
                Step::NetOpen(from, to) => Some(Step::NetRefuseOpen(from, to)),
                _ => None,
            });
            let Some(step) = step else {
                return Ok(());
            };
            c.step(step)?;
            self.settle(c)?;
        }
        Err("opens did not end".into())
    }
    fn send_with_wait(&mut self, c: &mut Cluster, wait_ms: u64) -> Result {
        self.sent += 1;
        c.step(Step::Send {
            node: SENDER,
            actor: ACTOR.into(),
            id: self.sent,
            program: vec![Op::Write],
            limit_ms: None,
            wait_ms: Some(wait_ms),
            has_caller: true,
            retry_ms: None,
        })?;
        self.settle(c)
    }
    /// The connection breaks, and each frame on it either was lost or arrives after all.
    fn break_and(&mut self, c: &mut Cluster, node: u64, lost: bool) -> Result {
        c.step(Step::NetBreak(SENDER, node))?;
        let frames: Vec<u64> = c
            .net
            .frames_on_broken()
            .filter(|f| c.net.frames.get(f).is_some_and(|x| x.to.node == node))
            .collect();
        for frame in frames {
            c.step(if lost {
                Step::NetLose(frame)
            } else {
                Step::NetCarry(frame)
            })?;
        }
        self.settle(c)
    }
    /// The actor loads on this node and goes idle.
    fn loaded_on(&mut self, c: &mut Cluster, node: u64) -> Result {
        self.other_claim(c, node)?;
        self.run_handlers(c)
    }
    /// The actor has unloaded here, the record names this node, and the node is full.
    fn full_and_named(&mut self, c: &mut Cluster, node: u64) -> Result {
        self.loaded_on(c, node)?;
        self.tick(c, IDLE_MS + 1, None)?;
        self.fill(c, node)
    }
}

/// The written schedules, one for each path a seeded walk reaches seldom.
pub fn messaging_schedule(c: &mut Cluster, name: &str) -> Result {
    let mut t = Tour::new(c, 1)?;
    match name {
        "reply" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.drive(c)?;
            t.send(c, Asks::NoWaiter)?;
            t.drive(c)
        }
        "here" => {
            t.send(c, Asks::Caller)?;
            t.drive(c)?;
            t.tick(c, IDLE_MS + 1, None)?;
            t.send(c, Asks::Budget)?;
            t.drive(c)
        }
        "moved" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.send(c, Asks::NoWaiter)?;
            t.crash(c, 2)?;
            t.loaded_on(c, 1)?;
            t.restart(c, 2)?;
            t.drive(c)
        }
        "crash-running" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.open_and_carry(c)?;
            t.crash(c, 2)?;
            t.restart(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.drive(c)
        }
        "break-lost" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.open(c)?;
            t.break_and(c, 2, true)?;
            t.send(c, Asks::NoWaiter)?;
            t.drive(c)
        }
        "break-read" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.open(c)?;
            t.break_and(c, 2, false)?;
            t.drive(c)
        }
        "open-fails-caller" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.refuse_opens(c)?;
            t.drive(c)
        }
        "open-fails-budget" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::NoWaiter)?;
            for _ in 0..6 {
                t.refuse_opens(c)?;
                t.tick(c, 100, None)?;
            }
            t.drive(c)
        }
        "fence" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.send(c, Asks::NoWaiter)?;
            t.open_and_carry(c)?;
            t.lapse(c, 2)?;
            t.loaded_on(c, 1)?;
            t.fence(c, 2)?;
            t.drive(c)?;
            t.crash(c, 2)?;
            t.restart(c, 2)?;
            t.drive(c)
        }
        "late-check" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.open_and_carry(c)?;
            t.lapse(c, 2)?;
            t.loaded_on(c, 1)?;
            c.step(Step::Resume(2))?;
            t.lapsed.remove(&2);
            t.stopped.insert(2);
            t.settle(c)?;
            t.run_handlers(c)?;
            t.drive(c)
        }
        "pick" => {
            t.fill(c, 3)?;
            t.send(c, Asks::Caller)?;
            t.drive(c)
        }
        "give-up" => {
            t.full_and_named(c, 2)?;
            t.send(c, Asks::NoWaiter)?;
            t.drive(c)
        }
        "give-up-unknown-landed" => {
            t.full_and_named(c, 2)?;
            t.give_up_fails = Some((2, true));
            t.send(c, Asks::Caller)?;
            t.drive(c)
        }
        "give-up-unknown-lost" => {
            t.full_and_named(c, 2)?;
            t.give_up_fails = Some((2, false));
            t.send(c, Asks::Budget)?;
            t.drive(c)
        }
        "room-freed" => {
            t.fill(c, 1)?;
            t.fill(c, 2)?;
            t.fill(c, 3)?;
            t.send(c, Asks::NoWaiter)?;
            t.drive(c)?;
            t.free(c, 3)?;
            t.drive(c)
        }
        "room-out" => {
            t.fill(c, 1)?;
            t.fill(c, 2)?;
            t.fill(c, 3)?;
            t.send(c, Asks::NoWaiter)?;
            t.drive(c)?;
            t.tick(c, ROOM_WAIT_MS + 1, None)?;
            t.drive(c)
        }
        "mailbox" => {
            t.loaded_on(c, 2)?;
            t.block_mailbox(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.drive(c)?;
            t.send(c, Asks::Budget)?;
            t.drive(c)?;
            t.unblock_mailbox(c, 2)?;
            t.tick(c, 100, None)?;
            t.drive(c)
        }
        "hook" => {
            t.fail_hook = Some(SENDER);
            t.send(c, Asks::Caller)?;
            t.drive(c)?;
            t.send(c, Asks::Caller)?;
            t.drive(c)
        }
        "wait-limit" => {
            t.loaded_on(c, 2)?;
            t.send_with_wait(c, 1_000)?;
            t.open_and_carry(c)?;
            t.tick(c, 1_001, None)?;
            t.drive(c)
        }
        "refusal-limit" => {
            t.loaded_on(c, 2)?;
            t.send(c, Asks::Caller)?;
            t.crash(c, 2)?;
            t.loaded_on(c, 1)?;
            t.restart(c, 2)?;
            t.open_and_carry(c)?;
            let answers: Vec<Step> = t.net_steps(c);
            for step in answers {
                c.step(step)?;
            }
            t.settle(c)?;
            t.crash(c, 1)?;
            t.loaded_on(c, 2)?;
            t.restart(c, 1)?;
            t.open_and_carry(c)?;
            let answers: Vec<Step> = t.net_steps(c);
            for step in answers {
                c.step(step)?;
            }
            t.settle(c)?;
            t.tick(c, IDLE_MS + 1, None)?;
            t.fill(c, 2)?;
            t.drive(c)
        }
        other => Err(format!("no schedule named {other}")),
    }
}
