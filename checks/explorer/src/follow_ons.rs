//! S-WORK-12, as far as it can go before an app runs through the real step: every follow-on is a separate
//! later move that any other allowed move may precede, no step runs a chain, and which one may go next
//! is the one pure function, compared here exhaustively and against TLC's reading of the same apps.

use temper_check::explorer::bounds::instance_for;
use temper_check::explorer::report::Ending;
use temper_check::explorer::search::{Shortcut, search};
use temper_step::explore::{ExploreStep, FollowOn, PendingRow, may_go_next};

use crate::compare::{Log, claimed_states, compare, no_limits, plain_bytes};
use crate::fixtures::door::{Door, Doors, Move as DoorMove};
use crate::fixtures::orders::{Move as OrderMove, Order, Orders, PAID};
use crate::fixtures::registry::Registry;
use crate::tlc::Tlc;

pub fn run(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    delivery_order(log);
    compare(Orders, tlc, log)?;
    compare(Doors, tlc, log)?;
    compare(Registry, tlc, log)?;
    a_state_in_between_is_seen(log);
    another_move_lands_first(log);
    println!(
        "not yet, so S-WORK-12 is not met in full: apps through the one step and the proofs over solver terms wait on \
         one-step and quint-skin; the control app's stale-Bring spec waits with them, and the actor machine calling \
         may_go_next waits on the kernel"
    );
    Ok(())
}

/// What may go next, stated again here and compared on every list of rows up to a size: a held row does
/// not go, a queued row waits for every older row of its lane, and timers and answers wait for no row.
fn delivery_order(log: &mut Log) {
    let lanes = [
        FollowOn::Queued { from: 0, to: 1 },
        FollowOn::Queued { from: 1, to: 0 },
        FollowOn::Queued { from: 0, to: 0 },
        FollowOn::Timer,
        FollowOn::Answer,
    ];
    let mut kinds: Vec<(FollowOn, u64, bool)> = Vec::new();
    for lane in lanes {
        for position in 0..2 {
            for held in [false, true] {
                kinds.push((lane, position, held));
            }
        }
    }
    let row = |(follow_on, position, held): (FollowOn, u64, bool), id: usize| PendingRow {
        follow_on,
        position,
        held,
        delivers: id,
    };
    let mut lists = vec![Vec::new()];
    let mut checked = 0_u64;
    let mut wrong: Vec<String> = Vec::new();
    for _ in 0..4 {
        let mut longer = Vec::new();
        for list in &lists {
            for kind in &kinds {
                let mut next: Vec<PendingRow<usize>> = Vec::clone(list);
                let id = next.len();
                next.push(row(*kind, id));
                longer.push(next);
            }
        }
        for rows in &longer {
            checked += 1;
            let got: Vec<usize> = may_go_next(rows).iter().map(|row| row.delivers).collect();
            let wanted: Vec<usize> = rows
                .iter()
                .filter(|row| !row.held)
                .filter(|row| {
                    let queued = matches!(row.follow_on, FollowOn::Queued { .. });
                    !queued
                        || rows
                            .iter()
                            .filter(|other| other.follow_on == row.follow_on)
                            .all(|other| other.position >= row.position)
                })
                .map(|row| row.delivers)
                .collect();
            if got != wanted && wrong.len() < 3 {
                wrong.push(format!("{rows:?}: gave {got:?}, not {wanted:?}"));
            }
        }
        lists = longer;
    }
    log.check(
        wrong.is_empty(),
        format!("may_go_next on all {checked} lists of up to 4 rows {wrong:?}"),
    );
}

/// An order paid and not yet shipped is a state of its own, stored and checked: nothing folds a follow-on
/// into its cause, even when it lands on the same record.
fn a_state_in_between_is_seen(log: &mut Log) {
    let facts = Orders.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let searched = search(&Orders, &instance, None, Shortcut::None, &no_limits());
    let paid_not_shipped = vec![
        Order {
            status: PAID,
            ship_queued: true,
        },
        Order {
            status: 0,
            ship_queued: false,
        },
    ];
    let stored = claimed_states(&searched).contains(&plain_bytes(&Orders, &instance, &paid_not_shipped));
    log.check(stored, "orders: paid and not yet shipped is a state the search stores");
    let found = search(&Orders, &instance, Some(0), Shortcut::None, &no_limits());
    let run_is_the_pay = matches!(&found.report.ending, Ending::Broken(run) if run.moves == [OrderMove::Pay(0)]);
    log.check(
        run_is_the_pay,
        "orders: the rule that a paid order is shipped falls to one move, the payment",
    );
}

/// A rule that holds only when follow-ons land first falls to the run where another move lands first.
fn another_move_lands_first(log: &mut Log) {
    let facts = Doors.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let found = search(&Doors, &instance, Some(0), Shortcut::Renaming, &no_limits());
    let in_order = matches!(
        &found.report.ending,
        Ending::Broken(run) if matches!(
            run.moves[..],
            [DoorMove::Open(a), DoorMove::Close(b), DoorMove::Bring(c)] if a == b && b == c
        )
    );
    log.check(
        in_order,
        "door: the close lands between the open and its bring, and that is the bug",
    );
    let closed = Door {
        open: false,
        brought: true,
        queued: false,
    };
    let at_rest = Door {
        open: false,
        brought: false,
        queued: false,
    };
    let everything = search(&Doors, &instance, None, Shortcut::None, &no_limits());
    let stored = claimed_states(&everything).contains(&plain_bytes(&Doors, &instance, &vec![closed, at_rest]));
    log.check(stored, "door: brought and closed is a state the search stores");
}
