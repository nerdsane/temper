//! How a node serves an app from what admission gave it (S-IR-01): the `App` the one loader returned, held by the node
//! and run through the one step by the one [`MoveMachine`]. Nothing here is made per app, reads a skin or interprets
//! anything.
//!
//! The node's program makes a [`HeldBundle`] of each app it serves and starts its host with their [`NodeBundles`]. For each
//! actor the host makes a [`ServedMachine`] and tells it what the node holds of that actor's app, by the handle it minted
//! from the name the runtime holds the actor under (S-TENANT-01), so no request picks what serves it. A node that holds
//! no bundle for an app serves that app's actors nothing.
//!
//! This is thin, and `docs/NOT-WIRED.md` says how: a node serves what it was started with, one bundle per app, with no
//! swap and no pointer (S-VERIFY-02), `HeldBundle::of` takes the `App` itself until the bytes admission stores can be read
//! through the IR's one decoder (S-EVOLVE-08), and a door has no bundle to answer from, so a request for an actor with no
//! files goes to the actor, which claims it (S-CLUSTER-02).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use temper_ir::kinds::App;
use temper_step::TransitionTable;

use crate::commit::{MoveMachine, Serving};
use crate::policy::MakesDoors;
use crate::scope::{AppScope, RunningScope, ScopeHandle, Scoped, ScopedMap};
use crate::start::{ReadAnswer, StartFailure};
use crate::{ActorMachine, DueTimer, MachineError, Txn};

/// One app's bundle as a node holds it: its table, and what its moves run under.
#[derive(Clone, Debug)]
pub struct HeldBundle {
    table: TransitionTable,
    serving: Serving,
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

/// The one real machine for an actor of whichever app its name is in, serving what its node was started with for that
/// app. It decides nothing itself: every request goes to a [`MoveMachine`].
#[derive(Debug, Default)]
pub struct ServedMachine {
    moves: Option<MoveMachine>,
}

impl ServedMachine {
    fn moves(&mut self) -> Result<&mut MoveMachine, MachineError> {
        self.moves
            .as_mut()
            .ok_or_else(|| MachineError(String::from("this actor's app has no bundle on this node")))
    }
}

impl ActorMachine for ServedMachine {
    fn serves(&mut self, bundle: Option<&HeldBundle>) {
        self.moves = bundle.cloned().map(HeldBundle::machine);
    }

    fn answers_through(&mut self, doors: &dyn MakesDoors, running: &RunningScope) {
        if let Some(moves) = &mut self.moves {
            moves.answers_through(doors, running);
        }
    }

    fn start(&mut self, _txn: &mut impl Txn) -> Result<(), MachineError> {
        self.moves().map(drop)
    }

    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), StartFailure> {
        match &mut self.moves {
            Some(moves) => moves.recovered(running, txn),
            None => Err(StartFailure::RecoveryFailed),
        }
    }

    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        match &self.moves {
            Some(moves) => moves.read_at_start(),
            None => Err(StartFailure::RecoveryFailed),
        }
    }

    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.moves()?.handle(request, txn)
    }

    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.moves()?.on_timer(timer, txn)
    }

    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        self.moves()?.on_give_up(timer, txn)
    }
}
