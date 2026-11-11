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
//!   store as it runs has a place here from its control actor's first commit on this node, or from the first machine of
//!   that app that needs its grants.
//! - Before what a caller asks, each app it was started with whose time to ask again has come
//!   ([`NodeGrants::before_a_request`]), and, for an actor of an app it found, that app, if it has heard nothing of it yet
//!   or its time to ask again has come ([`NodeGrants::before_asking`]). Each app's grants are needed from a life's start
//!   (decision 141), so a node that doesn't hold an app's control actor hears a change within `GRANTS_ASK_AGAIN` of what
//!   it is next asked, which decision 178 names as S-POLICY-04's window until the barrier (S-CLUSTER-01).
//! - When a machine of an app it was started with is asked something while this life has adopted none of its grants, as
//!   after a start's ask that was lost, at once ([`NodeGrants::wanted`], DST-FINDINGS 161).
//!
//! It never asks on a clock alone: a node asks as it is asked (S-WORK-04, decision 177).

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use temper_kernel::control::{CONTROL_ACTOR, ControlReply};
use temper_kernel::grants::{AdoptedGrants, FollowedGrants, HeldGrants};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, Scoped, ScopedMap};
use temper_kernel::served::HeldBundle;

use crate::FollowsGrants;
use crate::program::{asks_before_a_request, asks_on_a_commit};

/// What one life holds of one app's grants: what it has adopted, whether a machine here has needed them, and whether one
/// was asked something since with none adopted.
#[derive(Debug, Default)]
struct Place {
    adopted: Option<AdoptedGrants>,
    needed: bool,
    wanted: bool,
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

    /// Whether a machine asked something found none adopted since this was last looked at: what it looks at ends.
    fn wanted_now(&self) -> bool {
        self.change(|place| std::mem::take(&mut place.wanted) && place.adopted.is_none())
    }
}

impl HeldGrants for GrantsHere {
    fn again(&self) -> Box<dyn HeldGrants> {
        Box::new(self.clone())
    }
    fn adopted(&self) -> Option<AdoptedGrants> {
        locked(&self.kept)
            .get(&self.app)
            .and_then(|place| place.adopted.clone())
    }
    fn adopt(&self, grants: AdoptedGrants) {
        self.change(|place| place.adopted = Some(grants));
    }
    /// A machine of this app was asked something: from now on this life needs the app's grants, and if it has adopted
    /// none, its node is to ask for them now ([`NodeGrants::wanted`]), since this is it being asked.
    fn need(&self) {
        self.change(|place| {
            place.needed = true;
            place.wanted |= place.adopted.is_none();
        });
    }
    fn needed(&self) -> bool {
        locked(&self.kept).get(&self.app).is_some_and(|place| place.needed)
    }
}

/// One ask a life is to send to an app's control actor: that actor's name, as the runtime holds it, and what to ask it.
#[derive(Clone, Debug)]
pub struct GrantsAsk {
    pub control: String,
    pub body: Vec<u8>,
    app: ScopeHandle<AppScope>,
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
pub struct NodeGrants {
    kept: Arc<Mutex<ScopedMap<Place>>>,
    /// The apps this life was started with whose policy reads a grant, each with its following.
    started: Vec<(ScopeHandle<AppScope>, FollowedGrants)>,
    /// The apps it finds in its store as it runs, each with its following.
    found: Arc<Mutex<ScopedMap<Found>>>,
    finds: bool,
}

impl Clone for NodeGrants {
    fn clone(&self) -> Self {
        let started = self.started.iter();
        Self {
            kept: Arc::clone(&self.kept),
            started: started.map(|(app, followed)| (app.clone(), followed.again())).collect(),
            found: Arc::clone(&self.found),
            finds: self.finds,
        }
    }
}

impl Default for NodeGrants {
    fn default() -> Self {
        Self {
            kept: Arc::new(Mutex::new(ScopedMap::new())),
            started: Vec::new(),
            found: Arc::new(Mutex::new(ScopedMap::new())),
            finds: false,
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
        }
    }

    /// This app's place here, needed from a life's start, so its node asks again once its time has come (decision 141).
    fn needed_from_the_start(&self, app: &ScopeHandle<AppScope>) -> GrantsHere {
        let here = self.place(app);
        here.change(|place| place.needed = true);
        here
    }

    /// Whether this life was started with this app.
    fn started_with(&self, app: &ScopeHandle<AppScope>) -> bool {
        let prefix = app.app_key_prefix();
        self.started.iter().any(|(one, _)| one.app_key_prefix() == prefix)
    }

    /// This life starts with this bundle of this app. One whose policy reads a grant decides under what this life adopts
    /// of that app's control actor's log, and is followed from here on.
    #[must_use]
    pub fn hold(&mut self, app: &ScopeHandle<AppScope>, bundle: HeldBundle) -> HeldBundle {
        if !bundle.reads_grants() {
            return bundle;
        }
        let here = self.needed_from_the_start(app);
        if !self.started_with(app) {
            let followed = FollowedGrants::of(control_of(app), here.again());
            self.started.push((app.clone(), followed));
        }
        bundle.deciding_under(Box::new(here))
    }

