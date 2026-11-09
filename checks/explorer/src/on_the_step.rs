//! The explorer on the real step (S-VERIFY-04, S-WORK-12): `AppOnTheStep` runs every move through the one step and
//! reads every rule with the one interpreter, and here its answers on small apps are held to Stateright driving
//! the same step and to TLC's reading of the same app. So a wrong change in `one_move` or `interpret`, such as
//! folding a follow-on into its cause's commit, shows here as a state, a run or an answer that is wrong.

use temper_admission::explore_app::{AppMove, AppOnTheStep, AppState, Pick, slot_id};
use temper_check::explorer::bounds::instance_for;
use temper_check::explorer::report::Ending;
use temper_check::explorer::search::{Shortcut, search};
use temper_check::explorer::{Budget, explore_app};
use temper_ir::kinds::App;
use temper_ir::limits::{BYTES_PER_EXPLORED_STATE, Count, Levels};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_step::explore::{AppFacts, ExploreStep, Instance, PendingRow, Renaming, RuleAt, Taken, offered_moves};

use crate::apps::{self, name, number};
use crate::compare::{Log, claimed_states, compare, no_limits, plain_bytes};
use crate::fixtures::{Known, KnownLiveness, Twin, boolean, sequence};
use crate::reference;
use crate::search_checks::a_state_costs_what_b04_allows;
use crate::tlc::Tlc;

/// What one small app says of itself, for TLC and for what the search must find.
pub trait SmallApp: Copy + Send + Sync + 'static {
    /// The file in `tla/`, and the module in it, for an app that has one.
    const MODULE: &'static str;

    fn app(self) -> App;

    fn constants(self, _: &Instance<Pick>) -> Vec<String> {
        Vec::new()
    }

    fn tla_state(self, _: &AppState) -> Vec<String> {
        Vec::new()
    }

    fn known(self) -> Vec<(&'static str, Known)> {
        Vec::new()
    }

    fn known_liveness(self) -> Vec<(&'static str, KnownLiveness)> {
        Vec::new()
    }
}

/// One small app on the real step. The checks hand fixtures around by copy, so what a run builds it keeps.
#[derive(Clone, Copy)]
pub struct OnStep<A> {
    pub step: &'static AppOnTheStep,
    small: A,
}

pub fn on_step<A: SmallApp>(small: A) -> OnStep<A> {
    OnStep {
        step: Box::leak(Box::new(AppOnTheStep::new(small.app()))),
        small,
    }
}

impl<A> ExploreStep for OnStep<A> {
    type State = AppState;
    type Move = AppMove;
    type Value = Pick;

    fn facts(&self) -> AppFacts<Pick> {
        self.step.facts()
    }
    fn start(&self, instance: &Instance<Pick>) -> Vec<AppState> {
        self.step.start(instance)
    }
    fn app_moves(&self, instance: &Instance<Pick>, state: &AppState, moves: &mut Vec<AppMove>) {
        self.step.app_moves(instance, state, moves);
    }
    fn pending(&self, state: &AppState, rows: &mut Vec<PendingRow<AppMove>>) {
        self.step.pending(state, rows);
    }
    fn step(&self, state: &AppState, one_move: &AppMove, taken: &mut Taken) -> Option<AppState> {
        self.step.step(state, one_move, taken)
    }
    fn action_of(&self, one_move: &AppMove) -> usize {
        self.step.action_of(one_move)
    }
    fn rule_at(&self, rule: usize, state: &AppState) -> RuleAt {
        self.step.rule_at(rule, state)
    }
    fn encode(&self, state: &AppState, renaming: &Renaming, bytes: &mut Vec<u8>) {
        self.step.encode(state, renaming, bytes);
    }
    fn decode(&self, bytes: &[u8]) -> Option<AppState> {
        self.step.decode(bytes)
    }
    fn rename_move(&self, one_move: &AppMove, renaming: &Renaming) -> AppMove {
        self.step.rename_move(one_move, renaming)
    }
}

impl<A: SmallApp> Twin for OnStep<A> {
    const MODULE: &'static str = A::MODULE;

