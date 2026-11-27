//! A path admission reports, as a Quint test: each run `explore_rules` gives on an app, through the actions the generator
//! wrote for it, on the official simulator's TypeScript backend. The explorer's own step says what each move came to, and
//! Quint must agree: a move that applied it takes, and where the run says a rule breaks, Quint finds that rule false. A
//! move the receiver refused changed nothing, so the run goes on without it, and a test of its own holds that Quint won't
//! take it there. Quint's action holds no copy of a rule's check, so a move a rule's check stops at the end of a run it
//! takes. A rule read across one move, a liveness rule and a refused send have no one value Quint can read at the end, so
//! those runs are held to their moves alone, and the run says how many there were.
//!
//! Each test that reads a rule has a second one beside it, with the run's first move left out, which must not pass: these
//! runs are shortest, so what passes without that move would be a run the explorer never found, or a test that reads nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use temper_admission::explore_app::{AppMove, AppOnTheStep, AppState};
use temper_admission::rules::explore_rules;
use temper_check::explorer::Budget;
use temper_check::explorer::report::{Ending, Report};
use temper_check::obligation::on_terms::small_number;
use temper_ir::kinds::App;
use temper_ir::kinds::action::Sources;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::rule::RuleForm;
use temper_ir::schema::ServerValues;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::explore::{ExploreStep, Instance, Taken};

use crate::quint;

/// Who every move of a search runs as, and when: `explore_app`'s one principal and one commit time.
const WHO_SEARCHES: &str = "the_explorer";
const WHEN_IT_SEARCHES: i128 = 0;

/// Every path of the tree's apps, and what became of them.
#[derive(Debug, Default)]
pub struct PathTally {
    pub paths: u64,
    pub moves: u64,
    /// Of those paths, how many read their rule at the end.
    pub read_their_rule: u64,
    /// The rules whose runs read them.
    pub rules_read: BTreeSet<String>,
    /// What ran, by kind of move, and how many of them the receiver refused.
    pub requests: u64,
    pub fires: u64,
    pub deliveries: u64,
    pub answers: u64,
    pub refused: u64,
    pub broken: Vec<String>,
}

/// One run a search reported.
struct Run {
    said_of: String,
    moves: Vec<AppMove>,
    /// The rule to read at its end, if there is one value to read.
    breaks: Option<String>,
}

fn run_of(app: &App, report: &Report<AppMove>) -> Vec<Run> {
    let named = report.rule.clone().unwrap_or_else(|| "its sends".to_owned());
    let mut runs = Vec::new();
    match &report.ending {
        Ending::Broken(run) => {
            let reads_one_state = app.rules.iter().any(|rule| {
                rule.name.as_str() == named
                    && matches!(rule.form, RuleForm::SingleRecord { .. } | RuleForm::CrossRecord { .. })
            });
            runs.push(Run {
                said_of: named.clone(),
                moves: run.moves.clone(),
                breaks: reads_one_state.then(|| named.clone()),
            });
        }
        Ending::SendRefused(run) => runs.push(Run {
            said_of: format!("{named}, a send refused"),
            moves: run.moves.clone(),
            breaks: None,
        }),
        Ending::NeverAnswered(run) => runs.push(Run {
            said_of: format!("{named}, never answered"),
            moves: run.to_cycle.iter().chain(&run.cycle).cloned().collect(),
            breaks: None,
        }),
        Ending::Exhausted
        | Ending::HitDepthBound
        | Ending::RanOutOfBudget(_)
        | Ending::AssignmentsPastBudget { .. }
        | Ending::CheckerDefect(_) => {}
    }
    for refused in &report.refused_sends {
        runs.push(Run {
            said_of: format!("{named}, a send refused"),
            moves: refused.run.moves.clone(),
            breaks: None,
        });
    }
    runs
}

/// An id as Quint writes it: the inverse of how the step reads a child's path (`quint::opaque_id`).
fn id_parts(id: &str) -> Vec<String> {
    if let Some((length, rest)) = id.split_once(':') {
        if let Some(parent) = length.parse::<usize>().ok().and_then(|length| rest.get(..length)) {
            let mut parts = id_parts(parent);
            parts.push(rest[parent.len()..].to_owned());
            return parts;
        }
    }
    vec![id.to_owned()]
}

fn id_text(id: &OpaqueId) -> String {
    let parts: Vec<String> = id_parts(id.as_str()).iter().map(|part| format!("{part:?}")).collect();
    format!("IdOf([{}])", parts.join(", "))
}

