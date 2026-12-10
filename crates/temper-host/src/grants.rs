//! One life of a node's following of its apps' grants (S-POLICY-03, S-POLICY-04): where it keeps what it has adopted of
//! each app's grants, which every machine of that app on it decides under, and what it asks that app's control actor and
//! when, by the rules [`crate::program`] holds. `temper-serve` and the simulator both run this one following, so neither
//! keeps its own copy of where an app's grants are kept or of when to ask. Everything is kept per app, under the app's
//! handle, so no app's grants are reached by another's name. Nothing here asks anything: it says what to ask, and adopts
//! what came back, and a node's program sends each ask by its own way of asking an actor.
//!
//! - At a life's start, each app it was started with whose policy reads a grant ([`NodeGrants::started`], which
//!   [`crate::program::node_program`] asks).
//! - On each commit of an app's control actor the node confirms ([`NodeGrants::on_commit`]). An app the node finds in its
//!   store as it runs has a place here from its control actor's first commit on this node, from the first ask of another
//!   of its actors for a caller, or from the first machine of that app that needs its grants.
//! - Before each ask of an actor for a caller, that actor's own app and no other ([`NodeGrants::before_asking`]): an app
//!   it was started with once its time to ask again has come, or whatever the time once this life has confirmed a commit
//!   of its control actor; an app it found, if it has heard nothing of it yet or its time to ask again has come. So no
//!   app's slow control actor holds up another app's request (S-TENANT-05). Each app's grants are needed from a life's start
//!   (decision 141), so a node that doesn't hold an app's control actor hears a change within `GRANTS_ASK_AGAIN` of what
//!   it is next asked, which decision 178 names as S-POLICY-04's window until the barrier (S-CLUSTER-01).
//! - When a machine of an app is asked something while this life has adopted none of that app's grants, as after a start's
//!   ask that was lost, at the node program's next turn ([`NodeGrants::wanted`], DST-FINDINGS 161). That holds of an app
//!   the node found as it ran too, whose actors it may hold with no caller ever asking through its own request handler, since what
//!   other nodes' request handlers hand on comes to the machine here: the program looks for that app among the actors the node
//!   holds, as its runtime names them, since what is kept here is kept by app and isn't walked.
//!
//! It never asks on a clock alone: a node asks as it is asked (S-WORK-04, decision 177).

use std::collections::BTreeSet;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Waker;

use temper_ir::limits::{GRANTS_ASK_AGAIN, GRANTS_ASK_AHEAD};
use temper_ir::views::SpanId;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, Scoped, ScopedMap};
use temper_kernel::served::HeldBundle;

use crate::FollowsGrants;
use crate::program::{asks_before_a_request, asks_on_a_commit};

/// Whether an answer a node heard to an ask it sent at `asked_ms` on its monotonic clock still counts at `mono_ms` on
/// it: S-POLICY-04's window until the barrier lands, for what a node last heard a tenant's platform log answer
/// (decision 200), and for what it last adopted of an app's grants (decision 178, DST-FINDINGS 209). Counted from when
/// the ask that the answer answered was sent, so an answer however long in flight is no more than 10 s stale (decision
/// 210: stricter than counting from the answer heard, which a delayed answer would stretch), and on the monotonic
/// clock, which no wall clock's step moves. The kernel holds no period, so its keeping is handed this.
#[must_use]
pub fn heard_within_the_window(asked_ms: u64, mono_ms: u64) -> bool {
    mono_ms.saturating_sub(asked_ms) <= GRANTS_ASK_AGAIN.value().0
}

/// What one life holds of one app's grants: what it has adopted, whether a machine was asked something since with none
/// adopted, whether an ask a mark sent is out, and the starts that wait for any to be adopted, each by the runtime's name
/// for its actor. An app has a place once this life follows its grants, and every machine of the app here is handed what
/// it holds before each run.
#[derive(Debug, Default)]
struct Place {
    adopted: Option<AdoptedGrants>,
    /// When on its node's monotonic clock this life sent the ask of the latest answer of the control actor it adopted:
    /// S-POLICY-04's window counts from here (decision 178, DST-FINDINGS 209, decision 210), not from the last ask, which
    /// may have found no answer, nor from the answer heard, which may have been long in flight.
    heard_ms: Option<u64>,
    wanted: bool,
    asking: bool,
    starts: Vec<(String, Waker)>,
}

