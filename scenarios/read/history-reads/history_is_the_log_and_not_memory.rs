//! covers = ["S-READ-05"]
//! route = "dst"
//!
//! A record's history comes from its actor's log, never from a loaded record's memory (L2-175): v1 answered from a
//! tail of 50 events, and its history could start at the last snapshot. So every move of a log longer than that tail
//! is on a page, from the first, exactly once and in order, and a next holder, which never held any of it in memory,
//! gives the same pages. A log that goes on after that is whole too.
use super::orders_with_history::{ANN, PAST_ANY_LEASE_MS, Reading, Run, open, rename, scripted};
use crate::Ending;
use temper_kernel::history::HistoryMove;
use temper_sim::{Failure, NodeView, Step};

const THE_ORDER: &str = "order-1";
/// Past the 50 events v1 held.
const MOVES: u64 = 60;
const AT_A_TIME: u64 = 7;

fn every_move(run: &mut Run) -> Result<Vec<HistoryMove>, Failure> {
    let reading = Reading::of_order(ANN, THE_ORDER);
    let pages = run.walk(reading, AT_A_TIME)?;
    let log = run.log_of(THE_ORDER)?;
    run.hold_the_log(reading, &pages, &log, 0)?;
    let first = pages
        .first()
        .and_then(|page| page.reach.as_ref())
        .and_then(|reach| reach.oldest);
    if first != Some(0) {
        return run.fail(format!(
            "the first page says its oldest move is at {first:?}, and the log's first is at 0"
        ));
    }
    Ok(pages.into_iter().flat_map(|page| page.moves).collect())
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.moved(THE_ORDER, &open(THE_ORDER))?;
    for at in 1..MOVES {
        run.moved(
            THE_ORDER,
            &rename(THE_ORDER, &format!("move-{at}"), &format!("title {at}")),
        )?;
    }
    let before = every_move(run)?;
    if u64::try_from(before.len()).unwrap_or(0) != MOVES {
        return run.fail(format!("{MOVES} moves were made, and history holds {}", before.len()));
    }

    // Its holder goes, and the next holds nothing of it in memory.
    let world = run.sim.world();
    let holder = world
        .nodes()
        .iter()
        .find(|node| node.ready(THE_ORDER))
        .map(NodeView::id);
    let Some(holder) = holder else {
        return run.fail("no node holds an order that has just answered");
    };
    run.sim.apply(Step::Crash(holder), &mut run.eyes)?;
    let others: Vec<u64> = run.up().into_iter().filter(|node| *node != holder).collect();
    run.pass(PAST_ANY_LEASE_MS, &others)?;
    let after = every_move(run)?;
    if after != before {
        return run.fail(format!(
            "a next holder's history holds {} moves, and the last holder's {}, or says other things of them",
            after.len(),
            before.len()
        ));
    }
    run.sim.apply(Step::Boot(holder), &mut run.eyes)?;
    run.settle()?;
    run.moved(THE_ORDER, &rename(THE_ORDER, "after-it-all", "the last title"))?;
    let longer = every_move(run)?;
    if longer.get(..before.len()) != Some(before.as_slice()) || longer.len() != before.len() + 1 {
        return run.fail(format!(
            "one more move left {} moves in a history of {}, or changed what it said",
            longer.len(),
            before.len()
        ));
    }

    run.under_faults()
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
