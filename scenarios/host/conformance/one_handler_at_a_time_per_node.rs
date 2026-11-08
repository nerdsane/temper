//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "One handler at a time per node"
//!
//! The harness's audit ends a run if a handler starts beside a live one on its node, under every
//! fault of the seed, so this needs only to see that handlers ran.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{Writes, ending, run_seed};
use temper_sim::{Event, Options, Request, Scenario, Schedule, World};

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
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Handlers {
        writes: Writes::new(),
        started: 0,
    };
    let (sim, failure) = run_seed::<Sample>(seed, Options::default(), &mut checks);
    let last = if checks.started == 0 {
        Err("no handler started".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, failure, last)
}
