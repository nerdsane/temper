//! How a node serves an app from what admission gave it (S-IR-01): the `App` the one loader returned, held by the node
//! and run through the one step by the one [`MoveMachine`]. Nothing here is made per app, reads a skin or interprets
//! anything.
//!
//! The node's program makes a [`HeldBundle`] of each app it serves and starts its host with their [`NodeBundles`]. For each
//! actor the host makes a [`ServedMachine`] and tells it what the node holds of that actor's app, by the handle it minted
//! from the name the runtime holds the actor under (S-TENANT-01), so no request picks what serves it. A node that holds
//! no bundle for an app serves that app's actors nothing, but for its control actor, which is how a bundle gets deployed
//! ([`control`](crate::control)) and holds no record of the app's. A name in no app is a platform log's, and goes to
//! [`PlatformMachine`], so one machine serves all a node holds.
//!
//! This is thin, and `docs/NOT-WIRED.md` says how: a node serves what it was started with, one bundle per app, with no
//! swap, and takes up no move of its app's pointer (S-VERIFY-02), `HeldBundle::of` takes the `App` itself until the bytes admission stores can be read
//! through the IR's one decoder (S-EVOLVE-08), and a door has no bundle to answer from, so a request for an actor with no
//! files goes to the actor, which claims it (S-CLUSTER-02).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use temper_ir::kinds::App;
use temper_step::TransitionTable;

use crate::commit::{MoveMachine, Serving};
use crate::control::{ControlRequest, NodeHolds, is_control_actor, read_of_its_log, run_control};
use crate::platform::{PlatformMachine, PlatformRequest};
use crate::scope::{AppScope, InputError, RunningScope, ScopeHandle, Scoped, ScopedMap};
use crate::start::{ReadAnswer, StartFailure};
use crate::{ActorMachine, DueTimer, MachineError, Txn};

/// One app's bundle as a node holds it: its table, and what its moves run under.
#[derive(Clone, Debug)]
pub struct HeldBundle {
    table: TransitionTable,
    serving: Serving,
    /// The hashes of other bundles of this app whose modules are compiled on this node.
    also_compiled: Vec<String>,
}

impl Scoped for HeldBundle {
    type Scope = AppScope;
}

impl HeldBundle {
    /// What the one loader returned, as this bundle under this position of the app's control log.
    pub fn of(app: App, serving: Serving) -> Self {
        Self {
            table: TransitionTable::new(app),
            serving,
            also_compiled: Vec::new(),
        }
    }

    /// This node also has this bundle's modules compiled, so a deploy can name it (S-EVOLVE-03). It goes on serving what
    /// it was started with.
    #[must_use]
    pub fn also_compiled(mut self, bundle: &str) -> Self {
        self.also_compiled.push(String::from(bundle));
        self
    }

    fn holds(&self) -> NodeHolds {
        let mut compiled = self.also_compiled.clone();
        compiled.push(self.serving.bundle.clone());
        NodeHolds {
            first: self.serving.clone(),
            compiled,
        }
    }

    fn machine(self) -> MoveMachine {
        MoveMachine::new(self.table, self.serving)
    }
}

/// The bundles one node holds, one for each app it serves, each reached only through the handle of its app.
#[derive(Default)]
pub struct NodeBundles {
    held: ScopedMap<HeldBundle>,
}

impl fmt::Debug for NodeBundles {
    /// Only that there are some: a scope's state can't be walked.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NodeBundles")
    }
}

impl NodeBundles {
    /// From here on this node serves this app under this bundle.
    pub fn hold(&mut self, app: &ScopeHandle<AppScope>, bundle: HeldBundle) {
        self.held.insert(app, bundle);
    }

    pub fn held(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        self.held.get(app)
    }
}

/// The one real machine for every actor a node holds, serving what its node was started with for the app an actor's
/// name is in. It decides nothing itself: a request of its app's control actor goes to [`control`](crate::control), a
/// platform log's to [`PlatformMachine`], and every other request to a [`MoveMachine`].
#[derive(Debug, Default)]
pub struct ServedMachine {
    moves: Option<MoveMachine>,
    holds: Option<NodeHolds>,
    /// What this actor's start read of its log came to, if it is its app's control actor.
    control_read: Option<Result<ReadAnswer, StartFailure>>,
    /// This actor is a platform log, whose name is in no app.
    platform: Option<PlatformMachine>,
}

impl ServedMachine {
    /// A machine made knowing what it serves, as a node started with one table does: every app it meets is served by
    /// these moves, and that table's bundle is the one bundle compiled on it.
    pub(crate) fn serving_only(moves: MoveMachine) -> Self {
        let first = moves.serving().clone();
        let holds = NodeHolds {
            compiled: vec![first.bundle.clone()],
            first,
        };
        Self {
            moves: Some(moves),
            holds: Some(holds),
            ..Self::default()
        }
    }

    fn moves(&mut self) -> Result<&mut MoveMachine, MachineError> {
        self.moves
            .as_mut()
            .ok_or_else(|| MachineError(String::from("this actor's app has no bundle on this node")))
    }
}

impl ActorMachine for ServedMachine {
    /// A name in an app is an actor of that app. Any other is a platform log's, and only that says what it is.
    fn runs_in(&mut self, running: Result<RunningScope, InputError>) -> Result<(), MachineError> {
        if matches!(running, Ok(RunningScope::Actor(_))) {
            return Ok(());
        }
        let mut log = PlatformMachine::default();
        log.runs_in(running)?;
        self.platform = Some(log);
        Ok(())
    }

    /// What its node was started with for this actor's app, over anything it was made knowing.
    fn serves(&mut self, bundle: Option<&HeldBundle>) {
        if let Some(bundle) = bundle {
            self.holds = Some(bundle.holds());
            self.moves = Some(bundle.clone().machine());
        }
    }

    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), StartFailure> {
        if let Some(log) = &mut self.platform {
            return log.recovered(running, txn);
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
        match (&self.platform, self.control_read, &self.moves) {
            (Some(log), ..) => log.read_at_start(),
            (None, Some(read), _) => read,
            (None, None, Some(moves)) => moves.read_at_start(),
            (None, None, None) => Err(StartFailure::RecoveryFailed),
        }
    }

    /// What a door says on an actor with no files is the moves' to say. It has no name to go by, so a platform log's
    /// request and a control actor's, which only their logs can answer, go to the actor.
    fn told_on_nothing(&mut self, request: &[u8], now_ms: u64) -> Result<Option<Vec<u8>>, MachineError> {
        let for_a_log = PlatformRequest::from_bytes(request).is_ok() || ControlRequest::from_bytes(request).is_ok();
        match &mut self.moves {
            Some(moves) if !for_a_log => moves.told_on_nothing(request, now_ms),
            Some(_) | None => Ok(None),
        }
    }

    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if let Some(log) = &mut self.platform {
            return log.handle(request, txn);
        }
        if self.control_read.is_some() {
            let nothing = NodeHolds::nothing();
            return run_control(self.holds.as_ref().unwrap_or(&nothing), request, txn);
        }
        self.moves()?.handle(request, txn)
    }

    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        if let Some(log) = &mut self.platform {
            return log.on_timer(timer, txn);
        }
        self.moves()?.on_timer(timer, txn)
    }

    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        if let Some(log) = &mut self.platform {
            return log.on_give_up(timer, txn);
        }
        self.moves()?.on_give_up(timer, txn)
    }
}
