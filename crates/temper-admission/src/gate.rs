//! The install checks' rule step, and the rest with it (S-VERIFY-01). What takes no tool is `temper_check::gate`; what
//! needs the solvers is here, and the verdict with them reads no clock, variable or machine state (S-VERIFY-07).

use core::cell::Cell;

pub use temper_check::gate::STEPS;
use temper_check::gate::{
    Judged, LastStep, ModuleSteps, ModuleTools, ParsedBundle, PrecomputedLast, RULE_VERDICTS, STORED_RECORDS, judge,
    judge_parsed_with_modules, parse_bundle, verdict_record_of,
};
use temper_io::telemetry::{self, Span};
use temper_ir::kinds::App;
use temper_ir::verdict_record::{PinnedTool, RuleOutcome, RuleVerdict, VerdictRecord};

use crate::dead_moves::first_never_committing;
use crate::proof_budget::ProofStore;
use crate::review::StandInReviewer;
use crate::rules::{RuleJudgement, judge_rules};
use crate::solvers::Tools;
use crate::vacuity::{SeedTools, seeds_of, seeds_of_hash, vacuity_with};

/// A bundle's content hash, in hex.
pub fn bundle_hash(bundle: &[u8]) -> String {
    temper_check::gate::bundle_hash(bundle)
}

/// The verdict on a bundle from nothing but its bytes, with no solver named.
pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    temper_check::gate::verdict_on(bundle, pinned_tools)
}

/// What one rule's verdict rests on, each a line with no line's end in it: how far its search got, and the budget
/// it ran out of, if one.
fn bounds_of(judged: &RuleJudgement) -> String {
    let RuleJudgement {
        verdict,
        depth,
        states,
        tried,
        ran_out,
        spent,
        follows,
        rests_on,
        kernel_facts,
        ..
    } = judged;
    let ran_out = ran_out.as_deref().unwrap_or("nothing");
    let rests_on = rests_on.map_or(String::new(), |one| format!("; {one}"));
    let asks = if kernel_facts.is_empty() {
        "its proof asks that what it leads to holds at once wherever its condition does, which assumes nothing of what the kernel does"
    } else {
        "its proof asks that its record's status timers carry it along the stages of its outline, each fire to a higher one, which assumes the kernel's fact that a due timer fires or its give-up is journaled; a give-up, a held app, a timer an evolution adds and the door's and the step's limits on one request's values and work are past what it proves"
    };
    let follows = follows.as_ref().map_or(String::new(), |one| {
        format!("; it follows one {one}, and reads a state that holds two as answered; {asks}")
    });
    format!(
        "{} explored to depth {depth}: {states} states, {tried} moves tried; cvc5 {} z3 {} checker {}; ran out of {ran_out}{follows}{rests_on}",
        verdict.rule, spent.cvc5, spent.z3, spent.steps
    )
}

/// What the install checks say of one rule they rejected: which of the three it is and what would fix it, so that an
/// author hears both where a refusal is told and has no need of the record (S-VERIFY-03). A rejected rule always has a
/// fix, and one with none still says what it is.
fn rejected_with_its_fix(judged: &RuleJudgement) -> String {
    let RuleVerdict { rule, outcome } = &judged.verdict;
    match judged.fix {
        Some(fix) => format!("{rule} ({}: {fix})", outcome.word()),
        None => format!("{rule} ({})", outcome.word()),
    }
}

