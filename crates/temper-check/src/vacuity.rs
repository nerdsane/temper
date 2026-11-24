use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Sources;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::values::Name;
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};
use temper_step::interpret::reads_and_writes::{ActionParts, Reads, is_literal};

use crate::explorer::Budget;
use crate::explorer::bounds::instance_for;
use crate::explorer::report::{BudgetKind, Ending};
use crate::explorer::search::{SearchLimits, Shortcut, search};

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

    fn writes_a_field_of(&self, record: &Name) -> bool {
        self.fields.iter().any(|(written, _)| written == record)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleReads {
    pub fields: BTreeSet<(Name, Name)>,
    pub tables: BTreeSet<Name>,
    pub whole: BTreeSet<Name>,
    pub unsure: bool,
    pub bound_whole: bool,
}

impl RuleReads {
    pub fn of(rule: &Rule) -> Self {
        let this = match &rule.form {
            RuleForm::SingleRecord { record, .. }
            | RuleForm::Step { record, .. }
            | RuleForm::RecordLiveness { record, .. } => Some(record),
            RuleForm::CrossRecord { .. } | RuleForm::Liveness { .. } | RuleForm::Policy { .. } => None,
        };
        let mut held: Vec<&Expr> = match &rule.form {
            RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
                Vec::from([holds])
            }
            RuleForm::Liveness { when, leads_to } | RuleForm::RecordLiveness { when, leads_to, .. } => {
                Vec::from([when, leads_to])
            }
            RuleForm::Policy { .. } => Vec::new(),
        };
        held.extend(rule.helper_facts.iter().map(|fact| &fact.holds));
        let read = Reads::of(held);
        let mut reads = RuleReads {
            fields: read.fields,
            tables: read.tables,
            unsure: read.stamp,
            bound_whole: read.bound_whole,
            ..RuleReads::default()
        };
        if read.this_whole {
            match this {
                Some(record) => {
                    reads.whole.insert(record.clone());
                }
                None => reads.unsure = true,
            }
        }
        reads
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
    let mut fields: BTreeSet<(Name, Name)> = BTreeSet::new();
    let mut tables: BTreeSet<Name> = BTreeSet::new();
    let mut whole: BTreeSet<Name> = BTreeSet::new();
    let mut unsure = false;
    for (action, parts) in app.actions.iter().zip(&each_action) {
        let exprs = parts
            .guards
            .iter()
            .chain(parts.sets.iter().map(|(_, value)| value))
            .chain(&parts.picks)
            .chain(&parts.follow_ons)
            .copied();
        let reads = Reads::of(exprs);
        if reads.this_whole {
            whole.insert(action.record.clone());
        }
        fields.extend(reads.fields);
        tables.extend(reads.tables);
        unsure |= reads.bound_whole || reads.stamp;
    }
    for rule in &app.rules {
        let reads = RuleReads::of(rule);
        fields.extend(reads.fields);
        tables.extend(reads.tables);
        whole.extend(reads.whole);
        unsure |= reads.unsure || reads.bound_whole;
    }
    if unsure {
        return BTreeSet::new();
    }
    let read_later = |record: &Name, field: &Name| {
        fields.contains(&(record.clone(), field.clone())) || tables.contains(record) || whole.contains(record)
    };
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
            let copied_where_read = parts
                .sets
                .iter()
                .any(|((record, field), value)| Reads::of([*value]).inputs.contains(key) && read_later(record, field));
            if !copied_where_read {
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Enabling {
    pub never_enabled: Vec<NeverEnabled>,
    pub not_shown: Vec<NeverEnabled>,
    pub searched: Vec<String>,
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

fn action_assignments<V>(facts: &AppFacts<V>, instance: &Instance<V>, action: usize) -> Option<u64> {
    let mut product = Some(1_u64);
    for &(of, input) in &facts.action_inputs {
        if of == action {
            product = product.and_then(|total| {
                u64::try_from(instance.how_many_values_of(input))
                    .ok()
                    .and_then(|values| total.checked_mul(values))
            });
        }
    }
    product
}

struct WithoutActions<'s, S> {
    inner: &'s S,
    skip: &'s BTreeSet<usize>,
}

impl<S: ExploreStep> ExploreStep for WithoutActions<'_, S> {
    type State = S::State;
    type Move = S::Move;
    type Value = S::Value;

    fn facts(&self) -> AppFacts<Self::Value> {
        self.inner.facts()
    }

    fn start(&self, instance: &Instance<Self::Value>) -> Vec<Self::State> {
        self.inner.start(instance)
    }

    fn app_moves(&self, instance: &Instance<Self::Value>, state: &Self::State, moves: &mut Vec<Self::Move>) {
        let start = moves.len();
        self.inner.app_moves(instance, state, moves);
        let mut added = moves.split_off(start);
        added.retain(|one| !self.skip.contains(&self.inner.action_of(one)));
        moves.extend(added);
    }

    fn pending(&self, instance: &Instance<Self::Value>, state: &Self::State, rows: &mut Vec<PendingRow<Self::Move>>) {
        let start = rows.len();
        self.inner.pending(instance, state, rows);
        let mut added = rows.split_off(start);
        added.retain(|row| {
            !matches!(row.follow_on, FollowOn::Answer) || !self.skip.contains(&self.inner.action_of(&row.delivers))
        });
        rows.extend(added);
    }

    fn step(&self, state: &Self::State, one_move: &Self::Move, taken: &mut Taken) -> Option<Self::State> {
        self.inner.step(state, one_move, taken)
    }

    fn action_runs_in(&self, action: usize, instance: &Instance<Self::Value>) -> bool {
        !self.skip.contains(&action) && self.inner.action_runs_in(action, instance)
    }

    fn action_name(&self, action: usize) -> Option<Name> {
        self.inner.action_name(action)
    }

    fn action_of(&self, one_move: &Self::Move) -> usize {
        self.inner.action_of(one_move)
    }

    fn rule_at(&self, rule: usize, state: &Self::State) -> RuleAt {
        self.inner.rule_at(rule, state)
    }

    fn encode(&self, state: &Self::State, renaming: &Renaming, bytes: &mut Vec<u8>) {
        self.inner.encode(state, renaming, bytes);
    }

    fn decode(&self, bytes: &[u8]) -> Option<Self::State> {
        self.inner.decode(bytes)
    }

    fn rename_move(&self, one_move: &Self::Move, renaming: &Renaming) -> Self::Move {
        self.inner.rename_move(one_move, renaming)
    }
}

pub fn actions_never_enabled<S: ExploreStep>(step: &S, budget: &Budget, moves: &[usize]) -> Enabling {
    let facts = step.facts();
    let sets = sets_with_actions(facts.record_types.len(), &facts.messages, moves);
    let mut enabling = Enabling::default();
    let mut left = budget.states_per_app.0;
    for set in sets {
        let names: Vec<&str> = set
            .iter()
            .filter_map(|at| facts.record_types.get(*at))
            .map(String::as_str)
            .collect();
        let name = format!("the actions of {}", names.join(", "));
        let wanted = RuleFacts {
            name: name.clone(),
            kind: RuleKind::Safety,
            mentions: set.clone(),
            compares: Vec::new(),
            at_least: 0,
        };
        let instance = instance_for(&facts, &wanted);
        let (max_states, states_budget) = if left < budget.states_per_rule.0 {
            (temper_ir::limits::Count(left), BudgetKind::StatesPerApp)
        } else {
            (budget.states_per_rule, BudgetKind::StatesPerRule)
        };
        let limits = SearchLimits {
            max_depth: budget.max_depth,
            max_states,
            states_budget,
            bytes_per_state: budget.bytes_per_state,
        };
        let mut skipped: BTreeMap<usize, Option<u64>> = BTreeMap::new();
        for action in 0..facts.actions.len() {
            if step.action_runs_in(action, &instance) {
                let product = action_assignments(&facts, &instance, action);
                if !product.is_some_and(|total| total <= limits.max_states.0) {
                    skipped.insert(action, product);
                }
            }
        }
        let skip: BTreeSet<usize> = skipped.keys().copied().collect();
        let mut trimmed = instance.clone();
        if !skip.is_empty() {
            let mut skipped_inputs: BTreeSet<usize> = BTreeSet::new();
            let mut kept_inputs: BTreeSet<usize> = BTreeSet::new();
            for &(action, input) in &facts.action_inputs {
                if skip.contains(&action) {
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
        let filtered = WithoutActions {
            inner: step,
            skip: &skip,
        };
        let mut report = search(&filtered, &trimmed, None, Shortcut::Renaming, &limits).report;
        report.rule = Some(name.clone());
        left = left.saturating_sub(report.spent());
        let printed = format!("{report}");
        let lines: Vec<String> = printed.lines().map(|line| line.trim().to_string()).collect();
        enabling.searched.push(lines.join("; "));
        let finished = matches!(report.ending, Ending::Exhausted | Ending::HitDepthBound) && skipped.is_empty();
        for (at, (action, record_type)) in facts.actions.iter().zip(moves).enumerate() {
            if set.contains(record_type) && report.never_enabled.contains(action) {
                let search = if let Some(product) = skipped.get(&at) {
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
    enabling
}

pub use temper_ir::seed_answer::{
    FAULTS_NOT_RUN, FAULTS_TO_REACH, FAULTS_TO_REACH_CALLING_OUT, SeedAnswer, SeedRun, seed_set,
};
