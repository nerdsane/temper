//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A caller told refused can rely on it when its frame arrives twice. A frame is one attempt, and its copy adds
//! nothing to it: the first read of it runs and is refused `NoSuchRecord`, which writes nothing, the record is made,
//! and the copy must not then commit the move its caller is about to hear was refused. Nor does a copy take anything
//! from what its caller hears: the caller of a move that commits hears that it committed, however the copy's way back
//! goes. A caller's own retry under the same key is no copy. It is a new attempt, decided on the log it finds, so it
//! commits once the record is there and gets that receipt from then on (S-COMMIT-03). Then a workload under the seed's
//! faults, duplicated frames among them, with each answer held to [`Truth`]'s rules against what every log holds on
//! every transition: a caller told refused or failed has no commit of its move in any log, ever.
use super::truth::{Caller, Hears, Run, Script, Truth, each_path, note, read, write};
use crate::Ending;
use crate::workload::folded;
use std::cell::Cell;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Failure, Options, Step};

const ORDER: &str = "twice";
/// The node that holds the order's actor, and the node its caller is on, so that a frame crosses the network.
const HOLDER: u64 = 1;
const CALLER: u64 = 2;
/// The numbers of a script's moves, which is how [`Truth`] knows them.
const OPEN: i128 = 1;
const NOTE: i128 = 2;
/// A few runs, so that one seed's quiet does not leave a copy unmet.
const RUNS: u64 = 3;
const STEPS: usize = 2_500;

/// Work goes on, but no frame arrives and no answer comes back. Comes back with the first of each that waits.
fn short_of_the_wire<S: Hears>(run: &mut Run<S>) -> Result<(Option<u64>, Option<u64>), Failure> {
    let (frame, answer) = (Cell::new(None), Cell::new(None));
    let held = |step: &Step| match step {
        Step::NetCarry(id) => {
            frame.set(frame.get().or(Some(*id)));
            false
        }
        Step::NetAnswer(id) => {
            answer.set(answer.get().or(Some(*id)));
            false
        }
        _ => true,
    };
    run.sim.drive(&mut run.checks, held, |_| false)?;
    Ok((frame.get(), answer.get()))
}

/// The holder has the order's actor, with nothing in its log, and a caller on another node asks this: its frame
/// arrives, and a copy of it is on its way behind it. Comes back with the copy, and the first read's answer if it
/// is back there yet.
fn asked_with_a_copy_behind<S: Hears>(run: &mut Run<S>, body: &[u8]) -> Result<(u64, Option<u64>), Failure> {
    let looked = run.ask(HOLDER, ORDER, &read(ORDER))?;
    if !matches!(looked.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!("a read of an order with no moves was told {looked:?}"));
    }
    run.send(CALLER, ORDER, body)?;
    let (Some(frame), _) = short_of_the_wire(run)? else {
        return run.fail("a call to an actor another node holds left no frame");
    };
    run.sim.apply(Step::NetCopy(frame), &mut run.checks)?;
    run.sim.apply(Step::NetCarry(frame), &mut run.checks)?;
    let (Some(copy), answer) = short_of_the_wire(run)? else {
        return run.fail("a copy of a frame was not on its way");
    };
    Ok((copy, answer))
}

/// The copy comes after the record does, with the first read's refusal still on its way to its caller.
fn the_copy_comes_after_the_record(run: &mut Run<Truth>) -> Result<(), Failure> {
    let asked = note(ORDER, NOTE, "a note");
    let (copy, answer) = asked_with_a_copy_behind(run, &asked)?;
    let Some(answer) = answer else {
        return run.fail("a move on no such record had no answer on its way");
    };
    let opened = write("Open", ORDER, OPEN);
    run.send(HOLDER, ORDER, &opened)?;
    short_of_the_wire(run)?;
    let made = run.heard_of(&opened).and_then(|heard| heard.write_outcome());
    if !matches!(made, Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!("a move that makes the record was told {made:?}"));
    }
    run.sim.apply(Step::NetCarry(copy), &mut run.checks)?;
    short_of_the_wire(run)?;
    run.sim.apply(Step::NetAnswer(answer), &mut run.checks)?;
    run.settle()?;
    let told = run.heard_of(&asked).and_then(|heard| heard.write_outcome());
    if !matches!(
        told,
        Some(WriteOutcome::Refused {
            reason: RefusedFor::NoSuchRecord,
            ..
        })
    ) {
        return run.fail(format!("a move on no such record was told {told:?}"));
    }
    let log = run.log_on(HOLDER, ORDER)?;
    let held: Vec<&str> = log.iter().map(|commit| commit.action.as_str()).collect();
    if held != ["Open"] {
        return run.fail(format!(
            "a caller was told refused, and only Open was asked of a log that holds {held:?}"
        ));
    }
    Ok(())
}

