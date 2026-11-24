//! The storm `a_clock_wait_ends_when_it_is_due` runs (scenarios/clock): the storm of tenants and sign-ins, judged by
//! every invariant and, at its end, by one look over the run's snapshot, that no ordinary move of the run's clock went
//! past a node's clock wait and that some move met one.

use super::invariant::{self, Broken, Invariant, Observed, Snapshot, SpecId};
use super::storm;

/// The storm of tenants and sign-ins, judged by every invariant and this scenario's look at its end.
pub static CLOCK_WAITS: storm::Storm = storm::TENANTS_AND_SIGN_IN.judged_by(judges);

fn judges() -> Vec<Box<dyn Invariant>> {
    let mut judges = invariant::every();
    judges.push(Box::new(OnTime));
    judges
}

/// No ordinary move of the run's clock went past a node's clock wait, judged once, at the run's end.
struct OnTime;

impl Invariant for OnTime {
    fn name(&self) -> &'static str {
        "a_clock_wait_ends_when_it_is_due"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["C-09"]
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        match seen.clock_waits() {
            (_, Some(passed)) => Err(Broken {
                invariant: self.name(),
                what: passed.to_owned(),
            }),
            (0, None) => Err(Broken {
                invariant: self.name(),
                what: "nothing tested: no ordinary move of the clock met a node's clock wait".to_owned(),
            }),
            _ => Ok(()),
        }
    }
}
