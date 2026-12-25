//! How a node serves an app from what admission gave it (S-IR-01): the `App` the one loader returned, held by the node
//! and run through the one step by the one [`MoveMachine`]. Nothing here is made per app, reads a skin or interprets
//! anything.
//!
//! The node's program makes a [`HeldBundle`] of each app it starts with, and gives its host [`NodeBundles`], and those may
//! say where a bundle it was not started with is found ([`BundleStore`]). For each actor the host makes a [`ServedMachine`]
//! and tells it what the node holds of that actor's app, by the handle it minted from the name the runtime holds the actor
//! under (S-TENANT-01), so no request picks what serves it. An app with more than one bundle it can serve follows its
//! pointer: every move runs under what this node has adopted of it, and each actor's start waits for the node's first read
//! (S-VERIFY-02, S-EVOLVE-03, `temper_host::pointers`). A node that can find no bundle for an app serves that app's actors
//! nothing, but for its control actor, which is how a bundle gets deployed ([`control`](crate::control)) and holds no
//! record of the app's. What a node hosts is a [`PlatformMachine`](crate::platform::PlatformMachine), which hands this
//! every actor of an app.
//!
//! This is thin, and `docs/NOT-WIRED.md` says how: `HeldBundle::of` takes the `App` itself, and `HeldBundle::of_stored` the
//! bytes a verdict holds of it, read through the IR's one decoder (S-EVOLVE-08).

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::encoding::StoredUnread;
use temper_ir::kinds::App;
use temper_ir::limits::{Caps, DepthLeft, RECURSION};
use temper_ir::values::{Int, Time};
use temper_ir::verdict_record::VerdictRecord;
use temper_step::TransitionTable;

use crate::commit::{HeldBack, MoveMachine, Serving, blamed_on_a_row, built_under, commits_of_the_tail};
use crate::control::{
    ControlRequest, ControlTold, HeldControl, NoAuthorizer, NodeHolds, WithAuthorizers, held_at, is_control_actor,
    retired_at, run_control, serving_of_row,
};
use crate::grants::{AdoptedGrants, reads_grants};
use crate::overdue::{OverduePace, StatedOverdue};
use crate::policy::AuthorizerFactory;
use crate::scope::{ActorScope, AppScope, RunningScope, ScopeHandle, Scoped, ScopedMap};
use crate::start::{BundleUnreadable, NotRecovered, NothingStored, ReadAnswer, StartFailure};
use crate::{ActorMachine, DueTimer, MachineError, NodeRow, OnNode, Txn};

#[derive(Clone, Debug)]
struct ScopedLoaded {
    table: TransitionTable,
    verdict: Option<VerdictRecord>,
}

/// An immutable decoded bundle (and optional serving verdict) shared by reference count across actors of one node life.
#[derive(Clone)]
pub struct LoadedBundle {
    loaded: Arc<ScopedLoaded>,
}

impl core::fmt::Debug for LoadedBundle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LoadedBundle").finish_non_exhaustive()
    }
}

impl LoadedBundle {
    /// The decoded transition table of this bundle.
    #[must_use]
    pub fn table(&self) -> &TransitionTable {
        &self.loaded.table
    }

    /// The decoded `App` IR of this bundle.
    #[must_use]
    pub fn app(&self) -> &App {
        self.loaded.table.app()
    }

    /// The serving verdict of this bundle, when loaded alongside its verdict record.
    #[must_use]
    pub fn verdict(&self) -> Option<&VerdictRecord> {
        self.loaded.verdict.as_ref()
    }
}

/// Wraps one decoded [`TransitionTable`] and optional [`VerdictRecord`] in a shared immutable [`LoadedBundle`].
#[must_use]
pub fn share_bundle(table: TransitionTable, verdict: Option<VerdictRecord>) -> LoadedBundle {
    LoadedBundle {
        loaded: Arc::new(ScopedLoaded { table, verdict }),
    }
}

/// Wraps one decoded [`App`] and optional [`VerdictRecord`] in a shared immutable [`LoadedBundle`].
#[must_use]
pub fn share_app(app: App, verdict: Option<VerdictRecord>) -> LoadedBundle {
    share_bundle(TransitionTable::new(app), verdict)
}

