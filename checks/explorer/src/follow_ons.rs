//! S-WORK-12: every follow-on is a separate later move that any other allowed move may precede, no step runs
//! a chain, and which one may go next is the one pure function, compared here exhaustively and against TLC's
//! reading of the same apps, on small step functions of its own and, through `on_the_step`, on small apps
//! through the real step.

use temper_check::explorer::bounds::instance_for;
use temper_check::explorer::report::{BudgetKind, Ending};
use temper_check::explorer::search::{SearchLimits, Shortcut, search};
use temper_check::explorer::{Budget, explore_app};
use temper_ir::limits::{BYTES_PER_EXPLORED_STATE, Count, Levels};
use temper_step::explore::{ExploreStep, FollowOn, PendingRow, RuleFacts, RuleKind, Taken, may_go_next};

use crate::b04::tools_at;
use crate::compare::{Log, claimed_states, compare, no_limits, plain_bytes};
use crate::fixtures::altered::Altered;
use crate::fixtures::calls::{Calls, Move as CallMove, REFUSED};
use crate::fixtures::door::{Door, Doors, Move as DoorMove};
use crate::fixtures::orders::{Move as OrderMove, Order, Orders, PAID};
use crate::fixtures::pairs::{Move as PairMove, Pairs};
use crate::fixtures::registry::Registry;
use crate::fixtures::rounds::Rounds;
use crate::gate_checks::{a_follow_on_on_the_status_left_is_seen, a_message_if_any_is_seen, a_stale_follow_on_has_no_proof};
use crate::on_the_step::follow_ons_on_the_step;
use crate::tlc::Tlc;

