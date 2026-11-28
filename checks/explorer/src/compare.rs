//! One step function, three readers: the explorer, Stateright and TLC, on the same instance.

use std::collections::{BTreeSet, HashSet};
use std::fmt::Display;

use temper_check::explorer::bounds::instance_for;
use temper_check::explorer::liveness::search_liveness;
use temper_check::explorer::report::{BudgetKind, Ending, Report};
use temper_check::explorer::search::{SearchLimits, Searched, Shortcut, search};
use temper_ir::limits::{BYTES_PER_EXPLORED_STATE, Count, Levels};
use temper_step::explore::{
    ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleKind, Taken, offered_moves,
};

use crate::fixtures::{Known, KnownLiveness, Twin};
use crate::reference::{self, Drivable};
use crate::tlc::{Tlc, state_text};

/// What failed so far, and what could not run here. Each line printed ends in `: ok`, or says what is wrong, or what
/// did not run and why.
#[derive(Default)]
pub struct Log {
    pub failures: Vec<String>,
    /// A part this machine could not run: it tested nothing, so the check can't pass, and it exits 2 unless a part that
    /// ran failed (focus, Forum a Forum post, 27 Nov: a part that didn't run can't pass).
    pub unrun: Vec<String>,
}

impl Log {
    pub fn could_not_run(&mut self, what: impl Display) {
        println!("COULD NOT RUN: {what}");
        self.unrun.push(what.to_string());
    }

    pub fn check(&mut self, passed: bool, what: impl Display) {
        if passed {
            println!("{what}: ok");
        } else {
            println!("FAILED: {what}");
            self.failures.push(what.to_string());
        }
    }
}

/// Far past anything these fixtures reach, so nothing stops a search but the search being done.
pub fn no_limits() -> SearchLimits {
    SearchLimits {
        max_depth: Levels(u64::MAX),
        max_states: Count(u64::MAX),
        states_budget: BudgetKind::StatesPerRule,
        bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
    }
}

/// The stored states a report claims.
pub fn claimed_states<M>(searched: &Searched<M>) -> BTreeSet<Vec<u8>> {
    (0..searched.report.states as u32)
        .filter_map(|index| searched.store.state(index))
        .map(<[u8]>::to_vec)
        .collect()
}

pub fn plain_bytes<F: ExploreStep>(fixture: &F, instance: &Instance<F::Value>, state: &F::State) -> Vec<u8> {
    let mut bytes = Vec::new();
    fixture.encode(state, &Renaming::identity(instance.slot_count()), &mut bytes);
    bytes
}

/// Every renaming within types, worked out here and not by the search's own code.
fn every_renaming<V>(instance: &Instance<V>) -> Vec<Renaming> {
    let mut forwards: Vec<Vec<usize>> = vec![(0..instance.slot_count()).collect()];
    for records in &instance.records {
        let slots: Vec<usize> = (records.first_slot..records.first_slot + records.count).collect();
        let mut grown = Vec::new();
        for forward in &forwards {
            for order in orders_of(&slots) {
                let mut next = forward.clone();
                for (slot, target) in slots.iter().zip(order) {
                    next[*slot] = target;
                }
                grown.push(next);
            }
        }
        forwards = grown;
    }
    forwards
        .into_iter()
        .map(|forward| Renaming::sending(forward).expect("every order of the slots is a renaming"))
        .collect()
}

fn orders_of(slots: &[usize]) -> Vec<Vec<usize>> {
    let Some((first, rest)) = slots.split_first() else {
        return vec![Vec::new()];
    };
    let mut orders = Vec::new();
    for order in orders_of(rest) {
        for place in 0..=order.len() {
            let mut next = order.clone();
            next.insert(place, *first);
            orders.push(next);
        }
    }
    orders
}

/// The levels of the state graph, by a plain walk over the step with nothing shared with the search.
struct LevelGraph<F: ExploreStep> {
    /// `sizes[d]` holds how many states a run of at most `d` moves can reach.
    sizes: Vec<usize>,
    /// `tried[d]` holds how many moves it takes to find those: every move offered at each state before level `d`.
    tried: Vec<u64>,
    /// How many moves it takes to go through every state.
    all_tried: u64,
    /// Every state, level by level, so the first `sizes[d]` of them are what those runs can reach.
    states: Vec<F::State>,
}

