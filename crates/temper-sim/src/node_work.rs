//! A node's program in a run, as `temper-serve` runs it, with only the I/O boundary stood in for: the program as it
//! starts, `temper_host::program::node_program` ([`ProgramOfALife`]), and the outside work it then runs off its handlers
//! (S-WORK-07), [`OutsideWork`], app by app over each app's own door. A listing and an ask are steps the seed's schedule
//! hears of, a wait reads the run's clock, and what a node hears of a commit is the engine's own word that it is
//! confirmed. A backoff's jitter is no I/O, and is serve's own: each app's seam draws from a [`Jitter`] of the run's
//! root key, its node and the life its program drew, and a copy of a seam from its own, as serve's seams draw. Each takes a turn on every
//! transition unless its node is stalled, dies with its node, and starts again when the node boots.

use std::collections::BTreeMap;
use std::fmt::{self, Debug};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use temper_egress::client::Client;
use temper_egress::door::EgressDoor;
use temper_egress::effects::{DoorCall, DoorCalling};
use temper_host::Jitter;
use temper_host::grants::FollowedGrants;
use temper_host::modules::{FoundApp, FoundBundles, FoundIn};
use temper_host::node_task::{AskFailed, Asking, Keying, Listing, NodeSeam, OutsideWork, Running, Waiting};
use temper_host::program::{self, ProgramSeam};
use temper_host::start::StartSaid;
use temper_io::listen::Ready;
use temper_ir::kinds::door::Door;
use temper_ir::limits::Milliseconds;
use temper_ir::values::{Name, Value};
use temper_kernel::commit::index::StoredAt;
use temper_kernel::keys::VaultKey;
use temper_kernel::module_call::ModuleEnded;
use temper_kernel::platform::CLUSTER_LOG;
use temper_kernel::scope::{AppScope, InputError, RunningScope, ScopeHandle, ScopedMap, mint_running};
use temper_kernel::seal::KeyBytes;
use temper_kernel::start::{OperatorConfig, StartReport};
use temper_wasm::{AppModules, ModuleDoor, ModuleHost, NamedArtefact, run_in_its_app};

use crate::vault::NodeVault;
use crate::{ModuleRun, scenario_name};

/// What each node holds of each app's modules, as a verdict named them, reached only through an app's handle.
#[derive(Default)]
pub(crate) struct HeldModules(pub(crate) ScopedMap<AppModules>);

impl Debug for HeldModules {
    /// That there are some, as what it holds is engines.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HeldModules")
    }
}

/// The engine a node loads the modules of an app it found in the run's store by, as serve's loads them by its own.
pub(crate) struct FoundEngine(pub(crate) ModuleHost);

impl Debug for FoundEngine {
    /// That it is one, as what it holds is engines.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FoundEngine")
    }
}

/// What a node's work has asked and been answered, and the clock it reads, in one place the run also reaches.
struct Desk {
    next_ticket: u64,
    asked: Vec<Ask>,
    /// What this node's work has said to keep loaded or not, in order, by the name the runtime holds each actor under.
    kept: Vec<(String, bool)>,
    answers: BTreeMap<u64, Result<Vec<u8>, AskFailed>>,
    /// The run's clock, which a wait reads.
    elapsed_ms: u64,
    /// Its node's monotonic clock, as `temper_host::mono_ms` reads it on a node.
    mono_ms: u64,
    /// Its node's wall clock, skew and all, as that node's transactions read `now`.
    wall_ms: u64,
    /// Which module calls this node has run, since it was last asked.
    runs: Vec<ModuleRun>,
    /// The listings of the store this node's work has asked for and the run has not answered yet, by ticket.
    to_list: Vec<(u64, String)>,
    /// What each listing found, by ticket, until the work reads it.
    listed: BTreeMap<u64, Vec<(String, StoredAt)>>,
}

/// An ask waiting to become its step.
pub(crate) struct Ask {
    pub(crate) ticket: u64,
    pub(crate) actor: String,
    pub(crate) body: Vec<u8>,
}

