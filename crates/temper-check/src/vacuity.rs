//! The install gate's last step: the vacuity and seed checks (S-VERIFY-10).
//!
//! What it takes no tool to say is here: a rule no action can affect, since it reads only fields no action writes, and
//! the seed set with what the seed program answers. What needs the explorer's search over the one step is
//! [`actions_never_enabled`], which the admission crate runs over the app as the explorer drives it, and what needs the
//! simulator is the seed program's, which admission runs as it runs its solvers and reads back here.
//!
//! A rule's reads are what its text names: each field of a record type, each table, and a record read whole, where it
//! is handed on as a value rather than through one of its fields. A move's writes are its effects: each field it sets
//! on its own record or a child, each child it spawns with the fields it gives, and the records its action creates. A
//! field every write of which is one literal, given by every move that creates its record, is that literal in every
//! record, as a field no move writes is its first value, so neither is a field a move changes. A rule is called
//! vacuous only when nothing it reads can change, so this errs towards admitting: a rule that reads a record's created
//! or updated time, or any bound value whole while it reads a table, is taken as one a move affects.
//! A rule about the policy reads no record and is its own check's (S-VERIFY-03), so it is not asked.
//!
//! Where each expression of a move or a rule sits, and what it names, is read from the IR's kinds by the one step
//! (`temper_step::interpret::reads_and_writes`, C-01). What that makes of a rule or an input is judged here.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Sources;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::values::Name;
use temper_step::explore::{ExploreStep, RuleFacts, RuleKind};
use temper_step::interpret::reads_and_writes::{ActionParts, Reads, is_literal};

use crate::explorer::Budget;
use crate::explorer::bounds::instance_for;
use crate::explorer::report::{BudgetKind, Ending};
use crate::explorer::search::{SearchLimits, Shortcut, search};

// ---- rules no action can affect ----

/// What the moves of an app can change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writes {
    /// Each field some move can change, by record type and name: one written with what is not one literal, with two
    /// literals, or set by one move that creates its record and left by another. A field every move that writes it
    /// sets to one literal, each creating move among them, is that literal in every record of its type, as is a
    /// field no move writes, so neither is here.
    pub fields: BTreeSet<(Name, Name)>,
    /// Each record type some move creates: an action's own on an absent record, or a spawned child.
    pub created: BTreeSet<Name>,
}

