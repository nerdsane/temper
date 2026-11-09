//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A read of a record that exists goes wrong on the disk, where SQLite meets it (L2-001). A read answers a typed
//! failure, never absent and never what it can no longer see. A move on that record answers a typed failure,
//! never not-found. An initial action on it answers a typed failure, never a create. None of them leaves a
//! commit, and a holder that can read again finds the record as it was, at the position it was. The failure is the
//! store's, and each answer says so, by its code.
//!
//! It goes wrong two ways. An I/O error ends SQLite's whole transaction, and the runtime then fails the run
//! whatever the machine said. A refused read, the handler's first from the disk, fails the one statement and
//! leaves the transaction open, so only what the machine makes of that error stands between it and absent.
//!
//! One record is written large enough to leave SQLite's page cache, since what SQLite holds it does not read. Only
//! the handler's own run sees the fault, and the harness must say a read really went wrong. The run then goes on
//! under the seed's faults, with reads going wrong under its handlers at moments the seed picks, recoveries among
//! them, on the same record.
use super::truth::{Run, Script, Truth, after_a_script, each_path, note, number_of, read, said_of_read, write};
use crate::Ending;
use temper_kernel::outcome::{FailureCode, ReadOutcome, Receipt, WriteOutcome};
use temper_sim::{Event, Failure, FaultKind, Step, World};

const ORDER: &str = "big";
const NOTE_BYTES: usize = 512 * 1024;

type Fault = fn(u64, bool) -> Step;

fn reads_gone_wrong(run: &Run<Truth>) -> u64 {
    let landed = run.sim.landed();
    landed.get(&FaultKind::DiskError).map_or(0, |landings| landings.times)
}

/// Ask with this fault on node 1's disk while the handler runs.
fn with_the_fault_on(run: &mut Run<Truth>, fault: Fault, body: &[u8]) -> Result<Event, Failure> {
    run.send(1, ORDER, body)?;
    let open = |world: &World<'_>| world.nodes().iter().any(|node| node.run_open(ORDER));
    run.sim.drive(&mut run.checks, |_| true, open)?;
    run.reads_go_wrong(1, fault)?;
    run.settle()?;
    match run.heard_of(body) {
        Some(heard) => Ok(heard),
        None => run.fail("a handler whose reads went wrong left its caller hearing nothing"),
    }
}

/// A record that exists, and each of the three asked of it with this fault on. Its last receipt comes back.
fn each_is_failed(run: &mut Run<Truth>, fault: Fault) -> Result<Receipt, Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;
    let noted = run.committed(1, ORDER, &note(ORDER, 2, &"x".repeat(NOTE_BYTES)))?;
    let before = reads_gone_wrong(run);

    let heard = with_the_fault_on(run, fault, &read(ORDER))?;
    let outcome = heard.read_outcome();
    if !matches!(
        outcome,
        Some(ReadOutcome::Failed {
            code: FailureCode::Store,
            ..
        })
    ) {
        return run.fail(format!(
            "a read of a record that exists, its disk reading wrong, was told {}",
            said_of_read(&outcome)
        ));
    }
    if reads_gone_wrong(run) == before {
        return run.fail("no read of the disk went wrong in that handler: nothing tested");
    }
    for (what, body) in [
        ("a move on it", write("Close", ORDER, 3)),
        ("a create over it", write("Open", ORDER, 4)),
    ] {
        let heard = with_the_fault_on(run, fault, &body)?;
        let outcome = heard.write_outcome();
        if !matches!(
            outcome,
            Some(WriteOutcome::Failed {
                code: FailureCode::Store,
                ..
            })
        ) {
            return run.fail(format!("{what}, its disk reading wrong, was told {outcome:?}"));
        }
    }
    Ok(noted)
}

/// This node finds the record as it was, at the position it was, and no commit past it.
fn as_it_was(run: &mut Run<Truth>, node: u64, noted: &Receipt) -> Result<(), Failure> {
    let (fields, reflects) = run.found(node, ORDER, &read(ORDER))?;
    if number_of(&fields, "last") != Some(2) || reflects.position != Some(noted.position) {
        return run.fail(format!(
            "reading again, node {node} found the record holding {:?} at {reflects:?}, and its receipt is {noted:?}",
            number_of(&fields, "last")
        ));
    }
    let log = run.log_on(node, ORDER)?;
    if log.len() != 2 {
        return run.fail(format!(
            "two moves were told they committed and node {node}'s log holds {} commits",
            log.len()
        ));
    }
    Ok(())
}

fn an_io_error(run: &mut Run<Truth>) -> Result<(), Failure> {
    let noted = each_is_failed(run, Step::FailReads)?;
    as_it_was(run, 1, &noted)
}

fn a_refused_read(run: &mut Run<Truth>) -> Result<(), Failure> {
    let noted = each_is_failed(run, Step::RefuseNextRead)?;
    as_it_was(run, 1, &noted)
}

pub fn run(seed: u64) -> Ending {
    let paths: [(&str, Script<Truth>); 2] = [("an I/O error", an_io_error), ("a refused read", a_refused_read)];
    each_path(seed, &after_a_script(), &paths)
}
