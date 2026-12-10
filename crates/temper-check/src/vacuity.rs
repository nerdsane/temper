use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Sources;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::RuleForm;
use temper_ir::values::Name;
use temper_load::field_reads::{FieldsRead, RuleReads};
use temper_step::explore::{AppFacts, ExploreStep, InputKind, InputValue, Instance, RuleFacts, RuleKind};
use temper_step::interpret::reads_and_writes::{ActionParts, Reads, is_input, is_literal};

use crate::explorer::Budget;
use crate::explorer::bounds::instance_for;
use crate::explorer::report::{BudgetKind, Ending, Report};
use crate::explorer::search::{SearchLimits, Shortcut, action_assignments, search};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writes {
    pub fields: BTreeSet<(Name, Name)>,
    pub created: BTreeSet<Name>,
}

impl Writes {
    pub fn of(app: &App) -> Self {
        let mut written: BTreeMap<(Name, Name), Vec<&Expr>> = BTreeMap::new();
        let mut creations: BTreeMap<Name, Vec<BTreeSet<Name>>> = BTreeMap::new();
        for action in &app.actions {
            let creates = matches!(
                action.sources,
                Sources::Absent | Sources::Imported | Sources::Opening(_)
            );
            let parts = ActionParts::of(action);
            for (written_to, value) in parts.sets {
                written.entry(written_to).or_default().push(value);
            }
            for (record, gives) in parts.spawns {
                creations.entry(record).or_default().push(gives);
            }
            if creates {
                creations.entry(action.record.clone()).or_default().push(parts.sets_own);
            }
        }
        let mut fields = BTreeSet::new();
        for ((record, field), values) in &written {
            let first = values.first().copied();
            let one_literal = first.is_some_and(is_literal) && values.iter().all(|value| Some(*value) == first);
            let made = creations.get(record).map(Vec::as_slice).unwrap_or_default();
            let every_creation_gives_it = !made.is_empty() && made.iter().all(|gives| gives.contains(field));
            if !(one_literal && every_creation_gives_it) {
                fields.insert((record.clone(), field.clone()));
            }
        }
        Writes {
            fields,
            created: creations.into_keys().collect(),
        }
    }

    pub fn writes_a_field_of(&self, record: &Name) -> bool {
        self.fields.iter().any(|(written, _)| written == record)
    }
}

