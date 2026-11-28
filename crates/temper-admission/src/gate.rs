//! The install checks' rule step, and the rest with it (S-VERIFY-01). What takes no tool is `temper_check::gate`; what
//! needs the solvers is here, and the verdict with them reads no clock, variable or machine state (S-VERIFY-07).

use core::cell::Cell;

pub use temper_check::gate::STEPS;
use temper_check::gate::{
    Judged, LastStep, ModuleSteps, ModuleTools, RULE_VERDICTS, STORED_RECORDS, judge, judge_with_modules,
    verdict_record_of,
};
use temper_io::telemetry::{self, Span};
use temper_ir::kinds::App;
use temper_ir::verdict_record::{PinnedTool, RuleOutcome, RuleVerdict, VerdictRecord};

use crate::proof_budget::ProofStore;
use crate::review::StandInReviewer;
use crate::rules::{RuleJudgement, judge_rules};
use crate::solvers::Tools;
use crate::vacuity::{SeedTools, seeds_of, vacuity_of};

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
        ..
    } = judged;
    let ran_out = ran_out.as_deref().unwrap_or("nothing");
    let follows = follows.as_ref().map_or(String::new(), |one| {
        format!("; it follows one {one}, and reads a state that holds two as answered; its proof asks that what it leads to holds at once wherever its condition does, which assumes nothing of what the kernel does")
    });
    format!(
        "{} explored to depth {depth}: {states} states, {tried} moves tried; cvc5 {} z3 {} checker {}; ran out of {ran_out}{follows}",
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
    let refused_at = if let Some(defect) = &judged.defect {
        format!("{RULE_VERDICTS}: {defect}")
    } else if !rejected.is_empty() {
        format!("{RULE_VERDICTS}: rejected {}", rejected.join("; "))
    } else {
        // Every rule is admitted, so the steps after this one run on it, as far as they have landed.
        return Judged::past_the_rules(rules, bounds);
    };
    Judged {
        rules,
        bounds,
        ..Judged::stopped_at(STORED_RECORDS, refused_at)
    }
}

/// The last step: the vacuity checks, then the seeds if the seed program was named, on what admission compiled of each
/// module these lines name. A step that refuses stops there.
fn last_step(app: &App, bundle: &[u8], seeds: Option<&SeedTools>, modules: &[(String, Vec<u8>)]) -> LastStep {
    let mut vacuity = telemetry::begin("admission.vacuity");
    let vacuous = vacuity_of(app);
    if vacuous.is_err() {
        telemetry::failed(&mut vacuity);
    }
    drop(vacuity);
    let mut bounds = match vacuous {
        Ok(lines) => lines,
        Err(why) => {
            return LastStep {
                refused: Some(why.to_string()),
                ..LastStep::default()
            };
        }
    };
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

/// The verdict on a bundle, from nothing but its bytes and the pinned tools, with no seed program named, so its basis
/// names the last step as not run. Nothing here reads a clock, a variable or the machine, so anyone holding those gets
/// this record, byte for byte (S-VERIFY-07).
pub fn verdict_with(bundle: &[u8], pinned_tools: Vec<PinnedTool>, tools: &Tools) -> VerdictRecord {
    let judged = judge(
        bundle,
        |app| judge_every_rule(app, tools),
        |app, modules| last_step(app, bundle, None, modules),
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
    (module_tools, mut reviewer, seeds): (&mut dyn ModuleTools, StandInReviewer, Option<&SeedTools>),
) -> VerdictRecord {
    let steps = ModuleSteps {
        tools: module_tools,
        reviewer: Some(&mut reviewer),
        stored: &[],
    };
    // Loading the bundle runs inside the judge, before its rule step; the modules' steps and the evolution check run
    // between the rule step and the last. Each span ends where the next step starts, and none is read.
    let parse = Cell::new(Some(telemetry::begin("admission.parse")));
    let between: Cell<Option<Span>> = Cell::new(None);
    let judged = judge_with_modules(
        bundle,
        |app| {
            drop(parse.take());
            let judged = judge_every_rule(app, tools);
            between.set(Some(telemetry::begin("admission.modules_and_evolution")));
            judged
        },
        steps,
        |app, modules| {
            drop(between.take());
            last_step(app, bundle, seeds, modules)
        },
    );
    drop((parse.take(), between.take()));
    let _record = telemetry::begin("admission.record");
    verdict_record_of(bundle, judged, pinned_tools)
}
