//! The decisions of the Messaging layer. [`Messaging::step`] takes the time and an event and returns
//! effects. It holds the route cache, each send in progress and each arriving message.
//!
//! One proof rule carries the rest: a send goes on to another attempt only on a refusal or a failed
//! open. A broken connection, a caller's time limit and Execution's `Unknown` prove nothing, so each
//! ends the send with the unknown error.
use crate::{
    Config, Local, NeverRan, SendError, WireId,
    wire::{Answer, Copied, Envelope, Refusal, answer, envelope},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temperd_execution::{Message, MessageId, Outcome, RefuseReason, parse_entry_key};
use temperd_ownership::{
    GiveUpResult, Lease, Now, Owner, Process, Request, RequestId, lease_key, owner_key,
    store::{Operation, Response},
};
use temperd_probe::Reached;

mod probe;
mod validate;
pub use probe::Probe;

/// Where each lease lives. Listing this finds every node.
const LEASE_PREFIX: &str = "nodes/";
/// How many boots of one node keep the frames read of them. An older boot keeps only a line above all of them.
const BOOTS_REMEMBERED: usize = 4;

#[derive(Clone, Debug)]
pub enum Event {
    /// Code on this node sends a message. `limit_ms` limits the handler, as in Execution's
    /// `Message`. `wait_ms` limits the caller's wait. `has_caller` is false for a handler's message.
    /// `retry_ms` is a budget a client can ask for through the retry helper. It is `None` otherwise.
    /// `local` is what Execution says of this actor now.
    Send {
        call: u64,
        actor: String,
        body: Vec<u8>,
        limit_ms: Option<u64>,
        wait_ms: Option<u64>,
        has_caller: bool,
        retry_ms: Option<u64>,
        local: Local,
    },
    /// A scan found this entry due, for an actor Execution does not have ready here. The wake goes
    /// where a message for the actor would go, and nobody waits to hear how it ended.
    Wake {
        actor: String,
        entry: String,
        local: Local,
    },
    Timer,
    /// A bucket read for a lookup or for the leases finished.
    Completed(RequestId, Response),
    /// Ownership finished giving up a record.
    GaveUp {
        actor: String,
        result: GiveUpResult,
    },
    Opened {
        peer: u64,
    },
    OpenFailed {
        peer: u64,
    },
    /// A connection broke, or missed two keepalive pings.
    Broke {
        peer: u64,
    },
    Answered {
        id: WireId,
        answer: Answer,
    },
    /// A message came in. `Router` asks Execution for `local` first.
    Arrived {
        stream: u64,
        envelope: Envelope,
        local: Local,
    },
    /// `Router`'s answer to [`Effect::AskLocal`], because an earlier `local` can be out of date.
    LocalIs {
        actor: String,
        local: Local,
    },
    /// Execution finished with a message this node accepted.
    Reply {
        message: MessageId,
        outcome: Outcome,
    },
    Refuse {
        message: MessageId,
        reason: RefuseReason,
    },
    /// A wake came for an actor this node owns. It goes one way, since losing one does no harm: its
    /// entry stays, and a later scan sends it again.
    WakeMoved {
        actor: String,
        node: u64,
        address: String,
        entry: String,
    },
    /// This node is stopping. Every send started here loses its waiter, and each ends now.
    Stop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Read(Request),
    /// Ask ownership to write this record to name no owner.
    GiveUp {
        actor: String,
        etag: String,
        epoch: u64,
    },
    /// Ask Execution about an actor again, after a read or a write has come back.
    AskLocal {
        actor: String,
    },
    Open {
        peer: u64,
        address: String,
    },
    Transmit {
        peer: u64,
        envelope: Envelope,
    },
    Respond {
        stream: u64,
        answer: Answer,
    },
    /// Hand a message to Execution.
    Receive(Message),
    /// Hand a wake to Execution, whose load answers nobody. So `Router`, which can see whether this
    /// node admits anything, answers with [`Event::Reply`] or [`Event::Refuse`] under this name. A
    /// reply says only that the wake got here, since Execution may yet refuse the load.
    Wake {
        message: MessageId,
        actor: String,
        entry: String,
    },
    /// This wake met a peer's waiting limit and never left this node, so the scan need not back off.
    WakeNotSent {
        entry: String,
    },
    /// Tell the code that sent this message how it ended.
    Finish {
        call: u64,
        result: Result<Vec<u8>, SendError>,
    },
}

/// Where a send is going.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The message stays in this process.
    Here,
    Peer {
        node: u64,
        address: String,
    },
}

impl Target {
    fn node(&self) -> Option<u64> {
        match self {
            Self::Here => None,
            Self::Peer { node, .. } => Some(*node),
        }
    }
}

/// A record that names this node, as a read found it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OwnRecord {
    etag: String,
    epoch: u64,
}

/// What a lookup found.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Found {
    /// Another node owns the actor and its lease is live.
    Named {
        node: u64,
        address: String,
    },
    /// This node may claim the actor.
    Free {
        own: Option<OwnRecord>,
    },
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// A lookup for this actor is on its way.
    Resolving,
    /// Waiting for a connection the core has seen open.
    Opening { peer: u64 },
    /// One attempt is out, and only an answer or a broken connection ends this wait.
    Waiting { target: Target },
    /// Waiting out a delay, drawing on the budget.
    Backoff { until_ms: u64 },
    /// A copy of the leases is on its way, to pick a node with room.
    Placing { refused: Target },
}

impl Stage {
    /// The peer this stage waits on.
    const fn peer(&self) -> Option<u64> {
        match self {
            Self::Opening { peer } => Some(*peer),
            Self::Waiting {
                target: Target::Peer { node, .. },
            } => Some(*node),
            _ => None,
        }
    }
}

/// What a send carries, and what an arrival holds until Execution can take it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Payload {
    Body(Vec<u8>),
    /// A wake's entry. It ends as soon as Execution has it, with no handler's reply to wait for.
    Wake(String),
}

impl Payload {
    fn kind(&self) -> envelope::Kind {
        match self {
            Self::Body(body) => envelope::Kind::Body(body.clone()),
            Self::Wake(entry) => envelope::Kind::Wake(entry.clone().into_bytes()),
        }
    }
    /// What arrived, if it is something this build runs. An entry that names another actor, or no
    /// entry at all, is not, because a wake's cleanup deletes any key it names but the actor's current.
    fn arrived(kind: Option<envelope::Kind>, actor: &str) -> Option<Self> {
        match kind? {
            envelope::Kind::Body(body) => Some(Self::Body(body)),
            envelope::Kind::Wake(entry) => String::from_utf8(entry)
                .ok()
                .filter(|entry| parse_entry_key(entry).is_some_and(|name| name.actor == actor))
                .map(Self::Wake),
        }
    }
}

