//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A door's listing is a request of the bucket, and one that never got there is asked again, inside its caller's time,
//! as a node asks the bucket again for whatever else of its own failed: one dropped request fails no caller. So a read
//! of an actor with no files, through a door whose first ask of the bucket is dropped, is told absent, and a move that
//! isn't a first move is told the step's refusal, with no claim, activation or snapshot, each time the seed's faults
//! leave the asking node alive. A door told a failure while no node went down is a door that gave up on one dropped
//! ask. Any other fault of the bucket's requests is not drawn here, since a second one on the same listing would say
//! nothing of the first: the seed's other faults go on around each ask.
use super::starting::{Heard, Orders, Run, an_order, move_of, orders_on_the_seam, read_of, scripted};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Event, Failure, FaultKind, Options};

type Script = Run<Orders>;

/// How many actors with no files a run asks of, each through a door whose first ask is dropped.
const UNHELD_ACTORS: usize = 12;

/// What came of one ask through a door whose first ask of the bucket is dropped: a typed failure is excused only if a
/// node went down while it was asked.
fn asked_once_dropped(run: &mut Script, actor: &str, body: &[u8]) -> Result<Option<Event>, Failure> {
    run.sim.drop_a_doors_next_ask();
    let deaths = run.sim.deaths();
    let from = run.a_node_up();
    let told = run.door_of(from, actor, body)?;
    let failed = told.as_ref().is_some_and(Event::found_no_connection);
    if failed && run.sim.deaths() == deaths {
        return run.fail(format!(
            "{actor} was asked through node {from}'s door, whose first ask of the bucket was dropped, and with no node \
             down its caller was told {told:?}"
        ));
    }
    Ok(told.filter(|_| !failed))
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let mut answered = 0;
    for at in 0..UNHELD_ACTORS {
        let read = an_order(&format!("dropped-read-{at}"));
        if let Some(told) = asked_once_dropped(run, &read, &read_of(&read))? {
            if !matches!(told.read_outcome(), Some(ReadOutcome::Absent { .. })) {
                return run.fail(format!(
                    "a read of {read}, which has no files, was told {:?}",
                    told.read_outcome()
                ));
            }
            answered += 1;
        }
        run.left_no_trace(&read, "a read whose door's first ask was dropped")?;
        let moved = an_order(&format!("dropped-move-{at}"));
        let note = format!("note-dropped-move-{at}");
        if let Some(told) = asked_once_dropped(run, &moved, &move_of("Note", &moved, &note))? {
            if !matches!(told.write_outcome(), Some(WriteOutcome::Refused { .. })) {
                return run.fail(format!(
                    "a move on {moved}, which has no files, was told {:?}",
                    told.write_outcome()
                ));
            }
            answered += 1;
        }
        run.left_no_trace(&moved, "a move whose door's first ask was dropped")?;
    }
    if answered == 0 {
        return run.fail(format!(
            "of {} asks through a door whose first ask was dropped, none was answered: this says nothing of asking again",
            2 * UNHELD_ACTORS
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = orders_on_the_seam();
    let faults = options
        .faults
        .iter()
        .copied()
        .filter(|kind| *kind != FaultKind::StoreReplyLost);
    let options = Options {
        faults: faults.collect(),
        ..options
    };
    scripted::<Orders>(seed, options, Heard::holding_ready_to_its_word(), script)
}
