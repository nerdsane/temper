//! A node's outside work on this host (S-WORK-07): the real [`NodeWork`] over the real door and the real module host, each
//! app's own. A wait of any kind gets a thread of its own, since this host's network and a node's ask both hold theirs, so
//! one slow destination delays only its own effect, a destination's deadline can end a wait for it, and a module call runs
//! beside what handlers do, under its limits (S-MODULE-09).
//!
//! What it starts from is each commit this node confirms, and what it does then is ask that actor what comes next. What
//! a restart lost is in the logs, and the actor's wake-up behind pending work brings it back here (S-WORK-01).

use core::future::Future;
use core::pin::Pin;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::task::Context;

use temper_egress::client::Client;
use temper_egress::door::{EgressDoor, Outcome};
use temper_egress::effects::{DoorCall, DoorCalling};
use temper_host::Hosted;
use temper_host::node_task::{AskFailed, Asking, NodeSeam, NodeWork, Running, Waiting};
use temper_ir::hash::sha256;
use temper_ir::kinds::door::Door;
use temper_ir::limits::{Count, MODULE_DEADLINE_TICK, Milliseconds};
use temper_ir::values::{Name, Value};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::module_call::{FailedCall, ModuleEnded};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::scope::{AppScope, ScopeHandle, ScopedMap};
use temper_kernel::seal::KeyBytes;
use temper_wasm::{AppModules, DeadlineClock};
use temperd_runtime::node::{Asked, Confirmed, Node, on_a_thread, run_here};

use crate::WillNotServe;

type ThisNode = Node<Hosted<PlatformMachine>>;

/// What says which app an actor's name is of, from the one door that reads a name.
type AppOf = fn(&str) -> Option<ScopeHandle<AppScope>>;

/// The node part of what one app's outside work needs. Each pass and each call has a clone of its own, and no two share
/// a door.
struct OnThisHost {
    node: ThisNode,
    doors: Vec<Door>,
    door: EgressDoor,
    /// Every app's modules on this node, each reached only through its app's handle.
    modules: Arc<ScopedMap<AppModules>>,
    app_of: AppOf,
    /// What makes each draw of jitter its own: a digest of the root key's file and this boot.
    seed: KeyBytes,
    draws: AtomicU64,
}

impl OnThisHost {
    fn of(
        node: ThisNode,
        doors: &[Door],
        (modules, app_of): (Arc<ScopedMap<AppModules>>, AppOf),
        seed: KeyBytes,
    ) -> Self {
        Self {
            node,
            door: EgressDoor::new(Client::on_this_host(), doors, &[]),
            doors: doors.to_vec(),
            modules,
            app_of,
            seed,
            draws: AtomicU64::new(0),
        }
    }

    fn drawn(&self) -> KeyBytes {
        let mut fed = self.seed.to_vec();
        fed.extend_from_slice(&self.draws.fetch_add(1, Ordering::Relaxed).to_be_bytes());
        sha256(&fed).0
    }
}

impl Clone for OnThisHost {
    fn clone(&self) -> Self {
        Self::of(
            self.node.clone(),
            &self.doors,
            (Arc::clone(&self.modules), self.app_of),
            self.drawn(),
        )
    }
}

impl NodeSeam for OnThisHost {
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a> {
        let (node, actor) = (self.node.clone(), actor.to_owned());
        Box::pin(on_a_thread(move || match node.ask(&actor, &body) {
            Asked::Replied(reply) => Ok(reply),
            Asked::HandlerFailed | Asked::NeverRan | Asked::MayHaveRun => Err(AskFailed),
        }))
    }

