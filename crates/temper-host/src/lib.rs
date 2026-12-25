//! Runs an [`ActorMachine`] as an actor of the pinned runtime, mapping [`Txn`] onto its handler
//! context. The runtime gives one handler at a time, the transaction, the fence and the timers.
#![forbid(unsafe_code)]

pub mod intercept;
pub mod node;
pub mod scope;

use core::future::Future;
use core::pin::Pin;
use core::sync::atomic::{AtomicU64, Ordering};
use core::task::{Context, Poll, Waker};
use std::sync::Arc;

use temper_egress::vault::Draws;
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::limits::{Caps, GRANTS_ASK_AGAIN, OVERDUE_FROM, OVERDUE_RATE_SPAN, POLICY_WORK};
use temper_ir::views::{SpanId, TraceId, View};
use temper_kernel::policy::AuthorizerFactory;
use temper_kernel::seal::{KeyBytes, Nonce};
use temper_kernel::{ActorMachine, DueTimer, InFiles, MachineError, NodeRow, OnNode, Row, Txn};
use temperd_execution::FirePace;
use temperd_execution::actor::NodeBoard;
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_ownership::Now;

use temper_kernel::grants::AdoptedGrants;
use temper_kernel::overdue::{OverduePace, StatedOverdue};
use temper_kernel::scope::{ActorId, AppId, AppScope, InputError, RunningScope, ScopeHandle};
use temper_kernel::served::{FindsTables, HeldBundle, LoadedBundle, NodeBundles, share_bundle, table_of_stored};
use temper_kernel::start::{BundleUnreadable, StartFailure, StartRead, StoreSaid, said_at_start};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;
use temperd_execution::FailureKind;

use crate::modules::{CachedAuthorizer, FoundBundles, cached_authorizer};
use crate::pointers::{board_key, told_key};
use crate::scope::{name_in_app, name_under, running_scope};

/// What a node is told of each confirmed commit's moves, kept apart so the list below stays as it was.
pub mod told;

pub mod grants;
pub mod modules;
pub mod node_io;
pub mod node_task;
pub mod outside;
pub mod pointers;
pub mod program;
pub mod start;
pub mod status;

/// What the kernel hears of what the runtime says a failure of a store came to.
/// A database at its cap can't be written, as a disk that refused can't, and neither says anything of what the actor
/// holds.
pub const fn store_said(kind: Option<FailureKind>) -> StoreSaid {
    match kind {
        Some(FailureKind::FileUnreadable) => StoreSaid::FileUnreadable,
        Some(FailureKind::DiskRefused | FailureKind::AtItsCap) => StoreSaid::DiskRefused,
        Some(FailureKind::Other) | None => StoreSaid::Other,
    }
}

/// What a start that could not go on says as its error: the word for what its store said, if that says anything, and
/// otherwise why it stopped.
fn start_error(why: MachineError, store: StoreSaid) -> String {
    match store {
        StoreSaid::Other => why.0,
        StoreSaid::FileUnreadable | StoreSaid::DiskRefused => StartFailure::of_store(store).word().to_owned(),
    }
}

/// A machine as the runtime sees it, made by what `M` says.
pub struct Hosted<M: temper_kernel::MakesMachine>(M::Machine);

