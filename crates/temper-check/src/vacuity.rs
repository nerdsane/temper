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

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::values::Name;
use temper_step::explore::{ExploreStep, RuleFacts, RuleKind};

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
            let mut gives = BTreeSet::new();
            for effect in &action.effects {
                match effect {
                    Effect::Set {
                        on: Target::This,
                        field,
                        value,
                    } => {
                        written
                            .entry((action.record.clone(), field.clone()))
                            .or_default()
                            .push(value);
                        gives.insert(field.clone());
                    }
                    Effect::Set {
                        on: Target::Child { record, .. },
                        field,
                        value,
                    } => written.entry((record.clone(), field.clone())).or_default().push(value),
                    Effect::Spawn { record, fields, .. } => {
                        for (field, value) in fields.iter() {
                            written.entry((record.clone(), field.clone())).or_default().push(value);
                        }
                        creations
                            .entry(record.clone())
                            .or_default()
                            .push(fields.keys().cloned().collect());
                    }
                }
            }
            if creates {
                creations.entry(action.record.clone()).or_default().push(gives);
            }
        }
        let mut fields = BTreeSet::new();
        for ((record, field), values) in &written {
            let first = values.first().copied();
            let one_literal =
                matches!(first, Some(Expr::Literal(_))) && values.iter().all(|value| Some(*value) == first);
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
        let mut reads = RuleReads::default();
        let this = match &rule.form {
            RuleForm::SingleRecord { record, .. } | RuleForm::Step { record, .. } => Some(record),
            RuleForm::CrossRecord { .. } | RuleForm::Liveness { .. } | RuleForm::Policy { .. } => None,
        };
        let mut waiting: Vec<&Expr> = match &rule.form {
            RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
                Vec::from([holds])
            }
            RuleForm::Liveness { when, leads_to } => Vec::from([when, leads_to]),
            RuleForm::Policy { .. } => Vec::new(),
        };
        waiting.extend(rule.helper_facts.iter().map(|fact| &fact.holds));
        while let Some(expr) = waiting.pop() {
            match expr {
                Expr::Field { of, record, field } => {
                    reads.fields.insert((record.clone(), field.clone()));
                    // The record whose field this is, read through that field only.
                    if !matches!(of.as_ref(), Expr::This | Expr::Bound(_)) {
                        waiting.push(of.as_ref());
                    }
                }
                Expr::Table(record) | Expr::NextTable(record) => {
                    reads.tables.insert(record.clone());
                }
                Expr::Stamp { .. } => reads.unsure = true,
                Expr::This => match this {
                    Some(record) => {
                        reads.whole.insert(record.clone());
                    }
                    None => reads.unsure = true,
                },
                Expr::Bound(_) => reads.bound_whole = true,
                Expr::Literal(_)
                | Expr::Input(_)
                | Expr::Context(_)
                | Expr::CausedBy(_)
                | Expr::CallerIs(_)
                | Expr::AgentKindIs(_)
                | Expr::Unary(..)
                | Expr::Binary(..)
                | Expr::Many(..)
                | Expr::If { .. }
                | Expr::MakeRecord(_)
                | Expr::With { .. }
                | Expr::MakeMap(_)
                | Expr::Put { .. }
                | Expr::Variant { .. }
                | Expr::Match { .. }
                | Expr::Bind { .. }
                | Expr::Fold { .. }
                | Expr::Format { .. }
                | Expr::CronNext { .. }
                | Expr::Digest(_)
                | Expr::Calendar { .. } => waiting.extend(expr.parts()),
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
        return Some(format!("a move changes the field {} of a {}", field.as_str(), record.as_str()));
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
        let lines: Vec<String> = printed
            .lines()
            .filter(|line| !line.trim_start().starts_with("branches never taken"))
            .map(|line| line.trim().to_string())
            .collect();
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

/// The fixed seeds every bundle runs on, each on the kernel's own simulator with its faults on.
pub const SEED_SET: [u64; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// The faults the seed set must reach, as SPEC lists them, each by the simulator's kind: an actor's log holder crashing,
/// another node taking over, and messages between actors arriving late and twice. A seed set that reached none of one is
/// a run with that fault off, and says nothing of it, so the step fails.
pub const FAULTS_TO_REACH: [(&str, &str); 4] = [
    ("a log holder crashing", "CrashRestart"),
    ("another node taking over", "Takeover"),
    ("a message arriving late", "MessageDelayed"),
    ("a message arriving twice", "MessageDuplicated"),
];

/// The fault the seed set must also reach when the app makes an outside call, as the seed program counts it: a step of
/// such a call failing by the outside world's seed, so that the call fails, times out or comes back unknown.
pub const FAULTS_TO_REACH_CALLING_OUT: [(&str, &str); 1] =
    [("an outside call failing, timing out or coming back unknown", "OutsideStepFailed")];

/// The faults SPEC lists that no seed's run draws yet, which every verdict's basis names as not run, so it claims no
/// more than the seeds checked.
pub const FAULTS_NOT_RUN: [&str; 1] =
    ["nodes adopting a deploy at different moments: no seed's workload deploys a second version yet"];

/// How one seed ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedRun {
    pub seed: u64,
    pub trace: String,
    pub commits: u64,
    /// Where it failed and on what, if it did.
    pub failed: Option<(u64, String)>,
}

/// What the seed program answers of one bundle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeedAnswer {
    /// The bundle's hash, as the seed program read it.
    pub bundle: String,
    pub runs: Vec<SeedRun>,
    /// How many times each kind of fault landed over every run, by the simulator's name.
    pub landed: Vec<(String, u64)>,
}

/// A line with no line's end in it.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

impl SeedAnswer {
    /// The answer as the seed program prints it, one line each, the last saying it is whole.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::from([format!("seeds bundle {}", self.bundle)]);
        for run in &self.runs {
            let SeedRun {
                seed,
                trace,
                commits,
                failed,
            } = run;
            lines.push(match failed {
                None => format!("seed {seed} passed trace {trace} commits {commits}"),
                Some((transition, why)) => format!(
                    "seed {seed} failed trace {trace} commits {commits} transition {transition}: {}",
                    one_line(why)
                ),
            });
        }
        for (kind, times) in &self.landed {
            lines.push(format!("landed {kind} {times}"));
        }
        lines.push("seeds end".to_string());
        lines
    }

    /// What the seed program printed, read back. Anything else in it, or no last line, is no answer.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut answer = SeedAnswer::default();
        let mut ended = false;
        for line in text.lines() {
            if ended {
                return Err(format!("a line past its end: {line}"));
            }
            let words: Vec<&str> = line.split(' ').collect();
            let number = |word: &str| word.parse::<u64>().map_err(|_| format!("not a number: {line}"));
            match words.as_slice() {
                ["seeds", "bundle", hash] if answer.bundle.is_empty() => answer.bundle = (*hash).to_string(),
                ["seed", seed, "passed", "trace", trace, "commits", commits] => answer.runs.push(SeedRun {
                    seed: number(seed)?,
                    trace: (*trace).to_string(),
                    commits: number(commits)?,
                    failed: None,
                }),
                [
                    "seed",
                    seed,
                    "failed",
                    "trace",
                    trace,
                    "commits",
                    commits,
                    "transition",
                    at,
                    ..,
                ] => {
                    let at = at.strip_suffix(':').ok_or_else(|| format!("no reason: {line}"))?;
                    let head = format!("seed {seed} failed trace {trace} commits {commits} transition {at}: ");
                    let why = line
                        .strip_prefix(&head)
                        .ok_or_else(|| format!("not one failure: {line}"))?;
                    answer.runs.push(SeedRun {
                        seed: number(seed)?,
                        trace: (*trace).to_string(),
                        commits: number(commits)?,
                        failed: Some((number(at)?, why.to_string())),
                    });
                }
                ["landed", kind, times] => answer.landed.push(((*kind).to_string(), number(times)?)),
                ["seeds", "end"] => ended = true,
                _ => return Err(format!("not a line of an answer: {line}")),
            }
        }
        if !ended {
            return Err("it has no last line, so it was cut short".to_string());
        }
        Ok(answer)
    }

    /// Why this answer refuses the bundle with this hash, or `None` if it admits it: it must be of this bundle and of
    /// every seed of the set, in order, with each passing, and its runs must have reached each kind of fault listed, and
    /// for an app that makes an outside call, an outside call failing too.
    pub fn refusal(&self, bundle: &str, calls_out: bool) -> Option<String> {
        if self.bundle != bundle {
            return Some(format!(
                "the seed program answered of bundle {}, not this one",
                self.bundle
            ));
        }
        let seeds: Vec<u64> = self.runs.iter().map(|run| run.seed).collect();
        if seeds != SEED_SET {
            return Some(format!(
                "the seed program ran seeds {seeds:?}, not the set {SEED_SET:?}"
            ));
        }
        if let Some(run) = self.runs.iter().find(|run| run.failed.is_some()) {
            let (transition, why) = run.failed.clone().unwrap_or_default();
            return Some(format!(
                "seed {} failed at transition {transition}, trace {}: {why}; replay it with temper-seeds --seed {}",
                run.seed, run.trace, run.seed
            ));
        }
        let calling_out = FAULTS_TO_REACH_CALLING_OUT.iter().filter(|_| calls_out);
        for (fault, kind) in FAULTS_TO_REACH.iter().chain(calling_out) {
            let reached = self
                .landed
                .iter()
                .any(|(name, times)| name.as_str() == *kind && *times > 0);
            if !reached {
                return Some(format!(
                    "the seed set's runs reached no {kind}, {fault}, so they say nothing of that fault"
                ));
            }
        }
        None
    }
}