    /// How a machine of an app this life finds in its store gets its place here, if this life finds any.
    #[must_use]
    pub fn follower(&self) -> Option<Box<dyn FollowsGrants>> {
        if !self.finds {
            return None;
        }
        let follower: Box<dyn FollowsGrants> = Box::new(self.clone());
        Some(follower)
    }

    /// This app's place among those this life finds as it runs, and its following, from now on if it had none.
    fn found_place(&self, app: &ScopeHandle<AppScope>) -> GrantsHere {
        let here = self.needed_from_the_start(app);
        let mut found = locked(&self.found);
        if found.get(app).is_none() {
            let followed = FollowedGrants::of(control_of(app), here.again());
            found.insert(app, Found { followed });
        }
        here
    }

    /// The followings of the apps this life was started with, for what its program asks at its start: each is the same
    /// place, with its own time to ask.
    #[must_use]
    pub fn started(&self) -> Vec<FollowedGrants> {
        self.started.iter().map(|(_, followed)| followed.again()).collect()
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
                .map(|(_, body)| GrantsAsk {
                    control: control.clone(),
                    body,
                    app: app.clone(),
                })
                .collect();
        }
        if !self.finds {
            return Vec::new();
        }
        self.found_place(&app);
        let body = locked(&self.found).get(&app).and_then(|one| one.followed.ask());
        body.map(|body| GrantsAsk { control, body, app }).into_iter().collect()
    }

    /// What to ask before answering what a caller asks, at this time on the node's clock: each app it was started with
    /// whose time to ask again has come.
    #[must_use]
    pub fn before_a_request(&self, now_ms: u64) -> Vec<GrantsAsk> {
        let followings = self.started.iter().map(|(_, followed)| followed);
        let due = asks_before_a_request(followings, std::iter::empty(), now_ms);
        due.into_iter()
            .filter_map(|(one, body)| {
                let (app, _) = self
                    .started
                    .iter()
                    .find(|(_, followed)| followed.control() == one.control())?;
                Some(GrantsAsk {
                    control: one.control().to_owned(),
                    body,
                    app: app.clone(),
                })
            })
            .collect()
    }

    /// What to ask before asking this actor anything for a caller, at this time on the node's clock, if its app is one
    /// this life found as it ran: that app's control actor, if this life has heard nothing of it yet, or its time to ask
    /// again has come.
    #[must_use]
    pub fn before_asking(&self, actor: &RunningScope, now_ms: u64) -> Option<GrantsAsk> {
        let app = app_of(actor).filter(|app| !self.started_with(app))?;
        let unheard = self.place(&app).adopted().is_none();
        let found = locked(&self.found);
        let one = &found.get(&app)?.followed;
        let (due, unheard): (Vec<&FollowedGrants>, Vec<&FollowedGrants>) = if unheard {
            (vec![], vec![one])
        } else {
            (vec![one], vec![])
        };
        let (_, body) = asks_before_a_request(due, unheard, now_ms).into_iter().next()?;
        Some(GrantsAsk {
            control: control_of(&app),
            body,
            app,
        })
    }

    /// What to ask now because a machine of an app this life was started with was asked something it couldn't decide,
    /// having adopted none of that app's grants: a start's ask that was lost, or one never answered, leaves a life so, and
    /// only an ask brings it out. Each such app is asked once for each time a machine found it so, which is the node
    /// asking as it is asked (S-WORK-04), never on a clock. A node's program looks at this at each turn of its pointers,
    /// and the simulator at each node's grants turn (DST-FINDINGS 161).
    #[must_use]
    pub fn wanted(&self) -> Vec<GrantsAsk> {
        let wanted = self.started.iter().filter(|(app, _)| self.place(app).wanted_now());
        wanted
            .filter_map(|(app, followed)| {
                Some(GrantsAsk {
                    control: followed.control().to_owned(),
                    body: followed.ask()?,
                    app: app.clone(),
                })
            })
            .collect()
    }

    /// What came of this ask: no answer changes nothing, and what is no older than what this life holds is what it
    /// decides under from here on. Says whether the control actor answered with its grants.
    pub fn heard(&self, ask: &GrantsAsk, reply: Option<&[u8]>) -> bool {
        let prefix = ask.app.app_key_prefix();
        for (_, followed) in self.started.iter().filter(|(app, _)| app.app_key_prefix() == prefix) {
            followed.heard(reply);
        }
        if let Some(one) = locked(&self.found).get(&ask.app) {
            one.followed.heard(reply);
        }
        let told = reply.and_then(|reply| ControlReply::from_bytes(reply).ok());
        matches!(told, Some(ControlReply::Grants { .. }))
    }
}

impl FollowsGrants for NodeGrants {
    fn of_app(&self, app: &ScopeHandle<AppScope>) -> Option<Box<dyn HeldGrants>> {
        if !self.finds {
            return None;
        }
        let here: Box<dyn HeldGrants> = Box::new(self.found_place(app));
        Some(here)
    }
}