/// Where a node finds a bundle it was not started with: a store only admission writes to (C-15). It holds where that is,
/// and how the node's program reads it, and nothing it read.
#[derive(Clone)]
pub struct BundleStore {
    /// Where its program keeps it.
    pub at: String,
    /// The bytes of this bundle of this app there, as the IR's one encoder wrote them, if a verdict lets this node load it.
    pub read: fn(at: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>>,
}

/// It prints without its function, whose address differs on every run.
impl core::fmt::Debug for BundleStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BundleStore")
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

/// How a node's program follows the grants of the apps it serves (S-POLICY-04): where this life keeps what it has adopted
/// of each, which it fills by asking that app's control actor, and which each machine of the app is handed as a value
/// before each run (decision 157 (13)); and the starts that wait for any to be adopted. Each is reached by an app's handle.
pub trait FollowsGrants: core::fmt::Debug + Send + Sync {
    /// What this life holds by now of this app's grants, if it follows them: `Some(None)` until it has adopted any. When
    /// a run of this app's actor `wants` them, as one that is to decide does, and none is adopted or what is adopted was
    /// asked past its window, the life asks for them at its program's next turn.
    fn of_app(&self, app: &ScopeHandle<AppScope>, wants: bool) -> Option<Option<AdoptedGrants>>;
    /// Whether this life sent the ask of the answer of this app's grants it adopted within S-POLICY-04's window, by this
    /// reading of its node's monotonic clock (decision 178, DST-FINDINGS 209; counted from the ask, decision 210): a wall
    /// clock can step back, and the window with it.
    fn in_window(&self, app: &ScopeHandle<AppScope>, mono_ms: u64) -> bool;
    /// Wake this start, of the actor the runtime holds under `start`, once this life adopts any of this app's grants
    /// (S-CLUSTER-03). Each start is kept by its actor, with the waker of its latest look.
    fn wake_when_adopted(&self, app: &ScopeHandle<AppScope>, start: &str, waker: &Waker);
    /// The start of the actor under `start` ended before any was adopted, so it alone is kept no more.
    fn stop_waking(&self, app: &ScopeHandle<AppScope>, start: &str);
}

/// Sink for typed spans emitted directly from a handler (such as `control.run`).
pub type ViewSink = Arc<dyn Fn(&View<'_>) + Send + Sync>;

/// What a node's program starts its actors' code with: the bundles it holds, and where it finds others.
pub struct Given {
    bundles: NodeBundles,
    store: Option<BundleStore>,
    grants: Option<Box<dyn FollowsGrants>>,
    found: Option<FoundBundles>,
    /// The profile of limits the node runs under: production's, unless the simulator hands it its small-cap profile.
    caps: Caps,
    /// Optional telemetry sink for typed spans emitted directly from a handler (such as `control.run`).
    tell: Option<ViewSink>,
    /// Per-node-life sequence counter giving each `control.run` span a distinct span id even within one millisecond.
    control_runs: AtomicU64,
}

impl core::fmt::Debug for Given {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Given")
            .field("bundles", &self.bundles)
            .field("store", &self.store)
            .field("grants", &self.grants)
            .field("found", &self.found)
            .field("caps", &self.caps)
            .finish_non_exhaustive()
    }
}

impl Default for Given {
    fn default() -> Self {
        Self::from(NodeBundles::default())
    }
}

impl From<NodeBundles> for Given {
    fn from(bundles: NodeBundles) -> Self {
        Self {
            bundles,
            store: None,
            grants: None,
            found: Some(FoundBundles::default()),
            caps: Caps::Production,
            tell: None,
            control_runs: AtomicU64::new(0),
        }
    }
}

impl Given {
    /// These, under this profile of limits (`FindsTables::caps`).
    #[must_use]
    pub fn under_caps(mut self, caps: Caps) -> Self {
        self.caps = caps;
        self
    }

    /// What this node fires this app's overdue timers at.
    fn overdue_of(&self, app: &ScopeHandle<AppScope>) -> StatedOverdue {
        self.bundles.overdue_of(app)
    }

    /// From here on a bundle this node was not started with is found in this store.
    #[must_use]
    pub fn finding_others_in(mut self, store: BundleStore) -> Self {
        self.store = Some(store);
        self
    }

    /// From here on what a machine of an app this node follows the grants of decides under is what this holds of them.
    #[must_use]
    pub fn following_grants_by(mut self, grants: Box<dyn FollowsGrants>) -> Self {
        self.grants = Some(grants);
        self
    }

    /// From here on each bundle a machine of an app finds in that store is kept here, for this life's outside work to
    /// start that app's work by (DST findings 184).
    #[must_use]
    pub fn keeping_what_it_finds_in(mut self, found: FoundBundles) -> Self {
        self.found = Some(found);
        self
    }

