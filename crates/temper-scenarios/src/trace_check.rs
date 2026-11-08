//! What the trace check's scenarios share (C-11): a real load, and how a table of planted steps is run.
//! A unit that adds a step to the check adds a scenario with its own table, and edits none of these.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{folded, run_seed};
use temper_sim::{Failure, Options, PlantedSteps, Request, Scenario, Schedule, Sim};

const ACTORS: [&str; 3] = ["a", "b", "c"];
/// How many seeds a plant may need to find the step it waits for.
const SEEDS: u64 = 4;

/// Every kind of request the sample actor takes, on a few actors, from the seed.
#[derive(Debug, Default)]
struct MixedLoad {
    next: u64,
}
impl Scenario for MixedLoad {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next += 1;
        let id = self.next;
        let at = rng.choose(ACTORS.len());
        let body = match rng.choose(6) {
            0 => format!("relay {id} {}", ACTORS[(at + 1) % ACTORS.len()]),
            1 => format!("timer t{id} {} 1 {}", 100 + rng.choose(900), rng.choose(2)),
            2 => format!("fail {id}"),
            3 => "read".to_owned(),
            _ => format!("add {id}"),
        };
        Some(Request {
            actor: ACTORS[at].to_owned(),
            body: body.into_bytes(),
        })
    }
}

/// One seed of the mixed load under every fault. Runs are long and actors go idle soon, so that a few
/// seeds reach every step: at 1,500 steps and 5 s idle, one window of 8 seeds in about 3,000 ran
/// without an `Unload`.
pub fn real_run(seed: u64, plant_illegal_steps: Option<PlantedSteps>) -> (Sim<Sample>, Option<Failure>) {
    let options = Options {
        idle_ms: 1_000,
        steps: 2_500,
        plant_illegal_steps,
        ..Options::default()
    };
    run_seed::<Sample>(seed, options, &mut MixedLoad::default())
}

/// One step the design does not allow, and when to plant it.
pub struct Plant {
    pub what: &'static str,
    /// The check or property the trace check must name.
    pub breaks: &'static str,
    pub steps: PlantedSteps,
}

/// The plant must fire on one of these seeds, and that run must fail by the rule it breaks.
fn caught(plant: &Plant, seed: u64, hashes: &mut Vec<String>) -> Result<(), String> {
    for s in seed..seed.saturating_add(SEEDS) {
        let (sim, failure) = real_run(s, Some(plant.steps));
        hashes.push(sim.trace_hash());
        match failure {
            Some(Failure { message, .. }) if message.contains("trace check") && message.contains(plant.breaks) => {
                return Ok(());
            }
            Some(Failure { message, .. }) => {
                return Err(format!("{}: seed {s} failed, by something else: {message}", plant.what));
            }
            None if sim.plant_fired() => {
                return Err(format!("{}: seed {s} went uncaught", plant.what));
            }
            None => {}
        }
    }
    Err(format!("{}: it never fired over {SEEDS} seeds", plant.what))
}

/// Every plant in a table must be caught.
pub fn every_plant_caught(plants: &[Plant], seed: u64) -> Ending {
    let mut hashes = vec![];
    for plant in plants {
        if let Err(message) = caught(plant, seed, &mut hashes) {
            return Ending::failed(folded(&hashes), message);
        }
    }
    Ending::passed(folded(&hashes))
}
