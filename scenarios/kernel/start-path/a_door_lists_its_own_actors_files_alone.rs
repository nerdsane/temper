//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A door lists an unloaded actor's own files before anything claims it, as a real node's door asks the bucket: one
//! page under that actor's folder of files. Another actor whose name starts with this one's name is another actor, and
//! its files are not this one's. So a read of an actor with no files, beside one whose name only begins the same, is
//! answered absent with no claim, activation or snapshot, and a move that is not a first move is refused so, however
//! much its neighbour holds. The same with the seed's faults going on around the door.
use super::starting::{Heard, IDLE_MS, Orders, Run, an_order, move_of, orders_on_the_seam, read_of, scripted};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Failure, Options, Request};

type Script = Run<Orders>;

/// How many neighbours are made and asked beside, with the seed's faults going on.
const ROUNDS: usize = 4;
const STEPS_A_ROUND: usize = 300;

/// An actor, and its neighbour: another actor whose name starts with this one's.
fn neighbour_of(actor: &str) -> String {
    format!("{actor}-next")
}

/// The neighbour holds a record, so it has files, and this actor has none.
fn beside_a_neighbour_with_files(run: &mut Script, actor: &str) -> Result<(), Failure> {
    let neighbour = neighbour_of(actor);
    let ended = run.through_the_door(&neighbour, &move_of("Open", &neighbour, &format!("open-{neighbour}")))?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!(
            "a first move on {neighbour} was told {:?}",
            ended.write_outcome()
        ));
    }
    Ok(())
}

/// A read of this actor, which has no files, is answered absent and leaves nothing.
fn read_is_absent(run: &mut Script, actor: &str, asked: &str) -> Result<(), Failure> {
    let ended = run.through_the_door(actor, &read_of(actor))?;
    run.left_no_trace(actor, asked)?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!(
            "{asked} of {actor}, which has no files beside {} which has, was told {:?}",
            neighbour_of(actor),
            ended.read_outcome()
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let actor = &an_order("alone");
    beside_a_neighbour_with_files(run, actor)?;
    read_is_absent(run, actor, "a read")?;

    let moved = &an_order("alone-moved");
    beside_a_neighbour_with_files(run, moved)?;
    let ended = run.through_the_door(moved, &move_of("Note", moved, "note-alone"))?;
    run.left_no_trace(moved, "a move that isn't a first move")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!(
            "a move on {moved}, which has no files beside {} which has, was told {:?}",
            neighbour_of(moved),
            ended.write_outcome()
        ));
    }

    // The same with the seed's faults going on around the door, and the neighbours at work under them. Each neighbour
    // has its files before the faults' stretches begin, as `real` has in `a_read_of_nothing_claims_nothing`.
    for at in 0..ROUNDS {
        beside_a_neighbour_with_files(run, &an_order(&format!("alone-{at}")))?;
    }
    for at in 0..ROUNDS {
        let actor = an_order(&format!("alone-{at}"));
        run.heard.sends(Request {
            actor: neighbour_of(&actor),
            body: move_of("Note", &neighbour_of(&actor), &format!("work-{at}")),
        });
        run.sim.run(&mut run.heard)?;
        read_is_absent(run, &actor, "a read under faults")?;
    }
    run.sim.quiet(&mut run.heard)?;
    for at in 0..ROUNDS {
        run.left_no_trace(&an_order(&format!("alone-{at}")), "a read under faults")?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        steps: STEPS_A_ROUND,
        ..orders_on_the_seam()
    };
    scripted::<Orders>(seed, options, Heard::holding_ready_to_its_word(), script)
}