    fn constants(&self, instance: &Instance<Pick>) -> Vec<String> {
        self.small.constants(instance)
    }
    fn tla_state(&self, state: &AppState) -> Vec<String> {
        self.small.tla_state(state)
    }
    fn known(&self) -> Vec<(&'static str, Known)> {
        self.small.known()
    }
    fn known_liveness(&self) -> Vec<(&'static str, KnownLiveness)> {
        self.small.known_liveness()
    }
}

/// A record's status, by name, if it is there.
fn status_of<'a>(state: &'a AppState, record: &str, slot: usize) -> Option<&'a str> {
    let fields = state.record(&name(record), &slot_id(slot))?;
    match fields.get(&name("status"))? {
        Value::Sum { variant, .. } => Some(variant.as_str()),
        _ => None,
    }
}

fn numbered(slots: std::ops::Range<usize>, read: impl Fn(usize) -> u8) -> String {
    sequence(slots.map(|slot| read(slot).to_string()))
}

fn flagged(slots: std::ops::Range<usize>, read: impl Fn(usize) -> bool) -> String {
    sequence(slots.map(|slot| boolean(read(slot))))
}

/// Is a row of this action pending that matches?
fn has_row(state: &AppState, action: &str, matches: impl Fn(&OpaqueId, &OpaqueId) -> bool) -> bool {
    state
        .lanes()
        .values()
        .flatten()
        .any(|row| row.action.as_str() == action && matches(&row.sender, &row.record))
}

const ORDERS: std::ops::Range<usize> = 0..2;
const INVOICES: std::ops::Range<usize> = 2..4;

#[derive(Clone, Copy)]
struct Shop;

impl SmallApp for Shop {
    const MODULE: &'static str = "shop";

    fn app(self) -> App {
        apps::shop()
    }

    fn constants(self, instance: &Instance<Pick>) -> Vec<String> {
        vec![
            format!("OrderCount = {}", instance.slots_of(0).len()),
            format!("InvoiceCount = {}", instance.slots_of(1).len()),
        ]
    }

    fn tla_state(self, state: &AppState) -> Vec<String> {
        let bill_row = |order: usize| {
            let aimed_at = |invoice: usize| {
                has_row(state, "bill", |sender, record| {
                    *sender == slot_id(order) && *record == slot_id(invoice)
                })
            };
            // Numbered from 1 in the module, and the id past the invoices is the one no invoice has.
            (INVOICES.start..=INVOICES.end)
                .position(aimed_at)
                .map_or(0, |at| at as u8 + 1)
        };
        vec![
            format!(
                "order={}",
                numbered(ORDERS, |slot| match status_of(state, "Order", slot) {
                    Some("Paid") => 1,
                    Some("Shipped") => 2,
                    _ => 0,
                })
            ),
            format!(
                "invoice={}",
                numbered(INVOICES, |slot| match status_of(state, "Invoice", slot) {
                    Some("Open") => 1,
                    Some("Billed") => 2,
                    _ => 0,
                })
            ),
            format!(
                "ship_row={}",
                flagged(ORDERS, |slot| has_row(state, "ship", |_, record| *record
                    == slot_id(slot)))
            ),
            format!("bill_row={}", numbered(ORDERS, bill_row)),
            format!(
                "back_row={}",
                flagged(ORDERS, |slot| has_row(state, "note_refusal", |_, record| {
                    *record == slot_id(slot)
                }))
            ),
            format!(
                "bill_refused={}",
                flagged(ORDERS, |slot| {
                    state
                        .record(&name("Order"), &slot_id(slot))
                        .and_then(|fields| fields.get(&name("bill_refused")))
                        == Some(&Value::Bool(true))
                })
            ),
        ]
    }

    fn known(self) -> Vec<(&'static str, Known)> {
        vec![
            ("billed_has_a_payment", Known::Holds),
            ("paid_has_a_bill", Known::FalseAt(1)),
            ("shipped_has_a_bill", Known::FalseAt(2)),
        ]
    }
}

#[derive(Clone, Copy)]
struct Timers;

impl SmallApp for Timers {
    const MODULE: &'static str = "rounds";

    fn app(self) -> App {
        apps::timers()
    }