pub fn run(tlc: &Tlc, solvers: &str, scratch: &str, log: &mut Log) -> Result<(), String> {
    delivery_order(log);
    compare(Orders, tlc, log)?;
    compare(Doors, tlc, log)?;
    compare(Registry, tlc, log)?;
    compare(Calls { journal_only: true }, tlc, log)?;
    compare(Rounds, tlc, log)?;
    follow_ons_on_the_step(tlc, log)?;
    a_state_in_between_is_seen(log);
    another_move_lands_first(log);
    a_send_its_receiver_refuses(log);
    a_send_no_rule_reaches(log);
    two_sets_of_senders(log);
    a_send_only_a_liveness_rule_reaches(log);
    a_false_send_under_a_limit(log);
    a_stale_follow_on_has_no_proof(&tools_at(solvers, scratch)?, log)?;
    a_follow_on_on_the_status_left_is_seen(&tools_at(solvers, scratch)?, log)?;
    a_message_if_any_is_seen(&tools_at(solvers, scratch)?, log)?;
    println!(
        "not yet, so S-WORK-12 is not met in full: small apps go through the one step here, and the corpus's do not \
         yet; the proofs over solver terms are held here on the door's rule alone, so no corpus rule has been through \
         them; the control app's stale-Bring spec and a v1 drop_ok porting to journal-only wait on the corpus and on the IR's mark for it; and \
         the policy sheet showing a journal-only refusal waits on the sheet"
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
        journal_only: None,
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

/// Does this run replay through the step, one move at a time, with its last move refused by its receiver?
fn ends_refused(calls: &Calls, start: &[u8], moves: &[CallMove]) -> bool {
    let branches = calls.facts().branches.len();
    let Some(mut state) = calls.decode(start) else {
        return false;
    };
    let mut refused = false;
    for one_move in moves {
        let mut taken = Taken::none_of(branches);
        let Some(next) = calls.step(&state, one_move, &mut taken) else {
            return false;
        };
        refused = taken.take_refused_send();
        state = next;
    }
    refused && state.iter().any(|record| record.outcome == REFUSED)
}

/// A send with no path claims its receiver never refuses it, so a run where it does is returned as false,
/// though no rule speaks of it, and one refused send hides no other. A journal-only send makes no such
/// claim, and each run is kept to show. These are also SPEC's known answers for ids, on a step of its own.
fn a_send_its_receiver_refuses(log: &mut Log) {
    let answered_means_called = 2;
    let claims = Calls { journal_only: false };
    let facts = claims.facts();
    let instance = instance_for(&facts, &facts.rules[answered_means_called]);
    for shortcut in [Shortcut::None, Shortcut::Renaming] {
        let at = format!("calls ({shortcut:?})");
        let report = search(&claims, &instance, Some(answered_means_called), shortcut, &no_limits()).report;
        let first = match &report.ending {
            Ending::SendRefused(run) => Some(run),
            _ => None,
        };
        log.check(
            first.is_some_and(|run| {
                matches!(run.moves[..], [CallMove::Call { .. }, CallMove::Ring(_)])
                    && ends_refused(&claims, &run.start, &run.moves)
            }),
            format!(
                "{at}: a true rule's search returns a refused send as false, on a run that replays: {}",
                report.ending_line()
            ),
        );
        let last_moves = report
            .refused_sends
            .iter()
            .filter_map(|refused| refused.run.moves.last());
        let last_moves: Vec<&CallMove> = last_moves.collect();
        log.check(
            report.refused_sends.len() == 2
                && last_moves.iter().any(|last| matches!(last, CallMove::Ring(_)))
                && last_moves.iter().any(|last| matches!(last, CallMove::Sprout(_))),
            format!("{at}: one refused send hides no other: {last_moves:?}"),
        );
        let sprout = report
            .refused_sends
            .iter()
            .find(|refused| matches!(refused.run.moves.last(), Some(CallMove::Sprout(_))));
        log.check(
            sprout.is_some_and(|refused| {
                matches!(
                    refused.run.moves[..],
                    [
                        CallMove::Open(_),
                        CallMove::Shut(_),
                        CallMove::Sow { .. },
                        CallMove::Sprout(_)
                    ]
                ) && ends_refused(&claims, &refused.run.start, &refused.run.moves)
            }),
            format!("{at}: a first move onto an id held past its first status is refused, and that is the run"),
        );
        log.check(
            report.never_enabled == ["wish"] && report.never_taken.is_empty(),
            format!(
                "{at}: a first move its own guard refuses on a fresh id is never counted as applied: {:?}, {:?}",
                report.never_enabled, report.never_taken
            ),
        );
    }
    log.check(
        search(&claims, &instance, None, Shortcut::None, &no_limits())
            .report
            .ending
            == Ending::Exhausted,
        "calls: a search for the state set alone claims nothing, and goes on",
    );

    let noted = Calls { journal_only: true };
    for shortcut in [Shortcut::None, Shortcut::Renaming] {
        let report = search(&noted, &instance, Some(answered_means_called), shortcut, &no_limits()).report;
        log.check(
            report.ending == Ending::Exhausted,
            format!("calls ({shortcut:?}): a journal-only send makes no claim, so the true rule stands"),
        );
        log.check(
            !report.refused_sends.is_empty()
                && report.refused_sends.iter().all(|refused| {
                    refused.journal_only.is_some() && ends_refused(&noted, &refused.run.start, &refused.run.moves)
                }),
            format!(
                "calls ({shortcut:?}): each of the {} runs where it is refused replays, with its sentence",
                report.refused_sends.len()
            ),
        );
    }
    // A ring to one seat while the other is open: the field named another record than the one assumed.
    let found = search(
        &noted,
        &instance,
        Some(answered_means_called),
        Shortcut::None,
        &no_limits(),
    )
    .report;
    let to_the_other_seat = found.refused_sends.iter().any(|refused| {
        let moves = &refused.run.moves;
        let opened = moves.iter().find_map(|one_move| match one_move {
            CallMove::Open(id) if instance.slots_of(1).contains(id) => Some(*id),
            _ => None,
        });
        let called = moves.iter().find_map(|one_move| match one_move {
            CallMove::Call { seat, .. } if instance.slots_of(1).contains(seat) => Some(*seat),
            _ => None,
        });
        matches!(moves.last(), Some(CallMove::Ring(_))) && opened.is_some() && called.is_some() && opened != called
    });
    log.check(
        to_the_other_seat,
        "calls: a message to an id from a field names another record than the one assumed, and is refused",
    );
    // Every state with a pending send its seat would refuse has a run, worked out with none of the search's code.
    let by_hand = crate::reference::state_set(noted, &instance)
        .iter()
        .filter(|state| {
            let mut rows = Vec::new();
            noted.pending(&instance, state, &mut rows);
            rows.iter().any(|row| {
                let mut taken = Taken::none_of(noted.facts().branches.len());
                noted.step(state, &row.delivers, &mut taken);
                taken.take_refused_send()
            })
        })
        .count();
    log.check(
        found.refused_sends.len() >= by_hand,
        format!(
            "calls: it keeps a run for every state that can refuse a send, {} against {by_hand} such states",
            found.refused_sends.len()
        ),
    );
}

/// Room for all of it.
fn enough() -> Budget {
    Budget {
        max_depth: Levels(u64::MAX),
        states_per_rule: Count(u64::MAX),
        states_per_app: Count(u64::MAX),
        bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
    }
}

fn rule_on(record_type: usize, kind: RuleKind) -> RuleFacts {
    RuleFacts {
        name: "says_nothing_of_the_sends".to_string(),
        kind,
        mentions: vec![record_type],
        compares: vec![],
        at_least: 0,
    }
    }

/// A send's claim does not wait for a rule to name its types. An app whose rules speak only of a type no
/// message reaches, or that has no rule at all, still gets the run where a receiver refuses its send.
fn a_send_no_rule_reaches(log: &mut Log) {
    let claims = Calls { journal_only: false };
    let unconnected = 2;
    for (at, rules) in [
        (
            "a rule on an unconnected type",
            vec![rule_on(unconnected, RuleKind::Safety)],
        ),
        ("no rule", Vec::new()),
    ] {
        let report = explore_app(&Altered::with_rules(claims, &["Other"], rules), &enough());
        let found = match &report.sends[..] {
            [send] => match &send.ending {
                Ending::SendRefused(run) => ends_refused(&claims, &run.start, &run.moves),
                _ => false,
            },
            _ => false,
        };
        log.check(
            found,
            format!(
                "calls, {at}: a false send is returned as false, on a run that replays: {:?}",
                report.sends.iter().map(|send| send.ending_line()).collect::<Vec<_>>()
            ),
        );
        let printed = report.sends.iter().map(ToString::to_string).collect::<String>();
        log.check(
            printed.contains("the sends of Caller, Seat: false")
                && printed.contains("2 records of Caller")
                && printed.contains("2 records of Seat"),
            format!("calls, {at}: the search is named for the types it holds, with its bounds:\n{printed}"),
        );
        log.check(
            report.rules.iter().all(|rule| rule.ending == Ending::Exhausted),
            format!("calls, {at}: the rule on another type stands on its own"),
        );
    }

    let noted = Calls { journal_only: true };
    let rules = vec![rule_on(unconnected, RuleKind::Safety)];
    let report = explore_app(&Altered::with_rules(noted, &["Other"], rules), &enough());
    log.check(
        matches!(
            &report.sends[..],
            [send] if send.ending == Ending::Exhausted && !send.refused_sends.is_empty()
        ),
        "calls: a journal-only send no rule reaches makes no claim, and its runs are kept to show",
    );

    let small = Budget {
        states_per_rule: Count(10),
        ..enough()
    };
    let report = explore_app(&Altered::with_rules(noted, &["Other"], Vec::new()), &small);
    log.check(
        report
            .out_of_budget()
            .is_some_and(|(name, _)| name == "the sends of Caller, Seat"),
        format!(
            "calls: that search is under the same budgets, and refused by name: {:?}",
            report.out_of_budget()
        ),
    );
    let rules = vec![rule_on(unconnected, RuleKind::Safety)];
    let altered = Altered::with_rules(noted, &["Other"], rules);
    let spent = explore_app(&altered, &enough()).rules[0].spent();
    let room = 4;
    let total = Budget {
        states_per_app: Count(spent + room),
        ..enough()
    };
    let report = explore_app(&altered, &total);
    log.check(
        report.out_of_budget() == Some(("the sends of Caller, Seat", BudgetKind::StatesPerApp))
            && matches!(&report.sends[..], [send] if send.bounds.max_states == Count(room)),
        format!(
            "calls: it has only what the rules left of the app's total, {room} of {}: {:?}",
            spent + room,
            report.out_of_budget()
        ),
    );
    log.check(
        explore_app(&claims, &enough()).sends.is_empty(),
        "calls: where a rule's search holds the types, there is no second search",
    );
}

/// Two sets of sending types with nothing between them: each is searched, the later one's false send is
/// returned, each spends from the app's total, and what the app says it never reached counts both.
pub fn two_sets_of_senders(log: &mut Log) {
    let on_another_type = Pairs {
        rules: vec![rule_on(4, RuleKind::Safety)],
    };
    let report = explore_app(&on_another_type, &enough());
    let names: Vec<&str> = report.sends.iter().filter_map(|send| send.rule.as_deref()).collect();
    log.check(
        names == ["the sends of Sender, Taker", "the sends of Poster, Box"],
        format!("pairs: each set of sending types gets a search of its own: {names:?}"),
    );
    let last_moves = |run: &[PairMove]| matches!(run, [PairMove::Post(_), PairMove::Drop(_)]);
    log.check(
        matches!(&report.sends[..], [first, second]
            if first.ending == Ending::Exhausted
                && matches!(&second.ending, Ending::SendRefused(run) if last_moves(&run.moves))),
        format!(
            "pairs: the later set's false send is returned as false, and the first's stands: {:?}",
            report.sends.iter().map(|send| send.ending_line()).collect::<Vec<_>>()
        ),
    );
    log.check(
        report.states == report.rules[0].states + report.sends.iter().map(|send| send.states).sum::<u64>(),
        format!("pairs: the app's {} states count both searches", report.states),
    );
    log.check(
        report.never_enabled == ["wish"],
        format!(
            "pairs: each action a search of sends enabled is not said to be never enabled: {:?}",
            report.never_enabled
        ),
    );
    log.check(
        report.never_taken == ["no_move_goes_here"],
        format!(
            "pairs: each branch a search of sends took is not said to be never taken: {:?}",
            report.never_taken
        ),
    );

    // The second search has only what the rule and the first left of the app's total.
    let spent = report.rules[0].spent() + report.sends[0].spent();
    let room = 4;
    let total = Budget {
        states_per_app: Count(spent + room),
        ..enough()
    };
    let cut = explore_app(&on_another_type, &total);
    log.check(
        matches!(&cut.sends[..], [_, second]
            if second.bounds.max_states == Count(room)
                && second.ending == Ending::RanOutOfBudget(BudgetKind::StatesPerApp)),
        format!(
            "pairs: a later search of sends has only what is left of the app's total, {room} of {}: {:?}",
            spent + room,
            cut.sends.iter().map(|send| send.ending_line()).collect::<Vec<_>>()
        ),
    );
    log.check(
        cut.out_of_budget() == Some(("the sends of Poster, Box", BudgetKind::StatesPerApp)),
        format!(
            "pairs: and its running out refuses the app by name: {:?}",
            cut.out_of_budget()
        ),
    );
}

/// A liveness rule's search reads the claims of the sends it holds, as a safety rule's does.
fn a_send_only_a_liveness_rule_reaches(log: &mut Log) {
    let claims = Calls { journal_only: false };
    let rules = vec![rule_on(0, RuleKind::Liveness)];
    let report = explore_app(&Altered::with_rules(claims, &[], rules), &enough());
    let found = match &report.rules[..] {
        [rule] => match &rule.ending {
            Ending::SendRefused(run) => ends_refused(&claims, &run.start, &run.moves),
            _ => false,
        },
        _ => false,
    };
    log.check(
        found && report.sends.is_empty(),
        format!(
            "calls: a liveness rule's search returns a false send as false: {:?}",
            report.rules.iter().map(|rule| rule.ending_line()).collect::<Vec<_>>()
        ),
    );
}

/// A run is what the search is for, so one found before a limit stops the search is still returned as
/// false, and a search that stopped before it finds no such thing.
fn a_false_send_under_a_limit(log: &mut Log) {
    let claims = Calls { journal_only: false };
    let facts = claims.facts();
    let answered_means_called = 2;
    let instance = instance_for(&facts, &facts.rules[answered_means_called]);
    for shortcut in [Shortcut::None, Shortcut::Renaming] {
        let run_with =
            |limits: &SearchLimits| search(&claims, &instance, Some(answered_means_called), shortcut, limits).report;
        let at_depth = |depth: u64| {
            run_with(&SearchLimits {
                max_depth: Levels(depth),
                ..no_limits()
            })
        };
        let at = format!("calls ({shortcut:?})");
        log.check(
            at_depth(1).ending == Ending::HitDepthBound,
            format!("{at}: stopped before its receiver is asked, there is nothing to return"),
        );
        log.check(
            matches!(&at_depth(2).ending, Ending::SendRefused(run) if ends_refused(&claims, &run.start, &run.moves)),
            format!("{at}: stopped by the depth bound after a false send, it is returned as false"),
        );
        let moves = run_with(&no_limits()).tried;
        let (mut cut_before, mut cut_after) = (0, 0);
        for budget in (2..).map(|power| 1_u64 << power).take_while(|budget| *budget < moves) {
            let report = run_with(&SearchLimits {
                max_states: Count(budget),
                ..no_limits()
            });
            match &report.ending {
                Ending::SendRefused(run) if ends_refused(&claims, &run.start, &run.moves) => cut_after += 1,
                Ending::RanOutOfBudget(_) if report.refused_sends.is_empty() => cut_before += 1,
                other => log.check(false, format!("{at}: with a budget of {budget}, it ended {other:?}")),
            }
        }
        log.check(
            cut_before > 0 && cut_after > 0,
            format!(
                "{at}: stopped by its budget, it is false once it has found a false send, {cut_after} times, and not before, {cut_before} times"
            ),
        );
    }
}
