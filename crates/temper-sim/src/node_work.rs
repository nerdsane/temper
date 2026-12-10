//! A node's program in a run, as `temper-serve` runs it, with only the I/O boundary stood in for: the program as it
//! starts, `temper_host::program::node_program` ([`ProgramOfALife`]), and the outside work it then runs off its handlers
//! (S-WORK-07), production's own (`temper_host::outside`), over this run's [`NodeIo`]: an ask is a step the seed's schedule
//! hears of, a wait reads the run's clock, and what a node hears of a commit is the engine's own word that it is
//! confirmed. Each node's work begins once its program runs it off its handlers, dies with its node, and starts again
//! when the node boots; each life loads its apps' modules with an engine of its own, as each of serve's processes does,
//! whose deadline clock its work ticks by.

use std::collections::BTreeMap;
use std::fmt::{self, Debug};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use temper_api::shell::AskEnded;
use temper_egress::client::Client;
use temper_egress::effects::EgressCall;
use temper_egress::egress::{Egress, Outcome};
use temper_host::grants::FollowedGrants;
use temper_host::grants::NodeGrants;
use temper_host::modules::{FoundBundles, FoundIn};
use temper_host::node_io::{Going, NodeIo, OutsideIo};
use temper_host::node_task::OutsideWork;
use temper_host::outside::{self, AppHeld, OnANode, OutsideBegins, outside_work};
use temper_host::program::{self, ProgramSeam};
use temper_host::start::StartSaid;
use temper_io::listen::Ready;
use temper_ir::kinds::integration::Integration;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::limits::{Caps, Count};
use temper_ir::values::Name;
use temper_ir::views::View;
use temper_kernel::commit::index::{INDEX_ACTOR, StoredAt};
use temper_kernel::keys::VaultKey;
use temper_kernel::module_call::{ModuleEnded, RunStopped};
use temper_kernel::platform::CLUSTER_LOG;
use temper_kernel::scope::{AppScope, InputError, RunningScope, ScopeHandle, ScopedMap, mint_running};
use temper_kernel::seal::KeyBytes;
use temper_kernel::start::{OperatorConfig, StartReport};
use temper_wasm::{AppModules, ModuleHost};

use crate::vault::NodeVault;
use crate::{ModuleRun, ModulesOfApp, scenario_name};

/// What a node's work has asked and been answered, and the clocks it reads, in one place the run also reaches.
struct Desk {
    next_ticket: u64,
    asked: Vec<Ask>,
    /// What this node's work has said to keep loaded or not, in order, by the name the runtime holds each actor under.
    kept: Vec<(String, bool)>,
    answers: BTreeMap<u64, Option<Vec<u8>>>,
    /// The run's clock, which a wait reads.
    elapsed_ms: u64,
    /// Its node's monotonic clock, as `temper_host::mono_ms` reads it on a node.
    mono_ms: u64,
    /// Its node's wall clock, skew and all, as that node's transactions read `now`.
    wall_ms: u64,
    /// Which module calls this node has run, since it was last asked.
    runs: Vec<ModuleRun>,
    /// Which module calls this node has begun, each as it began, whether or not it ended.
    began: Vec<ModuleRun>,
    /// The listings of the store this node's work has asked for and the run has not answered yet, by ticket:
    /// `(ticket, index, under)`.
    to_list: Vec<(u64, String, String)>,
    /// What each listing found, by ticket, until the work reads it.
    listed: BTreeMap<u64, Option<Vec<(String, StoredAt)>>>,
    /// What this node's work has said for whoever runs the node, in order, since it was last asked.
    said: Vec<String>,
}

/// An ask waiting to become its step.
pub(crate) struct Ask {
    pub(crate) ticket: u64,
    pub(crate) actor: String,
    pub(crate) body: Vec<u8>,
}

/// One node's I/O as the run gives it: its asks become steps, its waits read the run's clock, its network is the run's
/// outside world, and nothing holds a thread.
#[derive(Clone)]
struct DeskIo {
    node: u64,
    desk: Arc<Mutex<Desk>>,
    world: crate::outside::Outside,
    vault: Option<NodeVault>,
}

impl DeskIo {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl NodeIo for DeskIo {
    fn now_ms(&self) -> u64 {
        self.desk().wall_ms
    }

    fn mono_ms(&self) -> u64 {
        self.desk().mono_ms
    }

