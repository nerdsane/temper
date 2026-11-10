//! The install gate's last step as admission runs it: the vacuity and seed checks (S-VERIFY-10).
//!
//! A rule no action can affect and an action no state within the explorer's bounds enables refuse a bundle, the
//! refusal printing that search's bounds; both read only the app and the explorer over the one step, as the rules'
//! step does (`temper_check::vacuity`). Then the seed program, `temper-seeds`, runs the bundle on the kernel's own
//! simulator, with every fault on, on each seed of the fixed set, as a tool the lock pins by admission's own source
//! tree: a seed that fails, an answer that is not whole, and a program that crashes or can't run each refuse it.
//!
//! What it does not do yet, in `docs/NOT-WIRED.md`: take a witness an author or a solver gives for an action the
//! search did not find enabled; ask a solver whether any state of a rule's types could break it; shrink a failing seed
//! past the transition it failed at; and run a bundle's modules, whose runs need module answers on the simulator.

use temper_check::explorer::Budget;
use temper_check::gate::bundle_hash;
use temper_check::vacuity::{
    FAULTS_NOT_RUN, SeedAnswer, actions_never_enabled, inputs_nothing_reads, rules_nothing_affects,
};
use temper_io::run_with_input;
use temper_ir::kinds::App;
use temper_ir::kinds::action::FollowOn;
use temper_ir::seed_answer::SeedInput;

use crate::explore_app::AppOnTheStep;

/// Where the seed program is: the path the lock compared, in the field its row names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedTools {
    pub seeds: String,
}

/// What the vacuity checks found: the lines the verdict's basis gets, or why the bundle is refused.
pub fn vacuity_of(app: &App) -> Result<Vec<String>, String> {
    if let Some(vacuous) = rules_nothing_affects(app).first() {
        return Err(format!(
            "rule {} is vacuous: no action can affect it, since it reads only {}, which no action changes",
            vacuous.rule, vacuous.reads
        ));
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
    let one_value = inputs_nothing_reads(app);
    let step = AppOnTheStep::trying_one_value_of(app.clone(), &one_value);
    let enabling = actions_never_enabled(&step, &Budget::CALIBRATED, &moves);
    if let Some(never) = enabling.never_enabled.first() {
        let action = app.actions.get(never.at).map_or("", |action| action.name.as_str());
        return Err(format!(
            "action {action} has no enabling state within the explorer's bounds, and no witness was given: {}",
            never.search.join("; ")
        ));
    }
    let action_of = |at: usize| app.actions.get(at).map_or("", |action| action.name.as_str());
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
            .map(|(action, key)| format!("{} of {}", key.as_str(), action.as_str()))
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

/// What the seed program said of this bundle: the lines the verdict's basis gets, or why the bundle is refused. It is
/// told nothing but the bundle, and a run that ends any way but passing or failing a seed is one that could not run.
pub fn seeds_of(app: &App, bundle: &[u8], tools: &SeedTools) -> Result<Vec<String>, String> {
    let calls_out = |follow_on: &FollowOn| matches!(follow_on, FollowOn::OutsideCall { .. });
    let any_call = app.actions.iter().any(|action| action.follow_ons.iter().any(calls_out));
    let hash = bundle_hash(bundle);
    let Some(input) = SeedInput::of(&hash, app) else {
        return Err("the app has no canonical bytes, so no seed could run it".to_string());
    };
    let finished = run_with_input(&tools.seeds, &[], &input)
        .map_err(|failure| format!("the seed program could not run: {} ({})", failure.doing, failure.kind))?;
    if !matches!(finished.code, Some(0 | 1)) {
        let said = finished
            .output
            .lines()
            .chain(finished.errors.lines())
            .last()
            .unwrap_or_default();
        return Err(format!(
            "the seed program could not run: it ended with {:?}: {said}",
            finished.code
        ));
    }
    let first = finished.output.lines().next().unwrap_or_default();
    let answer = SeedAnswer::decoded(first).map_err(|why| format!("the seed program gave no answer: {why}"))?;
    if let Some(why) = answer.refusal(&hash, any_call) {
        return Err(why);
    }
    if finished.code != Some(0) {
        return Err("the seed program said a seed failed, and its answer names none".to_string());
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
