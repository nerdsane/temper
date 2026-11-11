//! What S-LOG-06's conformance kit asks of a host beyond what the pinned runtime already does, as a
//! scenario reaches it: the items of the seam's node part, and the conditions the same answers are owed
//! under. Whatever the pinned runtime already does, a scenario drives directly and does not go through here.
//!
//! The behaviour lives in `vendor/temperd` and in `temper_host::node`, and this folder only reaches it:
//! each step below goes through the real engine, and each condition lands at the I/O boundary, from the
//! seed, while the seed's schedule runs. What a scenario needs to hold one request of a node back while
//! the rest go on, and to read which files the bucket holds, is the simulator's own.
use crate::{
    DRIVE_STEPS, Event, Failure, FaultKind, IoId, NodeView, Scenario, Schedule, Sim, Step, World, runtime_name,
    scenario_name,
};
use std::collections::BTreeSet;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::{MachineError, MakesMachine, Txn};
use temperd_dst::stream_seed;
use temperd_execution::GiveUpRecord;
use temperd_execution::engine::Output as EngineOutput;
use temperd_messaging::router::Output;
use temperd_ownership::store::Operation;
use temperd_ownership::{Activation, Effect, adoption_key};
use temperd_storage::db::{image_kv, open_image};
use temperd_storage::names::{image_of, list_prefix, parse_key, seed_actor};

pub use temper_host::node::{Barrier, LeaseState};
pub use temperd_storage::db::Page;

/// The app scope a run serves an actor of a scenario's in, as a node mints it from the name the runtime holds that actor
/// under: what that actor's machine is started in, and so what its door is made for (`UnderPolicy::of_the_host`).
#[must_use]
pub fn app_scope_of(actor: &str) -> Option<ScopeHandle<AppScope>> {
    match mint_running(&runtime_name(actor)) {
        Ok(RunningScope::Actor(running)) => Some(running.app()),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => None,
    }
}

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
    let rows = txn.list(temperd_execution::GAVE_UP_PREFIX, b"", usize::MAX)?;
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
    [temperd_execution::GAVE_UP_PREFIX, timer.as_bytes()].concat()
}

/// Conditions the kit asks for that a run turns on and the seed's schedule then lands.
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
    /// The start hook ran for this holder before its actor served. It stored the first snapshot, in that
    /// the epoch's first file is first in line for the bucket and no reply can leave before it lands, or
    /// did not. It rechecked the owner record and found this holder there, or did not. `pointer` is what
    /// it read of the app's pointer: key `pointer` of the actor `<app>/control`, from that actor's holder.
    StartHook {
        node: u64,
        actor: String,
        epoch: u64,
        snapshot_stored: bool,
        still_owner: bool,
        pointer: Option<Vec<u8>>,
    },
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

/// How likely each condition's fault is, against the `FAULT_ODDS` of one transition.
const TEAR_BUCKET_READ_ODDS: usize = 120;
const TEAR_DISK_READ_ODDS: usize = 40;
const POWER_LOSS_ODDS: usize = 60;
/// A crash inside a commit needs a commit under way, which a quiet workload seldom has.
const CRASH_IN_COMMIT_ODDS: usize = 600;
const FILL_DISK_ODDS: usize = 120;
/// Once a write has met a full disk, disks fill this many times less often.
const FILL_DISK_AFTER_FIRST: usize = 10;
/// How long a disk filled from the seed stays full. Shorter than the quiet a scenario lets pass before
/// it sets something up, so that what it sets up meets a disk with room.
const FILL_DISK_LEAST_MS: u64 = 200;
const FILL_DISK_SPREAD_MS: usize = 1_300;

/// No checks, for a step that reaches no node.
struct Quiet;
impl Scenario for Quiet {}

