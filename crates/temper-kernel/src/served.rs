//! How a node serves an app from what admission gave it (S-IR-01): the `App` the one loader returned, held once on
//! the node for every actor of that app and run through the one step by the one [`MoveMachine`]. Nothing here is made
//! per app, reads a skin or interprets anything.
//!
//! The node's program makes a [`HeldBundle`] of each app it serves and hands the host its [`NodeBundles`]. A host makes
//! each actor a [`ServedMachine`], which asks through its transaction what its node holds of its app, and the host
//! answers from the handle it minted from the name the runtime holds the actor under (S-TENANT-01), so no request picks
//! what serves it. A node that holds no bundle for an app serves that app's actors nothing.
//!
//! What other units build on this: the bytes admission stores, which `HeldBundle::of` will take through the IR's one
//! decoder once that lands (S-EVOLVE-08), and the pointer that says which of an app's bundles serves now (S-VERIFY-02).
//! Until then a node holds one bundle per app.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_step::TransitionTable;

use crate::commit::{MoveMachine, Serving};
use crate::scope::{AppScope, ScopeHandle, Scoped, ScopedMap};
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

impl NodeBundles {
    /// From here on this node serves this app under this bundle.
    pub fn hold(&mut self, app: &ScopeHandle<AppScope>, bundle: HeldBundle) {
        self.held.insert(app, bundle);
    }

    pub fn held(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        self.held.get(app)
    }
}

/// The one real machine for an actor of whichever app its name is in, serving what its node holds of that app. It
/// decides nothing itself: every request goes to a [`MoveMachine`].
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
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.moves = txn.held_bundle().map(HeldBundle::machine);
        self.moves().map(drop)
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