fn level_sizes<F: Drivable>(fixture: &F, instance: &Instance<F::Value>) -> LevelGraph<F> {
    let branches = fixture.facts().branches.len();
    let mut seen: HashSet<F::State> = HashSet::new();
    let mut frontier: Vec<F::State> = Vec::new();
    for state in fixture.start(instance) {
        if seen.insert(state.clone()) {
            frontier.push(state);
        }
    }
    let mut states = frontier.clone();
    let mut sizes = vec![seen.len()];
    let mut tried = vec![0];
    let mut all_tried = 0;
    let mut moves = Vec::new();
    while !frontier.is_empty() {
        let mut next_level = Vec::new();
        for state in &frontier {
            offered_moves(fixture, instance, state, &mut moves);
            all_tried += moves.len() as u64;
            for one_move in &moves {
                if let Some(next) = fixture.step(state, one_move, &mut Taken::none_of(branches))
                    && seen.insert(next.clone())
                {
                    next_level.push(next);
                }
            }
        }
        if !next_level.is_empty() {
            sizes.push(seen.len());
            tried.push(all_tried);
        }
        states.extend(next_level.iter().cloned());
        frontier = next_level;
    }
    LevelGraph {
        sizes,
        tried,
        all_tried,
        states,
    }
}

/// The most assignments any action's inputs have, worked out here from what the app says it takes.
fn most_assignments<F: ExploreStep>(fixture: &F, instance: &Instance<F::Value>) -> u64 {
    let facts = fixture.facts();
    let of_action = |action: usize| {
        let inputs = facts.action_inputs.iter().filter(move |(of, _)| *of == action);
        inputs
            .map(|(_, input)| instance.values_of(*input).len() as u64)
            .product::<u64>()
    };
    (0..facts.actions.len())
        .filter(|action| fixture.action_runs_in(*action, instance))
        .map(of_action)
        .max()
        .unwrap_or(1)
}

/// What every state and move says is reachable: `(actions never enabled, branches never taken)`.
fn never_reached<F: ExploreStep>(
    fixture: &F,
    instance: &Instance<F::Value>,
    states: &[F::State],
) -> (Vec<String>, Vec<String>) {
    let facts = fixture.facts();
    let mut taken = Taken::none_of(facts.branches.len());
    let mut enabled = vec![false; facts.actions.len()];
    let mut moves = Vec::new();
    for state in states {
        offered_moves(fixture, instance, state, &mut moves);
        for one_move in &moves {
            let went = fixture.step(state, one_move, &mut taken).is_some();
            if !taken.take_refused_action() && went {
                enabled[fixture.action_of(one_move)] = true;
            }
        }
    }
    let actions = facts.actions.iter().zip(&enabled).filter(|(_, on)| !**on);
    let branches = facts
        .branches
        .iter()
        .enumerate()
        .filter(|(index, _)| !taken.was_taken(*index));
    (
        actions.map(|(name, _)| name.clone()).collect(),
        branches.map(|(_, name)| name.clone()).collect(),
    )
}

/// Runs a reported run through the step, with none of the search's code.
fn final_state<F: ExploreStep>(fixture: &F, start: &[u8], moves: &[F::Move]) -> Option<(F::State, Vec<F::State>)> {
    let branches = fixture.facts().branches.len();
    let mut state = fixture.decode(start)?;
    let mut passed = vec![state.clone()];
    for one_move in moves {
        state = fixture.step(&state, one_move, &mut Taken::none_of(branches))?;
        passed.push(state.clone());
    }
    Some((state, passed))
}

