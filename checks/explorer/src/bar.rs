//! Sesh's bar for the explorer, measured: `explorer-check bar <shape> <rule or -> <ours|ours-renaming|stateright|hand> <threads>`
//! and `explorer-check bar-cfg <shape> <rule>`. A shape is a step function and a size, such as `registry:8` or `shop:3:3`.
//! Each run searches once under one rule across records, and prints one line: what it found, by the clock, in
//! instructions and on the heap. `bar-cfg` prints the TLC model for the same instance, for TLC, tpp and tla-ts to read
//! the module of the same name. It judges nothing: docs/VERIFICATION-BAR.md says what came of it.

use std::time::Instant;

use stateright::{Checker, HasDiscoveries, Model, Property};
use temper_check::explorer::bounds::input_candidates;
use temper_check::explorer::report::{BudgetKind, Ending};
use temper_check::explorer::search::{SearchLimits, Shortcut, search};
use temper_ir::limits::{Bytes, Count, Levels};
use temper_step::explore::{InputKind, InputValue, InputValues, Instance, RecordSlots, RuleAt};

use crate::budget::{heap_during, instructions_during};
use crate::fixtures::Twin;
use crate::fixtures::registry::{
    ASK, ASKING, Asker, DENY, GRANT, HOLDING, IDLE, Move, NO_REPLY, RELEASE, Registry, State,
};
use crate::fixtures::calls::Calls;
use crate::fixtures::seats::Seats;
use crate::on_the_step::{Carried, Heard, Shop, on_step};
use crate::reference::{Drivable, Driver};

/// The same instance a rule's search would have, with these many records of each type, in type order.
pub fn sized<F: Twin>(fixture: &F, counts: &[usize]) -> Instance<F::Value> {
    let facts = fixture.facts();
    let mut first_slot = 0;
    let mut records = Vec::new();
    for (record_type, count) in counts.iter().enumerate() {
        records.push(RecordSlots {
            record_type,
            first_slot,
            count: *count,
        });
        first_slot += count;
    }
    let mut instance = Instance {
        records,
        inputs: Vec::new(),
    };
    for (input, input_facts) in facts.inputs.iter().enumerate() {
        let values = match &input_facts.kind {
            InputKind::Unbounded { constants } => input_candidates(constants),
            InputKind::Wide { small_set } => small_set.clone(),
            InputKind::Id {
                record_type,
                first_move,
            } => {
                let mut values: Vec<F::Value> = instance.slots_of(*record_type).map(F::Value::id).collect();
                values.push(F::Value::id(first_slot));
                if *first_move {
                    values.push(F::Value::id(first_slot + 1));
                }
                values
            }
        };
        instance.inputs.push(InputValues { input, values });
    }
    instance
}

fn rule_named<F: Twin>(fixture: &F, name: &str) -> Result<Option<usize>, String> {
    if name == "-" {
        return Ok(None);
    }
    let facts = fixture.facts();
    let at = facts.rules.iter().position(|rule| rule.name == name);
    at.map(Some).ok_or_else(|| format!("no rule {name}"))
}

fn wide_limits() -> SearchLimits {
    SearchLimits {
        max_depth: Levels(u64::MAX),
        max_states: Count(u64::MAX),
        states_budget: BudgetKind::StatesPerRule,
        bytes_per_state: Bytes(u64::MAX),
    }
}

fn line(
    tool: &str,
    threads: usize,
    states: u64,
    generated: u64,
    depth: u64,
    bad: Option<usize>,
    wall: f64,
    instructions: u64,
    heap: u64,
) {
    let per = |what: u64, of: u64| what / of.max(1);
    println!(
        "{{\"tool\":\"{tool}\",\"threads\":{threads},\"states\":{states},\"generated\":{generated},\"depth\":{depth},\"first_bad_run\":{},\"wall_s\":{wall:.4},\
         \"instr\":{instructions},\"instr_per_gen\":{},\"instr_per_state\":{},\"heap_top\":{heap},\"heap_per_state\":{},\"ns_per_gen\":{:.0}}}",
        bad.map_or("null".to_string(), |moves| moves.to_string()),
        per(instructions, generated),
        per(instructions, states),
        per(heap, states),
        wall * 1e9 / generated.max(1) as f64,
    );
}