impl Scoped for Place {
    type Scope = AppScope;
}

/// The following of one app this life found as it ran, kept by the app's handle.
#[derive(Debug)]
struct Found {
    followed: FollowedGrants,
}

impl Scoped for Found {
    type Scope = AppScope;
}

fn locked<V: Scoped>(map: &Mutex<ScopedMap<V>>) -> MutexGuard<'_, ScopedMap<V>> {
    map.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where one life of a node keeps what it has adopted of one app's grants, which every machine of that app on it reads.
#[derive(Clone)]
pub struct GrantsHere {
    kept: Arc<Mutex<ScopedMap<Place>>>,
    app: ScopeHandle<AppScope>,
    /// This life's mark that some machine of some app here has wanted its grants since the program last looked.
    wanting: Arc<AtomicBool>,
}

impl fmt::Debug for GrantsHere {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrantsHere")
            .field("app", &self.app)
            .finish_non_exhaustive()
    }
}

impl GrantsHere {
    /// Reads and changes this app's place, one step at a time, with a place from now on if it had none.
    fn change<R>(&self, change: impl FnOnce(&mut Place) -> R) -> R {
        let mut kept = locked(&self.kept);
        if kept.get(&self.app).is_none() {
            kept.insert(&self.app, Place::default());
        }
        match kept.get_mut(&self.app) {
            Some(place) => change(place),
            None => change(&mut Place::default()),
        }
    }

    /// Whether a machine was to decide since this was last looked at, by this reading of the node's monotonic clock, and
    /// found none adopted or what was adopted no longer fresh ([`GRANTS_ASK_AHEAD`] since its ask), so an ask goes for
    /// it now, before its window ends, and the requests the node decides from then on are under what it answers: what it
    /// looks at ends. A node asked nothing asks nothing (S-WORK-04, decision 177); one asked keeps its window from running
    /// out (S-POLICY-04), which before only the ask at the request handler did, so a request through another node's request handler, or whose
    /// handler ran after the window ended, was refused before its key though nothing was written (r2-benchmark,
    /// 21 November). At most one ask a mark sends is out for an app at a time. A mark found while one is out is kept, and goes
    /// once that ask ends with none adopted ([`NodeGrants::heard`]); an answer adopted meanwhile is what it wanted.
    fn wanted_now(&self, mono_ms: u64) -> bool {
        let fresh = self.fresh(mono_ms);
        self.change(|place| {
            if place.asking {
                return false;
            }
            let sends = std::mem::take(&mut place.wanted) && (place.adopted.is_none() || !fresh);
            place.asking = sends;
            sends
        })
    }

    /// Whether this start, of the actor the runtime holds under `start`, waits for its grants and nothing has woken it:
    /// an ask's end wakes and takes every start out, and a start that ends takes only itself out.
    fn holds_the_start(&self, start: &str) -> bool {
        locked(&self.kept)
            .get(&self.app)
            .is_some_and(|place| place.starts.iter().any(|(one, _)| one == start))
    }

    /// Whether this life sent the ask of the answer it adopted within the window of this reading of its node's monotonic
    /// clock ([`heard_within_the_window`]): S-POLICY-04's window (decision 178, counted from the ask by decision 210), in
    /// which it may decide a caller's request under what it adopted.
    fn in_window(&self, mono_ms: u64) -> bool {
        let heard = locked(&self.kept).get(&self.app).and_then(|place| place.heard_ms);
        heard.is_some_and(|heard| heard_within_the_window(heard, mono_ms))
    }

    /// Whether this life sent the ask of the answer it adopted no more than [`GRANTS_ASK_AHEAD`] before this reading of
    /// its node's monotonic clock: while it is, a machine's need asks nothing; past it, the next need asks again, with the
    /// rest of the window for the answer.
    fn fresh(&self, mono_ms: u64) -> bool {
        let heard = locked(&self.kept).get(&self.app).and_then(|place| place.heard_ms);
        heard.is_some_and(|heard| mono_ms.saturating_sub(heard) <= GRANTS_ASK_AHEAD.value().0)
    }