    /// From here on handler-level spans (such as `control.run`) are handed to this sink.
    #[must_use]
    pub fn telling_to(mut self, tell: ViewSink) -> Self {
        self.tell = Some(tell);
        self
    }
}

/// The shared loaded bundle in this store for `(app, bundle)`, cached once per node life when `found` is present.
fn loaded_in(
    store: Option<&BundleStore>,
    found: Option<&FoundBundles>,
    app: &ScopeHandle<AppScope>,
    bundle: &str,
) -> Option<Result<LoadedBundle, BundleUnreadable>> {
    let store = store?;
    if let Some(found) = found {
        return found.table_or_load(app, bundle, store);
    }
    let stored = (store.read)(&store.at, app, bundle)?;
    Some(table_of_stored(&stored).map(|table| share_bundle(table, None)))
}

/// Makes authorizers for one node life, reusing one compiled [`CachedAuthorizer`] per `(app, bundle)` when `FoundBundles` is present.
pub struct CachedAuthorizers<'a>(pub &'a Given);

impl AuthorizerFactory for CachedAuthorizers<'_> {
    type Authorizer = CachedAuthorizer;

    fn authorizer_for(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> CachedAuthorizer {
        cached_authorizer(
            serving_in,
            CedarAuthorizer::serving(app, POLICY_WORK.value(), serving_in),
        )
    }

    fn authorizer_for_bundle(&self, bundle: &str, app: &App, serving_in: &ScopeHandle<AppScope>) -> CachedAuthorizer {
        match &self.0.found {
            Some(found) if !bundle.is_empty() => found.authorizer_for(serving_in, bundle, app),
            _ => self.authorizer_for(app, serving_in),
        }
    }
}

/// What a node's program started its actors' code with, at one reading of its node's monotonic clock, which the window
/// of its apps' grants counts on (DST-FINDINGS 209): a machine's run reads the clock as its transaction begins, and a
/// request handler that runs no machine has its node hand its reading in.
pub(crate) struct AtItsTime<'a>(pub(crate) &'a Given, pub(crate) u64);

impl FindsTables for AtItsTime<'_> {
    fn held(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        self.0.bundles.of_app(app)
    }

    fn follows(&self, app: &ScopeHandle<AppScope>) -> bool {
        self.0.store.is_some() || self.0.bundles.holds_others(app)
    }

    fn table_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<TransitionTable, BundleUnreadable>> {
        let held = self.0.bundles.table_held(app, bundle);
        held.or_else(|| {
            loaded_in(self.0.store.as_ref(), self.0.found.as_ref(), app, bundle)
                .map(|res| res.map(|loaded| loaded.table().clone()))
        })
    }

    fn loaded_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<LoadedBundle, BundleUnreadable>> {
        if let Some(held) = self.0.bundles.loaded_held(app, bundle) {
            return Some(held);
        }
        loaded_in(self.0.store.as_ref(), self.0.found.as_ref(), app, bundle)
    }

    fn grants_of(&self, app: &ScopeHandle<AppScope>, wants: bool) -> Option<Option<AdoptedGrants>> {
        self.0.grants.as_ref()?.of_app(app, wants)
    }

    fn grants_in_their_window(&self, app: &ScopeHandle<AppScope>) -> bool {
        let grants = self.0.grants.as_ref();
        grants.is_none_or(|grants| grants.in_window(app, self.1))
    }

    fn caps(&self) -> Caps {
        self.0.caps
    }
}

/// This node's monotonic clock, in milliseconds: what S-POLICY-04's windows count on, of its apps' grants and of what
/// it heard of a tenant's platform log, since a wall clock can step back (DST-FINDINGS 207, 209; decision 200).
#[must_use]
pub fn mono_ms() -> u64 {
    Now::sample().mono_ms
}

/// One handler's transaction, for one move. It holds the scope handle minted for that move, from the name
/// the runtime holds the actor under and from nothing the move carries (S-TENANT-01, the model's
/// `mint_scope_handle`). The runtime's context is that actor's one database, so nothing reads or writes but
/// inside what the handle names, and an activation stops at a name the request handler refused unless its machine says it
/// runs in no scope, so a name no handle wrote reaches nothing.
struct HandlerTxn<'a> {
    ctx: &'a mut Ctx,
    scope: Result<RunningScope, InputError>,
    /// Both of the node's clocks as this transaction began: its wall clock is the move's time, and the window of its
    /// app's grants is read on its monotonic one.
    now: Now,
}

