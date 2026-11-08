//! What scenarios share: a workload of writes, and how a run becomes a scenario's ending.
use crate::Ending;
use crate::sample::request;
use temper_kernel::ActorMachine;
use temper_sim::{Failure, Options, Request, Scenario, Schedule, Sim};

/// Requests of the given kinds on a few actors, with new IDs.
#[derive(Debug)]
pub struct Writes {
    next: u64,
    actors: Vec<String>,
    kinds: &'static [&'static str],
}
impl Writes {
    pub fn new() -> Self {
        Self::of(&["add", "add", "add", "read"])
    }
    pub fn of(kinds: &'static [&'static str]) -> Self {
        Self {
            next: 0,
            actors: ["a", "b", "c"].map(str::to_owned).to_vec(),
            kinds,
        }
    }
    pub fn on_actor(actor: &str) -> Self {
        Self {
            actors: vec![actor.to_owned()],
            ..Self::of(&["add"])
        }
    }
    pub fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next += 1;
        Some(Request {
            actor: self.actors[rng.choose(self.actors.len())].clone(),
            body: request(self.kinds[rng.choose(self.kinds.len())], self.next),
        })
    }
}

/// Run one seed to its end. A scenario's checks may stop it sooner. A seed that cannot even boot its
/// nodes is a crash of the simulator, not a failed assertion.
pub fn run_seed<M: ActorMachine + Default + Send + 'static>(
    seed: u64,
    options: Options,
    scenario: &mut impl Scenario,
) -> (Sim<M>, Option<Failure>) {
    let mut sim = match Sim::<M>::start(seed, options, scenario) {
        Ok(sim) => sim,
        Err(failure) => panic!("seed {seed} did not boot: {}", failure.message),
    };
    let failure = sim.run(scenario).err();
    (sim, failure)
}

/// What a scenario made of a run: a failure in it, else what it still has to assert.
pub fn ending<M: ActorMachine + Default + Send + 'static>(
    sim: &Sim<M>,
    failure: Option<Failure>,
    last: Result<(), String>,
) -> Ending {
    match (failure, last) {
        (Some(failure), _) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        (None, Err(message)) => Ending::failed(sim.trace_hash(), message),
        (None, Ok(())) => Ending::passed(sim.trace_hash()),
    }
}

/// Runs of several seeds as one trace.
pub fn folded(hashes: &[String]) -> String {
    let joined = hashes.join("");
    let hash = joined.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}
