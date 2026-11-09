//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A start is excused its first snapshot only for an actor that exists. A read, or a move that isn't a first move, on
//! an unloaded actor first lists that actor's files, read-only, and with none it is answered absent, with no claim,
//! activation or snapshot. A first move the step refuses on the blank record gets that refusal the same way. A listing
//! that fails is a typed failure, never absent. A first move that goes through claims as ever, and an unloaded actor
//! with files loads as ever.
use super::starting::{Heard, IDLE_MS, NODES, Run, move_of, read_of, scripted, the_table};
use crate::Ending;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Event, Failure, Options};
use temper_step::TransitionTable;

#[derive(Debug)]
pub struct StartsApp;
impl MoveTable for StartsApp {
    fn table() -> TransitionTable {
        the_table()
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-orders".to_owned(),
            control_position: 1,
        }
    }
}
type Orders = MachineFrom<StartsApp>;
type Script = Run<Orders>;

/// How a call through the door ended.
fn through_the_door(run: &mut Script, actor: &str, body: &[u8]) -> Result<Event, Failure> {
    run.sim.call(NODES[0], actor, body, &mut run.heard)?;
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;
    match run.heard_of(body) {
        Some(event) => Ok(event),
        None => run.fail(format!("{actor} was asked through the door and said nothing")),
    }
}

fn no_trace_of(run: &Script, actor: &str, asked: &str) -> Result<(), Failure> {
    let world = run.sim.world();
    let owner = world.owner_epoch(actor);
    let files = world.stored_files(actor);
    let claimed = run.heard.claimed.contains(actor);
    let ran = run.heard.ran.contains(actor);
    if owner.is_some() || !files.is_empty() || claimed || ran {
        return run.fail(format!(
            "{asked} on {actor}, which has no files, left owner epoch {owner:?}, files {files:?}, a claim {claimed}, a handler {ran}"
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let read = "nothing-read";
    let ended = through_the_door(run, read, &read_of(read))?;
    no_trace_of(run, read, "a read")?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!("a read of nothing was told {:?}", ended.read_outcome()));
    }

    let moved = "nothing-moved";
    let ended = through_the_door(run, moved, &move_of("Note", moved, "note-nothing"))?;
    no_trace_of(run, moved, "a move that isn't a first move")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!("a move on nothing was told {:?}", ended.write_outcome()));
    }

    let refused = "nothing-refused";
    let ended = through_the_door(run, refused, &move_of("Picky", refused, "picky-nothing"))?;
    no_trace_of(run, refused, "a first move the step refuses")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!("a refused first move was told {:?}", ended.write_outcome()));
    }

    // A listing that fails says nothing of what is there, so nothing is said to be absent.
    run.sim.fail_listings(true);
    let unlisted = "nothing-unlisted";
    let ended = through_the_door(run, unlisted, &read_of(unlisted))?;
    no_trace_of(run, unlisted, "a read whose listing failed")?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!("a read whose listing failed was told {:?}", ended.read_outcome()));
    }
    let ended = through_the_door(run, unlisted, &move_of("Note", unlisted, "note-unlisted"))?;
    no_trace_of(run, unlisted, "a move whose listing failed")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Failed { .. })) {
        return run.fail(format!("a move whose listing failed was told {:?}", ended.write_outcome()));
    }
    run.sim.fail_listings(false);

    // A first move that goes through makes an actor, and an actor with files loads for whoever asks.
    let real = "real";
    let ended = through_the_door(run, real, &move_of("Open", real, "open-real"))?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!("a first move was told {:?}", ended.write_outcome()));
    }
    run.pass(4 * IDLE_MS)?;
    if !run.heard.unloaded.contains(real) {
        return run.fail("an idle actor never unloaded: this says nothing of waking one");
    }
    let ended = through_the_door(run, real, &read_of(real))?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Found { .. })) {
        return run.fail(format!("a read of an unloaded actor with files was told {:?}", ended.read_outcome()));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    scripted::<Orders>(seed, options, Heard::default(), script)
}