/// A send in progress.
#[derive(Debug)]
struct Send {
    call: u64,
    actor: String,
    payload: Payload,
    limit_ms: Option<u64>,
    wait_until_ms: Option<u64>,
    has_caller: bool,
    /// When the budget ends, for a send that has one.
    budget_until_ms: Option<u64>,
    /// The client asked for this budget through the retry helper.
    helper: bool,
    next_delay_ms: u64,
    stage: Stage,
    target: Option<Target>,
    attempts: u32,
    refusals: u32,
    retries: u32,
    opens: u32,
    failed_at: Option<u64>,
    may_wait: bool,
    /// The record the last lookup found naming this node.
    own: Option<OwnRecord>,
    /// A lookup has just said this node may claim the actor, so an attempt here needs no other.
    looked: bool,
    /// Execution has a slot for the actor, so the message needs no lookup.
    held_here: bool,
}

/// What a test can see of a send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendView {
    pub stage: Stage,
    pub target: Option<Target>,
    pub attempts: u32,
    pub refusals: u32,
    pub retries: u32,
    pub opens: u32,
    pub may_wait: bool,
    pub has_caller: bool,
}

/// Where an arriving message came from, and where its answer goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Stream(u64),
    /// A send on this node, by its sequence.
    Here(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArrivalStage {
    /// Waiting for a lookup, for a fresh `Local`, or for this node's write of the record.
    Held,
    WithExecution,
}

#[derive(Debug)]
struct Arrival {
    origin: Origin,
    actor: String,
    payload: Payload,
    limit_ms: Option<u64>,
    may_wait: bool,
    stage: ArrivalStage,
}

/// The frames this process has read from one sending process, each by its sequence and attempt.
#[derive(Debug, Default)]
struct FramesRead {
    frames: BTreeSet<(u64, u32)>,
    /// Frames at or below this are no longer remembered.
    forgotten: Option<(u64, u32)>,
}

/// A lookup in progress. It serves everything here, and every message that joins it.
#[derive(Debug, Default)]
struct Lookup {
    sends: Vec<u64>,
    arrivals: Vec<MessageId>,
}

/// This node writing a record to name nobody. Later messages for the actor wait for it.
#[derive(Debug)]
struct Giving {
    first: MessageId,
    later: Vec<MessageId>,
}

#[derive(Debug)]
enum Read {
    Owner { actor: String },
    Lease { actor: String, node: u64 },
    LeaseList,
    LeaseRecord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Conn {
    Opening { since_ms: u64 },
    Open,
}

/// One node's lease, as the sender last read it.
#[derive(Debug, Clone)]
struct Shown {
    node: u64,
    address: String,
    loaded: usize,
    expires_ms: u64,
}

/// Counts a storm reads. Nothing in the core acts on them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub lookup_reads: u64,
    pub lease_reads: u64,
    pub over_peer_limit: u64,
    pub over_arrival_limit: u64,
    /// A handler's message that ended with an error, which has nobody to tell.
    pub handler_send_errors: u64,
    pub highest_peer_waiting: usize,
    pub highest_arrivals_held: usize,
    /// Sends that used up their refusals.
    pub refusal_limit_ended: u64,
    /// Wakes that reached Execution, here or on the node they were sent to.
    pub wakes_delivered: u64,
    /// Wakes that ended any other way. Each entry stays, and a later scan sends another.
    pub wakes_ended: u64,
}

#[derive(Debug)]
pub struct Messaging {
    process: Process,
    config: Config,
    next_sequence: u64,
    next_read: u64,
    next_message: MessageId,
    routes: BTreeMap<String, Target>,
    conns: BTreeMap<u64, Conn>,
    addresses: BTreeMap<u64, String>,
    /// Wakes for a peer, by actor and entry, waiting for its connection to open.
    wakes: BTreeMap<u64, Vec<(String, String)>>,
    sends: BTreeMap<u64, Send>,
    peer_waiting: BTreeMap<u64, usize>,
    lookups: BTreeMap<String, Lookup>,
    reads: BTreeMap<RequestId, (u64, Read)>,
    arrivals: BTreeMap<MessageId, Arrival>,
    frames_read: BTreeMap<Process, FramesRead>,
    /// The boots of each node that still keep their frames, the first read first.
    boots_read: BTreeMap<u64, VecDeque<u64>>,
    held: usize,
    /// Messages waiting for a fresh `Local`, with what the lookup said.
    asking: BTreeMap<String, Vec<(MessageId, Option<OwnRecord>)>>,
    giving: BTreeMap<String, Giving>,
    leases: Vec<Shown>,
    leases_until_ms: u64,
    leases_reading: bool,
    leases_failed: bool,
    leases_pending: BTreeSet<RequestId>,
    leases_incoming: Vec<Shown>,
    counts: Counts,
    stopped: bool,
    reached: Reached<Probe>,
    out: Vec<Effect>,
}

impl Messaging {
    #[must_use]
    pub const fn new(process: Process, config: Config) -> Self {
        Self {
            process,
            config,
            next_sequence: 0,
            next_read: 0,
            next_message: 0,
            routes: BTreeMap::new(),
            conns: BTreeMap::new(),
            addresses: BTreeMap::new(),
            wakes: BTreeMap::new(),
            sends: BTreeMap::new(),
            peer_waiting: BTreeMap::new(),
            lookups: BTreeMap::new(),
            reads: BTreeMap::new(),
            arrivals: BTreeMap::new(),
            frames_read: BTreeMap::new(),
            boots_read: BTreeMap::new(),
            held: 0,
            asking: BTreeMap::new(),
            giving: BTreeMap::new(),
            leases: vec![],
            leases_until_ms: 0,
            leases_reading: false,
            leases_failed: false,
            leases_pending: BTreeSet::new(),
            leases_incoming: vec![],
            counts: Counts {
                lookup_reads: 0,
                lease_reads: 0,
                over_peer_limit: 0,
                over_arrival_limit: 0,
                handler_send_errors: 0,
                highest_peer_waiting: 0,
                highest_arrivals_held: 0,
                refusal_limit_ended: 0,
                wakes_delivered: 0,
                wakes_ended: 0,
            },
            stopped: false,
            reached: Reached::new(),
            out: vec![],
        }
    }
    /// The rare branches this core has taken.
    pub fn probes(&self) -> impl Iterator<Item = Probe> + '_ {
        self.reached.iter()
    }
    /// The probes taken, one bit each.
    #[must_use]
    pub const fn probe_bits(&self) -> u64 {
        self.reached.bits()
    }
    /// The wakes on their way from this node, each by its actor and its entry.
    pub fn wakes_out(&self) -> impl Iterator<Item = (&str, &str)> {
        self.sends.values().filter_map(|send| match &send.payload {
            Payload::Wake(entry) => Some((send.actor.as_str(), entry.as_str())),
            Payload::Body(_) => None,
        })
    }
    #[must_use]
    pub const fn counts(&self) -> Counts {
        self.counts
    }
    #[must_use]
    pub const fn process(&self) -> Process {
        self.process
    }
    /// The node this core would send to now, with no lookup.
    #[must_use]
    pub fn route(&self, actor: &str) -> Option<&Target> {
        self.routes.get(actor)
    }
    /// Whether a connection to this peer is open, as far as this core has heard.
    #[must_use]
    pub fn connected(&self, peer: u64) -> bool {
        self.conns.get(&peer) == Some(&Conn::Open)
    }
    /// What a send is doing, by its sequence.
    #[must_use]
    pub fn send_view(&self, sequence: u64) -> Option<SendView> {
        self.sends.get(&sequence).map(|y| SendView {
            stage: y.stage.clone(),
            target: y.target.clone(),
            attempts: y.attempts,
            refusals: y.refusals,
            retries: y.retries,
            opens: y.opens,
            may_wait: y.may_wait,
            has_caller: y.has_caller,
        })
    }
    /// How many sends are in progress.
    #[must_use]
    pub fn sends_in_progress(&self) -> usize {
        self.sends.len()
    }
    /// How many arriving messages this core is holding or Execution has.
    #[must_use]
    pub fn arrivals_in_progress(&self) -> usize {
        self.arrivals.len()
    }
    /// The delay until the next timer in here.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        let sends = self.sends.values().flat_map(|y| {
            let stage = match &y.stage {
                Stage::Backoff { until_ms } => Some(*until_ms),
                Stage::Opening { peer } => match self.conns.get(peer) {
                    Some(Conn::Opening { since_ms }) => {
                        Some(since_ms.saturating_add(self.config.open_ms))
                    }
                    _ => None,
                },
                _ => None,
            };
            [stage, y.wait_until_ms].into_iter().flatten()
        });
        let reads = self.reads.values().map(|(until, _)| *until);
        let wakes = self
            .wakes
            .keys()
            .filter_map(|peer| match self.conns.get(peer) {
                Some(Conn::Opening { since_ms }) => {
                    Some(since_ms.saturating_add(self.config.open_ms))
                }
                _ => None,
            });
        sends
            .chain(reads)
            .chain(wakes)
            .min()
            .map(|at| at.saturating_sub(now.mono_ms))
    }

    pub fn step(&mut self, now: Now, event: Event) -> Vec<Effect> {
        match event {
            Event::Send {
                call,
                actor,
                body,
                limit_ms,
                wait_ms,
                has_caller,
                retry_ms,
                local,
            } => self.send(
                now,
                call,
                actor,
                Payload::Body(body),
                limit_ms,
                wait_ms,
                has_caller,
                retry_ms,
                local,
            ),
            // A stopped node has nobody to send for, and the entry is still in the bucket.
            Event::Wake {
                actor,
                entry,
                local,
            } if !self.stopped => self.send(
                now,
                0,
                actor,
                Payload::Wake(entry),
                None,
                None,
                false,
                None,
                local,
            ),
            Event::Wake { .. } => {}
            Event::Timer => self.timer(now),
            Event::Completed(id, response) => self.completed(now, id, response),
            Event::GaveUp { actor, result } => self.gave_up(now, &actor, result),
            Event::Opened { peer } => self.opened(now, peer),
            Event::OpenFailed { peer } => self.open_failed(now, peer),
            Event::Broke { peer } => self.broke(now, peer),
            Event::Answered { id, answer } => {
                if id.sender == self.process {
                    self.answered(now, id.sequence, answer);
                } else {
                    self.reached.hit(Probe::AnswerForOtherProcess);
                }
            }
            Event::Arrived {
                stream,
                envelope,
                local,
            } => self.arrived(now, stream, envelope, local),
            Event::LocalIs { actor, local } => self.local_is(now, &actor, local),
            Event::Reply { message, outcome } => {
                if let Some(a) = self.remove_arrival(message) {
                    self.answer(now, a.origin, (&outcome).into());
                }
            }
            Event::Refuse { message, reason } => {
                if let Some(a) = self.remove_arrival(message) {
                    self.answer(now, a.origin, (&reason).into());
                }
            }
            Event::WakeMoved {
                actor,
                node,
                address,
                entry,
            } => self.wake_moved(now, actor, node, address, entry),
            Event::Stop => self.stop(),
        }
        std::mem::take(&mut self.out)
    }

    // ---- Sending ----

    #[allow(clippy::too_many_arguments)]
    fn send(
        &mut self,
        now: Now,
        call: u64,
        actor: String,
        payload: Payload,
        limit_ms: Option<u64>,
        wait_ms: Option<u64>,
        has_caller: bool,
        retry_ms: Option<u64>,
        local: Local,
    ) {
        if self.stopped {
            self.reached.hit(Probe::SendWhileStopped);
            self.out.push(Effect::Finish {
                call,
                result: Err(SendError::NeverRan(NeverRan::Refused(
                    RefuseReason::ShuttingDown,
                ))),
            });
            if !has_caller {
                self.counts.handler_send_errors += 1;
            }
            return;
        }
        if matches!(&payload, Payload::Body(body) if body.len() > self.config.max_message_bytes) {
            self.reached.hit(Probe::SendTooLarge);
            self.out.push(Effect::Finish {
                call,
                result: Err(SendError::NeverRan(NeverRan::TooLarge)),
            });
            if !has_caller {
                self.counts.handler_send_errors += 1;
            }
            return;
        }
        self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .expect("message sequence exhausted");
        let sequence = self.next_sequence;
        // A send with no waiter has the budget, and a client can ask for one through the helper. A
        // wake has none: whatever would make it wait ends it, and the scan's backoff is its retry.
        let budget_ms = match payload {
            Payload::Body(_) => retry_ms.or((!has_caller).then_some(self.config.handler_budget_ms)),
            Payload::Wake(_) => None,
        };
        let target = if local.holds {
            Some(Target::Here)
        } else {
            self.routes.get(&actor).cloned()
        };
        self.sends.insert(
            sequence,
            Send {
                call,
                actor: actor.clone(),
                payload,
                limit_ms,
                wait_until_ms: wait_ms.map(|w| now.mono_ms.saturating_add(w)),
                has_caller,
                budget_until_ms: budget_ms.map(|b| now.mono_ms.saturating_add(b)),
                helper: retry_ms.is_some(),
                next_delay_ms: self.config.first_delay_ms,
                stage: Stage::Resolving,
                target: target.clone(),
                attempts: 0,
                refusals: 0,
                retries: 0,
                opens: 0,
                failed_at: None,
                may_wait: false,
                own: None,
                looked: false,
                held_here: local.holds,
            },
        );
        if target.is_some() {
            self.go(now, sequence);
        } else {
            self.join_lookup(now, &actor, Some(sequence), None);
        }
    }
    /// A send with a budget can wait. Any other has to end when waiting is all it could do.
    fn ends_now(y: &Send) -> bool {
        y.budget_until_ms.is_none()
    }
    /// The send goes to its target, by the fastest way open to it.
    fn go(&mut self, now: Now, sequence: u64) {
        let Some(y) = self.sends.get_mut(&sequence) else {
            return;
        };
        let Some(target) = y.target.clone() else {
            return;
        };
        match target {
            Target::Here => self.attempt_here(now, sequence),
            Target::Peer { node, address } => {
                let waiting = self.peer_waiting.get(&node).copied().unwrap_or(0);
                // A wake can wait for a later scan, and a caller cannot. So wakes stop at half, and a
                // backlog of them leaves callers the other half.
                let limit = match y.payload {
                    Payload::Body(_) => self.config.peer_waiting_limit,
                    Payload::Wake(_) => self.config.peer_waiting_limit.div_ceil(2),
                };
                if waiting >= limit {
                    self.counts.over_peer_limit += 1;
                    self.reached.hit(Probe::PeerLimitReached);
                    if let Payload::Wake(entry) = &y.payload {
                        let entry = entry.clone();
                        self.out.push(Effect::WakeNotSent { entry });
                    }
                    self.finish(sequence, Err(SendError::NeverRan(NeverRan::TooManyWaiting)));
                    return;
                }
                self.addresses.insert(node, address.clone());
                match self.conns.get(&node) {
                    Some(Conn::Open) => self.transmit(sequence, node, address),
                    Some(Conn::Opening { .. }) => {
                        self.set_stage(sequence, Stage::Opening { peer: node });
                    }
                    None => {
                        self.conns.insert(
                            node,
                            Conn::Opening {
                                since_ms: now.mono_ms,
                            },
                        );
                        self.set_stage(sequence, Stage::Opening { peer: node });
                        self.out.push(Effect::Open {
                            peer: node,
                            address,
                        });
                    }
                }
            }
        }
    }
    fn set_stage(&mut self, sequence: u64, stage: Stage) {
        let Some(y) = self.sends.get_mut(&sequence) else {
            return;
        };
        let old = std::mem::replace(&mut y.stage, stage.clone());
        self.left_peer(&old);
        if let Some(peer) = stage.peer() {
            let waiting = self.peer_waiting.entry(peer).or_insert(0);
            *waiting += 1;
            self.counts.highest_peer_waiting = self.counts.highest_peer_waiting.max(*waiting);
        }
    }
    fn left_peer(&mut self, stage: &Stage) {
        let Some(peer) = stage.peer() else {
            return;
        };
        if let Some(waiting) = self.peer_waiting.get_mut(&peer) {
            *waiting -= 1;
            if *waiting == 0 {
                self.peer_waiting.remove(&peer);
            }
        }
    }
    fn envelope(&self, sequence: u64, y: &Send) -> Envelope {
        Envelope {
            sender_node: self.process.node,
            sender_boot: self.process.boot,
            sequence,
            actor: y.actor.clone(),
            wants_reply: true,
            limit_ms: y.limit_ms,
            may_wait_for_room: y.may_wait,
            kind: Some(y.payload.kind()),
            attempt: y.attempts,
        }
    }
    /// Only on a connection the core has seen open.
    fn transmit(&mut self, sequence: u64, node: u64, address: String) {
        let Some(y) = self.sends.get(&sequence) else {
            return;
        };
        let envelope = self.envelope(sequence, y);
        if let Some(y) = self.sends.get_mut(&sequence) {
            y.attempts += 1;
            y.opens = 0;
        }
        self.set_stage(
            sequence,
            Stage::Waiting {
                target: Target::Peer { node, address },
            },
        );
        self.out.push(Effect::Transmit {
            peer: node,
            envelope,
        });
    }
    /// This node is the target. Everything but the wire works as it does for a message that arrives.
    fn attempt_here(&mut self, now: Now, sequence: u64) {
        let Some(y) = self.sends.get_mut(&sequence) else {
            return;
        };
        y.attempts += 1;
        y.opens = 0;
        let held_here = std::mem::take(&mut y.held_here);
        let looked = std::mem::take(&mut y.looked);
        let own = y.own.take();
        let (actor, payload, limit_ms, may_wait) =
            (y.actor.clone(), y.payload.clone(), y.limit_ms, y.may_wait);
        self.set_stage(
            sequence,
            Stage::Waiting {
                target: Target::Here,
            },
        );
        let id = self.new_arrival(
            Origin::Here(sequence),
            actor.clone(),
            payload,
            limit_ms,
            may_wait,
        );
        if self.giving.contains_key(&actor) {
            self.hold_behind_write(now, &actor, id);
        } else if held_here || may_wait {
            self.hand_over(id);
        } else if looked {
            self.ask_local(&actor, id, own);
        } else {
            // After a delay or a pick, nothing says what the record holds now. A full node named by
            // it has to give it up, so this takes the lookup an arriving message takes.
            self.join_lookup(now, &actor, None, Some(id));
        }
    }
    fn finish(&mut self, sequence: u64, result: Result<Vec<u8>, SendError>) {
        let Some(y) = self.sends.remove(&sequence) else {
            return;
        };
        self.left_peer(&y.stage);
        // Nobody waits for a wake, and it can be lost: its entry is still in the bucket.
        if matches!(y.payload, Payload::Wake(_)) {
            if result.is_err() {
                self.counts.wakes_ended += 1;
            } else {
                self.counts.wakes_delivered += 1;
            }
            return;
        }
        if !y.has_caller && result.is_err() {
            self.counts.handler_send_errors += 1;
        }
        self.out.push(Effect::Finish {
            call: y.call,
            result,
        });
    }
    /// A send with a budget draws on it for one more delay, or it has spent it.
    fn wait_or_end(&mut self, now: Now, sequence: u64) {
        let Some(y) = self.sends.get_mut(&sequence) else {
            return;
        };
        let until_ms = now.mono_ms.saturating_add(y.next_delay_ms);
        if y.budget_until_ms.is_none_or(|budget| until_ms > budget) {
            self.reached.hit(Probe::BudgetUsed);
            self.finish(sequence, Err(SendError::NeverRan(NeverRan::BudgetUsed)));
            return;
        }
        y.next_delay_ms = y
            .next_delay_ms
            .saturating_mul(2)
            .min(self.config.most_delay_ms);
        y.retries += 1;
        y.opens = 0;
        y.failed_at = None;
        self.set_stage(sequence, Stage::Backoff { until_ms });
    }
    fn resolve(&mut self, now: Now, sequence: u64) {
        let Some(actor) = self.sends.get(&sequence).map(|y| y.actor.clone()) else {
            return;
        };
        self.set_stage(sequence, Stage::Resolving);
        self.join_lookup(now, &actor, Some(sequence), None);
    }

    // ---- Lookups ----

    fn new_read(&mut self, now: Now, operation: Operation, read: Read) -> RequestId {
        self.next_read = self
            .next_read
            .checked_add(1)
            .expect("read sequence exhausted");
        let id = RequestId {
            process: self.process,
            sequence: self.next_read,
        };
        self.reads
            .insert(id, (now.mono_ms.saturating_add(self.config.read_ms), read));
        self.out.push(Effect::Read(Request { id, operation }));
        id
    }
    /// A node with no route and a message for an actor this node does not hold use one lookup, and
    /// everything waiting on one actor shares it.
    fn join_lookup(
        &mut self,
        now: Now,
        actor: &str,
        send: Option<u64>,
        arrival: Option<MessageId>,
    ) {
        let starting = !self.lookups.contains_key(actor);
        if !starting {
            self.reached.hit(Probe::LookupJoined);
        }
        let lookup = self.lookups.entry(actor.to_owned()).or_default();
        lookup.sends.extend(send);
        lookup.arrivals.extend(arrival);
        if starting {
            self.counts.lookup_reads += 1;
            self.new_read(
                now,
                Operation::get(owner_key(actor)),
                Read::Owner {
                    actor: actor.to_owned(),
                },
            );
        }
    }
    fn completed(&mut self, now: Now, id: RequestId, response: Response) {
        let Some((_, read)) = self.reads.remove(&id) else {
            return;
        };
        match read {
            Read::Owner { actor } => match response.object::<Owner>() {
                Ok(None) => self.found(now, &actor, Found::Free { own: None }),
                Ok(Some((owner, etag))) => match owner.holder {
                    Some(holder) if holder.node != self.process.node => {
                        self.counts.lookup_reads += 1;
                        self.new_read(
                            now,
                            Operation::get(lease_key(holder.node)),
                            Read::Lease {
                                actor,
                                node: holder.node,
                            },
                        );
                    }
                    Some(_) => {
                        let own = Some(OwnRecord {
                            etag,
                            epoch: owner.epoch,
                        });
                        self.found(now, &actor, Found::Free { own });
                    }
                    None => self.found(now, &actor, Found::Free { own: None }),
                },
                Err(_) => self.found(now, &actor, Found::Failed),
            },
            Read::Lease { actor, node } => {
                let found = match response.object::<Lease>() {
                    Ok(Some((lease, _))) if lease.holder.node != node => {
                        self.reached.hit(Probe::LeaseNamesAnotherNode);
                        Found::Failed
                    }
                    Ok(Some((lease, _))) if lease.expires_ms > now.wall_ms => Found::Named {
                        node,
                        address: lease.address,
                    },
                    Ok(_) => {
                        self.reached.hit(Probe::OwnerLeaseLapsed);
                        Found::Free { own: None }
                    }
                    Err(_) => Found::Failed,
                };
                self.found(now, &actor, found);
            }
            Read::LeaseList => self.lease_list(now, id, response),
            Read::LeaseRecord => self.lease_record(now, id, response),
        }
    }
    fn found(&mut self, now: Now, actor: &str, found: Found) {
        if found == Found::Failed {
            self.reached.hit(Probe::LookupFailed);
        }
        let Some(lookup) = self.lookups.remove(actor) else {
            return;
        };
        for sequence in lookup.sends {
            self.send_found(now, sequence, &found);
        }
        for id in lookup.arrivals {
            self.arrival_found(now, id, &found);
        }
    }
    fn send_found(&mut self, now: Now, sequence: u64, found: &Found) {
        let Some(y) = self.sends.get_mut(&sequence) else {
            return;
        };
        let actor = y.actor.clone();
        let target = match found {
            Found::Named { node, address } => Target::Peer {
                node: *node,
                address: address.clone(),
            },
            Found::Free { own } => {
                y.own.clone_from(own);
                y.looked = true;
                Target::Here
            }
            Found::Failed => {
                self.routes.remove(&actor);
                y.target = None;
                if Self::ends_now(y) {
                    self.finish(sequence, Err(SendError::NeverRan(NeverRan::NoConnection)));
                } else {
                    self.wait_or_end(now, sequence);
                }
                return;
            }
        };
        // A failed open with the same answer, or a run of failed opens, has run out of places to try.
        let stuck = y.failed_at.is_some_and(|failed| {
            target.node() == Some(failed) || y.opens >= self.config.open_limit
        });
        y.target = Some(target.clone());
        if stuck {
            self.reached.hit(Probe::FailedOpenSameAnswer);
        }
        if stuck && Self::ends_now(y) {
            self.reached.hit(Probe::FailedOpenEndedSend);
            self.routes.remove(&actor);
            self.finish(sequence, Err(SendError::NeverRan(NeverRan::NoConnection)));
            return;
        }
        match target {
            Target::Peer { .. } => {
                self.routes.insert(actor, target);
            }
            Target::Here => {
                self.routes.remove(&actor);
            }
        }
        if stuck {
            self.wait_or_end(now, sequence);
        } else {
            if let Some(y) = self.sends.get_mut(&sequence) {
                y.failed_at = None;
            }
            self.go(now, sequence);
        }
    }

    // ---- A wake on its way to the actor's owner ----

    fn wake_moved(&mut self, now: Now, actor: String, node: u64, address: String, entry: String) {
        if self.stopped {
            return;
        }
        match self.conns.get(&node) {
            Some(Conn::Open) => self.transmit_wake(node, actor, entry),
            Some(Conn::Opening { .. }) => self.wakes.entry(node).or_default().push((actor, entry)),
            None => {
                self.addresses.insert(node, address.clone());
                self.conns.insert(
                    node,
                    Conn::Opening {
                        since_ms: now.mono_ms,
                    },
                );
                self.wakes.entry(node).or_default().push((actor, entry));
                self.out.push(Effect::Open {
                    peer: node,
                    address,
                });
            }
        }
    }
    /// Only on a connection the core has seen open.
    fn transmit_wake(&mut self, node: u64, actor: String, entry: String) {
        self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .expect("message sequence exhausted");
        self.out.push(Effect::Transmit {
            peer: node,
            envelope: Envelope {
                sender_node: self.process.node,
                sender_boot: self.process.boot,
                sequence: self.next_sequence,
                actor,
                wants_reply: false,
                limit_ms: None,
                may_wait_for_room: false,
                kind: Some(envelope::Kind::Wake(entry.into_bytes())),
                attempt: 0,
            },
        });
    }

    // ---- The connection ----

    fn opened(&mut self, _now: Now, peer: u64) {
        self.conns.insert(peer, Conn::Open);
        for (actor, entry) in self.wakes.remove(&peer).unwrap_or_default() {
            self.transmit_wake(peer, actor, entry);
        }
        let address = self.addresses.get(&peer).cloned().unwrap_or_default();
        let opening: Vec<u64> = self
            .sends
            .iter()
            .filter(|(_, y)| y.stage == Stage::Opening { peer })
            .map(|(sequence, _)| *sequence)
            .collect();
        for sequence in opening {
            self.transmit(sequence, peer, address.clone());
        }
    }
    /// Nothing left on this connection, which is a proof. The route goes, and one fresh lookup
    /// comes before any error.
    fn open_failed(&mut self, now: Now, peer: u64) {
        self.reached.hit(Probe::OpenFailed);
        self.conns.remove(&peer);
        self.wakes.remove(&peer);
        self.forget_routes_to(peer);
        let opening: Vec<u64> = self
            .sends
            .iter()
            .filter(|(_, y)| y.stage == Stage::Opening { peer })
            .map(|(sequence, _)| *sequence)
            .collect();
        for sequence in opening {
            if let Some(y) = self.sends.get_mut(&sequence) {
                y.opens += 1;
                y.failed_at = Some(peer);
            }
            self.resolve(now, sequence);
        }
    }
    fn forget_routes_to(&mut self, peer: u64) {
        self.routes.retain(|_, t| t.node() != Some(peer));
    }
    /// Every waiter on this connection ends its wait. Frames already read can still run, so this
    /// proves nothing, and each ends with the unknown error.
    fn broke(&mut self, now: Now, peer: u64) {
        self.conns.remove(&peer);
        self.forget_routes_to(peer);
        let waiting: Vec<u64> = self
            .sends
            .iter()
            .filter(|(_, y)| matches!(&y.stage, Stage::Waiting { target } if target.node() == Some(peer)))
            .map(|(sequence, _)| *sequence)
            .collect();
        for sequence in waiting {
            self.reached.hit(Probe::BrokeWithSendWaiting);
            self.finish(
                sequence,
                Err(SendError::Unknown("the connection broke".into())),
            );
        }
        // Nothing has left for a send still waiting to open.
        self.open_failed(now, peer);
    }

    // ---- What comes back ----

    fn answered(&mut self, now: Now, sequence: u64, answer: Answer) {
        let Some(y) = self.sends.get(&sequence) else {
            self.reached.hit(Probe::AnswerWithNoSend);
            return;
        };
        if !matches!(y.stage, Stage::Waiting { .. }) {
            return;
        }
        match answer.kind {
            Some(answer::Kind::Ok(bytes)) => self.finish(sequence, Ok(bytes)),
            Some(answer::Kind::HandlerError(e)) => {
                self.finish(sequence, Err(SendError::Handler(e)));
            }
            Some(answer::Kind::Unknown(e)) => self.finish(sequence, Err(SendError::Unknown(e))),
            Some(answer::Kind::Refused(r)) => self.refused(now, sequence, &r),
            // The frame it copies answers for itself, or its connection breaks.
            Some(answer::Kind::Copy(_)) => {}
            // An answer that says nothing proves nothing.
            None => {
                self.reached.hit(Probe::AnswerSaidNothing);
                self.finish(sequence, Err(SendError::Unknown("an empty answer".into())));
            }
        }
    }
    fn refused(&mut self, now: Now, sequence: u64, refusal: &Refusal) {
        let reason = refusal.refuse_reason();
        let Some(y) = self.sends.get_mut(&sequence) else {
            return;
        };
        let actor = y.actor.clone();
        let refused_target = y.target.clone().unwrap_or(Target::Here);
        match &reason {
            RefuseReason::Moved { node, address } => {
                y.refusals += 1;
                if y.refusals >= self.config.refusal_limit {
                    self.counts.refusal_limit_ended += 1;
                    self.reached.hit(Probe::RefusalLimitReached);
                    self.finish(
                        sequence,
                        Err(SendError::NeverRan(NeverRan::Refused(reason))),
                    );
                    return;
                }
                // The record names this node. Only a read gets the etag a full node needs to give
                // the record up, and with no give-up the other nodes keep sending it back here.
                if *node == self.process.node {
                    self.reached.hit(Probe::MovedHere);
                    self.routes.remove(&actor);
                    y.target = None;
                    self.resolve(now, sequence);
                    return;
                }
                let target = Target::Peer {
                    node: *node,
                    address: address.clone(),
                };
                y.target = Some(target.clone());
                self.routes.insert(actor, target);
                self.go(now, sequence);
            }
            RefuseReason::AtCapacity => {
                y.refusals += 1;
                self.routes.remove(&actor);
                if y.refusals >= self.config.refusal_limit || y.may_wait {
                    if y.refusals >= self.config.refusal_limit {
                        self.counts.refusal_limit_ended += 1;
                        self.reached.hit(Probe::RefusalLimitReached);
                    } else {
                        self.reached.hit(Probe::AtCapacityAfterWaitFlag);
                    }
                    self.finish(
                        sequence,
                        Err(SendError::NeverRan(NeverRan::Refused(reason))),
                    );
                    return;
                }
                self.set_stage(
                    sequence,
                    Stage::Placing {
                        refused: refused_target,
                    },
                );
                self.place(now);
            }
            // The actor may be free moments later, so these are the refusals that have to wait.
            RefuseReason::Fenced | RefuseReason::ShuttingDown | RefuseReason::Overloaded => {
                self.routes.remove(&actor);
                y.target = None;
                if Self::ends_now(y) {
                    self.reached.hit(Probe::WaitingRefusalEndedCaller);
                    self.finish(
                        sequence,
                        Err(SendError::NeverRan(NeverRan::Refused(reason))),
                    );
                } else {
                    self.reached.hit(Probe::WaitingRefusalDrewBudget);
                    self.wait_or_end(now, sequence);
                }
            }
            // A full mailbox can clear up. Only a client that asked the helper for a budget has said
            // it wants the wait. The actor did not move, so the route and the target stand.
            RefuseReason::MailboxFull => {
                if y.helper {
                    self.reached.hit(Probe::MailboxFullWaited);
                    self.wait_or_end(now, sequence);
                } else {
                    self.reached.hit(Probe::MailboxFullEnded);
                    self.finish(
                        sequence,
                        Err(SendError::NeverRan(NeverRan::Refused(reason))),
                    );
                }
            }
            // Waiting would not help, and it would add attempts to a hook that always fails.
            RefuseReason::LoadFailed | RefuseReason::OutOfFiles => {
                self.reached.hit(Probe::RefusalEndsEverySend);
                self.finish(
                    sequence,
                    Err(SendError::NeverRan(NeverRan::Refused(reason))),
                );
            }
        }
    }

    // ---- Picking a node when one is full ----

    fn place(&mut self, now: Now) {
        if now.mono_ms < self.leases_until_ms {
            self.reached.hit(Probe::LeaseCopyUsed);
            self.place_waiting(now);
        } else if !self.leases_reading {
            self.leases_reading = true;
            self.leases_incoming.clear();
            self.leases_pending.clear();
            self.leases_failed = false;
            self.counts.lease_reads += 1;
            let id = self.new_read(now, Operation::list(LEASE_PREFIX, None), Read::LeaseList);
            self.leases_pending.insert(id);
        }
    }
    fn lease_list(&mut self, now: Now, id: RequestId, response: Response) {
        self.leases_pending.remove(&id);
        if let Response::Listed { keys, next } = response {
            for key in keys {
                self.counts.lease_reads += 1;
                let read = self.new_read(now, Operation::get(key), Read::LeaseRecord);
                self.leases_pending.insert(read);
            }
            if let Some(token) = next {
                self.reached.hit(Probe::LeaseListContinued);
                self.counts.lease_reads += 1;
                let read = self.new_read(
                    now,
                    Operation::list(LEASE_PREFIX, Some(token)),
                    Read::LeaseList,
                );
                self.leases_pending.insert(read);
            }
        } else {
            self.leases_failed = true;
        }
        self.leases_done(now);
    }
    fn lease_record(&mut self, now: Now, id: RequestId, response: Response) {
        self.leases_pending.remove(&id);
        match response.object::<Lease>() {
            Ok(Some((lease, _))) => self.leases_incoming.push(Shown {
                node: lease.holder.node,
                address: lease.address,
                loaded: lease.loaded_actors,
                expires_ms: lease.expires_ms,
            }),
            Ok(None) => {}
            Err(_) => self.leases_failed = true,
        }
        self.leases_done(now);
    }
    fn leases_done(&mut self, now: Now) {
        if !self.leases_pending.is_empty() {
            return;
        }
        self.leases = std::mem::take(&mut self.leases_incoming);
        self.leases_reading = false;
        // A copy with a gap serves the sends waiting now, and the next refusal reads again.
        if self.leases_failed {
            self.reached.hit(Probe::LeaseCopyHadGap);
        } else {
            self.leases_until_ms = now.mono_ms.saturating_add(self.config.lease_copy_ms);
        }
        self.place_waiting(now);
    }
    /// The node showing the most room, other than the one that refused. A lease can be old, so this
    /// node may refuse too, which costs one more refusal.
    fn pick(&self, now: Now, refused: &Target) -> Option<Target> {
        let refused_node = refused.node().unwrap_or(self.process.node);
        self.leases
            .iter()
            .filter(|l| l.node != refused_node && l.expires_ms > now.wall_ms)
            .filter(|l| l.loaded < self.config.loaded_limit)
            .max_by_key(|l| {
                (
                    self.config.loaded_limit - l.loaded,
                    std::cmp::Reverse(l.node),
                )
            })
            .map(|l| {
                if l.node == self.process.node {
                    Target::Here
                } else {
                    Target::Peer {
                        node: l.node,
                        address: l.address.clone(),
                    }
                }
            })
    }
    fn place_waiting(&mut self, now: Now) {
        let placing: Vec<(u64, Target)> = self
            .sends
            .iter()
            .filter_map(|(sequence, y)| match &y.stage {
                Stage::Placing { refused } => Some((*sequence, refused.clone())),
                _ => None,
            })
            .collect();
        for (sequence, refused) in placing {
            let pick = self.pick(now, &refused);
            let Some(y) = self.sends.get_mut(&sequence) else {
                continue;
            };
            match pick {
                Some(target) => {
                    self.reached.hit(if target == Target::Here {
                        Probe::PickedThisNode
                    } else {
                        Probe::PickedAnotherNode
                    });
                    y.target = Some(target);
                }
                // No node shows room, so the sender sends once more and lets the message wait.
                None => {
                    self.reached.hit(Probe::NoNodeShowedRoom);
                    y.may_wait = true;
                    y.target = Some(refused);
                }
            }
            self.go(now, sequence);
        }
    }

    // ---- The receiving node ----

    fn new_arrival(
        &mut self,
        origin: Origin,
        actor: String,
        payload: Payload,
        limit_ms: Option<u64>,
        may_wait: bool,
    ) -> MessageId {
        self.next_message = self
            .next_message
            .checked_add(1)
            .expect("message id exhausted");
        let id = self.next_message;
        self.arrivals.insert(
            id,
            Arrival {
                origin,
                actor,
                payload,
                limit_ms,
                may_wait,
                stage: ArrivalStage::Held,
            },
        );
        self.held += 1;
        self.counts.highest_arrivals_held = self.counts.highest_arrivals_held.max(self.held);
        id
    }
    fn remove_arrival(&mut self, id: MessageId) -> Option<Arrival> {
        let a = self.arrivals.remove(&id)?;
        if a.stage == ArrivalStage::Held {
            self.held -= 1;
        }
        Some(a)
    }
    fn arrived(&mut self, now: Now, stream: u64, envelope: Envelope, local: Local) {
        if let Some(answer) = self.answer_to_a_copy(&envelope) {
            self.out.push(Effect::Respond { stream, answer });
            return;
        }
        // A frame with no body, or a kind this build does not run, ends at once at the sender.
        let Some(payload) = Payload::arrived(envelope.kind, &envelope.actor) else {
            self.reached.hit(Probe::ArrivalWithNoBody);
            self.out.push(Effect::Respond {
                stream,
                answer: (&RefuseReason::LoadFailed).into(),
            });
            return;
        };
        if !local.holds && self.held >= self.config.arrival_limit {
            self.counts.over_arrival_limit += 1;
            self.reached.hit(Probe::ArrivalLimitReached);
            self.out.push(Effect::Respond {
                stream,
                answer: (&RefuseReason::Overloaded).into(),
            });
            return;
        }
        let actor = envelope.actor;
        let writing = self.giving.contains_key(&actor);
        let id = self.new_arrival(
            Origin::Stream(stream),
            actor.clone(),
            payload,
            envelope.limit_ms,
            envelope.may_wait_for_room,
        );
        if writing {
            self.hold_behind_write(now, &actor, id);
        } else if local.holds {
            self.hand_over(id);
        } else {
            self.join_lookup(now, &actor, None, Some(id));
        }
    }
    /// A frame is one try at a send, so it runs once, or a caller told it was refused, or that it
    /// never ran, could still have its message run. This notes a frame and comes back with nothing the
    /// first time, or with what to say to one that must not run: a copy of one read before, whatever
    /// became of it, or one too old to tell from a copy. A sender's new try is a new frame, and so is
    /// a caller's own retry, which is a new send.
    fn answer_to_a_copy(&mut self, envelope: &Envelope) -> Option<Answer> {
        let process = Process {
            node: envelope.sender_node,
            boot: envelope.sender_boot,
        };
        let frame = (envelope.sequence, envelope.attempt);
        let remembered = self.config.frames_remembered;
        let read = self.frames_of(process);
        if read.forgotten.is_some_and(|line| frame <= line) {
            let why = "this frame is too old to tell from a copy".to_owned();
            return Some(Answer {
                kind: Some(answer::Kind::Unknown(why)),
            });
        }
        if !read.frames.insert(frame) {
            return Some(Answer {
                kind: Some(answer::Kind::Copy(Copied {})),
            });
        }
        if read.frames.len() > remembered {
            read.forgotten = read.frames.pop_first();
        }
        None
    }
    /// What this process has read of a sending process. A boot read for the first time pushes out the one of its
    /// node first read longest ago, since a boot's number is fresh and says nothing of its age. That one has stopped,
    /// and only a copy of its can still come, so it keeps a line above all it ever sent: forgetting it outright would
    /// let that copy run as a frame never read.
    fn frames_of(&mut self, process: Process) -> &mut FramesRead {
        if !self.frames_read.contains_key(&process) {
            let boots = self.boots_read.entry(process.node).or_default();
            boots.push_back(process.boot);
            if boots.len() > BOOTS_REMEMBERED
                && let Some(boot) = boots.pop_front()
            {
                let node = process.node;
                let only_a_line = FramesRead {
                    frames: BTreeSet::new(),
                    forgotten: Some((u64::MAX, u32::MAX)),
                };
                self.frames_read.insert(Process { node, boot }, only_a_line);
            }
        }
        self.frames_read.entry(process).or_default()
    }
    /// The message waits until this node's write of the record has ended.
    fn hold_behind_write(&mut self, _now: Now, actor: &str, id: MessageId) {
        self.reached.hit(Probe::HeldBehindWrite);
        if let Some(giving) = self.giving.get_mut(actor) {
            giving.later.push(id);
        }
    }
    fn arrival_found(&mut self, now: Now, id: MessageId, found: &Found) {
        let Some(a) = self.arrivals.get(&id) else {
            return;
        };
        let actor = a.actor.clone();
        match found {
            Found::Named { node, address } => {
                let reason = RefuseReason::Moved {
                    node: *node,
                    address: address.clone(),
                };
                self.refuse_arrival(now, id, &reason);
            }
            Found::Free { own } => self.ask_local(&actor, id, own.clone()),
            Found::Failed => self.refuse_arrival(now, id, &RefuseReason::Fenced),
        }
    }
    fn refuse_arrival(&mut self, now: Now, id: MessageId, reason: &RefuseReason) {
        if let Some(a) = self.remove_arrival(id) {
            self.answer(now, a.origin, reason.into());
        }
    }
    fn ask_local(&mut self, actor: &str, id: MessageId, own: Option<OwnRecord>) {
        let asking = self.asking.entry(actor.to_owned()).or_default();
        let first = asking.is_empty();
        asking.push((id, own));
        if first {
            self.out.push(Effect::AskLocal {
                actor: actor.to_owned(),
            });
        }
    }
    /// The table for a message whose actor this node may claim. Only a fresh `Local` can say it is
    /// full, because the read that got here took time.
    fn local_is(&mut self, now: Now, actor: &str, local: Local) {
        let Some(asked) = self.asking.remove(actor) else {
            return;
        };
        for (id, own) in asked {
            let Some(a) = self.arrivals.get(&id) else {
                continue;
            };
            if self.giving.contains_key(actor) {
                self.hold_behind_write(now, actor, id);
            } else if local.holds || local.room || a.may_wait {
                self.hand_over(id);
            } else if let Some(own) = own {
                // A full node still named by the record gives it up before it refuses.
                self.reached.hit(Probe::GiveUpAsked);
                self.giving.insert(
                    actor.to_owned(),
                    Giving {
                        first: id,
                        later: vec![],
                    },
                );
                self.out.push(Effect::GiveUp {
                    actor: actor.to_owned(),
                    etag: own.etag,
                    epoch: own.epoch,
                });
            } else {
                self.refuse_arrival(now, id, &RefuseReason::AtCapacity);
            }
        }
    }
    fn gave_up(&mut self, now: Now, actor: &str, result: GiveUpResult) {
        let Some(giving) = self.giving.remove(actor) else {
            return;
        };
        match result {
            GiveUpResult::Stored => {
                self.reached.hit(Probe::GiveUpStored);
                self.refuse_arrival(now, giving.first, &RefuseReason::AtCapacity);
                for id in giving.later {
                    self.join_lookup(now, actor, None, Some(id));
                }
            }
            // The table applies again, to what the record says now.
            GiveUpResult::Changed => {
                self.reached.hit(Probe::GiveUpChanged);
                self.join_lookup(now, actor, None, Some(giving.first));
                for id in giving.later {
                    self.join_lookup(now, actor, None, Some(id));
                }
            }
            // It may have landed, and refusing as fenced stays true because no handler ran.
            GiveUpResult::Unknown => {
                self.reached.hit(Probe::GiveUpUnknown);
                self.refuse_arrival(now, giving.first, &RefuseReason::Fenced);
                for id in giving.later {
                    self.refuse_arrival(now, id, &RefuseReason::Fenced);
                }
            }
        }
    }
    fn hand_over(&mut self, id: MessageId) {
        let Some(a) = self.arrivals.get_mut(&id) else {
            return;
        };
        if a.stage == ArrivalStage::Held {
            self.held -= 1;
        }
        a.stage = ArrivalStage::WithExecution;
        let actor = a.actor.clone();
        self.out.push(match &mut a.payload {
            Payload::Body(body) => Effect::Receive(Message {
                id,
                actor,
                body: std::mem::take(body),
                limit_ms: a.limit_ms,
                may_wait_for_room: a.may_wait,
            }),
            Payload::Wake(entry) => Effect::Wake {
                message: id,
                actor,
                entry: std::mem::take(entry),
            },
        });
    }
    fn answer(&mut self, now: Now, origin: Origin, answer: Answer) {
        match origin {
            Origin::Stream(stream) => self.out.push(Effect::Respond { stream, answer }),
            Origin::Here(sequence) => self.answered(now, sequence, answer),
        }
    }

    // ---- Time ----

    fn timer(&mut self, now: Now) {
        let expired: Vec<RequestId> = self
            .reads
            .iter()
            .filter(|(_, (until, _))| *until <= now.mono_ms)
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            self.reached.hit(Probe::ReadTimedOut);
            self.completed(now, id, Response::Failed("the read took too long".into()));
        }
        let opening: Vec<u64> = self
            .conns
            .iter()
            .filter_map(|(peer, conn)| match conn {
                Conn::Opening { since_ms }
                    if since_ms.saturating_add(self.config.open_ms) <= now.mono_ms =>
                {
                    Some(*peer)
                }
                _ => None,
            })
            .collect();
        for peer in opening {
            self.reached.hit(Probe::OpenTimedOut);
            self.open_failed(now, peer);
        }
        let due: Vec<u64> = self.sends.keys().copied().collect();
        for sequence in due {
            let Some(y) = self.sends.get(&sequence) else {
                continue;
            };
            if y.wait_until_ms.is_some_and(|until| until <= now.mono_ms) {
                // Only an attempt that is out can have run.
                let result = if matches!(y.stage, Stage::Waiting { .. }) {
                    self.reached.hit(Probe::CallerLimitWithAttemptOut);
                    SendError::Unknown("the caller's time limit".into())
                } else {
                    self.reached.hit(Probe::CallerLimitNoAttemptOut);
                    SendError::NeverRan(NeverRan::NoConnection)
                };
                self.finish(sequence, Err(result));
            } else if matches!(y.stage, Stage::Backoff { until_ms } if until_ms <= now.mono_ms) {
                if y.target.is_some() {
                    self.go(now, sequence);
                } else {
                    self.resolve(now, sequence);
                }
            }
        }
    }
    fn stop(&mut self) {
        self.stopped = true;
        self.wakes.clear();
        let sequences: Vec<u64> = self.sends.keys().copied().collect();
        for sequence in sequences {
            let Some(y) = self.sends.get(&sequence) else {
                continue;
            };
            let result = if matches!(y.stage, Stage::Waiting { .. }) {
                self.reached.hit(Probe::StopWithAttemptOut);
                SendError::Unknown("this node stopped".into())
            } else {
                self.reached.hit(Probe::StopNoAttemptOut);
                SendError::NeverRan(NeverRan::NoConnection)
            };
            self.finish(sequence, Err(result));
        }
    }
}

#[cfg(test)]
mod tests;
