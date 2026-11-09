//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A frame's copy runs nothing while its first read is still running, as well as after. The first read of a move on no
//! such record holds the actor's handler, the move that makes the record and the copy both come in behind it, and the
//! first read is refused. The copy must not then run on the log the record's move left, and commit the move its caller
//! is about to hear was refused.
use super::truth::{Run, Script, Truth, each_path, note, read, write};
use crate::Ending;
use std::cell::Cell;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Failure, Options, Step, World};

const ORDER: &str = "overlapped";
/// The node that holds the order's actor, and the node its caller is on, so that a frame crosses the network.
const HOLDER: u64 = 1;
const CALLER: u64 = 2;
/// The numbers of a script's moves, which is how [`Truth`] knows them.
const OPEN: i128 = 1;
const NOTE: i128 = 2;

fn a_copy_comes_in_with_the_run_open(run: &mut Run<Truth>) -> Result<(), Failure> {
    let looked = run.ask(HOLDER, ORDER, &read(ORDER))?;
    if !matches!(looked.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!("a read of an order with no moves was told {looked:?}"));
    }
    let asked = note(ORDER, NOTE, "a note");
    run.send(CALLER, ORDER, &asked)?;
    let on_its_way = Cell::new(None);
    let no_frame = |step: &Step| {
        if let Step::NetCarry(frame) = step {
            on_its_way.set(on_its_way.get().or(Some(*frame)));
            return false;
        }
        true
    };
    run.sim.drive(&mut run.checks, no_frame, |_| false)?;
    let Some(frame) = on_its_way.get() else {
        return run.fail("a call to an actor another node holds left no frame");
    };
    run.sim.apply(Step::NetCopy(frame), &mut run.checks)?;
    run.sim.apply(Step::NetCarry(frame), &mut run.checks)?;
    on_its_way.set(None);
    let just_a_look = |step: &Step| {
        no_frame(step);
        false
    };
    run.sim.drive(&mut run.checks, just_a_look, |_| false)?;
    let Some(copy) = on_its_way.get() else {
        return run.fail("a copy of a frame was not on its way");
    };
    let its_run_is_open = |world: &World<'_>| {
        world
            .nodes()
            .iter()
            .any(|node| node.id() == HOLDER && node.run_open(ORDER))
    };
    if !run.sim.drive(&mut run.checks, no_frame, its_run_is_open)? {
        return run.fail("the first read of a frame opened no run");
    }
    let opened = write("Open", ORDER, OPEN);
    run.send(HOLDER, ORDER, &opened)?;
    run.sim.apply(Step::NetCarry(copy), &mut run.checks)?;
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
    let made = run.heard_of(&opened).and_then(|heard| heard.write_outcome());
    if !matches!(made, Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!("a move that makes the record was told {made:?}"));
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

pub fn run(seed: u64) -> Ending {
    let quiet = Options {
        faults: vec![],
        ..Options::default()
    };
    let paths: [(&str, Script<Truth>); 1] = [("a copy comes in with the run open", a_copy_comes_in_with_the_run_open)];
    each_path(seed, &quiet, &paths)
}