/// One app's bundle as a node holds it: its table, or why what its store holds is none, and what its moves run under.
#[derive(Clone, Debug)]
pub struct HeldBundle {
    table: Result<LoadedBundle, BundleUnreadable>,
    serving: Serving,
    /// The other bundles of this app this node holds, with their modules compiled.
    also: Vec<AlsoHeld>,
    /// Its node's program follows the app's grants, and hands what it holds of them to each machine before each run.
    grants: bool,
}

/// Another bundle of an app a node holds, under its hash.
#[derive(Clone, Debug)]
struct AlsoHeld {
    bundle: String,
    table: LoadedBundle,
}

impl Scoped for HeldBundle {
    type Scope = AppScope;
}

impl HeldBundle {
    /// The bundle this is, and the position of its app's control log it serves under.
    #[must_use]
    pub fn serving(&self) -> &Serving {
        &self.serving
    }

    /// What the one loader returned, as this bundle under this position of the app's control log.
    pub fn of(app: App, serving: Serving) -> Self {
        Self {
            table: Ok(share_app(app, None)),
            serving,
            also: Vec::new(),
            grants: false,
        }
    }

    /// What a node's store holds of this bundle, as bytes, under this position of the app's control log. Bytes that
    /// don't read as a bundle make a bundle that fails its app's actors alone, typed (S-TENANT-05).
    pub fn of_stored(stored: &[u8], serving: Serving) -> Self {
        Self {
            table: read_stored(stored).map(|app| share_app(app, None)),
            serving,
            also: Vec::new(),
            grants: false,
        }
    }

    /// What a node holds of this bundle when its source or stored IR cannot be read (S-TENANT-05): fails this app's
    /// actors alone, typed, and every other app goes on.
    pub fn unreadable(serving: Serving, why: BundleUnreadable) -> Self {
        Self {
            table: Err(why),
            serving,
            also: Vec::new(),
            grants: false,
        }
    }

    /// What a node holds of this bundle when what it found of one of its modules is not what a verdict named, or is for
    /// another engine, or is not there (C-15). Its app's actors fail alone, typed, as for bytes that don't read (S-TENANT-05).
    pub fn modules_refused(serving: Serving) -> Self {
        Self {
            table: Err(BundleUnreadable::Malformed),
            serving,
            also: Vec::new(),
            grants: false,
        }
    }

    /// This node also holds this bundle of the app, with its modules compiled, so a deploy can name it and its actors
    /// serve it once its pointer does (S-EVOLVE-03).
    #[must_use]
    pub fn also_holds(mut self, bundle: &str, app: App) -> Self {
        self.also.push(AlsoHeld {
            bundle: String::from(bundle),
            table: share_app(app, None),
        });
        self
    }

    /// Does what this bundle serves say anything by a grant? If so a node's program follows its app's grants, and hands
    /// what it holds of them to each machine of the app's actors before each run ([`FindsTables::grants_of`]).
    pub fn reads_grants(&self) -> bool {
        self.table
            .as_ref()
            .is_ok_and(|loaded| reads_grants(&loaded.app().policy))
    }

    /// The moves of this app's actors on this node are decided under what its node's program holds of its grants, as
    /// each run is handed it (S-POLICY-04).
    #[must_use]
    pub fn deciding_by_its_grants(mut self) -> Self {
        self.grants = true;
        self
    }

    fn holds(&self) -> NodeHolds {
        let mut compiled: Vec<String> = self.also.iter().map(|one| one.bundle.clone()).collect();
        compiled.push(self.serving.bundle.clone());
        let policy = self.table.as_ref().ok().map(|loaded| &loaded.app().policy);
        NodeHolds {
            first: self.serving.clone(),
            compiled,
            groups: policy.map(|policy| policy.groups.clone()).unwrap_or_default(),
            roles: policy.map(|policy| policy.roles.clone()).unwrap_or_default(),
        }
    }

    fn machine(&self) -> Result<MoveMachine, BundleUnreadable> {
        let serving = self.serving.clone();
        self.table.clone().map(|loaded| MoveMachine::of_loaded(loaded, serving))
    }
}

/// The `App` these stored bytes are, through the IR's one reader of a stored app, at any version this release reads
/// (S-EVOLVE-08, S-EVOLVE-04).
fn read_stored(stored: &[u8]) -> Result<App, BundleUnreadable> {
    temper_ir::encoding::read_stored(stored, DepthLeft::of(RECURSION)).map_err(|why| match why {
        StoredUnread::Version(version) => BundleUnreadable::Version(version),
        StoredUnread::Malformed(_) => BundleUnreadable::Malformed,
    })
}

