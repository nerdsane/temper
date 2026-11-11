//! covers = ["C-09"]
//! route = "dst"
//!
//! `--list` leaves known-failing facts out, so that they read as news and not as a broken build. This
//! keeps them honest: each that fails on every seed must still fail on this seed, and each other on the seed it
//! is recorded at, one of the ways its failure is recorded, so a change to the schedule moves nothing here. A
//! fact that starts to pass, or fails another way, fails this until someone moves it. It says the simulator
//! still finds these failures, and nothing about the facts holding, so it covers no fact's promise.
use super::KNOWN_FAILING;
use crate::Ending;
use crate::workload::folded;

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    for known in KNOWN_FAILING {
        let seed = if known.every_seed { seed } else { known.seed };
        let ending = (known.run)(seed);
        hashes.push(ending.trace);
        match ending.failed {
            None => {
                return Ending::failed(
                    folded(&hashes),
                    format!(
                        "{} passes on seed {seed}: \"{}\" may hold now, so it should leave the list",
                        known.scenario, known.fact
                    ),
                );
            }
            Some(message) if !known.fails_with.iter().any(|way| message.contains(way)) => {
                return Ending::failed(
                    folded(&hashes),
                    format!(
                        "{} fails on seed {seed} another way: {message}, and it is recorded as one of: {:?}",
                        known.scenario, known.fails_with
                    ),
                );
            }
            Some(_) => {}
        }
    }
    Ending::passed(folded(&hashes))
}