/// A value as Quint writes it, or nothing where Quint has no literal for it. A sum's variant is the record module's,
/// except the two the library declares.
fn value_text(value: &Value, module: &str) -> Option<String> {
    let each =
        |items: Vec<&Value>| -> Option<Vec<String>> { items.iter().map(|one| value_text(one, module)).collect() };
    Some(match value {
        Value::Bool(held) => held.to_string(),
        Value::Int(held) | Value::Milliseconds(held) | Value::Time(Time(held)) => small_number(held)?.to_string(),
        Value::Text(held) => format!("{:?}", held.as_str()),
        Value::Record(fields) => {
            let mut written = Vec::new();
            for (field, held) in fields {
                written.push(format!("{}: {}", field.as_str(), value_text(held, module)?));
            }
            format!("{{ {} }}", written.join(", "))
        }
        Value::List(items) => format!("[{}]", each(items.iter().collect())?.join(", ")),
        Value::Set(items) => format!("Set({})", each(items.iter().collect())?.join(", ")),
        Value::Map(pairs) => {
            let mut written = Vec::new();
            for (key, held) in pairs {
                written.push(format!("{} -> {}", value_text(key, module)?, value_text(held, module)?));
            }
            format!("Map({})", written.join(", "))
        }
        Value::Sum { variant, payload } => {
            let qualified = match variant.as_str() {
                "Some" | "None" => variant.as_str().to_owned(),
                other => format!("{module}::{other}"),
            };
            match payload {
                Some(held) => format!("{qualified}({})", value_text(held, module)?),
                None => qualified,
            }
        }
        Value::Id { id, .. } => id_text(id),
        Value::ForeignId { id, .. } => format!("ForeignIdOf({:?})", id.as_str()),
        Value::User(id) => format!("UserOf({:?})", id.as_str()),
        Value::Principal(_) => format!("Person(UserOf({WHO_SEARCHES:?}))"),
        Value::Blob(_) | Value::Bytes(_) => return None,
    })
}

fn cause_text(cause: Cause) -> &'static str {
    match cause {
        Cause::Request => "ByRequest",
        Cause::TimerFire => "ByTimer",
        Cause::IntentDelivery => "ByIntent",
        Cause::Message => "ByMessage",
        Cause::ModuleAnswer => "ByModuleAnswer",
        Cause::EffectAnswer => "ByEffectAnswer",
    }
}

/// What the app's own file gives each test: which module holds what, and what stands still when a move changes nothing.
struct Writing<'a> {
    app: &'a App,
    /// The module of each record type.
    modules: BTreeMap<Name, String>,
    /// The file's last module, which holds `init` and `now`.
    main: &'a str,
    stepper: AppOnTheStep,
    server: ServerValues,
}

/// One move, as far as a Quint action can say it.
struct Asked {
    set: Name,
    action: Name,
    record: OpaqueId,
    input: BTreeMap<Name, Value>,
    cause: Cause,
}

fn asked_of(app: &App, one: &AppMove) -> Option<Asked> {
    Some(match one {
        AppMove::Request { set, action, record, input } => Asked {
            set: set.clone(),
            action: action.clone(),
            record: record.clone(),
            input: BTreeMap::clone(input),
            cause: Cause::Request,
        },
        AppMove::Deliver { row, .. } => Asked {
            set: row.set.clone(),
            action: row.action.clone(),
            record: row.record.clone(),
            input: row.input.clone(),
            cause: row.cause,
        },
        AppMove::Fire { row, .. } => Asked {
            set: app.timer(&row.timer)?.record.clone(),
            action: app.timer(&row.timer)?.fires.clone(),
            record: row.record.clone(),
            input: row.input.clone(),
            cause: Cause::TimerFire,
        },
        AppMove::Answer { row, path, input } => Asked {
            set: row.set.clone(),
            action: path.clone()?,
            record: row.record.clone(),
            input: BTreeMap::clone(input),
            cause: row.cause,
        },
    })
}

