//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "one handler at a time per actor on a node"
//!
//! The harness's audit ends a run if a handler starts beside a live one on its node, so this needs
//! only to see that handlers ran, under the seed's condition.
use super::kit::{Condition, run_through, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::Writes;
use temper_sim::{Event, Request, Scenario, Schedule, World};

struct Handlers {
    writes: Writes,
    started: u64,
}
impl Scenario for Handlers {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.started += u64::from(matches!(event, Event::Started { .. }));
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.started > 0
    }
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Handlers {
        writes: Writes::new(),
        started: 0,
    };
    let mut sim = start::<Sample>(seed, condition.options(6_000));
    let failure = run_through(&mut sim, condition, &mut checks).err();
    let fact = if checks.started == 0 {
        Err("no handler started".to_owned())
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