    fn sleep(&self, ms: u64) -> Going<()> {
        let (io, mut until) = (self.clone(), None);
        Box::pin(std::future::poll_fn(move |_| {
            let elapsed_ms = io.desk().elapsed_ms;
            let until = *until.get_or_insert(elapsed_ms.saturating_add(ms));
            if elapsed_ms >= until {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }))
    }

    /// The work asks by the name the runtime holds an actor under, and a scenario hears of its asks by its own.
    fn ask(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded> {
        let (io, actor, mut ticket) = (self.clone(), scenario_name(actor), None);
        let mut body = Some(body);
        Box::pin(std::future::poll_fn(move |_| {
            let mut desk = io.desk();
            let ticket = *ticket.get_or_insert_with(|| {
                let ticket = desk.next_ticket;
                desk.next_ticket = ticket.saturating_add(1);
                desk.asked.push(Ask {
                    ticket,
                    actor: actor.clone(),
                    body: body.take().unwrap_or_default(),
                });
                ticket
            });
            match desk.answers.remove(&ticket) {
                Some(Some(reply)) => Poll::Ready(AskEnded::Replied(reply)),
                Some(None) => Poll::Ready(AskEnded::MayHaveRun),
                None => Poll::Pending,
            }
        }))
    }

    /// Nothing here holds a thread, so work goes on where it is, under the seed's schedule.
    fn beside<T: Send + 'static>(&self, work: Going<T>) -> Going<T> {
        work
    }

    /// What a node tells its telemetry, kept for the run to read as the one line serve's log writer shows of it.
    fn tell(&self, view: &View<'_>) {
        self.desk().said.push(view.to_string());
    }
}

impl OutsideIo for DeskIo {
    /// As `temper-serve`'s calls `Node::keep_loaded`, which sends its engine `Input::Pin` or `Input::Unpin`: the run takes
    /// each as the harness's step that gives the node's engine that input.
    fn keep_loaded(&self, actor: &str, keep: bool) {
        self.desk().kept.push((actor.to_owned(), keep));
    }

    fn running(&self, actor: &str) -> Result<RunningScope, InputError> {
        mint_running(actor)
    }

    /// Over the run's outside world, as serve's goes over its sockets: its steps go on as the run moves.
    fn send(&self, bundle: (&[Integration], &[ModuleContract]), refused: &[&str], call: EgressCall) -> Going<Outcome> {
        let egress = Egress::new(Client::over(Box::new(self.world.of_a_node(self.node))), bundle, refused);
        Box::pin(async move { call.through(&egress).await })
    }

    /// This life's own vault reads the value off the run's store over the run's outside world, as serve's does over its
    /// sockets. A node of a run that keeps no vault, as one started with no `--vault-store`, holds no value.
    fn read_key(&self, key: &VaultKey, version: u64, call: EgressCall) -> Going<Option<EgressCall>> {
        let (vault, key) = (self.vault.clone(), key.clone());
        Box::pin(async move {
            match vault {
                Some(vault) => vault.0.key(&key, version, call).await,
                None => Some(call),
            }
        })
    }

    /// As serve's node lists its store: the run answers it from its bucket as this node sees it, after the turn that
    /// asked ([`NodesWork::listings_asked`]).
    fn files_for_the_index(&self, prefix: &str) -> Going<Option<Vec<(String, StoredAt)>>> {
        let index = format!("{prefix}{INDEX_ACTOR}");
        self.files_for_named_index(prefix, &index, prefix)
    }

    fn files_for_named_index(
        &self,
        _app_prefix: &str,
        index: &str,
        under: &str,
    ) -> Going<Option<Vec<(String, StoredAt)>>> {
        let (io, index, under, mut ticket) = (self.clone(), index.to_owned(), under.to_owned(), None);
        Box::pin(std::future::poll_fn(move |_| {
            let mut desk = io.desk();
            let ticket = *ticket.get_or_insert_with(|| {
                let ticket = desk.next_ticket;
                desk.next_ticket = ticket.saturating_add(1);
                desk.to_list.push((ticket, index.clone(), under.clone()));
                ticket
            });
            desk.listed.remove(&ticket).map_or(Poll::Pending, Poll::Ready)
        }))
    }

    fn began_a_run(&self, actor: &str, module: &Name) {
        self.desk().began.push(ModuleRun {
            node: self.node,
            actor: scenario_name(actor),
            module: module.clone(),
            ran: true,
        });
    }

