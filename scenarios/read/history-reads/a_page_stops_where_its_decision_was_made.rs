//! covers = ["S-READ-05"]
//! route = "dst"
//!
//! Each page holds only moves up to the position its read decision was made at, and each next page is decided again,
//! whatever cursor it comes with. So a reader who loses access through a transfer between two pages is refused the
//! next one, with the cursor she holds or any other, and sees none of the moves after it, while a reader who may still
//! read goes on, each page naming the later position it was decided at. The new owner reads the whole of it. Every
//! answer keeps these under the seed's workload and faults too, and what the log holds settles the rest.
use super::orders_with_history::{ANN, BOB, CLERK, Reading, Run, open, rename, scripted, transfer};
use crate::Ending;
use temper_kernel::history::{HistoryCursor, HistoryPage};
use temper_sim::Failure;

const THE_ORDER: &str = "order-1";

fn is_decided_at(run: &Run, who: &str, page: &HistoryPage, wanted: u64) -> Result<(), Failure> {
    let decided = page.reflects.position;
    if decided != Some(wanted) {
        return run.fail(format!(
            "{who}'s page names the position {decided:?}, and the log's last is {wanted}"
        ));
    }
    Ok(())
}

fn positions(page: &HistoryPage) -> Vec<u64> {
    page.moves.iter().map(|one| one.position).collect()
}

fn holds(run: &Run, who: &str, page: &HistoryPage, wanted: &[u64]) -> Result<(), Failure> {
    let held = positions(page);
    if held != wanted {
        return run.fail(format!(
            "{who}'s page holds the moves at {held:?}, and must hold {wanted:?}"
        ));
    }
    Ok(())
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let (ann, clerk) = (Reading::of_order(ANN, THE_ORDER), Reading::of_order(CLERK, THE_ORDER));
    run.moved(THE_ORDER, &open(THE_ORDER))?;
    for at in 1..=4 {
        run.moved(THE_ORDER, &rename(THE_ORDER, &format!("first-{at}"), "another title"))?;
    }
    let ann_first = run.a_page(ann, None, 2)?;
    is_decided_at(run, ANN, &ann_first, 4)?;
    holds(run, ANN, &ann_first, &[0, 1])?;
    let Some(ann_holds) = ann_first.next else {
        return run.fail(format!(
            "Ann's first page of five moves, two at a time, leaves no cursor: {ann_first:?}"
        ));
    };
    let clerk_first = run.a_page(clerk, None, 2)?;
    is_decided_at(run, CLERK, &clerk_first, 4)?;
    holds(run, CLERK, &clerk_first, &[0, 1])?;

    // Two more moves come between two pages, and the next page is decided where the log has come to.
    for at in 5..=6 {
        run.moved(THE_ORDER, &rename(THE_ORDER, &format!("then-{at}"), "another title"))?;
    }
    let clerk_second = run.a_page(clerk, clerk_first.next, 2)?;
    is_decided_at(run, CLERK, &clerk_second, 6)?;
    holds(run, CLERK, &clerk_second, &[2, 3])?;

    // The order goes to Bob, and moves follow.
    let transferred = run.moved(THE_ORDER, &transfer(THE_ORDER))?;
    run.moved(THE_ORDER, &rename(THE_ORDER, "after", "Bob's title"))?;
    let last = transferred + 1;
    run.refused(
        ann,
        Some(ann_holds),
        "her cursor was given before the order went to Bob",
    )?;
    run.refused(ann, None, "the order went to Bob")?;
    let past_it = Some(HistoryCursor { after: transferred - 1 });
    run.refused(ann, past_it, "a cursor just before the transfer takes her no further")?;

    // Whoever may read it now reads every move, those before they could included.
    let pages = run.walk(Reading::of_order(BOB, THE_ORDER), 3)?;
    let log = run.log_of(THE_ORDER)?;
    run.hold_the_log(Reading::of_order(BOB, THE_ORDER), &pages, &log, 0)?;
    for page in &pages {
        is_decided_at(run, BOB, page, last)?;
    }
    let clerk_third = run.a_page(clerk, clerk_second.next, 100)?;
    is_decided_at(run, CLERK, &clerk_third, last)?;
    let rest: Vec<u64> = (4..=last).collect();
    holds(run, CLERK, &clerk_third, &rest)?;
    if clerk_third.next.is_some() {
        return run.fail(format!(
            "a page that reached its last move leaves a cursor: {:?}",
            clerk_third.next
        ));
    }

    run.under_faults()
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
