//! S-VERIFY-04, as far as it goes before admission exists: the search, its renaming shortcut, its bounds,
//! its report, its replay, its fairness and its budgets, on small step functions of its own.

use temper_check::explorer::bounds::{input_candidates, instance_for, renamings};
use temper_check::explorer::liveness::search_liveness;
use temper_check::explorer::report::{BudgetKind, Defect, Ending};
use temper_check::explorer::search::{SearchLimits, Shortcut, search};
use temper_check::explorer::store::{Inserted, StateStore};
use temper_check::explorer::{Budget, explore_app};
use temper_ir::limits::{BYTES_PER_EXPLORED_STATE, Bytes, Count, Levels};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, InputFacts, InputKind, Instance, PendingRow, Renaming, RuleAt, RuleFacts,
    RuleKind, Taken, run_is_fair,
};

use crate::budget::{compare_instructions, has_instruction_counter, heap_during};
use crate::compare::{Log, compare, no_limits};
use crate::fixtures::approvals::Approvals;
use crate::fixtures::calls::Calls;
use crate::fixtures::door::{Door, Doors, Move as DoorMove};
use crate::fixtures::orders::Orders;
use crate::fixtures::registry::Registry;
use crate::fixtures::seats::Seats;
use crate::fixtures::wide::Wide;
use crate::lean_agreement;
use crate::tlc::Tlc;

pub fn run(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    compare(Orders, tlc, log)?;
    compare(Seats, tlc, log)?;
    compare(Wide, tlc, log)?;
    compare(Approvals, tlc, log)?;
    compare(Calls { journal_only: true }, tlc, log)?;
    full_states_are_what_is_stored(log);
    a_state_already_stored_spends_nothing(log);
    lean_agreement::run(log)?;
    the_bounds_come_from_the_rule(log);
    the_report_prints_every_bound(log);
    a_run_that_does_not_replay_is_a_checker_defect(log);
    the_one_fairness_predicate(log);
    a_state_costs_what_b04_allows(Orders, log);
    a_state_costs_what_b04_allows(Seats, log);
    a_state_costs_what_b04_allows(Registry, log);
    a_state_costs_what_b04_allows(Wide, log);
    each_budget_is_refused_by_name(log);
    an_action_past_its_budget_runs_nothing(log);
    // B-04 counts this one in executed instructions, since Stateright counts no unit of ours and the two
    // generate the same states, so no count of our own work can stand in for it.
    if has_instruction_counter()? {
        compare_instructions(log)?;
    } else {
        println!(
            "judged elsewhere: B-04's instructions per generated state beside Stateright's. This machine has no \
             hardware counter, so the laptop judges them hourly, and its result is in run/corpus-latest"
        );
    }
    println!(
        "not yet, so S-VERIFY-04 is not met in full: admission and its proof engine, the proof cache by obligation \
         hash, real apps through the one step, the corpus budgets calibrated on the reference machine, the known \
         answers of the language trial, of v1's two checkers and of id inputs, written in Quint, the Verus and Lean proofs of the search (C-12), and \
         the shell that runs many searches. The one-order shortcut waits on corpus measurements, as S-VERIFY-04 says, \
         so it is not built"
    );
    Ok(())
}

/// Two states count as one only if all their bytes match. A store that compared hashes alone would lose
/// some of a million states to collisions, and then a state, and any bug past it, without a word.
fn full_states_are_what_is_stored(log: &mut Log) {
    let mut store = StateStore::default();
    let mut lost = 0_u64;
    for n in 0..1_000_000_u64 {
        let bytes = n.to_le_bytes();
        if store.insert(&bytes, None, 0) != Inserted::New(n as u32) {
            lost += 1;
        }
    }
    log.check(
        lost == 0,
        format!("a million different states stay a million different states, {lost} lost"),
    );
    let all_there = (0..1_000_000_u64).all(|n| {
        let bytes = n.to_le_bytes();
        store.state(n as u32) == Some(&bytes[..]) && store.insert(&bytes, None, 0) == Inserted::Seen(n as u32)
    });
    log.check(
        all_there,
        "each one is stored whole, and found again under its own index",
    );
    log.check(
        store.stored_bytes() >= 8_000_000,
        format!(
            "what the budget counts, {} bytes, holds all their bytes",
            store.stored_bytes()
        ),
    );
}

