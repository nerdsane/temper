//! The install checks' last step as admission runs it: the vacuity and seed checks (S-VERIFY-10).
//!
//! A rule no action can affect and an action no state within the explorer's bounds enables refuse a bundle, the
//! refusal printing that search's bounds; both read only the app and the explorer over the one step, as the rules'
//! step does (`temper_check::vacuity`). Then the seed program, `temper-seeds`, runs the bundle on the kernel's own
//! simulator, with every fault on, on each seed of the fixed set, as a tool the lock pins by admission's own source
//! tree: a seed that fails, an answer that is not whole, and a program that crashes or can't run each refuse it. A bundle
//! with modules runs them there as a node would: what admission compiled of each, as the pinned compiler printed it and
//! checked against the hash the verdict names, goes to the seed program in its input, the one way anything reaches it.
//!
//! What it does not do yet, in `docs/NOT-WIRED.md`: take a witness an author or a solver gives for an action the
//! search did not find enabled; ask a solver whether any state of a rule's types could break it; and shrink a failing
//! seed past the transition it failed at.

use std::collections::{BTreeMap, BTreeSet};
use temper_check::explorer::Budget;
use temper_check::gate::bundle_hash;

use temper_check::vacuity::{
    Enabling, FAULTS_NOT_RUN, SeedAnswer, VacuitySetSearch, actions_never_enabled, finish_vacuity_sets,
    inputs_nothing_reads, rules_nothing_affects, search_vacuity_set, vacuity_sets,
};
use temper_io::{at_once, run_with_input};
use temper_ir::errors::SeedStepError;
use temper_ir::hash::Hash;
use temper_ir::kinds::App;
use temper_ir::limits::{Count, PROPOSED_INPUTS_PER_ACTION, SEEDS_AT_ADMISSION, SEEDS_PAST_THE_SET};
use temper_ir::schema::InputSource;
use temper_ir::seed_answer::{STEADY_SAID, SeedInput, SeedModule};
use temper_ir::values::{Name, Type, Value};
use temper_ir::verdict_record::{SkippedAction, not_shown_line, skipped_line};
use temper_step::explore::{ExploreStep, RuleFacts, RuleKind};
use temper_step::interpret::reads_and_writes::calls_out;

use crate::explore_app::{
    AppMove, AppOnTheStep, Pick, Pinned, Reached, action_label, compared_by_own_guards, one_value_of,
};
use crate::proposed::{guard_proposals, value_text};
use crate::solvers::Tools;

/// Where the seed program is: the path the lock compared, in the field its row names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedTools {
    pub seeds: String,
}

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

/// What the vacuity checks found with no solver to propose inputs: the lines the verdict's basis gets, or why the
/// bundle is refused ([`vacuity_with`]).
pub fn vacuity_of(app: &App) -> Result<Vec<String>, SeedStepError> {
    vacuity_with(app, None)
}