fn timed<T>(work: impl FnOnce() -> T) -> (T, f64, u64, u64) {
    let began = Instant::now();
    // Where there is no hardware counter, as on a workspace, only the clock and the heap are read.
    if crate::budget::instruction_counter().is_err() {
        let (result, heap) = heap_during(work);
        return (result, began.elapsed().as_secs_f64(), 0, heap);
    }
    let ((result, heap), instructions) = match instructions_during(|| heap_during(work)) {
        Ok(counted) => counted,
        Err(why) => panic!("{why}"),
    };
    (result, began.elapsed().as_secs_f64(), instructions, heap)
}

fn ours<F: Twin>(fixture: &F, instance: &Instance<F::Value>, rule: Option<usize>, shortcut: Shortcut, tool: &str) {
    let (report, wall, instructions, heap) = timed(|| search(fixture, instance, rule, shortcut, &wide_limits()).report);
    let bad = match &report.ending {
        Ending::Broken(run) => Some(run.moves.len()),
        _ => None,
    };
    line(
        tool,
        1,
        report.states,
        report.generated,
        report.depth_reached,
        bad,
        wall,
        instructions,
        heap,
    );
    println!(
        "{{\"ending\":\"{}\",\"tried\":{}}}",
        report
            .ending_line()
            .chars()
            .take(60)
            .collect::<String>()
            .replace('"', "'"),
        report.tried
    );
}

fn stateright<F: Twin + Drivable>(fixture: F, instance: &Instance<F::Value>, rule: Option<usize>, threads: usize) {
    let driver = Driver {
        fixture,
        instance: instance.clone(),
        rule,
        branches: fixture.facts().branches.len(),
    };
    let ((states, generated, depth, bad), wall, instructions, heap) = timed(|| {
        let checker = driver
            .checker()
            .threads(threads)
            .finish_when(HasDiscoveries::All)
            .spawn_bfs()
            .join();
        (
            checker.unique_state_count() as u64,
            checker.state_count() as u64,
            checker.max_depth() as u64,
            checker.discovery("the rule").map(|path| path.into_actions().len()),
        )
    });
    line(
        "stateright",
        threads,
        states,
        generated,
        depth,
        bad,
        wall,
        instructions,
        heap,
    );
}

/// The registry as a model written for Stateright alone, with no step function under it. A rule across records
/// reads every record of the state, as `Registry::rule_at` does.
struct RegistryModel {
    records: usize,
    rule: usize,
}

impl Model for RegistryModel {
    type State = State;
    type Action = Move;

    fn init_states(&self) -> Vec<State> {
        let asker = Asker {
            status: IDLE,
            to_registry: Vec::new(),
            reply: NO_REPLY,
        };
        vec![State {
            askers: vec![asker; self.records],
            holder: None,
        }]
    }

    fn actions(&self, state: &State, actions: &mut Vec<Move>) {
        for (slot, asker) in state.askers.iter().enumerate() {
            match asker.status {
                IDLE => actions.push(Move::Ask(slot)),
                HOLDING => actions.push(Move::Drop(slot)),
                _ => {}
            }
            if !asker.to_registry.is_empty() {
                actions.push(Move::Deliver { slot, position: 0 });
            }
            if asker.reply != NO_REPLY {
                actions.push(Move::Reply(slot));
            }
        }
    }

