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
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};
use temperd_execution::{
    Message, MessageId, Outcome, RefuseReason, actor::Release, parse_entry_key_of,
};
use temperd_ownership::{
    GiveUpResult, Lease, Now, Owner, OwnerRead, Process, Request, RequestId, lease_key, owner_key,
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
        /// A request at the node's edge waits on this send's answer (Execution's `Message::live`).
        live: bool,
    },
    /// A scan found a wake entry due for an actor not loaded here. A wake takes the send loop, with
    /// placement, and has no caller, no budget and no wait for room. The next scan does the retrying.
    Wake {
        actor: String,
        entry: String,
        local: Local,
    },
    /// A wake this node handed over has reached its actor, loaded or claimed here.
    WakeTaken {
        actor: String,
    },
    /// A wake this node handed over could not load its actor.
    WakeRefused {
        actor: String,
    },
    /// A wake this node handed over found the actor's record naming another node.
    WakeMoved {
        actor: String,
        node: u64,
        address: String,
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
    /// Hand a wake to this node's timers, which load the actor if they need to.
    Wake {
        actor: String,
        entry: String,
    },
    /// How a wake ended. Any ending but a loaded actor drops it, and a later scan sends it again.
    WakeEnded {
        actor: String,
        result: Result<Vec<u8>, SendError>,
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
    /// No owner record exists, so this node may claim the actor, and the claim may start from
    /// this read. A record whose holder lapsed or gave it up is `Free`, not this.
    Absent,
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

/// A send in progress.
#[derive(Debug)]
struct Send {
    call: u64,
    actor: String,
    body: Vec<u8>,
    limit_ms: Option<u64>,
    wait_until_ms: Option<u64>,
    has_caller: bool,
    /// When the budget ends, for a send that has one.
    budget_until_ms: Option<u64>,
    /// The client asked for this budget through the retry helper.
    helper: bool,
    /// This carries a wake, and `body` holds the entry's key.
    wake: bool,
    /// A request at the node's edge waits on its answer.
    live: bool,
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
    /// What the last lookup read of the owner record, for a claim to start from.
    known_owner: Option<OwnerRead>,
    /// A lookup has just said this node may claim the actor, so an attempt here needs no other.
    looked: bool,
    /// Execution has a slot for the actor, so the message needs no lookup.
    held_here: bool,
    /// This node has no such actor type or is shutting down, and the send went straight to the picker with no further refusal.
    skipped_here: bool,
    /// This node refused this send as shutting down, so a free actor has to go to another node.
    leaving: bool,
    /// Nodes that refused this send because they cannot run it, since its last wait.
    cannot: BTreeSet<u64>,
    /// Nodes that refused this send for lack of room.
    full: BTreeSet<u64>,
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
    /// The message's name on the network: its sender's process and that sender's sequence for it, as its frame said,
    /// or this node's own for a send that arrives here (v2's own patch, decision 188: DST names the call a run serves).
    wire: WireId,
    actor: String,
    body: Vec<u8>,
    limit_ms: Option<u64>,
    may_wait: bool,
    /// This carries a wake, and `body` holds the entry's key.
    wake: bool,
    /// A request at the node's edge waits on its answer.
    live: bool,
    stage: ArrivalStage,
    /// What its lookup read of the owner record, for Execution's claim to start from.
    known_owner: Option<OwnerRead>,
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
    /// What the first message hears once the record names nobody.
    reason: RefuseReason,
}

/// What this node's release lacks for a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lack {
    ActorType,
    Message,
}

/// What the picker found.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    /// The capable node showing the most room.
    Room(Target),
    /// Capable nodes exist. None shows room, or each has refused for lack of it, so the message may wait on this one.
    NoRoom(Target),
    /// No node can run this, as far as this copy of the leases shows.
    NoNode,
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
    actor_types: Vec<String>,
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
}