/// What the bytes budget reads depends on what is stored, and nothing else, so seeing a state again spends
/// nothing, at any size of the table. That includes 1 and 2, where the table is full when it is looked in.
fn a_state_already_stored_spends_nothing(log: &mut Log) {
    let mut store = StateStore::default();
    let mut spent = 0_u64;
    for n in 0..1_000_u64 {
        let bytes = n.to_le_bytes();
        store.insert(&bytes, None, 0);
        let before = store.stored_bytes();
        if store.insert(&bytes, None, 0) != Inserted::Seen(n as u32) || store.stored_bytes() != before {
            spent += 1;
        }
    }
    log.check(
        spent == 0,
        format!("seeing a state again spends nothing, as the table grows through 1,000 states: {spent} did"),
    );
}

/// At least 2 records of each type a rule mentions, 3 when it compares them, and for an unbounded input
/// the constants, each plus and minus one, and one fresh value.
fn the_bounds_come_from_the_rule(log: &mut Log) {
    let facts = Seats.facts();
    let comparing = instance_for(&facts, &facts.rules[0]);
    let mentioning = instance_for(&facts, &facts.rules[1]);
    log.check(
        comparing.slot_count() == 3,
        "seats: a rule that compares records of a type gets 3 of them",
    );
    log.check(
        mentioning.slot_count() == 2,
        "seats: a rule that mentions a type gets 2 of it",
    );
    log.check(
        comparing.values_of(0) == [-1, 0, 1, 2, 3, 4],
        format!("seats: the seat input tries {:?}", comparing.values_of(0)),
    );
    log.check(
        input_candidates::<i64>(&[]) == [0],
        "an input that nothing compares with gets one fresh value",
    );
    log.check(
        input_candidates(&[10, 12]) == [9, 10, 11, 12, 13, 14],
        "constants close together share their neighbours, with one fresh value past them all",
    );
    let two_types = AppFacts::<i64> {
        record_types: vec!["One".to_string(), "Other".to_string()],
        messages: Vec::new(),
        action_inputs: Vec::new(),
        actions: Vec::new(),
        branches: Vec::new(),
        inputs: vec![InputFacts {
            name: "wide".to_string(),
            kind: InputKind::Wide {
                small_set: vec![7, 70, 700],
            },
        }],
        rules: vec![RuleFacts {
            name: "both".to_string(),
            kind: RuleKind::Safety,
            mentions: vec![0, 1],
            compares: vec![1],
        }],
    };
    let both = instance_for(&two_types, &two_types.rules[0]);
    log.check(
        both.slots_of(0) == (0..2) && both.slots_of(1) == (2..5),
        format!("each type gets its own count: {:?}", both.records),
    );
    log.check(
        both.values_of(0) == [7, 70, 700],
        "a wide input is picked whole from its small set",
    );
    // Types: 0 sends to 1, 2 sends to 1 and 3 sends to 4. A rule that names 0 reaches 1 by what it sends
    // and 2 by what 1 receives, and never 3 or 4.
    let connected = AppFacts::<i64> {
        record_types: ["A", "B", "C", "D", "E"].map(str::to_string).to_vec(),
        messages: vec![(0, 1), (2, 1), (3, 4)],
        action_inputs: Vec::new(),
        actions: Vec::new(),
        branches: Vec::new(),
        inputs: vec![
            InputFacts {
                name: "b".to_string(),
                kind: InputKind::Id {
                    record_type: 1,
                    first_move: false,
                },
            },
            InputFacts {
                name: "new_a".to_string(),
                kind: InputKind::Id {
                    record_type: 0,
                    first_move: true,
                },
            },
        ],
        rules: vec![RuleFacts {
            name: "names_a".to_string(),
            kind: RuleKind::Safety,
            mentions: vec![0],
            compares: vec![],
        }],
    };
    let reached = instance_for(&connected, &connected.rules[0]);
    log.check(
        reached.slots_of(0).len() == 2
            && reached.slots_of(1).len() == 1
            && reached.slots_of(2).len() == 1
            && reached.slots_of(3).is_empty()
            && reached.slots_of(4).is_empty(),
        format!(
            "a rule gets 1 record of every type messages connect, both ways, and no other: {:?}",
            reached.records
        ),
    );
    log.check(
        reached.values_of(0) == [2, 4],
        format!(
            "an id input tries every id of the instance and one absent id: {:?}",
            reached.values_of(0)
        ),
    );
    log.check(
        reached.values_of(1) == [0, 1, 4, 5],
        format!(
            "a first move's id input also tries one fresh id: {:?}",
            reached.values_of(1)
        ),
    );
    let many_types = Instance::<i64> {
        records: (0..9)
            .map(|record_type| temper_step::explore::RecordSlots {
                record_type,
                first_slot: record_type * 2,
                count: 2,
            })
            .collect(),
        inputs: Vec::new(),
    };
    let found = renamings(&many_types);
    log.check(
        found.all.len() == 128 && found.not_renamed == [7, 8],
        format!(
            "a rule with too many types renames {} ways and says it left out types {:?}",
            found.all.len(),
            found.not_renamed
        ),
    );
}