/// The nonce a node's shell seals one request's answer under: a digest of the root key's seed, this node, this life of
/// it (a number its shell drew as it booted) and how many nonces this life made before this one. Every node of a
/// cluster seals under the same root key, so a nonce that left out which node made it would repeat on two nodes whose
/// lives drew one number, and one keyed on a boot's wall clock would repeat on a life that began at an earlier life's
/// millisecond (DST-FINDINGS 233). temper-serve's shell takes each of its nonces from here, and so does the simulator's
/// front.
#[must_use]
pub fn request_nonce(seed: &KeyBytes, node: u64, boot: u64, count: u64) -> Nonce {
    let mut framed = [b"nonce".as_slice(), seed.as_slice()].concat();
    for part in [node, boot, count] {
        framed.extend_from_slice(&part.to_be_bytes());
    }
    let digest = temper_ir::hash::sha256(&framed).0;
    Nonce(digest.first_chunk().copied().unwrap_or_default())
}

/// The trace a request that came with no traceparent starts at the node's edge (S-OBSERVE-04), and the id of its span
/// there: a digest of the root key's file, this node, this life and how many came before, as its nonce is
/// ([`request_nonce`]), under a word of its own, so no two requests share one and neither says anything of the other.
#[must_use]
pub fn request_trace(seed: &KeyBytes, node: u64, boot: u64, count: u64) -> (TraceId, SpanId) {
    let mut framed = [b"trace".as_slice(), seed.as_slice()].concat();
    for part in [node, boot, count] {
        framed.extend_from_slice(&part.to_be_bytes());
    }
    (TraceId::drawn(&framed), SpanId::drawn(&framed))
}

/// The randomness a node's shell gives its vault, which draws its keys and nonces from it: a digest of the root key's
/// seed, this node, this life of it (a number its shell drew as it booted) and how many draws came before, so only who
/// holds the root can work it out, and no two lives draw alike, even one that began at an earlier life's millisecond on
/// a clock put back (DST-FINDINGS 233). temper-serve's shell gives its vault one for each life, and so does the
/// simulator.
pub struct VaultDraws(KeyBytes, u64, u64, AtomicU64);

impl VaultDraws {
    /// The draws under this root key's seed, of this node, in this life of it, none drawn yet.
    pub const fn new(seed: KeyBytes, node: u64, boot: u64) -> Self {
        Self(seed, node, boot, AtomicU64::new(0))
    }
}

impl Draws for VaultDraws {
    fn draw(&self) -> u64 {
        let count = self.3.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        let parts = [self.1, self.2, count].map(u64::to_be_bytes).concat();
        let framed = [b"vault".as_slice(), self.0.as_slice(), parts.as_slice()].concat();
        u64::from_be_bytes(sha256(&framed).0.first_chunk().copied().unwrap_or_default())
    }
}

/// What a node's outside work draws each backoff's jitter from (C-02): a digest of a seed and how many draws came
/// before. The first seed is a digest of the root key's seed, this node and this life of it (a number its shell drew as
/// it booted), so two nodes of one root never back off alike, and a copy draws its own seed from what it is copied
/// from, so only who holds the root can work one out. temper-serve's outside work draws from one for each app's seam
/// and each copy of a seam, and so does the simulator's.
pub struct Jitter(KeyBytes, AtomicU64);

impl Jitter {
    /// What this life's draws on this node begin from, under the root key's seed.
    pub fn of_a_life(root: &KeyBytes, node: u64, life: u64) -> KeyBytes {
        sha256(&[root.as_slice(), &node.to_be_bytes(), &life.to_be_bytes()].concat()).0
    }
    /// The draws from this seed, none drawn yet.
    pub const fn from_seed(seed: KeyBytes) -> Self {
        Self(seed, AtomicU64::new(0))
    }
    /// The next draw, whole.
    pub fn drawn(&self) -> KeyBytes {
        let count = self.1.fetch_add(1, Ordering::Relaxed).to_be_bytes();
        sha256(&[self.0.as_slice(), count.as_slice()].concat()).0
    }
    /// The next draw, as a number.
    pub fn random(&self) -> u64 {
        u64::from_be_bytes(self.drawn().first_chunk().copied().unwrap_or_default())
    }
}

impl Clone for Jitter {
    /// A copy draws from a seed of its own: the next draw of this one.
    fn clone(&self) -> Self {
        Self::from_seed(self.drawn())
    }
}

impl<'a> HandlerTxn<'a> {
    fn new(ctx: &'a mut Ctx) -> Self {
        let now = Now::sample();
        let scope = running_scope(ctx);
        Self { ctx, scope, now }
    }
}

