//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A door lists an unloaded actor's files before anything claims it, and a listing is a read of the bucket like any
//! other: the seed's faults reach it. A listing that fails is a typed failure, never absent, so a node cut off from the
//! bucket can't say an actor has nothing, or refuse a move because it has nothing, however many have asked. Here the
//! seed's partitions, each of which takes the bucket from some node, come while the nodes work, and each time a node
//! is cut off its own door is asked of actors that have no files, then what the seed picks. What it hears is a typed
//! failure, or nothing until its listing can end. Once the cuts have healed the same door says those actors are absent
//! and has claimed none of them, so a door that fails everything is no door either. A call asked of a node lost for
//! good is taken by another node's door, as `Sim::call` says, and that door's answer is judged by its own node's cut.
use super::starting::{Heard, NODES, Orders, Run, an_order, move_of, orders_on_the_seam, read_of, scripted};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{CutShape, Failure, FaultKind, Options, Request, Schedule};

type Script = Run<Orders>;

/// How many cuts each run asks through, and how many transitions it gives a cut to come in.
const ROUNDS: usize = 6;
const MOST_STEPS_TO_A_CUT: usize = 3_000;
const STEPS_BETWEEN_ROUNDS: usize = 120;
/// In ten thousand transitions: another cut comes soon after the last has ended.
const CUT_RATE: u32 = 500;
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 20;

/// A node up that the seed's partition has cut off from the bucket, once there is one.
fn a_node_cut_off(run: &mut Script) -> Result<Option<u64>, Failure> {
    for _ in 0..MOST_STEPS_TO_A_CUT {
        let cut = run.sim.cut_off_from_the_bucket();
        if let Some(node) = run.up().into_iter().find(|node| cut.contains(node)) {
            return Ok(Some(node));
        }
        run.sim.run_for(1, &mut run.heard)?;
    }
    Ok(None)
}

/// The door that takes a call asked of this node, if cut off from the bucket, says nothing of this actor's files.
fn says_nothing_of_it(run: &mut Script, from: u64, actor: &str, body: &[u8]) -> Result<(), Failure> {
    let (took, told) = run.whose_door_of(from, actor, body)?;
    if !run.sim.cut_off_from_the_bucket().contains(&took) {
        return Ok(());
    }
    let read = told.as_ref().and_then(|ended| ended.read_outcome());
    let moved = told.as_ref().and_then(|ended| ended.write_outcome());
    if *body == read_of(actor) {
        if matches!(read, Some(ReadOutcome::Absent { .. })) {
            return run.fail(format!(
                "node {took} is cut off from the bucket, so no listing of {actor} can have ended, and its door told a read {read:?}"
            ));
        }
    } else if matches!(moved, Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!(
            "node {took} is cut off from the bucket, so no listing of {actor} can have ended, and its door told a move {moved:?}"
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let real = &an_order("real");
    let position = run.committed(NODES[0], real, "Open")?;
    run.heard.answered(real, position);
    for at in 0..WORKLOAD {
        run.heard.sends(Request {
            actor: real.to_owned(),
            body: move_of("Note", real, &format!("work-{at}")),
        });
    }

    let mut picks = Schedule::stream(run.seed, "door");
    let mut asked = Vec::new();
    for round in 0..ROUNDS {
        let Some(from) = a_node_cut_off(run)? else {
            break;
        };
        let nothing = an_order(&format!("nothing-{round}"));
        says_nothing_of_it(run, from, &nothing, &read_of(&nothing))?;
        let then = match picks.choose(3) {
            0 => move_of("Note", &nothing, &format!("note-{round}")),
            1 => move_of("Picky", &nothing, &format!("picky-{round}")),
            _ => read_of(&nothing),
        };
        says_nothing_of_it(run, from, &nothing, &then)?;
        asked.push(nothing);
        run.sim.run_for(STEPS_BETWEEN_ROUNDS, &mut run.heard)?;
    }
    if asked.is_empty() {
        return run.fail("the seed's partitions never took the bucket from a node up: nothing tested");
    }

    run.sim.quiet(&mut run.heard)?;
    for nothing in &asked {
        run.left_no_trace(nothing, "a door cut off from the bucket")?;
        if run.heard_of(&read_of(nothing)).is_none() {
            return run.fail(format!(
                "a read of {nothing} through a door cut off never ended, with the cut healed"
            ));
        }
        let ended = run.through_the_door(nothing, &read_of(nothing))?;
        run.left_no_trace(nothing, "a door once the cut had healed")?;
        if !matches!(ended.read_outcome(), Some(ReadOutcome::Absent { .. })) {
            return run.fail(format!(
                "a read of {nothing}, which has no files, once the cuts healed was told {:?}",
                ended.read_outcome()
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        rates: vec![(FaultKind::Partition, CUT_RATE)],
        cut_shapes: vec![
            CutShape::PeersAndBucket,
            CutShape::SideFromBucket,
            CutShape::AllFromBucket,
        ],
        ..orders_on_the_seam()
    };
    scripted::<Orders>(seed, options, Heard::holding_ready_to_its_word(), script)
}