    /// What this life has adopted, if it has adopted anything.
    fn adopted(&self) -> Option<AdoptedGrants> {
        locked(&self.kept)
            .get(&self.app)
            .and_then(|place| place.adopted.clone())
    }

    /// What came of an ask of the control actor sent at `asked_ms` on the node's monotonic clock: what is no older than
    /// what this life holds is what it decides under from here on, by the kernel's rule ([`AdoptedGrants::heard`]), its
    /// window counted from when that ask was sent, which bounds how stale it is however long its answer took (the lead's
    /// ruling on decision 200), and whatever asked, each start that waited for any goes on (S-CLUSTER-03), woken once the
    /// place is let go. Every wait here is woken at an ask's end whatever it came to, adopted or not: a caller's request
    /// that waits for grants heard within their window waits one window at most, and looks at its clock again only when
    /// woken (DST-FINDINGS 248), and a start woken with none adopted looks, finds none, and waits again.
    fn heard(&self, reply: Option<&[u8]>, asked_ms: u64) {
        let starts = self.change(|place| {
            if AdoptedGrants::heard(reply, &mut place.adopted) {
                place.heard_ms = place.heard_ms.max(Some(asked_ms));
            }
            std::mem::take(&mut place.starts)
        });
        starts.into_iter().for_each(|(_, waker)| waker.wake());
    }

    /// A start of one of this app's actors waits for any to be adopted. Each is kept once, by its actor, however often it
    /// looks, with the waker of its latest look.
    fn wake_when_adopted(&self, start: &str, waker: &Waker) {
        self.change(|place| match place.starts.iter_mut().find(|(one, _)| one == start) {
            Some((_, kept)) => kept.clone_from(waker),
            None => place.starts.push((start.to_owned(), waker.clone())),
        });
    }

    /// The start of the actor under `start` ended before any was adopted (the runtime's limit on a hook, a fence, a
    /// let-go), so it alone is kept no more.
    fn stop_waking(&self, start: &str) {
        self.change(|place| place.starts.retain(|(one, _)| one != start));
    }

    /// A run of a machine of this app is to decide: its node's program looks at its next turn whether to ask for the app's
    /// grants ([`NodeGrants::wanted`]), since this is it being asked, and asks if this life has adopted none or last heard
    /// them [`GRANTS_ASK_AHEAD`] or more ago (`wanted_now`), so a node no front of its own asks of still hears them again,
    /// before their window ends. The place is
    /// marked first and the life after, so a turn that finds the life's mark finds the place's.
    fn want(&self) {
        self.change(|place| place.wanted = true);
        self.wanting.store(true, Ordering::Release);
    }
}

/// One life of a node's following of one app's grants. It dies with the process, and all it keeps is where its node keeps
/// them, when to ask next, and whether this life has confirmed a commit of the control actor. It is the node program's,
/// as is its time to ask: the kernel holds no period (decision 157 (13)).
#[derive(Debug)]
pub struct FollowedGrants {
    control: String,
    held: GrantsHere,
    next_ask_ms: AtomicU64,
    /// This life of the node has confirmed a commit of the control actor, as only its holder does, so it holds it or
    /// has held it. Every clone of it shares it, so a commit one thread of a node's program
    /// hears reaches what another asks before a request.
    confirmed_here: Arc<AtomicBool>,
    /// The request this following was last asked for at the door, by its span: a request asks its app's grants once,
    /// before the first of its asks through the door, not before each (`first_for`).
    asked_for: Mutex<Option<SpanId>>,
}

impl FollowedGrants {
    /// A life of a node that follows the control actor under this name, into this place, and has asked nothing yet.
    fn of(control: String, held: GrantsHere) -> Self {
        Self {
            control,
            held,
            next_ask_ms: AtomicU64::new(0),
            confirmed_here: Arc::new(AtomicBool::new(false)),
            asked_for: Mutex::new(None),
        }
    }

    /// The name the runtime holds that control actor under.
    pub fn control(&self) -> &str {
        &self.control
    }