impl Txn for HandlerTxn<'_> {
    fn now(&self) -> u64 {
        self.now.wall_ms
    }
    fn epoch(&self) -> u64 {
        self.ctx.epoch()
    }
    fn store_said(&self) -> StoreSaid {
        store_said(self.ctx.store_failure())
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        self.ctx.get(key).map_err(MachineError)
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.ctx.put(key, value).map_err(MachineError)
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.ctx.delete(key).map_err(MachineError)
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        self.ctx
            .list_page(prefix, start, most)
            .map(|page| page.rows)
            .map_err(MachineError)
    }
    /// A name a machine writes is bare, and the handle says what it sits under. What the runtime says of a send that
    /// was not written goes back to the machine, so the run fails as it would for a row (decision 164 (v)).
    fn send(&mut self, to: &str, id: u64, body: Vec<u8>) -> Result<(), MachineError> {
        if let Ok(scope) = &self.scope {
            self.ctx.send(name_under(scope, to), id, body).map_err(MachineError)?;
        }
        Ok(())
    }
    /// Another app's actor is named under this machine's own tenant, so a message never leaves it.
    fn send_to_app(&mut self, app: AppId, to: &ActorId, id: u64, body: Vec<u8>) -> Result<(), MachineError> {
        self.ctx
            .send(name_in_app(&self.scope, app, to)?, id, body)
            .map_err(MachineError)
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError> {
        self.ctx
            .set_timer(name, deadline_ms, payload, retries)
            .map_err(MachineError)
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.ctx.cancel_timer(name).map_err(MachineError)
    }
    /// What the runtime told this actor's slot of the files its holder stored on the bucket.
    fn in_files(&self) -> Result<InFiles, MachineError> {
        let told = self.ctx.in_files().map_err(MachineError)?;
        Ok(InFiles {
            last: told.last,
            stored: told.stored,
        })
    }
}

/// What a start hook waits on: its machine knows what it serves under, or the node wakes it once what it waits for is
/// there. A future of its own, so that what its wait calls is plain to the compiler: one machine's `can_serve` and the
/// node's board.
struct UntilItCanServe<'w, 'c, M: ActorMachine> {
    machine: &'w mut M,
    txn: &'w mut HandlerTxn<'c>,
}

impl<M: ActorMachine> Future for UntilItCanServe<'_, '_, M> {
    type Output = ();

    /// It asks to be woken before it looks, as the node's turns take rows off on their own thread: a row taken off
    /// between its look and its ask would wake no one (DST findings 296). A wake for nothing only looks again.
    fn poll(self: Pin<&mut Self>, waiting: &mut Context<'_>) -> Poll<()> {
        let this = self.get_mut();
        board_of(this.txn).wake_me(waiting.waker());
        if this.machine.can_serve(this.txn) {
            return Poll::Ready(());
        }
        Poll::Pending
    }
}

/// What a start hook waits on next, once it follows the pointer: its machine has what it decides under of its app's
/// grants, which whatever adopts them wakes it for (S-POLICY-04, S-CLUSTER-03), so a request handed on to this holder from
/// another node's request handler waits for them as one that came in here does. The row that names it to its node stands only while
/// it waits: it takes it off once it goes on, and when it is dropped, as at the runtime's limit on a hook or when the
/// actor is fenced or let go, so no row outlives its start; and a start dropped takes itself, and only itself, out of
/// its app's place. Its waker is kept here, in the host, where its node keeps the app's grants, by the runtime's name for
/// its actor: the machine only says, by what `given` holds at each look, whether it waits.
///
/// A caller's request waits the same way when its run would find the grants its node holds asked for more than their
/// window ago (DST-FINDINGS 248): a holder no request handler had asked for that long refused what another node handed on to it,
/// though its node's program could have asked again first. It waits one window at most, each look at its node's clock
/// then, and is decided after as it would have been: refused before its key if they were not heard again in time. An
/// ask's end wakes it whatever it came to, so the window is looked at again without a timer of its own.
struct UntilItHearsItsGrants<'w, 'c, M: ActorMachine> {
    machine: &'w mut M,
    given: &'w AtItsTime<'w>,
    txn: &'w mut HandlerTxn<'c>,
    waited: bool,
    look: Look<'w>,
}

