//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A caller's attempts under one key are separate sends, and each answer is for the attempt it ran for. A refusal
//! stores nothing and keeps no key, so it is true of the log as far as the position it names and says nothing of any
//! other attempt: one sent with it still out, or one sent before it and still on its way, is decided on the log it
//! finds, and commits if it can. What holds whichever goes first is that the key commits once, past the position the
//! refusal names, and that a repeat from then on gets that commit's first receipt.
use super::truth::{Caller, Run, Script, each_path, note, read, write};
use crate::Ending;
use std::cell::Cell;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{ReadOutcome, Receipt, WriteOutcome};
use temper_sim::{Failure, Options, Step};

const ORDER: &str = "attempted";
/// The node that holds the order's actor, and the node its caller is on, so that each attempt crosses the network.
const HOLDER: u64 = 1;
const CALLER: u64 = 2;

/// The holder has the order's actor, with nothing in its log.
fn held_with_nothing_in_its_log(run: &mut Run<Caller>) -> Result<(), Failure> {
    let looked = run.ask(HOLDER, ORDER, &read(ORDER))?;
    if matches!(looked.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        Ok(())
    } else {
        run.fail(format!("a read of an order with no moves was told {looked:?}"))
    }
}

/// Work goes on, but no frame arrives. Comes back with the first that waits.
fn short_of_any_frame(run: &mut Run<Caller>) -> Result<Option<u64>, Failure> {
    let frame = Cell::new(None);
    let not_carried = |step: &Step| {
        if let Step::NetCarry(id) = step {
            frame.set(frame.get().or(Some(*id)));
            return false;
        }
        true
    };
    run.sim.drive(&mut run.checks, not_carried, |_| false)?;
    Ok(frame.get())
}

/// The next frame on its way, which the script must have.
fn the_next_frame(run: &mut Run<Caller>) -> Result<u64, Failure> {
    match short_of_any_frame(run)? {
        Some(frame) => Ok(frame),
        None => run.fail("a call to an actor another node holds left no frame"),
    }
}

/// What a caller was told of its oldest attempt it has not been asked about yet.
fn told_of(run: &mut Run<Caller>, body: &[u8]) -> Option<WriteOutcome> {
    run.heard_of(body).and_then(|heard| heard.write_outcome())
}

/// Comes back with the position a refusal for no such record names, if it is one.
fn refused_at(run: &Run<Caller>, told: Option<WriteOutcome>) -> Result<Option<u64>, Failure> {
    match told {
        Some(WriteOutcome::Refused {
            reason: RefusedFor::NoSuchRecord,
            reflects,
        }) => Ok(reflects.position),
        other => run.fail(format!("an attempt on no such record was told {other:?}")),
    }
}

/// `Open` commits on the holder, with this frame still on its way.
fn the_record_is_made(run: &mut Run<Caller>, frame: u64) -> Result<(), Failure> {
    let opened = write("Open", ORDER, 1);
    run.send(HOLDER, ORDER, &opened)?;
    run.sim
        .drive(&mut run.checks, |step| *step != Step::NetCarry(frame), |_| false)?;
    match told_of(run, &opened) {
        Some(WriteOutcome::Committed { .. }) => Ok(()),
        other => run.fail(format!("a move that makes the record was told {other:?}")),
    }
}

/// The key committed once, past what the refusal named, and a repeat gets that commit's first receipt.
fn the_key_committed_once(run: &mut Run<Caller>, body: &[u8], refused_on: Option<u64>) -> Result<Receipt, Failure> {
    let log = run.log_on(HOLDER, ORDER)?;
    let held: Vec<&str> = log.iter().map(|commit| commit.action.as_str()).collect();
    if held != ["Open", "Note"] {
        return run.fail(format!("one key, asked more than once, left a log of {held:?}"));
    }
    let repeat = run.committed(CALLER, ORDER, body)?;
    if repeat.position != 1 || refused_on.is_some_and(|read| read >= repeat.position) {
        return run.fail(format!(
            "a key refused on a log as far as {refused_on:?} has the receipt {repeat:?}, and its log holds it at 1"
        ));
    }
    Ok(repeat)
}

/// A client out of patience sends a second attempt with its first still out. The first runs and is refused, the
/// record is made, and the second commits.
fn a_second_attempt_finds_the_record(run: &mut Run<Caller>) -> Result<(), Failure> {
    let asked = note(ORDER, 2, "a note");
    held_with_nothing_in_its_log(run)?;
    run.send(CALLER, ORDER, &asked)?;
    let first = the_next_frame(run)?;
    run.send(CALLER, ORDER, &asked)?;
    run.sim.apply(Step::NetCarry(first), &mut run.checks)?;
    let second = the_next_frame(run)?;
    let told = told_of(run, &asked);
    let refused_on = refused_at(run, told)?;
    the_record_is_made(run, second)?;
    run.sim.apply(Step::NetCarry(second), &mut run.checks)?;
    run.settle()?;
    match told_of(run, &asked) {
        Some(WriteOutcome::Committed { receipt }) if receipt.position == 1 => {}
        other => return run.fail(format!("a second attempt once the record is there was told {other:?}")),
    }
    the_key_committed_once(run, &asked, refused_on).map(drop)
}

/// A caller told unknown asks again, and its retry passes the first attempt on the way and is refused. The record is
/// made, and the first attempt arrives and commits. Its caller hears of that only by asking once more.
fn the_first_attempt_comes_last(run: &mut Run<Caller>) -> Result<(), Failure> {
    let asked = note(ORDER, 2, "a note");
    held_with_nothing_in_its_log(run)?;
    run.send(CALLER, ORDER, &asked)?;
    let first = the_next_frame(run)?;
    run.sim.apply(Step::NetBreak(CALLER, HOLDER), &mut run.checks)?;
    run.sim
        .drive(&mut run.checks, |step| !matches!(step, Step::NetCarry(_)), |_| false)?;
    match told_of(run, &asked) {
        Some(WriteOutcome::Unknown { .. }) => {}
        other => return run.fail(format!("an attempt whose connection broke was told {other:?}")),
    }
    run.send(CALLER, ORDER, &asked)?;
    run.sim
        .drive(&mut run.checks, |step| *step != Step::NetCarry(first), |_| false)?;
    let told = told_of(run, &asked);
    let refused_on = refused_at(run, told)?;
    the_record_is_made(run, first)?;
    run.sim.apply(Step::NetCarry(first), &mut run.checks)?;
    run.settle()?;
    the_key_committed_once(run, &asked, refused_on).map(drop)
}

pub fn run(seed: u64) -> Ending {
    let quiet = Options {
        faults: vec![],
        ..Options::default()
    };
    let paths: [(&str, Script<Caller>); 2] = [
        ("a second attempt finds the record", a_second_attempt_finds_the_record),
        ("the first attempt comes last", the_first_attempt_comes_last),
    ];
    each_path(seed, &quiet, &paths)
}
