//! The install gate's last step as admission runs it: the vacuity and seed checks (S-VERIFY-10).
//!
//! A rule no action can affect and an action no state within the explorer's bounds enables refuse a bundle, the
//! refusal printing that search's bounds; both read only the app and the explorer over the one step, as the rules'
//! step does (`temper_check::vacuity`). Then the seed program, `temper-seeds`, runs the bundle on the kernel's own
//! simulator, with every fault on, on each seed of the fixed set, as a tool the lock pins by admission's own source
//! tree: a seed that fails, an answer that is not whole, and a program that crashes or can't run each refuse it. A bundle
//! with modules runs them there as a node would: what admission compiled of each, read back from beside the verdict and
//! checked against the hash the verdict names, goes to the seed program in its input, the one way anything reaches it.
//!
//! What it does not do yet, in `docs/NOT-WIRED.md`: take a witness an author or a solver gives for an action the
//! search did not find enabled; ask a solver whether any state of a rule's types could break it; and shrink a failing
//! seed past the transition it failed at.

use temper_check::explorer::Budget;
use temper_check::gate::bundle_hash;
use temper_check::vacuity::{
    FAULTS_NOT_RUN, SeedAnswer, actions_never_enabled, inputs_nothing_reads, rules_nothing_affects,
};
use temper_io::{read_text, run_with_input};
use temper_ir::errors::SeedStepError;
use temper_ir::hash::{Hash, bytes_of_hex, sha256};
use temper_ir::kinds::App;
use temper_ir::seed_answer::{SeedInput, SeedModule};
use temper_ir::values::Name;
use temper_step::interpret::reads_and_writes::calls_out;

use crate::explore_app::{AppOnTheStep, action_label};

/// Where the seed program is: the path the lock compared, in the field its row names; and where admission wrote what it
/// compiled of each module, beside the verdict that names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedTools {
    pub seeds: String,
    pub artefacts: String,
}

/// What the vacuity checks found: the lines the verdict's basis gets, or why the bundle is refused.
pub fn vacuity_of(app: &App) -> Result<Vec<String>, SeedStepError> {
    if let Some(vacuous) = rules_nothing_affects(app).into_iter().next() {
        return Err(SeedStepError::Vacuous {
            rule: vacuous.rule,
            reads: vacuous.reads,
        });
    }
    let moves: Vec<usize> = app
        .actions
        .iter()
        .map(|action| {
            app.records
                .iter()
                .position(|record| record.name == action.record)
                .unwrap_or(usize::MAX)
        })
        .collect();
    let step = AppOnTheStep::trying_one_value_of(app.clone());
    // The inputs that search tries one value of, as it worked them out, for the basis to name.
    let one_value = inputs_nothing_reads(app);
    let enabling = actions_never_enabled(&step, &Budget::CALIBRATED, &moves);
    if let Some(never) = enabling.never_enabled.first() {
        let action = app.actions.get(never.at);
        // A move of a name another type declares too is named by its type as well, so the refusal names one (DST findings
        // 197).
        let shared = action.is_some_and(|action| app.shares_move_name(action));
        return Err(SeedStepError::NeverEnabled {
            action: action.map(|action| action.name.clone()),
            record: action.filter(|_| shared).map(|action| action.record.clone()),
            search: never.search.clone(),
        });
    }
    let action_of = |at: usize| {
        app.actions
            .get(at)
            .map_or(String::new(), |action| action_label(app, action))
    };
    let mut lines = if enabling.not_shown.is_empty() {
        vec![format!(
            "vacuity: each of {} rules reads what some move writes, and each of {} actions is enabled",
            app.rules.len(),
            app.actions.len()
        )]
    } else {
        vec![format!(
            "vacuity: each of {} rules reads what some move writes; of {} actions, {} were not shown enabled or dead",
            app.rules.len(),
            app.actions.len(),
            enabling.not_shown.len()
        )]
    };
    if !one_value.is_empty() {
        let named: Vec<String> = one_value
            .iter()
            .map(|(record, action, key)| {
                let named = app
                    .action(record, action)
                    .map_or_else(|| action.as_str().to_string(), |one| action_label(app, one));
                format!("{} of {named}", key.as_str())
            })
            .collect();
        lines.push(format!(
            "vacuity: one value tried of each input nothing reads but to copy it where nothing reads it: {}",
            named.join(", ")
        ));
    }
    for not_shown in &enabling.not_shown {
        lines.push(format!(
            "vacuity: vacuity not shown for {}: its search stopped at its budget: {}",
            action_of(not_shown.at),
            not_shown.search.first().map_or("", String::as_str)
        ));
    }
    lines.extend(enabling.searched.iter().map(|search| format!("vacuity: {search}")));
    Ok(lines)
}

/// What the seed program said of this bundle, whose module step wrote these module lines (`<name> <hash>` each): the
/// lines the verdict's basis gets, or why the bundle is refused. It is told nothing but the bundle and what admission
/// compiled of its modules, and a run that ends any way but passing or failing a seed is one that could not run.
pub fn seeds_of(app: &App, bundle: &[u8], tools: &SeedTools, modules: &[String]) -> Result<Vec<String>, SeedStepError> {
    let any_call = calls_out(app);
    let hash = bundle_hash(bundle);
    let Some(mut input) = SeedInput::of(&hash, app) else {
        return Err(SeedStepError::NoCanonicalBytes);
    };
    for line in modules {
        input.push_str(&SeedInput::module(&read_back(&tools.artefacts, line)?));
    }
    let finished = run_with_input(&tools.seeds, &[], &input).map_err(|failure| SeedStepError::CouldNotStart {
        doing: failure.doing,
        kind: failure.kind.to_string(),
    })?;
    if !matches!(finished.code, Some(0 | 1)) {
        let said = finished
            .output
            .lines()
            .chain(finished.errors.lines())
            .last()
            .unwrap_or_default();
        return Err(SeedStepError::EndedOtherwise {
            code: finished.code,
            said: said.to_string(),
        });
    }
    let first = finished.output.lines().next().unwrap_or_default();
    let answer = SeedAnswer::decoded(first)?;
    if let Some(why) = answer.refusal(&hash, any_call, !app.module_contracts.is_empty()) {
        return Err(why);
    }
    if finished.code != Some(0) {
        return Err(SeedStepError::FailedUnnamed);
    }
    let mut lines: Vec<String> = answer
        .lines()
        .into_iter()
        .map(|line| format!("seeds: {line}"))
        .collect();
    lines.extend(
        FAULTS_NOT_RUN
            .iter()
            .map(|fault| format!("seeds: a fault not run: {fault}")),
    );
    Ok(lines)
}

/// What admission compiled of the module this line names, from beside the verdict, if it is what the line names by hash.
/// Admission reads back only its own bytes, so the seeds run what a node that loads this verdict would.
fn read_back(artefacts: &str, line: &str) -> Result<SeedModule, SeedStepError> {
    let not_read = || SeedStepError::ModuleNotReadBack(line.to_string());
    let (module, hash) = line.split_once(' ').ok_or_else(not_read)?;
    let named = Hash::of_hex(hash).ok_or_else(not_read)?;
    let held = read_text(&format!("{artefacts}/{hash}.artefact")).map_err(|_| not_read())?;
    let bytes = bytes_of_hex(held.trim()).filter(|bytes| sha256(bytes) == named);
    let module = Name::parse(module).map_err(|_| not_read())?;
    Ok(SeedModule {
        module,
        named,
        bytes: bytes.ok_or_else(not_read)?,
    })
}