/// What an [`UntilItHearsItsGrants`] waits for: a start, for any grants at all; a caller's request, for grants asked
/// within their window, until its node's monotonic clock reads `until_ms`.
#[derive(Clone, Copy)]
enum Look<'w> {
    Start,
    Request { request: &'w [u8], until_ms: u64 },
}

impl<M: ActorMachine> UntilItHearsItsGrants<'_, '_, M> {
    /// Whether it goes on now.
    fn goes_on(&mut self) -> bool {
        match self.look {
            Look::Start => self.machine.hears_its_grants(self.given, self.txn),
            Look::Request { request, until_ms } => {
                let now = mono_ms();
                now >= until_ms
                    || !self
                        .machine
                        .waits_for_its_grants(request, &AtItsTime(self.given.0, now), self.txn)
            }
        }
    }

    fn takes_its_row_off(&self) {
        let Some(key) = self
            .txn
            .running()
            .and_then(|running| board_key(running, NodeRow::WaitsForGrants))
        else {
            return;
        };
        let board = board_of(self.txn);
        if board.get(&key).is_some() {
            board.remove(&key);
        }
    }

    /// Where this start's app's grants are kept here, if its node follows them: that app, and this start, by the
    /// runtime's name for its actor.
    fn place(&self) -> Option<(&dyn FollowsGrants, ScopeHandle<AppScope>, String)> {
        let Some(RunningScope::Actor(actor)) = self.txn.running() else {
            return None;
        };
        Some((self.given.0.grants.as_deref()?, actor.app(), actor.runtime_name()))
    }
}

impl<M: ActorMachine> Future for UntilItHearsItsGrants<'_, '_, M> {
    /// Whether it waited.
    type Output = bool;

    fn poll(self: Pin<&mut Self>, waiting: &mut Context<'_>) -> Poll<bool> {
        let this = self.get_mut();
        if !this.goes_on() {
            // It asks to be woken before it looks again, so an answer adopted in between still wakes it.
            if let Some((grants, app, start)) = this.place() {
                grants.wake_when_adopted(&app, &start, waiting.waker());
            }
            this.waited = true;
            if !this.goes_on() {
                return Poll::Pending;
            }
        }
        this.takes_its_row_off();
        Poll::Ready(this.waited)
    }
}

impl<M: ActorMachine> Drop for UntilItHearsItsGrants<'_, '_, M> {
    fn drop(&mut self) {
        if self.waited
            && let Some((grants, app, start)) = self.place()
        {
            grants.stop_waking(&app, &start);
        }
        self.takes_its_row_off();
    }
}

/// What this life of the node keeps, reached through a move's transaction.
fn board_of<'a>(txn: &'a HandlerTxn<'_>) -> &'a NodeBoard {
    txn.ctx.board()
}

/// A row of a node's board is named by its kind alone, and the key is written here from the handle minted for this move,
/// so what runs in a transaction reaches its own app's rows and no other's. A name in no scope has none.
impl OnNode for HandlerTxn<'_> {
    fn running(&self) -> Option<&RunningScope> {
        self.scope.as_ref().ok()
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        let key = board_key(self.running()?, row)?;
        board_of(self).get(&key)
    }
    fn tell_node(&mut self, row: NodeRow, value: &[u8]) {
        if let Some(key) = self.running().and_then(|running| told_key(running, row, value)) {
            board_of(self).put(&key, value);
        }
    }
}

/// Runs under what its node has adopted of its app's pointer, before this transaction decides anything.
fn following_the_pointer(
    machine: &mut impl ActorMachine,
    given: &AtItsTime<'_>,
    txn: &HandlerTxn<'_>,
) -> Result<(), MachineError> {
    let row = txn.on_node(NodeRow::Pointer);
    machine.follow_the_pointer(row.as_deref(), given, &CachedAuthorizers(given.0), txn.running())
}

/// The transaction a start runs in: it reads what a move's does, counts what it read, and writes nothing, which a start
/// hook's refuses anyway (S-CLUSTER-02, S-CLUSTER-06).
struct StartTxn<'a, 'b> {
    txn: &'a mut HandlerTxn<'b>,
    read: StartRead,
}