    fn after(&self, wait: Milliseconds) -> Waiting<'_> {
        Box::pin(on_a_thread(move || ThisNode::wait_ms(wait.0)))
    }

    fn random(&self) -> u64 {
        let mut bytes = 0_u64.to_be_bytes();
        for (to, from) in bytes.iter_mut().zip(self.drawn()) {
            *to = from;
        }
        u64::from_be_bytes(bytes)
    }

    fn send(&self, call: DoorCall) -> DoorCalling<'_> {
        let seam = self.clone();
        Box::pin(on_a_thread(move || {
            let going: Pin<Box<dyn Future<Output = Outcome> + Send>> =
                Box::pin(async move { call.through(&seam.door).await });
            run_here(going)
        }))
    }

    /// This node has no way yet to keep an actor loaded, so the wake-up behind what is pending brings it back.
    fn keep_loaded(&self, _actor: &str, _keep: bool) {}

    /// A call reaches the modules of its actor's own app, or none, and fails as one that could not be made.
    fn run_module<'a>(&'a self, actor: &'a str, module: &'a Name, input: &'a Value) -> Running<'a> {
        let (modules, app, module, input) = (
            Arc::clone(&self.modules),
            (self.app_of)(actor),
            module.clone(),
            input.clone(),
        );
        Box::pin(on_a_thread(move || {
            match app.as_ref().and_then(|app| modules.get(app)) {
                Some(held) => held.run(&module, &input),
                None => (ModuleEnded::Failed(FailedCall::CouldNotCall), Count(0)),
            }
        }))
    }
}

/// One app's outside work: every name of it starts with its prefix.
struct AppsWork {
    prefix: String,
    control: String,
    work: NodeWork<OnThisHost>,
}

/// What this node's outside work holds of one app: its key prefix and handle, its doors and its modules.
pub struct AppHeld {
    pub prefix: String,
    pub app: ScopeHandle<AppScope>,
    pub doors: Vec<Door>,
    pub modules: AppModules,
}

/// Starts this node's outside work: each app here and what says which app an actor is of, the clock its module calls'
/// deadlines count, a seed of jitter, and what else hears of each commit, since a node tells one reader. An app that
/// declares no destination and no module can ask nothing, so its commits cost nothing here.
pub fn start(
    node: &ThisNode,
    (apps, app_of): (Vec<AppHeld>, AppOf),
    clock: DeadlineClock,
    seed: KeyBytes,
    mut hear_commit: impl FnMut(&Confirmed) + Send + 'static,
) -> Result<(), WillNotServe> {
    let mut held = ScopedMap::default();
    let mut asking = Vec::new();
    for app in apps {
        if !app.modules.is_empty() || app.doors.iter().any(|door| matches!(door, Door::Destination(..))) {
            asking.push((app.prefix, app.doors));
        }
        held.insert(&app.app, app.modules);
    }
    let modules = Arc::new(held);
    let mut works: Vec<AppsWork> = asking
        .into_iter()
        .map(|(prefix, doors)| AppsWork {
            control: format!("{prefix}{CONTROL_ACTOR}"),
            work: NodeWork::new(OnThisHost::of(
                node.clone(),
                &doors,
                (Arc::clone(&modules), app_of),
                seed,
            )),
            prefix,
        })
        .collect();
    // A module call stops at its deadline only if this goes on (S-MODULE-09). It never ends, and dies with the process.
    let mut ticking: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(on_a_thread(move || {
        loop {
            ThisNode::wait_ms(MODULE_DEADLINE_TICK.value().0);
            clock.tick();
        }
    }));
    node.run_off_handlers(move |commit: Option<Confirmed>, turn: &mut Context<'_>| {
        let _started = ticking.as_mut().poll(turn).is_ready();
        if let Some(commit) = commit {
            hear_commit(&commit);
            let Confirmed { actor, epoch, .. } = commit;
            let its_app = works.iter_mut().find(|app| actor.starts_with(&app.prefix));
            if let Some(app) = its_app.filter(|app| actor != app.control) {
                app.work.heard(&actor, epoch);
            }
        }
        for app in &mut works {
            app.work.turn(turn);
        }
    })
    .map_err(|_| WillNotServe::Node)
}