/// Everything the search held to is in what it prints, and its only words for how far it went are
/// "explored to depth N".
fn the_report_prints_every_bound(log: &mut Log) {
    let facts = Seats.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let printed = search(&Seats, &instance, Some(0), Shortcut::Renaming, &no_limits())
        .report
        .to_string();
    println!("{printed}");
    for wanted in [
        "explored to depth 2",
        "3 records of Reservation",
        "seat in [-1, 0, 1, 2, 3, 4]",
        "renamed: Reservation",
        "actions never enabled: ",
        "branches never taken: ",
        "bytes per state under",
    ] {
        log.check(printed.contains(wanted), format!("the report prints {wanted:?}"));
    }
    let calls = Calls { journal_only: true };
    let facts = calls.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let printed = search(&calls, &instance, Some(1), Shortcut::Renaming, &no_limits())
        .report
        .to_string();
    for wanted in [
        "2 records of Caller",
        "1 records of Seat",
        "seat in [2, 3]",
        "new_seat in [2, 3, 4]",
    ] {
        log.check(printed.contains(wanted), format!("the report prints {wanted:?}"));
    }
    let facts = Orders.facts();
    let instance = instance_for(&facts, &facts.rules[1]);
    let printed = search(&Orders, &instance, Some(1), Shortcut::Renaming, &no_limits())
        .report
        .to_string();
    log.check(
        printed.contains("actions never enabled: refund") && printed.contains("ship_not_paid"),
        format!("the report names the action never enabled and the branch never taken:\n{printed}"),
    );
}

/// A step that lies about renaming its moves: the door, with the renamed move left as it was. Its first
/// bad run, worked back from the canonical states, does not run.
#[derive(Clone, Copy, Debug, Default)]
struct LyingDoors;

impl ExploreStep for LyingDoors {
    type State = Vec<Door>;
    type Move = DoorMove;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        Doors.facts()
    }
    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Door>> {
        Doors.start(instance)
    }
    fn app_moves(&self, instance: &Instance<i64>, state: &Vec<Door>, moves: &mut Vec<DoorMove>) {
        Doors.app_moves(instance, state, moves);
    }
    fn pending(&self, state: &Vec<Door>, rows: &mut Vec<PendingRow<DoorMove>>) {
        Doors.pending(state, rows);
    }
    fn step(&self, state: &Vec<Door>, one_move: &DoorMove, taken: &mut Taken) -> Option<Vec<Door>> {
        Doors.step(state, one_move, taken)
    }
    fn action_of(&self, one_move: &DoorMove) -> usize {
        Doors.action_of(one_move)
    }
    fn rule_at(&self, rule: usize, state: &Vec<Door>) -> RuleAt {
        Doors.rule_at(rule, state)
    }
    fn encode(&self, state: &Vec<Door>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        Doors.encode(state, renaming, bytes);
    }
    fn decode(&self, bytes: &[u8]) -> Option<Vec<Door>> {
        Doors.decode(bytes)
    }
    fn rename_move(&self, one_move: &DoorMove, _: &Renaming) -> DoorMove {
        *one_move
    }
}