/// What the vacuity checks found: the lines the verdict's basis gets, or why the bundle is refused.
/// Runs balanced buckets of connected record-type sets in parallel (each worker with its own `AppOnTheStep` so there
/// is no shared cache contention) and merges them in exact set order with sequential tail fallback if `states_per_app`
/// ever drops below `states_per_rule`. With solvers, an action past the budget may then be shown enabled on inputs they
/// propose ([`shown_on_proposals`]).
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
    let compared = compared_by_own_guards(app);
    let sets = vacuity_sets(&step, &moves);
    let buckets = vacuity_buckets(&sets);
    let precomputed: Vec<VacuitySetSearch<Pick, AppMove>> = if buckets.len() <= 1 {
        sets.into_iter()
            .map(|set| search_vacuity_set(&step, &Budget::CALIBRATED, &moves, &compared, set))
            .collect()
    } else {
        let done: Vec<Vec<(usize, VacuitySetSearch<Pick, AppMove>)>> = at_once(&buckets, |bucket| {
            let local_step = AppOnTheStep::trying_one_value_of(app.clone());
            bucket
                .iter()
                .map(|&idx| {
                    let set = sets.get(idx).cloned().unwrap_or_default();
                    (
                        idx,
                        search_vacuity_set(&local_step, &Budget::CALIBRATED, &moves, &compared, set),
                    )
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
    let mut enabling = finish_vacuity_sets(&step, &Budget::CALIBRATED, &moves, &compared, precomputed);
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
    let proposed = match solvers {
        Some(tools) if !enabling.wide.is_empty() && !enabling.not_shown.is_empty() => {
            shown_on_proposals(app, tools, &moves, &compared, &mut enabling)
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
    lines.extend(proposed);
    Ok(lines)
}

/// For the actions pass 1 found past the budget (`enabling.wide`), inputs a solver proposes, each kept only where a run
/// the step takes ends in a move of that action on them: from a start, or after a run to a row of its record that a
/// walk of the app reaches with every action past the budget untried but those already shown. Then the vacuity search
/// again, each shown action's inputs pinned to what showed it, which may only show more actions enabled, never one
/// dead, since it tries fewer inputs than the first. Each action it shows leaves `not_shown` and `skipped`. It spends
/// what the first searches left of the app's states, and the lines it gives say what showed each (S-VERIFY-10).
fn shown_on_proposals(
    app: &App,
    tools: &Tools,
    moves: &[usize],
    compared: &[Vec<Pick>],
    enabling: &mut Enabling,
) -> Vec<String> {
    let wide: Vec<usize> = enabling.wide.iter().map(|one| one.at).collect();
    let keys_of = |place: usize| -> Vec<(Name, Name, Name)> {
        app.actions.get(place).map_or_else(Vec::new, |action| {
            action
                .input
                .keys
                .iter()
                .filter(|key| matches!(key.source, InputSource::Caller))
                .map(|key| (action.record.clone(), action.name.clone(), key.name.clone()))
                .collect()
        })
    };
    let mut pinned: Pinned = wide
        .iter()
        .flat_map(|&place| keys_of(place))
        .map(|key| (key, None))
        .collect();
    let most = usize::try_from(PROPOSED_INPUTS_PER_ACTION.value().0).unwrap_or(usize::MAX);
    let per_walk = Budget::CALIBRATED.states_per_rule.0;
    let (mut left, mut units) = (enabling.left, 0_u64);
    let mut shown: Vec<(usize, BTreeMap<Name, Value>)> = Vec::new();
    // Each round may show an action whose rows only a run of one shown before it reaches, as a record's first move.
    let mut found = true;
    while found && left > 0 {
        found = false;
        for &place in &wide {
            let Some(action) = app.actions.get(place) else {
                continue;
            };
            if shown.iter().any(|(at, _)| *at == place) {
                continue;
            }
            let narrow = AppOnTheStep::trying_one_value_pinned(app.clone(), &pinned);
            let facts = narrow.facts();
            let every_type = RuleFacts {
                name: "the app's actions".to_string(),
                kind: RuleKind::Safety,
                mentions: (0..facts.record_types.len()).collect(),
                compares: Vec::new(),
                at_least: 0,
            };
            let (reached, walked) =
                narrow.rows_reached(&every_type, &action.record, (left.min(per_walk), compared), most);
            left = left.saturating_sub(walked);
            let rows: Vec<BTreeMap<Name, Value>> = reached.iter().map(|one| one.row.clone()).collect();
            let proposed = guard_proposals(app, place, &rows, tools);
            units = units.saturating_add(proposed.units);
            let from_start = Reached {
                row: BTreeMap::new(),
                start: 0,
                moves: Vec::new(),
            };
            'proposals: for inputs in &proposed.inputs {
                // An own input the proposal leaves out is one the guard holds of whatever it is, so it takes one value
                // of its type, an id each record's: unpinned, it would take every value, which is how the action got
                // past the budget, and pinned to none, it would leave the action untried.
                let mut trying: Pinned = pinned.clone();
                for key in action
                    .input
                    .keys
                    .iter()
                    .filter(|key| matches!(key.source, InputSource::Caller))
                {
                    let at = (action.record.clone(), action.name.clone(), key.name.clone());
                    match (inputs.get(&key.name), &key.ty) {
                        (Some(value), _) => {
                            trying.insert(at, Some(value.clone()));
                        }
                        (None, Type::Id(_)) => {
                            trying.remove(&at);
                        }
                        (None, ty) => {
                            trying.insert(at, one_value_of(ty));
                        }
                    }
                }
                let step = AppOnTheStep::trying_one_value_pinned(app.clone(), &trying);
                for one in std::iter::once(&from_start).chain(&reached) {
                    if !step.runs_ending_in(&every_type, one, place).is_empty() {
                        shown.push((place, inputs.clone()));
                        pinned = trying;
                        found = true;
                        break 'proposals;
                    }
                }
            }
        }
    }
    if shown.is_empty() {
        return Vec::new();
    }
    let step = AppOnTheStep::trying_one_value_pinned(app.clone(), &pinned);
    let budget = Budget {
        states_per_app: Count(left),
        ..Budget::CALIBRATED
    };
    let again = actions_never_enabled(&step, &budget, moves, compared);
    let not_enabled: BTreeSet<usize> = again
        .never_enabled
        .iter()
        .chain(&again.not_shown)
        .map(|one| one.at)
        .collect();
    let enabled = |at: usize| shown.iter().any(|(place, _)| *place == at) || !not_enabled.contains(&at);
    enabling.not_shown.retain(|one| !enabled(one.at));
    enabling.skipped.retain(|one| !enabled(one.at));
    let each: Vec<String> = shown
        .iter()
        .map(|(place, inputs)| {
            let given: Vec<String> = inputs
                .iter()
                .map(|(key, value)| format!("{} {}", key.as_str(), value_text(value)))
                .collect();
            let named = app
                .actions
                .get(*place)
                .map_or_else(String::new, |action| action_label(app, action));
            format!("{named} ({})", given.join(", "))
        })
        .collect();
    let mut lines = vec![format!(
        "vacuity: shown enabled on inputs a solver proposed, each in a run replayed through the step ({units} solver \
         units): {}",
        each.join("; ")
    )];
    lines.extend(
        again
            .searched
            .iter()
            .map(|search| format!("vacuity: on those inputs: {search}")),
    );
    lines
}

/// What the seed program said of this bundle, whose module step wrote these module lines (`<name> <hash>` each), with
/// what was compiled under each: the lines the verdict's basis gets, or why the bundle is refused. It is told nothing but
/// the bundle and what admission compiled of its modules, and a run that ends any way but passing or failing a seed is one
/// that could not run.
pub fn seeds_of(
    app: &App,
    bundle: &[u8],
    tools: &SeedTools,
    modules: &[(String, Vec<u8>)],
) -> Result<Vec<String>, SeedStepError> {
    let hash = bundle_hash(bundle);
    let refs: Vec<(&str, &[u8])> = modules
        .iter()
        .map(|(line, bytes)| (line.as_str(), bytes.as_slice()))
        .collect();
    seeds_of_hash(app, &hash, Some(bundle), tools, &refs)
}

/// Same as [`seeds_of`], when the bundle's hash and compiled module artefacts are already in hand.
pub fn seeds_of_hash(
    app: &App,
    hash: &str,
    bundle: Option<&[u8]>,
    tools: &SeedTools,
    modules: &[(&str, &[u8])],
) -> Result<Vec<String>, SeedStepError> {
    let any_call = calls_out(app);
    let mut input = if let Some(raw) = bundle {
        SeedInput::of_bundle(hash, raw)
    } else if let Some(legacy) = SeedInput::of(hash, app) {
        legacy
    } else {
        return Err(SeedStepError::NoCanonicalBytes);
    };
    for &(line, bytes) in modules {
        input.push_str(&SeedInput::module(&held(line, bytes)?));
    }
    for start in crate::steady::starts_of(app) {
        if let Some(line) = SeedInput::steady(&start) {
            input.push_str(&line);
        }
    }
    let has_modules = app
        .module_contracts
        .iter()
        .any(|contract| contract.form.fixed_types().is_none());
    let (mut answer, mut passed) = answer_of(tools, &[], &input)?;
    // A set that passed but did not reach a kind of fault it must runs seeds past it, one at a time, until its runs
    // reach every kind, each of which must pass too (Sesh, decision 202).
    let (set, most) = (SEEDS_AT_ADMISSION.value().0, SEEDS_PAST_THE_SET.value().0);
    let missed = match answer.refusal(hash, set, any_call, has_modules) {
        Some(SeedStepError::FaultNotReached { missed, .. }) if passed => Some(missed),
        _ => None,
    };
    let mut ran = set;
    while missed.is_some()
        && ran < set.saturating_add(most)
        && let Some(SeedStepError::FaultNotReached { .. }) = answer.refusal(hash, ran, any_call, has_modules)
    {
        ran = ran.saturating_add(1);
        let (more, its) = answer_of(tools, &["--seed".to_string(), ran.to_string()], &input)?;
        if more.bundle != hash {
            return Err(SeedStepError::OtherBundle { answered: more.bundle });
        }
        answer.add(more);
        passed &= its;
    }
    if let Some(why) = answer.refusal(hash, ran, any_call, has_modules) {
        return Err(why);
    }
    if !passed {
        return Err(SeedStepError::FailedUnnamed);
    }
    let mut lines: Vec<String> = answer
        .lines()
        .into_iter()
        .map(|line| format!("seeds: {line}"))
        .collect();
    if let Some(missed) = missed {
        let first = set.saturating_add(1);
        let past = if ran == first {
            format!("seed {ran}")
        } else {
            format!("seeds {first} to {ran}")
        };
        let kinds: Vec<&str> = missed.iter().map(|(kind, _)| *kind).collect();
        let kinds = kinds.join(" nor ");
        lines.push(format!(
            "seeds: {past} ran past the set, since by seed {set} its runs reached no {kinds}"
        ));
    }
    lines.extend(
        FAULTS_NOT_RUN
            .iter()
            .map(|fault| format!("seeds: a fault not run: {fault}")),
    );
    Ok(lines)
}

/// The module this line names, with what the compiler gave under its hash, so the seeds run what a node that loads this
/// verdict would.
fn held(line: &str, bytes: &[u8]) -> Result<SeedModule, SeedStepError> {
    let not_held = || SeedStepError::ModuleNotHeld(line.to_string());
    let (module, hash) = line.split_once(' ').ok_or_else(not_held)?;
    let named = Hash::of_hex(hash).ok_or_else(not_held)?;
    let module = Name::parse(module).map_err(|_| not_held())?;
    let bytes = bytes.to_vec();
    Ok(SeedModule { module, named, bytes })
}

/// What one run of the seed program said, with these arguments, and whether every seed it ran passed. A run that ends
/// any way but passing or failing a seed is one that could not run. It runs the program at the path the lock compared.
fn answer_of(tools: &SeedTools, args: &[String], input: &str) -> Result<(SeedAnswer, bool), SeedStepError> {
    let span = temper_io::telemetry::begin("admission.seed_program");
    let finished = run_with_input(&tools.seeds, args, input).map_err(|failure| SeedStepError::CouldNotStart {
        doing: failure.doing,
        kind: failure.kind.to_string(),
    })?;
    drop(span);
    if let Some(why) = finished.output.lines().find_map(|line| line.strip_prefix(STEADY_SAID)) {
        return Err(SeedStepError::Steady(why.to_string()));
    }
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
    Ok((SeedAnswer::decoded(first)?, finished.code == Some(0)))
}