#[derive(Clone)]
struct Seam {
    node: u64,
    desk: Arc<Mutex<Desk>>,
    door: Arc<EgressDoor>,
    modules: Arc<HeldModules>,
    /// The world an app found as the node runs reaches its doors in, and the engine that loads its modules.
    world: crate::outside::Outside,
    host: Option<Arc<FoundEngine>>,
    /// What this node's life found in the run's store, if the run has one.
    found: Option<FoundBundles>,
    /// The names this cluster's API answers under, which an app found as the node runs refuses on its doors too.
    api_names: Vec<String>,
    /// The vault this life of the node keeps, if the run tells its nodes of one, which a call that asks for a key reads.
    vault: Option<NodeVault>,
    /// What its jitter draws from, as serve's seam's: the root key and its node's boot, or the seam it was copied from,
    /// since a copy of a [`Jitter`] draws its own seed.
    jitter: Jitter,
}

impl Seam {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The names this cluster's API answers under, as a door takes them to refuse.
    fn refused(&self) -> Vec<&str> {
        self.api_names.iter().map(String::as_str).collect()
    }
}

impl NodeSeam for Seam {
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a> {
        let ticket = {
            let mut desk = self.desk();
            let ticket = desk.next_ticket;
            desk.next_ticket = ticket.saturating_add(1);
            // The work asks by the name the runtime holds an actor under, and a scenario hears of its asks by its own.
            desk.asked.push(Ask {
                ticket,
                actor: scenario_name(actor),
                body,
            });
            ticket
        };
        Box::pin(std::future::poll_fn(move |_| {
            self.desk()
                .answers
                .remove(&ticket)
                .map_or(std::task::Poll::Pending, std::task::Poll::Ready)
        }))
    }

    fn mono_ms(&self) -> u64 {
        self.desk().mono_ms
    }

    fn now_ms(&self) -> u64 {
        self.desk().wall_ms
    }

