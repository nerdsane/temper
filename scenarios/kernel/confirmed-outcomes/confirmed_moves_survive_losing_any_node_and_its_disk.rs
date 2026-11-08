//! covers = ["S-LOG-02"]
//! route = "dst"
//!
//! A workload from the seed while nodes are lost with their disks, crash and stall, recovery included. Every
//! move with a receipt, and every read found, stays: each later restore holds it where the caller was told, and
//! once the faults end each order reads at or past its last receipt. A move's receipt is what says it would
//! survive the loss of any one node and its disk, so this looks at losses that hit a holder with receipts on it,
//! and restores that went looking for them after.
use super::truth::{Run, Tally, Truth};
use crate::Ending;
use crate::workload::folded;
use temper_sim::{FaultKind, Options};

/// A few runs, since a loss may miss every holder in one of them.
const RUNS: u64 = 6;
const STEPS: usize = 2_500;

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let mut told = Tally::default();
    for one in seed..seed.saturating_add(RUNS) {
        let options = Options {
            steps: STEPS,
            faults: vec![FaultKind::NodeLost, FaultKind::CrashRestart, FaultKind::StalledHolder],
            rates: vec![
                (FaultKind::NodeLost, 20),
                (FaultKind::CrashRestart, 20),
                (FaultKind::StalledHolder, 10),
            ],
            ..Options::default()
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
        Err(format!("over {RUNS} runs no move got a receipt: {told:?}"))
    } else if told.holders_lost == 0 {
        Err(format!("over {RUNS} runs no node holding a receipt was lost: {told:?}"))
    } else if told.restores_after_a_loss == 0 {
        Err(format!(
            "over {RUNS} runs no restore went looking after a loss: {told:?}"
        ))
    } else {
        Ok(())
    };
    match checked {
        Ok(()) => Ending::passed(folded(&hashes)),
        Err(message) => Ending::failed(folded(&hashes), message),
    }
}
