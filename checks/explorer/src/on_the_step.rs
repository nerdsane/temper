//! The explorer on the real step (S-VERIFY-04, S-WORK-12): `AppOnTheStep` runs every move through the one step and
//! reads every rule with the one interpreter, and here its answers on small apps are held to Stateright driving
//! the same step and to TLC's reading of the same app. So a wrong change in `one_move` or `interpret`, such as
//! folding a follow-on into its cause's commit, shows here as a state, a run or an answer that is wrong.

use temper_admission::explore_app::{AppMove, AppOnTheStep, AppState, Pick, slot_id};
use temper_admission::proof_budget::ProofStore;
use temper_admission::rules::{RulesJudged, StepFailed, judge_rules};
use temper_admission::solvers::Tools;
use temper_check::explorer::bounds::instance_for;
use temper_check::explorer::report::{BudgetKind, Ending};
use temper_check::explorer::search::{SearchLimits, Shortcut, search};
use temper_check::explorer::{Budget, explore_app};
use temper_ir::kinds::App;
use temper_ir::limits::{BYTES_PER_EXPLORED_STATE, Count, Levels};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_ir::verdict_record::RuleOutcome;
use temper_step::explore::{AppFacts, ExploreStep, Instance, PendingRow, Renaming, RuleAt, Taken, offered_moves};