fn a_run_that_does_not_replay_is_a_checker_defect(log: &mut Log) {
    let facts = LyingDoors.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let report = search(&LyingDoors, &instance, Some(0), Shortcut::Renaming, &no_limits()).report;
    log.check(
        matches!(report.ending, Ending::CheckerDefect(Defect::DoesNotReplay { .. })),
        format!(
            "a run that does not replay refuses the bundle as a checker defect, not a bug: {:?}",
            report.ending
        ),
    );
}

/// The predicate, on every small cycle of every small set of rows, stated again here: fair exactly when
/// no row stays able to go all the way round. A held row can't go, and neither can one behind it in its
/// lane, and where the cycle starts changes nothing.
fn the_one_fairness_predicate(log: &mut Log) {
    let lane = FollowOn::Queued { from: 0, to: 1 };
    let row = |follow_on: FollowOn, position: u64, held: bool, id: u8| PendingRow {
        follow_on,
        position,
        held,
        journal_only: None,
        delivers: id,
    };
    let universe = [
        row(FollowOn::Timer, 0, false, 0),
        row(FollowOn::Answer, 0, false, 1),
        row(FollowOn::Timer, 0, true, 2),
        // The same row, held in some states and not in others.
        row(FollowOn::Timer, 0, false, 3),
        row(FollowOn::Timer, 0, true, 3),
        // A lane: the older row may be held, and the younger then waits behind it.
        row(lane, 0, false, 4),
        row(lane, 0, true, 4),
        row(lane, 1, false, 5),
    ];
    let row_sets: Vec<Vec<PendingRow<u8>>> = (0..1_u16 << universe.len())
        .map(|bits| {
            let in_set = universe.iter().enumerate().filter(|(nth, _)| bits & (1 << nth) != 0);
            in_set.map(|(_, row)| row.clone()).collect()
        })
        // A row is one row in a state, held or not.
        .filter(|rows: &Vec<PendingRow<u8>>| (0..6).all(|id| rows.iter().filter(|row| row.delivers == id).count() <= 1))
        .collect();
    let can_go = |rows: &[PendingRow<u8>], id: u8| {
        rows.iter().any(|row| {
            row.delivers == id
                && !row.held
                && !(row.follow_on == lane && rows.iter().any(|o| o.follow_on == lane && o.position < row.position))
        })
    };
    let mut wrong = 0;
    let mut checked = 0;
    for one in &row_sets {
        for two in &row_sets {
            let cycle = [one.clone(), two.clone()];
            let swapped = [two.clone(), one.clone()];
            let owed = (0..6).any(|id| cycle.iter().all(|rows| can_go(rows, id)));
            checked += 1;
            if run_is_fair(&cycle) == owed || run_is_fair(&swapped) == owed {
                wrong += 1;
            }
        }
    }
    log.check(
        wrong == 0,
        format!("the fairness predicate on all {checked} cycles of two states, either way round: {wrong} wrong"),
    );
    log.check(run_is_fair::<u8>(&[]), "no cycle at all owes nothing");
    log.check(
        run_is_fair(&[vec![row(FollowOn::Timer, 0, true, 2)]]),
        "a run may stop with only a held row pending: its release is a person's move",
    );
    log.check(
        run_is_fair(&[vec![row(lane, 0, true, 4), row(lane, 1, false, 5)]]),
        "a run may stop with a row behind a held one: it can't go until the release",
    );
    log.check(
        !run_is_fair(&[vec![row(FollowOn::Timer, 0, false, 0)]]),
        "a run may not stop with a row pending that can go",
    );
}

/// The real heap, at its highest, per explored state, on every search of an app's rules. Reports can't
/// understate this: the allocator counts it.
fn a_state_costs_what_b04_allows<F: ExploreStep>(fixture: F, log: &mut Log) {
    let limit = BYTES_PER_EXPLORED_STATE.value().0;
    let facts = fixture.facts();
    let rule = facts.rules.iter().find(|rule| rule.kind == RuleKind::Safety);
    let Some(rule) = rule else { return };
    let instance = instance_for(&facts, rule);
    let (searched, heap) = heap_during(|| search(&fixture, &instance, None, Shortcut::Renaming, &no_limits()));
    let states = searched.report.states.max(1);
    let per_state = heap / states;
    log.check(
        per_state < limit,
        format!(
            "{} states of {}: {per_state} bytes of heap per explored state, under B-04's {limit}, and {} by the report",
            searched.report.states,
            facts.record_types.join(", "),
            searched.report.bytes_per_state()
        ),
    );
    log.check(
        searched.report.stored_bytes <= heap,
        format!(
            "the budget's own count of {} bytes is no more than the heap's {heap}",
            searched.report.stored_bytes
        ),
    );
}

