//! Make three real Messaging cores follow `models/messaging_mbt.qnt`, and compare after each step.
//!
//! The model names what happens, and this turns each name into events. The rest of the world, which
//! is the bucket and Execution, answers from the model's state: a read returns the record the model
//! holds, and `Local` says what the model says of the node. Execution has its own model and its own
//! driver, so here it is only a source of answers.
//!
//! Rust does some things by itself in one step, where the model takes a step for each. So the two
//! are compared only at states where the model has nothing forced left to do.
use super::mbt::equal;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temperd_execution::{MessageId, Outcome, RefuseReason};
use temperd_messaging::core::{Effect, Event, Messaging, Stage, Target};
use temperd_messaging::wire::{Answer, Envelope, answer};
use temperd_messaging::{Config, GiveUpResult, Local, SendError, WireId};
use temperd_ownership::store::{Operation, Response};
use temperd_ownership::{Lease, Now, Owner, Process, RequestId, lease_key, owner_key};

type Result<T = ()> = std::result::Result<T, String>;

const ACTOR: &str = "a";
const SENDER: u64 = 3;
const NODES: [u64; 3] = [1, 2, 3];
/// The model's `MAX_EPOCH`, past which a node has no room to claim.
const MAX_EPOCH: u64 = 6;
/// A budget that pays for the model's two waits and no third: 100 ms, then 200 ms, then 400 ms.
const BUDGET_MS: u64 = 300;
const LOADED_LIMIT: usize = 2;
/// Far enough off that only the model's `waitLimit` reaches it.
const WAIT_MS: u64 = 1_000_000;

#[derive(Deserialize, Debug, Clone)]
struct Driver {
    name: String,
    m: u64,
    a: u64,
    n: u64,
    w: bool,
    forced: bool,
}
#[derive(Deserialize, Debug)]
struct Frame {
    driver: Driver,
    s: State,
}
#[derive(Deserialize, Debug)]
struct State {
    owner: u64,
    epoch: u64,
    leased: BTreeMap<u64, bool>,
    holds: BTreeMap<u64, u64>,
    room: BTreeMap<u64, bool>,
    conn: BTreeMap<u64, bool>,
    route: u64,
    attempts: BTreeMap<(u64, u64), ModelAttempt>,
    sends: BTreeMap<u64, ModelSend>,
}
#[derive(Deserialize, Debug)]
struct ModelAttempt {
    st: String,
    node: u64,
    why: String,
    to: u64,
    seen: u64,
}
#[derive(Deserialize, Debug)]
struct ModelSend {
    st: String,
    #[serde(rename = "hasCaller")]
    has_caller: bool,
    target: u64,
    attempt: u64,
    refusals: u64,
    retries: u64,
    opens: u64,
    #[serde(rename = "mayWait")]
    may_wait: bool,
    outcome: String,
}

fn address(node: u64) -> String {
    format!("node-{node}.test")
}
const fn stream_of(m: u64, a: u64) -> u64 {
    m * 100 + a
}
fn attempt(s: &State, m: u64, a: u64) -> Result<&ModelAttempt> {
    s.attempts
        .get(&(m, a))
        .ok_or_else(|| format!("no attempt ({m}, {a}) in the model"))
}
fn reason(x: &ModelAttempt) -> Result<RefuseReason> {
    Ok(match x.why.as_str() {
        "moved" => RefuseReason::Moved {
            node: x.to,
            address: address(x.to),
        },
        "fenced" => RefuseReason::Fenced,
        "capacity" => RefuseReason::AtCapacity,
        "full" => RefuseReason::MailboxFull,
        "hook" => RefuseReason::LoadFailed,
        other => return Err(format!("the model refused for {other:?}")),
    })
}

struct World {
    now: Now,
    cores: BTreeMap<u64, Messaging>,
    boots: BTreeMap<u64, u64>,
    reads: BTreeMap<u64, VecDeque<temperd_ownership::Request>>,
    /// Reads of the leases to pick a node, which see each node's room and not its death.
    placing: BTreeSet<RequestId>,
    asks: BTreeSet<u64>,
    /// Frames Rust has sent and the model has not.
    transmits: BTreeMap<u64, VecDeque<Envelope>>,
    frames: BTreeMap<(u64, u64), Envelope>,
    answers: BTreeMap<(u64, u64), Answer>,
    /// What Execution has been handed, by node and model message.
    received: BTreeMap<(u64, u64), MessageId>,
    /// Attempts a core holds an arrival for.
    entered: BTreeSet<(u64, u64)>,
    gave_up: BTreeMap<u64, u64>,
    finished: BTreeMap<u64, std::result::Result<Vec<u8>, SendError>>,
    wait_until: BTreeMap<u64, u64>,
}