/// What a node can find of the bundles it can serve, as a machine asks. A node's program answers beyond what it was started
/// with, from a store only admission writes to (C-15). A machine asks only for its own app, by the handle minted for it.
pub trait FindsTables {
    /// What this node was started with for this app, if anything.
    fn held(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle>;
    /// Does this app have more than one bundle it can serve here, so its actors follow its pointer? One bundle for good has
    /// nothing to follow.
    fn follows(&self, app: &ScopeHandle<AppScope>) -> bool;
    /// The table of this bundle of this app, if this node can find it, or why what it found is none.
    fn table_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<TransitionTable, BundleUnreadable>>;
    /// A shared immutable handle to this bundle of this app, avoiding a `TransitionTable` clone when the host caches it.
    fn loaded_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<LoadedBundle, BundleUnreadable>> {
        self.table_of(app, bundle)
            .map(|res| res.map(|table| share_bundle(table, None)))
    }
    /// What this life of the node holds by now of this app's grants, if it follows them (S-POLICY-04): `Some(None)` until
    /// it has adopted any. A machine asks before each run, so what it decides under is what its node held as the run
    /// began, a value and no handle (decision 157 (13)); its node keeps where, and when to ask the control actor again.
    /// When the run `wants` them, as one that is to decide does, and its node has adopted none, its program asks for them
    /// at its next turn (DST-FINDINGS 161).
    fn grants_of(&self, _app: &ScopeHandle<AppScope>, _wants: bool) -> Option<Option<AdoptedGrants>> {
        None
    }
    /// Whether the ask of the answer of this app's grants this life adopted was sent within S-POLICY-04's window
    /// (decision 178; counted from that ask, decision 210), by its node's own monotonic clock, at
    /// the time a run is decided: a caller's request is decided under them only while it was. Read before
    /// [`Self::grants_of`], so an answer heard between the two never vouches for older grants.
    fn grants_in_their_window(&self, _app: &ScopeHandle<AppScope>) -> bool {
        true
    }
    /// The profile of limits this node runs under: production's, unless the simulator hands it its small-cap profile.
    fn caps(&self) -> Caps {
        Caps::Production
    }
}

/// The table these bytes are, as a node's store holds a bundle, through the IR's one decoder (S-EVOLVE-08).
pub fn table_of_stored(stored: &[u8]) -> Result<TransitionTable, BundleUnreadable> {
    read_stored(stored).map(TransitionTable::new)
}

/// What a request of an actor of an app is told when what its node holds of the app reads as no bundle.
const NO_BUNDLE_HELD: &str = "what this node holds of this actor's app is no bundle";

/// Why this actor's start fails on this node whatever it is asked, by what the node holds and the pointer row on its
/// board alone, as `serves`, `follow_the_pointer` and `recovered` decide it: the bundle the node holds of the app reads
/// as no bundle, and the actor would serve under that one, as its control actor does, an actor of an app whose pointer
/// the node does not follow, and one whose pointer row names that bundle. With no row, what a read of the pointer will
/// name is not known, so nothing is said (DST-FINDINGS 281).
pub fn fails_at_its_start(
    given: &impl FindsTables,
    actor: &ScopeHandle<ActorScope>,
    pointer: Option<&[u8]>,
) -> Option<MachineError> {
    let app = actor.app();
    let held = given.held(&app).filter(|held| held.table.is_err())?;
    let running = RunningScope::Actor(actor.clone());
    let under_it = is_control_actor(Some(&running))
        || !given.follows(&app)
        || pointer.is_some_and(|row| serving_of_row(row).is_ok_and(|serving| serving.bundle == held.serving.bundle));
    under_it.then(|| MachineError(String::from(NO_BUNDLE_HELD)))
}

/// What one node is started with: the bundles it holds, one for each app it serves, each reached only through the handle
/// of its app.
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
}

