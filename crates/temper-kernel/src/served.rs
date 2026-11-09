//! How a node serves an app from what admission gave it (S-IR-01): the `App` the one loader returned, held by the node
//! and run through the one step by the one [`MoveMachine`]. Nothing here is made per app, reads a skin or interprets
//! anything.
//!
//! The node's program makes a [`HeldBundle`] of each app it serves and starts its host with their [`NodeBundles`]. For each
//! actor the host makes a [`ServedMachine`] and tells it what the node holds of that actor's app, by the handle it minted
//! from the name the runtime holds the actor under (S-TENANT-01), so no request picks what serves it. A node that holds
//! no bundle for an app serves that app's actors nothing, but for its control actor, which is how a bundle gets deployed
//! ([`control`](crate::control)) and holds no record of the app's. What a node hosts is a
//! [`PlatformMachine`](crate::platform::PlatformMachine), which hands this every actor of an app.
//!
//! This is thin, and `docs/NOT-WIRED.md` says how: a node serves what it was started with, one bundle per app, with no
//! swap, and takes up no move of its app's pointer (S-VERIFY-02), `HeldBundle::of` takes the `App` itself, and `HeldBundle::of_stored` the bytes a verdict
//! holds of it, read through the IR's one decoder (S-EVOLVE-08), and a door has no bundle to answer from, so a request for an actor with no
//! files goes to the actor, which claims it (S-CLUSTER-02).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::encoding::from_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Int, Time};
use temper_step::TransitionTable;

use crate::commit::{MoveMachine, Serving};
use crate::control::{NodeHolds, is_control_actor, read_of_its_log, run_control};
use crate::grants::{HeldGrants, reads_grants};
use crate::overdue::{OverduePace, StatedOverdue};
use crate::policy::MakesDoors;
use crate::scope::{AppScope, RunningScope, ScopeHandle, Scoped, ScopedMap};
use crate::start::{BundleUnreadable, NothingStored, ReadAnswer, StartFailure};
use crate::{ActorMachine, DueTimer, MachineError, Txn};

/// One app's bundle as a node holds it: its table, or why what its store holds is none, and what its moves run under.
#[derive(Clone, Debug)]
pub struct HeldBundle {
    table: Result<TransitionTable, BundleUnreadable>,
    serving: Serving,
    /// The hashes of other bundles of this app whose modules are compiled on this node.
    also_compiled: Vec<String>,
    /// What this life of the node has adopted of the app's grants, if its program follows them.
    grants: Option<Box<dyn HeldGrants>>,
}

impl Scoped for HeldBundle {
    type Scope = AppScope;
}

impl HeldBundle {
    /// What the one loader returned, as this bundle under this position of the app's control log.
    pub fn of(app: App, serving: Serving) -> Self {
        Self {
            table: Ok(TransitionTable::new(app)),
            serving,
            also_compiled: Vec::new(),
            grants: None,
        }
    }

    /// What a node's store holds of this bundle, as bytes, under this position of the app's control log. Bytes that
    /// don't read as a bundle make a bundle that fails its app's actors alone, typed (S-TENANT-05).
    pub fn of_stored(stored: &[u8], serving: Serving) -> Self {
        Self {
            table: read_stored(stored).map(TransitionTable::new),
            serving,
            also_compiled: Vec::new(),
            grants: None,
        }
    }

    /// What a node holds of this bundle when what it found of one of its modules is not what a verdict named, or is for
    /// another engine, or is not there (C-15). Its app's actors fail alone, typed, as for bytes that don't read (S-TENANT-05).
    pub fn modules_refused(serving: Serving) -> Self {
        Self {
            table: Err(BundleUnreadable::Malformed),
            serving,
            also_compiled: Vec::new(),
            grants: None,
        }
    }

    /// This node also has this bundle's modules compiled, so a deploy can name it (S-EVOLVE-03). It goes on serving what
    /// it was started with.
    #[must_use]
    pub fn also_compiled(mut self, bundle: &str) -> Self {
        self.also_compiled.push(String::from(bundle));
        self
    }

    /// Does what this bundle serves say anything by a grant? If so a node's program follows its app's grants, and hands
    /// what it holds of them to [`HeldBundle::deciding_under`].
    pub fn reads_grants(&self) -> bool {
        self.table.as_ref().is_ok_and(|table| reads_grants(&table.app().policy))
    }

    /// The moves of this app's actors on this node are decided under what this holds (S-POLICY-04).
    #[must_use]
    pub fn deciding_under(mut self, grants: Box<dyn HeldGrants>) -> Self {
        self.grants = Some(grants);
        self
    }

