//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A workload of writes and reads from the seed, under the seed's faults, recovery included, a frame arriving twice
//! among them and reads going wrong under its handlers at moments the seed picks. On every transition each answer
//! keeps [`Truth`]'s rules against what every log holds: a caller told refused or failed has no commit of its move
//! in any log, a caller whose handler may have run is told unknown, a receipt names where its move is, every answer
//! names its actor, and absent or not found is never said of an order with a receipt, nor a create let through on
//! one (L2-001, L2-024, L2-064). Once the faults end, each order reads as its log holds it.
//!
//! One order is written long enough first that its handlers read from the disk, past SQLite's cache, for what is
//! cached no fault can reach.
use super::truth::{Run, Tally, Truth, long_note, over_runs, under_faults, write};
use crate::Ending;
use temper_sim::{Failure, Options};

/// A few runs, so that one seed's quiet does not leave an answer untried.
const RUNS: u64 = 4;
const STEPS: usize = 2_500;
const BIG: &str = "big";

fn drive(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.committed(1, BIG, &write("Open", BIG, 1))?;
    run.committed(1, BIG, &long_note(BIG, 2))?;
    run.checks.draws_on_the_orders_too();
    run.under_the_seeds_faults(STEPS)?;
    run.last_look()
}

fn enough(told: &Tally) -> Result<(), String> {
    let missing = if told.committed == 0 {
        "no move committed"
    } else if told.refused == 0 {
        "no move was refused"
    } else if told.failed + told.unknown == 0 {
        "no write ended failed or unknown"
    } else if told.found == 0 {
        "no read found a record"
    } else if told.restores_checked == 0 {
        "no restore had a receipt to hold"
    } else {
        return Ok(());
    };
    Err(missing.to_owned())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS,
        ..under_faults()
    };
    over_runs(seed, RUNS, &options, |_| Truth::working(), drive, enough)
}