fn config() -> Config {
    Config {
        refusal_limit: 3,
        open_limit: 2,
        handler_budget_ms: BUDGET_MS,
        first_delay_ms: 100,
        most_delay_ms: 2_000,
        loaded_limit: LOADED_LIMIT,
        lease_copy_ms: 0,
        ..Config::default()
    }
}

impl World {
    fn new() -> Self {
        let mut world = Self {
            now: Now {
                wall_ms: 1_000_000,
                mono_ms: 1_000_000,
            },
            cores: BTreeMap::new(),
            boots: BTreeMap::new(),
            reads: BTreeMap::new(),
            placing: BTreeSet::new(),
            asks: BTreeSet::new(),
            transmits: BTreeMap::new(),
            frames: BTreeMap::new(),
            answers: BTreeMap::new(),
            received: BTreeMap::new(),
            entered: BTreeSet::new(),
            gave_up: BTreeMap::new(),
            finished: BTreeMap::new(),
            wait_until: BTreeMap::new(),
        };
        for node in NODES {
            world.start(node);
        }
        world
    }
    fn process(&self, node: u64) -> Process {
        Process {
            node,
            boot: self.boots.get(&node).copied().unwrap_or(1),
        }
    }
    fn start(&mut self, node: u64) {
        *self.boots.entry(node).or_insert(0) += 1;
        let core = Messaging::new(self.process(node), config());
        self.cores.insert(node, core);
    }
    fn step(&mut self, node: u64, event: Event) -> Result {
        let now = self.now;
        let core = self
            .cores
            .get_mut(&node)
            .ok_or_else(|| format!("node {node} has no core"))?;
        let effects = core.step(now, event);
        self.absorb(node, effects)
    }
    fn absorb(&mut self, node: u64, effects: Vec<Effect>) -> Result {
        for effect in effects {
            match effect {
                Effect::Read(request) => self.reads.entry(node).or_default().push_back(request),
                Effect::GiveUp { epoch, .. } => {
                    self.gave_up.insert(node, epoch);
                }
                Effect::AskLocal { .. } => {
                    self.asks.insert(node);
                }
                Effect::Open { .. } => {}
                Effect::Transmit { envelope, .. } => {
                    self.transmits
                        .entry(envelope.sequence)
                        .or_default()
                        .push_back(envelope);
                }
                Effect::Respond { stream, answer } => {
                    self.answers.insert((stream / 100, stream % 100), answer);
                }
                Effect::Receive(message) => {
                    let m = u64::from(*message.body.first().ok_or("a message with no body")?);
                    self.received.insert((node, m), message.id);
                }
                Effect::Finish { call, result } => {
                    self.finished.insert(call, result);
                }
                // Model 1 has no wake kind, as the plan says. The Rust tests check the join.
                Effect::Wake { .. } | Effect::WakeEnded { .. } | Effect::WakeNotSent { .. } => {
                    return Err("this model sends no wakes".into());
                }
            }
        }
        Ok(())
    }
    fn local(node: u64, s: &State) -> Local {
        Local {
            holds: s.holds.get(&node).is_some_and(|h| *h != 0),
            room: s.room.get(&node).copied().unwrap_or(false) && s.epoch < MAX_EPOCH,
        }
    }
    /// One read, from the model's state.
    fn response(&self, node: u64, id: RequestId, operation: &Operation, s: &State) -> Response {
        if !s.leased.get(&node).copied().unwrap_or(false) {
            return Response::Failed("this node lost the bucket".into());
        }
        let found = |etag: String, bytes: Vec<u8>| Response::Found { etag, bytes };
        match operation {
            Operation::List { .. } => Response::Listed {
                keys: NODES.iter().map(|n| lease_key(*n)).collect(),
                next: None,
            },
            Operation::Delete { .. } => Response::Deleted,
            Operation::Get { key } if *key == owner_key(ACTOR) => {
                if s.owner == 0 && s.epoch == 0 {
                    return Response::Missing;
                }
                let owner = Owner {
                    holder: (s.owner != 0).then(|| self.process(s.owner)),
                    epoch: s.epoch,
                };
                found(
                    format!("\"{}\"", s.epoch),
                    serde_json::to_vec(&owner).unwrap_or_default(),
                )
            }
            Operation::Get { key } => {
                let Some(of) = NODES.iter().copied().find(|n| lease_key(*n) == *key) else {
                    return Response::Failed(format!("no such key {key}"));
                };
                let placing = self.placing.contains(&id);
                let live = placing || s.leased.get(&of).copied().unwrap_or(false);
                let lease = Lease {
                    address: address(of),
                    loaded_actors: if s.room.get(&of).copied().unwrap_or(false) {
                        0
                    } else {
                        LOADED_LIMIT
                    },
                    holder: self.process(of),
                    revoked: false,
                    revision: 1,
                    actor_types: vec![],
                    expires_ms: if live {
                        self.now.wall_ms + 10_000
                    } else {
                        self.now.wall_ms - 1
                    },
                };
                found(
                    "\"lease\"".into(),
                    serde_json::to_vec(&lease).unwrap_or_default(),
                )
            }
            Operation::Put { .. } => Response::Failed("the core wrote through a read".into()),
        }
    }
    fn is_pick(&self, request: &temperd_ownership::Request) -> bool {
        matches!(request.operation, Operation::List { .. }) || self.placing.contains(&request.id)
    }
    /// Answer this node's lookups and questions, until it asks no more. The reads for a pick wait
    /// until the model has heard the refusal that started them.
    fn answer_all(&mut self, node: u64, s: &State) -> Result {
        loop {
            let queue = self.reads.entry(node).or_default().clone();
            let next = queue.iter().position(|r| !self.is_pick(r));
            if let Some(i) = next {
                let request = self.reads.entry(node).or_default().remove(i);
                let Some(request) = request else {
                    return Ok(());
                };
                let response = self.response(node, request.id, &request.operation, s);
                self.step(node, Event::Completed(request.id, response))?;
            } else if self.asks.remove(&node) {
                let local = Self::local(node, s);
                self.step(
                    node,
                    Event::LocalIs {
                        actor: ACTOR.into(),
                        local,
                    },
                )?;
            } else {
                return Ok(());
            }
        }
    }
    /// Answer the reads for a pick, and nothing else.
    fn answer_picks(&mut self, s: &State) -> Result {
        loop {
            let queue = self.reads.entry(SENDER).or_default().clone();
            let Some(i) = queue.iter().position(|r| self.is_pick(r)) else {
                return Ok(());
            };
            let Some(request) = self.reads.entry(SENDER).or_default().remove(i) else {
                return Ok(());
            };
            let listing = matches!(request.operation, Operation::List { .. });
            let before: BTreeSet<RequestId> = queue.iter().map(|r| r.id).collect();
            let response = self.response(SENDER, request.id, &request.operation, s);
            self.step(SENDER, Event::Completed(request.id, response))?;
            if listing {
                let new: Vec<RequestId> = self.reads[&SENDER]
                    .iter()
                    .map(|r| r.id)
                    .filter(|id| !before.contains(id))
                    .collect();
                self.placing.extend(new);
            }
        }
    }
    /// Execution refuses a message it holds.
    fn refuse(&mut self, node: u64, m: u64, reason: RefuseReason) -> Result {
        let message = self
            .received
            .remove(&(node, m))
            .ok_or_else(|| format!("Execution never got message {m} on node {node}"))?;
        self.step(node, Event::Refuse { message, reason })
    }
    fn reply(&mut self, node: u64, m: u64, outcome: Outcome) -> Result {
        let message = self
            .received
            .remove(&(node, m))
            .ok_or_else(|| format!("Execution never got message {m} on node {node}"))?;
        self.step(node, Event::Reply { message, outcome })
    }
    fn answer_is(&self, m: u64, a: u64, expected: &RefuseReason) -> Result {
        let Some(answer) = self.answers.get(&(m, a)) else {
            return Err(format!(
                "Rust gave no answer for ({m}, {a}), and the model refused"
            ));
        };
        match &answer.kind {
            Some(answer::Kind::Refused(r)) => equal("refusal", r.refuse_reason(), expected.clone()),
            other => Err(format!(
                "refusal: Rust answered {other:?}, the model {expected:?}"
            )),
        }
    }
    /// A frame reaches a node, or a message for this node comes back to the table.
    fn arrive(&mut self, frame: &Frame, pre: &State, may_hand_over: bool) -> Result {
        let (m, a) = (frame.driver.m, frame.driver.a);
        let node = attempt(pre, m, a)?.node;
        let held_before = self.received.contains_key(&(node, m));
        if node != SENDER && self.entered.insert((m, a)) {
            let envelope = self
                .frames
                .get(&(m, a))
                .cloned()
                .ok_or_else(|| format!("Rust never sent a frame for ({m}, {a})"))?;
            let local = Self::local(node, pre);
            self.step(
                node,
                Event::Arrived {
                    stream: stream_of(m, a),
                    envelope,
                    local,
                },
            )?;
        }
        // A message Execution holds has no lookup of its own, and any read out is another message's.
        if !held_before {
            self.answer_all(node, pre)?;
        }
        let after = attempt(&frame.s, m, a)?;
        match after.st.as_str() {
            "box" | "roomwait" if !self.received.contains_key(&(node, m)) => Err(format!(
                "handover: the model's message {m} is {} on node {node}, and Execution never got it",
                after.st
            )),
            "giving" => {
                let epoch = self.gave_up.remove(&node).ok_or_else(|| {
                    format!("give-up: node {node} wrote nothing, and the model is giving up")
                })?;
                equal("give-up epoch", epoch, after.seen)
            }
            "refused" => {
                let expected = reason(after)?;
                let handed_over = self.received.contains_key(&(node, m));
                if handed_over && !held_before && node != SENDER && !may_hand_over {
                    return Err(format!(
                        "refusal: Rust handed over message {m}, and the model refused it as {expected:?}"
                    ));
                }
                if handed_over {
                    self.refuse(node, m, expected.clone())?;
                }
                if node == SENDER {
                    Ok(())
                } else {
                    self.answer_is(m, a, &expected)
                }
            }
            _ => Ok(()),
        }
    }
    fn answer_sender(&mut self, m: u64, a: u64, node: u64) -> Result {
        // For this node, the core took the answer in the step that made it.
        if node == SENDER {
            return Ok(());
        }
        let answer = self
            .answers
            .remove(&(m, a))
            .ok_or_else(|| format!("no answer to carry for ({m}, {a})"))?;
        let id = WireId {
            sender: self.process(SENDER),
            sequence: m,
        };
        self.step(SENDER, Event::Answered { id, answer })
    }
    fn timer_at(&mut self, at_ms: u64) -> Result {
        self.now.wall_ms += at_ms.saturating_sub(self.now.mono_ms);
        self.now.mono_ms = self.now.mono_ms.max(at_ms);
        self.step(SENDER, Event::Timer)
    }
    fn follow(&mut self, frame: &Frame, pre: &State) -> Result {
        let driver = &frame.driver;
        let (m, a, n) = (driver.m, driver.a, driver.n);
        match driver.name.as_str() {
            "init" | "idle" | "start" | "finish" | "dropWire" | "roomFreed" | "otherClaim"
            | "evict" | "lapse" | "setRoom" => {}
            "send" | "sendWithBudget" => {
                let has_caller = driver.w || driver.name == "sendWithBudget";
                let wait_ms = has_caller.then_some(WAIT_MS);
                if has_caller {
                    self.wait_until.insert(m, self.now.mono_ms + WAIT_MS);
                }
                let local = Self::local(SENDER, pre);
                self.step(
                    SENDER,
                    Event::Send {
                        call: m,
                        actor: ACTOR.into(),
                        body: vec![u8::try_from(m).map_err(|e| e.to_string())?],
                        limit_ms: None,
                        wait_ms,
                        has_caller,
                        retry_ms: (driver.name == "sendWithBudget").then_some(BUDGET_MS),
                        local,
                        live: false,
                    },
                )?;
            }
            "lookup" => self.answer_all(SENDER, pre)?,
            "transmit" => {
                let target = pre.sends[&m].target;
                if target == SENDER {
                    self.entered.insert((m, a));
                } else {
                    if !pre.conn.get(&target).copied().unwrap_or(false) {
                        self.step(SENDER, Event::Opened { peer: target })?;
                    }
                    let sent = self
                        .transmits
                        .entry(m)
                        .or_default()
                        .pop_front()
                        .ok_or_else(|| format!("transmit: Rust sent no frame for message {m}"))?;
                    equal(
                        "may wait for room",
                        sent.may_wait_for_room,
                        pre.sends[&m].may_wait,
                    )?;
                    equal("frame's message", sent.sequence, m)?;
                    self.frames.insert((m, a), sent);
                }
            }
            "openFail" => {
                let peer = pre.sends[&m].target;
                self.step(SENDER, Event::OpenFailed { peer })?;
            }
            "waitLimit" => {
                let until = self.wait_until[&m];
                self.timer_at(until)?;
            }
            "backoffEnd" => {
                let view = self.cores[&SENDER]
                    .send_view(m)
                    .ok_or_else(|| format!("stage: Rust has no send {m} waiting out a delay"))?;
                let Stage::Backoff { until_ms } = view.stage else {
                    return Err(format!(
                        "stage: Rust's send {m} is {:?}, not in a delay",
                        view.stage
                    ));
                };
                self.timer_at(until_ms)?;
            }
            "arrive" => self.arrive(frame, pre, false)?,
            "arriveFull" | "arriveHook" => self.arrive(frame, pre, true)?,
            "giveUp" | "giveUpUnknown" => {
                let node = attempt(pre, m, a)?.node;
                let after = attempt(&frame.s, m, a)?;
                let result = if driver.name == "giveUpUnknown" {
                    GiveUpResult::Unknown
                } else if after.st == "wire" {
                    GiveUpResult::Changed
                } else {
                    GiveUpResult::Stored
                };
                self.step(
                    node,
                    Event::GaveUp {
                        actor: ACTOR.into(),
                        result,
                    },
                )?;
                if after.st == "refused" && node != SENDER {
                    self.answer_is(m, a, &reason(after)?)?;
                }
            }
            "roomOut" => {
                let node = attempt(pre, m, a)?.node;
                self.refuse(node, m, RefuseReason::AtCapacity)?;
            }
            "release" => {
                let node = attempt(pre, m, a)?.node;
                self.reply(node, m, Outcome::Ok(b"done".to_vec()))?;
            }
            "replyArrive" | "unknownArrive" | "refusalArrive" => {
                let node = attempt(pre, m, a)?.node;
                self.answer_sender(m, a, node)?;
            }
            "breakConn" => self.step(SENDER, Event::Broke { peer: n })?,
            "crash" => {
                if pre.conn.get(&n).copied().unwrap_or(false) {
                    self.step(SENDER, Event::Broke { peer: n })?;
                }
                self.cores.remove(&n);
                self.reads.remove(&n);
                self.asks.remove(&n);
                self.gave_up.remove(&n);
                self.received.retain(|(node, _), _| *node != n);
            }
            "restart" => self.start(n),
            "fence" => {
                for (&(m, a), before) in &pre.attempts {
                    if before.node != n {
                        continue;
                    }
                    let after = attempt(&frame.s, m, a)?;
                    if after.st == "refused" && before.st != "refused" {
                        self.refuse(n, m, RefuseReason::Fenced)?;
                    } else if after.st == "unknown" && before.st != "unknown" {
                        self.reply(n, m, Outcome::Unknown("this node lost the actor".into()))?;
                    }
                }
            }
            other => return Err(format!("no driver for model step {other:?}")),
        }
        if driver.name == "refusalArrive" {
            self.answer_picks(&frame.s)?;
        }
        // Rust looks up where the model goes straight to this node, on a route to itself or a refusal
        // that names it. Nothing comes between the two.
        let looking = self.cores[&SENDER]
            .send_view(driver.m)
            .is_some_and(|view| view.stage == Stage::Resolving);
        if looking
            && frame
                .s
                .sends
                .get(&driver.m)
                .is_some_and(|y| y.st != "resolve")
        {
            self.answer_all(SENDER, &frame.s)?;
        }
        // What the model has dropped, Rust has too.
        for (key, x) in &frame.s.attempts {
            if x.st == "gone" {
                self.answers.remove(key);
                self.frames.remove(key);
                self.entered.remove(key);
            }
        }
        Ok(())
    }
    fn target_is(&self, m: u64, model: u64, rust: Option<&Target>) -> Result {
        let want = match model {
            0 => None,
            SENDER => Some(Target::Here),
            node => Some(Target::Peer {
                node,
                address: address(node),
            }),
        };
        equal(&format!("message {m}'s target"), rust.cloned(), want)
    }
    fn compare(&self, s: &State) -> Result {
        let sender = &self.cores[&SENDER];
        let route = match s.route {
            0 | SENDER => None,
            node => Some(Target::Peer {
                node,
                address: address(node),
            }),
        };
        equal("route", sender.route(ACTOR).cloned(), route)?;
        for node in NODES {
            if node != SENDER {
                equal(
                    &format!("connection to node {node}"),
                    sender.connected(node),
                    s.conn[&node],
                )?;
            }
        }
        for (&m, y) in &s.sends {
            let view = sender.send_view(m);
            match y.st.as_str() {
                "idle" => equal(&format!("message {m}'s stage"), view.is_some(), false)?,
                "done" => {
                    equal(&format!("message {m}'s stage"), view.is_some(), false)?;
                    let outcome = match self.finished.get(&m) {
                        Some(Ok(_)) => "ok",
                        Some(Err(SendError::Unknown(_))) => "unknown",
                        Some(Err(SendError::NeverRan(_))) => "neverRan",
                        Some(Err(SendError::Handler(_))) => "handler",
                        None => "none",
                    };
                    equal(
                        &format!("message {m}'s outcome"),
                        outcome,
                        y.outcome.as_str(),
                    )?;
                }
                st => {
                    let view = view.ok_or_else(|| {
                        format!("message {m}'s stage: Rust has ended it, the model says {st}")
                    })?;
                    let stage = match (&view.stage, st) {
                        (Stage::Resolving, "resolve")
                        | (Stage::Opening { .. }, "open")
                        | (Stage::Waiting { .. }, "wait")
                        | (Stage::Backoff { .. }, "backoff") => st,
                        (other, _) => {
                            return Err(format!(
                                "message {m}'s stage: Rust {other:?}, the model {st}"
                            ));
                        }
                    };
                    equal(&format!("message {m}'s stage"), stage, st)?;
                    if st != "resolve" {
                        self.target_is(m, y.target, view.target.as_ref())?;
                    }
                    equal(
                        &format!("message {m}'s attempts"),
                        u64::from(view.attempts),
                        y.attempt,
                    )?;
                    equal(
                        &format!("message {m}'s refusals"),
                        u64::from(view.refusals),
                        y.refusals,
                    )?;
                    equal(
                        &format!("message {m}'s retries"),
                        u64::from(view.retries),
                        y.retries,
                    )?;
                    equal(
                        &format!("message {m}'s opens"),
                        u64::from(view.opens),
                        y.opens,
                    )?;
                    equal(
                        &format!("message {m}'s wait flag"),
                        view.may_wait,
                        y.may_wait,
                    )?;
                    equal(
                        &format!("message {m}'s caller"),
                        view.has_caller,
                        y.has_caller,
                    )?;
                }
            }
        }
        for (node, core) in &self.cores {
            let held = s
                .attempts
                .iter()
                .filter(|(key, x)| {
                    x.node == *node
                        && (matches!(
                            x.st.as_str(),
                            "box" | "run" | "held" | "roomwait" | "giving"
                        ) || (x.st == "wire" && self.entered.contains(*key)))
                })
                .count();
            equal(
                &format!("arrivals on node {node}"),
                core.arrivals_in_progress(),
                held,
            )?;
        }
        Ok(())
    }
}

/// Follow one trace. Returns how many states were compared.
pub fn drive_messaging(_cluster: &mut super::Cluster, data: &str) -> Result<usize> {
    let trace: itf::Trace<Frame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    let frames: Vec<Frame> = trace.states.into_iter().map(|s| s.value).collect();
    let Some(first) = frames.first().filter(|f| f.driver.name == "init") else {
        return Err("expected a trace of messaging_mbt.qnt".into());
    };
    let mut world = World::new();
    let mut compared = 0;
    let mut pre = first;
    for (i, frame) in frames.iter().enumerate() {
        world
            .follow(frame, &pre.s)
            .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
        // A forced step comes next, so Rust has already done what the model has not.
        if frames.get(i + 1).is_some_and(|next| !next.driver.forced) {
            world
                .compare(&frame.s)
                .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
            compared += 1;
        }
        pre = frame;
    }
    Ok(compared)
}
