//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A workload of writes and reads from the seed, under the seed's faults, recovery included. On every
//! transition each answer keeps [`Truth`]'s rules against what every log holds: a caller told refused or
//! failed has no commit of its move in any log, a caller whose handler may have run is told unknown, a receipt
//! names where its move is, every answer names its actor, and absent is never said of an order with a receipt
//! (L2-001, L2-024, L2-064). Once the faults end, each order reads as its log holds it.
use super::truth::{Run, Tally, Truth, under_faults};
use crate::Ending;
use crate::workload::folded;
use temper_sim::Options;

/// A few runs, so that one seed's quiet does not leave an answer untried.
const RUNS: u64 = 4;
const STEPS: usize = 2_500;

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let mut told = Tally::default();
    for one in seed..seed.saturating_add(RUNS) {
        let options = Options {
            steps: STEPS,
            ..under_faults()
        };
        let mut run = match Run::start(one, options, Truth::working()) {
            Ok(run) => run,
            Err(failure) => {
                hashes.push(failure.trace);
                return Ending::failed(folded(&hashes), format!("seed {one} did not boot: {}", failure.message));
            }
        };
        let went = run.sim.run(&mut run.checks).and_then(|()| run.last_look());
        hashes.push(run.sim.trace_hash());
        if let Err(failure) = went {
            return Ending::failed(
                folded(&hashes),
                format!("seed {one}, transition {}: {}", failure.transition, failure.message),
            );
        }
        told.absorb(run.checks.told);
    }
    let checked = if told.committed == 0 {
        Err(format!("over {RUNS} runs no move committed: {told:?}"))
    } else if told.refused == 0 {
        Err(format!("over {RUNS} runs no move was refused: {told:?}"))
    } else if told.failed + told.unknown == 0 {
        Err(format!("over {RUNS} runs no write ended failed or unknown: {told:?}"))
    } else if told.found == 0 {
        Err(format!("over {RUNS} runs no read found a record: {told:?}"))
    } else if told.restores_checked == 0 {
        Err(format!("over {RUNS} runs no restore had a receipt to hold: {told:?}"))
    } else {
        Ok(())
    };
    match checked {
        Ok(()) => Ending::passed(folded(&hashes)),
        Err(message) => Ending::failed(folded(&hashes), message),
    }
}
