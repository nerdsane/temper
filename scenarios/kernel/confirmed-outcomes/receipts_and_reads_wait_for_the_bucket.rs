//! covers = ["S-LOG-02"]
//! route = "dst"
//!
//! A receipt, and a read that reflects the move, wait for the bucket. With the file on its way, the holder's own
//! disk holds the commit and its handlers see it, and no caller has heard anything. Two ways on from there:
//!
//! - The file lands. The move gets its receipt and the read finds it, and the node dies with its disk the moment
//!   they have. Another node restores the move at the position its receipt named: it lived on no one disk.
//! - The node dies with its disk first. Its callers are told unknown and failed, never committed or found, and
//!   another node finds what the bucket has: confirmation never rested on that disk.
//!
//! Each run then goes on under the seed's faults, with the same order kept to what its callers heard.
use super::truth::{
    Hears, Run, Script, Truth, after_a_script, each_path, note, number_of, read, said_of_read, value_in, write,
};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Failure, IoId, Step};

const ORDER: &str = "waiting";
const OPENED: i128 = 1;
const HELD: i128 = 2;
/// The caller's node, which no fault here touches.
const CALLER: u64 = 2;
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

fn to_the_bucket_from_1(step: &Step) -> bool {
    matches!(step, Step::Apply(IoId::Storage(request)) if request.process.node == 1)
}

/// A move's commit is on node 1's disk and a read has run after it, with node 1's file still on its way. No
/// caller may have heard. Returns the two bodies asked.
fn held_back(run: &mut Run<Truth>) -> Result<(Vec<u8>, Vec<u8>), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, OPENED))?;
    let (held, seeing) = (note(ORDER, HELD, "held"), read(ORDER));
    run.send(CALLER, ORDER, &held)?;
    let keep_back = |step: &Step| !to_the_bucket_from_1(step);
    run.sim.drive(&mut run.checks, keep_back, |_| false)?;
    run.send(CALLER, ORDER, &seeing)?;
    run.sim.drive(&mut run.checks, keep_back, |_| false)?;
    let log = run.log_on(1, ORDER)?;
    if !log.last().is_some_and(|commit| value_in(commit) == Some(HELD)) {
        return run.fail(format!(
            "the holder's disk was to hold the move with its file held back, and it holds {} commits",
            log.len()
        ));
    }
    let early = run.checks.calls().len();
    if early != 0 {
        return run.fail(format!("with the file on its way, {early} callers heard an answer"));
    }
    Ok((held, seeing))
}

fn the_file_lands(run: &mut Run<Truth>) -> Result<(), Failure> {
    let (held, seeing) = held_back(run)?;
    run.settle()?;
    let receipt = match run.heard_of(&held).and_then(|heard| heard.write_outcome()) {
        Some(WriteOutcome::Committed { receipt }) if receipt.actor == ORDER => receipt,
        other => return run.fail(format!("with the file landed, the move was told {other:?}")),
    };
    let outcome = run.heard_of(&seeing).and_then(|heard| heard.read_outcome());
    let saw_it = match &outcome {
        Some(ReadOutcome::Found { fields, reflects }) => {
            number_of(fields, "last") == Some(HELD) && reflects.position == Some(receipt.position)
        }
        _ => false,
    };
    if !saw_it {
        return run.fail(format!(
            "with the file landed, the read was told {}",
            said_of_read(&outcome)
        ));
    }
    run.sim.apply(Step::LoseNode(1), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[2, 3])?;
    let (fields, reflects) = run.found(3, ORDER, &read(ORDER))?;
    if number_of(&fields, "last") != Some(HELD) || reflects.position != Some(receipt.position) {
        return run.fail(format!(
            "the node that held a confirmed move was lost with its disk, and a restore reads {:?} at {reflects:?}, for {receipt:?}",
            number_of(&fields, "last")
        ));
    }
    Ok(())
}

fn the_node_dies_first(run: &mut Run<Truth>) -> Result<(), Failure> {
    let (held, seeing) = held_back(run)?;
    let keep_back = |step: &Step| !to_the_bucket_from_1(step);
    run.sim.apply(Step::LoseNode(1), &mut run.checks)?;
    run.sim
        .pass_where(LEASE_PASSED_MS, keep_back, &[2, 3], &mut run.checks)?;
    let outcome = run.heard_of(&held).and_then(|heard| heard.write_outcome());
    if !matches!(outcome, Some(WriteOutcome::Unknown { .. })) {
        return run.fail(format!(
            "a move on one lost disk, its file never landed, was told {outcome:?}"
        ));
    }
    let outcome = run.heard_of(&seeing).and_then(|heard| heard.read_outcome());
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!(
            "a read that saw a move on one lost disk was told {}",
            said_of_read(&outcome)
        ));
    }
    // The next holder lists what the bucket has, with the lost node's file still on its way.
    let looked = read(ORDER);
    run.send(3, ORDER, &looked)?;
    run.sim.drive(&mut run.checks, keep_back, |_| false)?;
    let outcome = run.heard_of(&looked).and_then(|heard| heard.read_outcome());
    let held_only_the_first = match &outcome {
        Some(ReadOutcome::Found { fields, reflects }) => {
            number_of(fields, "last") == Some(OPENED) && reflects.position == Some(0)
        }
        _ => false,
    };
    if !held_only_the_first {
        return run.fail(format!(
            "the bucket held only the first move, and a restore was told {}",
            said_of_read(&outcome)
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let paths: [(&str, Script<Truth>); 2] = [
        ("the file lands", the_file_lands),
        ("the node dies first", the_node_dies_first),
    ];
    each_path(seed, &after_a_script(), &paths)
}