    fn next_state(&self, state: &State, action: Move) -> Option<State> {
        let mut next = state.clone();
        match action {
            Move::Ask(slot) => {
                next.askers[slot].status = ASKING;
                next.askers[slot].to_registry.push(ASK);
            }
            Move::Drop(slot) => {
                next.askers[slot].status = IDLE;
                next.askers[slot].to_registry.push(RELEASE);
            }
            Move::Deliver { slot, position } => {
                if next.askers[slot].to_registry.remove(position) == ASK {
                    next.askers[slot].reply = if next.holder.is_none() { GRANT } else { DENY };
                    next.holder = next.holder.or(Some(slot));
                } else if next.holder == Some(slot) {
                    next.holder = None;
                }
            }
            Move::Reply(slot) => {
                let granted = next.askers[slot].reply == GRANT;
                next.askers[slot].status = if granted { HOLDING } else { IDLE };
                next.askers[slot].reply = NO_REPLY;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![Property::always("the rule", |model: &Self, state: &State| {
            use temper_step::explore::ExploreStep;
            Registry.rule_at(model.rule, state) != RuleAt::Broken
        })]
    }
}

fn hand_registry(records: usize, rule: usize, threads: usize) {
    let model = RegistryModel { records, rule };
    let ((states, generated, depth, bad), wall, instructions, heap) = timed(|| {
        let checker = model
            .checker()
            .threads(threads)
            .finish_when(HasDiscoveries::All)
            .spawn_bfs()
            .join();
        (
            checker.unique_state_count() as u64,
            checker.state_count() as u64,
            checker.max_depth() as u64,
            checker.discovery("the rule").map(|path| path.into_actions().len()),
        )
    });
    line(
        "stateright-hand",
        threads,
        states,
        generated,
        depth,
        bad,
        wall,
        instructions,
        heap,
    );
}

fn on<F: Twin + Drivable>(fixture: F, counts: &[usize], rule: &str, tool: &str, threads: usize) -> Result<(), String> {
    let instance = sized(&fixture, counts);
    let rule = rule_named(&fixture, rule)?;
    match tool {
        "ours" => ours(&fixture, &instance, rule, Shortcut::None, tool),
        "ours-renaming" => ours(&fixture, &instance, rule, Shortcut::Renaming, tool),
        "stateright" => stateright(fixture, &instance, rule, threads),
        "cfg" => {
            println!("INIT Init\nNEXT Next");
            for constant in fixture.constants(&instance) {
                println!("CONSTANT {constant}");
            }
            let facts = fixture.facts();
            if let Some(rule) = rule.and_then(|rule| facts.rules.get(rule)) {
                println!("INVARIANT {}", rule.name);
            }
        }
        _ => return Err(format!("no tool {tool} here")),
    }
    Ok(())
}

pub fn run(shape: &str, rule: &str, tool: &str, threads: usize) -> Result<(), String> {
    // With BAR_CLOCK set a run counts no heap, as what admission runs has no counter on its heap: its wall time is then
    // the time to quote, and the same run without it gives the heap.
    if std::env::var_os("BAR_CLOCK").is_some() {
        crate::budget::NOT_COUNTING.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let parts: Vec<&str> = shape.split(':').collect();
    let counts: Vec<usize> = parts[1..].iter().filter_map(|part| part.parse().ok()).collect();
    match parts[0] {
        "registry" if tool == "hand" => {
            let rule = rule_named(&Registry, rule)?.ok_or("the hand-written model wants a rule")?;
            hand_registry(counts[0], rule, threads);
            Ok(())
        }
        "registry" => on(Registry, &counts, rule, tool, threads),
        "seats" => on(Seats, &counts, rule, tool, threads),
        "calls" => on(Calls { journal_only: true }, &counts, rule, tool, threads),
        // The same machine with no sentence on a refused send: each makes the claim, and the report keeps one run of it
        // for each action, where with sentences it keeps every one. Stateright keeps none, so this is the like for like.
        "calls-plain" => on(Calls { journal_only: false }, &counts, rule, tool, threads),
        "shop" => on(on_step(Shop), &counts, rule, tool, threads),
        "carried" => on(on_step(Carried), &counts, rule, tool, threads),
        "heard" => on(on_step(Heard), &counts, rule, tool, threads),
        other => Err(format!("no shape {other}")),
    }
}

// ---- where a search's instructions go ----

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::Read;
use temper_step::explore::{AppFacts, ExploreStep, PendingRow, Renaming, Taken};

thread_local! {
    static COUNTER: RefCell<Option<File>> = const { RefCell::new(None) };
    static SPENT: [Cell<u64>; 8] = const { [const { Cell::new(0) }; 8] };
    static CALLS: [Cell<u64>; 8] = const { [const { Cell::new(0) }; 8] };
}

const PHASES: [&str; 8] = [
    "start",
    "app_moves",
    "pending",
    "step",
    "encode",
    "decode",
    "rule_at",
    "rename_move",
];

fn now() -> u64 {
    COUNTER.with(|counter| {
        let mut held = counter.borrow_mut();
        let Some(file) = held.as_mut() else { return 0 };
        let mut count = [0; 8];
        let _ = file.read_exact(&mut count);
        u64::from_ne_bytes(count)
    })
}

fn in_phase<T>(phase: usize, work: impl FnOnce() -> T) -> T {
    let before = now();
    let result = work();
    let after = now();
    SPENT.with(|spent| spent[phase].set(spent[phase].get() + (after - before)));
    CALLS.with(|calls| calls[phase].set(calls[phase].get() + 1));
    result
}

struct Phases<F>(F);

impl<F: ExploreStep> ExploreStep for Phases<F> {
    type State = F::State;
    type Move = F::Move;
    type Value = F::Value;

    fn facts(&self) -> AppFacts<F::Value> {
        self.0.facts()
    }
    fn start(&self, instance: &Instance<F::Value>) -> Vec<F::State> {
        in_phase(0, || self.0.start(instance))
    }
    fn app_moves(&self, instance: &Instance<F::Value>, state: &F::State, moves: &mut Vec<F::Move>) {
        in_phase(1, || self.0.app_moves(instance, state, moves));
    }
    fn pending(&self, instance: &Instance<F::Value>, state: &F::State, rows: &mut Vec<PendingRow<F::Move>>) {
        in_phase(2, || self.0.pending(instance, state, rows));
    }
    fn step(&self, state: &F::State, one_move: &F::Move, taken: &mut Taken) -> Option<F::State> {
        in_phase(3, || self.0.step(state, one_move, taken))
    }
    fn action_of(&self, one_move: &F::Move) -> usize {
        self.0.action_of(one_move)
    }
    fn rule_at(&self, rule: usize, state: &F::State) -> RuleAt {
        in_phase(6, || self.0.rule_at(rule, state))
    }
    fn encode(&self, state: &F::State, renaming: &Renaming, bytes: &mut Vec<u8>) {
        in_phase(4, || self.0.encode(state, renaming, bytes));
    }
    fn decode(&self, bytes: &[u8]) -> Option<F::State> {
        in_phase(5, || self.0.decode(bytes))
    }
    fn rename_move(&self, one_move: &F::Move, renaming: &Renaming) -> F::Move {
        in_phase(7, || self.0.rename_move(one_move, renaming))
    }
}

fn phases_of<F: Twin + Drivable>(fixture: F, counts: &[usize], rule: &str, shortcut: Shortcut) -> Result<(), String> {
    let instance = sized(&fixture, counts);
    let rule = rule_named(&fixture, rule)?;
    COUNTER.with(|counter| {
        *counter.borrow_mut() = crate::budget::instruction_counter().ok();
    });
    let wrapped = Phases(fixture);
    let began = now();
    let report = search(&wrapped, &instance, rule, shortcut, &wide_limits()).report;
    let total = now() - began;
    let mut accounted = 0;
    for (place, name) in PHASES.iter().enumerate() {
        let spent = SPENT.with(|spent| spent[place].get());
        let calls = CALLS.with(|calls| calls[place].get());
        accounted += spent;
        println!(
            "{name:<12} {:>6.2}%  {spent:>16} instructions, {calls:>10} calls, {:>10} a call",
            spent as f64 * 100.0 / total.max(1) as f64,
            spent / calls.max(1)
        );
    }
    let rest = total.saturating_sub(accounted);
    println!(
        "the search   {:>6.2}%  {rest:>16} instructions",
        rest as f64 * 100.0 / total.max(1) as f64
    );
    println!(
        "total {total} instructions, {} states, {} generated, {} tried: {} a generated state",
        report.states,
        report.generated,
        report.tried,
        total / report.generated.max(1)
    );
    Ok(())
}

pub fn phases(shape: &str, rule: &str, renaming: bool) -> Result<(), String> {
    let parts: Vec<&str> = shape.split(':').collect();
    let counts: Vec<usize> = parts[1..].iter().filter_map(|part| part.parse().ok()).collect();
    let shortcut = if renaming { Shortcut::Renaming } else { Shortcut::None };
    match parts[0] {
        "registry" => phases_of(Registry, &counts, rule, shortcut),
        "seats" => phases_of(Seats, &counts, rule, shortcut),
        "calls" => phases_of(Calls { journal_only: true }, &counts, rule, shortcut),
        "calls-plain" => phases_of(Calls { journal_only: false }, &counts, rule, shortcut),
        "shop" => phases_of(on_step(Shop), &counts, rule, shortcut),
        "carried" => phases_of(on_step(Carried), &counts, rule, shortcut),
        "heard" => phases_of(on_step(Heard), &counts, rule, shortcut),
        other => Err(format!("no shape {other}")),
    }
}

// ---- an app's own rules across records, on what apps hold ----

use std::path::Path;

use temper_admission::explore_app::{AppMove, AppOnTheStep, AppState, Pick};
use temper_check::explorer::bounds::instance_for;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::rule::RuleForm;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;

#[derive(Clone, Copy)]
struct Whole(&'static AppOnTheStep);

impl ExploreStep for Whole {
    type State = AppState;
    type Move = AppMove;
    type Value = Pick;

    fn facts(&self) -> AppFacts<Pick> {
        self.0.facts()
    }
    fn start(&self, instance: &Instance<Pick>) -> Vec<AppState> {
        self.0.start(instance)
    }
    fn app_moves(&self, instance: &Instance<Pick>, state: &AppState, moves: &mut Vec<AppMove>) {
        self.0.app_moves(instance, state, moves);
    }
    fn pending(&self, instance: &Instance<Pick>, state: &AppState, rows: &mut Vec<PendingRow<AppMove>>) {
        self.0.pending(instance, state, rows);
    }
    fn step(&self, state: &AppState, one_move: &AppMove, taken: &mut Taken) -> Option<AppState> {
        self.0.step(state, one_move, taken)
    }
    fn action_of(&self, one_move: &AppMove) -> usize {
        self.0.action_of(one_move)
    }
    fn rule_at(&self, rule: usize, state: &AppState) -> RuleAt {
        self.0.rule_at(rule, state)
    }
    fn encode(&self, state: &AppState, renaming: &Renaming, bytes: &mut Vec<u8>) {
        self.0.encode(state, renaming, bytes);
    }
    fn decode(&self, bytes: &[u8]) -> Option<AppState> {
        self.0.decode(bytes)
    }
    fn rename_move(&self, one_move: &AppMove, renaming: &Renaming) -> AppMove {
        self.0.rename_move(one_move, renaming)
    }
}

/// How one rule's search ended, as a word with no text of the app's.
fn ending_word(ending: &Ending<AppMove>) -> &'static str {
    match ending {
        Ending::Broken(_) => "false",
        Ending::NeverAnswered(_) => "never_answered",
        Ending::SendRefused(_) => "send_refused",
        Ending::Exhausted => "exhausted",
        Ending::HitDepthBound => "depth_bound",
        Ending::RanOutOfBudget(_) => "ran_out",
        Ending::AssignmentsPastBudget { .. } => "assignments_past",
        Ending::CheckerDefect(_) => "defect",
    }
}

/// `explorer-check bar-app <app> <most moves tried>`: every rule across records of one app, with what the explorer says
/// with the renaming shortcut and without it, and what Stateright says driving the same step. It prints numbers and no
/// text of the app's, so it can run on a private app.
pub fn app_rules(path: &str, most: u64) -> Result<(), String> {
    let at = Path::new(path);
    let text = std::fs::read_to_string(at).map_err(|e| format!("{path}: {e}"))?;
    let text = generate_marked_part(&text).unwrap_or(text);
    let files = [BundleFile {
        path: at.display().to_string(),
        text,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let app_id = at.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let Ok(admitted) = load(&files, &ceilings) else {
        println!("{{\"app\":\"{app_id}\",\"load_refused\":true}}");
        return Ok(());
    };
    let cross: Vec<(usize, bool)> = admitted
        .ir
        .rules
        .iter()
        .enumerate()
        .map(|(place, rule)| (place, matches!(rule.form, RuleForm::CrossRecord { .. })))
        .collect();
    let step: &'static AppOnTheStep = Box::leak(Box::new(AppOnTheStep::new(admitted.ir.clone())));
    let whole = Whole(step);
    let facts = whole.facts();
    let limits = SearchLimits {
        max_states: Count(most),
        ..wide_limits()
    };
    for (place, is_cross) in cross {
        let Some(rule) = facts.rules.get(place) else { continue };
        if rule.kind != temper_step::explore::RuleKind::Safety {
            continue;
        }
        let instance = instance_for(&facts, rule);
        let plain = search(&whole, &instance, Some(place), Shortcut::None, &limits).report;
        let renamed = search(&whole, &instance, Some(place), Shortcut::Renaming, &limits).report;
        let bad_of = |ending: &Ending<AppMove>| match ending {
            Ending::Broken(run) => Some(run.moves.len()),
            _ => None,
        };
        let (mut their_states, mut their_bad, mut compared) = (0, None, false);
        // Stateright has no budget of a kind to stop it, so it runs only where the explorer finished, and on one thread.
        if matches!(plain.ending, Ending::Exhausted | Ending::Broken(_)) {
            let driver = Driver {
                fixture: whole,
                instance: instance.clone(),
                rule: Some(place),
                branches: facts.branches.len(),
            };
            let checker = driver.checker().threads(1).finish_when(HasDiscoveries::All).spawn_bfs().join();
            their_states = checker.unique_state_count() as u64;
            their_bad = checker.discovery("the rule").map(|path| path.into_actions().len());
            compared = true;
        }
        let same_states = !compared || !matches!(plain.ending, Ending::Exhausted) || their_states == plain.states;
        let same_answer = !compared || their_bad == bad_of(&plain.ending);
        let renaming_agrees = !matches!(plain.ending, Ending::Exhausted | Ending::Broken(_))
            || !matches!(renamed.ending, Ending::Exhausted | Ending::Broken(_))
            || bad_of(&plain.ending) == bad_of(&renamed.ending);
        println!(
            "{{\"app\":\"{app_id}\",\"rule\":{place},\"cross\":{is_cross},\"types\":{},\"slots\":{},\"at_least\":{},\"plain\":\"{}\",\"renamed\":\"{}\",\
             \"plain_states\":{},\"renamed_states\":{},\"plain_tried\":{},\"bad\":{},\"compared\":{compared},\"their_states\":{their_states},\
             \"their_bad\":{},\"same_states\":{same_states},\"same_answer\":{same_answer},\"renaming_agrees\":{renaming_agrees}}}",
            rule.mentions.len(),
            instance.slot_count(),
            rule.at_least,
            ending_word(&plain.ending),
            ending_word(&renamed.ending),
            plain.states,
            renamed.states,
            plain.tried,
            bad_of(&plain.ending).map_or("null".to_string(), |bad| bad.to_string()),
            their_bad.map_or("null".to_string(), |bad| bad.to_string()),
        );
    }
    Ok(())
}
