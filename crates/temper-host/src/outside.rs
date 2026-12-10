//! A node's outside work over its I/O (S-WORK-07): the [`NodeSeam`] the production [`OutsideWork`] runs on, over each
//! app's own destinations and modules, and the ticking its module calls' deadlines stop by (S-MODULE-09). `temper-serve` and the
//! simulator both run this over their own [`OutsideIo`]; neither has a seam of its own.
//!
//! What it starts from is each commit the node confirms, and what it does then is ask that actor what comes next. What a
//! restart lost is in the logs, and the actor's wake-up behind pending work brings it back (S-WORK-01).

use std::sync::Arc;

use temper_api::shell::AskEnded;
use temper_egress::effects::{EgressCall, EgressCalling};
use temper_ir::kinds::integration::Integration;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::limits::{Caps, GRANTS_ASK_AGAIN, MODULE_DEADLINE_TICK, Milliseconds, POINTER_TURN_EVERY};
use temper_ir::values::{Name, Value};
use temper_ir::views::{Shown, View};
use temper_kernel::keys::VaultKey;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, ScopedMap};
use temper_kernel::seal::KeyBytes;
use temper_wasm::{AppModules, DeadlineClock, ModuleHost, NamedArtefact, Signer, run_in_its_app};

use crate::Jitter;
use crate::grants::NodeGrants;
use crate::modules::{FoundApp, FoundBundles, FoundIn};
use crate::node_io::{Going, NodeIo, OutsideIo};
use crate::node_task::{
    AskFailed, Asking, Keying, Listing, NodeSeam, OutsideWork, Running, RunsEgress, Waiting, named_app,
};

/// What a node holds that its outside work reads: what its operator configured of it, and what this life follows of its
/// apps' grants.
#[derive(Clone, Default)]
pub struct Held {
    /// The names this cluster's own API answers under, which the egress adapter refuses on every hop (S-DOOR-07).
    pub api_names: Vec<String>,
    /// What this life of the node follows of its apps' grants, the one following its egress asks under, so each ask of its
    /// own is decided under grants heard within their window (S-POLICY-04, [`under_current_grants`]).
    pub grants: NodeGrants,
    /// The profile of limits this node runs under: production's, unless the simulator hands it its small-cap profile.
    pub caps: Caps,
}

/// What a node's outside work holds of one app: its key prefix and handle, the bundle it was started with, if one is
/// named, its destinations and its modules.
pub struct AppHeld {
    pub prefix: String,
    pub app: ScopeHandle<AppScope>,
    pub bundle: Option<String>,
    pub integrations: Vec<Integration>,
    pub modules: AppModules,
}

/// Every app's modules on this node, each reached only through its app's handle.
#[derive(Clone)]
struct ModulesHere {
    held: Arc<ScopedMap<AppModules>>,
    /// The clock the modules of an app found as the node runs stop at their deadlines by, as the started ones' do.
    clock: DeadlineClock,
    /// What this life of the node found in its store, by each app's handle, if it reads a store.
    found: Option<FoundBundles>,
}

/// The node part of what one app's outside work needs. Each pass and each call has a copy of its own, and each call a
/// egress of its own.
pub struct OnANode<N: OutsideIo> {
    io: N,
    integrations: Vec<Integration>,
    /// The module contracts of the bundle the destinations are of, whose source hashes its destinations' keys are granted under.
    contracts: Vec<ModuleContract>,
    modules: ModulesHere,
    /// What its jitter draws from: the root key's seed, this node and this life, or the seam it was copied from.
    jitter: Jitter,
    held: Held,
}

impl<N: OutsideIo> OnANode<N> {
    /// It takes what it is given whole and copies nothing, so `clone` calls this and this never calls back.
    fn of(
        io: N,
        (integrations, contracts): (&[Integration], &[ModuleContract]),
        modules: ModulesHere,
        (jitter, held): (Jitter, Held),
    ) -> Self {
        Self {
            io,
            integrations: integrations.to_vec(),
            contracts: contracts.to_vec(),
            modules,
            jitter,
            held,
        }
    }
}

impl<N: OutsideIo> OnANode<N> {
    /// A seam that reaches no destination.
    fn over_no_integrations(io: N, modules: ModulesHere, made: (Jitter, Held)) -> Self {
        Self::of(io, (&[], &[]), modules, made)
    }
}

