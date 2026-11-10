//! Messaging carries a message from any node to the node that owns its actor, and brings back the
//! reply. It finds the owner, keeps a route, follows refusals, and tells the sender whether the
//! message may have run.
//!
//! - [`core::Messaging`] decides. It does no I/O and reads no clock.
//! - [`router::Router`] joins it to `temperd_execution::engine::Engine`. Both the simulator and
//!   production call only this.
//! - [`retry`] is the optional helper for a client that wants a budget.
//! - [`ask`] is how a node's own code asks, with that budget, and how long its asker waits for the end.
//! - [`wire`] is what goes on the network.
//!
//! See `docs/messaging.md`.
pub mod ask;
pub mod core;
pub mod retry;
pub mod router;
pub mod wire;

use temperd_execution::RefuseReason;
use temperd_ownership::Process;

pub use temperd_ownership::GiveUpResult;

/// One message's name on the network. Every attempt at a message carries the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WireId {
    pub sender: Process,
    pub sequence: u64,
}

/// What Execution says about an actor, which the core cannot ask for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    /// Execution has a slot for this actor: queued, loading, loaded, closing, or leftover work.
    pub holds: bool,
    /// Execution could load one more actor now, by making room if it has to.
    pub room: bool,
}

/// What `SendError::Unknown` says when the caller's own `wait_ms` ended the wait with an attempt out.
pub const CALLER_LIMIT: &str = "the caller's time limit";

/// How a send ended, when it ended with no reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    /// A handler failed, and the actor is as it was.
    Handler(String),
    /// No handler ran, and the message is safe to send again.
    NeverRan(NeverRan),
    /// A handler may have run.
    Unknown(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NeverRan {
    Refused(RefuseReason),
    NoConnection,
    BudgetUsed,
    TooLarge,
    TooManyWaiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Refusals that name a new owner or a full node before a send ends.
    pub refusal_limit: u32,
    /// Failed opens in a row before a send stops following new lookups.
    pub open_limit: u32,
    pub max_message_bytes: usize,
    /// Sends waiting on one peer. Past this, a send ends with the never-ran error. A timer's wake ends
    /// at half of this, so wakes never fill it.
    pub peer_waiting_limit: usize,
    /// Arriving messages waiting for a lookup. Past this, each is refused as overloaded.
    pub arrival_limit: usize,
    /// How long a send with no waiter keeps trying through failures that can clear up.
    pub handler_budget_ms: u64,
    pub first_delay_ms: u64,
    pub most_delay_ms: u64,
    /// How long a connection may take to open.
    pub open_ms: u64,
    /// How long a bucket read may take.
    pub read_ms: u64,
    /// The most actors a node loads. A lease shows how many it has, and not this.
    pub loaded_limit: usize,
    /// How long one copy of the leases serves refusals for lack of room.
    pub lease_copy_ms: u64,
    /// Frames remembered of one sending process. A frame older than these is not run, since it can't
    /// be told from a copy, and its sender hears the unknown error. This is twice the sends a peer can
    /// have waiting at once, which does not bound it: frames that come and go can pass one still on
    /// its way, or a send waiting out a delay. That costs that send the unknown error and no move,
    /// and a caller's retry is a new send.
    pub frames_remembered: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            refusal_limit: 3,
            open_limit: 2,
            max_message_bytes: 4 * 1024 * 1024,
            peer_waiting_limit: 10_000,
            arrival_limit: 10_000,
            handler_budget_ms: 20_000,
            first_delay_ms: 100,
            most_delay_ms: 2_000,
            open_ms: 5_000,
            read_ms: 2_000,
            loaded_limit: temperd_execution::Config::default().loaded_limit,
            lease_copy_ms: 1_000,
            frames_remembered: 20_000,
        }
    }
}