    fn after(&self, wait: Milliseconds) -> Waiting<'_> {
        let until = self.desk().elapsed_ms.saturating_add(wait.0);
        Box::pin(std::future::poll_fn(move |_| {
            if self.desk().elapsed_ms >= until {
                std::task::Poll::Ready(())
            } else {
                std::task::Poll::Pending
            }
        }))
    }

    /// As `temper-serve`'s seam calls `Node::keep_loaded`, which sends its engine `Input::Pin` or `Input::Unpin`: the run
    /// takes each as the harness's step that gives the node's engine that input.
    fn keep_loaded(&self, actor: &str, keep: bool) {
        self.desk().kept.push((actor.to_owned(), keep));
    }

    /// As serve's seam draws it, from its own [`Jitter`].
    fn random(&self) -> u64 {
        self.jitter.random()
    }

    /// The run's network holds no thread, so a call goes on here, under the seed's schedule.
    fn send(&self, call: DoorCall) -> DoorCalling<'_> {
        Box::pin(async move { call.through(&self.door).await })
    }

    /// Production's host and engine, here and now: its units are the engine's and no clock reads them, so a seed runs the
    /// same call the same. A simulated node ticks no deadline, and stops a call by its instructions alone.
    /// A calling module's run goes on here too, its fiber waiting on each door call as the seed's schedule answers the asks
    /// it makes, and its instance kept meanwhile.
    fn run_module<'a>(&'a self, actor: &'a str, module: &'a Name, input: &'a Value, door: ModuleDoor) -> Running<'a> {
        Box::pin(async move {
            let ran = run_in_its_app(&self.modules.0, mint_running(actor), module, input, door).await;
            self.desk().runs.push(ModuleRun {
                node: self.node,
                actor: scenario_name(actor),
                module: module.clone(),
                ran: !matches!(ran, Ok((ModuleEnded::Refused(_), _))),
            });
            ran
        })
    }

    /// As `temper-serve`'s seam loads an app its node found in its store as it ran: its modules by the production engine,
    /// from what the run's store holds of them, and a door over its own doors alone, in the run's one world.
    fn load_app(&self, found: &FoundApp) -> Option<Self> {
        let host = self.host.as_ref()?;
        let artefacts: Vec<NamedArtefact> = found
            .artefacts
            .iter()
            .map(|named| NamedArtefact {
                module: named.module.clone(),
                named: named.named.0,
                bytes: named.bytes.clone(),
            })
            .collect();
        let loaded = AppModules::load(&host.0, &found.ir, &artefacts).ok()?;
        let mut held = ScopedMap::new();
        held.insert(&found.app, loaded);
        let client = Client::over(Box::new(self.world.clone()));
        Some(Self {
            node: self.node,
            desk: Arc::clone(&self.desk),
            door: Arc::new(EgressDoor::new(client, &found.ir.doors, &self.refused())),
            modules: Arc::new(HeldModules(held)),
            world: self.world.clone(),
            host: Some(Arc::clone(host)),
            found: self.found.clone(),
            api_names: self.api_names.clone(),
            vault: self.vault.clone(),
            jitter: self.jitter.clone(),
        })
    }

    fn app_of(&self, actor: &str) -> Option<ScopeHandle<AppScope>> {
        match mint_running(actor) {
            Ok(RunningScope::Actor(running)) => Some(running.app()),
            Ok(RunningScope::PlatformLog(_)) | Err(_) => None,
        }
    }

    fn found_bundle(&self, app: &ScopeHandle<AppScope>) -> Option<String> {
        self.found.as_ref()?.bundle_of(app)
    }

    /// As serve's seam lists its node's store: the run answers it from its bucket as that node sees it, after the turn
    /// that asked ([`NodesWork::listings_asked`]).
    fn files_for_the_index<'a>(&'a self, start: &'a str) -> Listing<'a> {
        let ticket = {
            let mut desk = self.desk();
            let ticket = desk.next_ticket;
            desk.next_ticket = ticket.saturating_add(1);
            desk.to_list.push((ticket, start.to_owned()));
            ticket
        };
        Box::pin(std::future::poll_fn(move |_| {
            self.desk()
                .listed
                .remove(&ticket)
                .map_or(std::task::Poll::Pending, std::task::Poll::Ready)
        }))
    }

    /// This life of the node's own vault reads the value off the run's store, over the run's outside world, as serve's
    /// does over its sockets, its steps going on as the run moves. A node of a run that keeps no vault, as one started with
    /// no `--vault-store`, holds no value.
    fn read_key<'a>(&'a self, key: &'a VaultKey, version: u64, call: DoorCall) -> Keying<'a> {
        let vault = self.vault.clone();
        Box::pin(async move {
            match vault {
                Some(vault) => vault.0.key(key, version, call).await,
                None => Some(call),
            }
        })
    }
}

/// One node's work, for as long as that node stays up: the desk its apps' seams share, the work itself, and the boot of
/// its node it began in.
struct OnNode {
    desk: Arc<Mutex<Desk>>,
    work: OutsideWork<Seam>,
    boots: u64,
}

impl OnNode {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a run's nodes hold of the outside: the world they reach, and each app with outside work, by its key prefix, with
/// the doors it declares (`temper_host::node_task::asks_outside` has said it has some).
pub(crate) struct Reach<'a> {
    pub(crate) world: &'a crate::outside::Outside,
    pub(crate) apps: &'a [(String, Vec<Door>)],
    pub(crate) modules: &'a Arc<HeldModules>,
    /// The names this cluster's API answers under, as the node's operator gave them, which its doors refuse.
    pub(crate) api_names: &'a [String],
    /// What this node's life finds in the run's store as it runs, that store, and the engine an app found there has its
    /// modules loaded by: the node's program finds such an app's work by these (`temper_host::node_task::OutsideWork`).
    pub(crate) finding: Option<(FoundIn, FoundBundles, &'a Arc<FoundEngine>)>,
    /// The vault this life of the node keeps, if the run tells its nodes of one (`Options::vault`).
    pub(crate) vault: Option<NodeVault>,
    /// The root key its node is configured with, and the number this life's program drew as it began, which serve's
    /// outside work draws its jitter under, with its node (`Jitter::of_a_life`).
    pub(crate) life: (KeyBytes, u64),
}

/// Every node's outside work in a run.
#[derive(Default)]
pub(crate) struct NodesWork {
    on: BTreeMap<u64, OnNode>,
    /// Which node's ticket each ask's call answers.
    calls: BTreeMap<u64, (u64, u64)>,
    /// Which module calls have run on any node, in order, a node that is gone's among them.
    runs: Vec<ModuleRun>,
}

impl Debug for NodesWork {
    /// Which nodes have work, as what it holds is futures.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.on.keys()).finish()
    }
}