/// B-04's plain cases: a rule past its own budget, an app past its total, and a search past its bytes.
/// Each is refused by name, the same way every time, with no clock anywhere.
fn each_budget_is_refused_by_name(log: &mut Log) {
    let whole = |states_per_rule: u64, states_per_app: u64, bytes_per_state: Bytes| Budget {
        max_depth: Levels(u64::MAX),
        states_per_rule: Count(states_per_rule),
        states_per_app: Count(states_per_app),
        bytes_per_state,
    };
    let bytes = BYTES_PER_EXPLORED_STATE.value();
    let facts = Wide.facts();
    let needs = |rule: usize| {
        let instance = instance_for(&facts, &facts.rules[rule]);
        search(&Wide, &instance, None, Shortcut::Renaming, &no_limits())
            .report
            .spent()
    };
    let large = needs(0);
    let rule_budget = whole(large / 3, u64::MAX, bytes);
    let report = explore_app(&Wide, &rule_budget);
    log.check(
        report.out_of_budget()
            == Some((
                "no_field_passes_another_by_more_than_the_range",
                BudgetKind::StatesPerRule,
            )),
        format!(
            "a rule of {large} explored states, three times its budget, in an app that fits, is refused by name: {:?}",
            report.out_of_budget()
        ),
    );
    log.check(
        report.rules.iter().any(|rule| matches!(rule.ending, Ending::Broken(_))),
        "the rule beside it fits that budget, and comes back with its run",
    );
    log.check(
        report == explore_app(&Wide, &rule_budget),
        "that refusal is the same every time",
    );

    let app_budget = whole(u64::MAX, large + 1, bytes);
    let report = explore_app(&Wide, &app_budget);
    log.check(
        report.out_of_budget() == Some(("first_field_stays_put", BudgetKind::StatesPerApp)),
        format!(
            "a rule that would fit by itself, past what the app has left, is refused, naming that budget: {:?}",
            report.out_of_budget()
        ),
    );

    let bytes_budget = whole(u64::MAX, u64::MAX, Bytes(8));
    let report = explore_app(&Registry, &bytes_budget);
    log.check(
        report.out_of_budget() == Some(("one_holder_at_most", BudgetKind::BytesPerState)),
        format!(
            "a search past its bytes per state is refused, naming that budget: {:?}",
            report.out_of_budget()
        ),
    );

    let enough = whole(u64::MAX, u64::MAX, bytes);
    let report = explore_app(&Registry, &enough);
    log.check(
        report.out_of_budget().is_none(),
        "with room for all of it, nothing is refused",
    );
    let false_rule = report
        .rules
        .iter()
        .find(|rule| rule.rule.as_deref() == Some("nobody_is_denied"));
    log.check(
        false_rule.is_some_and(|rule| matches!(rule.ending, Ending::Broken(_))),
        "the false rule comes back with its run",
    );
    let unreached_is_exact = report.never_taken.iter().all(|name| name == "released_by_another");
    log.check(
        unreached_is_exact,
        format!("across the app's rules it never took only {:?}", report.never_taken),
    );

    let report = explore_app(&Approvals, &enough);
    let endings: Vec<&str> = report
        .rules
        .iter()
        .map(|rule| match &rule.ending {
            Ending::Exhausted => "clear",
            Ending::NeverAnswered(run) if run.cycle.is_empty() => "stops",
            Ending::NeverAnswered(_) => "cycles",
            _ => "other",
        })
        .collect();
    log.check(
        endings == ["clear", "stops", "cycles"],
        format!("an app's liveness rules each get their own search: {endings:?}"),
    );

    let facts = Approvals.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let limits = SearchLimits {
        max_states: Count(10),
        ..no_limits()
    };
    let report = search_liveness(&Approvals, &instance, 0, &limits).report;
    log.check(
        report.out_of_budget() == Some(BudgetKind::StatesPerRule),
        "a liveness search past its budget is refused, and does not say the rule holds",
    );
}

