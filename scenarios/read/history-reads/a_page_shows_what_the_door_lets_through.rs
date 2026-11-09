//! covers = ["S-READ-05"]
//! route = "dst"
//!
//! History goes through the read door. Each move on a page says what the move left of its record (v1's had no record
//! attributes, L2-107), as far as this caller may read it, and never what the move took as input, as v1's unpaged
//! handler did. One who may read nothing of a record is refused, and told nothing of how far its log has come, and to
//! one a statement lets read such a record, a record no log holds is absent, never an empty list. Ann's own statement
//! reads who owns an order, and nothing owns what no log holds, so of that she is refused like a stranger (Sesh, decision
//! 99). A line's history is its own moves, in the log it shares with its order, and a page of it says nothing of the order.
use super::orders_with_history::{
    ADD_LINE, ANN, AUDITOR, CLERK, LINE, NOTE, ORDER, Reading, Run, STRANGER, TITLE, add_the_line, line_of, name, note,
    open, rename, scripted,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_kernel::history::{HistoryOutcome, HistoryPage};
use temper_sim::Failure;

const THE_ORDER: &str = "order-1";
const A_TITLE: &str = "a title of its own";

fn titled(page: &HistoryPage, position: u64) -> Option<&Value> {
    let one = page.moves.iter().find(|one| one.position == position)?;
    one.fields.get(&name(TITLE))
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.moved(THE_ORDER, &open(THE_ORDER))?;
    let renamed = run.moved(THE_ORDER, &rename(THE_ORDER, "rename", A_TITLE))?;
    let noted = run.moved(THE_ORDER, &note(THE_ORDER, "note"))?;
    run.moved(THE_ORDER, &add_the_line(THE_ORDER))?;
    run.settle()?;
    let log = run.log_of(THE_ORDER)?;

    let (ann, clerk) = (Reading::of_order(ANN, THE_ORDER), Reading::of_order(CLERK, THE_ORDER));
    for reading in [ann, clerk] {
        let pages = run.walk(reading, 100)?;
        run.hold_the_log(reading, &pages, &log, 0)?;
        let Some(page) = pages.first() else {
            return run.fail("a walk came back with no pages");
        };
        let title = titled(page, renamed);
        if title != Some(&Value::Text(A_TITLE.into())) {
            return run.fail(format!(
                "{}'s page says the rename left the title {title:?}: a move says what it left of its record",
                reading.who
            ));
        }
        if !page
            .moves
            .iter()
            .any(|one| one.position == noted && one.action == name(NOTE))
        {
            return run.fail(format!(
                "{}'s page does not hold the move whose input stays out",
                reading.who
            ));
        }
    }

    let line = line_of(THE_ORDER);
    let as_auditor = Reading {
        who: AUDITOR,
        of: LINE,
        id: &line,
        actor: THE_ORDER,
    };
    let pages = run.walk(as_auditor, 100)?;
    run.hold_the_log(as_auditor, &pages, &log, 0)?;
    let actions: Vec<_> = pages
        .iter()
        .flat_map(|page| &page.moves)
        .map(|one| one.action.clone())
        .collect();
    if actions != [name(ADD_LINE)] {
        return run.fail(format!("a line's history holds {actions:?}, and only one move made it"));
    }

    run.refused(
        Reading::of_order(AUDITOR, THE_ORDER),
        None,
        "no statement lets an auditor read an order",
    )?;
    run.refused(
        Reading::of_order(STRANGER, THE_ORDER),
        None,
        "no statement lets a stranger read",
    )?;
    run.refused(
        Reading {
            who: CLERK,
            ..as_auditor
        },
        None,
        "no statement lets a clerk read a line",
    )?;

    let nothing = Reading {
        who: CLERK,
        of: ORDER,
        id: "no-such-order",
        actor: THE_ORDER,
    };
    let told = run.told(nothing, None, 100)?;
    if !matches!(told, HistoryOutcome::Absent { .. }) {
        return run.fail(format!("the history of a record no log holds was told {told:?}"));
    }
    run.refused(
        Reading { who: ANN, ..nothing },
        None,
        "a statement that reads who owns an order holds nothing of what no log holds",
    )?;
    run.refused(
        Reading {
            who: STRANGER,
            ..nothing
        },
        None,
        "no statement lets a stranger read",
    )?;

    run.under_faults()
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