impl<N: OutsideIo> Clone for OnANode<N> {
    fn clone(&self) -> Self {
        Self::of(
            self.io.clone(),
            (&self.integrations, &self.contracts),
            self.modules.clone(),
            (self.jitter.clone(), self.held.clone()),
        )
    }
}

impl<N: OutsideIo> NodeSeam for OnANode<N> {
    /// Asked through the node as any caller's ask is, once the grants it is decided under were heard within their
    /// window: an index's pass asks with no caller at any egress, often long after the last (DST-FINDINGS 247).
    fn caps(&self) -> Caps {
        self.held.caps
    }

    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a> {
        let (io, grants, actor) = (self.io.clone(), self.held.grants.clone(), actor.to_owned());
        let asked = self.io.beside(Box::pin(async move {
            under_current_grants(&io, &grants, &actor).await;
            io.ask(&actor, body).await
        }));
        Box::pin(async move {
            match asked.await {
                AskEnded::Replied(reply) => Ok(reply),
                AskEnded::HandlerFailed | AskEnded::NeverRan | AskEnded::MayHaveRun => Err(AskFailed),
            }
        })
    }

    fn after(&self, wait: Milliseconds) -> Waiting<'_> {
        self.io.after(wait.0)
    }

    fn mono_ms(&self) -> u64 {
        self.io.mono_ms()
    }

    fn now_ms(&self) -> u64 {
        self.io.now_ms()
    }

    fn random(&self) -> u64 {
        self.jitter.random()
    }

    /// The next draw of the same jitter, whole, digested with the actor it is for. Its seed is the root key's, so no one
    /// off the node can work it out. Every app's seam on a node starts from the same seed, so the n-th draw is the same
    /// in each: digesting it with the actor keeps what one app's signer is handed from telling anything of another's.
    fn fresh_bytes(&self, actor: &str) -> temper_kernel::seal::KeyBytes {
        temper_ir::hash::sha256(&[self.jitter.drawn().as_slice(), actor.as_bytes()].concat()).0
    }

    /// The destination's signing module, from the modules of the actor's own app, and the keys the destination lists.
    fn signing(&self, actor: &str, destination: &Name) -> Option<(Signer, Vec<Name>)> {
        let destination = self
            .integrations
            .iter()
            .find(|integration| integration.name() == Some(destination))?
            .destination()?;
        let module = destination.middleware.as_ref()?;
        let app = self.app_of(actor)?;
        let signer = self.modules.held.get(&app)?.signer(module)?;
        Some((signer, destination.keys.clone()))
    }

    /// Through an egress adapter of its own, over its app's destinations, refusing this cluster's own API names.
    fn send(&self, call: EgressCall) -> EgressCalling<'_> {
        let refused: Vec<&str> = self.held.api_names.iter().map(String::as_str).collect();
        self.io
            .beside(self.io.send((&self.integrations, &self.contracts), &refused, call))
    }

    /// The node keeps the actor loaded while its outside work is pending (S-CLUSTER-06), by the engine's own pin.
    fn keep_loaded(&self, actor: &str, keep: bool) {
        self.io.keep_loaded(actor, keep);
    }

    /// A call reaches the modules of its actor's own app, or none, and fails as one that could not be made. A calling
    /// module's run goes on to its end, waiting on each egress call.
    fn run_module<'a>(&'a self, actor: &'a str, module: &'a Name, input: &'a Value, egress: RunsEgress) -> Running<'a> {
        let (held, io) = (Arc::clone(&self.modules.held), self.io.clone());
        let (actor, module, input) = (actor.to_owned(), module.clone(), input.clone());
        let running: Going<_> = Box::pin(async move {
            io.began_a_run(&actor, &module);
            let ran = run_in_its_app(&held, io.running(&actor), &module, &input, egress).await;
            io.heard_a_run(&actor, &module, &ran);
            ran
        });
        self.io.beside(running)
    }

    /// An app this node found in its store as it ran: a seam over its destinations alone, with its modules as its verdict named
    /// them, loaded by an engine that ticks by this node's deadline clock; or none, said, if what was found of a module
    /// is not what the verdict named.
    fn load_app(&self, found: &FoundApp) -> Option<Self> {
        let artefacts: Vec<NamedArtefact> = found
            .artefacts
            .iter()
            .map(|named| NamedArtefact {
                module: named.module.clone(),
                named: named.named.0,
                bytes: named.bytes.clone(),
            })
            .collect();
        let loaded = ModuleHost::ticking_by(&self.modules.clock)
            .map_err(|_| None)
            .and_then(|host| AppModules::load(&host, &found.ir, &artefacts).map_err(Some));
        match loaded {
            Ok(loaded) => {
                let mut held = ScopedMap::new();
                held.insert(&found.app, loaded);
                let modules = ModulesHere {
                    held: Arc::new(held),
                    clock: self.modules.clock.clone(),
                    found: self.modules.found.clone(),
                };
                let made = (self.jitter.clone(), self.held.clone());
                let bundle = (found.ir.integrations.as_slice(), found.ir.module_contracts.as_slice());
                Some(Self::of(self.io.clone(), bundle, modules, made))
            }
            Err(Some(refused)) => {
                no_work_here(
                    &self.io,
                    found,
                    "outside work: a bundle holds no sound artefact of a module",
                    Some(&refused.module),
                );
                None
            }
            Err(None) => {
                no_work_here(&self.io, found, "outside work: no module engine for an app", None);
                None
            }
        }
    }

    fn running(&self, actor: &str) -> Option<RunningScope> {
        self.io.running(actor).ok()
    }

    fn app_of(&self, actor: &str) -> Option<ScopeHandle<AppScope>> {
        match self.running(actor)? {
            RunningScope::Actor(running) => Some(running.app()),
            RunningScope::PlatformLog(_) => None,
        }
    }

    fn found_bundle(
        &self,
        app: &ScopeHandle<AppScope>,
        bundle: &str,
        store: &crate::BundleStore,
    ) -> Option<temper_kernel::served::LoadedBundle> {
        self.modules.found.as_ref()?.peek_or_load(app, bundle, store)?.ok()
    }

    fn last_found_bundle(&self, app: &ScopeHandle<AppScope>) -> Option<(String, temper_kernel::served::LoadedBundle)> {
        self.modules.found.as_ref()?.last_of(app)
    }

    /// The node's store, listed as its own reads list it.
    fn files_for_the_index<'a>(&'a self, prefix: &'a str) -> Listing<'a> {
        self.io.beside(self.io.files_for_the_index(prefix))
    }

    fn files_for_named_index<'a>(&'a self, app_prefix: &'a str, index: &'a str, under: &'a str) -> Listing<'a> {
        self.io.beside(self.io.files_for_named_index(app_prefix, index, under))
    }

    /// As the node says anything, for whoever runs it.
    fn tell(&self, view: &View<'_>) {
        self.io.tell(view);
    }

    /// The node's own vault reads the value off its store, as the node keeps it.
    fn read_key<'a>(&'a self, key: &'a VaultKey, version: u64, call: EgressCall) -> Keying<'a> {
        self.io.beside(self.io.read_key(key, version, call))
    }
}