/// An action of 65 inputs of 2 values each: 2 to the 65, which does not fit in 64 bits.
#[derive(Clone, Copy, Debug)]
struct PastAnyCount;

impl ExploreStep for PastAnyCount {
    type State = u8;
    type Move = u8;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let inputs = (0..65).map(|nth| InputFacts {
            name: format!("input_{nth}"),
            kind: InputKind::Wide { small_set: vec![0, 1] },
        });
        AppFacts {
            record_types: vec!["One".to_string()],
            messages: Vec::new(),
            action_inputs: (0..65).map(|nth| (0, nth)).collect(),
            actions: vec!["pick".to_string()],
            branches: Vec::new(),
            inputs: inputs.collect(),
            rules: Vec::new(),
        }
    }
    fn start(&self, _: &Instance<i64>) -> Vec<u8> {
        vec![0]
    }
    fn app_moves(&self, _: &Instance<i64>, _: &u8, moves: &mut Vec<u8>) {
        moves.push(0);
    }
    fn pending(&self, _: &u8, _: &mut Vec<PendingRow<u8>>) {}
    fn step(&self, _: &u8, _: &u8, _: &mut Taken) -> Option<u8> {
        None
    }
    fn action_of(&self, _: &u8) -> usize {
        0
    }
    fn rule_at(&self, _: usize, _: &u8) -> RuleAt {
        RuleAt::Holds
    }
    fn encode(&self, state: &u8, _: &Renaming, bytes: &mut Vec<u8>) {
        bytes.push(*state);
    }
    fn decode(&self, bytes: &[u8]) -> Option<u8> {
        bytes.first().copied()
    }
    fn rename_move(&self, one_move: &u8, _: &Renaming) -> u8 {
        *one_move
    }
}

/// Each assignment of an action's inputs counts as one explored state. An action with more of them than
/// its rule's budget holds is refused before anything runs, naming the action and the product, and a
/// product exactly at the budget runs.
fn an_action_past_its_budget_runs_nothing(log: &mut Log) {
    let calls = Calls { journal_only: true };
    let facts = calls.facts();
    let instance = instance_for(&facts, &facts.rules[2]);
    let product = instance.values_of(1).len() as u64;
    let at_most = |states: u64| SearchLimits {
        max_states: Count(states),
        ..no_limits()
    };
    let past = search(&calls, &instance, Some(1), Shortcut::Renaming, &at_most(product - 1)).report;
    let named = matches!(
        &past.ending,
        Ending::AssignmentsPastBudget { action, product: Some(found), budget: BudgetKind::StatesPerRule }
            if action == "open" && *found == product
    );
    log.check(
        named && past.states == 0 && past.spent() == 0,
        format!(
            "an action of {product} assignments, past a budget of {}, is refused with zero states explored: {}",
            product - 1,
            past.ending_line()
        ),
    );
    let at = search(&calls, &instance, Some(1), Shortcut::Renaming, &at_most(product)).report;
    log.check(
        at.ending == Ending::RanOutOfBudget(BudgetKind::StatesPerRule) && at.tried == product,
        format!(
            "a product exactly at the budget runs, and tries {} moves: {}",
            at.tried,
            at.ending_line()
        ),
    );
    let past = explore_app(
        &calls,
        &Budget {
            max_depth: Levels(u64::MAX),
            states_per_rule: Count(product - 1),
            states_per_app: Count(u64::MAX),
            bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
        },
    );
    log.check(
        past.out_of_budget() == Some(("no_ring_is_refused", BudgetKind::StatesPerRule)),
        format!("that refuses the app, naming the budget: {:?}", past.out_of_budget()),
    );
    let instance = Instance {
        records: Vec::new(),
        inputs: (0..65)
            .map(|input| temper_step::explore::InputValues {
                input,
                values: vec![0, 1],
            })
            .collect(),
    };
    let report = search(&PastAnyCount, &instance, None, Shortcut::Renaming, &no_limits()).report;
    log.check(
        matches!(
            &report.ending,
            Ending::AssignmentsPastBudget { action, product: None, .. } if action == "pick"
        ) && report.states == 0,
        format!(
            "a product past 64 bits is refused and does not wrap round: {}",
            report.ending_line()
        ),
    );
}
