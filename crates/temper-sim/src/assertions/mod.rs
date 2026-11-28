//! The one assertion library (C-10). Every kernel property that whole-system DST checks is written
//! once, in `properties`, as a judge of what the system under test shows. Each judgement goes to one
//! of two backends: [`Simulator`], v2's own simulator and the only one that can stop a change, or
//! [`Hyp`], the guest socket of hyp, an outside whole-system rig, which only hears.
//!
//! So that hyp never checks a property the simulator cannot see, a backend invents nothing: only
//! `properties` can make a [`Judged`], and only from a property on its list. Whatever a rig shows
//! the library goes through the same judges. `checks/45-assertion-backends` runs the simulator itself
//! and fails if a registered property went unevaluated by it, can't say broken, or if hyp heard
//! anything it did not.
//!
//! Every run of the simulator evaluates the whole list on every transition, whatever its scenario, and
//! the library decides before the scenario does. So each property is held to break on an actual run too: the
//! simulator's own route from a run to a sighting is part of what it promises.
//!
//! A scenario's checks are its own code, so this holds of this list and not of a rule a scenario keeps for
//! itself, which may be a copy of a property. Whether C-10 asks more than this list waits on the lead, and
//! that check's header says so.

mod hyp;
mod properties;
pub mod report;
mod simulator;

pub use hyp::Hyp;
pub use properties::{Judged, Outcome, Sighting, registered};
pub use simulator::Simulator;

use properties::{Shown, judge_every_property};

mod sealed {
    /// Only this module's backends have it, so no crate and no other module can add a third.
    pub trait Sealed {}
}

/// Where a judgement goes. It returns nothing: a backend hears, and what a run makes of it is that
/// backend's own business, which for hyp is nothing at all.
pub trait Backend: sealed::Sealed {
    /// The system under test is up, and what it shows from now on counts.
    fn rig_ready(&mut self);
    /// One property's outcome.
    fn assert(&mut self, judged: &Judged);
}

/// The properties, listening on behalf of one backend.
#[derive(Debug)]
pub struct Library<B: Backend> {
    backend: B,
    shown: Shown,
}

impl<B: Backend> Library<B> {
    /// Called once the system under test is up, so nothing can assert before the backend hears so.
    pub fn ready(mut backend: B) -> Self {
        backend.rig_ready();
        Self {
            backend,
            shown: Shown::default(),
        }
    }
    /// Every property judges what this shows, and the backend hears each judgement.
    pub fn see(&mut self, sighting: &Sighting<'_>) {
        let backend = &mut self.backend;
        judge_every_property(&mut self.shown, sighting, |judged| backend.assert(judged));
    }
    #[must_use]
    pub const fn backend(&self) -> &B {
        &self.backend
    }
    /// A caller has had a reply for this write, as far as the properties have seen.
    fn owes(&self, actor: &str, write: &str) -> bool {
        self.shown.owes(actor, write)
    }
    /// The answered checkpoint this answered write sits before, which excuses it from `owes` (t-v2-actor-db-cap).
    fn excused_by(&self, actor: &str, write: &str) -> Option<&str> {
        self.shown.excused_by(actor, write)
    }
}
