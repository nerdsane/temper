//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a scenario that does not run cannot pass (L2-201: 13 tests passed for months without running)"
//!
//! The kit's own verdict, both ways. A run of no steps has tested nothing and must fail it. A run that
//! did go through the seed's condition, on the same seed, must pass it, or the verdict says nothing.
use super::kit::{Condition, run_through, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{Writes, folded};
use temper_sim::{Event, Request, Scenario, Schedule, World};

struct Writing {
    writes: Writes,
    answered: bool,
}
impl Scenario for Writing {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.answered |= matches!(event, Event::Answered { .. });
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.answered
    }
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let nothing = {
        let mut sim = start::<Sample>(seed, condition, condition.options(0));
        let mut load = Writing {
            writes: Writes::new(),
            answered: false,
        };
        let failure = run_through(&mut sim, condition, &mut load).err();
        verdict(&sim, condition, failure, Ok(()))
    };
    if nothing.failed.is_none() {
        return Ending::failed(nothing.trace, "a run of no steps passed the kit's verdict");
    }
    let ran = {
        let mut sim = start::<Sample>(seed, condition, condition.options(8_000));
        let mut load = Writing {
            writes: Writes::new(),
            answered: false,
        };
        let failure = run_through(&mut sim, condition, &mut load).err();
        verdict(&sim, condition, failure, Ok(()))
    };
    let trace = folded(&[nothing.trace, ran.trace]);
    match ran.failed {
        None => Ending::passed(trace),
        Some(why) => Ending::failed(trace, format!("a run that did run failed the kit's verdict: {why}")),
    }
}