impl Writes {
    /// Every effect of every action of this app.
    pub fn of(app: &App) -> Self {
        let mut written: BTreeMap<(Name, Name), Vec<&Expr>> = BTreeMap::new();
        // Each move that creates a record of a type, by the fields it gives that record.
        let mut creations: BTreeMap<Name, Vec<BTreeSet<Name>>> = BTreeMap::new();
        for action in &app.actions {
            let creates = matches!(action.sources, Sources::Absent | Sources::Opening(_));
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

    /// Some field of this record type can change.
    fn writes_a_field_of(&self, record: &Name) -> bool {
        self.fields.iter().any(|(written, _)| written == record)
    }
}

/// What a rule's text reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleReads {
    pub fields: BTreeSet<(Name, Name)>,
    /// Each table read, before or after the move.
    pub tables: BTreeSet<Name>,
    /// Each record type a record of which is read whole.
    pub whole: BTreeSet<Name>,
    /// It reads what this can't tie to fields: a record's created or updated time, which every move on that record
    /// changes, or `This` in a rule about no one record.
    pub unsure: bool,
    /// It holds a bound value somewhere other than as the record whose field it reads.
    pub bound_whole: bool,
}

impl RuleReads {
    /// What this rule reads. A rule about one record reads it as `This`.
    pub fn of(rule: &Rule) -> Self {
        let this = match &rule.form {
            RuleForm::SingleRecord { record, .. } | RuleForm::Step { record, .. } => Some(record),
            RuleForm::CrossRecord { .. } | RuleForm::Liveness { .. } | RuleForm::Policy { .. } => None,
        };
        let mut held: Vec<&Expr> = match &rule.form {
            RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
                Vec::from([holds])
            }
            RuleForm::Liveness { when, leads_to } => Vec::from([when, leads_to]),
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

/// Why a move can affect this rule, or `None` when none can: it reads only fields no action writes.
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

/// One rule no move can affect: it holds, or fails, whatever the actions do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NothingAffects {
    pub rule: String,
    /// What it reads, none of which a move writes.
    pub reads: String,
}

/// Each rule of this app no action can affect, in the app's order.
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

// ---- inputs nothing reads ----

/// Each input of each action, by the action's record type and name and the input's, that nothing reads but to copy it into a field no
/// guard, rule, effect or follow-on reads: whatever value it takes, no move is enabled or refused by it, so the vacuity
/// search tries one value of it (Sesh, decision 153 (2)). This errs towards reading: an input a guard, a follow-on or the
/// choice of a record names is read, as is one copied into a field anything reads, or into a record anything reads whole.
pub fn inputs_nothing_reads(app: &App) -> BTreeSet<(Name, Name, Name)> {
    let each_action: Vec<ActionParts<'_>> = app.actions.iter().map(ActionParts::of).collect();
    // What every guard, effect, follow-on and rule of the app reads, which a field copied from an input may reach.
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
    // A bound value held whole, or a time stamp read, could be any record: then every input counts as read.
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

// ---- actions no state enables ----

/// An action no state the explorer expanded enables, with the search that says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeverEnabled {
    /// Which action, by its place among the facts' actions, which are the app's in its order.
    pub at: usize,
    /// How that search ended and its printed bounds, each a line with no line's end in it.
    pub search: Vec<String>,
}

/// What the searches for enabling states came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Enabling {
    /// Each action a search that finished its bounds never found enabled: a dead action, which refuses the bundle.
    pub never_enabled: Vec<NeverEnabled>,
    /// Each action a search that stopped at its budget had not found enabled, before it had covered its bounds: its
    /// vacuity is not shown, and it refuses nothing (Sesh, decision 153).
    pub not_shown: Vec<NeverEnabled>,
    /// One line for each search: what it held, and how far it got.
    pub searched: Vec<String>,
}

/// The sets of record types messages connect, each holding a type some action moves, smallest type first. A move's
/// guard and effects read only its own actor, and a message's receiver is what it reaches, so each set is all a search
/// for the enabling states of its actions needs.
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

/// One search per set of record types messages connect that some action moves, each over every type of its set as
/// a rule naming them all would be, checking no rule, under what a rule may spend or what is left of the app's
/// budget, if less. `moves` names each action's record type, by index into the facts' types, in the facts' order. An
/// action of a set whose search went through every state of its bounds and never found it enabled is dead. One whose
/// search stopped at its budget first is not shown either way, which refuses nothing (Sesh, decision 153: on 127
/// ports a first move's optional inputs took the search's whole budget at depth 0 or 1, so no later action was
/// reached).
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
        let mut report = search(step, &instance, None, Shortcut::Renaming, &limits).report;
        report.rule = Some(name);
        left = left.saturating_sub(report.spent());
        let printed = format!("{report}");
        let lines: Vec<String> = printed.lines().map(|line| line.trim().to_string()).collect();
        enabling.searched.push(lines.join("; "));
        // Only a search that went through every state of its bounds shows an action it never enabled to be dead.
        let finished = matches!(report.ending, Ending::Exhausted | Ending::HitDepthBound);
        for (at, (action, record_type)) in facts.actions.iter().zip(moves).enumerate() {
            if set.contains(record_type) && report.never_enabled.contains(action) {
                let found = NeverEnabled {
                    at,
                    search: lines.clone(),
                };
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

// ---- the seed set ----

pub use temper_ir::seed_answer::{
    FAULTS_NOT_RUN, FAULTS_TO_REACH, FAULTS_TO_REACH_CALLING_OUT, SeedAnswer, SeedRun, seed_set,
};