impl NodeBundles {
    /// What it holds of this app.
    pub fn of_app(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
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

    /// It holds more than one bundle of this app, so this app's actors follow its pointer.
    #[must_use]
    pub fn holds_others(&self, app: &ScopeHandle<AppScope>) -> bool {
        self.of_app(app).is_some_and(|bundle| !bundle.also.is_empty())
    }

    /// The shared loaded bundle for this bundle of this app, if it holds one, or why what it holds is none.
    #[must_use]
    pub fn loaded_held(
        &self,
        app: &ScopeHandle<AppScope>,
        bundle: &str,
    ) -> Option<Result<LoadedBundle, BundleUnreadable>> {
        let held = self.of_app(app)?;
        if held.serving.bundle == bundle {
            return Some(held.table.clone());
        }
        let also = held.also.iter().find(|one| one.bundle == bundle)?;
        Some(Ok(also.table.clone()))
    }

    /// The table of this bundle of this app, if it holds one, or why what it holds is none.
    #[must_use]
    pub fn table_held(
        &self,
        app: &ScopeHandle<AppScope>,
        bundle: &str,
    ) -> Option<Result<TransitionTable, BundleUnreadable>> {
        self.loaded_held(app, bundle)
            .map(|res| res.map(|loaded| loaded.table().clone()))
    }
}

impl FindsTables for NodeBundles {
    fn held(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        self.of_app(app)
    }

    fn follows(&self, app: &ScopeHandle<AppScope>) -> bool {
        self.holds_others(app)
    }

    fn table_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<TransitionTable, BundleUnreadable>> {
        self.table_held(app, bundle)
    }

    fn loaded_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<LoadedBundle, BundleUnreadable>> {
        self.loaded_held(app, bundle)
    }
}

/// What a caller's request its node may no longer decide under the grants it holds is told (DST-FINDINGS 209).
const PAST_ITS_WINDOW: &str = "this node last asked for its app's grants more than their window ago";

/// What a caller's write built under a later deploy than its holder serves is told (DST findings 296).
const BEHIND_ITS_REQUEST: &str = "this node serves an older deploy of its app than the request was built under";

/// The one production machine for an actor of whichever app its name is in, serving what its node was started with for
/// that app. It decides nothing itself: a request of its app's control actor goes to [`control`](crate::control), and
/// every other request to a [`MoveMachine`].
#[derive(Debug, Default)]
pub struct ServedMachine {
    moves: Option<MoveMachine>,
    holds: Option<NodeHolds>,
    /// Why what its node's store holds of its app's bundle is none.
    unreadable: Option<BundleUnreadable>,
    /// What this actor's start read of its log came to, if it is its app's control actor.
    control_read: Option<Result<ReadAnswer, StartFailure>>,
    /// The control actor's decoded log and derived head state kept between runs, validated against the log's end.
    control_log: Option<HeldControl>,
    /// What this machine's last control-actor run decoded and served, until its host takes it (`take_control_told`).
    control_told: Option<ControlTold>,
    /// Its app has more than one bundle it can serve on this node, so it runs under what its node adopts of the pointer.
    follows: bool,
    /// What its node held of its app's grants as this run began, if its program follows them: `Some(None)` until it has
    /// adopted any. Its host hands it in before each run (`hand_in`).
    grants: Option<Option<AdoptedGrants>>,
    /// Its node sent the ask of the grants it adopted more than their window ago, as its host hands it in with them at
    /// the run's time ([`FindsTables::grants_in_their_window`]), so it decides no caller's request under them.
    past_window: bool,
    /// How its node keeps this actor's overdue timers to a pace.
    overdue: Option<OverduePace>,
    /// Its start is under way, which asks `can_serve` first: its wait for its app's grants, not its following of the
    /// pointer, marks that it wants them, once the row that names it to its node is written (`hears_its_grants`). The
    /// first look takes it, and the start's end (`recovered`) does if no look came.
    starting: bool,
}

impl ServedMachine {
    /// One that serves nothing yet. A literal, not the derived `Default`: 45-app-input reads a call named `default`
    /// inside `PlatformMachine::default` as that function calling itself.
    pub(crate) const fn empty() -> Self {
        Self {
            moves: None,
            holds: None,
            unreadable: None,
            control_read: None,
            control_log: None,
            control_told: None,
            follows: false,
            grants: None,
            past_window: false,
            overdue: None,
            starting: false,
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
            ..Self::empty()
        }
    }

    /// Its moves decide under what its node has adopted of its app's grants by now, at this time (S-POLICY-04). Until it
    /// has adopted any they decide nothing: that fails, so nothing commits and a caller or a timer's retry comes again.
    /// What fails says so in words, and the moves its caller runs next are reached apart from them.
    fn decide_under_the_grants(&mut self, now_ms: u64) -> Result<(), MachineError> {
        let Some(grants) = &self.grants else {
            return Ok(());
        };
        let Some(adopted) = grants else {
            return Err(MachineError(String::from(
                "this node has not yet heard what this app's control actor holds of its grants",
            )));
        };
        let authority = adopted.authority_at(&Time(Int::from_i128(i128::from(now_ms))));
        if let Some(moves) = &mut self.moves {
            moves.decides_under(authority);
        }
        Ok(())
    }

