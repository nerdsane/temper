//! The install checks' last step as admission runs it: the vacuity checks (S-VERIFY-10).
//!
//! A rule no action can affect and an action no state within the explorer's bounds enables refuse a bundle, the
//! refusal printing that search's bounds; both read only the app and the explorer over the one step, as the rules'
//! step does (`temper_check::vacuity`).
//!
//! An action the search did not find enabled may then be shown enabled by a run a solver plans, replayed through the
//! step (`crate::witness`). What it does not do yet, in `docs/NOT-WIRED.md`: take a witness an author gives for such an
//! action; and ask a solver whether any state of a rule's types could break it.

use temper_check::explorer::Budget;

use temper_check::vacuity::{
    Enabling, VacuitySetSearch, finish_vacuity_sets, inputs_nothing_reads, rules_nothing_affects, search_vacuity_set,
    vacuity_sets,
};
use temper_io::at_once;
use temper_ir::errors::SeedStepError;
use temper_ir::kinds::App;
use temper_ir::limits::Z3_UNITS_PER_RULE;
use temper_ir::verdict_record::{SkippedAction, not_shown_line, skipped_line};

use crate::explore_app::{AppMove, AppOnTheStep, Pick, action_label};
use crate::solvers::Tools;
use crate::witness::{shown_enabled, shown_text};

/// Groups connected record-type sets by LPT weight (`set.len()`) into `ceil(total_weight / max_weight)` buckets so
/// vacuity scales to the parallelism bounded by its largest connected set without oversubscribing sibling lanes.
fn vacuity_buckets(sets: &[Vec<usize>]) -> Vec<Vec<usize>> {
    if sets.is_empty() {
        return Vec::new();
    }
    if sets.len() == 1 {
        return vec![vec![0]];
    }
    let mut order: Vec<usize> = (0..sets.len()).collect();
    order.sort_by(|&a, &b| {
        let len_a = sets.get(a).map_or(0, Vec::len);
        let len_b = sets.get(b).map_or(0, Vec::len);
        len_b.cmp(&len_a).then_with(|| a.cmp(&b))
    });
    let total_weight: usize = sets.iter().map(|s| s.len().max(1)).sum();
    let max_weight: usize = sets.iter().map(|s| s.len().max(1)).max().unwrap_or(1);
    let bucket_count = total_weight.div_ceil(max_weight).clamp(1, sets.len());
    let mut buckets: Vec<(usize, Vec<usize>)> = (0..bucket_count).map(|_| (0, Vec::new())).collect();
    for idx in order {
        let weight = sets.get(idx).map_or(1, |s| s.len().max(1));
        if let Some((load, members)) = buckets.iter_mut().min_by_key(|(load, _)| *load) {
            *load = load.saturating_add(weight);
            members.push(idx);
        }
    }
    buckets
        .into_iter()
        .map(|(_, members)| members)
        .filter(|members| !members.is_empty())
        .collect()
}

/// What the vacuity checks found with no solver to plan runs: the lines the verdict's basis gets, or why the bundle is
/// refused ([`vacuity_with`]).
pub fn vacuity_of(app: &App) -> Result<Vec<String>, SeedStepError> {
    vacuity_with(app, None)
}