/// Does TLC's run, state by state, go through the step? Each next state must be one the step can reach
/// with one offered move, as S-VERIFY-05 asks of a TLC violation before it counts.
fn tlc_run_replays<F: Twin>(fixture: &F, instance: &Instance<F::Value>, run: &[String]) -> bool {
    let text = |state: &F::State| state_text(fixture.tla_state(state));
    let branches = fixture.facts().branches.len();
    let Some(first) = run.first() else {
        return false;
    };
    let Some(mut state) = fixture.start(instance).into_iter().find(|state| text(state) == *first) else {
        return false;
    };
    let mut moves = Vec::new();
    for wanted in run.iter().skip(1) {
        offered_moves(fixture, instance, &state, &mut moves);
        let mut steps = moves
            .iter()
            .filter_map(|one_move| fixture.step(&state, one_move, &mut Taken::none_of(branches)));
        match steps.find(|next| text(next) == *wanted) {
            Some(next) => state = next,
            None => return false,
        }
    }
    true
}

/// Every instance of an app's rules, and the safety rules each one holds.
fn instances_of<F: ExploreStep>(fixture: &F) -> Vec<(Instance<F::Value>, Vec<usize>)> {
    let facts = fixture.facts();
    let mut instances: Vec<(Instance<F::Value>, Vec<usize>)> = Vec::new();
    for (index, rule) in facts.rules.iter().enumerate() {
        let instance = instance_for(&facts, rule);
        let is_safety = rule.kind == RuleKind::Safety;
        match instances.iter_mut().find(|(known, _)| *known == instance) {
            Some((_, rules)) if is_safety => rules.push(index),
            Some(_) => {}
            None => instances.push((instance, if is_safety { vec![index] } else { Vec::new() })),
        }
    }
    instances
}