    /// What its node holds by now of its app's grants, as `given` says before a run, if it decides by them: a value, so
    /// the run decides under what its node held as it began. With none adopted, a run that is to decide (`wants`) tells
    /// its node, whose program asks the control actor for them at its next turn (DST-FINDINGS 161): any actor's run but
    /// the control actor's, whose requests its log answers, and the control actor's own read of a range. A start tells it
    /// from its wait, once that wait's row is written (`hears_its_grants`), and not as it follows the pointer.
    fn hand_in(&mut self, given: &impl FindsTables, running: Option<&RunningScope>, wants: bool) {
        let (Some(RunningScope::Actor(actor)), true) = (running, self.grants.is_some()) else {
            return;
        };
        self.past_window = !given.grants_in_their_window(&actor.app());
        self.grants = Some(given.grants_of(&actor.app(), wants).flatten());
    }

    /// Why its node may not decide this caller's request under the grants it holds: the ask they answered was sent more
    /// than their window ago (S-POLICY-04, decision 178). A message, an answer, a claim's own steps and the kernel's own moves are
    /// no caller's, and go under the grants it last heard, as S-POLICY-04's Status says.
    fn past_its_window(&self, request: &[u8]) -> Option<MachineError> {
        let past = matches!(self.grants, Some(Some(_))) && self.past_window;
        let callers = !matches!(request.first(), Some(b'd' | b'o' | b'k' | b'u' | b'q' | b'v' | b'e'));
        (past && callers).then(|| MachineError(String::from(PAST_ITS_WINDOW)))
    }

    /// The position a caller's write was built under (`Conditional::under`), if the deploy this serves is older: its node
    /// adopted the pointer before a later deploy, and nothing made it read the pointer again, as a deploy commits only
    /// its app's control actor (DST findings 296). No move of that write runs here until the node has read it. A machine
    /// that follows no pointer serves its one bundle for good, so it is behind nothing, as its start waits for nothing
    /// (`can_serve`).
    fn behind(&self, request: &[u8]) -> Option<u64> {
        if !self.follows {
            return None;
        }
        let under = built_under(request);
        let serving = self.moves.as_ref()?.serving().control_position;
        (under > serving).then_some(under)
    }

    fn moves(&mut self) -> Result<&mut MoveMachine, MachineError> {
        let unreadable = self.unreadable;
        self.moves.as_mut().ok_or_else(|| {
            MachineError(match unreadable {
                Some(BundleUnreadable::Malformed) => String::from(NO_BUNDLE_HELD),
                Some(BundleUnreadable::Version(version)) => alloc::format!(
                    "what this node holds of this actor's app is written at IR {version}, which this release does not read"
                ),
                None => String::from("this actor's app has no bundle on this node"),
            })
        })
    }
}

impl ActorMachine for ServedMachine {
    const STARTS_ON_ITS_FIRST_SNAPSHOT: bool = true;

    /// What its node was started with for this actor's app, over anything it was made knowing.
    fn serves(&mut self, given: &impl FindsTables, actor: &ScopeHandle<ActorScope>) {
        let app = actor.app();
        self.follows = given.follows(&app);
        if let Some(bundle) = given.held(&app) {
            self.holds = Some(bundle.holds());
            let loaded = bundle.machine();
            self.unreadable = loaded.as_ref().err().copied();
            self.moves = loaded.ok().map(|moves| moves.under_caps(given.caps()));
            self.grants = bundle.grants.then(|| given.grants_of(&app, false).flatten());
        }
    }

    /// S-EVOLVE-03's read: once it holds this actor, a holder reads the pointer from the control actor's holder and serves
    /// nothing before it has, and then only under the deploy named there or a later one. A log a later deploy than its
    /// node's pointer has written to waits until the node has adopted that deploy, so no move of it goes under an older
    /// bundle than one it was already written under (DST findings 170). The node asks once for every actor of the app
    /// that waits.
    fn can_serve(&mut self, txn: &mut impl OnNode) -> bool {
        self.starting = true;
        if !self.follows || !matches!(txn.running(), Some(RunningScope::Actor(_))) || is_control_actor(txn.running()) {
            return true;
        }
        let wanted = match txn.on_node(NodeRow::Pointer) {
            None => 0,
            Some(row) => match (serving_of_row(&row), written_under(txn)) {
                (Ok(serving), Some(later)) if later > serving.control_position => later,
                _ => return true,
            },
        };
        txn.tell_node(NodeRow::Waiting, &[]);
        txn.tell_node(NodeRow::Wants, &wanted.to_be_bytes());
        false
    }