impl NodesWork {
    /// A node is gone, and its work with it.
    pub(crate) fn node_down(&mut self, node: u64) {
        if let Some(on) = self.on.get(&node) {
            let ran = std::mem::take(&mut on.desk().runs);
            self.runs.extend(ran);
        }
        self.on.remove(&node);
        self.calls.retain(|_, (on, _)| *on != node);
    }

    /// Which module calls have run on any node, in order.
    pub(crate) fn runs(&self) -> Vec<ModuleRun> {
        let still_up = self.on.values().flat_map(|on| on.desk().runs.clone());
        self.runs.iter().cloned().chain(still_up).collect()
    }

    fn on_node(&mut self, node: u64, reach: &Reach<'_>, boots: u64) -> &mut OnNode {
        self.on.entry(node).or_insert_with(|| {
            let desk = Arc::new(Mutex::new(Desk {
                next_ticket: 0,
                asked: vec![],
                kept: vec![],
                to_list: vec![],
                listed: BTreeMap::new(),
                answers: BTreeMap::new(),
                elapsed_ms: 0,
                mono_ms: 0,
                wall_ms: 0,
                runs: vec![],
            }));
            // Each seam begins its draws from this node's and this life's seed, as each of serve's does.
            let (root, life) = reach.life;
            let jitter = Jitter::of_a_life(&root, node, life);
            // Each app's seam reaches that app's doors alone, as serve's does. Its calls share one door, where serve
            // builds one for each call. Each refuses the cluster's own API, by the names its operator gave (S-DOOR-07).
            let refused: Vec<&str> = reach.api_names.iter().map(String::as_str).collect();
            let seams = reach.apps.iter().map(|(prefix, doors)| {
                let client = Client::over(Box::new(reach.world.clone()));
                let seam = Seam {
                    node,
                    modules: Arc::clone(reach.modules),
                    desk: Arc::clone(&desk),
                    door: Arc::new(EgressDoor::new(client, doors, &refused)),
                    world: reach.world.clone(),
                    host: None,
                    found: None,
                    api_names: reach.api_names.to_vec(),
                    vault: reach.vault.clone(),
                    jitter: Jitter::from_seed(jitter),
                };
                (prefix.clone(), seam)
            });
            let mut work = OutsideWork::new(seams.collect::<Vec<_>>());
            if let Some((found_in, found, host)) = &reach.finding {
                let seam = Seam {
                    node,
                    modules: Arc::new(HeldModules(ScopedMap::new())),
                    desk: Arc::clone(&desk),
                    door: Arc::new(EgressDoor::new(
                        Client::over(Box::new(reach.world.clone())),
                        &[],
                        &refused,
                    )),
                    world: reach.world.clone(),
                    host: Some(Arc::clone(host)),
                    found: Some(found.clone()),
                    api_names: reach.api_names.to_vec(),
                    vault: reach.vault.clone(),
                    jitter: Jitter::from_seed(jitter),
                };
                work = work.finding_others_by(found_in.clone(), seam);
            }
            // Each app's index's passes ask through a seam that reaches no doors and loads no modules, as serve's does.
            let passing = Seam {
                node,
                modules: Arc::new(HeldModules(ScopedMap::new())),
                desk: Arc::clone(&desk),
                door: Arc::new(EgressDoor::new(
                    Client::over(Box::new(reach.world.clone())),
                    &[],
                    &refused,
                )),
                world: reach.world.clone(),
                host: None,
                found: None,
                api_names: reach.api_names.to_vec(),
                vault: reach.vault.clone(),
                jitter: Jitter::from_seed(jitter),
            };
            let work = work.passing_over(passing);
            OnNode { work, desk, boots }
        })
    }