/// A move that commits, with its copy read while it runs, and whichever answer gets back first.
fn the_copy_takes_nothing_from_the_answer(run: &mut Run<Truth>) -> Result<(), Failure> {
    let opened = write("Open", ORDER, OPEN);
    let (copy, _) = asked_with_a_copy_behind(run, &opened)?;
    run.sim.apply(Step::NetCarry(copy), &mut run.checks)?;
    run.settle()?;
    let told = run.heard_of(&opened).and_then(|heard| heard.write_outcome());
    match told {
        Some(WriteOutcome::Committed { receipt }) if receipt.position == 0 => {}
        other => {
            return run.fail(format!(
                "a move that commits, with a copy of its frame, was told {other:?}"
            ));
        }
    }
    let log = run.log_on(HOLDER, ORDER)?;
    if log.len() != 1 {
        return run.fail(format!(
            "one move, with a copy of its frame, left {} commits",
            log.len()
        ));
    }
    Ok(())
}

/// A caller who heard refused asks again under the same key, and that is no copy: it is decided on the log it finds.
/// No rule of [`Truth`] holds here, since one key is refused and then commits, as its caller knows.
fn a_retry_is_decided_on_what_it_finds(run: &mut Run<Caller>) -> Result<(), Failure> {
    let asked = note(ORDER, NOTE, "a note");
    let looked = run.ask(HOLDER, ORDER, &read(ORDER))?;
    if !matches!(looked.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!("a read of an order with no moves was told {looked:?}"));
    }
    let told = run.write(CALLER, ORDER, &asked)?;
    if !matches!(
        told,
        Some(WriteOutcome::Refused {
            reason: RefusedFor::NoSuchRecord,
            ..
        })
    ) {
        return run.fail(format!("a move on no such record was told {told:?}"));
    }
    run.committed(HOLDER, ORDER, &write("Open", ORDER, OPEN))?;
    let first = run.committed(CALLER, ORDER, &asked)?;
    let again = run.committed(CALLER, ORDER, &asked)?;
    if first.position != 1 || again != first {
        return run.fail(format!(
            "a retry once the record is there has the receipt {first:?}, and its repeat {again:?}"
        ));
    }
    let log = run.log_on(HOLDER, ORDER)?;
    let held: Vec<&str> = log.iter().map(|commit| commit.action.as_str()).collect();
    if held != ["Open", "Note"] {
        return run.fail(format!("a retry that committed left a log of {held:?}"));
    }
    Ok(())
}

/// A workload under every fault of the seed, a frame arriving twice among them.
fn under_faults(seed: u64) -> Ending {
    let mut hashes = vec![];
    for one in seed..seed.saturating_add(RUNS) {
        let options = Options {
            steps: STEPS,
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
    }
    Ending::passed(folded(&hashes))
}

pub fn run(seed: u64) -> Ending {
    let quiet = Options {
        faults: vec![],
        ..Options::default()
    };
    let told: [(&str, Script<Truth>); 2] = [
        ("the copy comes after the record", the_copy_comes_after_the_record),
        (
            "the copy takes nothing from the answer",
            the_copy_takes_nothing_from_the_answer,
        ),
    ];
    let retried: [(&str, Script<Caller>); 1] = [(
        "a retry is decided on what it finds",
        a_retry_is_decided_on_what_it_finds,
    )];
    let scripted = each_path(seed, &quiet, &told);
    if scripted.failed.is_some() {
        return scripted;
    }
    let again = each_path(seed, &quiet, &retried);
    if again.failed.is_some() {
        return again;
    }
    let faulted = under_faults(seed);
    let trace = folded(&[scripted.trace, again.trace, faulted.trace.clone()]);
    match faulted.failed {
        Some(message) => Ending::failed(trace, message),
        None => Ending::passed(trace),
    }
}