    /// Whether this following's time to ask has come; if it has, the next one counts from now. Of threads that look at
    /// once, one takes the ask.
    fn due(&self, now_ms: u64) -> bool {
        let next_ms = self.next_ask_ms.load(Ordering::Relaxed);
        let again_ms = now_ms.saturating_add(GRANTS_ASK_AGAIN.value().0);
        now_ms >= next_ms
            && self
                .next_ask_ms
                .compare_exchange(next_ms, again_ms, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
    }

    /// Whether the request with this span has not had this following asked before yet; from now on it has. A request
    /// asks its app's grants once, before the first of its asks through the door, as the node asked before each request
    /// until task t-v2-node-arniops-list-stall: a move asks its app's control actor for the pointer and then its record,
    /// and an authorize asks each actor it names, and the node that holds the control actor asks it whatever the time
    /// (review a Forum post). An ask with no request behind it is always a first. Two requests at once may each
    /// take the other's place here, which asks once more, never once less.
    fn first_for(&self, request: Option<SpanId>) -> bool {
        let Some(request) = request else {
            return true;
        };
        let mut last = self.asked_for.lock().unwrap_or_else(PoisonError::into_inner);
        if *last == Some(request) {
            return false;
        }
        *last = Some(request);
        true
    }

    /// What to ask that control actor, whatever the time, for a program that has heard its log has moved: the kernel's one
    /// way to ask ([`AdoptedGrants::ask`]).
    pub fn ask(&self) -> Option<Vec<u8>> {
        AdoptedGrants::ask()
    }

    /// This life of the node has heard the control actor's log confirm a commit, which only its holder hears. From now
    /// on [`FollowedGrants::before_a_request`] asks it before each request to its app, at that request's first ask through
    /// the door.
    pub fn confirmed_here(&self) {
        self.confirmed_here.store(true, Ordering::Release);
    }

    /// What to ask that control actor before this node decides a caller's request, if anything. A node that has
    /// confirmed a commit of it asks every time, since what it decides must be under its own latest commit, and the
    /// caller who heard that commit answered asks only after it was confirmed (S-POLICY-04, DST findings 179). Any other
    /// node asks once `GRANTS_ASK_AGAIN` has passed since this following last asked, whether or not a machine here has
    /// needed the grants (S-POLICY-04's window, decision 178; DST findings 181). The node that decides the request may be
    /// another, its actor's holder. An ask with no answer leaves the older grants in place, but the window counts from the
    /// ask of the last answer adopted (decision 210), so past it no caller's request is decided under them (DST-FINDINGS
    /// 209).
    pub fn before_a_request(&self, now_ms: u64) -> Option<Vec<u8>> {
        (self.confirmed_here.load(Ordering::Acquire) || self.due(now_ms))
            .then(|| self.ask())
            .flatten()
    }

    /// What came of an ask sent at `asked_ms` on the node's monotonic clock. What is no older than what it holds is what
    /// it decides under from here on, and an ask that found no answer changes nothing, with the next one on its way.
    pub fn heard(&self, reply: Option<&[u8]>, asked_ms: u64) {
        self.held.heard(reply, asked_ms);
    }
}

/// The same following, for another thread of a node's program. Each keeps its own time to ask, and all of them know
/// whether this life has confirmed a commit of the control actor.
impl Clone for FollowedGrants {
    fn clone(&self) -> Self {
        Self {
            control: self.control.clone(),
            held: self.held.clone(),
            next_ask_ms: AtomicU64::new(0),
            confirmed_here: Arc::clone(&self.confirmed_here),
            asked_for: Mutex::new(None),
        }
    }
}

/// One ask a life is to send to an app's control actor: that actor's name, as the runtime holds it, and what to ask it;
/// and whether a mark sent it ([`NodeGrants::wanted`]), the one ask of its app whose end lets the next mark's go.
#[derive(Clone, Debug)]
pub struct GrantsAsk {
    pub control: String,
    pub body: Vec<u8>,
    app: ScopeHandle<AppScope>,
    marked: bool,
}

impl GrantsAsk {
    /// This ask of this app's control actor, by the name the runtime holds it under, and whether a mark sent it.
    fn of(app: &ScopeHandle<AppScope>, body: Vec<u8>, marked: bool) -> Self {
        Self {
            control: control_of(app),
            body,
            app: app.clone(),
            marked,
        }
    }
}

/// The name the runtime holds this app's control actor under.
fn control_of(app: &ScopeHandle<AppScope>) -> String {
    format!("{}{CONTROL_ACTOR}", app.app_key_prefix())
}

/// The app this actor is of, if it is of one.
fn app_of(actor: &RunningScope) -> Option<ScopeHandle<AppScope>> {
    match actor {
        RunningScope::Actor(held) => Some(held.app()),
        RunningScope::PlatformLog(_) => None,
    }
}

/// Is this actor its app's control actor: is its name, as the runtime holds it, its app's control actor's?
fn is_control(actor: &RunningScope) -> bool {
    matches!(actor, RunningScope::Actor(held) if held.runtime_name() == control_of(&held.app()))
}

/// One life of a node's following of its apps' grants. Each clone is the same following, for another thread of the
/// node's program or a machine of one of its apps: the same places, each clone keeping its own time to ask of the apps
/// it was started with. A new life makes a new one, holding nothing.
#[derive(Clone)]
pub struct NodeGrants {
    kept: Arc<Mutex<ScopedMap<Place>>>,
    /// The apps this life was started with whose policy reads a grant, each with its following.
    started: Vec<(ScopeHandle<AppScope>, FollowedGrants)>,
    /// Every app this life was started with, whether or not its initial bundle read grants, so an upgrade that adds
    /// roles or groups on an `--app` node without `--stores` still adopts its grants.
    held: Vec<ScopeHandle<AppScope>>,
    /// The apps it finds in its store as it runs (or started apps whose upgraded bundle began reading grants), each
    /// with its following.
    found: Arc<Mutex<ScopedMap<Found>>>,
    finds: bool,
    /// Some machine here has wanted its app's grants since [`NodeGrants::wanted`] last looked.
    wanting: Arc<AtomicBool>,
}

impl Default for NodeGrants {
    fn default() -> Self {
        Self {
            kept: Arc::new(Mutex::new(ScopedMap::new())),
            started: Vec::new(),
            held: Vec::new(),
            found: Arc::new(Mutex::new(ScopedMap::new())),
            finds: false,
            wanting: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl fmt::Debug for NodeGrants {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodeGrants")
            .field("started", &self.started.len())
            .field("finds", &self.finds)
            .finish_non_exhaustive()
    }
}

impl NodeGrants {
    /// A life that follows only the apps it is started with.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A life that also follows the grants of each app it finds in its store as it runs.
    #[must_use]
    pub fn finding_others() -> Self {
        Self {
            finds: true,
            ..Self::default()
        }
    }

    /// This app's place here.
    fn place(&self, app: &ScopeHandle<AppScope>) -> GrantsHere {
        GrantsHere {
            kept: Arc::clone(&self.kept),
            app: app.clone(),
            wanting: Arc::clone(&self.wanting),
        }
    }

    /// This app's place here, kept from now on: from a life's start its grants are needed, so its node asks again once
    /// its time has come (decision 141), and each machine of the app here is handed what it holds.
    fn kept_from_now(&self, app: &ScopeHandle<AppScope>) -> GrantsHere {
        let here = self.place(app);
        here.change(|_| ());
        here
    }

    /// Whether this life was started with this app.
    fn started_with(&self, app: &ScopeHandle<AppScope>) -> bool {
        let prefix = app.app_key_prefix();
        self.started.iter().any(|(one, _)| one.app_key_prefix() == prefix)
    }

    /// Whether this life was started with this app (whether or not its initial bundle read grants).
    fn held_with(&self, app: &ScopeHandle<AppScope>) -> bool {
        let prefix = app.app_key_prefix();
        self.held.iter().any(|one| one.app_key_prefix() == prefix)
    }

    /// This life starts with this bundle of this app. One whose policy reads a grant decides under what this life adopts
    /// of that app's control actor's log, and is followed from here on.
    #[must_use]
    pub fn hold(&mut self, app: &ScopeHandle<AppScope>, bundle: HeldBundle) -> HeldBundle {
        if !self.held_with(app) {
            self.held.push(app.clone());
        }
        if !bundle.reads_grants() {
            return bundle;
        }
        let here = self.kept_from_now(app);
        if !self.started_with(app) {
            let followed = FollowedGrants::of(control_of(app), here);
            self.started.push((app.clone(), followed));
        }
        bundle.deciding_by_its_grants()
    }

    /// How each machine of an app this life follows gets what it holds of that app's grants before each run, an app it
    /// was started with and one it finds in its store as it runs if it finds any, which its node's program hands its host.
    #[must_use]
    pub fn follower(&self) -> Box<dyn FollowsGrants> {
        Box::new(self.clone())
    }

    /// This app's place among those this life finds as it runs, and its following, from now on if it had none.
    fn found_place(&self, app: &ScopeHandle<AppScope>) -> GrantsHere {
        let here = self.kept_from_now(app);
        let mut found = locked(&self.found);
        if found.get(app).is_none() {
            let followed = FollowedGrants::of(control_of(app), here.clone());
            found.insert(app, Found { followed });
        }
        here
    }

    /// The followings of the apps this life was started with, for what its program asks at its start: each is the same
    /// place, with its own time to ask.
    #[must_use]
    pub fn started(&self) -> Vec<FollowedGrants> {
        self.started.iter().map(|(_, followed)| followed.clone()).collect()
    }

    /// What to ask now that this actor has confirmed a commit on this node: if it is the control actor of an app this
    /// life follows, that log may have moved, so it is asked again, whatever the time; and if it is the control actor of
    /// an app this life finds as it runs and has no place for yet, that app has one from this commit.
    #[must_use]
    pub fn on_commit(&self, actor: &RunningScope) -> Vec<GrantsAsk> {
        let Some(app) = app_of(actor).filter(|_| is_control(actor)) else {
            return Vec::new();
        };
        let control = control_of(&app);
        if self.started_with(&app) {
            let followings = self.started.iter().map(|(_, followed)| followed);
            let asked = asks_on_a_commit(followings, &control);
            return asked
                .into_iter()
                .map(|(_, body)| GrantsAsk::of(&app, body, false))
                .collect();
        }
        let known_found = locked(&self.found).get(&app).is_some();
        if !self.finds && !known_found {
            return Vec::new();
        }
        if self.finds {
            self.found_place(&app);
        }
        let body = locked(&self.found).get(&app).and_then(|one| one.followed.ask());
        body.map(|body| GrantsAsk::of(&app, body, false)).into_iter().collect()
    }

    /// What to ask before asking this actor anything for a caller, at this time on the node's clock: its own app's
    /// control actor, if anything, and never another app's, so one app's slow or unreachable control actor holds up no
    /// other app's request (S-POLICY-04: a node "asks that control actor again before deciding one", one of that app's;
    /// S-TENANT-05; task t-v2-node-arniops-list-stall, where the production node's node asked every app it was started with before every
    /// request, and each request to every app waited out Arni Ops' 65 s). Its app is asked at most once for a request,
    /// at the first of its asks, `request` being that request's span (`FollowedGrants::first_for`; none, for an ask
    /// with no request behind it). An app this life was started with is asked whatever the time once this life has
    /// confirmed a commit of its control actor, and otherwise once its time to ask again has come ([`FollowedGrants::before_a_request`]). An app this life found as it ran is asked if this life has
    /// heard nothing of it yet, or its time to ask again has come. An actor of such an app, but its control actor, gives
    /// the app its place here on the first ask of it in a life, so this node asks that control actor and the request
    /// waits for its answer (S-POLICY-04, S-CLUSTER-03). That fills this node's place alone: a machine of the app that
    /// another node holds decides under that node's.
    #[must_use]
    pub fn before_asking(&self, actor: &RunningScope, now_ms: u64, request: Option<SpanId>) -> Option<GrantsAsk> {
        let app = app_of(actor)?;
        let prefix = app.app_key_prefix();
        if let Some((app, followed)) = self.started.iter().find(|(one, _)| one.app_key_prefix() == prefix) {
            if !followed.first_for(request) {
                return None;
            }
            let (_, body) = asks_before_a_request([followed], std::iter::empty(), now_ms)
                .into_iter()
                .next()?;
            return Some(GrantsAsk::of(app, body, false));
        }
        if self.finds && !is_control(actor) {
            self.found_place(&app);
        }
        let unheard = self.place(&app).adopted().is_none();
        let found = locked(&self.found);
        let one = &found.get(&app)?.followed;
        if !one.first_for(request) {
            return None;
        }
        let (due, unheard): (Vec<&FollowedGrants>, Vec<&FollowedGrants>) = if unheard {
            (vec![], vec![one])
        } else {
            (vec![one], vec![])
        };
        let (_, body) = asks_before_a_request(due, unheard, now_ms).into_iter().next()?;
        Some(GrantsAsk::of(&app, body, false))
    }

    /// Whether this node's own ask of this actor waits for its app's grants, by this reading of its monotonic clock: it
    /// does while this life has adopted none of them or sent the ask of what it adopted [`GRANTS_ASK_AHEAD`] or more ago,
    /// and each look while it does marks the app wanted, so the node program's next turn asks its control actor
    /// ([`NodeGrants::wanted`]), at most one such ask out at a time. S-POLICY-04: a node "asks that control actor again
    /// before deciding one once 10 s have passed since it last asked". A request at the request handler asks first
    /// ([`NodeGrants::before_asking`]); the node's own asks, an index's passes and its
    /// outside work's, come with no caller at any request handler, so without this a pass's first ask after a quiet longer than
    /// the window found the grants past it and was refused before its key though the control actor was up
    /// (DST-FINDINGS 247). It goes by the window alone, never asking before every ask as a node that holds the control
    /// actor does before a caller's request (DST findings 179, which is about what a caller who heard a grant change
    /// answered reads next: the node's own work has no such caller). The control actor decides under its own log and
    /// waits for nothing; an app this life neither started with nor finds has no grants here to wait for.
    #[must_use]
    pub fn waits_before_its_own_ask(&self, actor: &RunningScope, mono_ms: u64) -> bool {
        let Some(app) = app_of(actor).filter(|_| !is_control(actor)) else {
            return false;
        };
        let here = if self.started_with(&app) {
            self.place(&app)
        } else if self.finds {
            self.found_place(&app)
        } else if locked(&self.found).get(&app).is_some() {
            self.place(&app)
        } else {
            return false;
        };
        if here.adopted().is_some() && here.fresh(mono_ms) {
            return false;
        }
        here.want();
        true
    }

    /// What to ask now, by this reading of the node's monotonic clock, because a machine of an app here was asked
    /// something to decide, having adopted none of that app's grants, or none heard within [`GRANTS_ASK_AHEAD`], before
    /// their window ends (DST-FINDINGS 209): a start's ask that was lost, or one never answered, leaves a life so, and so does a cut from
    /// the control actor, and only an ask brings it out. Each such app is asked at most once for each time a machine
    /// wanted its grants with none adopted or none fresh, which is the node asking as it is asked (S-WORK-04),
    /// never on a clock. A node's program looks at this at each turn of its pointers, and the simulator at each node's
    /// grants turn (DST-FINDINGS 161).
    ///
    /// An app this life found as it ran is looked for among `held`, the actors this node holds, each through the scope parser
    /// from the name its runtime holds it under, which the program lists only when some machine here has wanted its
    /// grants: the machine that wanted them is one of its actors', and its place is kept by its app, so only an actor of
    /// it reaches it. A node may hold such an app's actors with no caller ever asking through its own request handler, as each other
    /// node's request handler hands its callers' requests on to the holder, and nothing else here would ask for it there. The mark
    /// is taken before the list is read, so a list that misses the actor, as serve's does when its runtime's look doesn't
    /// answer in time or the actor was let go by then, leaves that app to its machine's next need, which a caller asking
    /// again or a timer's move brings: a turn never looks again on its own.
    ///
    /// `waiting` is looked through with `held`, read after the mark as `held` is: each actor whose start waits for its
    /// app's grants, which the node's board names ([`crate::pointers::waits_for_grants`]) and the program mints through
    /// the scope parser as it does `held`, since a start that waits may be one the runtime doesn't list as held yet. Such an
    /// app is asked once for each time a start found it so, as any other is, and whatever adopts the answer wakes that
    /// start. At most one ask a mark sends is out for an app at a time; the request handler's and a commit's own asks are apart.
    #[must_use]
    pub fn wanted(
        &self,
        mono_ms: u64,
        held: impl FnOnce() -> Vec<RunningScope>,
        waiting: impl FnOnce() -> Vec<RunningScope>,
    ) -> Vec<GrantsAsk> {
        let mut asks: Vec<GrantsAsk> = self
            .started
            .iter()
            .filter_map(|(app, followed)| {
                let body = followed.ask()?;
                let wanted = self.place(app).wanted_now(mono_ms);
                wanted.then(|| GrantsAsk::of(app, body, true))
            })
            .collect();
        let has_found = self.finds || !self.held.is_empty();
        if !has_found || !self.wanting.swap(false, Ordering::Acquire) {
            return asks;
        }
        let mut looked = BTreeSet::new();
        for app in &self.held {
            if self.started_with(app) || !looked.insert(app.app_key_prefix()) {
                continue;
            }
            let Some(body) = locked(&self.found).get(app).and_then(|one| one.followed.ask()) else {
                continue;
            };
            if self.place(app).wanted_now(mono_ms) {
                asks.push(GrantsAsk::of(app, body, true));
            }
        }
        if !self.finds {
            return asks;
        }
        for actor in held().into_iter().chain(waiting()) {
            let Some(app) = app_of(&actor).filter(|app| !self.started_with(app)) else {
                continue;
            };
            if !looked.insert(app.app_key_prefix()) {
                continue;
            }
            // Only an app this life found has a following here, so no other app gets a place by being looked for.
            let Some(body) = locked(&self.found).get(&app).and_then(|one| one.followed.ask()) else {
                continue;
            };
            if self.place(&app).wanted_now(mono_ms) {
                asks.push(GrantsAsk::of(&app, body, true));
            }
        }
        asks
    }

    /// What came of this ask, sent at `asked_ms` on the node's monotonic clock: no answer changes nothing, and what is no
    /// older than what this life holds is what it decides under from here on, its window counted from that send. Says
    /// whether the control actor answered with its grants. The end of the ask a mark sent lets its app's next one go, and
    /// if a mark was kept while it was out and still none is adopted, the program is to look again at its next turn: that
    /// mark asks once more, as it would have had no ask been out.
    pub fn heard(&self, ask: &GrantsAsk, reply: Option<&[u8]>, asked_ms: u64) -> bool {
        let prefix = ask.app.app_key_prefix();
        for (_, followed) in self.started.iter().filter(|(app, _)| app.app_key_prefix() == prefix) {
            followed.heard(reply, asked_ms);
        }
        if let Some(one) = locked(&self.found).get(&ask.app) {
            one.followed.heard(reply, asked_ms);
        }
        if ask.marked {
            let kept = self.place(&ask.app).change(|place| {
                place.asking = false;
                place.wanted && place.adopted.is_none()
            });
            if kept {
                self.wanting.store(true, Ordering::Release);
            }
        }
        let told = reply.and_then(|reply| ControlReply::from_bytes(reply).ok());
        matches!(told, Some(ControlReply::Grants { .. }))
    }
}

impl NodeGrants {
    /// Whether this actor's start waits for its app's grants and nothing has woken it: whatever drives the node holds
    /// back a wake of it till then, as a production waker does not fire (the simulator's executor wakes by its schedule).
    #[must_use]
    pub fn holds_a_start_of(&self, actor: &RunningScope) -> bool {
        match actor {
            RunningScope::Actor(held) => self.place(&held.app()).holds_the_start(&held.runtime_name()),
            RunningScope::PlatformLog(_) => false,
        }
    }
}

impl FollowsGrants for NodeGrants {
    /// An app this life was started with has its place from the start; one it finds as it runs has its place, and its
    /// following, from the first machine of it that decides by its grants, if this life finds any.
    fn of_app(&self, app: &ScopeHandle<AppScope>, wants: bool) -> Option<Option<AdoptedGrants>> {
        if (self.finds || self.held_with(app)) && !self.started_with(app) {
            self.found_place(app);
        }
        let adopted = locked(&self.kept).get(app).map(|place| place.adopted.clone())?;
        if wants {
            self.place(app).want();
        }
        Some(adopted)
    }
    fn in_window(&self, app: &ScopeHandle<AppScope>, mono_ms: u64) -> bool {
        self.place(app).in_window(mono_ms)
    }
    fn wake_when_adopted(&self, app: &ScopeHandle<AppScope>, start: &str, waker: &Waker) {
        self.place(app).wake_when_adopted(start, waker);
    }
    fn stop_waking(&self, app: &ScopeHandle<AppScope>, start: &str) {
        self.place(app).stop_waking(start);
    }
}
