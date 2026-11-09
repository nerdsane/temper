//! covers = ["S-LOG-02"]
//! route = "dst"
//!
//! A workload from the seed while nodes are lost with their disks, crash and stall, and uploads are refused or their
//! replies lost, recovery included. Every move with a receipt, and every read found, stays: each later restore holds
//! it where the caller was told, and once the faults end each order reads at or past its last receipt.
//!
//! A receipt or a read found says the move would survive the loss of any one node and its disk, so this goes for the
//! moment that says most: as a caller hears one, the node that ran it may be lost with its disk, right then, with
//! whatever is still on its way from it. An answer that came before the bucket has nothing left to stand on (L2-035).
use super::truth::{Run, Tally, Truth, over_runs};
use crate::Ending;
use temper_sim::{Failure, FaultKind, Options};

/// A few runs, since a loss may miss every holder in one of them.
const RUNS: u64 = 6;
const STEPS: usize = 2_500;
/// Of the moments a caller hears a move is confirmed, how often the node that ran it goes then.
const LOST_ONE_IN: usize = 3;

fn drive(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.losing_holders_as_they_answer(STEPS, LOST_ONE_IN)?;
    run.last_look()
}

fn enough(told: &Tally) -> Result<(), String> {
    let missing = if told.committed == 0 {
        "no move got a receipt"
    } else if told.holders_lost == 0 {
        "no node holding a receipt was lost"
    } else if told.restores_after_a_loss == 0 {
        "no restore went looking after a loss"
    } else {
        return Ok(());
    };
    Err(missing.to_owned())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS,
        faults: vec![
            FaultKind::NodeLost,
            FaultKind::CrashRestart,
            FaultKind::StalledHolder,
            FaultKind::UploadCorrupted,
            FaultKind::StoreReplyLost,
        ],
        rates: vec![
            (FaultKind::NodeLost, 20),
            (FaultKind::CrashRestart, 20),
            (FaultKind::StalledHolder, 10),
            (FaultKind::UploadCorrupted, 30),
            (FaultKind::StoreReplyLost, 30),
        ],
        ..Options::default()
    };
    over_runs(seed, RUNS, &options, |_| Truth::working(), drive, enough)
}