    fn heard_a_run(&self, actor: &str, module: &Name, ended: &Result<(ModuleEnded, Count), RunStopped>) {
        self.desk().runs.push(ModuleRun {
            node: self.node,
            actor: scenario_name(actor),
            module: module.clone(),
            ran: !matches!(ended, Ok((ModuleEnded::Refused(_), _))),
        });
    }
}

/// One node's work, for as long as that node stays up: the desk its I/O shares, the work itself, and the ticking its
/// module calls' deadlines stop by.
struct OnNode {
    /// The node's count of processes when its work began, which tells this life's work from an earlier one's.
    boots: u64,
    desk: Arc<Mutex<Desk>>,
    work: OutsideWork<OnANode<DeskIo>>,
    ticking: Going<()>,
}

impl OnNode {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a run's nodes hold of the outside: the world they reach, and each app with outside work, by its key prefix, with
/// the destinations it declares.
pub(crate) struct Reach<'a> {
    pub(crate) world: &'a crate::outside::Outside,
    pub(crate) apps: &'a [crate::OutsideApp],
    /// What admission compiled of each app's modules, which each life of a node loads with an engine of its own.
    pub(crate) modules: &'a [ModulesOfApp],
    /// The names this cluster's API answers under, as the node's operator gave them, which its destinations refuse.
    pub(crate) api_names: &'a [String],
    /// The profile of limits the run's nodes run under (`Scenario::caps`).
    pub(crate) caps: Caps,
    /// What this node's life finds in the run's store as it runs, and that store: the node's program finds such an app's
    /// work by these (`temper_host::node_task::OutsideWork`).
    pub(crate) finding: Option<(FoundIn, FoundBundles)>,
    /// IR bundle cache and store for per-record index discovery even before module loading (`finding`) is enabled.
    pub(crate) bundles: Option<(FoundBundles, temper_host::BundleStore)>,
    /// The vault this life of the node keeps, if the run tells its nodes of one (`Options::vault`), which a call that
    /// asks for a key reads.
    pub(crate) vault: Option<NodeVault>,
    /// The root key its node is configured with, and the number this life's program drew as it began, which serve's
    /// outside work draws its jitter under, with its node (`Jitter::of_a_life`).
    pub(crate) life: (KeyBytes, u64),
    /// What this life of the node follows of its apps' grants, the one its egress asks under, which its own asks are
    /// decided under too (`temper_host::intercept::before_its_own_ask`).
    pub(crate) grants: NodeGrants,
}

/// Every node's outside work in a run.
#[derive(Default)]
pub(crate) struct NodesWork {
    on: BTreeMap<u64, OnNode>,
    /// Which node's ticket each ask's call answers.
    calls: BTreeMap<u64, (u64, u64)>,
    /// Which module calls have run on any node, in order, a node that is gone's among them.
    runs: Vec<ModuleRun>,
    /// Which module calls any node began, in order, a node that is gone's among them.
    began: Vec<ModuleRun>,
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
            let mut desk = on.desk();
            self.runs.append(&mut desk.runs);
            self.began.append(&mut desk.began);
        }
        self.on.remove(&node);
        self.calls.retain(|_, (on, _)| *on != node);
    }

    /// Which module calls have run on any node, in order.
    pub(crate) fn runs(&self) -> Vec<ModuleRun> {
        let still_up = self.on.values().flat_map(|on| on.desk().runs.clone());
        self.runs.iter().cloned().chain(still_up).collect()
    }

    /// Which module calls any node began, in order, those that never ended among them.
    pub(crate) fn began(&self) -> Vec<ModuleRun> {
        let still_up = self.on.values().flat_map(|on| on.desk().began.clone());
        self.began.iter().cloned().chain(still_up).collect()
    }

    /// Which boot of its node this node's work began in, if it has begun.
    pub(crate) fn life(&self, node: u64) -> Option<u64> {
        self.on.get(&node).map(|on| on.boots)
    }

    /// Whether this node's work has begun in this life of it, its count of processes.
    pub(crate) fn has_begun(&self, node: u64, boots: u64) -> bool {
        self.on.get(&node).is_some_and(|on| on.boots == boots)
    }

    /// This node's outside work begins, as serve's begins once its program runs it off its handlers: each app's modules
    /// loaded by an engine of this life's own, the work over this run's I/O, and its deadline clock ticking.
    pub(crate) fn begin(&mut self, (node, boots): (u64, u64), reach: &Reach<'_>) {
        // An earlier life's work went with its process.
        self.node_down(node);
        let desk = Arc::new(Mutex::new(Desk {
            next_ticket: 0,
            asked: vec![],
            kept: vec![],
            answers: BTreeMap::new(),
            elapsed_ms: 0,
            mono_ms: 0,
            wall_ms: 0,
            runs: vec![],
            began: vec![],
            to_list: vec![],
            listed: BTreeMap::new(),
            said: vec![],
        }));
        let io = DeskIo {
            node,
            desk: Arc::clone(&desk),
            world: reach.world.clone(),
            vault: reach.vault.clone(),
        };
        // A node with no engine has none to tick or load by, as serve with none does not start.
        let Ok(host) = ModuleHost::new() else {
            return;
        };
        let mut loaded: ScopedMap<AppModules> = ScopedMap::new();
        for of_app in reach.modules {
            if let (Ok(RunningScope::Actor(actor)), Ok(modules)) = (
                mint_running(&of_app.of),
                AppModules::load(&host, &of_app.app, &of_app.artefacts),
            ) {
                loaded.insert(&actor.app(), modules);
            }
        }
        let apps = reach
            .apps
            .iter()
            .filter_map(|(prefix, integrations, bundle)| {
                let app = app_of_prefix(prefix)?;
                let modules = loaded.remove(&app).unwrap_or_default();
                Some(AppHeld {
                    prefix: prefix.clone(),
                    app,
                    bundle: bundle.clone(),
                    integrations: integrations.clone(),
                    modules,
                })
            })
            .collect();
        let (root, life) = reach.life;
        let begins = OutsideBegins {
            apps,
            finding: reach.finding.clone().map(|(found_in, found)| (found, found_in)),
            bundles: reach.bundles.clone(),
            clock: host.deadline_clock(),
            jitter: temper_host::Jitter::of_a_life(&root, node, life),
            held: outside::Held {
                api_names: reach.api_names.to_vec(),
                grants: reach.grants.clone(),
                caps: reach.caps,
            },
        };
        let (work, ticking) = outside_work(&io, begins);
        self.on.insert(
            node,
            OnNode {
                boots,
                desk,
                work,
                ticking,
            },
        );
    }