/// What a start that tries to write hears.
fn a_start_writes_nothing() -> MachineError {
    MachineError("a start writes nothing".to_owned())
}

impl Txn for StartTxn<'_, '_> {
    fn now(&self) -> u64 {
        self.txn.now()
    }
    fn epoch(&self) -> u64 {
        self.txn.epoch()
    }
    fn store_said(&self) -> StoreSaid {
        self.txn.store_said()
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        let row = self.txn.get(key)?;
        self.read.read_row(row.as_ref().map_or(0, Vec::len));
        Ok(row)
    }
    fn put(&mut self, _key: &[u8], _value: &[u8]) -> Result<(), MachineError> {
        Err(a_start_writes_nothing())
    }
    fn delete(&mut self, _key: &[u8]) -> Result<(), MachineError> {
        Err(a_start_writes_nothing())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let rows = self.txn.list(prefix, start, most)?;
        for (key, value) in &rows {
            self.read.read_row(key.len().saturating_add(value.len()));
        }
        Ok(rows)
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Err(a_start_writes_nothing())
    }
    fn send_to_app(&mut self, _app: AppId, _to: &ActorId, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Err(a_start_writes_nothing())
    }
    fn set_timer(&mut self, _name: &str, _deadline: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Err(a_start_writes_nothing())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Err(a_start_writes_nothing())
    }
    fn in_files(&self) -> Result<InFiles, MachineError> {
        self.txn.in_files()
    }
}

/// Tells a machine what its node holds of its app, before it decides anything. A start and a request handler each do this, so what
/// a request handler says of an actor is what that actor's own machine would.
pub(crate) fn told_what_it_serves(
    machine: &mut impl ActorMachine,
    given: &AtItsTime<'_>,
    running: &Result<RunningScope, InputError>,
) {
    if let Ok(RunningScope::Actor(actor)) = running {
        let app = actor.app();
        machine.serves(given, actor);
        machine.keeps_overdue_to(OverduePace::of(&app, given.0.overdue_of(&app)));
    }
}

impl<M: temper_kernel::MakesMachine> Actor for Hosted<M> {
    /// What this node's program started it with.
    type Given = Given;