    /// A machine that decides under its app's grants serves nothing on a node that has adopted none, wherever the request
    /// came in: its start waits, its row on the board names it to its node, and whatever adopts them wakes it, which its
    /// host keeps. Each look is at what its node holds as `given` says then. Its first look marks its need (DST-FINDINGS
    /// 161's mark), after the row, so a turn that takes the mark finds the row; its node asks once for this start however
    /// often it is looked at. A control actor decides under none, and its own start is what an ask for them waits on.
    fn hears_its_grants(&mut self, given: &impl FindsTables, txn: &mut impl OnNode) -> bool {
        let first_look = core::mem::take(&mut self.starting);
        self.hand_in(given, txn.running(), false);
        if !matches!(self.grants, Some(None)) || is_control_actor(txn.running()) {
            return true;
        }
        txn.tell_node(NodeRow::WaitsForGrants, &[]);
        self.hand_in(given, txn.running(), first_look);
        false
    }

    /// A caller's request on a holder whose node last asked for its app's grants more than their window ago would be
    /// refused before its key, though its node's program can ask again within the window: a request handed on to a holder
    /// no authorizer had asked for that long was refused so (DST-FINDINGS 248). So its run waits, as a start does: its row on
    /// the board names it to its node, the look marks the need, and whatever adopts them wakes it. A message, an answer,
    /// a claim's own steps and the kernel's own moves go under what was last heard and never wait (`past_its_window`).
    fn waits_for_its_grants(&mut self, request: &[u8], given: &impl FindsTables, txn: &mut impl OnNode) -> bool {
        if is_control_actor(txn.running()) {
            return false;
        }
        self.hand_in(given, txn.running(), true);
        if self.past_its_window(request).is_none() {
            return false;
        }
        txn.tell_node(NodeRow::WaitsForGrants, &[]);
        true
    }

    /// From here on this runs under what its node has adopted, before it decides anything. A bundle its node can't find,
    /// or that reads as no bundle, fails this app's actors alone, typed (S-TENANT-05), and never goes on under the last.
    fn follow_the_pointer(
        &mut self,
        row: Option<&[u8]>,
        given: &impl FindsTables,
        authorizers: &impl AuthorizerFactory,
        running: Option<&RunningScope>,
    ) -> Result<(), MachineError> {
        self.hand_in(given, running, !self.starting && !is_control_actor(running));
        let (Some(running), true) = (running, self.follows && !is_control_actor(running)) else {
            return Ok(());
        };
        let RunningScope::Actor(actor) = running else {
            return Ok(());
        };
        let row = row.ok_or_else(|| MachineError(String::from("this node has not read its app's pointer")))?;
        let serving = serving_of_row(row)?;
        // Whether its node holds its app held there (S-EVOLVE-15), which its moves and its work go by. A deleted app's
        // retired pointer holds it so for good (S-TENANT-09).
        let retired = retired_at(row).is_some();
        let held = held_at(row).is_some() || retired;
        if let Some(moves) = &mut self.moves
            && moves.serving().bundle == serving.bundle
        {
            moves.serve_under(serving, None, (authorizers, running));
            moves.held = held;
            moves.retired = retired;
            return Ok(());
        }
        let found = given.loaded_of(&actor.app(), &serving.bundle);
        // A bundle found as the node ran decides under the grants its node follows for it, as one it was started with does.
        if let Some(Ok(loaded)) = &found
            && self.grants.is_none()
            && reads_grants(&loaded.app().policy)
        {
            self.past_window = !given.grants_in_their_window(&actor.app());
            self.grants = given.grants_of(&actor.app(), !self.starting);
        }
        match (found, &mut self.moves) {
            (Some(Ok(loaded)), Some(moves)) => moves.serve_under(serving, Some(loaded), (authorizers, running)),
            (Some(Ok(loaded)), None) => {
                self.unreadable = None;
                self.moves = Some(MoveMachine::of_loaded(loaded, serving).under_caps(given.caps()));
            }
            (Some(Err(why)), _) => {
                self.unreadable = Some(why);
                self.moves = None;
            }
            (None, _) => {
                self.unreadable = None;
                self.moves = None;
            }
        }
        if let Some(moves) = &mut self.moves {
            moves.held = held;
            moves.retired = retired;
        }
        Ok(())
    }