/// The whole comparison on one step function.
pub fn compare<F: Twin + Drivable>(fixture: F, tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    let facts = fixture.facts();
    let module = F::MODULE;
    let limits = no_limits();
    for (nth, (instance, rules)) in instances_of(&fixture).into_iter().enumerate() {
        let at = format!("{module}, {} records", instance.slot_count());

        // The whole state set, read three ways, with the shortcut off.
        let states = reference::state_set(fixture, &instance);
        let plain: BTreeSet<Vec<u8>> = states
            .iter()
            .map(|state| plain_bytes(&fixture, &instance, state))
            .collect();
        let invariants: Vec<&str> = rules
            .iter()
            .filter_map(|rule| facts.rules.get(*rule))
            .map(|rule| rule.name.as_str())
            .collect();
        let by_tlc = tlc.safety(module, &nth.to_string(), &fixture.constants(&instance), &invariants)?;

        let off = search(&fixture, &instance, None, Shortcut::None, &limits);
        log.check(
            off.report.ending == Ending::Exhausted,
            format!("{at}: the search with no shortcut finishes"),
        );
        let found = claimed_states(&off);
        log.check(
            found == plain,
            format!(
                "{at}: the search and Stateright reach one state set, {} states against {}",
                found.len(),
                plain.len()
            ),
        );
        log.check(
            found.len() as u64 == off.report.states,
            format!("{at}: the report's count is the number of states it stored"),
        );
        let as_tla: BTreeSet<String> = found
            .iter()
            .filter_map(|bytes| fixture.decode(bytes))
            .map(|state| state_text(fixture.tla_state(&state)))
            .collect();
        log.check(
            as_tla == by_tlc.states,
            format!(
                "{at}: the search and TLC reach one state set, {} states against {}",
                as_tla.len(),
                by_tlc.states.len()
            ),
        );
        log.check(
            off.report.depth_reached == by_tlc.depth,
            format!(
                "{at}: the search and TLC reach one depth, {} against {}",
                off.report.depth_reached, by_tlc.depth
            ),
        );

        // The renaming shortcut, against the same set with no shortcut.
        let renamings = every_renaming(&instance);
        let by_hand: BTreeSet<Vec<u8>> = states
            .iter()
            .map(|state| {
                let forms = renamings.iter().map(|renaming| {
                    let mut bytes = Vec::new();
                    fixture.encode(state, renaming, &mut bytes);
                    bytes
                });
                forms.min().unwrap_or_default()
            })
            .collect();
        let on = search(&fixture, &instance, None, Shortcut::Renaming, &limits);
        log.check(
            claimed_states(&on) == by_hand,
            format!(
                "{at}: renaming keeps exactly one state of each renamed set, {} of {}",
                by_hand.len(),
                plain.len()
            ),
        );

        // What the report says it never reached.
        let (never_enabled, never_taken) = never_reached(&fixture, &instance, &states);
        for (name, report) in [("off", &off.report), ("on", &on.report)] {
            log.check(
                report.never_enabled == never_enabled && report.never_taken == never_taken,
                format!(
                    "{at}: with the shortcut {name}, it never enabled {never_enabled:?} and never took {never_taken:?}"
                ),
            );
        }

        check_coverage_claim(&fixture, &instance, &off.report, &at, log);

        // Each rule's answer, by all three, and its first bad run.
        for rule in &rules {
            let name = facts.rules.get(*rule).map_or("?", |rule| rule.name.as_str());
            let known = fixture
                .known()
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, known)| *known);
            let at = format!("{at}, {name}");
            let by_stateright = reference::first_bad_run(fixture, &instance, *rule);
            let by_tlc_run = by_tlc.violations.get(name);
            for shortcut in [Shortcut::None, Shortcut::Renaming] {
                let searched = search(&fixture, &instance, Some(*rule), shortcut, &limits);
                let again = search(&fixture, &instance, Some(*rule), shortcut, &limits);
                log.check(
                    searched.report == again.report
                        && claimed_states(&searched) == claimed_states(&again)
                        && searched.report.to_string() == again.report.to_string(),
                    format!("{at} ({shortcut:?}): two searches give one report and one state set"),
                );
                log.check(
                    reaches_what_it_claims(&fixture, &instance, &searched),
                    format!("{at} ({shortcut:?}): what it says it never reached is exactly true of what it expanded"),
                );
                match &searched.report.ending {
                    Ending::Broken(run) => {
                        let depth = run.moves.len() as u64;
                        log.check(
                            known == Some(Known::FalseAt(depth)),
                            format!("{at} ({shortcut:?}): the search finds it false in {depth} moves, known {known:?}"),
                        );
                        log.check(
                            by_stateright == Some(run.moves.len()),
                            format!(
                                "{at} ({shortcut:?}): Stateright's first bad run has one length, {by_stateright:?}"
                            ),
                        );
                        log.check(
                            by_tlc_run.map(|run| run.len().saturating_sub(1)) == Some(run.moves.len()),
                            format!("{at} ({shortcut:?}): TLC's first bad run has one length"),
                        );
                        let replayed = final_state(&fixture, &run.start, &run.moves);
                        log.check(
                            replayed.is_some_and(|(last, _)| fixture.rule_at(*rule, &last) == RuleAt::Broken),
                            format!("{at} ({shortcut:?}): the run replays through the step and breaks the rule"),
                        );
                    }
                    Ending::Exhausted => {
                        log.check(
                            known == Some(Known::Holds),
                            format!("{at} ({shortcut:?}): the search clears it, known {known:?}"),
                        );
                        log.check(
                            by_stateright.is_none() && by_tlc_run.is_none(),
                            format!("{at} ({shortcut:?}): neither Stateright nor TLC finds a violation"),
                        );
                    }
                    other => log.check(false, format!("{at} ({shortcut:?}): the search ended {other:?}")),
                }
            }
            if let Some(run) = by_tlc_run {
                log.check(
                    tlc_run_replays(&fixture, &instance, run),
                    format!("{at}: TLC's violation replays through the step"),
                );
            }
        }
    }
    compare_liveness(fixture, tlc, log)
}

/// What a report says it never reached, read from the states it says it expanded with none of the search's code.
/// (Sesh, 9 November, "1 3 4 5 6 - yes", to turning the coverage pass off: it reads those, no longer all it claims.)
fn reaches_what_it_claims<F: ExploreStep>(
    fixture: &F,
    instance: &Instance<F::Value>,
    searched: &Searched<F::Move>,
) -> bool {
    let states: Vec<F::State> = (0..searched.report.expanded as u32)
        .filter_map(|index| fixture.decode(searched.store.state(index)?))
        .collect();
    never_reached(fixture, instance, &states)
        == (
            searched.report.never_enabled.clone(),
            searched.report.never_taken.clone(),
        )
}

