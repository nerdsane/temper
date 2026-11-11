//! One life of a node's following of its apps' grants (S-POLICY-03, S-POLICY-04): where it keeps what it has adopted of
//! each app's grants, which every machine of that app on it decides under, and what it asks that app's control actor and
//! when, by the rules [`crate::program`] holds. `temper-serve` and the simulator both run this one following, so neither
//! keeps its own copy of where an app's grants are kept or of when to ask. Nothing here asks anything: it says what to ask,
//! and adopts what came back, and a node's program sends each ask by its own way of asking an actor.
//!
//! - At a life's start, each app it was started with whose policy reads a grant ([`NodeGrants::started`], which
//!   [`crate::program::node_program`] asks).
//! - On each commit of an app's control actor the node confirms ([`NodeGrants::on_commit`]). An app the node finds in its
//!   store as it runs has a place here from its control actor's first commit on this node, or from the first machine of
//!   that app that needs its grants.
//! - Before what a caller asks, each app it was started with once `GRANTS_ASK_AGAIN` has passed since it last asked, and
//!   each app it found that it has heard nothing of yet ([`NodeGrants::before_a_request`]). Each app's grants are needed
//!   from a life's start (decision 141), so a node that doesn't hold an app's control actor hears a change within that
//!   bound of what it is next asked, which decision 178 names as S-POLICY-04's window until the barrier (S-CLUSTER-01).
//! - When a machine of an app is asked something while this life has adopted none of its grants, as after a start's ask
//!   that was lost, at once ([`NodeGrants::wanted`], DST-FINDINGS 161).
//!
//! It never asks on a clock alone: a node asks as it is asked (S-WORK-04, decision 177).

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use temper_kernel::control::{CONTROL_ACTOR, ControlReply};
use temper_kernel::grants::{AdoptedGrants, FollowedGrants, HeldGrants};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle};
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

fn locked<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where one life of a node keeps what it has adopted of one app's grants, which every machine of that app on it reads.
#[derive(Clone, Debug, Default)]
pub struct GrantsHere(Arc<Mutex<Place>>);

impl HeldGrants for GrantsHere {
    fn again(&self) -> Box<dyn HeldGrants> {
        Box::new(self.clone())
    }
    fn adopted(&self) -> Option<AdoptedGrants> {
        locked(&self.0).adopted.clone()
    }
    fn adopt(&self, grants: AdoptedGrants) {
        locked(&self.0).adopted = Some(grants);
    }
    /// A machine of this app was asked something: from now on this life needs the app's grants, and if it has adopted
    /// none, its node is to ask for them now ([`NodeGrants::wanted`]), since this is it being asked.
    fn need(&self) {
        let mut place = locked(&self.0);
        place.needed = true;
        place.wanted |= place.adopted.is_none();
    }
    fn needed(&self) -> bool {
        locked(&self.0).needed
    }
}

impl GrantsHere {
    /// Needed from a life's start, so its node asks again once its time has come (decision 141).
    fn needed_from_the_start() -> Self {
        let here = Self::default();
        locked(&here.0).needed = true;
        here
    }

    /// Whether a machine asked something found none adopted since this was last looked at: what it looks at ends.
    fn wanted_now(&self) -> bool {
        let mut place = locked(&self.0);
        let wanted = std::mem::take(&mut place.wanted);
        wanted && place.adopted.is_none()
    }
}

/// One app this life follows: its control actor's name as the runtime holds it, where its grants are kept here, and
/// when it last asked.
#[derive(Debug)]
struct Following {
    here: GrantsHere,
    followed: FollowedGrants,
}

impl Following {
    fn of(control: String, here: GrantsHere) -> Self {
        Self {
            followed: FollowedGrants::of(control, here.again()),
            here,
        }
    }
}

/// One ask a life is to send to an app's control actor: that actor's name, as the runtime holds it, and what to ask it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantsAsk {
    pub control: String,
    pub body: Vec<u8>,
}

impl GrantsAsk {
    fn of((one, body): (&FollowedGrants, Vec<u8>)) -> Self {
        Self {
            control: one.control().to_owned(),
            body,
        }
    }
}

/// One life of a node's following of its apps' grants. Each clone is the same following, for another thread of the
/// node's program or a machine of one of its apps. A new life makes a new one, holding nothing.
#[derive(Clone, Default)]
pub struct NodeGrants {
    /// The apps this life was started with whose policy reads a grant.
    started: Arc<Mutex<Vec<Following>>>,
    /// The apps it found in its store as it ran, by the first commit of their control actor here or the first machine
    /// of them that needed their grants.
    found: Arc<Mutex<Vec<Following>>>,
    finds: bool,
}

impl fmt::Debug for NodeGrants {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodeGrants")
            .field("finds", &self.finds)
            .finish_non_exhaustive()
    }
}

/// The name the runtime holds this app's control actor under.
fn control_of(app: &ScopeHandle<AppScope>) -> String {
    format!("{}{CONTROL_ACTOR}", app.app_key_prefix())
}

