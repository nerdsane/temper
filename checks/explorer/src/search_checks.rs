//! S-VERIFY-04, as far as this check reads it: the search, its renaming shortcut, its bounds, its report, its replay,
//! its fairness and its budgets, on small step functions of its own and, through `on_the_step`, on small apps through
//! the one step. Admission's second step runs this same search first on every rule, and `gate_checks` holds that.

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

use crate::budget::{
    a_refused_send_spends_only_the_start_it_keeps, a_refused_send_spends_what_it_keeps, compare_instructions,
    compare_by_valgrind, has_instruction_counter, has_valgrind, heap_during, no_search_stops_at_a_silent_cap,
};
use crate::compare::{Log, compare, no_limits};
use crate::fixtures::altered::{Altered, Lie};
use crate::fixtures::approvals::{Approvals, Move as ApprovalMove};
use crate::fixtures::calls::Calls;
use crate::fixtures::door::{Door, Doors, Move as DoorMove};
use crate::fixtures::orders::Orders;
use crate::fixtures::quarantine::Quarantine;
use crate::fixtures::registry::Registry;
use crate::fixtures::rounds::Rounds;
use crate::fixtures::seats::Seats;
use crate::fixtures::wide::Wide;
use crate::fixtures::withdrawn::Withdrawn;
use crate::follow_ons::two_sets_of_senders;
use crate::on_the_step::search_on_the_step;
use crate::lean_agreement;
use crate::tlc::Tlc;