    /// A control actor's request reads and tells its node, and every other goes to its moves.
    fn handle_on_node(
        &mut self,
        request: &[u8],
        given: &impl FindsTables,
        authorizers: &impl AuthorizerFactory,
        txn: &mut impl OnNode,
    ) -> Option<Result<Vec<u8>, MachineError>> {
        // An owner's read of a range is any actor's, the control actor's too, and decides under its node's grants.
        if request.first() == Some(&b'G') {
            self.hand_in(given, txn.running(), true);
            return None;
        }
        // A write built under a later deploy than this serves is stopped before its key, and its node told to read the
        // pointer, as a start waits for it (`can_serve`): the caller's ask again finds it read. Nothing waits here, so a
        // node that can't reach the control actor holds no run for it. A control actor's own requests carry no deploy.
        if let Some(under) = self.behind(request).filter(|_| !is_control_actor(txn.running())) {
            txn.tell_node(NodeRow::Wants, &under.to_be_bytes());
            let why = MachineError(String::from(BEHIND_ITS_REQUEST));
            return Some(MoveMachine::before_its_key(request, why));
        }
        let nothing = NodeHolds::nothing();
        let holds = self.holds.as_ref().unwrap_or(&nothing);
        let follows = self.follows;
        let own = self.moves.as_ref();
        self.control_read.map(|_| {
            run_control(
                holds,
                (given, own, follows),
                &WithAuthorizers(authorizers),
                request,
                txn,
                &mut self.control_log,
                &mut self.control_told,
            )
        })
    }

    fn keeps_overdue_to(&mut self, pace: OverduePace) {
        self.overdue = Some(pace);
    }

    fn overdue_pace(&self) -> Option<&OverduePace> {
        self.overdue.as_ref()
    }