/// A report's depth, state count, ending and coverage are exactly true however the search was cut short.
fn check_coverage_claim<F: Drivable>(
    fixture: &F,
    instance: &Instance<F::Value>,
    full: &Report<F::Move>,
    at: &str,
    log: &mut Log,
) {
    let LevelGraph {
        sizes,
        tried,
        all_tried,
        states,
    } = level_sizes(fixture, instance);
    // Exactly what the states it expanded reach, with nothing of the search's in it, and each line says how many.
    let reaches = |report: &Report<F::Move>| {
        let expanded = states.get(..report.expanded as usize).unwrap_or_default();
        let over = format!(
            "(only over the {} of {} states it expanded)\n",
            report.expanded, report.states
        );
        let printed = report.to_string();
        never_reached(fixture, instance, expanded) == (report.never_enabled.clone(), report.never_taken.clone())
            && printed.matches(&over).count() == 2
    };
    // It went on from every level before the last one it finished, and from none of that.
    let before_the_last = |finished: usize| finished.checked_sub(1).map_or(0, |level| sizes[level] as u64);
    let total = sizes.last().copied().unwrap_or(0) as u64;
    log.check(
        total == full.states && full.expanded == full.states,
        format!("{at}: a plain walk finds the same {total} states, and with nothing left it expanded them all"),
    );
    log.check(
        all_tried == full.tried,
        format!("{at}: a plain walk tries the same {all_tried} moves"),
    );
    let mut wrong = Vec::new();
    for depth in 0..sizes.len().min(6) {
        let limits = SearchLimits {
            max_depth: Levels(depth as u64),
            ..no_limits()
        };
        let report = search(fixture, instance, None, Shortcut::None, &limits).report;
        let holds = report.states == sizes[depth] as u64
            && report.expanded == before_the_last(depth)
            && report.depth_reached == depth as u64
            && (report.ending == Ending::HitDepthBound || sizes.len() == depth);
        if !holds || !reaches(&report) {
            wrong.push(format!(
                "depth bound {depth}: {} states, {:?}, never enabled {:?}, never taken {:?}",
                report.states, report.ending, report.never_enabled, report.never_taken
            ));
        }
        if !reaches_what_it_claims(
            fixture,
            instance,
            &search(fixture, instance, None, Shortcut::Renaming, &limits),
        ) {
            wrong.push(format!("depth bound {depth}, renamed: what it never reached"));
        }
    }
    let most = most_assignments(fixture, instance);
    for states_at_most in [all_tried.saturating_sub(1), all_tried / 2, all_tried / 3, 1] {
        let limits = SearchLimits {
            max_states: Count(states_at_most),
            ..no_limits()
        };
        let report = search(fixture, instance, None, Shortcut::None, &limits).report;
        // The deepest finished level under the budget, the first always being finished.
        let fits = |level: &usize| tried[*level] <= states_at_most && sizes[*level] as u64 <= states_at_most;
        let finished = (0..sizes.len()).rev().find(fits).unwrap_or(0);
        let holds = if states_at_most < most {
            report.states == 0 && report.expanded == 0 && matches!(report.ending, Ending::AssignmentsPastBudget { .. })
        } else {
            report.states == sizes[finished] as u64
                && report.expanded == before_the_last(finished)
                && report.depth_reached == finished as u64
                && report.ending == Ending::RanOutOfBudget(BudgetKind::StatesPerRule)
        };
        if !holds || !reaches(&report) {
            wrong.push(format!(
                "at most {states_at_most} states: {} states at depth {}, {:?}, never enabled {:?}, never taken {:?}",
                report.states, report.depth_reached, report.ending, report.never_enabled, report.never_taken
            ));
        }
        if !reaches_what_it_claims(
            fixture,
            instance,
            &search(fixture, instance, None, Shortcut::Renaming, &limits),
        ) {
            wrong.push(format!(
                "at most {states_at_most} states, renamed: what it never reached"
            ));
        }
    }
    log.check(
        wrong.is_empty(),
        format!("{at}: cut short at any depth or budget, the report claims exactly what it finished {wrong:?}"),
    );
}

