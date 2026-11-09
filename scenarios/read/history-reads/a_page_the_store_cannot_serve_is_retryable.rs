//! covers = ["S-READ-05"]
//! route = "dst"
//!
//! A page the store can't serve is a typed outcome a caller may retry, never an empty page or anything drawn from what
//! a read could still see (L2-001; v1's handler could answer an empty list). Its disk goes wrong under the handler two
//! ways: an I/O error, which ends SQLite's whole transaction, and a refused read, which fails one statement and leaves
//! it open, so only what the machine makes of that error stands between it and a short page. A first page and a next
//! page both. Asked again with the disk well, the same pages come back whole.
//!
//! One record is written large enough to leave SQLite's page cache, since what SQLite holds it does not read. Only the
//! handler's own run sees the fault, and the harness must say a read really went wrong.
use super::orders_with_history::{ANN, Reading, Run, Script, open, rename, scripted};
use crate::Ending;
use crate::workload::folded;
use temper_kernel::history::HistoryOutcome;
use temper_sim::{Failure, FaultKind, Step, World};

const THE_ORDER: &str = "big";
const TITLE_BYTES: usize = 512 * 1024;
/// Its first, and one large enough.
const MOVES: u64 = 2;

type Fault = fn(u64, bool) -> Step;

fn reads_gone_wrong(run: &Run) -> u64 {
    let landed = run.sim.landed();
    landed.get(&FaultKind::DiskError).map_or(0, |landings| landings.times)
}

/// Ask with this fault on node 1's disk while the handler runs.
fn with_the_fault_on(run: &mut Run, fault: Fault, body: &[u8]) -> Result<HistoryOutcome, Failure> {
    run.sim.send(1, THE_ORDER, body, &mut run.eyes)?;
    let open_run = |world: &World<'_>| world.nodes().iter().any(|node| node.run_open(THE_ORDER));
    run.sim.drive(&mut run.eyes, |_| true, open_run)?;
    run.sim.apply(fault(1, true), &mut run.eyes)?;
    let polls = |step: &Step| matches!(step, Step::Poll(1, _));
    run.sim.drive(&mut run.eyes, polls, |_| false)?;
    run.sim.apply(fault(1, false), &mut run.eyes)?;
    run.settle()?;
    let heard = run.heard_of(body).and_then(|heard| heard.history_outcome());
    match heard {
        Some(outcome) => Ok(outcome),
        None => run.fail("a page whose reads went wrong left its caller hearing nothing"),
    }
}

fn is_retryable(run: &Run, what: &str, outcome: &HistoryOutcome) -> Result<(), Failure> {
    let reflects = match outcome {
        HistoryOutcome::Unavailable { reflects, .. } if outcome.retryable() => reflects,
        other => {
            return run.fail(format!("{what}, its disk reading wrong, was told {other:?}"));
        }
    };
    if reflects.actor != THE_ORDER {
        return run.fail(format!(
            "{what} could not be served, and names the actor {:?}",
            reflects.actor
        ));
    }
    Ok(())
}

fn each_page(run: &mut Run, fault: Fault) -> Result<(), Failure> {
    let reading = Reading::of_order(ANN, THE_ORDER);
    run.moved(THE_ORDER, &open(THE_ORDER))?;
    run.moved(THE_ORDER, &rename(THE_ORDER, "big", &"x".repeat(TITLE_BYTES)))?;
    let Some(next) = run.a_page(reading, None, 1)?.next else {
        return run.fail(format!("a first page of one of {MOVES} moves leaves no cursor"));
    };
    let first = run.a_page(reading, None, MOVES)?;
    let second = run.a_page(reading, Some(next), 1)?;
    let before = reads_gone_wrong(run);

    let told = with_the_fault_on(run, fault, &reading.body(None, MOVES))?;
    is_retryable(run, "a first page", &told)?;
    if reads_gone_wrong(run) == before {
        return run.fail("no read of the disk went wrong in that handler: nothing tested");
    }
    let told = with_the_fault_on(run, fault, &reading.body(Some(next), 1))?;
    is_retryable(run, "a next page", &told)?;

    // Asked again, with the disk well.
    let again = run.a_page(reading, None, MOVES)?;
    let next_again = run.a_page(reading, Some(next), 1)?;
    if again != first || next_again != second {
        return run.fail(format!(
            "asked again, the pages say other things of the moves at {:?} and {:?}",
            first.moves.iter().map(|one| one.position).collect::<Vec<_>>(),
            second.moves.iter().map(|one| one.position).collect::<Vec<_>>()
        ));
    }
    let log = run.log_of(THE_ORDER)?;
    if u64::try_from(log.len()).unwrap_or(0) != MOVES {
        return run.fail(format!(
            "{MOVES} moves committed and the log holds {}: a read wrote",
            log.len()
        ));
    }
    run.under_faults()
}

fn an_io_error(run: &mut Run) -> Result<(), Failure> {
    each_page(run, Step::FailReads)
}

fn a_refused_read(run: &mut Run) -> Result<(), Failure> {
    each_page(run, Step::RefuseNextRead)
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let paths: [(&str, Script); 2] = [("an I/O error", an_io_error), ("a refused read", a_refused_read)];
    for (path, script) in paths {
        let ending = scripted(seed, script);
        hashes.push(ending.trace);
        if let Some(message) = ending.failed {
            return Ending::failed(folded(&hashes), format!("{path}: {message}"));
        }
    }
    Ending::passed(folded(&hashes))
}