    /// This node holds this actor, by the name the runtime holds it under, under this epoch, as its start here ended
    /// well.
    pub(crate) fn took_up(&mut self, node: u64, actor: &str, epoch: u64) {
        if let Some(on) = self.on.get_mut(&node) {
            on.work.took_up(actor, epoch);
        }
    }

    /// This node holds this actor, by the name the runtime holds it under, under this epoch, and a commit of it is
    /// confirmed.
    pub(crate) fn heard(&mut self, node: u64, actor: &str, epoch: u64) {
        if let Some(on) = self.on.get_mut(&node) {
            on.work.heard(actor, epoch);
        }
    }

    /// This node's turn, at this time and at these readings of its node's monotonic and wall clocks. Comes back with
    /// what it asked.
    pub(crate) fn turn(&mut self, node: u64, (elapsed_ms, mono_ms, wall_ms): (u64, u64, u64)) -> Vec<Ask> {
        let Some(on) = self.on.get_mut(&node) else {
            return vec![];
        };
        {
            let mut desk = on.desk();
            desk.elapsed_ms = elapsed_ms;
            desk.mono_ms = mono_ms;
            desk.wall_ms = wall_ms;
        }
        let mut turn = Context::from_waker(Waker::noop());
        let _ticks_on = on.ticking.as_mut().poll(&mut turn).is_ready();
        on.work.turn(&mut turn);
        std::mem::take(&mut on.desk().asked)
    }

    /// The apps this node serves now, by key prefix, as its board says: each has its index's passes in this node's work
    /// from now on, as serve's work hears of them each turn.
    pub(crate) fn serves(&mut self, node: u64, prefixes: impl IntoIterator<Item = String>) {
        if let Some(on) = self.on.get_mut(&node) {
            on.work.serves(prefixes);
        }
    }

    /// What this node's board says now of each app's pointer, before a commit of this node is heard.
    pub(crate) fn pointed(&mut self, node: u64, board: &[temper_kernel::Row]) {
        if let Some(on) = self.on.get_mut(&node) {
            on.work.pointed(board);
        }
    }

    /// The listings of the store this node's work has asked for since it was last asked, by ticket:
    /// `(ticket, index, under)`.
    pub(crate) fn listings_asked(&mut self, node: u64) -> Vec<(u64, String, String)> {
        self.on
            .get_mut(&node)
            .map_or_else(Vec::new, |on| std::mem::take(&mut on.desk().to_list))
    }

    /// What a listing this node's work asked for found.
    pub(crate) fn listed(&mut self, node: u64, ticket: u64, found: Option<Vec<(String, StoredAt)>>) {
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

    /// What this node's work has said for whoever runs it since it was last asked, in order.
    pub(crate) fn said(&mut self, node: u64) -> Vec<String> {
        self.on
            .get_mut(&node)
            .map_or_else(Vec::new, |on| std::mem::take(&mut on.desk().said))
    }

    /// This ask has become this call.
    pub(crate) fn asked(&mut self, call: u64, node: u64, ticket: u64) {
        self.calls.insert(call, (node, ticket));
    }

    /// How a call ended, if it was an ask: its reply, or none.
    pub(crate) fn answered(&mut self, call: u64, reply: Option<&[u8]>) {
        let Some((node, ticket)) = self.calls.remove(&call) else {
            return;
        };
        if let Some(on) = self.on.get_mut(&node) {
            on.desk().answers.insert(ticket, reply.map(<[u8]>::to_vec));
        }
    }
}

/// The app whose key prefix this is, as the node's one egress adapter reads the name of its control actor.
fn app_of_prefix(prefix: &str) -> Option<ScopeHandle<AppScope>> {
    let control = format!("{prefix}{}", temper_kernel::control::CONTROL_ACTOR);
    match mint_running(&control) {
        Ok(RunningScope::Actor(actor)) => Some(actor.app()),
        _ => None,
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
