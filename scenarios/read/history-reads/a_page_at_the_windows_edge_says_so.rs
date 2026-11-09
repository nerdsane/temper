//! covers = ["S-READ-05"]
//! route = "dst"
//!
//! History is read within the one 30-day window it shares with dedup (S-LOG-10). The first page says how far back it
//! reaches. A page at the window's edge says so with a typed mark that is no reason to ask again, and holds nothing from
//! past it: not when every move has gone past, which is no absent and no failure, not when a cursor from before the
//! edge comes back, and a page away from the edge, or of a log wholly inside the window, carries no mark.
//!
//! Faults go first, since no lease outlasts a jump over weeks: every node is brought back after each.
use super::orders_with_history::{ANN, Reading, Run, open, rename, scripted};
use crate::Ending;
use temper_ir::limits::HISTORY_WINDOW;
use temper_kernel::commit::CommitRecord;
use temper_kernel::history::{HistoryOutcome, HistoryPage};
use temper_sim::{Failure, Step};

const THE_ORDER: &str = "windowed";
/// Far longer than a run, and far less than the window.
const DAY_MS: u64 = 86_400_000;

fn time_jumps(run: &mut Run, ms: u64) -> Result<(), Failure> {
    run.sim.apply(Step::Advance(ms), &mut run.eyes)?;
    run.sim.quiet(&mut run.eyes)
}

fn positions(page: &HistoryPage) -> Vec<u64> {
    page.moves.iter().map(|one| one.position).collect()
}

fn commit_at(run: &Run, log: &[CommitRecord], position: u64) -> Result<CommitRecord, Failure> {
    match log.iter().find(|commit| commit.position == position) {
        Some(commit) => Ok(commit.clone()),
        None => run.fail(format!("the log holds no commit at {position}")),
    }
}

/// With every move past the edge the record is still there, and there is nothing to ask again for.
fn nothing_left(run: &mut Run, reading: Reading<'_>) -> Result<(), Failure> {
    match run.told(reading, None, 2)? {
        outcome @ HistoryOutcome::Page(_) if outcome.retryable() => {
            run.fail(format!("a page at the window's edge said to ask again: {outcome:?}"))
        }
        HistoryOutcome::Page(page) => {
            let reach = page.reach.as_ref().and_then(|reach| reach.oldest);
            if page.moves.is_empty() && page.next.is_none() && page.end_of_window.is_some() && reach.is_none() {
                return Ok(());
            }
            run.fail(format!(
                "every move has gone past the window, and the first page says {page:?}"
            ))
        }
        other => run.fail(format!(
            "every move has gone past the window, and the first page was told {other:?}"
        )),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.under_faults()?;
    let reading = Reading::of_order(ANN, THE_ORDER);
    run.moved(THE_ORDER, &open(THE_ORDER))?;
    run.moved(THE_ORDER, &rename(THE_ORDER, "old-1", "an old title"))?;
    let last_old = run.moved(THE_ORDER, &rename(THE_ORDER, "old-2", "an old title"))?;
    let first = run.a_page(reading, None, 1)?;
    let Some(from_before) = first.next else {
        return run.fail(format!(
            "a first page of one of three moves leaves no cursor: {first:?}"
        ));
    };
    if first.end_of_window.is_some() {
        return run.fail(format!(
            "the first page of a log wholly in the window has the edge's mark: {first:?}"
        ));
    }

    // A day inside the window, all of it is still there, and no page is at any edge.
    time_jumps(run, HISTORY_WINDOW.value().0 - DAY_MS)?;
    let pages = run.walk(reading, 2)?;
    let log = run.log_of(THE_ORDER)?;
    run.hold_the_log(reading, &pages, &log, 0)?;
    if let Some(page) = pages.iter().find(|page| page.end_of_window.is_some()) {
        return run.fail(format!("a day inside the window, a page has the edge's mark: {page:?}"));
    }
    let oldest_time = commit_at(run, &log, 0)?.commit_time;
    let reach = pages.first().and_then(|page| page.reach.clone());
    if !reach
        .as_ref()
        .is_some_and(|reach| reach.oldest == Some(0) && reach.since <= oldest_time)
    {
        return run.fail(format!(
            "a day inside the window, the first page says it reaches {reach:?}"
        ));
    }

    // A day past it, none of it is.
    time_jumps(run, 2 * DAY_MS)?;
    nothing_left(run, reading)?;

    // Newer moves stand beside the ones that went past.
    let first_new = run.moved(THE_ORDER, &rename(THE_ORDER, "new-1", "a new title"))?;
    run.moved(THE_ORDER, &rename(THE_ORDER, "new-2", "a new title"))?;
    let last_new = run.moved(THE_ORDER, &rename(THE_ORDER, "new-3", "a new title"))?;
    let log = run.log_of(THE_ORDER)?;
    let (old_time, new_time) = (
        commit_at(run, &log, last_old)?.commit_time,
        commit_at(run, &log, first_new)?.commit_time,
    );
    let at_the_edge = run.a_page(reading, None, 2)?;
    if positions(&at_the_edge) != [first_new, first_new + 1] || at_the_edge.end_of_window.is_none() {
        return run.fail(format!("the page at the window's edge says {at_the_edge:?}"));
    }
    let reach = at_the_edge.reach.clone();
    if !reach
        .as_ref()
        .is_some_and(|reach| reach.oldest == Some(first_new) && reach.since > old_time && reach.since <= new_time)
    {
        return run.fail(format!(
            "the first page reaches {reach:?}: the last move past the window was at {old_time:?}, the first in it at {new_time:?}"
        ));
    }
    let on = run.a_page(reading, at_the_edge.next, 2)?;
    if positions(&on) != [last_new] || on.end_of_window.is_some() || on.next.is_some() {
        return run.fail(format!("the page after the edge's says {on:?}"));
    }

    // A cursor from before the edge finds it.
    let late = run.a_page(reading, Some(from_before), 2)?;
    if positions(&late) != [first_new, first_new + 1] || late.end_of_window.is_none() {
        return run.fail(format!("a cursor from before the window's edge came back to {late:?}"));
    }

    // And in time all of it goes past.
    time_jumps(run, HISTORY_WINDOW.value().0 + DAY_MS)?;
    nothing_left(run, reading)
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