    /// The apps this node serves now, by key prefix, as its board says: each has its index's passes in this node's work
    /// from now on, as serve's work hears of them each turn.
    pub fn serves(&mut self, node: u64, prefixes: impl IntoIterator<Item = String>) {
        if let Some(on) = self.on.get_mut(&node) {
            on.work.serves(prefixes);
        }
    }

    /// Whether this node's work has begun.
    pub(crate) fn has(&self, node: u64) -> bool {
        self.on.contains_key(&node)
    }

    /// Which boot of its node this node's work began in, if it has begun.
    pub(crate) fn life(&self, node: u64) -> Option<u64> {
        self.on.get(&node).map(|on| on.boots)
    }

    /// This node's work begins in this boot of it, before any commit of it is heard.
    pub(crate) fn begin(&mut self, node: u64, (reach, boots): (&Reach<'_>, u64)) {
        self.on_node(node, reach, boots);
    }

    /// This node holds this actor, by the name the runtime holds it under, under this epoch, and a commit of it is
    /// confirmed.
    pub(crate) fn heard(&mut self, node: u64, (reach, boots): (&Reach<'_>, u64), actor: &str, epoch: u64) {
        self.on_node(node, reach, boots).work.heard(actor, epoch);
    }

    /// This node's turn, at this time and at these readings of its node's monotonic and wall clocks. Comes back with
    /// what it asked.
    pub(crate) fn turn(&mut self, node: u64, (elapsed_ms, mono_ms, wall_ms): (u64, u64, u64)) -> Vec<Ask> {
        let Some(on) = self.on.get_mut(&node) else {
            return vec![];
        };
        on.desk().elapsed_ms = elapsed_ms;
        on.desk().mono_ms = mono_ms;
        on.desk().wall_ms = wall_ms;
        on.work.turn(&mut Context::from_waker(Waker::noop()));
        std::mem::take(&mut on.desk().asked)
    }

    /// The listings of the store this node's work has asked for since it was last asked, by ticket.
    pub(crate) fn listings_asked(&mut self, node: u64) -> Vec<(u64, String)> {
        self.on
            .get_mut(&node)
            .map_or_else(Vec::new, |on| std::mem::take(&mut on.desk().to_list))
    }

    /// What a listing this node's work asked for found.
    pub(crate) fn listed(&mut self, node: u64, ticket: u64, found: Vec<(String, StoredAt)>) {
        if let Some(on) = self.on.get_mut(&node) {
            on.desk().listed.insert(ticket, found);
        }
    }

    /// What this node's work has said to keep loaded or not since it was last asked, in order.
    pub(crate) fn kept(&mut self, node: u64) -> Vec<(String, bool)> {
        self.on
            .get_mut(&node)
            .map_or_else(Vec::new, |on| std::mem::take(&mut on.desk().kept))
    }

    /// This ask has become this call.
    pub(crate) fn asked(&mut self, call: u64, node: u64, ticket: u64) {
        self.calls.insert(call, (node, ticket));
    }

    /// How a call ended, if it was an ask. Says whether it was.
    pub(crate) fn answered(&mut self, call: u64, result: Result<&[u8], AskFailed>) {
        let Some((node, ticket)) = self.calls.remove(&call) else {
            return;
        };
        if let Some(on) = self.on.get_mut(&node) {
            on.desk().answers.insert(ticket, result.map(<[u8]>::to_vec));
        }
    }
}

/// What a node's program, as it starts (`temper_host::program`), has asked of its node and been told, and the clocks it
/// reads, in one place the run also reaches. Each listing and each ask becomes a step of the run.
#[derive(Default)]
struct ProgramDesk {
    wall_ms: u64,
    mono_ms: u64,
    next_ticket: u64,
    /// Listings of an actor's files to make, by ticket.
    to_list: Vec<(u64, String)>,
    listed: BTreeMap<u64, Option<bool>>,
    /// Asks to make, by ticket.
    to_ask: Vec<Ask>,
    replies: BTreeMap<u64, Option<Vec<u8>>>,
    pointers_on: bool,
    handlers_on: bool,
    /// When the wait it is in ends, on its node's monotonic clock, as a production node's thread sleeps until then.
    waits_until: Option<u64>,
}

/// A node's I/O and threads as its program meets them while it starts: the seam the simulator gives
/// `temper_host::program::node_program`, as `temper-serve` gives its own.
#[derive(Clone, Default)]
struct ProgramSeamHere(Arc<Mutex<ProgramDesk>>);

impl ProgramSeamHere {
    fn desk(&self) -> MutexGuard<'_, ProgramDesk> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ticket(desk: &mut ProgramDesk) -> u64 {
        let ticket = desk.next_ticket;
        desk.next_ticket = ticket.saturating_add(1);
        ticket
    }
}

/// A wait of a node's program, until this time on its node's monotonic clock, as a production node's thread sleeps.
pub(crate) struct ProgramWait<'a> {
    seam: &'a ProgramSeamHere,
    until: u64,
}