/// What the kit adds to a run.
#[derive(Debug)]
pub(crate) struct Kit {
    seed: u64,
    /// One stream of its own, so turning a condition on moves no draw of the seed's other faults.
    rng: Schedule,
    on: BTreeSet<KitFault>,
    listeners: temper_host::node::CommitListeners,
    events: Vec<Event>,
}
impl Kit {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            seed,
            rng: Schedule::stream(seed, "kit"),
            on: BTreeSet::new(),
            listeners: temper_host::node::CommitListeners::default(),
            events: vec![],
        }
    }
    pub(crate) fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
    /// What a router said that the seam's node part tells a node.
    pub(crate) fn heard(&mut self, node: u64, output: &Output) {
        let Output::Engine(output) = output else {
            return;
        };
        match output {
            EngineOutput::Owner(Effect::Lost(Activation { actor, epoch, .. })) => {
                self.tell(NodeEvent::OwnershipLost {
                    node,
                    actor: scenario_name(actor),
                    epoch: *epoch,
                });
            }
            EngineOutput::StartHook {
                activation,
                snapshot_stored,
                still_owner,
                pointer,
            } => self.tell(NodeEvent::StartHook {
                node,
                actor: scenario_name(&activation.actor),
                epoch: activation.epoch,
                snapshot_stored: *snapshot_stored,
                still_owner: *still_owner,
                pointer: pointer.clone(),
            }),
            EngineOutput::Confirmed { activation, seq } => {
                for task in self.listeners.of(activation).to_vec() {
                    self.tell(NodeEvent::CommitHeard {
                        node,
                        actor: scenario_name(&activation.actor),
                        task,
                        sequence: *seq,
                    });
                }
            }
            _ => {}
        }
    }
    fn tell(&mut self, event: NodeEvent) {
        self.events.push(Event::Node(event));
    }
    /// One draw from the kit's own stream: whether a fault of these odds fires on this transition.
    fn draws(&mut self, odds: usize) -> bool {
        self.rng.choose(crate::FAULT_ODDS as usize) < odds
    }
}