    fn answers_through(&mut self, authorizers: &impl AuthorizerFactory, running: &RunningScope) {
        if let Some(moves) = &mut self.moves {
            moves.answers_through(authorizers, running);
        }
    }

    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), NotRecovered> {
        // Its start ends here, so a start that never looked for its grants leaves none of its runs' marks held back.
        self.starting = false;
        // Its control actor stands as this too, since what an app stands as is what that actor's start came to.
        if let Some(why) = self.unreadable {
            return Err(why.start_failure().into());
        }
        if is_control_actor(running) {
            // What an app stands as is what its control actor's start came to, so a bundle that can't be loaded shows.
            if let Some(moves) = &mut self.moves {
                moves.load_bundle(running)?;
            }
            // Its start reads the end of its log, which holds no record of the app's, so no read authorizer has anything to
            // decide (S-CLUSTER-06).
            self.control_read = Some(match commits_of_the_tail(txn) {
                Ok(commits) if commits.is_empty() => Ok(ReadAnswer::Absent),
                Ok(_) => Ok(ReadAnswer::Found),
                Err(why) => {
                    blamed_on_a_row(why, txn)?;
                    Err(StartFailure::CorruptRecord)
                }
            });
            return Ok(());
        }
        match &mut self.moves {
            Some(moves) => moves.recovered(running, txn),
            None => Err(StartFailure::RecoveryFailed.into()),
        }
    }

    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        match (self.control_read, &self.moves) {
            (Some(read), _) => read,
            (None, Some(moves)) => moves.read_at_start(),
            (None, None) => Err(StartFailure::RecoveryFailed),
        }
    }

    /// What an authorizer says on an actor with no files is its own to say, on no rows, as this actor's app's bundle has it. A
    /// control actor answers what leaves nothing, a read of its pointer among it, and what tried to leave something goes
    /// to the actor, which claims as ever. Any other actor is the moves', under what its node has adopted of its app's
    /// grants, as the actor's own would be, since the policy decides first (decision 99). Until the node has adopted
    /// any, it goes to the actor, which says so, and so does a write built under a later deploy than its node adopted.
    /// What its moves can't read is no reason to claim it. Neither is anything asked of an app with no bundle here, but
    /// for its control actor, which is how a bundle gets deployed.
    fn told_on_nothing(
        &mut self,
        running: Option<&RunningScope>,
        request: &[u8],
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, MachineError> {
        if is_control_actor(running) {
            // A copy of a message, a grant's follow-on, is decided in the actor's own log, which its holder has.
            if request.first() == Some(&b'd') {
                return Ok(None);
            }
            // What the policy of the version the pointer names may decide needs that version's authorizer, which the actor's
            // holder has.
            if ControlRequest::from_bytes(request).is_ok_and(|asked| asked.needs_authorization()) {
                return Ok(None);
            }
            let nothing = NodeHolds::nothing();
            let mut stored = NothingStored { now_ms, wrote: false };
            let holds = self.holds.as_ref().unwrap_or(&nothing);
            let none = NodeBundles::default();
            let mut no_kept = None;
            let mut ignored = None;
            let reply = run_control(
                holds,
                (&none, None, false),
                &NoAuthorizer,
                request,
                &mut stored,
                &mut no_kept,
                &mut ignored,
            )?;
            return Ok((!stored.wrote).then_some(reply));
        }
        if matches!(self.grants, Some(None))
            || self.past_its_window(request).is_some()
            || self.behind(request).is_some()
        {
            return Ok(None);
        }
        self.decide_under_the_grants(now_ms)?;
        self.moves()?.told_on_nothing(running, request, now_ms)
    }

    /// A caller's write that stops here, on grants its node hasn't heard, or last heard past their window (DST-FINDINGS
    /// 209), or a bundle it doesn't hold, stopped before its key was looked up, and is answered so (DST findings 185).
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if let Some(why) = self.past_its_window(request) {
            return MoveMachine::before_its_key(request, why);
        }
        if let Err(why) = self.decide_under_the_grants(txn.now()) {
            return MoveMachine::before_its_key(request, why);
        }
        match self.moves() {
            Ok(moves) => moves.handle(request, txn),
            Err(why) => MoveMachine::before_its_key(request, why),
        }
    }

    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.decide_under_the_grants(txn.now())?;
        self.moves()?.on_timer(timer, txn)
    }

    /// While its node holds its app held, an actor that follows the pointer fires none of its timers: each waits for the
    /// serve's commit, which sets it again, at once if it is past due (S-EVOLVE-15, task t-v2-unserved-app-holds-timers,
    /// `MoveMachine::held_back`). One whose arming keeps nothing to set it again from is set again for a look later, and
    /// its node is told to read the pointer once more, so the first look after the release finds the app served. A
    /// timer is only ever fired by the commit that spends its arming, so it fires once. A deleted app's timer — whether
    /// an app timer, a pending-work wake-up (`WAKE_TIMER`), or a claim wake-up — is neither fired nor set again, and its
    /// node is told nothing, so each wakes its actor at most once more and stops for good (S-TENANT-09).
    fn waits_while_held(&mut self, timer: &DueTimer, txn: &mut impl OnNode) -> Result<bool, MachineError> {
        if !self.follows || is_control_actor(txn.running()) {
            return Ok(false);
        }
        let row = txn.on_node(NodeRow::Pointer);
        if row.as_deref().and_then(retired_at).is_some() {
            return Ok(true);
        }
        let Some(held) = row.as_deref().and_then(held_at) else {
            return Ok(false);
        };
        let back = match self.moves() {
            Ok(moves) => moves.held_back(timer, txn)?,
            Err(_) => MoveMachine::look_again(timer, txn)?,
        };
        match back {
            HeldBack::Fires => Ok(false),
            HeldBack::UntilServed => Ok(true),
            HeldBack::LooksAgain => {
                txn.tell_node(NodeRow::Wants, &held.saturating_add(1).to_be_bytes());
                Ok(true)
            }
        }
    }

    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        self.decide_under_the_grants(txn.now())?;
        self.moves()?.on_give_up(timer, txn)
    }

    fn take_told(&mut self) -> Vec<crate::moved::MoveTold> {
        self.moves.as_mut().map(ActorMachine::take_told).unwrap_or_default()
    }

    fn take_missed(&mut self) -> Vec<crate::status::Missed> {
        self.moves.as_mut().map(ActorMachine::take_missed).unwrap_or_default()
    }

    fn take_control_told(&mut self) -> Option<ControlTold> {
        self.control_told.take()
    }
}

/// The latest deploy of its app this actor's log was written under, as the end of its log says: the control log's
/// position each commit names. What the end of its log can't say is the move's own read to fail on.
fn written_under(txn: &mut impl Txn) -> Option<u64> {
    let commits = commits_of_the_tail(txn).ok()?;
    commits.iter().map(|commit| commit.control_position).max()
}