impl Future for ProgramWait<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        let mut desk = self.seam.desk();
        if desk.mono_ms >= self.until {
            desk.waits_until = None;
            Poll::Ready(())
        } else {
            desk.waits_until = Some(self.until);
            Poll::Pending
        }
    }
}

/// A listing a node's program asked for, under way until the run says what it found.
pub(crate) struct ProgramListing<'a> {
    seam: &'a ProgramSeamHere,
    ticket: u64,
}

impl Future for ProgramListing<'_> {
    type Output = Option<bool>;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<bool>> {
        self.seam
            .desk()
            .listed
            .remove(&self.ticket)
            .map_or(Poll::Pending, Poll::Ready)
    }
}

/// An ask a node's program made, under way until the run says what came of it.
pub(crate) struct ProgramAsk<'a> {
    seam: &'a ProgramSeamHere,
    ticket: u64,
}

impl Future for ProgramAsk<'_> {
    type Output = Option<Vec<u8>>;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Vec<u8>>> {
        self.seam
            .desk()
            .replies
            .remove(&self.ticket)
            .map_or(Poll::Pending, Poll::Ready)
    }
}

impl ProgramSeam for ProgramSeamHere {
    /// A run's nodes begin their outside work from what the run holds, and nothing of it fails to begin.
    type Parts = ();
    type Failed = core::convert::Infallible;
    type Listing<'a> = ProgramListing<'a>;
    type Asking<'a> = ProgramAsk<'a>;
    type Waiting<'a> = ProgramWait<'a>;
    type Starting<'a> = Pin<Box<dyn Future<Output = Vec<StartReport>> + Send + 'a>>;
    fn now_ms(&self) -> u64 {
        self.desk().wall_ms
    }
    fn mono_ms(&self) -> u64 {
        self.desk().mono_ms
    }

    fn cluster_log(&self) -> Result<RunningScope, InputError> {
        mint_running(CLUSTER_LOG)
    }

    fn wait(&self, ms: u64) -> ProgramWait<'_> {
        let until = self.desk().mono_ms.saturating_add(ms);
        ProgramWait { seam: self, until }
    }

    fn has_files<'a>(&'a self, actor: &'a str) -> ProgramListing<'a> {
        let ticket = {
            let mut desk = self.desk();
            let ticket = Self::ticket(&mut desk);
            desk.to_list.push((ticket, actor.to_owned()));
            ticket
        };
        ProgramListing { seam: self, ticket }
    }

    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> ProgramAsk<'a> {
        let ticket = {
            let mut desk = self.desk();
            let ticket = Self::ticket(&mut desk);
            desk.to_ask.push(Ask {
                ticket,
                actor: actor.to_owned(),
                body,
            });
            ticket
        };
        ProgramAsk { seam: self, ticket }
    }

    /// What a node's program says goes to whoever runs it, and a run has no one there.
    fn heard_at_start(&self, _said: &StartSaid) {}

    fn first_start<'a>(&'a self, config: &'a OperatorConfig) -> Self::Starting<'a> {
        Box::pin(program::asks_of_the_cluster_log(self, config))
    }

    fn keep_the_pointers(&self) -> Result<(), Self::Failed> {
        self.desk().pointers_on = true;
        Ok(())
    }

    fn run_off_handlers(&self, (): ()) -> Result<(), Self::Failed> {
        self.desk().handlers_on = true;
        Ok(())
    }
}