impl Writing<'_> {
    /// The clock and each record type's way of standing still, leaving out what this action writes itself.
    fn keeps(&self, moved: &Name) -> String {
        let mut written = format!("{main}::now' = {main}::now", main = self.main);
        for record in &self.app.records {
            let takes_it = record.name == *moved || record.parent.as_ref() == Some(moved);
            if !takes_it {
                if let Some(module) = self.modules.get(&record.name) {
                    written.push_str(&format!(", {module}::{module}_keep"));
                }
            }
        }
        written
    }

    /// The action this move is in Quint, from this state.
    fn call(&self, state: &AppState, asked: &Asked) -> Result<(String, Name), String> {
        let declared = self
            .app
            .action(&asked.set, &asked.action)
            .ok_or_else(|| format!("{} is no action", asked.action.as_str()))?;
        let module = self
            .modules
            .get(&declared.record)
            .ok_or_else(|| format!("{} has no module", declared.record.as_str()))?;
        let request: Vec<(String, Value)> = asked
            .input
            .iter()
            .map(|(key, value)| (key.as_str().to_owned(), value.clone()))
            .collect();
        let checked = declared
            .input
            .check_request(&request, &self.server)
            .map_err(|why| format!("{}: its input does not fit: {why:?}", asked.action.as_str()))?;
        let input = if declared.input.keys.is_empty() {
            "Nothing".to_owned()
        } else {
            let mut fields = Vec::new();
            for key in checked.keys() {
                let value = checked.get(key).ok_or("a checked input lost a key")?;
                let text = value_text(value, module)
                    .ok_or_else(|| format!("{}: Quint has no literal for {value:?}", asked.action.as_str()))?;
                fields.push(format!("{}: {text}", key.as_str()));
            }
            format!("{{ {} }}", fields.join(", "))
        };
        let on_an_absent_id =
            matches!(declared.sources, Sources::Opening(_)) && state.record(&declared.record, &asked.record).is_none();
        let suffix = if on_an_absent_id { "_first" } else { "" };
        let context = format!(
            "{{ now: {WHEN_IT_SEARCHES}, principal: Person(UserOf({WHO_SEARCHES:?})), cause: {} }}",
            cause_text(asked.cause)
        );
        Ok((
            format!(
                "{module}::do_{}{suffix}({}, {input}, {context})",
                asked.action.as_str(),
                id_text(&asked.record)
            ),
            declared.record.clone(),
        ))
    }

    /// The Quint steps of a run, and each move refused on the way, with how many steps came before it, as the explorer's
    /// own step says its moves came out.
    fn steps(&self, run: &Run, tally: &mut PathTally) -> Result<(Vec<String>, Vec<(usize, String)>), String> {
        let facts = self.stepper.facts();
        let nothing = Instance {
            records: Vec::new(),
            inputs: Vec::new(),
        };
        let mut state = self
            .stepper
            .start(&nothing)
            .pop()
            .ok_or("the explorer's step starts nowhere")?;
        let mut steps = Vec::new();
        let mut refusals = Vec::new();
        for (place, one) in run.moves.iter().enumerate() {
            let mut taken = Taken::none_of(facts.branches.len());
            let next = self
                .stepper
                .step(&state, one, &mut taken)
                .ok_or_else(|| format!("{}: move {place} of the run does not replay", run.said_of))?;
            tally.moves = tally.moves.saturating_add(1);
            let kind = match one {
                AppMove::Request { .. } => &mut tally.requests,
                AppMove::Deliver { .. } => &mut tally.deliveries,
                AppMove::Fire { .. } => &mut tally.fires,
                AppMove::Answer { .. } => &mut tally.answers,
            };
            *kind = kind.saturating_add(1);
            // An answer that ends a call with nothing more to do is no move of the app's.
            if let Some(asked) = asked_of(self.app, one) {
                let branch = self
                    .app
                    .actions
                    .iter()
                    .position(|action| action.name == asked.action)
                    .ok_or_else(|| format!("{} is no action", asked.action.as_str()))?
                    .saturating_mul(2);
                let refused = taken.take_refused_action();
                let applied = taken.was_taken(branch);
                let is_last = place.saturating_add(1) == run.moves.len();
                if refused {
                    tally.refused = tally.refused.saturating_add(1);
                    let (call, record) = self.call(&state, &asked)?;
                    refusals.push((steps.len(), format!("all {{ {call}.fail(), {} }}", self.keeps(&record))));
                } else if applied || is_last {
                    // Past a rule's check at its end, Quint takes the move and finds the rule false.
                    let (call, record) = self.call(&state, &asked)?;
                    steps.push(format!("all {{ {call}, {} }}", self.keeps(&record)));
                }
                // Stopped by another rule's check before its end, it changed no record, and Quint has no such check.
            }
            state = next;
        }
        Ok((steps, refusals))
    }
}

