//! What S-LOG-06's conformance kit asks of the simulator and of the seam's node part. This is the
//! surface alone, so that the kit's scenarios can name what they need and find it missing: nothing
//! here does anything yet, and the fault kinds in `FaultKind::KIT` never fire.
use crate::{Failure, NodeView, Scenario, Sim, World};
use temper_kernel::{ActorMachine, Row};

/// How a node-local task's question to an actor ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskAnswer {
    /// Its transaction is durable and its holder still owned the actor, so the task may go on.
    GoAhead(Vec<u8>),
    /// The run failed or could not commit, and nothing of it landed.
    Failed(String),
    /// The run may have landed, and its answer was blocked.
    Unknown(String),
}

/// A timer's give-up, as the runtime recorded it where a later holder can read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GiveUp {
    pub timer: String,
    /// How many runs of the timer failed.
    pub attempts: u32,
}

/// What the barrier's signal says of one change for one app, right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Barrier {
    /// Every node has adopted the change or can no longer reply for the app's actors.
    pub settled: bool,
    pub adopted: Vec<u64>,
    pub cannot_reply: Vec<u64>,
}

/// What a node knows of its own lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseState {
    /// Nothing can say.
    Unknown,
    Held,
    /// It ran out with nothing renewing it.
    Lapsed,
    /// It was taken away.
    Revoked,
}

/// One page of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub rows: Vec<Row>,
    /// How many rows the read went through to give these.
    pub rows_read: u64,
}

/// A database as it stood, ready to start another actor from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatabaseImage(pub Vec<u8>);

impl<M: ActorMachine + Default + Send + 'static> Sim<M> {
    /// From now on what this node writes to its disk fails as a full disk does.
    pub fn fill_disk(&mut self, _node: u64, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// This node's disk has room again.
    pub fn free_disk(&mut self, _node: u64, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// A task on this node asks an actor, held here or not, through the transaction, as work outside any
    /// handler does to journal and get its go-ahead. It ends in [`crate::Event::TaskAnswered`].
    pub fn ask_as_task(
        &mut self,
        _node: u64,
        _actor: &str,
        _task: u64,
        _body: &[u8],
        _scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        Ok(())
    }
    /// A task on this node asks to hear each commit this actor it holds confirms, from now on. Each
    /// comes in [`crate::Event::CommitHeard`].
    pub fn hear_commits(
        &mut self,
        _node: u64,
        _actor: &str,
        _task: u64,
        _scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        Ok(())
    }
    /// The machine on this node has adopted this change for this app.
    pub fn adopt_change(
        &mut self,
        _node: u64,
        _app: &str,
        _change: u64,
        _scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        Ok(())
    }
    /// What the barrier's signal says now. An app's actors are the ones named `<app>/...`.
    #[must_use]
    pub fn barrier(&self, _app: &str, _change: u64) -> Barrier {
        Barrier::default()
    }
    /// This node's lease is taken away.
    pub fn revoke_lease(&mut self, _node: u64, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// The nodes this node counts as members of the cluster.
    #[must_use]
    pub fn membership(&self, _node: u64) -> Vec<u64> {
        vec![]
    }
    /// Where this node says this actor is placed.
    #[must_use]
    pub const fn placement(&self, _node: u64, _actor: &str) -> Option<u64> {
        None
    }
    /// This node hands its actors on and takes no new ones.
    pub fn drain(&mut self, _node: u64, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// This node lets this actor go now, whatever its idle time.
    pub fn unload(&mut self, _node: u64, _actor: &str, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// This node keeps this actor loaded, however long it is idle, until it is unloaded.
    pub fn pin(&mut self, _node: u64, _actor: &str, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// One page of this prefix, from this key, of at most so many rows, read on this node through the
    /// seam's list. `None` while the node cannot read that actor.
    pub fn list_page(
        &mut self,
        _node: u64,
        _actor: &str,
        _prefix: &[u8],
        _start: &[u8],
        _limit: usize,
    ) -> Result<Option<Page>, String> {
        Ok(None)
    }
    /// The actor's database as its stored files had it at this time on the run's clock, if they do.
    pub fn read_stored_files_at(&mut self, _actor: &str, _at_ms: u64) -> Result<Option<DatabaseImage>, String> {
        Ok(None)
    }
    /// Start this actor, new, from this image, held by this node.
    pub fn create_actor_from_image(
        &mut self,
        _node: u64,
        _actor: &str,
        _image: &DatabaseImage,
        _scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        Ok(())
    }
}

impl NodeView<'_> {
    /// Each give-up recorded for this actor that this holder can read.
    pub fn timer_give_ups(&self, _actor: &str) -> Result<Vec<GiveUp>, String> {
        Ok(vec![])
    }
    /// How many reads this node's disk has served since it booted.
    #[must_use]
    pub const fn disk_reads(&self) -> u64 {
        0
    }
    /// What this node knows of its own lease.
    #[must_use]
    pub const fn lease_state(&self) -> LeaseState {
        LeaseState::Unknown
    }
}

impl World<'_> {
    /// The fastest and the slowest of a commit's trips to the store so far, on the run's clock.
    #[must_use]
    pub const fn store_trips_ms(&self) -> Option<(u64, u64)> {
        None
    }
}