#[derive(Debug)]
pub struct Messaging {
    process: Process,
    config: Config,
    /// What this node's release can run. None says nothing, and every message goes through.
    release: Option<Arc<dyn Release>>,
    next_sequence: u64,
    next_read: u64,
    next_message: MessageId,
    routes: BTreeMap<String, Target>,
    conns: BTreeMap<u64, Conn>,
    addresses: BTreeMap<u64, String>,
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
    /// Wakes handed over and waiting to hear how they ended, by actor. Timers and Execution speak of
    /// the actor and not of one wake, so what they say answers every wake for it.
    wakes: BTreeMap<String, Vec<MessageId>>,
    leases: Vec<Shown>,
    leases_until_ms: u64,
    leases_reading: bool,
    leases_failed: bool,
    leases_pending: BTreeSet<RequestId>,
    leases_incoming: Vec<Shown>,
    counts: Counts,
    stopped: bool,
    /// The first actor this node tried itself though it can't run its type, and no record or slot here named it. A
    /// sender without the type skips its own node (`models/actor_deploy.qnt`'s `ownSkipped`), so `validate` fails on it.
    tried_without_the_type: Option<String>,
    reached: Reached<Probe>,
    out: Vec<Effect>,
}

impl Messaging {
    #[must_use]
    pub const fn new(process: Process, config: Config) -> Self {
        Self {
            process,
            config,
            release: None,
            next_sequence: 0,
            next_read: 0,
            next_message: 0,
            routes: BTreeMap::new(),
            conns: BTreeMap::new(),
            addresses: BTreeMap::new(),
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
            wakes: BTreeMap::new(),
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
            },
            stopped: false,
            tried_without_the_type: None,
            reached: Reached::new(),
            out: vec![],
        }
    }
    /// What this node's release can run, from now on.
    pub fn set_release(&mut self, release: Arc<dyn Release>) {
        self.release = Some(release);
    }
    /// What this node's release lacks for a message. It reads the address and the message's name.
    fn lacks(&self, actor: &str, body: &[u8], wake: bool) -> Option<Lack> {
        let release = self.release.as_ref()?;
        if !release.runs(actor) {
            Some(Lack::ActorType)
        } else if !wake && !release.knows(actor, body) {
            Some(Lack::Message)
        } else {
            None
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
        self.sends.values().filter_map(|send| {
            let entry = send.wake.then(|| std::str::from_utf8(&send.body).ok())??;
            Some((send.actor.as_str(), entry))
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
    /// The sequence of the newest send in progress for this call, if one is (v2's own patch, decision 188).
    #[must_use]
    pub fn sequence_of_call(&self, call: u64) -> Option<u64> {
        self.sends
            .iter()
            .rev()
            .find_map(|(sequence, y)| (y.call == call).then_some(*sequence))
    }
    /// The network name of a message this core holds or Execution has, by its message ID (v2's own patch,
    /// decision 188).
    #[must_use]
    pub fn arrival_wire(&self, id: MessageId) -> Option<WireId> {
        self.arrivals.get(&id).map(|a| a.wire)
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
        sends
            .chain(reads)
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
                live,
            } => self.send(
                now, call, actor, body, limit_ms, wait_ms, has_caller, retry_ms, local, live,
            ),
            Event::Wake {
                actor,
                entry,
                local,
            } => self.wake(now, actor, entry, local),
            Event::WakeTaken { actor } => self.wake_answer(now, &actor, &Answer::wake_taken()),
            // Nothing ran, and the record may say something else by now.
            Event::WakeRefused { actor } => {
                self.reached.hit(Probe::WakeRefused);
                self.wake_answer(now, &actor, &(&RefuseReason::Fenced).into());
            }
            Event::WakeMoved {
                actor,
                node,
                address,
            } => {
                self.reached.hit(Probe::WakeMoved);
                let reason = RefuseReason::Moved { node, address };
                self.wake_answer(now, &actor, &(&reason).into());
            }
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
            Event::Stop => self.stop(now),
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
        body: Vec<u8>,
        limit_ms: Option<u64>,
        wait_ms: Option<u64>,
        has_caller: bool,
        retry_ms: Option<u64>,
        local: Local,
        live: bool,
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
        if body.len() > self.config.max_message_bytes {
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
        // A send with no waiter has the budget, and a client can ask for one through the helper.
        let budget_ms = retry_ms.or((!has_caller).then_some(self.config.handler_budget_ms));
        let send = Send {
            call,
            actor,
            body,
            limit_ms,
            wait_until_ms: wait_ms.map(|w| now.mono_ms.saturating_add(w)),
            has_caller,
            budget_until_ms: budget_ms.map(|b| now.mono_ms.saturating_add(b)),
            helper: retry_ms.is_some(),
            wake: false,
            live,
            next_delay_ms: self.config.first_delay_ms,
            stage: Stage::Resolving,
            target: None,
            attempts: 0,
            refusals: 0,
            retries: 0,
            opens: 0,
            failed_at: None,
            may_wait: false,
            own: None,
            known_owner: None,
            looked: false,
            held_here: local.holds,
            skipped_here: false,
            leaving: false,
            cannot: BTreeSet::new(),
            full: BTreeSet::new(),
        };
        self.begin(now, sequence, send);
    }
    /// A wake is a small frame of the node's own, so the limit on a message's size does not apply.
    fn wake(&mut self, now: Now, actor: String, entry: String, local: Local) {
        if self.stopped {
            self.reached.hit(Probe::SendWhileStopped);
            self.out.push(Effect::WakeEnded {
                actor,
                result: Err(SendError::NeverRan(NeverRan::Refused(
                    RefuseReason::ShuttingDown,
                ))),
            });
            return;
        }
        self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .expect("message sequence exhausted");
        let sequence = self.next_sequence;
        let send = Send {
            call: 0,
            actor,
            body: entry.into_bytes(),
            limit_ms: None,
            wait_until_ms: None,
            has_caller: false,
            budget_until_ms: None,
            helper: false,
            wake: true,
            live: false,
            next_delay_ms: self.config.first_delay_ms,
            stage: Stage::Resolving,
            target: None,
            attempts: 0,
            refusals: 0,
            retries: 0,
            opens: 0,
            failed_at: None,
            may_wait: false,
            own: None,
            known_owner: None,
            looked: false,
            held_here: local.holds,
            skipped_here: false,
            leaving: false,
            cannot: BTreeSet::new(),
            full: BTreeSet::new(),
        };
        self.begin(now, sequence, send);
    }
    fn begin(&mut self, now: Now, sequence: u64, mut send: Send) {
        let actor = send.actor.clone();
        let target = if send.held_here {
            Some(Target::Here)
        } else {
            self.routes.get(&actor).cloned()
        };
        send.target.clone_from(&target);
        self.sends.insert(sequence, send);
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
                let limit = if y.wake {
                    self.config.peer_waiting_limit.div_ceil(2)
                } else {
                    self.config.peer_waiting_limit
                };
                if waiting >= limit {
                    self.counts.over_peer_limit += 1;
                    self.reached.hit(Probe::PeerLimitReached);
                    if y.wake {
                        let entry = String::from_utf8_lossy(&y.body).into_owned();
                        self.out.push(Effect::WakeNotSent { entry });
                    }
                    self.finish(sequence, Err(SendError::NeverRan(NeverRan::TooManyWaiting)));
                    return;
                }
                match self.conns.get(&node) {
                    Some(Conn::Open) => self.transmit(sequence, node, address),
                    Some(Conn::Opening { .. }) => {
                        self.set_stage(sequence, Stage::Opening { peer: node });
                    }
                    None => {
                        self.addresses.insert(node, address.clone());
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
            kind: Some(if y.wake {
                envelope::Kind::Wake(y.body.clone())
            } else {
                envelope::Kind::Body(y.body.clone())
            }),
            attempt: y.attempts,
            live: y.live,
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
        let known_owner = y.known_owner.take();
        let (actor, body, limit_ms, may_wait, wake, live) = (
            y.actor.clone(),
            y.body.clone(),
            y.limit_ms,
            y.may_wait,
            y.wake,
            y.live,
        );
        if own.is_none() && !held_here && self.lacks(&actor, &[], true).is_some() {
            self.tried_without_the_type
                .get_or_insert_with(|| actor.clone());
        }
        self.set_stage(
            sequence,
            Stage::Waiting {
                target: Target::Here,
            },
        );
        let wire = WireId {
            sender: self.process,
            sequence,
        };
        let id = self.new_arrival(Arrival {
            origin: Origin::Here(sequence),
            wire,
            actor: actor.clone(),
            body,
            limit_ms,
            may_wait,
            wake,
            live,
            stage: ArrivalStage::Held,
            known_owner,
        });
        let lacks = self
            .arrivals
            .get(&id)
            .and_then(|a| self.lacks(&actor, &a.body, wake));
        if self.giving.contains_key(&actor) {
            self.hold_behind_write(now, &actor, id);
        } else if held_here {
            self.hand_over_held(now, id, lacks);
        } else if may_wait && lacks.is_none() {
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
        if y.wake {
            self.out.push(Effect::WakeEnded {
                actor: y.actor,
                result,
            });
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
        let response = response.unless_refused();
        let Some((_, read)) = self.reads.remove(&id) else {
            return;
        };
        match read {
            Read::Owner { actor } => match response.object::<Owner>() {
                Ok(None) => self.found(now, &actor, Found::Absent),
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
        let Some(actor) = self.sends.get(&sequence).map(|y| y.actor.clone()) else {
            return;
        };
        let runs_here = self.lacks(&actor, &[], true).is_none();
        let Some(y) = self.sends.get_mut(&sequence) else {
            return;
        };
        let target = match found {
            // Nothing names this node, so it has nothing to give up and no reason to spend a refusal on itself.
            Found::Free { own: None } | Found::Absent if !runs_here || y.leaving => {
                self.reached.hit(if y.leaving {
                    Probe::LeftStoppingNode
                } else {
                    Probe::SkippedOwnNode
                });
                y.skipped_here = true;
                y.cannot.insert(self.process.node);
                self.routes.remove(&actor);
                // A node it could not open is no use to this send, and nothing else stops it picking that node for ever.
                if let Some(failed) = y.failed_at.take() {
                    y.cannot.insert(failed);
                }
                if y.opens >= self.config.open_limit {
                    self.reached.hit(Probe::FailedOpenSameAnswer);
                    if Self::ends_now(y) {
                        self.reached.hit(Probe::FailedOpenEndedSend);
                        self.finish(sequence, Err(SendError::NeverRan(NeverRan::NoConnection)));
                    } else {
                        y.cannot.clear();
                        y.target = None;
                        self.wait_or_end(now, sequence);
                    }
                    return;
                }
                self.set_stage(
                    sequence,
                    Stage::Placing {
                        refused: Target::Here,
                    },
                );
                self.place(now);
                return;
            }
            Found::Named { node, address } => Target::Peer {
                node: *node,
                address: address.clone(),
            },
            Found::Free { own } => {
                y.own.clone_from(own);
                y.known_owner = None;
                y.looked = true;
                Target::Here
            }
            Found::Absent => {
                y.own = None;
                y.known_owner = Some(OwnerRead::Absent);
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
        // The lease names another address than the open connection reaches, so that connection is to an older process. Only a
        // lookup says so, because a route or a copy of the leases can be older than the connection.
        if let Target::Peer { node, address } = &target
            && self.conns.get(node) == Some(&Conn::Open)
            && self.addresses.get(node) != Some(address)
        {
            self.reached.hit(Probe::AddressChanged);
            self.broke(now, *node);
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

    // ---- The connection ----

    fn opened(&mut self, _now: Now, peer: u64) {
        self.conns.insert(peer, Conn::Open);
        let opening: Vec<(u64, String)> = self
            .sends
            .iter()
            .filter(|(_, y)| y.stage == Stage::Opening { peer })
            .filter_map(|(sequence, y)| match &y.target {
                Some(Target::Peer { address, .. }) => Some((*sequence, address.clone())),
                _ => None,
            })
            .collect();
        for (sequence, address) in opening {
            self.transmit(sequence, peer, address);
        }
    }
    /// Nothing left on this connection, which is a proof. The route goes, and one fresh lookup
    /// comes before any error.
    fn open_failed(&mut self, now: Now, peer: u64) {
        self.reached.hit(Probe::OpenFailed);
        self.conns.remove(&peer);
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
                y.full
                    .insert(refused_target.node().unwrap_or(self.process.node));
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
            // This node will not run it, so another has to. The limit of three is the only thing that ends this.
            RefuseReason::CannotRun => {
                self.reached.hit(Probe::CannotRunHeard);
                y.refusals += 1;
                y.cannot
                    .insert(refused_target.node().unwrap_or(self.process.node));
                self.routes.remove(&actor);
                if y.refusals >= self.config.refusal_limit {
                    self.counts.refusal_limit_ended += 1;
                    self.reached.hit(Probe::RefusalLimitReached);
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
            // The actor may be free moments later, so these are the refusals that have to wait. An owner on an older release
            // may be the only node allowed to run the actor, and it may upgrade.
            RefuseReason::Fenced
            | RefuseReason::ShuttingDown
            | RefuseReason::Overloaded
            | RefuseReason::WrongRelease => {
                if reason == RefuseReason::WrongRelease {
                    self.reached.hit(Probe::WrongReleaseHeard);
                }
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
                    // A node shutting down will not take this later in the budget, so the picker skips it, and this one's own
                    // refusal sends a free actor to another node. The refusal came before any claim or handler.
                    if reason == RefuseReason::ShuttingDown {
                        y.cannot
                            .insert(refused_target.node().unwrap_or(self.process.node));
                        y.leaving |= refused_target == Target::Here;
                    }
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
                actor_types: lease.actor_types,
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
    /// Keep the nodes that can run this, skip every node that refused it, and take the most room. A lease can be old, so this
    /// node may refuse too, which costs one more refusal. It also says what it left out, for the probes.
    fn pick(&self, now: Now, refused: &Target, y: &Send) -> (Pick, [bool; 3]) {
        let actor_type = self.release.as_ref().map(|r| r.type_of(&y.actor));
        let listed = |l: &Shown| {
            l.actor_types.is_empty()
                || actor_type.is_none_or(|t| l.actor_types.iter().any(|listed| listed == t))
        };
        let shown_room = |l: &Shown| l.loaded < self.config.loaded_limit;
        let live = || self.leases.iter().filter(|l| l.expires_ms > now.wall_ms);
        let left_out = [
            live().any(|l| !listed(l)),
            live().any(|l| listed(l) && y.cannot.contains(&l.node)),
            live().any(|l| listed(l) && y.full.contains(&l.node) && shown_room(l)),
        ];
        let capable = || live().filter(|l| listed(l) && !y.cannot.contains(&l.node));
        let most_room = |l: &&Shown| {
            (
                self.config.loaded_limit.saturating_sub(l.loaded),
                std::cmp::Reverse(l.node),
            )
        };
        let target = |l: &Shown| {
            if l.node == self.process.node {
                Target::Here
            } else {
                Target::Peer {
                    node: l.node,
                    address: l.address.clone(),
                }
            }
        };
        let room = capable()
            .filter(|l| !y.full.contains(&l.node) && shown_room(l))
            .max_by_key(most_room);
        let pick = if let Some(l) = room {
            Pick::Room(target(l))
        } else if !y
            .cannot
            .contains(&refused.node().unwrap_or(self.process.node))
        {
            // That node refused for lack of room, so it can run this. It is where the last send goes.
            Pick::NoRoom(refused.clone())
        } else if let Some(l) = capable().max_by_key(most_room) {
            Pick::NoRoom(target(l))
        } else {
            Pick::NoNode
        };
        (pick, left_out)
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
            let Some(y) = self.sends.get(&sequence) else {
                continue;
            };
            let (pick, left_out) = self.pick(now, &refused, y);
            for (hit, probe) in left_out.into_iter().zip([
                Probe::PickLeftOutType,
                Probe::PickLeftOutRefused,
                Probe::PickLeftOutFull,
            ]) {
                if hit {
                    self.reached.hit(probe);
                }
            }
            let Some(y) = self.sends.get_mut(&sequence) else {
                continue;
            };
            let never_ran = |reason| Err(SendError::NeverRan(NeverRan::Refused(reason)));
            match pick {
                Pick::Room(target) => {
                    self.reached.hit(if target == Target::Here {
                        Probe::PickedThisNode
                    } else {
                        Probe::PickedAnotherNode
                    });
                    y.target = Some(target);
                }
                // A wake does not wait for room. The next scan sends it again.
                Pick::NoRoom(_) if y.wake => {
                    self.reached.hit(Probe::WakeFoundNoRoom);
                    self.finish(sequence, never_ran(RefuseReason::AtCapacity));
                    continue;
                }
                // No node shows room, so the sender sends once more and lets the message wait.
                Pick::NoRoom(target) => {
                    self.reached.hit(Probe::NoNodeShowedRoom);
                    y.may_wait = true;
                    y.target = Some(target);
                }
                Pick::NoNode if y.wake => {
                    self.reached.hit(Probe::WakeFoundNoCapable);
                    self.finish(sequence, never_ran(RefuseReason::CannotRun));
                    continue;
                }
                Pick::NoNode if Self::ends_now(y) => {
                    self.reached.hit(Probe::NoCapableEnded);
                    self.finish(sequence, never_ran(RefuseReason::CannotRun));
                    continue;
                }
                // A new node may be restarting, or missing from this copy. A wait is also what lets a node that refused upgrade,
                // so each gets another chance after it, and the limit of three still holds.
                Pick::NoNode => {
                    self.reached.hit(Probe::NoCapableWaited);
                    y.cannot.clear();
                    y.target = None;
                    self.wait_or_end(now, sequence);
                    continue;
                }
            }
            self.go(now, sequence);
        }
    }

    // ---- The receiving node ----

    /// Holds a new arrival (its stage `Held`) and gives it the next message ID.
    fn new_arrival(&mut self, arrival: Arrival) -> MessageId {
        self.next_message = self
            .next_message
            .checked_add(1)
            .expect("message id exhausted");
        let id = self.next_message;
        self.arrivals.insert(id, arrival);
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
        // A frame with no body, or a wake whose entry is not this actor's, ends at once at the sender.
        // A wake's cleanup deletes any key it names but the actor's current, so a frame may name only
        // this actor's.
        let (body, wake) = match envelope.kind {
            Some(envelope::Kind::Body(body)) => (body, false),
            Some(envelope::Kind::Wake(entry))
                if std::str::from_utf8(&entry)
                    .is_ok_and(|entry| parse_entry_key_of(entry, &envelope.actor).is_some()) =>
            {
                (entry, true)
            }
            _ => {
                self.reached.hit(Probe::ArrivalWithNoBody);
                self.out.push(Effect::Respond {
                    stream,
                    answer: (&RefuseReason::LoadFailed).into(),
                });
                return;
            }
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
        let wire = WireId {
            sender: Process {
                node: envelope.sender_node,
                boot: envelope.sender_boot,
            },
            sequence: envelope.sequence,
        };
        let actor = envelope.actor;
        let writing = self.giving.contains_key(&actor);
        let id = self.new_arrival(Arrival {
            origin: Origin::Stream(stream),
            wire,
            actor: actor.clone(),
            body,
            limit_ms: envelope.limit_ms,
            may_wait: envelope.may_wait_for_room,
            wake,
            live: envelope.live,
            stage: ArrivalStage::Held,
            known_owner: None,
        });
        if writing {
            self.hold_behind_write(now, &actor, id);
        } else if local.holds {
            let lacks = self
                .arrivals
                .get(&id)
                .and_then(|a| self.lacks(&actor, &a.body, wake));
            self.hand_over_held(now, id, lacks);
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
    /// A message for an actor this node holds goes to Execution, unless this release has no handler for it. This node stays the
    /// owner, so the sender waits.
    fn hand_over_held(&mut self, now: Now, id: MessageId, lacks: Option<Lack>) {
        if lacks.is_some() {
            self.reached.hit(Probe::WrongReleaseRefused);
            self.refuse_arrival(now, id, &RefuseReason::WrongRelease);
        } else {
            self.hand_over(id);
        }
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
            Found::Absent => {
                if let Some(a) = self.arrivals.get_mut(&id) {
                    a.known_owner = Some(OwnerRead::Absent);
                }
                self.ask_local(&actor, id, None);
            }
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
            let may_wait = a.may_wait;
            let lacks = self.lacks(actor, &a.body, a.wake);
            if self.giving.contains_key(actor) {
                self.hold_behind_write(now, actor, id);
            } else if let Some(lacks) = lacks {
                self.refuse_for_release(now, actor, id, lacks, local, own);
            } else if local.holds || local.room || may_wait {
                self.hand_over(id);
            } else if let Some(own) = own {
                // A full node still named by the record gives it up before it refuses.
                self.give_up(actor, id, own, RefuseReason::AtCapacity);
            } else {
                self.refuse_arrival(now, id, &RefuseReason::AtCapacity);
            }
        }
    }
    fn give_up(&mut self, actor: &str, id: MessageId, own: OwnRecord, reason: RefuseReason) {
        self.reached.hit(Probe::GiveUpAsked);
        self.giving.insert(
            actor.to_owned(),
            Giving {
                first: id,
                later: vec![],
                reason,
            },
        );
        self.out.push(Effect::GiveUp {
            actor: actor.to_owned(),
            etag: own.etag,
            epoch: own.epoch,
        });
    }
    /// Refuse before any claim or handler, for a reason that says what the sender should do. A node that stays the owner makes
    /// it wait. Any other sends it to the picker, and a node the record names first gives up what it could never run.
    fn refuse_for_release(
        &mut self,
        now: Now,
        actor: &str,
        id: MessageId,
        lacks: Lack,
        local: Local,
        own: Option<OwnRecord>,
    ) {
        match (lacks, own) {
            (Lack::ActorType, Some(own)) if !local.holds => {
                self.reached.hit(Probe::CannotRunGaveUp);
                self.give_up(actor, id, own, RefuseReason::CannotRun);
            }
            (Lack::Message, Some(_)) => {
                self.reached.hit(Probe::WrongReleaseRefused);
                self.refuse_arrival(now, id, &RefuseReason::WrongRelease);
            }
            _ if local.holds => {
                self.reached.hit(Probe::WrongReleaseRefused);
                self.refuse_arrival(now, id, &RefuseReason::WrongRelease);
            }
            _ => {
                self.reached.hit(Probe::CannotRunRefused);
                self.refuse_arrival(now, id, &RefuseReason::CannotRun);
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
                self.refuse_arrival(now, giving.first, &giving.reason);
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
        if a.wake {
            let actor = a.actor.clone();
            let entry = String::from_utf8_lossy(&std::mem::take(&mut a.body)).into_owned();
            self.wakes.entry(actor.clone()).or_default().push(id);
            self.out.push(Effect::Wake { actor, entry });
            return;
        }
        let message = Message {
            id,
            actor: a.actor.clone(),
            body: std::mem::take(&mut a.body),
            limit_ms: a.limit_ms,
            may_wait_for_room: a.may_wait,
            known_owner: a.known_owner,
            live: a.live,
        };
        self.out.push(Effect::Receive(message));
    }
    /// How every wake handed over for this actor ended.
    fn wake_answer(&mut self, now: Now, actor: &str, answer: &Answer) {
        for id in self.wakes.remove(actor).unwrap_or_default() {
            if let Some(a) = self.remove_arrival(id) {
                self.answer(now, a.origin, answer.clone());
            }
        }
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
                    SendError::Unknown(crate::CALLER_LIMIT.into())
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
    fn stop(&mut self, now: Now) {
        self.stopped = true;
        // Execution answers for its messages. A stopping node's timers forget their waiting wakes,
        // so nothing else would answer these.
        let answer: Answer = (&RefuseReason::ShuttingDown).into();
        let actors: Vec<String> = self.wakes.keys().cloned().collect();
        for actor in actors {
            self.wake_answer(now, &actor, &answer);
        }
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