/// This actor's app's control actor's name, if it is that control actor: the actor's name as the runtime holds it
/// compared with its app's control actor's.
fn as_a_control_actor(actor: &RunningScope) -> Option<String> {
    let RunningScope::Actor(held) = actor else {
        return None;
    };
    let control = control_of(&held.app());
    (held.runtime_name() == control).then_some(control)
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

    /// This life starts with this bundle of this app. One whose policy reads a grant decides under what this life adopts
    /// of that app's control actor's log, and is followed from here on.
    #[must_use]
    pub fn hold(&self, app: &ScopeHandle<AppScope>, bundle: HeldBundle) -> HeldBundle {
        if !bundle.reads_grants() {
            return bundle;
        }
        let control = control_of(app);
        let mut started = locked(&self.started);
        let here = match started.iter().find(|one| one.followed.control() == control) {
            Some(one) => one.here.clone(),
            None => {
                let here = GrantsHere::needed_from_the_start();
                started.push(Following::of(control, here.clone()));
                here
            }
        };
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

    /// Where this life keeps the grants of the app of this control actor, among those it finds as it runs, from now on if
    /// it kept nothing of it yet: one place for each app, whichever finds it first.
    fn found_place(&self, control: String) -> GrantsHere {
        let mut found = locked(&self.found);
        if let Some(one) = found.iter().find(|one| one.followed.control() == control) {
            return one.here.clone();
        }
        let here = GrantsHere::needed_from_the_start();
        found.push(Following::of(control, here.clone()));
        here
    }

    /// The followings of the apps this life was started with, for what its program asks at its start: each is the same
    /// place, with its own time to ask.
    #[must_use]
    pub fn started(&self) -> Vec<FollowedGrants> {
        locked(&self.started).iter().map(|one| one.followed.again()).collect()
    }

    /// What to ask now that this actor has confirmed a commit on this node: if it is the control actor of an app this
    /// life follows, that log may have moved, so it is asked again, whatever the time; and if it is the control actor of
    /// an app this life finds as it runs and has no place for yet, that app has one from this commit.
    #[must_use]
    pub fn on_commit(&self, actor: &RunningScope) -> Vec<GrantsAsk> {
        let Some(control) = as_a_control_actor(actor) else {
            return Vec::new();
        };
        let started = locked(&self.started);
        let followings = started.iter().map(|one| &one.followed);
        let mut asks: Vec<GrantsAsk> = asks_on_a_commit(followings, &control)
            .into_iter()
            .map(GrantsAsk::of)
            .collect();
        let was_started = started.iter().any(|one| one.followed.control() == control);
        drop(started);
        if self.finds && !was_started {
            self.found_place(control.clone());
            let found = locked(&self.found);
            let followings = found.iter().map(|one| &one.followed);
            asks.extend(asks_on_a_commit(followings, &control).into_iter().map(GrantsAsk::of));
        }
        asks
    }

    /// What to ask before answering what a caller asks, at this time on the node's clock: each app it was started with,
    /// or found and has heard from, whose time to ask again has come, and each app it found and has heard nothing of yet,
    /// whatever the time.
    #[must_use]
    pub fn before_a_request(&self, now_ms: u64) -> Vec<GrantsAsk> {
        let started = locked(&self.started);
        let found = locked(&self.found);
        let (unheard, heard): (Vec<&Following>, Vec<&Following>) =
            found.iter().partition(|one| one.here.adopted().is_none());
        let due = started.iter().chain(heard).map(|one| &one.followed);
        asks_before_a_request(due, unheard.into_iter().map(|one| &one.followed), now_ms)
            .into_iter()
            .map(GrantsAsk::of)
            .collect()
    }

    /// What to ask now because a machine here was asked something it couldn't decide, having adopted none of its app's
    /// grants: a start's ask that was lost, or one never answered, leaves a life so, and only an ask brings it out. Each
    /// such app is asked once for each time a machine found it so, which is the node asking as it is asked (S-WORK-04),
    /// never on a clock. A node's program looks at this at each turn of its pointers, and the simulator at each node's
    /// grants turn (DST-FINDINGS 161).
    #[must_use]
    pub fn wanted(&self) -> Vec<GrantsAsk> {
        let started = locked(&self.started);
        let found = locked(&self.found);
        let wanted = started.iter().chain(found.iter()).filter(|one| one.here.wanted_now());
        wanted
            .filter_map(|one| Some((&one.followed, one.followed.ask()?)))
            .map(GrantsAsk::of)
            .collect()
    }

    /// What came of this ask: no answer changes nothing, and what is no older than what this life holds is what it
    /// decides under from here on. Says whether the control actor answered with its grants.
    pub fn heard(&self, ask: &GrantsAsk, reply: Option<&[u8]>) -> bool {
        for held in [&self.started, &self.found] {
            let all = locked(held);
            for one in all.iter().filter(|one| one.followed.control() == ask.control) {
                one.followed.heard(reply);
            }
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
        let here: Box<dyn HeldGrants> = Box::new(self.found_place(control_of(app)));
        Some(here)
    }
}
