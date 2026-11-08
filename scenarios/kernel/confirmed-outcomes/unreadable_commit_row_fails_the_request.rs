//! covers = ["S-COMMIT-02", "S-COMMIT-05"]
//! route = "dst"
//!
//! A log with a row in it that does not read fails what needs it. A lenient replay that went on past such a row
//! served a credential already revoked (L2-073), so a read is failed, never what the rows before it say and
//! never absent, a move is failed and never committed, and that stands after a takeover, on the node that
//! restored the row.
use super::shipping::DAMAGE;
use super::truth::{Caller, Run, read, said_of_read, scripted, write};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Failure, Options, Step};

const ORDER: &str = "damaged";
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

fn stays_failed(run: &mut Run<Caller>, node: u64, value: i128) -> Result<(), Failure> {
    let outcome = run.read(node, ORDER, &read(ORDER))?;
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!(
            "on node {node} a read of a log with a bad row was told {}",
            said_of_read(&outcome)
        ));
    }
    let outcome = run.write(node, ORDER, &write("Close", ORDER, value))?;
    if !matches!(outcome, Some(WriteOutcome::Failed { .. })) {
        return run.fail(format!(
            "on node {node} a move on a log with a bad row was told {outcome:?}"
        ));
    }
    Ok(())
}

fn script(run: &mut Run<Caller>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;
    run.ask(1, ORDER, DAMAGE)?;
    stays_failed(run, 1, 2)?;
    run.sim.apply(Step::Crash(1), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[2, 3])?;
    stays_failed(run, 2, 3)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    scripted(seed, options, Caller::default(), script)
}