    fn holds(&self) -> NodeHolds {
        let mut compiled = self.also_compiled.clone();
        compiled.push(self.serving.bundle.clone());
        let policy = self.table.as_ref().ok().map(|table| &table.app().policy);
        NodeHolds {
            first: self.serving.clone(),
            compiled,
            groups: policy.map(|policy| policy.groups.clone()).unwrap_or_default(),
            roles: policy.map(|policy| policy.roles.clone()).unwrap_or_default(),
        }
    }

    fn machine(self) -> Result<MoveMachine, BundleUnreadable> {
        let serving = self.serving;
        self.table.map(|table| MoveMachine::new(table, serving))
    }
}

/// The `App` these stored bytes are, through the IR's one decoder (S-EVOLVE-08).
fn read_stored(stored: &[u8]) -> Result<App, BundleUnreadable> {
    from_ir_bytes(stored, DepthLeft::of(RECURSION)).map_err(|_| BundleUnreadable::Malformed)
}

/// The bundles one node holds, one for each app it serves, each reached only through the handle of its app.
#[derive(Default)]
pub struct NodeBundles {
    held: ScopedMap<HeldBundle>,
    overdue: ScopedMap<StatedOverdue>,
}

impl core::fmt::Debug for NodeBundles {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("NodeBundles").finish_non_exhaustive()
    }
}

impl NodeBundles {
    /// From here on this node serves this app under this bundle.
    pub fn hold(&mut self, app: &ScopeHandle<AppScope>, bundle: HeldBundle) {
        self.held.insert(app, bundle);
    }

    /// From here on this node serves this app under what its store holds of it: these bytes, read through the IR's one
    /// decoder (S-EVOLVE-08). Bytes that don't read as a bundle fail this app's actors alone, each with a typed status
    /// (S-TENANT-05), and every other app goes on.
    pub fn hold_stored(&mut self, app: &ScopeHandle<AppScope>, stored: &[u8], serving: Serving) {
        self.held.insert(app, HeldBundle::of_stored(stored, serving));
    }

    pub fn held(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        self.held.get(app)
    }

    /// From here on this node fires this app's overdue timers at what the operator states for it (B-10).
    pub fn state_overdue(&mut self, app: &ScopeHandle<AppScope>, stated: StatedOverdue) {
        self.overdue.insert(app, stated);
    }

    /// What this node fires this app's overdue timers at: what the operator states for it, or else what holds unless
    /// one does.
    pub fn overdue_of(&self, app: &ScopeHandle<AppScope>) -> StatedOverdue {
        self.overdue.get(app).cloned().unwrap_or_default()
    }
}

/// The one real machine for an actor of whichever app its name is in, serving what its node was started with for that
/// app. It decides nothing itself: a request of its app's control actor goes to [`control`](crate::control), and every
/// other request to a [`MoveMachine`].
#[derive(Debug, Default)]
pub struct ServedMachine {
    moves: Option<MoveMachine>,
    holds: Option<NodeHolds>,
    /// Why what its node's store holds of its app's bundle is none.
    unreadable: Option<BundleUnreadable>,
    /// What this actor's start read of its log came to, if it is its app's control actor.
    control_read: Option<Result<ReadAnswer, StartFailure>>,
    /// What its node has adopted of its app's grants, if its program follows them.
    grants: Option<Box<dyn HeldGrants>>,
    /// How its node keeps this actor's overdue timers to a pace.
    overdue: Option<OverduePace>,
}

impl ServedMachine {
    /// One that serves nothing yet.
    pub(crate) const fn empty() -> Self {
        Self {
            moves: None,
            holds: None,
            unreadable: None,
            control_read: None,
            grants: None,
            overdue: None,
        }
    }

    /// A machine made knowing what it serves, as a node started with one table is: every app it meets is served by these
    /// moves, and that table's bundle is the one bundle compiled on it.
    pub(crate) fn serving_only(moves: MoveMachine) -> Self {
        let first = moves.serving().clone();
        let policy = moves.policy();
        let holds = NodeHolds {
            compiled: vec![first.bundle.clone()],
            first,
            groups: policy.groups.clone(),
            roles: policy.roles.clone(),
        };
        Self {
            moves: Some(moves),
            holds: Some(holds),
            unreadable: None,
            control_read: None,
            grants: None,
            overdue: None,
        }
    }

