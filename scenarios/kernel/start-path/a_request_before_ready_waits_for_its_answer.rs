//! covers = ["S-CLUSTER-03"]
//! route = "dst"
//!
//! Requests that arrive before an actor is ready wait for the ready actor's answer or its typed failure. v1 refused 74
//! requests during one deploy. Here nothing goes wrong at all, and the nodes run as a node's program configures them,
//! so this holds of what a real node does. Orders are held and every node dies, some seeds past when their timers fall
//! due. The moment the nodes are back, before anything has recovered or any node has a lease, a read and a move come
//! for each order. With no fault there is nothing to fail for, so each waits and gets its answer: the read finds the
//! order at or past what it answered before the nodes died, and the move commits. A request told its node isn't ready,
//! or one that stays unanswered, is what this is here to see.
use super::starting::{
    Heard, NODES, Orders, PAST_ANY_LEASE_MS, Run, an_order, how_it_ended, move_of, orders_on_the_seam, read_of,
    scripted,
};
use crate::Ending;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::start::ReadAnswer;
use temper_sim::{Failure, Options, Schedule};

type Script = Run<Orders>;

const HELD: [&str; 3] = ["r1", "r2", "r3"];
/// How long every node stays down: from before anything is due to after everything is.
const DOWN_MS: [u64; 2] = [1_000, 90_000];
/// How long one of these may wait with no fault going on: its node's lease, the old holder's, and any start.
const WAITS_AT_MOST_MS: u64 = 4 * PAST_ANY_LEASE_MS;

fn script(run: &mut Script) -> Result<(), Failure> {
    let held = HELD.map(an_order);
    let mut last_answered = Vec::new();
    for (from, order) in NODES.into_iter().zip(&held) {
        run.committed(from, order, "Hold")?;
        last_answered.push(run.committed(from, order, "Note")?);
    }
    run.every_node_dies()?;
    for (order, position) in held.iter().zip(&last_answered) {
        run.heard.reads_as(order, ReadAnswer::Found);
        run.heard.answered(order, *position);
    }
    let down = DOWN_MS[Schedule::stream(run.seed, "down").choose(DOWN_MS.len())];
    run.every_node_boots_after(down)?;

    // Nothing has had a turn at recovering. Which node each comes to is the seed's.
    let mut askers = Schedule::stream(run.seed, "asker");
    let moves: Vec<Vec<u8>> = HELD
        .iter()
        .zip(&held)
        .map(|(id, order)| move_of("Note", order, &format!("early-{id}")))
        .collect();
    for (order, moved) in held.iter().zip(&moves) {
        let from = NODES[askers.choose(NODES.len())];
        run.send_now(from, order, &read_of(order))?;
        run.send_now(from, order, moved)?;
    }
    run.pass(WAITS_AT_MOST_MS)?;

    for ((order, moved), position) in held.iter().zip(&moves).zip(&last_answered) {
        let read = run.heard_of(&read_of(order));
        let found_at = read.as_ref().and_then(|ended| match ended.read_outcome() {
            Some(ReadOutcome::Found { reflects, .. }) => reflects.position,
            _ => None,
        });
        if found_at < Some(*position) {
            return run.fail(format!(
                "{order} answered {position} before the nodes died, and a read as they came back ended {}, found at {found_at:?}",
                how_it_ended(read.as_ref())
            ));
        }
        let move_ended = run.heard_of(moved);
        let committed = move_ended.as_ref().and_then(|ended| ended.write_outcome());
        if !matches!(committed, Some(WriteOutcome::Committed { .. })) {
            return run.fail(format!(
                "a move on {order} as the nodes came back ended {}, with nothing gone wrong: {committed:?}",
                how_it_ended(move_ended.as_ref())
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        apps: orders_on_the_seam().apps,
        ..Options::as_a_node_runs()
    };
    scripted::<Orders>(seed, options, Heard::holding_ready_to_its_word(), script)
}