/// What a node's outside work begins with once its program's start has ended: each app with its destinations, those apps'
/// modules, what this life finds in its store as it runs and that store, the clock its module calls' deadlines count,
/// the seed its jitter draws from and what its operator configured of it.
pub struct OutsideBegins {
    pub apps: Vec<AppHeld>,
    pub finding: Option<(FoundBundles, FoundIn)>,
    /// Optional IR bundle store + cache for per-record index discovery when `finding` (module loading) is absent.
    pub bundles: Option<(FoundBundles, crate::BundleStore)>,
    pub clock: DeadlineClock,
    pub jitter: KeyBytes,
    pub held: Held,
}

/// A node's outside work over its I/O, and the ticking its module calls stop at their deadlines by, which goes on for as
/// long as the node does (S-MODULE-09). An app that declares no destination and no module can ask nothing, so its
/// commits cost nothing here; an app the node finds in its store as it runs has its work here too, by the node's
/// program's rule (`OutsideWork`, DST findings 184), over a seam this one loads for it.
pub fn outside_work<N: OutsideIo>(io: &N, begins: OutsideBegins) -> (OutsideWork<OnANode<N>>, Going<()>) {
    let OutsideBegins {
        apps,
        finding,
        bundles,
        clock,
        jitter,
        held,
    } = begins;
    // What each app's bundle declares of its destinations is copied whole, and nothing here writes one (S-EVOLVE-08).
    let asking: Vec<(String, Vec<Integration>, Vec<ModuleContract>)> = apps
        .iter()
        .map(|app| {
            (
                app.prefix.clone(),
                app.integrations.clone(),
                app.modules.contracts().to_vec(),
            )
        })
        .collect();
    let started_under: Vec<Option<String>> = apps.iter().map(|app| app.bundle.clone()).collect();
    let mut modules = ScopedMap::new();
    for app in apps {
        modules.insert(&app.app, app.modules);
    }
    let (found, found_in, bundle_store) = match (finding, bundles) {
        (Some((found, found_in)), _) => {
            let store = found_in.store.clone();
            (Some(found), Some(found_in), Some(store))
        }
        (None, Some((found, store))) => (Some(found), None, Some(store)),
        (None, None) => (None, None, None),
    };
    let here = ModulesHere {
        held: Arc::new(modules),
        clock: clock.clone(),
        found: found.clone(),
    };
    let made = || (Jitter::from_seed(jitter), held.clone());
    // A seam over no destinations and no modules, for what needs neither: the passes of each app's index, and finding an app.
    let none = ModulesHere {
        held: Arc::new(ScopedMap::new()),
        clock: clock.clone(),
        found,
    };
    // Each app's index is caught up from its records' logs by passes the node holding it makes, over every app this
    // node serves, destinations or not (`OutsideWork::serves`, DST findings 238).
    let mut works = OutsideWork::new(asking.into_iter().zip(started_under).map(
        |((prefix, integrations, contracts), bundle)| {
            let seam = OnANode::of(io.clone(), (&integrations, &contracts), here.clone(), made());
            (prefix, bundle, seam)
        },
    ))
    .passing_over(OnANode::over_no_integrations(io.clone(), none.clone(), made()));
    if let Some(store) = bundle_store {
        works = works.reading_bundles_from(store);
    }
    if let Some(found_in) = found_in {
        works = works.finding_others_by(found_in, OnANode::over_no_integrations(io.clone(), none, made()));
    }
    let ticking = io.beside(Box::pin(tick_deadlines(io.clone(), clock)));
    (works, ticking)
}