/// `module <name> {` holding `val <rule>: bool`.
fn module_of_rule(spec: &str, rule: &str) -> Option<String> {
    let wanted = format!("val {rule}: bool");
    let mut module = None;
    for line in spec.lines() {
        if let Some(rest) = line.strip_prefix("module ") {
            module = rest.split_whitespace().next();
        }
        if line.contains(&wanted) {
            return module.map(str::to_owned);
        }
    }
    None
}

fn chain(main: &str, steps: &[String], ending: &str) -> String {
    let mut text = format!("{main}::init");
    for step in steps {
        text.push_str("\n    .then(");
        text.push_str(step);
        text.push(')');
    }
    text.push_str(ending);
    text
}

/// Every path a search reports on this app, each as a Quint test that must pass, in a file of its own under `dir`, beside
/// `temper.qnt`. `main` is the file's last module.
pub fn reported_paths_as_tests(
    dir: &Path,
    file: &str,
    main: &str,
    spec: &str,
    app: &App,
    tally: &mut PathTally,
) -> Result<(), String> {
    let reports = explore_rules(app, &Budget::CALIBRATED);
    let runs: Vec<Run> = reports
        .rules
        .iter()
        .chain(&reports.sends)
        .flat_map(|report| run_of(app, report))
        .collect();
    if runs.is_empty() {
        return Ok(());
    }
    let modules: BTreeMap<Name, String> = quint::tables_of(spec)
        .into_iter()
        .filter_map(|(record, rows)| rows.strip_suffix("_rows").map(|module| (record, module.to_owned())))
        .collect();
    let writing = Writing {
        app,
        modules,
        main,
        stepper: AppOnTheStep::new(app.clone()),
        server: ServerValues {
            principal: Principal::verified(CallerKind::Person, OpaqueId::new(WHO_SEARCHES.to_owned()), None),
            commit_time: Time(Int::from_i128(WHEN_IT_SEARCHES)),
            stored_bytes: None,
        },
    };
    let mut module = String::from("\nmodule path_runs {\n  import temper.* from \"./temper\"\n");
    let mut imported = BTreeSet::new();
    for held in writing.modules.values().map(String::as_str).chain([main]) {
        if imported.insert(held) {
            module.push_str(&format!("  import {held} as {held}\n"));
        }
    }
    let mut must_pass = Vec::new();
    let mut must_not_pass = Vec::new();
    for (place, run) in runs.iter().enumerate() {
        let (steps, refusals) = writing.steps(run, tally)?;
        let ending = match &run.breaks {
            Some(rule) => {
                let held = module_of_rule(spec, rule).ok_or_else(|| format!("{file}: no value holds {rule}"))?;
                format!("\n    .expect(not({held}::{rule}))")
            }
            None => String::new(),
        };
        let name = format!("path_{place}");
        module.push_str(&format!("  run {name} = {}\n", chain(main, &steps, &ending)));
        must_pass.push((name, run));
        for (refusal, (before, step)) in refusals.iter().enumerate() {
            let name = format!("path_{place}_refuses_{refusal}");
            let ending = format!("\n    .then({step})");
            module.push_str(&format!("  run {name} = {}\n", chain(main, &steps[..*before], &ending)));
            must_pass.push((name, run));
        }
        if let Some(rule) = &run.breaks {
            tally.read_their_rule = tally.read_their_rule.saturating_add(1);
            tally.rules_read.insert(rule.clone());
            let name = format!("wrong_{place}");
            let rest = steps.get(1..).unwrap_or_default();
            module.push_str(&format!("  run {name} = {}\n", chain(main, rest, &ending)));
            must_not_pass.push((name, run));
        }
        tally.paths = tally.paths.saturating_add(1);
    }
    module.push_str("}\n");
    let tests_file = format!("paths_of_{file}");
    fs::write(dir.join(&tests_file), format!("{spec}{module}")).map_err(|e| e.to_string())?;
    let said = quint::tests(dir, &tests_file, "path_runs", "^(path|wrong)_")?;
    for (name, run) in &must_pass {
        if !said.passed.contains(name) {
            tally.broken.push(format!(
                "{file}: the path admission reports for {} does not run as a Quint test: {:?}",
                run.said_of, run.moves
            ));
        }
    }
    for (name, run) in &must_not_pass {
        if said.passed.contains(name) {
            tally.broken.push(format!(
                "{file}: the path for {} still passes with its first move left out, so its test reads nothing",
                run.said_of
            ));
        }
    }
    Ok(())
}