/// The second step, which needs an app the loader took and the solvers.
fn judge_every_rule(app: &App, tools: &Tools) -> Judged {
    let mut span = telemetry::begin("admission.rules");
    telemetry::count(
        &mut span,
        "temper.rules",
        u64::try_from(app.rules.len()).unwrap_or(u64::MAX),
    );
    let judged = match judge_rules(app, tools, &mut ProofStore::default()) {
        Ok(judged) => judged,
        Err(failure) => {
            telemetry::failed(&mut span);
            return Judged::stopped_at(RULE_VERDICTS, format!("{RULE_VERDICTS}: it could not run: {failure:?}"));
        }
    };
    let rejected = judged
        .rules
        .iter()
        .filter(|rule| rule.verdict.outcome.is_rejected())
        .count();
    telemetry::count(
        &mut span,
        "temper.rules_rejected",
        u64::try_from(rejected).unwrap_or(u64::MAX),
    );
    let rules: Vec<RuleVerdict> = judged.rules.iter().map(|rule| rule.verdict.clone()).collect();
    let mut bounds: Vec<String> = judged.rules.iter().map(bounds_of).collect();
    // How each search of sends no rule's search holds ended, an app with no rule's every send among them.
    bounds.extend(judged.sends.iter().map(|(_, said)| said.clone()));
    for rule in &judged.rules {
        if rule.verdict.outcome == RuleOutcome::RejectedFalse {
            bounds.push(rule.search_said.clone());
        }
    }
    let rejected: Vec<String> = judged
        .rules
        .iter()
        .filter(|rule| rule.verdict.outcome.is_rejected())
        .map(rejected_with_its_fix)
        .collect();
    // What any rule's proof assumes the kernel does, each fact once, for the record's basis.
    let mut kernel_facts: Vec<String> = Vec::new();
    for fact in judged.rules.iter().flat_map(|rule| &rule.kernel_facts) {
        let named = format!("{fact:?}");
        if !kernel_facts.contains(&named) {
            kernel_facts.push(named);
        }
    }
    let refused_at = if let Some(defect) = &judged.defect {
        format!("{RULE_VERDICTS}: {defect}")
    } else if !rejected.is_empty() {
        format!("{RULE_VERDICTS}: rejected {}", rejected.join("; "))
    } else {
        // Every rule is admitted, so the steps after this one run on it, as far as they have landed.
        return Judged {
            kernel_facts,
            ..Judged::past_the_rules(rules, bounds)
        };
    };
    Judged {
        rules,
        bounds,
        kernel_facts,
        ..Judged::stopped_at(STORED_RECORDS, refused_at)
    }
}

fn finish_seeds(mut bounds: Vec<String>, seeded: Result<Vec<String>, temper_ir::errors::SeedStepError>) -> LastStep {
    match seeded {
        Ok(lines) => {
            bounds.extend(lines);
            LastStep {
                refused: None,
                bounds,
                whole: true,
            }
        }
        Err(why) => LastStep {
            refused: Some(why.to_string()),
            bounds,
            whole: false,
        },
    }
}

/// The last step: the vacuity checks, then the seeds if the seed program was named, on what admission compiled of each
/// module these lines name (either already computed beside modules or run here). A step that refuses stops there. An
/// action the search did not show dead is refused still where a solver shows no move of it can ever commit.
fn last_step(
    app: &App,
    (bundle, tools): (&[u8], &Tools),
    seeds: Option<&SeedTools>,
    modules: &[(String, Vec<u8>)],
    precomputed: PrecomputedLast,
) -> LastStep {
    let vacuous = match precomputed.vacuity {
        Some(done) => done,
        None => {
            let mut vacuity = telemetry::begin("admission.vacuity");
            let done = vacuity_with(app, Some(tools));
            if done.is_err() {
                telemetry::failed(&mut vacuity);
            }
            drop(vacuity);
            done
        }
    };
    let bounds = match vacuous {
        Ok(lines) => lines,
        Err(why) => {
            return LastStep {
                refused: Some(why.to_string()),
                ..LastStep::default()
            };
        }
    };
    if let Some(dead) = first_never_committing(app, tools) {
        return LastStep {
            refused: Some(dead),
            ..LastStep::default()
        };
    }
    if seeds.is_some()
        && let Some(seeded) = precomputed.seeds
    {
        return finish_seeds(bounds, seeded);
    }
    let Some(seeds) = seeds else {
        return LastStep {
            bounds,
            ..LastStep::default()
        };
    };
    let mut span = telemetry::begin("admission.seeds");
    let seeded = seeds_of(app, bundle, seeds, modules);
    if seeded.is_err() {
        telemetry::failed(&mut span);
    }
    drop(span);
    finish_seeds(bounds, seeded)
}

