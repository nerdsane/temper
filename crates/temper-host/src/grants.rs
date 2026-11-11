//! One life of a node's following of its apps' grants (S-POLICY-03, S-POLICY-04): what it has adopted of each app's
//! grants, which every machine of that app on it decides under, and what it asks that app's control actor and when, by
//! the rules [`crate::program`] holds. `temper-serve` and the simulator both run this one following, so neither keeps
//! its own copy of when to ask or of what a place holds. Where a place is kept is each node's own ([`Kept`]: serve's over
//! temperd's `Latest`, the simulator's over its own lock), since this crate keeps nothing behind a lock of its own.
//! Nothing here asks anything: it says what to ask, and adopts what came back, and a node's program sends each ask by its
//! own way of asking an actor.
//!
//! - At a life's start, each app it was started with whose policy reads a grant ([`NodeGrants::started`], which
//!   [`crate::program::node_program`] asks).
//! - On each commit of an app's control actor the node confirms ([`NodeGrants::on_commit`]). An app the node finds in its
//!   store as it runs has a place here from its control actor's first commit on this node, or from the first machine of
//!   that app that needs its grants.
//! - Before what a caller asks, each app whose time to ask again has come, and each app it found that it has heard
//!   nothing of yet ([`NodeGrants::before_a_request`]). Each app's grants are needed from a life's start (decision 141),
//!   so a node that doesn't hold an app's control actor hears a change within `GRANTS_ASK_AGAIN` of what it is next
//!   asked, which decision 178 names as S-POLICY-04's window until the barrier (S-CLUSTER-01).
//! - When a machine of an app is asked something while this life has adopted none of its grants, as after a start's ask
//!   that was lost, at once ([`NodeGrants::wanted`], DST-FINDINGS 161).
//!
//! It never asks on a clock alone: a node asks as it is asked (S-WORK-04, decision 177).

use std::fmt;

use temper_kernel::control::{CONTROL_ACTOR, ControlReply};
use temper_kernel::grants::{AdoptedGrants, FollowedGrants, HeldGrants};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle};
use temper_kernel::served::HeldBundle;

use crate::FollowsGrants;
use crate::program::{asks_before_a_request, asks_on_a_commit};

/// Where a node keeps a value its threads share, by its own lock, as one step at a time: serve's is temperd's `Latest`,
/// the simulator's its own. Every clone is the same value.
pub trait Kept<T>: Clone + Default + fmt::Debug + Send + Sync + 'static {
    /// Reads and changes what it keeps as one step, so no other thread's change comes between.
    fn change<R>(&self, change: impl FnOnce(&mut T) -> R) -> R;
}

/// What one life holds of one app's grants: what it has adopted, whether a machine here has needed them, and whether one
/// was asked something since with none adopted.
#[derive(Clone, Debug, Default)]
pub struct Place {
    adopted: Option<AdoptedGrants>,
    needed: bool,
    wanted: bool,
}

/// Where one life of a node keeps what it has adopted of one app's grants, which every machine of that app on it reads.
#[derive(Clone, Debug, Default)]
pub struct GrantsHere<P>(P);

impl<P: Kept<Place>> HeldGrants for GrantsHere<P> {
    fn again(&self) -> Box<dyn HeldGrants> {
        Box::new(self.clone())
    }
    fn adopted(&self) -> Option<AdoptedGrants> {
        self.0.change(|place| place.adopted.clone())
    }
    fn adopt(&self, grants: AdoptedGrants) {
        self.0.change(|place| place.adopted = Some(grants));
    }
    /// A machine of this app was asked something: from now on this life needs the app's grants, and if it has adopted
    /// none, its node is to ask for them now ([`NodeGrants::wanted`]), since this is it being asked.
    fn need(&self) {
        self.0.change(|place| {
            place.needed = true;
            place.wanted |= place.adopted.is_none();
        });
    }
    fn needed(&self) -> bool {
        self.0.change(|place| place.needed)
    }
}

impl<P: Kept<Place>> GrantsHere<P> {
    /// Needed from a life's start, so its node asks again once its time has come (decision 141).
    fn needed_from_the_start() -> Self {
        let here = Self::default();
        here.0.change(|place| place.needed = true);
        here
    }

    /// Whether a machine asked something found none adopted since this was last looked at: what it looks at ends.
    fn wanted_now(&self) -> bool {
        self.0
            .change(|place| std::mem::take(&mut place.wanted) && place.adopted.is_none())
    }
}

/// One app this life follows: where its grants are kept here, and its following of that app's control actor, which
/// keeps when it last asked.
#[derive(Debug)]
pub struct Following<P> {
    here: GrantsHere<P>,
    followed: FollowedGrants,
}

impl<P: Kept<Place>> Following<P> {
    fn of(control: String, here: GrantsHere<P>) -> Self {
        Self {
            followed: FollowedGrants::of(control, here.again()),
            here,
        }
    }

    /// The same app's following, for another thread: the same place, with its own time to ask.
    fn again(&self) -> Self {
        Self {
            here: self.here.clone(),
            followed: self.followed.again(),
        }
    }
}

