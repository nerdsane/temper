//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A frame's copy runs nothing however late it comes. A holder keeps the frames of only a few boots of a sending
//! node, so a copy can come after the boot it belongs to has gone from that memory: its sender restarted that often
//! while it was on its way. The first read of its frame was refused, the record is made, and the copy must not then
//! commit the move its caller was told was refused. Each boot's own first frame is still read, and a copy of a frame
//! of the newest boot still runs nothing, so a node that restarts often is never taken for a copy of itself.
use super::truth::{PAST_ANY_LEASE_MS, Run, Script, Truth, each_path, note, read, write};
use crate::Ending;
use std::cell::Cell;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Event, Failure, Options, Step};

const ORDER: &str = "outlasted";
/// The node that holds the order's actor, and the node its caller is on, so that a frame crosses the network.
const HOLDER: u64 = 1;
const CALLER: u64 = 2;
/// The numbers of a script's moves, which is how [`Truth`] knows them.
const OPEN: i128 = 1;
const NOTE: i128 = 2;
/// Restarts of the caller's node, each with a frame the holder reads. More than a holder remembers, whatever it counts.
const RESTARTS: usize = 6;

/// A frame that must stay on its way while the rest of the run goes on, if there is one.
#[derive(Clone, Copy)]
struct Behind(Option<u64>);
impl Behind {
    fn lets(self, step: &Step) -> bool {
        self.0.is_none_or(|frame| *step != Step::NetCarry(frame))
    }
}

/// Asks, with this frame still on its way, and comes back with what the caller heard.
fn asked(run: &mut Run<Truth>, behind: Behind, from: u64, body: &[u8]) -> Result<Event, Failure> {
    run.send(from, ORDER, body)?;
    run.sim.drive(&mut run.checks, |step| behind.lets(step), |_| false)?;
    if let Some(heard) = run.heard_of(body) {
        return Ok(heard);
    }
    let up = run.up();
    run.sim
        .pass_where(PAST_ANY_LEASE_MS, |step| behind.lets(step), &up, &mut run.checks)?;
    match run.heard_of(body) {
        Some(heard) => Ok(heard),
        None => run.fail(format!(
            "{ORDER} was asked from node {from} and its caller heard nothing"
        )),
    }
}

/// The caller's node restarts, each boot of it asking something the holder must read, with this frame on its way.
fn the_caller_restarts(run: &mut Run<Truth>, behind: Behind) -> Result<(), Failure> {
    for boot in 0..RESTARTS {
        run.sim.apply(Step::Crash(CALLER), &mut run.checks)?;
        run.sim.apply(Step::Boot(CALLER), &mut run.checks)?;
        let heard = asked(run, behind, CALLER, &read(ORDER))?;
        if !matches!(heard.read_outcome(), Some(ReadOutcome::Absent { .. })) {
            return run.fail(format!(
                "restart {boot} of the caller's node, whose read was told {heard:?}"
            ));
        }
    }
    Ok(())
}

/// The holder has the order's actor with nothing in its log, and a caller on another node asks a move: its frame is
/// read and refused, its caller hears so, and a copy of it stays on its way. Comes back with the copy.
fn refused_with_a_copy_behind(run: &mut Run<Truth>, body: &[u8]) -> Result<u64, Failure> {
    run.send(CALLER, ORDER, body)?;
    let on_its_way = Cell::new(None);
    let not_carried = |step: &Step| {
        if let Step::NetCarry(frame) = step {
            on_its_way.set(on_its_way.get().or(Some(*frame)));
            return false;
        }
        true
    };
    run.sim.drive(&mut run.checks, not_carried, |_| false)?;
    let Some(frame) = on_its_way.get() else {
        return run.fail("a call to an actor another node holds left no frame");
    };
    run.sim.apply(Step::NetCopy(frame), &mut run.checks)?;
    run.sim.apply(Step::NetCarry(frame), &mut run.checks)?;
    on_its_way.set(None);
    run.sim.drive(&mut run.checks, not_carried, |_| false)?;
    let Some(copy) = on_its_way.get() else {
        return run.fail("a copy of a frame was not on its way");
    };
    let told = run.heard_of(body).and_then(|heard| heard.write_outcome());
    if !matches!(
        told,
        Some(WriteOutcome::Refused {
            reason: RefusedFor::NoSuchRecord,
            ..
        })
    ) {
        return run.fail(format!("a move on no such record was told {told:?}"));
    }
    Ok(copy)
}

/// The record is made and the copy comes, and only the move that made it is in the log.
fn the_copy_comes_after_the_record(run: &mut Run<Truth>, copy: u64) -> Result<(), Failure> {
    let heard = asked(run, Behind(Some(copy)), HOLDER, &write("Open", ORDER, OPEN))?;
    if !matches!(heard.write_outcome(), Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!("a move that makes the record was told {heard:?}"));
    }
    run.sim.apply(Step::NetCarry(copy), &mut run.checks)?;
    run.settle()?;
    let log = run.log_on(HOLDER, ORDER)?;
    let held: Vec<&str> = log.iter().map(|commit| commit.action.as_str()).collect();
    if held != ["Open"] {
        return run.fail(format!(
            "a caller was told refused, and only Open was asked of a log that holds {held:?}"
        ));
    }
    Ok(())
}

fn held_with_nothing_in_its_log(run: &mut Run<Truth>) -> Result<(), Failure> {
    let looked = run.ask(HOLDER, ORDER, &read(ORDER))?;
    if matches!(looked.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        Ok(())
    } else {
        run.fail(format!("a read of an order with no moves was told {looked:?}"))
    }
}

/// A frame of the first boot is refused, and its copy comes only after that boot is gone from what the holder keeps.
fn the_copy_outlasts_its_boot(run: &mut Run<Truth>) -> Result<(), Failure> {
    held_with_nothing_in_its_log(run)?;
    let copy = refused_with_a_copy_behind(run, &note(ORDER, NOTE, "a note"))?;
    the_caller_restarts(run, Behind(Some(copy)))?;
    the_copy_comes_after_the_record(run, copy)
}

/// The boots come first, and a frame of the newest one is refused: its copy still runs nothing.
fn the_newest_boot_keeps_its_frames(run: &mut Run<Truth>) -> Result<(), Failure> {
    held_with_nothing_in_its_log(run)?;
    the_caller_restarts(run, Behind(None))?;
    let copy = refused_with_a_copy_behind(run, &note(ORDER, NOTE, "a note"))?;
    the_copy_comes_after_the_record(run, copy)
}

pub fn run(seed: u64) -> Ending {
    let quiet = Options {
        faults: vec![],
        ..Options::default()
    };
    let paths: [(&str, Script<Truth>); 2] = [
        ("the copy outlasts its boot", the_copy_outlasts_its_boot),
        ("the newest boot keeps its frames", the_newest_boot_keeps_its_frames),
    ];
    each_path(seed, &quiet, &paths)
}
