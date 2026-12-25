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
use temper_step::explore::{AppFacts, ExploreStep, Instance, RuleFacts, RuleKind};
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

/// A full-budget search of one connected set of record types, ready to be merged in set order by
/// [`finish_vacuity_sets`] (with exact sequential fallback if cumulative `states_per_app` ever drops below
/// `states_per_rule`).
pub struct VacuitySetSearch<V, M> {
    set: Vec<usize>,
    name: String,
    instance: Instance<V>,
    report: Report<M>,
    skipped: BTreeMap<usize, Option<u64>>,
}

/// The connected sets of record types whose actions vacuity searches, in deterministic order.
pub fn vacuity_sets<S: ExploreStep>(step: &S, moves: &[usize]) -> Vec<Vec<usize>> {
    let facts = step.facts();
    sets_with_actions(facts.record_types.len(), &facts.messages, moves)
}

/// Searches one connected set of record types under one rule's full budget (`states_per_rule`), without touching any
/// other set's state.
pub fn search_vacuity_set<S: ExploreStep>(
    step: &S,
    budget: &Budget,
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
    let (trimmed, skipped) = past_the_budget(step, &facts, &instance, &limits);
    let mut report = search(step, &trimmed, None, Shortcut::Renaming, &limits).report;
    report.rule = Some(name.clone());
    VacuitySetSearch {
        set,
        name,
        instance,
        report,
        skipped,
    }
}

/// Which actions no state enables, by a search of each set of record types messages connect, which alone may say one
/// is dead: merges the per-set searches in exact set order under `budget.states_per_app`, falling back to a sequential
/// search for any set whose remaining `left` drops below `budget.states_per_rule`, so the resulting [`Enabling`] is
/// byte-for-byte identical to sequential execution. An action of a set whose search did not finish is not shown, never
/// dead.
pub fn finish_vacuity_sets<S: ExploreStep>(
    step: &S,
    budget: &Budget,
    moves: &[usize],
    precomputed: Vec<VacuitySetSearch<S::Value, S::Move>>,
) -> Enabling {
    let facts = step.facts();
    let mut enabling = Enabling::default();
    let mut left = budget.states_per_app.0;
    for item in precomputed {
        let VacuitySetSearch {
            set,
            name,
            instance,
            report,
            skipped,
        } = item;
        let limits = limits_of(budget, left);
        let (report, skipped) = if left >= budget.states_per_rule.0 {
            (report, skipped)
        } else {
            let (trimmed, skipped) = past_the_budget(step, &facts, &instance, &limits);
            let mut report = search(step, &trimmed, None, Shortcut::Renaming, &limits).report;
            report.rule = Some(name.clone());
            (report, skipped)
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
    }
    enabling.left = left;
    enabling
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

pub use temper_ir::seed_answer::{
    FAULTS_NOT_RUN, FAULTS_TO_REACH, FAULTS_TO_REACH_CALLING_OUT, SeedAnswer, SeedRun, seed_set,
};