/// A clone is the same app's following for another thread: the same place, with its own time to ask.
impl<P: Kept<Place>> Clone for Following<P> {
    fn clone(&self) -> Self {
        self.again()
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

/// One life of a node's following of its apps' grants: those it was started with, each clone keeping its own time to ask
/// of the same places, and those it finds as it runs, one following shared by every clone, kept where its node keeps
/// it (`F`). A new life makes a new one, holding nothing.
pub struct NodeGrants<P: Kept<Place>, F: Kept<Vec<Following<P>>>> {
    started: Vec<Following<P>>,
    found: F,
    finds: bool,
}

impl<P: Kept<Place>, F: Kept<Vec<Following<P>>>> Clone for NodeGrants<P, F> {
    fn clone(&self) -> Self {
        Self {
            started: self.started.iter().map(Following::again).collect(),
            found: self.found.clone(),
            finds: self.finds,
        }
    }
}

impl<P: Kept<Place>, F: Kept<Vec<Following<P>>>> Default for NodeGrants<P, F> {
    fn default() -> Self {
        Self {
            started: Vec::new(),
            found: F::default(),
            finds: false,
        }
    }
}

impl<P: Kept<Place>, F: Kept<Vec<Following<P>>>> fmt::Debug for NodeGrants<P, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodeGrants")
            .field("started", &self.started.len())
            .field("finds", &self.finds)
            .finish_non_exhaustive()
    }
}

impl<P: Kept<Place>, F: Kept<Vec<Following<P>>>> NodeGrants<P, F> {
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
    pub fn hold(&mut self, app: &ScopeHandle<AppScope>, bundle: HeldBundle) -> HeldBundle {
        if !bundle.reads_grants() {
            return bundle;
        }
        let control = control_of(app);
        let here = match self.started.iter().find(|one| one.followed.control() == control) {
            Some(one) => one.here.clone(),
            None => {
                let here = GrantsHere::needed_from_the_start();
                self.started.push(Following::of(control, here.clone()));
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
    fn found_place(&self, control: String) -> GrantsHere<P> {
        self.found.change(|found| {
            if let Some(one) = found.iter().find(|one| one.followed.control() == control) {
                return one.here.clone();
            }
            let here = GrantsHere::needed_from_the_start();
            found.push(Following::of(control, here.clone()));
            here
        })
    }

    /// The followings of the apps this life was started with, for what its program asks at its start: each is the same
    /// place, with its own time to ask.
    #[must_use]
    pub fn started(&self) -> Vec<FollowedGrants> {
        self.started.iter().map(|one| one.followed.again()).collect()
    }

    /// What to ask now that this actor has confirmed a commit on this node: if it is the control actor of an app this
    /// life follows, that log may have moved, so it is asked again, whatever the time; and if it is the control actor of
    /// an app this life finds as it runs and has no place for yet, that app has one from this commit.
    #[must_use]
    pub fn on_commit(&self, actor: &RunningScope) -> Vec<GrantsAsk> {
        let Some(control) = as_a_control_actor(actor) else {
            return Vec::new();
        };
        let followings = self.started.iter().map(|one| &one.followed);
        let mut asks: Vec<GrantsAsk> = asks_on_a_commit(followings, &control)
            .into_iter()
            .map(GrantsAsk::of)
            .collect();
        let was_started = self.started.iter().any(|one| one.followed.control() == control);
        if self.finds && !was_started {
            self.found_place(control.clone());
            self.found.change(|found| {
                let followings = found.iter().map(|one| &one.followed);
                asks.extend(asks_on_a_commit(followings, &control).into_iter().map(GrantsAsk::of));
            });
        }
        asks
    }

    /// What to ask before answering what a caller asks, at this time on the node's clock: each app it was started with,
    /// or found and has heard from, whose time to ask again has come, and each app it found and has heard nothing of yet,
    /// whatever the time.
    #[must_use]
    pub fn before_a_request(&self, now_ms: u64) -> Vec<GrantsAsk> {
        self.found.change(|found| {
            let (unheard, heard): (Vec<&Following<P>>, Vec<&Following<P>>) =
                found.iter().partition(|one| one.here.adopted().is_none());
            let due = self.started.iter().chain(heard).map(|one| &one.followed);
            asks_before_a_request(due, unheard.into_iter().map(|one| &one.followed), now_ms)
                .into_iter()
                .map(GrantsAsk::of)
                .collect()
        })
    }

    /// What to ask now because a machine here was asked something it couldn't decide, having adopted none of its app's
    /// grants: a start's ask that was lost, or one never answered, leaves a life so, and only an ask brings it out. Each
    /// such app is asked once for each time a machine found it so, which is the node asking as it is asked (S-WORK-04),
    /// never on a clock. A node's program looks at this at each turn of its pointers, and the simulator at each node's
    /// grants turn (DST-FINDINGS 161).
    #[must_use]
    pub fn wanted(&self) -> Vec<GrantsAsk> {
        let ask = |one: &Following<P>| {
            if !one.here.wanted_now() {
                return None;
            }
            Some(GrantsAsk::of((&one.followed, one.followed.ask()?)))
        };
        let mut asks: Vec<GrantsAsk> = self.started.iter().filter_map(ask).collect();
        self.found.change(|found| asks.extend(found.iter().filter_map(ask)));
        asks
    }

    /// What came of this ask: no answer changes nothing, and what is no older than what this life holds is what it
    /// decides under from here on. Says whether the control actor answered with its grants.
    pub fn heard(&self, ask: &GrantsAsk, reply: Option<&[u8]>) -> bool {
        for one in self.started.iter().filter(|one| one.followed.control() == ask.control) {
            one.followed.heard(reply);
        }
        self.found.change(|found| {
            for one in found.iter().filter(|one| one.followed.control() == ask.control) {
                one.followed.heard(reply);
            }
        });
        let told = reply.and_then(|reply| ControlReply::from_bytes(reply).ok());
        matches!(told, Some(ControlReply::Grants { .. }))
    }
}

impl<P: Kept<Place>, F: Kept<Vec<Following<P>>>> FollowsGrants for NodeGrants<P, F> {
    fn of_app(&self, app: &ScopeHandle<AppScope>) -> Option<Box<dyn HeldGrants>> {
        if !self.finds {
            return None;
        }
        let here: Box<dyn HeldGrants> = Box::new(self.found_place(control_of(app)));
        Some(here)
    }
}
