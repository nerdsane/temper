//! What S-LOG-06's conformance kit names and the pinned runtime does not offer yet: the items of the
//! seam's node part that no step or event reaches, and the conditions the simulator cannot make yet.
//!
//! This is a surface, with nothing behind it: each answer below is what a host with that item missing
//! has to say, so a kit scenario reaches its own assertion and says what is missing. Whatever the pinned
//! runtime already does, a scenario drives directly and does not go through here. The behaviour goes
//! behind these signatures in `temper_host::node`, in this folder and in `vendor/temperd`.
//!
//! What a scenario needs to hold one request of a node back while the rest go on, and to read which files
//! the bucket holds, is the simulator's own, on what the pinned runtime and its bucket already do.
use crate::{DRIVE_STEPS, Failure, FaultKind, IoId, NodeView, Scenario, Sim, Step, World};
use temper_kernel::{ActorMachine, Row};
use temperd_ownership::store::Operation;
use temperd_storage::names::{list_prefix, parse_key};

/// Conditions the kit asks for that the simulator cannot make yet. None of them ever fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KitFault {
    /// A read from a disk or the bucket comes back with part of what it asked for.
    TornRead,
    /// A disk has no room, for a while, so what a node writes to it fails.
    FullDisk,
    /// Each commit's trip to the store costs 170 to 300 ms of simulated time.
    SlowStore,
    /// Each frame costs far more simulated time than a healthy network's.
    SlowNetwork,
}

/// What the seam's node part tells a node, as it happens.
#[derive(Clone, Debug)]
pub enum NodeEvent {
    /// The lost-ownership signal: this node held this actor under this epoch and no longer does.
    OwnershipLost { node: u64, actor: String, epoch: u64 },
    /// A node-local task hears a commit its actor confirmed, as [`Sim::hear_commits`] asked. `sequence`
    /// grows with each commit of the actor.
    CommitHeard {
        node: u64,
        actor: String,
        task: u64,
        sequence: u64,
    },
    /// The start hook ran for this holder before its actor served. It stored the first snapshot, or did
    /// not. It rechecked the owner record and found this holder there, or did not. `pointer` is what it
    /// read of the app's pointer: key `pointer` of the actor `<app>/control`, from that actor's holder.
    StartHook {
        node: u64,
        actor: String,
        epoch: u64,
        snapshot_stored: bool,
        still_owner: bool,
        pointer: Option<Vec<u8>>,
    },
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

/// What a step takes to the bucket, of what a node keeps there for its actors' files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTrip {
    Upload,
    Listing,
    Fetch,
    Delete,
}

/// A file of an actor's history in the bucket, by the name a restore reads it under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFile {
    pub key: String,
    pub epoch: u64,
    pub txid: u64,
    pub snapshot: bool,
}

/// A database as it stood, ready to start another actor from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatabaseImage(pub Vec<u8>);

impl<M: ActorMachine + Default + Send + 'static> Sim<M> {
    /// What this step takes to the bucket's files, if it does.
    fn file_trip(&self, step: &Step) -> Option<FileTrip> {
        let Step::Apply(wanted @ IoId::Storage(_)) = step else {
            return None;
        };
        let (_, operation, _) = self.cluster.operations().find(|(id, _, _)| id == wanted)?;
        Some(match operation {
            Operation::Put { .. } => FileTrip::Upload,
            Operation::List { .. } => FileTrip::Listing,
            Operation::Get { .. } => FileTrip::Fetch,
            Operation::Delete { .. } => FileTrip::Delete,
        })
    }
    /// Take seeded steps that move work along, with no faults and no time passing, as far as they go
    /// with what `hold` picks left where it is.
    pub fn drive_holding(
        &mut self,
        scenario: &mut impl Scenario,
        hold: impl Fn(&Step, Option<FileTrip>) -> bool,
    ) -> Result<(), Failure> {
        for _ in 0..DRIVE_STEPS {
            let mut steps = self.work_steps();
            steps.retain(|step| !hold(step, self.file_trip(step)));
            if steps.is_empty() {
                return Ok(());
            }
            let step = steps[self.pick.choose(steps.len())].clone();
            self.take(step, scenario)?;
        }
        Err(self.failure(format!("a drive was still going after {DRIVE_STEPS} steps")))
    }
    /// The files of this actor the bucket holds now, in key order.
    #[must_use]
    pub fn stored_files(&self, actor: &str) -> Vec<StoredFile> {
        let prefix = list_prefix(actor);
        self.cluster
            .stored_objects(&prefix)
            .filter_map(|(key, _)| {
                let name = parse_key(actor, key)?;
                Some(StoredFile {
                    key: key.to_owned(),
                    epoch: name.epoch,
                    txid: name.txid,
                    snapshot: name.snapshot,
                })
            })
            .collect()
    }
    /// This node's uploads of files that have not reached the bucket.
    #[must_use]
    pub fn uploads_on_their_way(&self, node: u64) -> Vec<IoId> {
        self.cluster
            .operations()
            .filter(|(id, operation, applied)| {
                matches!(id, IoId::Storage(_))
                    && id.process().node == node
                    && matches!(operation, Operation::Put { .. })
                    && !*applied
            })
            .map(|(id, _, _)| id)
            .collect()
    }
    /// A page of this node's listing that has not reached the bucket, and the objects that landed since
    /// the listing began, which it may or may not show, as a listing does.
    #[must_use]
    pub fn listing_on_its_way(&self, node: u64) -> Option<(IoId, Vec<String>)> {
        self.cluster
            .operations()
            .find(|(id, operation, applied)| {
                matches!(id, IoId::Storage(_))
                    && id.process().node == node
                    && matches!(operation, Operation::List { .. })
                    && !*applied
            })
            .map(|(id, _, _)| (id, self.cluster.hideable(id)))
    }
    /// This run goes on under this condition from now on, from the seed.
    pub const fn turn_on(&mut self, _fault: KitFault) {}
    /// From now on what this node writes to its disk fails as a full disk does.
    pub fn fill_disk(&mut self, _node: u64, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// This node's disk has room again.
    pub fn free_disk(&mut self, _node: u64, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// A task on this node asks to hear each commit this actor it holds confirms, from now on. Each
    /// comes in [`NodeEvent::CommitHeard`].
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
    /// How often this fault kind has fired so far.
    #[must_use]
    pub fn fired(&self, kind: FaultKind) -> u64 {
        self.fired.get(&kind).copied().unwrap_or(0)
    }
    /// Faults so far that landed while some node was recovering from a restart.
    #[must_use]
    pub const fn fired_in_recovery(&self) -> u64 {
        self.fired_in_recovery
    }
    /// How often this condition has bitten so far.
    #[must_use]
    pub const fn kit_fired(&self, _fault: KitFault) -> u64 {
        0
    }
    /// The fastest and the slowest of a commit's trips to the store so far, on the run's clock.
    #[must_use]
    pub const fn store_trips_ms(&self) -> Option<(u64, u64)> {
        None
    }
}