pub fn run(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    compare(Orders, tlc, log)?;
    compare(Seats, tlc, log)?;
    compare(Wide, tlc, log)?;
    compare(Approvals, tlc, log)?;
    compare(Calls { journal_only: true }, tlc, log)?;
    compare(Quarantine, tlc, log)?;
    compare(Withdrawn, tlc, log)?;
    compare(Rounds, tlc, log)?;
    search_on_the_step(tlc, log)?;
    full_states_are_what_is_stored(log);
    lean_agreement::run(log)?;
    the_bounds_come_from_the_rule(log);
    each_rule_runs_on_its_own_bounds(log);
    two_sets_of_senders(log);
    the_report_prints_every_bound(log);
    a_run_that_does_not_replay_is_a_checker_defect(log);
    every_reported_run_is_held_to_what_it_claims(log);
    the_one_fairness_predicate(log);
    a_state_costs_what_b04_allows(Orders, log);
    a_state_costs_what_b04_allows(Seats, log);
    a_state_costs_what_b04_allows(Registry, log);
    a_state_costs_what_b04_allows(Wide, log);
    a_state_costs_what_b04_allows(Doors, log);
    a_state_costs_what_b04_allows(Calls { journal_only: true }, log);
    a_state_costs_what_b04_allows(Approvals, log);
    a_state_costs_what_b04_allows(Quarantine, log);
    a_state_costs_what_b04_allows(Withdrawn, log);
    a_state_costs_what_b04_allows(Rounds, log);
    a_refused_send_spends_what_it_keeps(log);
    a_refused_send_spends_only_the_start_it_keeps(log);
    each_budget_is_refused_by_name(log);
    a_search_cut_at_its_depth_is_no_pass(log);
    an_action_past_its_budget_runs_nothing(log);
    no_search_stops_at_a_silent_cap(log);
    // B-04 counts this one in executed instructions, since Stateright counts no unit of ours and the two
    // generate the same states, so no count of our own work can stand in for it.
    if has_instruction_counter()? {
        compare_instructions(log)?;
    } else if has_valgrind() {
        compare_by_valgrind(&tlc.scratch.display().to_string(), log)?;
    } else {
        log.could_not_run(
            "B-04's instructions per generated state beside Stateright's: this machine has no hardware counter and no \
             valgrind, and no check in the same gate judges them (the laptop's hourly run is not in it)",
        );
    }
    println!(
        "not yet, so S-VERIFY-04 is not met in full: the corpus's apps through the one step here, since those are private \
         and run on the laptop only, the corpus budgets calibrated on the reference machine, the known answers of the language trial, of v1's two checkers and of id inputs, written \
         in Quint, what C-12 has left to prove of the search (checks/49-lean-explorer holds its Lean proof for any step \
         function, and checks/49-core-proofs prints how far the proof of its Rust has come), the small checker reading \
         the one fairness predicate, since only the explorer calls run_is_fair and a liveness rule has no question yet, \
         Jev's search off the admission path with its replayable seed, a counterexample to a proven rule kept as a \
         regression scenario, and the shell that runs many searches. Apps through the one step run one commit time and one principal, with no kernel-run actor, policy, Quarantine or move on \
         pending work. The one-order shortcut waits on corpus measurements, as S-VERIFY-04 says, so it is not built"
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
    let stored_of = |bytes_each: usize| {
        let mut store = StateStore::default();
        for n in 0..1_000_u64 {
            let mut bytes = n.to_le_bytes().to_vec();
            bytes.resize(bytes_each, 0);
            store.insert(&bytes, None, 0);
        }
        store.stored_bytes()
    };
    let more = stored_of(1_008) - stored_of(8);
    log.check(
        more == 1_000_000,
        format!("a thousand states of 1,000 more bytes each count {more} more bytes"),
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
            at_least: 0,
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
            at_least: 0,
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
/// The search admission runs gives each rule the bounds of that rule, read from what it reports: a later
/// rule can't run on what an earlier one needed, with fewer records than S-VERIFY-04 asks of it.
fn each_rule_runs_on_its_own_bounds(log: &mut Log) {
    let records_of = |list: &[(&str, usize)]| -> Vec<(String, usize)> {
        list.iter().map(|(name, count)| (name.to_string(), *count)).collect()
    };
    let calls = Calls { journal_only: true };
    let on_callers = records_of(&[("Caller", 2), ("Seat", 1)]);
    let on_seats = records_of(&[("Caller", 1), ("Seat", 2)]);
    let report = explore_app(&calls, &Budget::CALIBRATED);
    let wanted = [&on_callers, &on_callers, &on_seats, &on_callers, &on_seats];
    log.check(
        report.rules.len() == wanted.len(),
        format!("calls: all {} of its rules ran", report.rules.len()),
    );
    let facts = calls.facts();
    for ((report, wanted), rule) in report.rules.iter().zip(wanted).zip(&facts.rules) {
        let instance = instance_for(&facts, rule);
        log.check(
            report.bounds.records == *wanted,
            format!(
                "calls, {}: it ran on {:?}, as its rule asks",
                rule.name, report.bounds.records
            ),
        );
        log.check(
            report.bounds.inputs.len() == instance.inputs.len()
                && report
                    .bounds
                    .inputs
                    .iter()
                    .zip(&instance.inputs)
                    .all(|((_, printed), values)| *printed == format!("{:?}", values.values)),
            format!("calls, {}: it printed the input values its own bounds give", rule.name),
        );
    }
    let report = explore_app(&Seats, &Budget::CALIBRATED);
    let counts: Vec<&Vec<(String, usize)>> = report.rules.iter().map(|rule| &rule.bounds.records).collect();
    let (comparing, mentioning) = (records_of(&[("Reservation", 3)]), records_of(&[("Reservation", 2)]));
    log.check(
        counts == [&comparing, &mentioning],
        format!("seats: a rule that compares runs on 3 and a rule that mentions on 2: {counts:?}"),
    );
}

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
    let facts = Seats.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let limits = SearchLimits {
        max_depth: Levels(9),
        max_states: Count(654_321),
        states_budget: BudgetKind::StatesPerRule,
        bytes_per_state: Bytes(12_345),
    };
    let printed = search(&Seats, &instance, Some(0), Shortcut::Renaming, &limits)
        .report
        .to_string();
    for wanted in [
        "not renamed: none",
        "depth at most 9",
        "explored states at most 654321",
        "bytes per state under 12345",
    ] {
        log.check(printed.contains(wanted), format!("the report prints {wanted:?}"));
    }
    let printed = search(&Seats, &instance, Some(0), Shortcut::None, &limits)
        .report
        .to_string();
    log.check(
        printed.contains("renamed: none; not renamed: Reservation"),
        "with the shortcut off, the report says which types it did not rename",
    );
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

/// A step that misreports renaming its moves: the door, with the renamed move left as it was. Its first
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
    fn pending(&self, instance: &Instance<Self::Value>, state: &Vec<Door>, rows: &mut Vec<PendingRow<DoorMove>>) {
        Doors.pending(instance, state, rows);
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

/// The search refuses as a checker defect whatever does not hold up once a run replays from the start,
/// on all three paths a run can come back by. With nothing changed, each path finds its run.
fn every_reported_run_is_held_to_what_it_claims(log: &mut Log) {
    let first_move = Defect::DoesNotReplay { move_number: 0 };

    let facts = Doors.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let broken = |step: &Altered<Doors>| {
        search(step, &instance, Some(0), Shortcut::Renaming, &no_limits())
            .report
            .ending
    };
    log.check(
        matches!(broken(&Altered::telling_the_truth(Doors)), Ending::Broken(_)),
        "a safety run: with no lie, the door's first bad run stands",
    );
    let lies = [
        ("the step refuses it", Lie::StepRefuses, first_move),
        ("no state offers it", Lie::NotOffered, first_move),
        ("the rule holds at its end", Lie::RuleHolds, Defect::RuleNotBroken),
    ];
    for (what, lie, defect) in lies {
        let ending = broken(&Altered::lying(Doors, lie));
        log.check(
            ending == Ending::CheckerDefect(defect),
            format!("a safety run where {what} is refused as {defect:?}: {ending:?}"),
        );
    }

    let approvals = Approvals.facts();
    let instance = instance_for(&approvals, &approvals.rules[0]);
    let never =
        |step: &Altered<Approvals>, rule: usize| search_liveness(step, &instance, rule, &no_limits()).report.ending;
    let (stops, cycles) = (1, 2);
    let clean = never(&Altered::telling_the_truth(Approvals), cycles);
    let Ending::NeverAnswered(lasso) = clean else {
        log.check(false, format!("a liveness run: with no lie, it stands: {clean:?}"));
        return;
    };
    let lies = [
        ("the step refuses it", Lie::StepRefuses, stops, first_move),
        ("the step refuses it", Lie::StepRefuses, cycles, first_move),
        ("no state offers it", Lie::NotOffered, stops, first_move),
        ("no state offers it", Lie::NotOffered, cycles, first_move),
        ("the rule never waits", Lie::RuleHolds, stops, Defect::RuleNotWaiting),
        (
            "the rule is answered on the way round",
            Lie::AnsweredAfter(lasso.to_cycle.len() as u8),
            cycles,
            Defect::RuleNotWaiting,
        ),
        (
            "a row is owed when it stops",
            Lie::Owes(ApprovalMove::Ask(0)),
            stops,
            Defect::RunNotFair,
        ),
        (
            "a row is owed all the way round",
            Lie::Owes(ApprovalMove::Ask(0)),
            cycles,
            Defect::RunNotFair,
        ),
        (
            "the cycle does not come back",
            Lie::Drifts,
            cycles,
            Defect::CycleDoesNotClose,
        ),
    ];
    for (what, lie, rule, defect) in lies {
        let ending = never(&Altered::lying(Approvals, lie), rule);
        log.check(
            ending == Ending::CheckerDefect(defect),
            format!("a liveness run where {what}, on rule {rule}, is refused as {defect:?}: {ending:?}"),
        );
    }

    let claims = Calls { journal_only: false };
    let facts = claims.facts();
    let answered_means_called = 2;
    let instance = instance_for(&facts, &facts.rules[answered_means_called]);
    let refused = |step: &Altered<Calls>| {
        search(
            step,
            &instance,
            Some(answered_means_called),
            Shortcut::Renaming,
            &no_limits(),
        )
        .report
        .ending
    };
    log.check(
        matches!(refused(&Altered::telling_the_truth(claims)), Ending::SendRefused(_)),
        "a refused send: with no lie, its run stands",
    );
    let lies = [
        ("the step refuses it", Lie::StepRefuses, first_move),
        ("no state offers it", Lie::NotOffered, first_move),
        ("the receiver takes it", Lie::SendTaken, Defect::SendNotRefused),
    ];
    for (what, lie, defect) in lies {
        let ending = refused(&Altered::lying(claims, lie));
        log.check(
            ending == Ending::CheckerDefect(defect),
            format!("a refused send where {what} is refused as {defect:?}: {ending:?}"),
        );
    }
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

/// The process's heap, at its highest, per explored state, on every search of an app's rules, a liveness walk's
/// included. Reports can't understate this: the allocator counts it, and what the budget counts sits
/// between what the store holds, with a liveness walk's edges, and that.
pub fn a_state_costs_what_b04_allows<F: ExploreStep>(fixture: F, log: &mut Log) {
    let limit = BYTES_PER_EXPLORED_STATE.value().0;
    let facts = fixture.facts();
    for (index, rule) in facts.rules.iter().enumerate() {
        let instance = instance_for(&facts, rule);
        let (searched, heap) = heap_during(|| match rule.kind {
            // With no rule to stop at, so that it is the largest this rule's search can be.
            RuleKind::Safety => search(&fixture, &instance, None, Shortcut::Renaming, &no_limits()),
            RuleKind::Liveness => search_liveness(&fixture, &instance, index, &no_limits()),
        });
        let states = searched.report.states.max(1);
        let per_state = heap / states;
        log.check(
            per_state < limit,
            format!(
                "{}, {} states of {}: {per_state} bytes of heap per explored state, under B-04's {limit}, and {} by the report",
                rule.name,
                searched.report.states,
                facts.record_types.join(", "),
                searched.report.bytes_per_state()
            ),
        );
        // A liveness walk keeps every move as an edge, a state's number and which move it was.
        let in_edges = match rule.kind {
            RuleKind::Safety => 0,
            RuleKind::Liveness => searched.report.generated * BYTES_PER_EDGE,
        };
        let at_least = searched.store.stored_bytes() + in_edges;
        log.check(
            at_least <= searched.report.stored_bytes && searched.report.stored_bytes <= heap,
            format!(
                "the budget's own count of {} bytes is no less than the store's and the edges', {at_least}, and no more than the heap's {heap}",
                searched.report.stored_bytes
            ),
        );
    }
}

/// What a liveness walk keeps for one move: the number of the state it leads to, and which move it was.
const BYTES_PER_EDGE: u64 = 8;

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

    let bulky = Altered::padded(Orders, bytes.0 as usize);
    let report = explore_app(&bulky, &whole(u64::MAX, u64::MAX, bytes));
    let first_rule = Orders.facts().rules[0].name.clone();
    log.check(
        report.out_of_budget() == Some((first_rule.as_str(), BudgetKind::BytesPerState)),
        format!(
            "states of {} bytes each are past B-04, and refused by name: {:?}",
            bytes.0,
            report.out_of_budget()
        ),
    );
    let report = explore_app(&Altered::padded(Orders, 1_000), &whole(u64::MAX, u64::MAX, bytes));
    log.check(
        report.out_of_budget().is_none(),
        format!("states of 1,000 bytes each fit: {:?}", report.out_of_budget()),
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
    log.check(
        report.never_taken == ["released_by_another"] && report.never_enabled.is_empty(),
        format!(
            "across the app's rules it never took exactly {:?} and never enabled exactly {:?}",
            report.never_taken, report.never_enabled
        ),
    );
    let report = explore_app(&Calls { journal_only: true }, &enough);
    log.check(
        report.never_enabled == ["wish"] && report.never_taken.is_empty(),
        format!(
            "across the app's rules it never enabled exactly {:?} and never took exactly {:?}",
            report.never_enabled, report.never_taken
        ),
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
    let full = search_liveness(&Approvals, &instance, 0, &no_limits()).report;
    let bytes_each = full.stored_bytes / full.states;
    let limits = SearchLimits {
        bytes_per_state: Bytes(bytes_each),
        ..no_limits()
    };
    let report = search_liveness(&Approvals, &instance, 0, &limits).report;
    log.check(
        report.out_of_budget() == Some(BudgetKind::BytesPerState),
        format!(
            "a liveness search whose states and edges reach {bytes_each} bytes per state is refused, naming that budget: {}",
            report.ending_line()
        ),
    );
}

/// A search cut at its depth bound says so, a liveness search as a safety search does: it can't clear what it did not
/// reach. An app's budget names the depth each of its searches runs under, its sends' among them.
fn a_search_cut_at_its_depth_is_no_pass(log: &mut Log) {
    let one_level = Levels(1);
    let facts = Approvals.facts();
    let limits = SearchLimits {
        max_depth: one_level,
        ..no_limits()
    };
    for (index, rule) in facts.rules.iter().enumerate() {
        let instance = instance_for(&facts, rule);
        let report = search_liveness(&Approvals, &instance, index, &limits).report;
        log.check(
            report.ending == Ending::HitDepthBound && report.depth_reached == 1,
            format!(
                "{}: a liveness search stopped at depth 1 says it hit its bound: {}",
                rule.name,
                report.ending_line()
            ),
        );
    }
    let shallow = Budget {
        max_depth: one_level,
        states_per_rule: Count(u64::MAX),
        states_per_app: Count(u64::MAX),
        bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
    };
    let report = explore_app(&Approvals, &shallow);
    log.check(
        !report.rules.is_empty()
            && report
                .rules
                .iter()
                .all(|rule| rule.ending == Ending::HitDepthBound && rule.bounds.max_depth == one_level),
        format!(
            "approvals: every search of an app stops at the depth its budget names, and prints it: {:?}",
            report.rules.iter().map(|rule| rule.ending_line()).collect::<Vec<_>>()
        ),
    );
    let on_another_type = crate::fixtures::pairs::Pairs {
        rules: vec![RuleFacts {
            name: "says_nothing_of_the_sends".to_string(),
            kind: RuleKind::Safety,
            mentions: vec![4],
            compares: vec![],
            at_least: 0,
        }],
    };
    let report = explore_app(&on_another_type, &shallow);
    log.check(
        report.sends.len() == 2 && report.sends.iter().all(|send| send.bounds.max_depth == one_level),
        format!(
            "pairs: so does each search of sends: {:?}",
            report.sends.iter().map(|send| send.ending_line()).collect::<Vec<_>>()
        ),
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
    fn pending(&self, _: &Instance<Self::Value>, _: &u8, _: &mut Vec<PendingRow<u8>>) {}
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