/// Each liveness rule's answer, by the search and by TLC under the same fairness.
fn compare_liveness<F: Twin + Drivable>(fixture: F, tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    let facts = fixture.facts();
    for (index, rule) in facts
        .rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| rule.kind == RuleKind::Liveness)
    {
        let instance = instance_for(&facts, rule);
        let name = rule.name.as_str();
        let at = format!("{}, {} records, {name}", F::MODULE, instance.slot_count());
        let known = fixture
            .known_liveness()
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, known)| *known);
        let tlc_says_false = tlc.property_fails(F::MODULE, &fixture.constants(&instance), name)?;
        let searched = search_liveness(&fixture, &instance, index, &no_limits());
        let again = search_liveness(&fixture, &instance, index, &no_limits());
        log.check(
            searched.report == again.report,
            format!("{at}: two searches give one report"),
        );
        let found = match &searched.report.ending {
            Ending::Exhausted => Some(KnownLiveness::Holds),
            Ending::NeverAnswered(run) => {
                let shape = if run.cycle.is_empty() {
                    KnownLiveness::FalseStopping
                } else {
                    KnownLiveness::FalseCycling
                };
                log.check(
                    lasso_stands(&fixture, &instance, index, &run.start, &run.to_cycle, &run.cycle),
                    format!("{at}: the run replays, asks, is never answered and owes nothing"),
                );
                Some(shape)
            }
            other => {
                log.check(false, format!("{at}: the search ended {other:?}"));
                None
            }
        };
        log.check(
            found == known,
            format!("{at}: the search says {found:?}, known {known:?}"),
        );
        log.check(
            tlc_says_false == (found != Some(KnownLiveness::Holds)),
            format!("{at}: TLC says it fails: {tlc_says_false}, under the same fairness"),
        );
    }
    Ok(())
}

/// Holds a reported liveness run to what it claims, with none of the search's code.
fn lasso_stands<F: ExploreStep>(
    fixture: &F,
    instance: &Instance<F::Value>,
    rule: usize,
    start: &[u8],
    to_cycle: &[F::Move],
    cycle: &[F::Move],
) -> bool {
    let Some((entry, before)) = final_state(fixture, start, to_cycle) else {
        return false;
    };
    let mut bytes = Vec::new();
    fixture.encode(&entry, &Renaming::identity(0), &mut bytes);
    let Some(entry_bytes) = fixture.decode(&bytes).map(|_| bytes) else {
        return false;
    };
    let Some((last, round)) = final_state(fixture, &entry_bytes, cycle) else {
        return false;
    };
    let same = |one: &F::State, other: &F::State| {
        let mut a = Vec::new();
        let mut b = Vec::new();
        fixture.encode(one, &Renaming::identity(0), &mut a);
        fixture.encode(other, &Renaming::identity(0), &mut b);
        a == b
    };
    let readings = before.iter().map(|state| fixture.rule_at(rule, state));
    let waiting = readings.fold(false, |open, reading| match reading {
        RuleAt::Waiting => true,
        RuleAt::Answered => false,
        _ => open,
    });
    let never_answered = round
        .iter()
        .all(|state| fixture.rule_at(rule, state) != RuleAt::Answered);
    let rows_of = |state: &F::State| {
        let mut rows: Vec<PendingRow<F::Move>> = Vec::new();
        fixture.pending(instance, state, &mut rows);
        rows
    };
    // The predicate, stated again here: a row is owed if it can go in every state the run keeps coming
    // back to, and it can go unless it is held or an older row of its lane is still there.
    let goes_in = |state: &F::State, row_is: &F::Move| {
        let rows = rows_of(state);
        rows.iter().any(|row| {
            let waits = matches!(row.follow_on, FollowOn::Queued { .. })
                && rows
                    .iter()
                    .any(|older| older.follow_on == row.follow_on && older.position < row.position);
            row.delivers == *row_is && !row.held && !waits
        })
    };
    let owes_nothing = !rows_of(&entry)
        .iter()
        .any(|row| round.iter().all(|state| goes_in(state, &row.delivers)));
    waiting && never_answered && same(&last, &entry) && owes_nothing
}
