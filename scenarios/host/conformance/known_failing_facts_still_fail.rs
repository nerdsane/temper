//! covers = ["S-LOG-06"]
//! route = "dst"
//!
//! `--list` leaves known-failing facts out, so that they read as news and not as a broken build. This
//! keeps them honest: each must still fail on its seed, with the failure it is recorded with. A fact that
//! starts to pass, or fails another way, fails this until someone moves it.
use super::KNOWN_FAILING;
use crate::Ending;
use crate::workload::folded;

pub fn run(_: u64) -> Ending {
    let mut hashes = vec![];
    for known in KNOWN_FAILING {
        let ending = (known.run)(known.seed);
        hashes.push(ending.trace);
        match ending.failed {
            None => {
                return Ending::failed(
                    folded(&hashes),
                    format!(
                        "{} passes on seed {}: \"{}\" may hold now, so it should leave the list",
                        known.scenario, known.seed, known.fact
                    ),
                );
            }
            Some(message) if !message.contains(known.fails_with) => {
                return Ending::failed(
                    folded(&hashes),
                    format!(
                        "{} fails on seed {} another way: {message}, and it is recorded as: {}",
                        known.scenario, known.seed, known.fails_with
                    ),
                );
            }
            Some(_) => {}
        }
    }
    Ending::passed(folded(&hashes))
}