/// What the vacuity checks found: the lines the verdict's basis gets, or why the bundle is refused.
/// Runs balanced buckets of connected record-type sets in parallel (each worker with its own `AppOnTheStep` so there
/// is no shared cache contention) and merges them in exact set order with sequential tail fallback if `states_per_app`
/// ever drops below `states_per_rule`. With solvers, an action that search did not show enabled may then be shown by a
/// run they plan ([`shown_by_witness`]).
pub fn vacuity_with(app: &App, solvers: Option<&Tools>) -> Result<Vec<String>, SeedStepError> {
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
    let sets = vacuity_sets(&step, &moves);
    let buckets = vacuity_buckets(&sets);
    let mut searching = temper_io::telemetry::begin("admission.vacuity_search");
    temper_io::telemetry::count(
        &mut searching,
        "temper.sets",
        u64::try_from(sets.len()).unwrap_or(u64::MAX),
    );
    let precomputed: Vec<VacuitySetSearch<Pick, AppMove>> = if buckets.len() <= 1 {
        sets.into_iter()
            .map(|set| search_vacuity_set(&step, &Budget::CALIBRATED, set))
            .collect()
    } else {
        let done: Vec<Vec<(usize, VacuitySetSearch<Pick, AppMove>)>> = at_once(&buckets, |bucket| {
            let local_step = AppOnTheStep::trying_one_value_of(app.clone());
            bucket
                .iter()
                .map(|&idx| {
                    let set = sets.get(idx).cloned().unwrap_or_default();
                    (idx, search_vacuity_set(&local_step, &Budget::CALIBRATED, set))
                })
                .collect()
        });
        let mut ordered: Vec<Option<VacuitySetSearch<Pick, AppMove>>> = (0..sets.len()).map(|_| None).collect();
        for batch in done {
            for (idx, found) in batch {
                if let Some(slot) = ordered.get_mut(idx) {
                    *slot = Some(found);
                }
            }
        }
        ordered.into_iter().flatten().collect()
    };
    drop(searching);
    let merging = temper_io::telemetry::begin("admission.vacuity_merge");
    let mut enabling = finish_vacuity_sets(&step, &Budget::CALIBRATED, &moves, precomputed);
    drop(merging);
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
    let planned = match solvers {
        Some(tools) if !enabling.not_shown.is_empty() => {
            let mut witness = temper_io::telemetry::begin("admission.vacuity_witness");
            temper_io::telemetry::count(
                &mut witness,
                "temper.actions",
                u64::try_from(enabling.not_shown.len()).unwrap_or(u64::MAX),
            );
            shown_by_witness(app, tools, &mut enabling)
        }
        Some(_) | None => Vec::new(),
    };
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
    // The same two lists for a caller to read by kind (`VerdictRecord::not_shown` and `skipped`): none when there is
    // nothing in them, so a verdict that showed every action keeps its text.
    lines.extend(
        enabling
            .not_shown
            .iter()
            .map(|not_shown| not_shown_line(&action_of(not_shown.at))),
    );
    lines.extend(enabling.skipped.iter().map(|skipped| {
        skipped_line(&SkippedAction {
            action: action_of(skipped.at),
            assignments: skipped.assignments,
        })
    }));
    lines.extend(enabling.searched.iter().map(|search| format!("vacuity: {search}")));
    lines.extend(planned);
    Ok(lines)
}

/// For the actions pass 1 did not show enabled (`enabling.not_shown`), each that a run the solver plans shows enabled
/// ([`shown_enabled`]): a run kept only where it replays through the whole app's step. Each action shown leaves
/// `not_shown` and `skipped`, and none is ever refused here. Each action's plan takes one rule's Z3 budget (B-04), and
/// the searches spend what pass 1 left of the app's states; the lines say what showed each (S-VERIFY-10).
fn shown_by_witness(app: &App, tools: &Tools, enabling: &mut Enabling) -> Vec<String> {
    let wanted: Vec<usize> = enabling.not_shown.iter().map(|one| one.at).collect();
    let mut left = enabling.left;
    let (shown, units) = shown_enabled(
        app,
        &wanted,
        (tools, Z3_UNITS_PER_RULE.value().0),
        (&Budget::CALIBRATED, &mut left),
    );
    enabling.left = left;
    if shown.is_empty() {
        return Vec::new();
    }
    enabling.not_shown.retain(|one| !shown.contains_key(&one.at));
    enabling.skipped.retain(|one| !shown.contains_key(&one.at));
    let each: Vec<String> = shown.iter().map(|(place, run)| shown_text(app, *place, run)).collect();
    vec![format!(
        "vacuity: shown enabled by runs a solver planned, each replayed through the step ({units} solver units): {}",
        each.join("; ")
    )]
}
