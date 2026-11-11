//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A start is excused its first snapshot only for an actor that exists. A read, or a move that isn't a first move, on
//! an unloaded actor first lists that actor's files, read-only, and with none it is answered absent, with no claim,
//! activation or snapshot. A first move the step refuses on the blank record gets that refusal the same way. A listing
//! that fails is a typed failure, never absent. A first move that goes through claims as ever, and an unloaded actor
//! with files loads as ever. The door says the same with the seed's faults going on around it.
use super::starting::{Heard, IDLE_MS, Orders, Run, an_order, move_of, orders_on_the_seam, read_of, scripted};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Failure, Options, Request};

type Script = Run<Orders>;

/// How many times the door is asked of nothing with faults going on, and how long each stretch of them lasts.
const ROUNDS: usize = 5;
const STEPS_A_ROUND: usize = 300;

fn script(run: &mut Script) -> Result<(), Failure> {
    let read = &an_order("nothing-read");
    let ended = run.through_the_door(read, &read_of(read))?;
    run.left_no_trace(read, "a read")?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!("a read of nothing was told {:?}", ended.read_outcome()));
    }

    let moved = &an_order("nothing-moved");
    let ended = run.through_the_door(moved, &move_of("Note", moved, "note-nothing"))?;
    run.left_no_trace(moved, "a move that isn't a first move")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!("a move on nothing was told {:?}", ended.write_outcome()));
    }

    let refused = &an_order("nothing-refused");
    let ended = run.through_the_door(refused, &move_of("Picky", refused, "picky-nothing"))?;
    run.left_no_trace(refused, "a first move the step refuses")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!("a refused first move was told {:?}", ended.write_outcome()));
    }

    // A listing that fails says nothing of what is there, so nothing is said to be absent.
    run.sim.fail_listings(true);
    let unlisted = &an_order("nothing-unlisted");
    let ended = run.through_the_door(unlisted, &read_of(unlisted))?;
    run.left_no_trace(unlisted, "a read whose listing failed")?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!(
            "a read whose listing failed was told {:?}",
            ended.read_outcome()
        ));
    }
    let ended = run.through_the_door(unlisted, &move_of("Note", unlisted, "note-unlisted"))?;
    run.left_no_trace(unlisted, "a move whose listing failed")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Failed { .. })) {
        return run.fail(format!(
            "a move whose listing failed was told {:?}",
            ended.write_outcome()
        ));
    }
    run.sim.fail_listings(false);

    // A first move that goes through makes an actor, and an actor with files loads for whoever asks.
    let real = &an_order("real");
    let ended = run.through_the_door(real, &move_of("Open", real, "open-real"))?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!("a first move was told {:?}", ended.write_outcome()));
    }
    run.pass(4 * IDLE_MS)?;
    if !run.heard.unloaded.contains(real) {
        return run.fail("an idle actor never unloaded: this says nothing of waking one");
    }
    let ended = run.through_the_door(real, &read_of(real))?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Found { .. })) {
        return run.fail(format!(
            "a read of an unloaded actor with files was told {:?}",
            ended.read_outcome()
        ));
    }

    // The same with the seed's faults going on around the door.
    for at in 0..ROUNDS {
        run.heard.sends(Request {
            actor: real.to_owned(),
            body: move_of("Note", real, &format!("work-{at}")),
        });
        run.sim.run(&mut run.heard)?;
        let read = an_order(&format!("nothing-read-{at}"));
        let ended = run.through_the_door(&read, &read_of(&read))?;
        run.left_no_trace(&read, "a read under faults")?;
        if !matches!(ended.read_outcome(), Some(ReadOutcome::Absent { .. })) {
            return run.fail(format!(
                "a read of nothing under faults was told {:?}",
                ended.read_outcome()
            ));
        }
    }
    run.sim.quiet(&mut run.heard)?;
    for at in 0..ROUNDS {
        run.left_no_trace(&an_order(&format!("nothing-read-{at}")), "a read under faults")?;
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
