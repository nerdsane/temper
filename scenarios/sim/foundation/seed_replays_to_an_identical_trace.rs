//! covers = ["C-17", "C-09"]
//! route = "dst"
//!
//! One seed run twice gives one trace, another seed gives another, and the run is a real one.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{Writes, ending, run_seed};
use temper_sim::{Options, Request, Scenario, Schedule};

struct Load(Writes);
impl Scenario for Load {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.0.next(rng)
    }
}

fn hash_of(seed: u64) -> String {
    run_seed::<Sample>(seed, Options::default(), &mut Load(Writes::new()))
        .0
        .trace_hash()
}

pub fn run(seed: u64) -> Ending {
    let (sim, failure) = run_seed::<Sample>(seed, Options::default(), &mut Load(Writes::new()));
    let first = sim.trace_hash();
    let check = sim.self_check();
    drop(sim);
    let (again, other) = (hash_of(seed), hash_of(seed.wrapping_add(1)));
    let (sim, _) = run_seed::<Sample>(seed, Options::default(), &mut Load(Writes::new()));
    let last = check.and_then(|()| {
        if first != again {
            return Err(format!("seed {seed} gave traces {first} and {again}"));
        }
        if first == other {
            return Err(format!(
                "seeds {seed} and {} gave the one trace {first}",
                seed.wrapping_add(1)
            ));
        }
        Ok(())
    });
    ending(&sim, failure, last)
}
