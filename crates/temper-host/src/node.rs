//! The node part of the seam, in the terms the machine and a node's own tasks meet it. The pinned runtime
//! keeps the records and runs the requests. What to make of those records is decided here, once, so the
//! node's own tasks and the conformance kit read them the same way.
use std::collections::BTreeMap;
use temperd_ownership::Activation;

pub use temperd_ownership::LeaseState;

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