use crate::apps::{self, Kept, name, number};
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
    fn pending(&self, instance: &Instance<Pick>, state: &AppState, rows: &mut Vec<PendingRow<AppMove>>) {
        self.step.pending(instance, state, rows);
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
    fn action_runs_in(&self, action: usize, instance: &Instance<Pick>) -> bool {
        self.step.action_runs_in(action, instance)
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
pub struct Shop;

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
pub struct Timers;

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

/// What a pending row carries, numbered as the module numbers it: 0 for no row, 1 for false and 2 for true.
fn carries(value: Option<&Value>) -> u8 {
    match value {
        Some(Value::Bool(false)) => 1,
        Some(Value::Bool(true)) => 2,
        _ => 0,
    }
}

fn flag_is_set(state: &AppState, record: &str, slot: usize, flag: &str) -> bool {
    let fields = state.record(&name(record), &slot_id(slot));
    fields.and_then(|fields| fields.get(&name(flag))) == Some(&Value::Bool(true))
}

/// What a queued row of this action, sent by this slot, carries as its flag.
fn queued_flag(state: &AppState, action: &str, sender: usize) -> u8 {
    let mut rows = state.lanes().values().flatten();
    let row = rows.find(|row| row.action.as_str() == action && row.sender == slot_id(sender));
    carries(row.and_then(|row| row.input.get(&name("flag"))))
}

const HOLDERS: std::ops::Range<usize> = 0..2;

#[derive(Clone, Copy)]
pub struct Carried;

impl SmallApp for Carried {
    const MODULE: &'static str = "carried";

    fn app(self) -> App {
        apps::carried()
    }

    fn constants(self, instance: &Instance<Pick>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(self, state: &AppState) -> Vec<String> {
        let timer_flag = |slot: usize| {
            let row = state.timers().find(|row| row.record == slot_id(slot));
            carries(row.and_then(|row| row.input.get(&name("flag"))))
        };
        vec![
            format!(
                "filled={}",
                flagged(HOLDERS, |slot| status_of(state, "Holder", slot).is_some())
            ),
            format!(
                "by_intent={}",
                flagged(HOLDERS, |slot| flag_is_set(state, "Holder", slot, "by_intent"))
            ),
            format!(
                "by_timer={}",
                flagged(HOLDERS, |slot| flag_is_set(state, "Holder", slot, "by_timer"))
            ),
            format!(
                "intent_row={}",
                numbered(HOLDERS, |slot| queued_flag(state, "take_intent", slot))
            ),
            format!("timer_row={}", numbered(HOLDERS, timer_flag)),
        ]
    }

    fn known(self) -> Vec<(&'static str, Known)> {
        vec![("holders_are_holders", Known::Holds)]
    }
}

const SENDERS: std::ops::Range<usize> = 0..2;
const RECEIVERS: std::ops::Range<usize> = 2..4;

#[derive(Clone, Copy)]
pub struct Heard;

impl SmallApp for Heard {
    const MODULE: &'static str = "heard";

    fn app(self) -> App {
        apps::heard()
    }

    fn constants(self, instance: &Instance<Pick>) -> Vec<String> {
        vec![
            format!("SenderCount = {}", instance.slots_of(0).len()),
            format!("ReceiverCount = {}", instance.slots_of(1).len()),
        ]
    }

    fn tla_state(self, state: &AppState) -> Vec<String> {
        let aimed_at = |sender: usize| {
            let at = |receiver: usize| {
                has_row(state, "take", |from, record| {
                    *from == slot_id(sender) && *record == slot_id(receiver)
                })
            };
            // Numbered from 1 in the module, and the id past the receivers is the one no receiver has.
            (RECEIVERS.start..=RECEIVERS.end)
                .position(at)
                .map_or(0, |at| at as u8 + 1)
        };
        let back_row = |sender: usize| {
            let comes_back = |action: &str| has_row(state, action, |_, record| *record == slot_id(sender));
            if comes_back("hear") {
                1
            } else if comes_back("hear_nothing") {
                2
            } else {
                0
            }
        };
        vec![
            format!(
                "sender={}",
                numbered(SENDERS, |slot| match status_of(state, "Sender", slot) {
                    Some("Sent") => 1,
                    Some("Heard") => 2,
                    Some("Unheard") => 3,
                    _ => 0,
                })
            ),
            format!(
                "receiver={}",
                numbered(RECEIVERS, |slot| u8::from(status_of(state, "Receiver", slot).is_some()))
            ),
            format!(
                "took={}",
                flagged(RECEIVERS, |slot| flag_is_set(state, "Receiver", slot, "took"))
            ),
            format!("aimed_at={}", numbered(SENDERS, aimed_at)),
            format!(
                "carrying={}",
                numbered(SENDERS, |slot| queued_flag(state, "take", slot))
            ),
            format!("back_row={}", numbered(SENDERS, back_row)),
        ]
    }

    fn known(self) -> Vec<(&'static str, Known)> {
        vec![
            ("heard_means_taken", Known::FalseAt(4)),
            ("took_means_heard", Known::FalseAt(3)),
        ]
    }
}

const JOBS: std::ops::Range<usize> = 0..2;
const STAMPS: std::ops::Range<usize> = 2..4;

/// A call on the record that made it, so that renaming a job renames what waits on it.
#[derive(Clone, Copy)]
struct Asked;

impl SmallApp for Asked {
    const MODULE: &'static str = "asked";

    fn app(self) -> App {
        apps::asked()
    }

    fn constants(self, instance: &Instance<Pick>) -> Vec<String> {
        vec![
            format!("JobCount = {}", instance.slots_of(0).len()),
            format!("StampCount = {}", instance.slots_of(1).len()),
        ]
    }

    fn tla_state(self, state: &AppState) -> Vec<String> {
        vec![
            format!(
                "job={}",
                numbered(JOBS, |slot| match status_of(state, "Job", slot) {
                    Some("Waiting") => 1,
                    Some("Settled") => 2,
                    _ => 0,
                })
            ),
            format!(
                "row={}",
                flagged(JOBS, |slot| state
                    .answers()
                    .iter()
                    .any(|row| row.record == slot_id(slot)))
            ),
            format!(
                "stamp={}",
                flagged(STAMPS, |slot| status_of(state, "Stamp", slot).is_some())
            ),
        ]
    }

    fn known(self) -> Vec<(&'static str, Known)> {
        vec![("settled_has_a_stamp", Known::FalseAt(2))]
    }
}

const PAIRS: std::ops::Range<usize> = 0..2;

/// Two lanes with two rows each, so that a lane read as another lane holds back a row nothing holds back.
#[derive(Clone, Copy)]
struct Ordered;

impl SmallApp for Ordered {
    const MODULE: &'static str = "ordered";

    fn app(self) -> App {
        apps::ordered()
    }

    fn constants(self, instance: &Instance<Pick>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(self, state: &AppState) -> Vec<String> {
        let rows_of = |slot: usize| {
            let rows = state.lanes().values().flatten();
            rows.filter(|row| row.record == slot_id(slot)).count() as u8
        };
        vec![
            format!(
                "status={}",
                numbered(PAIRS, |slot| match status_of(state, "Pair", slot) {
                    Some("Begun") => 1,
                    Some("First") => 2,
                    Some("Second") => 3,
                    _ => 0,
                })
            ),
            format!("rows={}", numbered(PAIRS, rows_of)),
        ]
    }

    fn known(self) -> Vec<(&'static str, Known)> {
        vec![("pairs_are_pairs", Known::Holds)]
    }
}

/// An app that only the explorer and Stateright read.
#[derive(Clone, Copy)]
pub struct NoTwin(pub fn() -> App);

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
    compare(on_step(Asked), tlc, log)?;
    a_rule_the_step_refuses(tlc, log)?;
    a_waiting_call_is_renamed_with_its_record(log);
    bounds_come_from_the_app(log);
    a_guard_gets_the_value_it_names(log);
    an_action_past_its_budget_on_the_step(log);
    the_report_counts_only_what_ran(log);
    renaming_goes_through_a_childs_id(log);
    stored_references_are_renamed(log);
    bounds_come_from_the_rules(log);
    a_time_input_reaches_both_sides(log);
    an_answer_tries_what_the_report_prints(log);
    a_refused_fire_enables_nothing(log);
    a_guard_reads_only_its_own_actor(log);
    a_state_costs_what_b04_allows(on_step(Shop), log);
    a_state_costs_what_b04_allows(on_step(Timers), log);
    crate::same_states::run(tlc, log)?;
    Ok(())
}

/// What S-WORK-12 asks of follow-ons, on apps that go through the real step.
pub fn follow_ons_on_the_step(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    compare(on_step(Shop), tlc, log)?;
    compare(on_step(Timers), tlc, log)?;
    compare(on_step(Carried), tlc, log)?;
    compare(on_step(Heard), tlc, log)?;
    compare(on_step(Asked), tlc, log)?;
    compare(on_step(Ordered), tlc, log)?;
    a_state_in_between_is_stored(log);
    a_rule_the_step_refuses(tlc, log)?;
    refused_sends(log);
    a_refused_intent_is_a_false_send(log);
    admission_reads_a_false_send(log);
    a_lane_keeps_its_order(log);
    answers_come_as_moves_of_their_own(log);
    each_answer_runs_under_its_own_cause(log);
    an_answer_tries_what_the_report_prints(log);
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

fn request(set: &str, action: &str, slot: usize, input: &[(&str, Value)]) -> AppMove {
    AppMove::Request {
        set: name(set),
        action: name(action),
        record: slot_id(slot),
        input: std::sync::Arc::new(input.iter().map(|(key, value)| (name(key), value.clone())).collect()),
    }
}

/// The one move that delivers this action's oldest row here.
fn delivery(step: &AppOnTheStep, state: &AppState, action: &str) -> Option<AppMove> {
    let facts = step.facts();
    let mut rows = Vec::new();
    step.pending(&instance_for(&facts, &facts.rules[0]), state, &mut rows);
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
    let opened = request("Seat", "open_seat", 1, &[]);
    let cases: [(&str, Vec<AppMove>, &str, bool); 5] = [
        ("an absent record", vec![request("Caller", "call", 0, &at_seat(3))], "ring", true),
        (
            "its status",
            vec![opened.clone(), request("Seat", "shut", 1, &[]), request("Caller", "call", 0, &at_seat(1))],
            "ring",
            true,
        ),
        (
            "its guard",
            vec![opened.clone(), request("Caller", "dial", 0, &at_seat(1))],
            "dead_end",
            true,
        ),
        (
            "an id already held",
            vec![opened.clone(), request("Caller", "sow", 0, &at_seat(1))],
            "sprout",
            true,
        ),
        (
            "nothing, as the seat is open",
            vec![opened, request("Caller", "call", 0, &at_seat(1))],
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
    let printed = rule.to_string();
    for bound in ["seat of call in [s1, s2, s3]", "seat of sow in [s1, s2, s3, s4]"] {
        log.check(
            printed.contains(bound),
            format!("sends, on the step: an id tries each seat and one absent, and a first move's one fresh too: {bound}:\n{printed}"),
        );
    }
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

/// An intent names no path for a refusal, so a refusal is a false send too, and one that lands is none. A close that
/// lands between a door's first move and its bring is what refuses it, and that is the run.
fn a_refused_intent_is_a_false_send(log: &mut Log) {
    let step = AppOnTheStep::new(apps::stale_bring());
    let opened = request("Door", "open_door", 0, &[]);
    let cases = [
        (
            "a close lands first",
            vec![opened.clone(), request("Door", "close", 0, &[])],
            true,
        ),
        ("the door stays open", vec![opened], false),
    ];
    for (why, script, refused) in cases {
        let delivered = run_script(&step, &script).and_then(|(state, _)| {
            let delivers = delivery(&step, &state, "bring")?;
            let mut taken = Taken::none_of(step.facts().branches.len());
            let next = step.step(&state, &delivers, &mut taken)?;
            Some((next, taken.take_refused_send(), taken.take_refused_action()))
        });
        log.check(
            delivered.as_ref().is_some_and(|(next, said_send, said_action)| {
                *said_send == refused && *said_action == refused && next.lanes().is_empty()
            }),
            format!("stale bring, on the step: with {why}, its intent is refused: {refused}, and its row goes"),
        );
    }
    let report = explore_app(&on_step(NoTwin(apps::stale_bring)), &enough());
    log.check(
        matches!(&report.rules[..], [rule] if matches!(&rule.ending, Ending::SendRefused(run)
            if named_moves(&run.moves) == ["open_door", "close", "deliver bring"])),
        format!(
            "stale bring, on the step: a rule that holds has its search return the refused intent as false: {:?}",
            report.rules.iter().map(|rule| rule.ending_line()).collect::<Vec<_>>()
        ),
    );
}

/// What admission itself makes of a false send, on the path it runs: a run settles a rule with no solver asked, so
/// these judge with none. A rule that holds only when a follow-on lands first is rejected as false, a false send under
/// a rule that holds is too, and a false send no rule's search holds refuses the bundle by the send it is.
fn admission_reads_a_false_send(log: &mut Log) {
    let no_solvers = Tools {
        cvc5: "/no/cvc5".to_string(),
        z3: "/no/z3".to_string(),
        ethos: "/no/ethos".to_string(),
        logos: "/no/logos".to_string(),
        calculus: "/no/calculus".to_string(),
        scratch: "/no/scratch".to_string(),
    };
    let judged_with_no_solver = |what: &str, app: &App, log: &mut Log| -> Option<RulesJudged> {
        let judged: Result<RulesJudged, StepFailed> = judge_rules(app, &no_solvers, &mut ProofStore::default());
        log.check(
            judged.as_ref().is_ok_and(|judged| judged.asked == 0),
            format!(
                "{what}, at admission: a run settles it, so no solver is asked: {:?}",
                judged.as_ref().err()
            ),
        );
        judged.ok()
    };
    let rejected_as_false = |what: &str, app: App, rule: &str, log: &mut Log| {
        let Some(judged) = judged_with_no_solver(what, &app, log) else {
            return;
        };
        let found = judged.rules.iter().find(|one| one.verdict.rule == rule);
        log.check(
            found.is_some_and(|one| one.verdict.outcome == RuleOutcome::RejectedFalse),
            format!(
                "{what}, at admission: {rule} is rejected as false: {:?}",
                found.map(|one| one.verdict.outcome.word())
            ),
        );
        log.check(
            judged.defect.is_none() && judged.sends.is_empty(),
            format!(
                "{what}, at admission: a rule's search holds what it sends, so nothing else refuses it: {:?}, {:?}",
                judged.defect, judged.sends
            ),
        );
    };
    rejected_as_false("door", apps::door(), "brought_only_while_open", log);
    rejected_as_false("sends", apps::sends(false), "seats_are_seats", log);
    rejected_as_false("stale bring", apps::stale_bring(), "doors_are_doors", log);

    let mut with_no_rule = apps::sends(false);
    with_no_rule.rules.clear();
    if let Some(judged) = judged_with_no_solver("sends with no rule", &with_no_rule, log) {
        log.check(
            judged.defect.as_deref().is_some_and(|defect| {
                defect.starts_with("the sends of Caller, Seat: false") && defect.contains("refuses a send")
            }),
            format!(
                "sends with no rule, at admission: a false send no rule's search holds refuses the bundle, by name: {:?}",
                judged.defect
            ),
        );
        log.check(
            matches!(&judged.sends[..], [(sends, _)] if sends == "the sends of Caller, Seat"),
            format!(
                "sends with no rule, at admission: its search is reported: {:?}",
                judged.sends
            ),
        );
    }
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
    let begun = run_script(&step, &[request("Pair", "begin", 0, &[])]);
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
    // Nothing orders one lane against another: one pair's second goes while the other pair's first still waits.
    let both = run_script(&step, &[request("Pair", "begin", 0, &[]), request("Pair", "begin", 1, &[])]);
    let lane_of = |rows: &[PendingRow<AppMove>], slot: usize| {
        let of_slot = rows.iter().filter(|row| {
            matches!(&row.delivers, AppMove::Deliver { row, .. } if row.record == slot_id(slot))
        });
        of_slot.map(|row| row.follow_on).collect::<Vec<_>>()
    };
    let lanes = both.as_ref().map(|(state, _)| {
        let facts = step.facts();
        let mut rows = Vec::new();
        step.pending(&instance_for(&facts, &facts.rules[0]), state, &mut rows);
        (lane_of(&rows, 0), lane_of(&rows, 1))
    });
    log.check(
        lanes.as_ref().is_some_and(|(one, other)| {
            one.len() == 2 && other.len() == 2 && one[0] == one[1] && other[0] == other[1] && one[0] != other[0]
        }),
        format!("ordered, on the step: each pair's rows read as a lane of their own: {lanes:?}"),
    );
    let offered = both.and_then(|(state, _)| {
        let delivers = delivery(&step, &state, "first")?;
        let mut taken = Taken::none_of(step.facts().branches.len());
        let next = step.step(&state, &delivers, &mut taken)?;
        let facts = step.facts();
        let mut moves = Vec::new();
        offered_moves(&step, &instance_for(&facts, &facts.rules[0]), &next, &mut moves);
        Some(named_moves(&moves))
    });
    let deliveries = |of: &str| {
        let moves = offered.iter().flatten();
        moves.filter(|one| *one == &format!("deliver {of}")).count()
    };
    log.check(
        deliveries("first") == 1 && deliveries("second") == 1,
        format!("ordered, on the step: one lane's second row waits on nothing of another lane's: {offered:?}"),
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

/// An outside call's answer, a module's and the rest each run under the cause they are, so that a path that takes no
/// other cause runs. A wrong cause would leave one of them never enabled.
fn each_answer_runs_under_its_own_cause(log: &mut Log) {
    let report = explore_app(&on_step(NoTwin(apps::answers_by_cause)), &enough());
    log.check(
        report.never_enabled.is_empty(),
        format!(
            "answers by cause, on the step: each path that takes only its own cause runs: never enabled {:?}",
            report.never_enabled
        ),
    );
}

/// What the report prints for a path's input is what an answer tries, ids among it, and a rule false only on one
/// of those values has its run. Each value also runs as a caller's request, and the cause guard refuses those.
fn an_answer_tries_what_the_report_prints(log: &mut Log) {
    let app = on_step(NoTwin(apps::answer_bound));
    let report = explore_app(&app, &enough());
    let [settling, pairing] = &report.rules[..] else {
        log.check(false, "answer bound, on the step: two rules, two searches");
        return;
    };
    let printed = settling.to_string();
    for bound in [
        "score of settle in [9, 10, 11, 12]",
        "partner of pair_up in [s0, s1, s2]",
    ] {
        log.check(
            printed.contains(bound),
            format!("answer bound, on the step: it prints {bound}:\n{printed}"),
        );
    }
    log.check(
        matches!(&settling.ending, Ending::Broken(run) if named_moves(&run.moves) == ["begin", "answer settle"]),
        format!(
            "answer bound, on the step: an answer tries a score past the guard's constant, and that is the run: {}",
            settling.ending_line()
        ),
    );
    log.check(
        matches!(&pairing.ending, Ending::Broken(run) if named_moves(&run.moves) == ["begin", "answer pair_up"]),
        format!(
            "answer bound, on the step: an answer tries an id, and that is the run: {}",
            pairing.ending_line()
        ),
    );
    log.check(
        report.never_enabled.is_empty(),
        format!(
            "answer bound, on the step: so each path runs: never enabled {:?}",
            report.never_enabled
        ),
    );

    let facts = app.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let mut moves = Vec::new();
    if let Some((waiting, _)) = run_script(app.step, &[request("Job", "begin", 0, &[])]) {
        offered_moves(&app, &instance, &waiting, &mut moves);
    }
    let an_answer_with = |path: &str, key: &str, value: &Value| {
        moves.iter().any(|one| {
            matches!(one, AppMove::Answer { path: Some(its_path), input, .. }
                if its_path.as_str() == path && input.get(&name(key)) == Some(value))
        })
    };
    for score in 9..=12 {
        log.check(
            an_answer_with("settle", "score", &number(score)),
            format!("answer bound, on the step: an answer offers the score {score} it prints"),
        );
    }
    for slot in 0..3 {
        let partner = Value::Id {
            record: name("Job"),
            id: slot_id(slot),
        };
        log.check(
            an_answer_with("pair_up", "partner", &partner),
            format!("answer bound, on the step: an answer offers the id s{slot} it prints"),
        );
    }

    let off = search(&app, &instance, None, Shortcut::None, &no_limits());
    let by_stateright: std::collections::BTreeSet<Vec<u8>> = reference::state_set(app, &instance)
        .iter()
        .map(|state| plain_bytes(&app, &instance, state))
        .collect();
    log.check(
        claimed_states(&off) == by_stateright,
        format!(
            "answer bound, on the step: the search and Stateright reach one state set, {} states against {}",
            off.report.states,
            by_stateright.len()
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
        "label of open_counter in [Text(fresh)]",
        "on of open_counter in [Bool(false), Bool(true)]",
        "shade of open_counter in [Sum { variant: Name(\"Red\"), payload: None }, Sum { variant: Name(\"Blue\"), payload: Some(Bool(false)) }]",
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
        set: name("Counter"),
        action: name(action),
        record: slot_id(0),
        input: std::sync::Arc::new([(name("by"), number(amount))].into()),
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

/// A text tries what guards compare it with and a sum tries each variant, so an action whose guard wants one of those
/// runs and is not called never enabled, a rule false only there has its run, and what it offers is what it printed.
fn a_guard_gets_the_value_it_names(log: &mut Log) {
    let app = on_step(NoTwin(apps::picked_whole));
    let report = explore_app(&app, &enough());
    log.check(
        report.never_enabled.is_empty(),
        format!(
            "picked whole, on the step: each action runs on the value its guard wants: never enabled {:?}",
            report.never_enabled
        ),
    );
    let [named, azure, crimson, _] = &report.rules[..] else {
        log.check(false, "picked whole, on the step: four rules, four searches");
        return;
    };
    let cases = [(named, "name_it"), (azure, "paint_azure"), (crimson, "paint_crimson")];
    for (rule, action) in cases {
        log.check(
            matches!(&rule.ending, Ending::Broken(run) if named_moves(&run.moves) == [action]),
            format!(
                "picked whole, on the step: {action} alone is the run: {}",
                rule.ending_line()
            ),
        );
    }
    let bound_of = |input: &str| {
        let found = named.bounds.inputs.iter().find(|(name, _)| name == input);
        found.map(|(_, values)| values.clone())
    };
    let label = bound_of("label of name_it").unwrap_or_default();
    log.check(
        label.contains("secret") && label.contains("fresh"),
        format!("picked whole, on the step: a text tries what a guard compares it with, and one fresh: {label}"),
    );
    for action in ["paint_azure", "paint_crimson"] {
        let shade = bound_of(&format!("shade of {action}")).unwrap_or_default();
        log.check(
            shade.contains("Azure") && shade.contains("Crimson"),
            format!("picked whole, on the step: a sum tries each of its variants: {shade}"),
        );
    }
    let facts = app.facts();
    let mut moves = Vec::new();
    offered_moves(
        &app,
        &instance_for(&facts, &facts.rules[0]),
        &AppState::default(),
        &mut moves,
    );
    let as_guarded = |action: &str, key: &str, value: Value| request("Tag", action, 0, &[(key, value)]);
    let sum_of = |variant: &str| Value::Sum {
        variant: name(variant),
        payload: None,
    };
    let wanted = [
        as_guarded("name_it", "label", Value::Text("secret".to_string().into())),
        as_guarded("paint_azure", "shade", sum_of("Azure")),
        as_guarded("paint_crimson", "shade", sum_of("Crimson")),
    ];
    log.check(
        wanted.iter().all(|one| moves.contains(one)),
        "picked whole, on the step: what it offers holds the value each guard wants",
    );
}

/// Which actions an instance can run is what admission reads, so an action past a search's budget refuses it by name
/// with nothing explored, a product exactly at the budget runs, and an action no record of the instance can run costs
/// nothing. A rule that fits stands, and the app is refused by the rule that does not.
fn an_action_past_its_budget_on_the_step(log: &mut Log) {
    let app = on_step(NoTwin(apps::unconnected));
    let facts = app.facts();
    let product: u64 = 16;
    let at_most = |states: u64| SearchLimits {
        max_states: Count(states),
        ..no_limits()
    };
    let bigs = instance_for(&facts, &facts.rules[1]);
    let past = search(&app, &bigs, Some(1), Shortcut::Renaming, &at_most(product - 1)).report;
    let named = matches!(
        &past.ending,
        Ending::AssignmentsPastBudget { action, product: Some(found), budget: BudgetKind::StatesPerRule }
            if action == "open_big" && *found == product
    );
    log.check(
        named && past.states == 0 && past.spent() == 0,
        format!(
            "unconnected, on the step: an action of {product} assignments, past a budget of {}, is refused with zero states: {}",
            product - 1,
            past.ending_line()
        ),
    );
    let at = search(&app, &bigs, Some(1), Shortcut::Renaming, &at_most(product)).report;
    log.check(
        at.ending == Ending::RanOutOfBudget(BudgetKind::StatesPerRule) && at.tried == product,
        format!(
            "unconnected, on the step: a product exactly at the budget runs, and tries {} moves: {}",
            at.tried,
            at.ending_line()
        ),
    );
    let smalls = instance_for(&facts, &facts.rules[0]);
    let beside = search(&app, &smalls, Some(0), Shortcut::Renaming, &at_most(product - 1)).report;
    log.check(
        beside.ending == Ending::Exhausted,
        format!(
            "unconnected, on the step: an action no record of the instance can run costs a search nothing: {}",
            beside.ending_line()
        ),
    );
    let small_budget = Budget {
        states_per_rule: Count(product - 1),
        ..enough()
    };
    let report = explore_app(&app, &small_budget);
    log.check(
        report.out_of_budget() == Some(("bigs_are_big", BudgetKind::StatesPerRule)),
        format!(
            "unconnected, on the step: so the app is refused by the rule past it, and no other: {:?}",
            report.out_of_budget()
        ),
    );
}

/// What a rule alone sets is a bound too: the values of an input no guard compares come from what rules compare it
/// with, and a rule about one record that goes through its own type runs on 3.
fn bounds_come_from_the_rules(log: &mut Log) {
    let report = explore_app(&on_step(NoTwin(apps::bound_by_rules)), &enough());
    let [never_forty, through_its_type] = &report.rules[..] else {
        log.check(false, "bound by rules, on the step: two rules, two searches");
        return;
    };
    let printed = never_forty.to_string();
    log.check(
        printed.contains("amount of open_tally in [39, 40, 41, 42]"),
        format!(
            "bound by rules, on the step: an input no guard compares tries what a rule compares it with:\n{printed}"
        ),
    );
    log.check(
        matches!(&never_forty.ending, Ending::Broken(run) if named_moves(&run.moves) == ["open_tally"]),
        format!(
            "bound by rules, on the step: and the rule falls to that value: {}",
            never_forty.ending_line()
        ),
    );
    log.check(
        never_forty.bounds.records == [("Tally".to_string(), 2)]
            && through_its_type.bounds.records == [("Tally".to_string(), 3)],
        format!(
            "bound by rules, on the step: a rule about one record runs on 2, and on 3 when it goes through its own type: {:?}, {:?}",
            never_forty.bounds.records, through_its_type.bounds.records
        ),
    );
}

/// A time input tries the moments a guard compares it with, each side of each, and the commit's own moment is one of
/// them: an action whose guard wants one side runs, and it is called never enabled only if it never does.
fn a_time_input_reaches_both_sides(log: &mut Log) {
    let report = explore_app(&on_step(NoTwin(apps::booked)), &enough());
    let [rule] = &report.rules[..] else {
        log.check(false, "booked, on the step: one rule, one search");
        return;
    };
    let printed = rule.to_string();
    for bound in [
        "at of book_late in [-1, 0, 1, 99, 100, 101, 102]",
        "at of book_past in [-1, 0, 1, 99, 100, 101, 102]",
    ] {
        log.check(
            printed.contains(bound),
            format!("booked, on the step: it prints {bound}:\n{printed}"),
        );
    }
    log.check(
        report.never_enabled.is_empty(),
        format!(
            "booked, on the step: a guard wanting a time past a constant runs, and so does one wanting a time before the commit's: never enabled {:?}",
            report.never_enabled
        ),
    );
    log.check(
        matches!(&rule.ending, Ending::Broken(run) if run.moves.len() == 1),
        format!(
            "booked, on the step: and the rule falls to one such move: {}",
            rule.ending_line()
        ),
    );
}

/// A fire its guard refuses takes its row away, and its action is no more enabled than a request it refused.
fn a_refused_fire_enables_nothing(log: &mut Log) {
    let report = explore_app(&on_step(NoTwin(apps::a_fire_it_refuses)), &enough());
    log.check(
        report.never_enabled == ["ring"] && report.never_taken == ["ring"],
        format!(
            "a fire it refuses, on the step: an action only ever refused at its fire is never enabled: {:?}, never taken {:?}",
            report.never_enabled, report.never_taken
        ),
    );
}

/// A guard reads its own actor's records and no other's, so one order can't see that another is paid.
fn a_guard_reads_only_its_own_actor(log: &mut Log) {
    let report = explore_app(&on_step(NoTwin(apps::sees_only_itself)), &enough());
    let [rule] = &report.rules[..] else {
        log.check(false, "sees only itself, on the step: one rule, one search");
        return;
    };
    log.check(
        matches!(&rule.ending, Ending::Broken(run) if named_moves(&run.moves) == ["pay", "pay"]),
        format!(
            "sees only itself, on the step: a second order's guard can't see the first is paid: {}",
            rule.ending_line()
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

/// A reference a record keeps is renamed with what it names, however it is kept. Worked out by hand, not read from
/// `encode`: an order is absent or paid for one of 2 invoices or the id no invoice has, so 4 ways, and an invoice is
/// absent or open, so 2, which makes 4 * 4 * 2 * 2 = 64 states. Renaming swaps the orders, the invoices, both or
/// neither, and those leave 16, 8, 8 and 64 of them as they are, so there are (16 + 8 + 8 + 64) / 4 = 24 states up to
/// renaming. A reference that stays put when its invoice is renamed splits some of those, so the count goes up.
fn stored_references_are_renamed(log: &mut Log) {
    let apps: [(&str, fn() -> App); 7] = [
        ("alone", || apps::stored_reference(Kept::Alone)),
        ("in a list", || apps::stored_reference(Kept::InList)),
        ("in a set", || apps::stored_reference(Kept::InSet)),
        ("as a map's key", || apps::stored_reference(Kept::InMap)),
        ("as a map's value", || apps::stored_reference(Kept::InMapValue)),
        ("in a record", || apps::stored_reference(Kept::InRecord)),
        ("in a sum", || apps::stored_reference(Kept::InSum)),
    ];
    for (how, make) in apps {
        let app = on_step(NoTwin(make));
        let facts = app.facts();
        let instance = instance_for(&facts, &facts.rules[0]);
        for shortcut in [Shortcut::None, Shortcut::Renaming] {
            let found = search(&app, &instance, Some(0), shortcut, &no_limits());
            log.check(
                matches!(&found.report.ending, Ending::Broken(run) if run.moves.len() == 2),
                format!(
                    "a reference kept {how}, on the step ({shortcut:?}): the rule falls in two moves, either way round: {}",
                    found.report.ending_line()
                ),
            );
        }
        let by_stateright: std::collections::BTreeSet<Vec<u8>> = reference::state_set(app, &instance)
            .iter()
            .map(|state| plain_bytes(&app, &instance, state))
            .collect();
        let off = search(&app, &instance, None, Shortcut::None, &no_limits());
        let on = search(&app, &instance, None, Shortcut::Renaming, &no_limits());
        log.check(
            off.report.states == 64 && claimed_states(&off) == by_stateright,
            format!(
                "a reference kept {how}, on the step: the search and Stateright reach the 64 states worked out by hand: {} and {}",
                off.report.states,
                by_stateright.len()
            ),
        );
        log.check(
            on.report.states == 24,
            format!(
                "a reference kept {how}, on the step: renaming leaves the 24 worked out by hand: {}",
                on.report.states
            ),
        );
    }
}

/// A call waits on the record that made it, and renames with it. Worked out by hand, not read from `encode`: a job is
/// absent, waiting or settled, and a stamp absent or open, so 3 * 3 * 2 * 2 = 36 states. Renaming swaps the jobs or
/// doesn't, which leaves 3 and 9 of their 9 as they are, so 6, and swaps the stamps or doesn't, which leaves 2 and 4 of
/// their 4, so 3, and that makes 6 * 3 = 18 up to renaming. A call that stays put when its job is renamed splits some of
/// those, and a canonical state's answer lands on the wrong record, so the count goes up.
fn a_waiting_call_is_renamed_with_its_record(log: &mut Log) {
    let app = on_step(Asked);
    let facts = app.facts();
    let instance = instance_for(&facts, &facts.rules[0]);
    let off = search(&app, &instance, None, Shortcut::None, &no_limits());
    let on = search(&app, &instance, None, Shortcut::Renaming, &no_limits());
    log.check(
        off.report.states == 36,
        format!(
            "asked, on the step: the search reaches the 36 states worked out by hand: {}",
            off.report.states
        ),
    );
    log.check(
        on.report.states == 18,
        format!(
            "asked, on the step: renaming leaves the 18 worked out by hand: {}",
            on.report.states
        ),
    );
    for shortcut in [Shortcut::None, Shortcut::Renaming] {
        let found = search(&app, &instance, Some(0), shortcut, &no_limits());
        log.check(
            matches!(&found.report.ending, Ending::Broken(run) if named_moves(&run.moves) == ["begin", "answer settle"]),
            format!(
                "asked, on the step ({shortcut:?}): the answer settles the job that asked: {}",
                found.report.ending_line()
            ),
        );
    }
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