impl<M: MakesMachine> Sim<M> {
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
    /// Take seeded steps that move work along, with no time passing, as far as they go with what `hold` picks left
    /// where it is, and while the run's faults are on the seed's faults drawn between them, as `Sim::drive` draws them
    /// (C-09). What `hold` keeps back is work, not what can happen to it.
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
            self.a_fault_while_waiting(scenario)?;
        }
        Err(self.failure(format!("a drive was still going after {DRIVE_STEPS} steps")))
    }
    /// The files of this actor the bucket holds now, in key order.
    #[must_use]
    pub fn stored_files(&self, actor: &str) -> Vec<StoredFile> {
        let actor = &runtime_name(actor);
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
    pub fn turn_on(&mut self, fault: KitFault) {
        self.kit.on.insert(fault);
        let step = match fault {
            KitFault::SlowStore => Step::SlowStore(stream_seed(self.kit.seed, "slow store")),
            KitFault::SlowNetwork => Step::SlowNetwork(stream_seed(self.kit.seed, "slow network")),
            KitFault::TornRead | KitFault::FullDisk => return,
        };
        // Neither reaches a node, but the step is heard as any other is, by the nodes' turns after it and the assertion
        // library, and nothing here can say what they made of it. So whatever failed fails the run at its next step.
        if let Err(failure) = self.take(step, &mut Quiet) {
            self.fail_at_the_next_step(format!("turning on {fault:?}: {}", failure.message));
        }
    }
    /// A fault of a condition this run is under, if the seed draws one and one can happen now.
    pub(crate) fn kit_fault_step(&mut self) -> Option<Step> {
        if !self.options.seam {
            return None;
        }
        // A condition that never bit has tested nothing, so its first crash gets more chances.
        if self.options.faults.contains(&FaultKind::CrashInCommit)
            && !self.fired.contains_key(&FaultKind::CrashInCommit)
            && self.kit.draws(CRASH_IN_COMMIT_ODDS)
        {
            let up = self.up();
            let steps = self.fault_steps(FaultKind::CrashInCommit, &up);
            if let Some(step) = self.kit_pick(steps) {
                return Some(step);
            }
        }
        if self.kit.on.contains(&KitFault::TornRead) {
            // Torn writes belong to the same condition, and only a power loss can show one.
            if !self.fired.contains_key(&FaultKind::TornWrite) && self.kit.draws(POWER_LOSS_ODDS) {
                let seed = self.kit.rng.choose(1 << 16) as u64;
                let steps = self.up().into_iter().map(|node| Step::PowerLoss(node, seed)).collect();
                if let Some(step) = self.kit_pick(steps) {
                    return Some(step);
                }
            }
            if self.kit.draws(TEAR_BUCKET_READ_ODDS)
                && let Some(step) = self.kit_pick(self.cluster.tear_steps())
            {
                return Some(step);
            }
            if self.kit.draws(TEAR_DISK_READ_ODDS)
                && let Some(step) = self.kit_pick(self.cluster.tear_disk_steps())
            {
                return Some(step);
            }
        }
        let bitten = self.cluster.bitten().refused_writes > 0;
        let fill_odds = FILL_DISK_ODDS / if bitten { FILL_DISK_AFTER_FIRST } else { 1 };
        if self.kit.on.contains(&KitFault::FullDisk)
            && self.kit.draws(fill_odds)
            && !self.cluster.a_disk_is_filled_for_a_while()
        {
            let room = self.up();
            let holding = |node: &u64| {
                self.cluster
                    .engine(*node)
                    .is_some_and(|engine| engine.execution().actors().next().is_some())
            };
            let holders: Vec<u64> = room.iter().copied().filter(holding).collect();
            let nodes = if holders.is_empty() { room } else { holders };
            if !nodes.is_empty() {
                let node = nodes[self.kit.rng.choose(nodes.len())];
                let for_ms = FILL_DISK_LEAST_MS + self.kit.rng.choose(FILL_DISK_SPREAD_MS) as u64;
                return Some(Step::NoRoom(node, Some(for_ms)));
            }
        }
        None
    }
    /// What the seed's schedule can ask of the store now. A slow store's upload waits out its price.
    pub(crate) fn store_steps(&self) -> Vec<Step> {
        let mut steps = self.cluster.io_steps();
        steps.retain(|step| !self.cluster.waits_for_the_store(step));
        steps
    }
    fn kit_pick(&mut self, steps: Vec<Step>) -> Option<Step> {
        (!steps.is_empty()).then(|| steps[self.kit.rng.choose(steps.len())].clone())
    }
    /// This node can take a step now.
    fn reachable(&self, node: u64) -> bool {
        self.cluster.booted(node) && !self.cluster.paused(node)
    }
    /// From now on what this node writes to its disk fails as a full disk does.
    pub fn fill_disk(&mut self, node: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.take(Step::NoRoom(node, None), scenario)
    }
    /// This node's disk has room again.
    pub fn free_disk(&mut self, node: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.take(Step::FreeDisk(node), scenario)
    }
    /// A task on this node asks to hear each commit this actor it holds confirms, from now on. Each
    /// comes in [`NodeEvent::CommitHeard`]. It ends when this node's hold on the actor does.
    pub fn hear_commits(
        &mut self,
        node: u64,
        actor: &str,
        task: u64,
        _scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        if let Some(holder) = self.cluster.activation(node, &runtime_name(actor)).cloned() {
            self.kit.listeners.listen(holder, task);
        }
        Ok(())
    }
    /// The machine on this node has adopted this change for this app.
    pub fn adopt_change(
        &mut self,
        node: u64,
        app: &str,
        change: u64,
        scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        let app = app.to_owned();
        self.take(Step::Adopt { node, app, change }, scenario)
    }
    /// What the barrier's signal says now.
    #[must_use]
    pub fn barrier(&self, app: &str, change: u64) -> Barrier {
        temper_host::node::barrier(&self.cluster.leases(), |node| {
            self.cluster.holds_object(&adoption_key(app, change, node))
        })
    }
    /// This node's lease is taken away, by a node that can, which then tells it.
    pub fn revoke_lease(&mut self, node: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let live = |other: &&u64| self.cluster.live(**other) && !self.cluster.paused(**other);
        let peer = self.options.nodes.iter().filter(|other| **other != node).find(live);
        let Some(by) = peer.copied().or(self.reachable(node).then_some(node)) else {
            return Ok(());
        };
        self.take(Step::Revoke { by, node }, scenario)?;
        self.drive(scenario, |_| true, |_| false)?;
        if self.reachable(node) {
            self.take(Step::Revoked(node), scenario)?;
        }
        Ok(())
    }
    /// The nodes this node counts as members of the cluster.
    #[must_use]
    pub fn membership(&self, node: u64) -> Vec<u64> {
        self.cluster.now_on(node).map_or_else(Vec::new, |now| {
            temper_host::node::members(&self.cluster.leases(), now.wall_ms)
        })
    }
    /// Where this node says this actor is placed, which any node reads from the owner record.
    #[must_use]
    pub fn placement(&self, _node: u64, actor: &str) -> Option<u64> {
        self.cluster
            .owner_of(&runtime_name(actor))?
            .holder
            .map(|holder| holder.node)
    }
    /// This node lets this actor go now, whatever its idle time.
    pub fn unload(&mut self, node: u64, actor: &str, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if !self.reachable(node) {
            return Ok(());
        }
        self.take(Step::LetGo(node, runtime_name(actor)), scenario)
    }
    /// This node keeps this actor loaded, however long it is idle, until it is unloaded.
    pub fn pin(&mut self, node: u64, actor: &str, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if !self.reachable(node) {
            return Ok(());
        }
        self.take(Step::Pin(node, runtime_name(actor)), scenario)
    }
    /// One page of this prefix, from this key, of at most so many rows, read on this node through the
    /// seam's list. `None` while the node cannot read that actor.
    pub fn list_page(
        &mut self,
        node: u64,
        actor: &str,
        prefix: &[u8],
        start: &[u8],
        limit: usize,
    ) -> Result<Option<Page>, String> {
        self.cluster.read_page(node, &runtime_name(actor), prefix, start, limit)
    }
    /// The actor's database as the files the bucket held at this time on the run's clock had it, if they do.
    pub fn read_stored_files_at(&mut self, actor: &str, at_ms: u64) -> Result<Option<DatabaseImage>, String> {
        let actor = &runtime_name(actor);
        let prefix = list_prefix(actor);
        let image = image_of(actor, self.cluster.stored_by(&prefix, at_ms))?;
        Ok(image.map(DatabaseImage))
    }
    /// Start this actor, new, from this image, held by this node. The image is in the bucket before
    /// this returns, so whichever node is asked for the actor next restores from it.
    pub fn create_actor_from_image(
        &mut self,
        node: u64,
        actor: &str,
        image: &DatabaseImage,
        scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        let named = actor.to_owned();
        let actor = runtime_name(actor);
        let seed: Vec<Operation> = seed_actor(&actor, &image.0, self.cluster.elapsed_ms());
        // What the image holds is what this actor starts with, though no commit of its own made it.
        let rows = open_image(image.0.clone())
            .and_then(|database| image_kv(&database, b""))
            .ok();
        self.kit.events.push(Event::Committing {
            node,
            actor: named,
            request: None,
            made: rows.iter().flatten().map(|(key, _)| key.clone()).collect(),
            rows,
            sends: vec![],
        });
        self.take(Step::Outside(seed), scenario)?;
        if self.reachable(node) {
            self.take(Step::Load(node, actor), scenario)?;
        }
        Ok(())
    }
}