/// A node's program under way while it starts, for one life of that node.
type Underway = Pin<Box<dyn Future<Output = (Vec<StartReport>, Result<(), core::convert::Infallible>)> + Send>>;

/// One life of one node's program: its seam, the program while it starts, and what its start said once it has ended.
pub(crate) struct ProgramOfALife {
    pub(crate) boots: u64,
    /// The number it drew as it began, as serve draws its life once `Node::start` returns: from the randomness at the I/O
    /// boundary, here the run's seed (`Sim::a_life_drawn`). None for a node with no process.
    pub(crate) life: Option<u64>,
    seam: ProgramSeamHere,
    starting: Option<Underway>,
    pub(crate) reports: Option<Vec<StartReport>>,
    /// Opened once its start has ended, as serve opens its listener's (`temper_io::listen::Ready`).
    ready: Ready,
}

impl Debug for ProgramOfALife {
    /// Where it is, as what it holds is a future.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProgramOfALife")
            .field("boots", &self.boots)
            .field("ended", &self.reports.is_some())
            .finish_non_exhaustive()
    }
}

/// What one turn of a node's program asked of its node: listings of an actor's files and asks of an actor, by ticket.
pub(crate) struct ProgramAsked {
    pub(crate) to_list: Vec<(u64, String)>,
    pub(crate) to_ask: Vec<Ask>,
}

impl ProgramOfALife {
    /// A node's program begins for this life of it, under the number it drew, as `temper-serve` runs it,
    /// with this configuration, following the grants of each app it was started with whose policy reads one.
    pub(crate) fn begins(
        (boots, life): (u64, Option<u64>),
        config: OperatorConfig,
        followed: Vec<FollowedGrants>,
    ) -> Self {
        let seam = ProgramSeamHere::default();
        let starting: Underway = Box::pin(program::node_program(seam.clone(), config, followed, ()));
        Self {
            boots,
            life,
            seam,
            starting: Some(starting),
            reports: None,
            ready: Ready::not_yet(),
        }
    }

    /// The program goes as far as it can at these times on its node's clocks, and says what it asked.
    pub(crate) fn turn(&mut self, wall_ms: u64, mono_ms: u64) -> ProgramAsked {
        {
            let mut desk = self.seam.desk();
            desk.wall_ms = wall_ms;
            desk.mono_ms = mono_ms;
        }
        if let Some(starting) = self.starting.as_mut()
            && let Poll::Ready((reports, _)) = starting.as_mut().poll(&mut Context::from_waker(Waker::noop()))
        {
            self.starting = None;
            self.reports = Some(reports);
            self.ready.open();
        }
        let mut desk = self.seam.desk();
        ProgramAsked {
            to_list: std::mem::take(&mut desk.to_list),
            to_ask: std::mem::take(&mut desk.to_ask),
        }
    }

    /// What a listing this program asked for found.
    pub(crate) fn listed(&self, ticket: u64, has_files: Option<bool>) {
        self.seam.desk().listed.insert(ticket, has_files);
    }

    /// What an ask this program made came to.
    pub(crate) fn replied(&self, ticket: u64, reply: Option<Vec<u8>>) {
        self.seam.desk().replies.insert(ticket, reply);
    }

    /// Its node's turns at its apps' pointers have begun.
    pub(crate) fn keeps_the_pointers(&self) -> bool {
        self.seam.desk().pointers_on
    }

    /// Its node's outside work has begun, and it hears each commit it confirms.
    pub(crate) fn runs_off_handlers(&self) -> bool {
        self.seam.desk().handlers_on
    }

    /// What its node's callers are held until: opened once its start has ended.
    pub(crate) fn ready(&self) -> Ready {
        self.ready.clone()
    }

    /// When the wait its start is in ends, on its node's monotonic clock, if it is in one.
    pub(crate) fn waits_until(&self) -> Option<u64> {
        self.seam.desk().waits_until
    }
}