    fn constants(self, instance: &Instance<Pick>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(self, state: &AppState) -> Vec<String> {
        let tasks = 0..2;
        vec![
            format!(
                "phase={}",
                numbered(tasks.clone(), |slot| match status_of(state, "Task", slot) {
                    Some("One") => 1,
                    Some("Two") => 2,
                    Some("Three") => 3,
                    _ => 0,
                })
            ),
            format!(
                "done={}",
                flagged(tasks, |slot| status_of(state, "Task", slot) == Some("Done"))
            ),
        ]
    }

    fn known_liveness(self) -> Vec<(&'static str, KnownLiveness)> {
        vec![
            ("any_started_gets_done", KnownLiveness::FalseCycling),
            ("some_second_arming_leaves", KnownLiveness::Holds),
        ]
    }
}

/// An app that only the explorer and Stateright read.
#[derive(Clone, Copy)]
struct NoTwin(fn() -> App);

impl SmallApp for NoTwin {
    const MODULE: &'static str = "";

    fn app(self) -> App {
        (self.0)()
    }
}

/// Each move of a run by the action it runs, or the timer behind it.
fn named_moves(moves: &[AppMove]) -> Vec<String> {
    let name_of = |one: &AppMove| match one {
        AppMove::Request { action, .. } => action.as_str().to_string(),
        AppMove::Deliver { row, .. } => format!("deliver {}", row.action.as_str()),
        AppMove::Fire { row, .. } => format!("fire {}", row.timer.as_str()),
        AppMove::Answer { path, .. } => format!("answer {}", path.as_ref().map_or("with no path", Name::as_str)),
    };
    moves.iter().map(name_of).collect()
}

/// Room for all of it, and an end to it: if a wrong change makes an app's states go on for ever, its search runs out
/// and reports that as a refusal each of these reads as false, and it does not run for ever.
fn enough() -> Budget {
    Budget {
        max_depth: Levels(u64::MAX),
        states_per_rule: Count(5_000_000),
        states_per_app: Count(50_000_000),
        bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
    }
}

/// What S-VERIFY-04 asks of the search, on apps that go through the real step.
pub fn search_on_the_step(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    compare(on_step(Shop), tlc, log)?;
    compare(on_step(Timers), tlc, log)?;
    a_rule_the_step_refuses(tlc, log)?;
    bounds_come_from_the_app(log);
    the_report_counts_only_what_ran(log);
    renaming_goes_through_a_childs_id(log);
    a_state_costs_what_b04_allows(on_step(Shop), log);
    a_state_costs_what_b04_allows(on_step(Timers), log);
    Ok(())
}

/// What S-WORK-12 asks of follow-ons, on apps that go through the real step.
pub fn follow_ons_on_the_step(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    compare(on_step(Shop), tlc, log)?;
    compare(on_step(Timers), tlc, log)?;
    a_state_in_between_is_stored(log);
    a_rule_the_step_refuses(tlc, log)?;
    refused_sends(log);
    a_lane_keeps_its_order(log);
    answers_come_as_moves_of_their_own(log);
    loops_across_moves(log);
    Ok(())
}

/// An order paid and not yet shipped or billed is a state of its own, and so is one shipped and not yet billed:
/// nothing folds a follow-on into its cause, even when it lands on the same record.
fn a_state_in_between_is_stored(log: &mut Log) {
    let shop = on_step(Shop);
    let facts = shop.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let everything = search(&shop, &instance, None, Shortcut::None, &no_limits());
    let states: Vec<AppState> = claimed_states(&everything)
        .iter()
        .filter_map(|bytes| shop.decode(bytes))
        .collect();
    let is_paid = |state: &AppState| status_of(state, "Order", 0) == Some("Paid");
    let ship_row = |state: &AppState| has_row(state, "ship", |_, record| *record == slot_id(0));
    let bill_row = |state: &AppState| has_row(state, "bill", |sender, _| *sender == slot_id(0));
    log.check(
        states
            .iter()
            .any(|state| is_paid(state) && ship_row(state) && bill_row(state)),
        "shop, on the step: paid, with its shipping and its bill both still to come, is a state the search stores",
    );
    log.check(
        states
            .iter()
            .any(|state| status_of(state, "Order", 0) == Some("Shipped") && bill_row(state)),
        "shop, on the step: shipped with its bill still to come is a state the search stores",
    );
    log.check(
        states
            .iter()
            .any(|state| is_paid(state) && ship_row(state) && !bill_row(state)),
        "shop, on the step: billed with its shipping still to come is a state the search stores",
    );
    let found = search(&shop, &instance, Some(1), Shortcut::None, &no_limits());
    log.check(
        matches!(&found.report.ending, Ending::Broken(run) if named_moves(&run.moves) == ["pay"]),
        format!(
            "shop, on the step: the rule that a paid order has a bill falls to the payment alone: {}",
            found.report.ending_line()
        ),
    );
}

/// The door's stale bring, with its rule the kind the check on every move holds: the step refuses the bring, and
/// the search reports that as the run that breaks the rule, of the length Stateright and TLC find too. A rule that
/// holds only when follow-ons land first is false.
fn a_rule_the_step_refuses(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    let door = on_step(NoTwin(apps::door));
    let facts = door.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    for shortcut in [Shortcut::None, Shortcut::Renaming] {
        let found = search(&door, &instance, Some(0), shortcut, &no_limits());
        log.check(
            matches!(&found.report.ending, Ending::Broken(run)
                if named_moves(&run.moves) == ["open_door", "close", "deliver bring"]),
            format!(
                "door, on the step ({shortcut:?}): the close lands between the open and its bring, and that is the bug: {}",
                found.report.ending_line()
            ),
        );
    }
    log.check(
        reference::first_bad_run(door, &instance, 0) == Some(3),
        "door, on the step: Stateright's first bad run is as long",
    );
    let constants = [format!("RecordCount = {}", instance.slot_count())];
    let by_tlc = tlc.safety("door", "on-the-step", &constants, &["brought_only_while_open"])?;
    log.check(
        by_tlc
            .violations
            .get("brought_only_while_open")
            .is_some_and(|run| run.len() == 4),
        "door, on the step: TLC's first bad run is as long",
    );
    Ok(())
}

/// What a move of this script leaves, the last move's flags beside it.
fn run_script(step: &AppOnTheStep, moves: &[AppMove]) -> Option<(AppState, Taken)> {
    let mut state = AppState::default();
    let mut taken = Taken::none_of(step.facts().branches.len());
    for one_move in moves {
        taken = Taken::none_of(step.facts().branches.len());
        state = step.step(&state, one_move, &mut taken)?;
    }
    Some((state, taken))
}

fn request(action: &str, slot: usize, input: &[(&str, Value)]) -> AppMove {
    AppMove::Request {
        action: name(action),
        record: slot_id(slot),
        input: input.iter().map(|(key, value)| (name(key), value.clone())).collect(),
    }
}

/// The one move that delivers this action's oldest row here.
fn delivery(step: &AppOnTheStep, state: &AppState, action: &str) -> Option<AppMove> {
    let mut rows = Vec::new();
    step.pending(state, &mut rows);
    rows.into_iter()
        .map(|row| row.delivers)
        .find(|delivers| matches!(delivers, AppMove::Deliver { row, .. } if row.action.as_str() == action))
}

/// A send with no path claims its receiver never refuses it. So a refusal for a guard, for a status, for an absent
/// record or for an id already held is a run returned as false, on the real step, and no refusal hides another.
/// A send that names a path for it claims nothing. An action only ever refused is never enabled, delivered or not.
fn refused_sends(log: &mut Log) {
    let at_seat = |slot: usize| {
        [(
            "seat",
            Value::Id {
                record: name("Seat"),
                id: slot_id(slot),
            },
        )]
    };
    let claims = AppOnTheStep::new(apps::sends(false));
    // One caller at s0, and two seats at s1 and s2, as the rule's search holds them. s3 is an id no seat has.
    let opened = request("open_seat", 1, &[]);
    let cases: [(&str, Vec<AppMove>, &str, bool); 5] = [
        ("an absent record", vec![request("call", 0, &at_seat(3))], "ring", true),
        (
            "its status",
            vec![opened.clone(), request("shut", 1, &[]), request("call", 0, &at_seat(1))],
            "ring",
            true,
        ),
        (
            "its guard",
            vec![opened.clone(), request("dial", 0, &at_seat(1))],
            "dead_end",
            true,
        ),
        (
            "an id already held",
            vec![opened.clone(), request("sow", 0, &at_seat(1))],
            "sprout",
            true,
        ),
        (
            "nothing, as the seat is open",
            vec![opened, request("call", 0, &at_seat(1))],
            "ring",
            false,
        ),
    ];
    for (why, script, action, refused) in cases {
        let delivered = run_script(&claims, &script).and_then(|(state, _)| {
            let delivers = delivery(&claims, &state, action)?;
            let mut taken = Taken::none_of(claims.facts().branches.len());
            let next = claims.step(&state, &delivers, &mut taken)?;
            Some((next, taken.take_refused_send(), taken.take_refused_action()))
        });
        log.check(
            delivered.as_ref().is_some_and(|(next, said_send, said_action)| {
                *said_send == refused && *said_action == refused && next.lanes().is_empty()
            }),
            format!("sends, on the step: a {action} refused for {why} says so, and its row goes"),
        );
    }

    let report = explore_app(&on_step(NoTwin(|| apps::sends(false))), &enough());
    let [rule] = &report.rules[..] else {
        log.check(false, "sends, on the step: one rule, one search");
        return;
    };
    log.check(
        matches!(&rule.ending, Ending::SendRefused(run)
            if named_moves(&run.moves).last().is_some_and(|last| last.starts_with("deliver "))),
        format!(
            "sends, on the step: a rule that holds has its search return a false send, on a run that replays: {}",
            rule.ending_line()
        ),
    );
    let refused: Vec<Vec<String>> = rule
        .refused_sends
        .iter()
        .map(|send| named_moves(&send.run.moves))
        .collect();
    for action in ["ring", "sprout", "dead_end"] {
        log.check(
            refused
                .iter()
                .any(|run| run.last().is_some_and(|last| *last == format!("deliver {action}"))),
            format!("sends, on the step: a false {action} is shown, and no refused send hides it: {refused:?}"),
        );
    }
    log.check(
        report.never_enabled == ["note_refusal", "dead_end", "wish"],
        format!(
            "sends, on the step: what is only ever refused is never enabled, delivered or not: {:?}",
            report.never_enabled
        ),
    );
    log.check(
        report.never_taken == ["note_refusal", "dead_end", "wish"],
        format!(
            "sends, on the step: and those branches are never taken: {:?}",
            report.never_taken
        ),
    );

    let report = explore_app(&on_step(NoTwin(|| apps::sends(true))), &enough());
    let [rule] = &report.rules[..] else {
        log.check(false, "sends with a path, on the step: one rule, one search");
        return;
    };
    log.check(
        rule.ending == Ending::Exhausted && rule.refused_sends.is_empty(),
        format!(
            "sends, on the step: each send names a path for a refusal, so none claims anything: {}",
            rule.ending_line()
        ),
    );
    log.check(
        !report.never_enabled.iter().any(|action| action == "note_refusal"),
        format!(
            "sends, on the step: and that path runs, as a move of its own: {:?}",
            report.never_enabled
        ),
    );
}

/// Two rows on one lane go in the sender's log order, so the second never runs into a status only the first gives.
fn a_lane_keeps_its_order(log: &mut Log) {
    let report = explore_app(&on_step(NoTwin(apps::ordered)), &enough());
    log.check(
        report.rules.iter().all(|rule| rule.ending == Ending::Exhausted) && report.never_enabled.is_empty(),
        format!(
            "ordered, on the step: two intents go in their order, each landing, whatever lands between them: {:?}, never enabled {:?}",
            report.rules.iter().map(|rule| rule.ending_line()).collect::<Vec<_>>(),
            report.never_enabled
        ),
    );
    let step = AppOnTheStep::new(apps::ordered());
    let begun = run_script(&step, &[request("begin", 0, &[])]);
    let offered = begun.map(|(state, _)| {
        let facts = step.facts();
        let instance = instance_for(&facts, &facts.rules[0]);
        let mut moves = Vec::new();
        offered_moves(&step, &instance, &state, &mut moves);
        named_moves(&moves)
    });
    log.check(
        offered.as_ref().is_some_and(|moves| {
            moves.iter().any(|one| one == "deliver first") && !moves.iter().any(|one| one == "deliver second")
        }),
        format!("ordered, on the step: only the older row may go next: {offered:?}"),
    );
}

/// A call waits for its answer, each of its four kinds, and every outcome comes as a move of its own. Fairness owes
/// each call an outcome, so a rule holds that needs every path to lead somewhere, and fails when some path doesn't.
fn answers_come_as_moves_of_their_own(log: &mut Log) {
    let every_path = explore_app(&on_step(NoTwin(|| apps::calls_out(true))), &enough());
    log.check(
        every_path.rules.iter().all(|rule| rule.ending == Ending::Exhausted) && every_path.never_enabled.is_empty(),
        format!(
            "calls out, on the step: with a path for every outcome, every call settles: {:?}, never enabled {:?}",
            every_path
                .rules
                .iter()
                .map(|rule| rule.ending_line())
                .collect::<Vec<_>>(),
            every_path.never_enabled
        ),
    );
    let some_paths = explore_app(&on_step(NoTwin(|| apps::calls_out(false))), &enough());
    log.check(
        matches!(&some_paths.rules[..], [rule]
            if matches!(&rule.ending, Ending::NeverAnswered(run)
                if run.cycle.is_empty()
                    && named_moves(&run.to_cycle).last().is_some_and(|last| last == "answer with no path"))),
        format!(
            "calls out, on the step: with an outcome that names no path, a run can stop there, and it does: {:?}",
            some_paths
                .rules
                .iter()
                .map(|rule| rule.ending_line())
                .collect::<Vec<_>>()
        ),
    );
}

/// Loops across moves are normal. A timer that arms itself and a row that queues itself each go round for ever,
/// owing nothing: each delivery leaves a new row, not the old one still pending, so their rules are false on a cycle.
fn loops_across_moves(log: &mut Log) {
    let report = explore_app(&on_step(NoTwin(apps::polls)), &enough());
    let cycles: Vec<Vec<String>> = report
        .rules
        .iter()
        .map(|rule| match &rule.ending {
            Ending::NeverAnswered(run) => named_moves(&run.cycle),
            other => vec![format!("{other:?}")],
        })
        .collect();
    let goes_round = |cycle: &[String], with: &str| !cycle.is_empty() && cycle.iter().all(|one| one == with);
    log.check(
        matches!(&cycles[..], [fires, deliveries]
            if goes_round(fires, "fire every_so_often") && goes_round(deliveries, "deliver again")),
        format!("polls, on the step: each goes round for ever, on nothing but its own armings: {cycles:?}"),
    );
}

/// What a search tries comes from the app: the records its rule names, the constants its guards compare, a small
/// set for a wide input, each id, and one commit time and one principal, all printed as bounds.
fn bounds_come_from_the_app(log: &mut Log) {
    let inputs = on_step(NoTwin(apps::every_kind_of_input));
    let report = explore_app(&inputs, &enough());
    let [comparing, stepping] = &report.rules[..] else {
        log.check(false, "every kind of input, on the step: two rules, two searches");
        return;
    };
    log.check(
        comparing.bounds.records == [("Counter".to_string(), 3)]
            && stepping.bounds.records == [("Counter".to_string(), 2)],
        format!(
            "every kind of input, on the step: a rule that compares a type runs on 3, and one that mentions it on 2: {:?}, {:?}",
            comparing.bounds.records, stepping.bounds.records
        ),
    );
    let printed = comparing.to_string();
    for bound in [
        "amount of open_counter in [9, 10, 11, 12]",
        "wait of open_counter in [0, 1, 2]",
        "on of open_counter in [Bool(false), Bool(true)]",
        "other of open_counter in [s0, s1, s2, s3]",
        "by of lower in [9, 10, 11, 12]",
        "every commit's time in [0]",
        "every move's principal in",
        "3 records of Counter",
    ] {
        log.check(
            printed.contains(bound),
            format!("every kind of input, on the step: it prints {bound}:\n{printed}"),
        );
    }
    log.check(
        !printed.contains("stamped"),
        "every kind of input, on the step: a key the kernel fills is no input to try",
    );
    log.check(
        comparing.ending == Ending::Exhausted && report.never_enabled.is_empty(),
        format!(
            "every kind of input, on the step: each value fits its key, so its action runs: {}, never enabled {:?}",
            comparing.ending_line(),
            report.never_enabled
        ),
    );
    log.check(
        matches!(&stepping.ending, Ending::Broken(run) if named_moves(&run.moves) == ["open_counter", "lower"]),
        format!(
            "every kind of input, on the step: a step rule's check refuses the lowering, and that is its run: {}",
            stepping.ending_line()
        ),
    );
    let tried = |action: &str, amount: i128| AppMove::Request {
        action: name(action),
        record: slot_id(0),
        input: [(name("by"), number(amount))].into(),
    };
    let mut moves = Vec::new();
    let facts = inputs.facts();
    let instance = instance_for(&facts, &facts.rules[1]);
    offered_moves(&inputs, &instance, &AppState::default(), &mut moves);
    log.check(
        moves.contains(&tried("lower", 9)) && !moves.contains(&tried("lower", 8)),
        "every kind of input, on the step: what it offers is what it printed",
    );
    let distinct: std::collections::HashSet<&AppMove> = moves.iter().collect();
    log.check(
        distinct.len() == moves.len(),
        format!(
            "every kind of input, on the step: its {} assignments are each a move of their own",
            moves.len()
        ),
    );
}

/// What a rule's report says it reached is what Stateright reaches, and an action refused every time it is delivered
/// is not called enabled by the search or by a plain walk of its states.
fn the_report_counts_only_what_ran(log: &mut Log) {
    let claims = on_step(NoTwin(|| apps::sends(false)));
    let facts = claims.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let off = search(&claims, &instance, None, Shortcut::None, &no_limits());
    let by_stateright: std::collections::BTreeSet<Vec<u8>> = reference::state_set(claims, &instance)
        .iter()
        .map(|state| plain_bytes(&claims, &instance, state))
        .collect();
    log.check(
        claimed_states(&off) == by_stateright,
        format!(
            "sends, on the step: the search and Stateright reach one state set, {} states against {}",
            off.report.states,
            by_stateright.len()
        ),
    );
    log.check(
        off.report.never_enabled == ["note_refusal", "dead_end", "wish"],
        format!(
            "sends, on the step: its report reads the same on the whole state set: {:?}",
            off.report.never_enabled
        ),
    );
}

/// Records of one type count as one when renamed, a child's id with its parent's, on what the step really gives.
fn renaming_goes_through_a_childs_id(log: &mut Log) {
    let jobs = on_step(NoTwin(apps::jobs));
    let facts = jobs.facts();
    let with_two_jobs = instance_for(&facts, &facts.rules[0]);
    let off = search(&jobs, &with_two_jobs, None, Shortcut::None, &no_limits());
    let on = search(&jobs, &with_two_jobs, None, Shortcut::Renaming, &no_limits());
    log.check(
        off.report.ending == Ending::Exhausted && on.report.ending == Ending::Exhausted,
        format!(
            "jobs, on the step: both searches finish, with {} and {} states",
            off.report.states, on.report.states
        ),
    );
    log.check(
        on.report.states < off.report.states,
        format!(
            "jobs, on the step: a job and its part renamed together are one state: {} of {}",
            on.report.states, off.report.states
        ),
    );
    let by_stateright: std::collections::BTreeSet<Vec<u8>> = reference::state_set(jobs, &with_two_jobs)
        .iter()
        .map(|state| plain_bytes(&jobs, &with_two_jobs, state))
        .collect();
    log.check(
        claimed_states(&off) == by_stateright,
        "jobs, on the step: the search with no shortcut and Stateright reach one state set",
    );
    let report = explore_app(&jobs, &enough());
    let [holds, broken] = &report.rules[..] else {
        log.check(false, "jobs, on the step: two rules, two searches");
        return;
    };
    log.check(
        holds.ending == Ending::Exhausted,
        format!(
            "jobs, on the step: what holds in a job's actor stays clear: {}",
            holds.ending_line()
        ),
    );
    log.check(
        matches!(&broken.ending, Ending::Broken(run)
            if named_moves(&run.moves) == ["open_job", "add_part", "deliver polish"]),
        format!(
            "jobs, on the step: the check on a child's own record refuses the polish, and that is its run: {}",
            broken.ending_line()
        ),
    );
    log.check(
        report.never_enabled.is_empty(),
        format!("jobs, on the step: a child's action runs: {:?}", report.never_enabled),
    );
}