impl NodeView<'_> {
    /// Each give-up recorded for this actor that this holder can read and rely on: one its restore
    /// brought, or one in a commit that is durable while it still holds the actor.
    pub fn timer_give_ups(&self, actor: &str) -> Result<Vec<GiveUp>, String> {
        let rows = self.rows(actor, temperd_execution::GAVE_UP_PREFIX)?.unwrap_or_default();
        let Some(node) = self
            .cluster
            .engine(self.id)
            .map(temperd_execution::engine::Engine::node)
        else {
            return Ok(vec![]);
        };
        let name = runtime_name(actor);
        let status = node.status(&name);
        let holds = node.activation(&name).map(|holder| holder.epoch);
        let still_holder = holds.is_some() && holds == self.cluster.owner_epoch(actor);
        let relied_on = |seq: u64| seq <= status.restored_seq || (still_holder && seq <= status.durable_seq);
        let records = rows.iter().filter_map(|(key, value)| GiveUpRecord::parse(key, value));
        Ok(records
            .filter(|record| relied_on(record.seq))
            .map(|record| GiveUp {
                timer: record.timer,
                attempts: record.attempts,
            })
            .collect())
    }
    /// How many reads this node's disk has served since it booted.
    #[must_use]
    pub fn disk_reads(&self) -> u64 {
        self.cluster.disk_reads(self.id)
    }
    /// What this node knows of its own lease.
    #[must_use]
    pub fn lease_state(&self) -> LeaseState {
        let engine = self.cluster.engine(self.id);
        let now = self.cluster.now_on(self.id);
        engine.zip(now).map_or(LeaseState::Unknown, |(engine, now)| {
            engine.node().ownership().lease_state(now)
        })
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
    pub fn kit_fired(&self, fault: KitFault) -> u64 {
        let bitten = self.cluster.bitten();
        match fault {
            KitFault::TornRead => bitten.torn_reads,
            KitFault::FullDisk => bitten.refused_writes,
            KitFault::SlowStore => u64::from(bitten.store_trips_ms.is_some()),
            KitFault::SlowNetwork => bitten.slow_frames,
        }
    }
    /// The fastest and the slowest of a commit's trips to the store so far, on the run's clock.
    #[must_use]
    pub fn store_trips_ms(&self) -> Option<(u64, u64)> {
        self.cluster.bitten().store_trips_ms
    }
}