/// The verdict on a bundle, from nothing but its bytes and the pinned tools, with no seed program named, so its basis
/// names the last step as not run. Nothing here reads a clock, a variable or the machine, so anyone holding those gets
/// this record, byte for byte (S-VERIFY-07).
pub fn verdict_with(bundle: &[u8], pinned_tools: Vec<PinnedTool>, tools: &Tools) -> VerdictRecord {
    let judged = judge(
        bundle,
        |app| judge_every_rule(app, tools),
        |app, modules| last_step(app, (bundle, tools), None, modules, PrecomputedLast::default()),
    );
    verdict_record_of(bundle, judged, pinned_tools)
}

/// The verdict on a bundle with what proves and builds its modules, as the admission program runs it, under the stand-in
/// reviewer (decision 115), which passes only temper-v2's own sample modules and answers nothing else (S-VERIFY-08).
pub fn verdict_of_a_proposal(
    bundle: &[u8],
    pinned_tools: Vec<PinnedTool>,
    tools: &Tools,
    module_tools: &mut dyn ModuleTools,
) -> VerdictRecord {
    let judges = (module_tools, StandInReviewer::default(), None);
    verdict_under_the_stand_in(bundle, (pinned_tools, tools), judges)
}

/// The same, under a stand-in that may also pass the sources an operator listed (decision 143, item 10), and with the
/// seed program if it was named.
pub fn verdict_under_the_stand_in(
    bundle: &[u8],
    (pinned_tools, tools): (Vec<PinnedTool>, &Tools),
    judges: (&mut dyn ModuleTools, StandInReviewer, Option<&SeedTools>),
) -> VerdictRecord {
    verdict_under_the_stand_in_parsed(bundle, None, (pinned_tools, tools), judges)
}

/// Same as [`verdict_under_the_stand_in`], taking an optional pre-parsed [`ParsedBundle`] computed concurrently with
/// tool locking, and overlapping the rule step with module proofs, builds, vacuity, and seeds while preserving refusal
/// precedence and deferring all store writes until rules pass.
pub fn verdict_under_the_stand_in_parsed(
    bundle: &[u8],
    parsed: Option<ParsedBundle>,
    (pinned_tools, tools): (Vec<PinnedTool>, &Tools),
    (module_tools, mut reviewer, seeds): (&mut dyn ModuleTools, StandInReviewer, Option<&SeedTools>),
) -> VerdictRecord {
    let steps = ModuleSteps {
        tools: module_tools,
        reviewer: Some(&mut reviewer),
        stored: &[],
    };
    let hash = bundle_hash(bundle);
    let run_seeds = |app: &App, modules: &[(&str, &[u8])]| {
        let seed_tools = seeds?;
        let mut span = telemetry::begin("admission.seeds");
        let done = seeds_of_hash(app, &hash, Some(bundle), seed_tools, modules);
        if done.is_err() {
            telemetry::failed(&mut span);
        }
        drop(span);
        Some(done)
    };
    let parsed = match parsed {
        Some(parsed) => parsed,
        None => {
            let _parse = telemetry::begin("admission.parse");
            parse_bundle(bundle)
        }
    };
    let between: Cell<Option<Span>> = Cell::new(Some(telemetry::begin("admission.modules_and_evolution")));
    let rule_step = |app: &App| judge_every_rule(app, tools);
    let judged = judge_parsed_with_modules(parsed, &rule_step, steps, &run_seeds, |app, modules, precomputed| {
        drop(between.take());
        last_step(app, (bundle, tools), seeds, modules, precomputed)
    });
    drop(between.take());
    let _record = telemetry::begin("admission.record");
    verdict_record_of(bundle, judged, pinned_tools)
}