pub fn what_affects(reads: &RuleReads, writes: &Writes) -> Option<String> {
    if reads.unsure {
        return Some("it reads a created or updated time, or a record this can't tie to its fields".to_string());
    }
    if let Some((record, field)) = reads.fields.iter().find(|read| writes.fields.contains(*read)) {
        return Some(format!(
            "a move changes the field {} of a {}",
            field.as_str(),
            record.as_str()
        ));
    }
    if let Some(record) = reads.tables.iter().find(|record| writes.created.contains(*record)) {
        return Some(format!("a move creates a {}", record.as_str()));
    }
    let whole = reads
        .whole
        .iter()
        .chain(reads.bound_whole.then_some(&reads.tables).into_iter().flatten());
    for record in whole {
        if writes.writes_a_field_of(record) || writes.created.contains(record) {
            return Some(format!("it reads a {} whole, which a move changes", record.as_str()));
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NothingAffects {
    pub rule: String,
    pub reads: String,
}

pub fn rules_nothing_affects(app: &App) -> Vec<NothingAffects> {
    let writes = Writes::of(app);
    let mut vacuous = Vec::new();
    for rule in &app.rules {
        if matches!(rule.form, RuleForm::Policy { .. }) {
            continue;
        }
        let reads = RuleReads::of(rule);
        if what_affects(&reads, &writes).is_none() {
            let mut named: Vec<String> = reads
                .fields
                .iter()
                .map(|(record, field)| format!("the field {} of a {}", field.as_str(), record.as_str()))
                .collect();
            named.extend(
                reads
                    .tables
                    .iter()
                    .map(|record| format!("the table of {}", record.as_str())),
            );
            named.extend(reads.whole.iter().map(|record| format!("a {} whole", record.as_str())));
            let reads = if named.is_empty() {
                "no record".to_string()
            } else {
                named.join(", ")
            };
            vacuous.push(NothingAffects {
                rule: rule.name.as_str().to_string(),
                reads,
            });
        }
    }
    vacuous
}

pub fn inputs_nothing_reads(app: &App) -> BTreeSet<(Name, Name, Name)> {
    let each_action: Vec<ActionParts<'_>> = app.actions.iter().map(ActionParts::of).collect();
    let Some(read) = FieldsRead::of(app) else {
        return BTreeSet::new();
    };
    let read_later = |record: &Name, field: &Name| read.reads(record, field);
    let mut unread = BTreeSet::new();
    for (action, parts) in app.actions.iter().zip(&each_action) {
        let read_here = Reads::of(
            parts
                .guards
                .iter()
                .chain(&parts.picks)
                .chain(&parts.follow_ons)
                .copied(),
        );
        for key in action.input.keys.iter().map(|key| &key.name) {
            if read_here.inputs.contains(key) {
                continue;
            }
            let used_or_read = parts.sets.iter().any(|((record, field), value)| {
                if is_input(value, key) {
                    read_later(record, field)
                } else {
                    Reads::of([*value]).inputs.contains(key)
                }
            });
            if !used_or_read {
                unread.insert((action.record.clone(), action.name.clone(), key.clone()));
            }
        }
    }
    unread
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeverEnabled {
    pub at: usize,
    pub search: Vec<String>,
}

/// An action whose inputs have more assignments than its search's budget, so its search left them out: how many
/// there are, or none past what 64 bits count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub at: usize,
    pub assignments: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Enabling {
    pub never_enabled: Vec<NeverEnabled>,
    pub not_shown: Vec<NeverEnabled>,
    /// Each action of `not_shown` that is there because its own inputs were past the budget.
    pub skipped: Vec<Skipped>,
    /// Each action pass 1 found past the budget, whether or not a narrowed round has since shown it enabled: the moves
    /// after it may still be shown only on inputs a solver proposes for it.
    pub wide: Vec<Skipped>,
    pub searched: Vec<String>,
    /// What these searches left of the app's states.
    pub left: u64,
}

fn sets_with_actions(record_types: usize, messages: &[(usize, usize)], moved: &[usize]) -> Vec<Vec<usize>> {
    let mut set_of: Vec<usize> = (0..record_types).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for (from, to) in messages {
            let (Some(one), Some(other)) = (set_of.get(*from).copied(), set_of.get(*to).copied()) else {
                continue;
            };
            let least = one.min(other);
            for each in &mut set_of {
                if (*each == one || *each == other) && *each != least {
                    *each = least;
                    changed = true;
                }
            }
        }
    }
    let mut sets: Vec<Vec<usize>> = Vec::new();
    for leader in 0..record_types {
        let members: Vec<usize> = (0..record_types)
            .filter(|at| set_of.get(*at) == Some(&leader))
            .collect();
        if members.iter().any(|member| moved.contains(member)) {
            sets.push(members);
        }
    }
    sets
}

/// Precomputed full-budget pass-1 and pass-2 searches for one connected set of record types, ready to be merged in set
/// order by [`finish_vacuity_sets`] (with exact sequential fallback if cumulative `states_per_app` ever drops below
/// `states_per_rule`).
pub struct VacuitySetSearch<V, M> {
    set: Vec<usize>,
    name: String,
    instance: Instance<V>,
    pass1_report: Report<M>,
    pass1_skipped: BTreeMap<usize, Option<u64>>,
    pass2: Option<PrecomputedPass2>,
}

struct PrecomputedPass2 {
    rounds: Vec<(u64, String)>,
    wanted_after: BTreeSet<usize>,
}

/// The connected sets of record types whose actions vacuity searches, in deterministic order.
pub fn vacuity_sets<S: ExploreStep>(step: &S, moves: &[usize]) -> Vec<Vec<usize>> {
    let facts = step.facts();
    sets_with_actions(facts.record_types.len(), &facts.messages, moves)
}

/// Runs pass 1 and (when pass 1 does not finish) pass 2's narrowed rounds for one connected set of record types under
/// one rule's full budget (`states_per_rule`), without touching any other set's state.
pub fn search_vacuity_set<S: ExploreStep>(
    step: &S,
    budget: &Budget,
    moves: &[usize],
    compared: &[Vec<S::Value>],
    set: Vec<usize>,
) -> VacuitySetSearch<S::Value, S::Move> {
    let facts = step.facts();
    let names: Vec<&str> = set
        .iter()
        .filter_map(|at| facts.record_types.get(*at))
        .map(String::as_str)
        .collect();
    let name = format!("the actions of {}", names.join(", "));
    let wanted_rule = RuleFacts {
        name: name.clone(),
        kind: RuleKind::Safety,
        mentions: set.clone(),
        compares: Vec::new(),
        at_least: 0,
    };
    let instance = instance_for(&facts, &wanted_rule);
    let limits = limits_of(budget, budget.states_per_rule.0);
    let (trimmed, pass1_skipped) = past_the_budget(step, &facts, &instance, &limits);
    let mut pass1_report = search(step, &trimmed, None, Shortcut::Renaming, &limits).report;
    pass1_report.rule = Some(name.clone());
    let finished = matches!(pass1_report.ending, Ending::Exhausted | Ending::HitDepthBound) && pass1_skipped.is_empty();
    let pass2 = (!finished).then(|| {
        let in_set = |at: usize| moves.get(at).is_some_and(|record_type| set.contains(record_type));
        let mut wanted: BTreeSet<usize> = facts
            .actions
            .iter()
            .zip(moves)
            .enumerate()
            .filter_map(|(at, (action, record_type))| {
                (set.contains(record_type)
                    && (pass1_skipped.contains_key(&at) || pass1_report.never_enabled.contains(action)))
                .then_some(at)
            })
            .collect();
        let mut tried = alloc::vec![instance.clone()];
        let mut rounds = Vec::new();
        for round in 1..=2u8 {
            if wanted.is_empty() || budget.states_per_rule.0 == 0 {
                break;
            }
            let mut narrowed = instance.clone();
            for &(action, input) in &facts.action_inputs {
                if !in_set(action) || (round > 1 && wanted.contains(&action)) {
                    continue;
                }
                let (Some(values), Some(of)) = (
                    narrowed.inputs.iter_mut().find(|one| one.input == input),
                    facts.inputs.get(input),
                ) else {
                    continue;
                };
                values.values = narrowed_values(&of.kind, &values.values, compared.get(input));
            }
            if tried.contains(&narrowed) {
                continue;
            }
            let fitted = fitted_to_the_budget(step, &facts, &narrowed, compared, limits.max_states.0);
            let (trimmed, skipped) = past_the_budget(step, &facts, &fitted, &limits);
            let mut report = search(step, &trimmed, None, Shortcut::Renaming, &limits).report;
            report.rule = Some(format!("{name}, narrowed round {round}"));
            let printed = format!("{report}");
            let lines: Vec<&str> = printed.lines().map(str::trim).collect();
            rounds.push((report.spent(), lines.join("; ")));
            wanted.retain(|at| {
                skipped.contains_key(at)
                    || facts
                        .actions
                        .get(*at)
                        .is_none_or(|action| report.never_enabled.contains(action))
            });
            tried.push(narrowed);
        }
        PrecomputedPass2 {
            rounds,
            wanted_after: wanted,
        }
    });
    VacuitySetSearch {
        set,
        name,
        instance,
        pass1_report,
        pass1_skipped,
        pass2,
    }
}

fn can_reuse_pass2(mut left: u64, per_rule: u64, rounds: &[(u64, String)]) -> bool {
    for &(spent, _) in rounds {
        if left == 0 || left < per_rule {
            return false;
        }
        left = left.saturating_sub(spent);
    }
    true
}

/// Merges per-set searches in exact set order under `budget.states_per_app`, falling back to sequential search for any
/// set or pass-2 round whose remaining `left` drops below `budget.states_per_rule`, so the resulting [`Enabling`] is
/// byte-for-byte identical to sequential execution.
pub fn finish_vacuity_sets<S: ExploreStep>(
    step: &S,
    budget: &Budget,
    moves: &[usize],
    compared: &[Vec<S::Value>],
    precomputed: Vec<VacuitySetSearch<S::Value, S::Move>>,
) -> Enabling {
    let facts = step.facts();
    let mut enabling = Enabling::default();
    let mut left = budget.states_per_app.0;
    let mut unfinished = Vec::new();
    for item in precomputed {
        let VacuitySetSearch {
            set,
            name,
            instance,
            pass1_report,
            pass1_skipped,
            pass2,
        } = item;
        let limits = limits_of(budget, left);
        let (report, skipped, pass2) = if left >= budget.states_per_rule.0 {
            (pass1_report, pass1_skipped, pass2)
        } else {
            let (trimmed, skipped) = past_the_budget(step, &facts, &instance, &limits);
            let mut report = search(step, &trimmed, None, Shortcut::Renaming, &limits).report;
            report.rule = Some(name.clone());
            (report, skipped, None)
        };
        left = left.saturating_sub(report.spent());
        let printed = format!("{report}");
        let lines: Vec<String> = printed.lines().map(|line| line.trim().to_string()).collect();
        enabling.searched.push(lines.join("; "));
        let finished = matches!(report.ending, Ending::Exhausted | Ending::HitDepthBound) && skipped.is_empty();
        for (at, (action, record_type)) in facts.actions.iter().zip(moves).enumerate() {
            if set.contains(record_type) && (skipped.contains_key(&at) || report.never_enabled.contains(action)) {
                let search = if let Some(product) = skipped.get(&at) {
                    enabling.skipped.push(Skipped {
                        at,
                        assignments: *product,
                    });
                    enabling.wide.push(Skipped {
                        at,
                        assignments: *product,
                    });
                    let count = match product {
                        Some(total) => format!("{total} assignments"),
                        None => "more than 64 bits can count assignments".to_string(),
                    };
                    let head = format!(
                        "{name}: action {action} has {count} of its inputs, past its {}",
                        limits.states_budget
                    );
                    let mut detail = Vec::with_capacity(lines.len().saturating_add(1));
                    detail.push(head);
                    detail.extend(lines.iter().cloned());
                    detail
                } else if !skipped.is_empty() {
                    let skipped_names: Vec<&str> = skipped
                        .keys()
                        .filter_map(|idx| facts.actions.get(*idx).map(String::as_str))
                        .collect();
                    let head = format!(
                        "{name}: skipped over-budget action(s) {}; could not show {action} dead",
                        skipped_names.join(", ")
                    );
                    let mut detail = Vec::with_capacity(lines.len().saturating_add(1));
                    detail.push(head);
                    detail.extend(lines.iter().cloned());
                    detail
                } else {
                    lines.clone()
                };
                let found = NeverEnabled { at, search };
                if finished {
                    enabling.never_enabled.push(found);
                } else {
                    enabling.not_shown.push(found);
                }
            }
        }
        if !finished {
            unfinished.push((set, name, instance, pass2));
        }
    }
    for (set, name, instance, pass2) in unfinished {
        if let Some(PrecomputedPass2 { rounds, wanted_after }) = pass2
            && can_reuse_pass2(left, budget.states_per_rule.0, &rounds)
        {
            for (spent, searched) in rounds {
                left = left.saturating_sub(spent);
                enabling.searched.push(searched);
            }
            let in_set = |at: usize| moves.get(at).is_some_and(|record_type| set.contains(record_type));
            let shown = |at: usize| in_set(at) && !wanted_after.contains(&at);
            enabling.not_shown.retain(|one| !shown(one.at));
            enabling.skipped.retain(|one| !shown(one.at));
        } else {
            let pass_1 = (set.as_slice(), name.as_str(), &instance);
            shown_in_rounds(step, budget, &mut left, moves, pass_1, compared, &mut enabling);
        }
    }
    enabling.left = left;
    enabling
}

/// Which actions no state enables, by a search of each set of record types messages connect (pass 1, which alone may
/// say one is dead), then, for each set pass 1 did not finish, narrowed rounds that may only show an action enabled
/// that pass 1 could not ([`shown_in_rounds`]). `compared` is, by input, the values its own action's guards compare
/// it with.
pub fn actions_never_enabled<S: ExploreStep>(
    step: &S,
    budget: &Budget,
    moves: &[usize],
    compared: &[Vec<S::Value>],
) -> Enabling {
    let precomputed: Vec<VacuitySetSearch<S::Value, S::Move>> = vacuity_sets(step, moves)
        .into_iter()
        .map(|set| search_vacuity_set(step, budget, moves, compared, set))
        .collect();
    finish_vacuity_sets(step, budget, moves, compared, precomputed)
}

/// What one search may spend, with this much of the app's budget left.
fn limits_of(budget: &Budget, left: u64) -> SearchLimits {
    let (max_states, states_budget) = if left < budget.states_per_rule.0 {
        (temper_ir::limits::Count(left), BudgetKind::StatesPerApp)
    } else {
        (budget.states_per_rule, BudgetKind::StatesPerRule)
    };
    SearchLimits {
        max_depth: budget.max_depth,
        max_states,
        states_budget,
        bytes_per_state: budget.bytes_per_state,
    }
}

/// The instance with no value of an input only actions past the budget take, and those actions, each with how many
/// assignments its inputs have, or none past what 64 bits count.
fn past_the_budget<S: ExploreStep>(
    step: &S,
    facts: &AppFacts<S::Value>,
    instance: &Instance<S::Value>,
    limits: &SearchLimits,
) -> (Instance<S::Value>, BTreeMap<usize, Option<u64>>) {
    let mut skipped: BTreeMap<usize, Option<u64>> = BTreeMap::new();
    for action in 0..facts.actions.len() {
        if step.action_runs_in(action, instance) {
            let product = action_assignments(facts, instance, action);
            if !product.is_some_and(|total| total <= limits.max_states.0) {
                skipped.insert(action, product);
            }
        }
    }
    let mut trimmed = instance.clone();
    if !skipped.is_empty() {
        let mut skipped_inputs: BTreeSet<usize> = BTreeSet::new();
        let mut kept_inputs: BTreeSet<usize> = BTreeSet::new();
        for &(action, input) in &facts.action_inputs {
            if skipped.contains_key(&action) {
                skipped_inputs.insert(input);
            } else {
                kept_inputs.insert(input);
            }
        }
        for input_values in &mut trimmed.inputs {
            if skipped_inputs.contains(&input_values.input) && !kept_inputs.contains(&input_values.input) {
                input_values.values.clear();
            }
        }
    }
    (trimmed, skipped)
}

/// Pass 2, for one set pass 1 did not finish: searches whose inputs are narrowed, which can only show an action enabled,
/// so a narrowed search that finishes proves no action dead and never refuses one. Round 1 narrows every input of the
/// set's actions ([`narrowed_values`]); round 2 gives each action round 1 did not show its inputs whole again, and keeps
/// the rest narrowed. A round that would search an instance already searched is not run. Each action a round sees enabled
/// leaves `not_shown` and `skipped`. The rounds spend what pass 1 left of the app's states, each held to the states a rule
/// may, as pass 1's searches are: no budget of their own.
fn shown_in_rounds<S: ExploreStep>(
    step: &S,
    budget: &Budget,
    left: &mut u64,
    moves: &[usize],
    (set, name, instance): (&[usize], &str, &Instance<S::Value>),
    compared: &[Vec<S::Value>],
    enabling: &mut Enabling,
) {
    let facts = step.facts();
    let in_set = |at: usize| moves.get(at).is_some_and(|record_type| set.contains(record_type));
    let mut wanted: BTreeSet<usize> = enabling
        .not_shown
        .iter()
        .map(|one| one.at)
        .filter(|at| in_set(*at))
        .collect();
    let mut tried = alloc::vec![instance.clone()];
    for round in 1..=2u8 {
        if wanted.is_empty() || *left == 0 {
            break;
        }
        let mut narrowed = instance.clone();
        for &(action, input) in &facts.action_inputs {
            if !in_set(action) || (round > 1 && wanted.contains(&action)) {
                continue;
            }
            let (Some(values), Some(of)) = (
                narrowed.inputs.iter_mut().find(|one| one.input == input),
                facts.inputs.get(input),
            ) else {
                continue;
            };
            values.values = narrowed_values(&of.kind, &values.values, compared.get(input));
        }
        if tried.contains(&narrowed) {
            continue;
        }
        let limits = limits_of(budget, *left);
        let fitted = fitted_to_the_budget(step, &facts, &narrowed, compared, limits.max_states.0);
        let (trimmed, skipped) = past_the_budget(step, &facts, &fitted, &limits);
        let mut report = search(step, &trimmed, None, Shortcut::Renaming, &limits).report;
        report.rule = Some(format!("{name}, narrowed round {round}"));
        *left = left.saturating_sub(report.spent());
        let printed = format!("{report}");
        let lines: Vec<&str> = printed.lines().map(str::trim).collect();
        enabling.searched.push(lines.join("; "));
        wanted.retain(|at| {
            skipped.contains_key(at)
                || facts
                    .actions
                    .get(*at)
                    .is_none_or(|action| report.never_enabled.contains(action))
        });
        tried.push(narrowed);
    }
    let shown = |at: usize| in_set(at) && !wanted.contains(&at);
    enabling.not_shown.retain(|one| !shown(one.at));
    enabling.skipped.retain(|one| !shown(one.at));
}

/// What one state's moves may take of a fitted search's states: a 64th, so its breadth-first search goes past its first
/// level, where one wide action's moves at the first state would take them all.
const FITTED_SHARE: u64 = 64;

/// The instance with its inputs narrowed until the actions that run in it, all together, have at most a 64th of the
/// `states` a search on it may try in assignments: first each action past that to the values its own guards compare its
/// inputs with ([`narrowed_values`]), then, the action of the most assignments first, its input of the most values
/// halved, those its guards compare kept first. Each input keeps one value at least, so no action is left out, as
/// [`past_the_budget`] leaves out an action past the budget, and what only that action makes is then reached. A search
/// on it covers less than its bounds, so it may only show an action enabled or find a run, each through the step; it
/// says no action dead and no rule held.
pub fn fitted_to_the_budget<S: ExploreStep>(
    step: &S,
    facts: &AppFacts<S::Value>,
    instance: &Instance<S::Value>,
    compared: &[Vec<S::Value>],
    states: u64,
) -> Instance<S::Value> {
    let most = (states / FITTED_SHARE).max(1);
    let running: Vec<usize> = (0..facts.actions.len())
        .filter(|action| step.action_runs_in(*action, instance))
        .collect();
    let of = |fitted: &Instance<S::Value>, action: usize| action_assignments(facts, fitted, action).unwrap_or(u64::MAX);
    let all = |fitted: &Instance<S::Value>| {
        running
            .iter()
            .map(|action| of(fitted, *action))
            .fold(0, u64::saturating_add)
    };
    let mut fitted = instance.clone();
    if all(&fitted) > most {
        for &action in &running {
            if of(&fitted, action) <= most {
                continue;
            }
            for &(_, input) in facts.action_inputs.iter().filter(|(at, _)| *at == action) {
                let (Some(values), Some(input_of)) = (
                    fitted.inputs.iter_mut().find(|one| one.input == input),
                    facts.inputs.get(input),
                ) else {
                    continue;
                };
                let narrowed = narrowed_values(&input_of.kind, &values.values, compared.get(input));
                if !narrowed.is_empty() {
                    values.values = narrowed;
                }
            }
        }
    }
    // An id's values are its record's slots, the fresh one last for a first move, and stay as they were narrowed, so a
    // move that makes a record is still offered its fresh slot.
    let halved = |input: usize| {
        facts
            .inputs
            .get(input)
            .is_some_and(|one| !matches!(one.kind, InputKind::Id { .. }))
    };
    while all(&fitted) > most {
        let widest = |fitted: &Instance<S::Value>, action: usize| {
            let inputs = facts.action_inputs.iter().filter(|(at, _)| *at == action);
            inputs
                .map(|(_, input)| *input)
                .filter(|input| halved(*input) && fitted.how_many_values_of(*input) > 1)
                .max_by_key(|input| fitted.how_many_values_of(*input))
        };
        let largest = running
            .iter()
            .copied()
            .filter(|action| widest(&fitted, *action).is_some())
            .max_by_key(|action| of(&fitted, *action));
        let Some(input) = largest.and_then(|action| widest(&fitted, action)) else {
            break;
        };
        let Some(values) = fitted.inputs.iter_mut().find(|one| one.input == input) else {
            break;
        };
        let kept = values.values.len().div_ceil(2);
        let of_guards = compared.get(values.input);
        let (mut first, rest): (Vec<S::Value>, Vec<S::Value>) = values
            .values
            .iter()
            .cloned()
            .partition(|value| of_guards.is_some_and(|compared| compared.contains(value)));
        first.extend(rest);
        first.truncate(kept);
        values.values = first;
    }
    fitted
}

/// One safety rule's search on its instance fitted to the budget ([`fitted_to_the_budget`]), under what is left of the
/// app's budget: where an action past the budget stops its first search before a state, every action is tried on fewer
/// values. A run it finds breaks the rule through the step; finding none says nothing of the rule, since it covers less
/// than its bounds. A liveness rule has none.
pub fn fitted_rule_search<S: ExploreStep>(
    step: &S,
    rule: usize,
    compared: &[Vec<S::Value>],
    budget: &Budget,
    left: u64,
) -> Option<Report<S::Move>> {
    let facts = step.facts();
    let of_rule = facts.rules.get(rule)?;
    if !matches!(of_rule.kind, RuleKind::Safety) {
        return None;
    }
    let instance = instance_for(&facts, of_rule);
    let limits = limits_of(budget, left);
    let fitted = fitted_to_the_budget(step, &facts, &instance, compared, limits.max_states.0);
    Some(search(step, &fitted, Some(rule), Shortcut::Renaming, &limits).report)
}

/// What a narrowed round tries of one input: of an id, the first slot, and for a first move the fresh one too, which an
/// id's values hold last; of anything else, the values its own action's guards compare it with, or where they compare
/// it with none of its values, its first.
fn narrowed_values<V: InputValue>(kind: &InputKind<V>, values: &[V], compared: Option<&Vec<V>>) -> Vec<V> {
    let first = values.first().cloned().into_iter();
    match kind {
        InputKind::Id { first_move, .. } => {
            let mut kept: Vec<V> = first.collect();
            if *first_move {
                kept.extend(values.last().cloned());
            }
            kept.dedup();
            kept
        }
        InputKind::Unbounded { .. } | InputKind::Wide { .. } => {
            let kept: Vec<V> = values
                .iter()
                .filter(|value| compared.is_some_and(|compared| compared.contains(value)))
                .cloned()
                .collect();
            if kept.is_empty() { first.collect() } else { kept }
        }
    }
}

pub use temper_ir::seed_answer::{
    FAULTS_NOT_RUN, FAULTS_TO_REACH, FAULTS_TO_REACH_CALLING_OUT, SeedAnswer, SeedRun, seed_set,
};