    /// Its moves, deciding under what its node has adopted of its app's grants by now, at this time (S-POLICY-04). Until it
    /// has adopted any they decide nothing: that fails, so nothing commits and a caller or a timer's retry comes again.
    fn moves_under_the_grants(&mut self, now_ms: u64) -> Result<&mut MoveMachine, MachineError> {
        let adopted = self.grants.as_ref().map(|grants| {
            let adopted = grants.adopted();
            if adopted.is_none() {
                grants.need();
            }
            adopted
        });
        let Some(adopted) = adopted else {
            return self.moves();
        };
        let Some(adopted) = adopted else {
            return Err(MachineError(String::from(
                "this node has not yet heard what this app's control actor holds of its grants",
            )));
        };
        let moves = self.moves()?;
        moves.decides_under(adopted.authority_at(&Time(Int::from_i128(i128::from(now_ms)))));
        Ok(moves)
    }

    fn moves(&mut self) -> Result<&mut MoveMachine, MachineError> {
        let unreadable = self.unreadable;
        self.moves.as_mut().ok_or_else(|| {
            MachineError(String::from(match unreadable {
                Some(BundleUnreadable::Malformed) => "what this node holds of this actor's app is no bundle",
                None => "this actor's app has no bundle on this node",
            }))
        })
    }
}

impl ActorMachine for ServedMachine {
    const STARTS_ON_ITS_FIRST_SNAPSHOT: bool = true;

    /// What its node was started with for this actor's app, over anything it was made knowing.
    fn serves(&mut self, bundle: Option<&HeldBundle>) {
        if let Some(bundle) = bundle {
            self.holds = Some(bundle.holds());
            let loaded = bundle.clone().machine();
            self.unreadable = loaded.as_ref().err().copied();
            self.moves = loaded.ok();
            self.grants.clone_from(&bundle.grants);
        }
    }

    fn keeps_overdue_to(&mut self, pace: OverduePace) {
        self.overdue = Some(pace);
    }

    fn overdue_pace(&self) -> Option<&OverduePace> {
        self.overdue.as_ref()
    }

    fn answers_through(&mut self, doors: &impl MakesDoors, running: &RunningScope) {
        if let Some(moves) = &mut self.moves {
            moves.answers_through(doors, running);
        }
    }

    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), StartFailure> {
        // Its control actor stands as this too, since what an app stands as is what that actor's start came to.
        if self.unreadable.is_some() {
            return Err(StartFailure::MalformedBundle);
        }
        if is_control_actor(running) {
            // What an app stands as is what its control actor's start came to, so a bundle that can't be loaded shows.
            if let Some(moves) = &mut self.moves {
                moves.load_bundle(running)?;
            }
            self.control_read = Some(read_of_its_log(txn)?);
            return Ok(());
        }
        match &mut self.moves {
            Some(moves) => moves.recovered(running, txn),
            None => Err(StartFailure::RecoveryFailed),
        }
    }

    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        match (self.control_read, &self.moves) {
            (Some(read), _) => read,
            (None, Some(moves)) => moves.read_at_start(),
            (None, None) => Err(StartFailure::RecoveryFailed),
        }
    }

    /// What a door says on an actor with no files is its own to say, on no rows, as this actor's app's bundle has it. A
    /// control actor answers what leaves nothing, a read of its pointer among it, and what tried to leave something goes
    /// to the actor, which claims as ever. Any other actor is the moves', and what its moves can't read is no reason to
    /// claim it. Neither is anything asked of an app with no bundle here, but for its control actor, which is how a
    /// bundle gets deployed.
    fn told_on_nothing(
        &mut self,
        running: Option<&RunningScope>,
        request: &[u8],
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, MachineError> {
        if is_control_actor(running) {
            let nothing = NodeHolds::nothing();
            let mut stored = NothingStored { now_ms, wrote: false };
            let reply = run_control(self.holds.as_ref().unwrap_or(&nothing), request, &mut stored)?;
            return Ok((!stored.wrote).then_some(reply));
        }
        self.moves()?.told_on_nothing(running, request, now_ms)
    }

    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        // An owner's read of a range is any actor's.
        if self.control_read.is_some() && request.first() != Some(&b'G') {
            let nothing = NodeHolds::nothing();
            return run_control(self.holds.as_ref().unwrap_or(&nothing), request, txn);
        }
        self.moves_under_the_grants(txn.now())?.handle(request, txn)
    }

    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.moves_under_the_grants(txn.now())?.on_timer(timer, txn)
    }

    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        self.moves_under_the_grants(txn.now())?.on_give_up(timer, txn)
    }
}