/// Waits, before the node's own ask of this actor, until this life has heard the actor's app's grants within their window
/// (S-POLICY-04, `NodeGrants::waits_before_its_own_ask`): each look marks the app wanted, and the node program's next
/// turn at its pointers asks its control actor, so it looks again a turn later. It waits no longer than the window
/// itself: by then an ask that did not come back is one the control actor could not answer in time, and the ask goes
/// on to be refused before its key, as S-COMMIT-02 has a request refused so (DST-FINDINGS 247).
async fn under_current_grants<N: OutsideIo>(io: &N, grants: &NodeGrants, actor: &str) {
    let Ok(running) = io.running(actor) else {
        return;
    };
    let until = io.mono_ms().saturating_add(GRANTS_ASK_AGAIN.value().0);
    while grants.waits_before_its_own_ask(&running, io.mono_ms()) && io.mono_ms() < until {
        io.sleep(POINTER_TURN_EVERY.value().0).await;
    }
}

/// Tells the node's module calls that time has passed, every `MODULE_DEADLINE_TICK` on its clock, for as long as the
/// node runs: a module call stops at its deadline only while this goes on (S-MODULE-09).
async fn tick_deadlines<N: OutsideIo>(io: N, clock: DeadlineClock) {
    loop {
        io.sleep(MODULE_DEADLINE_TICK.value().0).await;
        clock.tick();
    }
}

/// Tells why this app has no outside work here, as a view: its tenant, its app and the module, if one is at fault.
fn no_work_here<N: NodeIo>(io: &N, found: &FoundApp, what: &'static str, module: Option<&Name>) {
    let named = named_app(&found.prefix);
    let fields: Vec<_> = named
        .iter()
        .flat_map(|(tenant, app)| [("tenant", Shown::Name(tenant)), ("app", Shown::Name(app))])
        .chain(module.map(|module| ("module", Shown::Name(module))))
        .collect();
    io.tell(&View { what, fields: &fields });
}
