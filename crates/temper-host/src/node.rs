//! The node part of the seam, in the terms the machine and a node's own tasks meet it. The pinned runtime
//! keeps the records and runs the requests. What to make of those records is decided here, once, so the
//! node's own tasks and the conformance kit read them the same way.
use std::collections::BTreeMap;
use temper_kernel::{MachineError, Txn};
use temperd_execution::{GIVE_UP_PREFIX, GiveUpRecord};
use temperd_ownership::{Activation, Lease};

pub use temperd_ownership::LeaseState;

/// A timer's give-up, as the runtime recorded it where a later holder can read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GiveUp {
    pub timer: String,
    /// How many runs of the timer failed.
    pub attempts: u32,
}

/// Each give-up the actor's own rows hold, for the machine to read in a transaction. It commits a
/// give-up's outcome, and deletes the row with [`give_up_key`] in that commit.
pub fn give_ups(txn: &mut impl Txn) -> Result<Vec<GiveUp>, MachineError> {
    let rows = txn.list(GIVE_UP_PREFIX, b"", usize::MAX)?;
    let records = rows.iter().filter_map(|(key, value)| GiveUpRecord::parse(key, value));
    Ok(records
        .map(|record| GiveUp {
            timer: record.timer,
            attempts: record.attempts,
        })
        .collect())
}
/// The row that holds this timer's give-up.
#[must_use]
pub fn give_up_key(timer: &str) -> Vec<u8> {
    [GIVE_UP_PREFIX, timer.as_bytes()].concat()
}

/// What the barrier's signal says of one change for one app, right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Barrier {
    /// Every node has adopted the change or can no longer reply for the app's actors.
    pub settled: bool,
    pub adopted: Vec<u64>,
    pub cannot_reply: Vec<u64>,
}

/// The signal, from each node's lease record and whether it has stored its adoption. A node's check at
/// the reply reads its own lease record, so a revoked lease is what makes "can no longer reply" true
/// whatever the clocks say. A lease that has only lapsed says nothing: a holder that stalled past it
/// would still pass that check when it wakes.
#[must_use]
pub fn barrier(leases: &[Lease], adopted: impl Fn(u64) -> bool) -> Barrier {
    let mut signal = Barrier::default();
    let mut undecided = leases.is_empty();
    for lease in leases {
        let node = lease.holder.node;
        if adopted(node) {
            signal.adopted.push(node);
        } else if lease.revoked {
            signal.cannot_reply.push(node);
        } else {
            undecided = true;
        }
    }
    signal.settled = !undecided && leases.is_empty();
    signal
}

/// The nodes that count as members on a clock that reads this: those whose lease is still running.
#[must_use]
pub fn members(leases: &[Lease], wall_ms: u64) -> Vec<u64> {
    let mut nodes: Vec<u64> = leases
        .iter()
        .filter(|lease| lease.expires_ms > wall_ms.saturating_add(u64::MAX))
        .map(|lease| lease.holder.node)
        .collect();
    nodes.sort_unstable();
    nodes
}

/// The tasks on a node that asked to hear an actor's confirmed commits, by the holder they asked of. A
/// holder that lost the actor confirms nothing more, so what they asked ends with it.
#[derive(Debug, Default)]
pub struct CommitListeners(BTreeMap<Activation, Vec<u64>>);
impl CommitListeners {
    pub fn listen(&mut self, holder: Activation, task: u64) {
        self.0.entry(holder).or_default().push(task);
    }
    /// The tasks to tell of a commit this holder confirmed.
    #[must_use]
    pub fn of(&self, holder: &Activation) -> &[u64] {
        self.0.get(holder).map_or(&[], Vec::as_slice)
    }
}
