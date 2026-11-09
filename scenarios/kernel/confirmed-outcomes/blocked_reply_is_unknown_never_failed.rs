//! covers = ["S-COMMIT-02", "S-LOG-02"]
//! route = "dst"
//!
//! A holder that lost its actor stores a move, and the runtime blocks its reply. Its caller is told unknown,
//! never failed, since a later restore may still hold the move (L2-024, L2-064), and never committed, since
//! the holder has no right to say so. Three ways it goes, each with a real holder replaced:
//!
//! - The next owner fails before its first snapshot, and the one after it restores the move.
//! - With no failure at all, the file lands after the claim and before the new owner's listing.
//! - The move comes after the next owner's first snapshot, and no restore ever holds it.
//!
//! In the first two the later owner's snapshot carries the move and its check passes, so the move is confirmed
//! by that, from when it was written: a read finds it at the position it was written at, and the next commit
//! comes after it. In the last the move never happened: a read finds what the new owner committed. Each run then
//! goes on under the seed's faults, with the same order kept to what its callers heard.
use super::truth::{Run, Script, Truth, after_a_script, each_path, note, number_of, read, write};
use crate::Ending;
use temper_kernel::outcome::WriteOutcome;
use temper_sim::{Failure, IoId, Step, node_of};

const ORDER: &str = "late";
const OPENED: i128 = 1;
const ANSWERED: i128 = 2;
const LATE: i128 = 3;
const NEXT: i128 = 4;
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

fn not_on(node: u64) -> impl Fn(&Step) -> bool {
    move |step| node_of(step) != Some(node)
}
fn only_on(node: u64) -> impl Fn(&Step) -> bool {
    move |step| node_of(step) == Some(node)
}
fn to_the_bucket_from(node: u64) -> impl Fn(&Step) -> bool {
    move |step| matches!(step, Step::Apply(IoId::Storage(request)) if request.process.node == node)
}

fn node_1_stalls(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.sim.apply(Step::Pause(1), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[2, 3])
}

/// Node 2 claims the actor and has stored nothing yet.
fn node_2_claims(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.send(2, ORDER, &read(ORDER))?;
    let (off_node_1, stored) = (not_on(1), to_the_bucket_from(2));
    run.sim.drive(
        &mut run.checks,
        |step| off_node_1(step) && !stored(step),
        |world| world.owner_epoch(ORDER).is_some_and(|epoch| epoch > 1),
    )?;
    Ok(())
}

/// What the late move's caller heard must be unknown.
fn told_unknown(run: &mut Run<Truth>, late: &[u8]) -> Result<(), Failure> {
    run.settle()?;
    let Some(heard) = run.heard_of(late) else {
        return run.fail("a replaced holder's caller heard nothing");
    };
    let outcome = heard.write_outcome();
    if matches!(outcome, Some(WriteOutcome::Unknown { .. })) {
        Ok(())
    } else {
        run.fail(format!("a replaced holder's caller was told {outcome:?}"))
    }
}

/// A read from this node finds the late move at the position it was written at, and the next commit follows.
fn confirmed_from_when_it_was_written(run: &mut Run<Truth>, node: u64, position: u64) -> Result<(), Failure> {
    let (fields, reflects) = run.found(node, ORDER, &read(ORDER))?;
    if number_of(&fields, "last") != Some(LATE) || reflects.position != Some(position) {
        return run.fail(format!(
            "the later owner's snapshot carries the late move, and a read found {:?} at {reflects:?}",
            number_of(&fields, "last")
        ));
    }
    let next = run.committed(node, ORDER, &note(ORDER, NEXT, "after it"))?;
    if next.position != position + 1 {
        return run.fail(format!(
            "the next commit after the late move at {position} is at {}",
            next.position
        ));
    }
    Ok(())
}

fn the_next_owner_dies(run: &mut Run<Truth>) -> Result<(), Failure> {
    let opened = run.committed(1, ORDER, &write("Open", ORDER, OPENED))?;
    node_1_stalls(run)?;
    node_2_claims(run)?;
    run.sim.apply(Step::Resume(1), &mut run.checks)?;
    let late = note(ORDER, LATE, "late");
    run.send(1, ORDER, &late)?;
    run.sim.drive(&mut run.checks, only_on(1), |_| false)?;
    run.sim.apply(Step::Crash(2), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[3])?;
    confirmed_from_when_it_was_written(run, 3, opened.position + 1)?;
    told_unknown(run, &late)
}

fn the_file_lands_before_the_listing(run: &mut Run<Truth>) -> Result<(), Failure> {
    let opened = run.committed(1, ORDER, &write("Open", ORDER, OPENED))?;
    let from_1 = to_the_bucket_from(1);
    let late = note(ORDER, LATE, "late");
    run.send(1, ORDER, &late)?;
    run.sim.drive(&mut run.checks, |step| !from_1(step), |_| false)?;
    node_1_stalls(run)?;
    node_2_claims(run)?;
    run.sim.drive(&mut run.checks, &from_1, |_| false)?;
    run.sim.drive(&mut run.checks, not_on(1), |_| false)?;
    confirmed_from_when_it_was_written(run, 2, opened.position + 1)?;
    run.sim.apply(Step::Resume(1), &mut run.checks)?;
    told_unknown(run, &late)
}

fn after_the_next_owners_first_snapshot(run: &mut Run<Truth>) -> Result<(), Failure> {
    let opened = run.committed(1, ORDER, &write("Open", ORDER, OPENED))?;
    node_1_stalls(run)?;
    let answered = note(ORDER, ANSWERED, "answered");
    run.send(2, ORDER, &answered)?;
    run.sim.drive(&mut run.checks, not_on(1), |_| false)?;
    run.sim.apply(Step::Resume(1), &mut run.checks)?;
    let late = note(ORDER, LATE, "late");
    run.send(1, ORDER, &late)?;
    run.sim.drive(&mut run.checks, only_on(1), |_| false)?;
    run.sim.apply(Step::Crash(2), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[3])?;
    let (fields, reflects) = run.found(3, ORDER, &read(ORDER))?;
    if number_of(&fields, "last") != Some(ANSWERED) || reflects.position != Some(opened.position + 1) {
        return run.fail(format!(
            "after the next owner's first snapshot, a read found {:?} at {reflects:?}",
            number_of(&fields, "last")
        ));
    }
    match run.heard_of(&answered).and_then(|heard| heard.write_outcome()) {
        Some(WriteOutcome::Committed { receipt }) if receipt.position == opened.position + 1 => {}
        other => return run.fail(format!("the next owner's move was told {other:?}")),
    }
    told_unknown(run, &late)
}

pub fn run(seed: u64) -> Ending {
    let paths: [(&str, Script<Truth>); 3] = [
        ("the next owner dies", the_next_owner_dies),
        ("the file lands before the listing", the_file_lands_before_the_listing),
        (
            "after the next owner's first snapshot",
            after_the_next_owners_first_snapshot,
        ),
    ];
    each_path(seed, &after_a_script(), &paths)
}