    async fn activate(given: &Given, ctx: &mut Ctx) -> Result<Self, String> {
        let mut machine = M::machine();
        let mut txn = HandlerTxn::new(ctx);
        machine.runs_in(txn.scope.clone()).map_err(|e| e.0)?;
        let given = &AtItsTime(given, txn.now.mono_ms);
        told_what_it_serves(&mut machine, given, &txn.scope);
        // The node wakes this once what it waits for is there. Past the runtime's limit on a hook, it gives up.
        UntilItCanServe {
            machine: &mut machine,
            txn: &mut txn,
        }
        .await;
        following_the_pointer(&mut machine, given, &txn).map_err(|e| e.0)?;
        UntilItHearsItsGrants {
            machine: &mut machine,
            given,
            txn: &mut txn,
            waited: false,
            look: Look::Start,
        }
        .await;
        if let Ok(running) = &txn.scope {
            machine.answers_through(&CachedAuthorizers(given.0), running);
        }
        let running = txn.scope.clone().ok();
        let mut starting = StartTxn {
            txn: &mut txn,
            read: StartRead::default(),
        };
        machine
            .start(&mut starting)
            .map_err(|why| start_error(why, starting.store_said()))?;
        machine
            .recovered(running.as_ref(), &mut starting)
            .map_err(|why| why.word().to_owned())?;
        let read = starting.read;
        machine.started_on(read);
        Ok(Self(machine))
    }
    /// What the operator states for its app, counted for the whole app on this node (B-10). A platform log is in no app,
    /// and takes its turn as it comes.
    fn fire_pace(&self) -> Option<FirePace> {
        self.0.overdue_pace().map(|pace| FirePace {
            group: pace.group().to_owned(),
            overdue_after_ms: OVERDUE_FROM.value().0,
            most_in_a_span: pace.stated().fires_a_second().0,
            span_ms: OVERDUE_RATE_SPAN.value().0,
            at_once: pace.stated().at_once().0,
        })
    }
    /// What this start's read through the read authorizer came to, which is what its node reports it by.
    fn said_at_start(&self) -> Vec<u8> {
        match self.0.read_at_start() {
            Ok(read) => said_at_start(read, self.0.read_by_start()),
            Err(why) => why.word().as_bytes().to_vec(),
        }
    }
    /// What the moves of a run that returned did, and what its commits missed, which the runtime tells the node once it
    /// confirms that run's commit, as a send leaves with the commit or not at all: each a note whose first byte says
    /// which (`told::MOVE_NOTE`, `told::MISSED_NOTE`). A form that can't be written is not told.
    fn told(&mut self) -> Vec<Vec<u8>> {
        let moves = self.0.take_told().into_iter().filter_map(|one| one.to_bytes().ok());
        let moves = moves.map(|form| told::noted(told::MOVE_NOTE, &form));
        let missed = self.0.take_missed().into_iter().map(|one| one.to_bytes());
        let missed = missed.map(|form| told::noted(told::MISSED_NOTE, &form));
        moves.chain(missed).collect()
    }
    async fn handle(&mut self, given: &Given, message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        let mut txn = HandlerTxn::new(ctx);
        let at_first = &AtItsTime(given, txn.now.mono_ms);
        following_the_pointer(&mut self.0, at_first, &txn).map_err(|e| e.0)?;
        let until_ms = txn.now.mono_ms.saturating_add(GRANTS_ASK_AGAIN.value().0);
        let waited = UntilItHearsItsGrants {
            machine: &mut self.0,
            given: at_first,
            txn: &mut txn,
            waited: false,
            look: Look::Request {
                request: &message,
                until_ms,
            },
        }
        .await;
        // What it decides counts from when it went on, not from when it came in.
        if waited {
            txn.now = Now::sample();
            following_the_pointer(&mut self.0, &AtItsTime(given, txn.now.mono_ms), &txn).map_err(|e| e.0)?;
        }
        let given = &AtItsTime(given, txn.now.mono_ms);
        let before = Now::sample();
        let on_node = self
            .0
            .handle_on_node(&message, given, &CachedAuthorizers(given.0), &mut txn);
        if let Some(control) = self.0.take_control_told()
            && let Some(tell) = &given.0.tell
        {
            let after = Now::sample();
            let handler_ms = after.mono_ms.saturating_sub(before.mono_ms);
            let seq = given.0.control_runs.fetch_add(1, Ordering::Relaxed);
            told::tell_control(
                txn.ctx.actor(),
                &control,
                (before.wall_ms, after.wall_ms, handler_ms, seq),
                |view| tell(view),
            );
        }
        let replied = match on_node {
            Some(replied) => replied,
            None => self.0.handle(&message, &mut txn),
        };
        replied.map_err(|e| e.0)
    }
    async fn on_timer(&mut self, given: &Given, ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let timer = due(timer);
        let mut txn = HandlerTxn::new(ctx);
        following_the_pointer(&mut self.0, &AtItsTime(given, txn.now.mono_ms), &txn).map_err(|e| e.0)?;
        if self.0.waits_while_held(&timer, &mut txn).map_err(|e| e.0)? {
            return Ok(());
        }
        self.0.on_timer(&timer, &mut txn).map_err(|e| e.0)
    }
    async fn on_give_up(&mut self, given: &Given, ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let timer = due(timer);
        let mut txn = HandlerTxn::new(ctx);
        following_the_pointer(&mut self.0, &AtItsTime(given, txn.now.mono_ms), &txn).map_err(|e| e.0)?;
        // A held app's timer gives up no more than it fires (S-EVOLVE-15): it is set again for a look later and nothing is
        // journaled. Setting it again resets only its timer row, so the runtime's record of the give-up goes here too.
        if self.0.waits_while_held(&timer, &mut txn).map_err(|e| e.0)? {
            txn.ctx.forget_give_up(&timer.name)?;
            return Ok(());
        }
        let journaled = self.0.on_give_up(&timer, &mut txn).map_err(|e| e.0)?;
        if journaled {
            txn.ctx.forget_give_up(&timer.name)?;
        }
        Ok(())
    }
}

/// The runtime's due timer as the kernel reads it.
fn due(timer: Timer) -> DueTimer {
    DueTimer {
        name: timer.name,
        deadline_ms: timer.deadline_ms,
        attempt: timer.attempt,
        payload: timer.payload,
    }
}
