//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A read of a record that exists fails on the disk, where SQLite meets it (L2-001). A read answers a typed
//! failure, never absent and never what it can no longer see. A move on that record answers a typed failure,
//! never not-found. An initial action on it answers a typed failure, never a create. None of them leaves a
//! commit, and once the disk reads again the record is as it was, at the position it was.
//!
//! One record is written large enough to leave SQLite's page cache, since what SQLite holds it does not
//! read. Only the handler's own run sees the fault, and each time the harness must say a read really failed.
use super::truth::{Caller, Run, note, number_of, read, said_of_read, scripted, write};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Event, Failure, FaultKind, Options, Step, World};

const ORDER: &str = "big";
const NOTE_BYTES: usize = 512 * 1024;

fn reads_failed(run: &Run<Caller>) -> u64 {
    run.sim
        .landed()
        .get(&FaultKind::DiskError)
        .map_or(0, |landings| landings.times)
}

/// Ask with every read of node 1's disk failing while the handler runs.
fn through_failed_reads(run: &mut Run<Caller>, body: &[u8]) -> Result<Event, Failure> {
    let before = reads_failed(run);
    run.send(1, ORDER, body)?;
    let open = |world: &World<'_>| world.nodes().iter().any(|node| node.run_open(ORDER));
    run.sim.drive(&mut run.checks, |_| true, open)?;
    run.sim.apply(Step::FailReads(1, true), &mut run.checks)?;
    let polls = |step: &Step| matches!(step, Step::Poll(1, _));
    run.sim.drive(&mut run.checks, polls, |_| false)?;
    run.sim.apply(Step::FailReads(1, false), &mut run.checks)?;
    if reads_failed(run) == before {
        return run.fail("no read of the disk failed in that handler: nothing tested");
    }
    run.settle()?;
    match run.heard_of(body) {
        Some(heard) => Ok(heard),
        None => run.fail("a handler whose reads failed left its caller hearing nothing"),
    }
}

fn script(run: &mut Run<Caller>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;
    let noted = run.committed(1, ORDER, &note(ORDER, 2, &"x".repeat(NOTE_BYTES)))?;

    let heard = through_failed_reads(run, &read(ORDER))?;
    let outcome = heard.read_outcome();
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!(
            "a read of a record that exists, on a disk failing, was told {}",
            said_of_read(&outcome)
        ));
    }
    for (what, body) in [
        ("a move on it", write("Close", ORDER, 3)),
        ("a create over it", write("Open", ORDER, 4)),
    ] {
        let heard = through_failed_reads(run, &body)?;
        let outcome = heard.write_outcome();
        if !matches!(outcome, Some(WriteOutcome::Failed { .. })) {
            return run.fail(format!("{what}, on a disk failing, was told {outcome:?}"));
        }
    }

    let (fields, reflects) = run.found(1, ORDER, &read(ORDER))?;
    if number_of(&fields, "last") != Some(2) || reflects.position != Some(noted.position) {
        return run.fail(format!(
            "once the disk read again the record held {:?} at {reflects:?}, and its receipt is {noted:?}",
            number_of(&fields, "last")
        ));
    }
    let log = run.log_on(1, ORDER)?;
    if log.len() != 2 {
        return run.fail(format!(
            "two moves were told they committed and the log holds {} commits",
            log.len()
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    scripted(seed, options, Caller::default(), script)
}
