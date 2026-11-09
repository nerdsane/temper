//! The install gate's rule step, and the gate with it (S-VERIFY-01). What takes no tool is `temper_check::gate`; what
//! needs the solvers is here, and the verdict with them reads no clock, variable or machine state (S-VERIFY-07).

pub use temper_check::gate::STEPS;
use temper_check::gate::{Judged, LastStep, RULE_VERDICTS, STORED_RECORDS, judge, verdict_record_of};
use temper_ir::kinds::App;
use temper_ir::verdict_record::{PinnedTool, RuleOutcome, RuleVerdict, VerdictRecord};

use crate::proof_budget::ProofStore;
use crate::rules::{RuleJudgement, judge_rules};
use crate::solvers::Tools;
use crate::vacuity::{SeedTools, seeds_of, vacuity_of};

/// A bundle with a rule stops here for now, whose every rule is admitted: `checks/44-admission-no-modes` holds that no
/// run admits one while its record names a step not run.
const NEXT_STEP_MISSING: &str = "the evolution check against stored records: it has not landed, so this step can't run";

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
        ..
    } = judged;
    let ran_out = ran_out.as_deref().unwrap_or("nothing");
    format!(
        "{} explored to depth {depth}: {states} states, {tried} moves tried; cvc5 {} z3 {} checker {}; ran out of {ran_out}",
        verdict.rule, spent.cvc5, spent.z3, spent.steps
    )
}

/// The second step, which needs an app the loader took and the solvers.
fn judge_every_rule(app: &App, tools: &Tools) -> Judged {
    let judged = match judge_rules(app, tools, &mut ProofStore::default()) {
        Ok(judged) => judged,
        Err(failure) => {
            return Judged::stopped_at(RULE_VERDICTS, format!("{RULE_VERDICTS}: it could not run: {failure:?}"));
        }
    };
    let rules: Vec<RuleVerdict> = judged.rules.iter().map(|rule| rule.verdict.clone()).collect();
    let mut bounds: Vec<String> = judged.rules.iter().map(bounds_of).collect();
    for rule in &judged.rules {
        if rule.verdict.outcome == RuleOutcome::RejectedFalse {
            bounds.push(rule.search_said.clone());
        }
    }
    let rejected: Vec<&str> = rules
        .iter()
        .filter(|rule| rule.outcome.is_rejected())
        .map(|rule| rule.rule.as_str())
        .collect();
    let refused_at = if let Some(defect) = &judged.defect {
        format!("{RULE_VERDICTS}: {defect}")
    } else if !rejected.is_empty() {
        format!("{RULE_VERDICTS}: rejected {}", rejected.join(" "))
    } else {
        NEXT_STEP_MISSING.to_string()
    };
    Judged {
        refused_at: Some(refused_at),
        rules,
        bounds,
        steps_not_run: STEPS
            .iter()
            .skip_while(|step| **step != STORED_RECORDS)
            .map(ToString::to_string)
            .collect(),
        admitted: None,
    }
}

/// The last step: the vacuity checks, then the seeds if the seed program was named. A step that refuses stops there.
fn last_step(app: &App, bundle: &[u8], seeds: Option<&SeedTools>) -> LastStep {
    let mut bounds = match vacuity_of(app) {
        Ok(lines) => lines,
        Err(why) => {
            return LastStep {
                refused: Some(why),
                ..LastStep::not_run()
            };
        }
    };
    let Some(seeds) = seeds else {
        return LastStep {
            bounds,
            ..LastStep::not_run()
        };
    };
    match seeds_of(bundle, seeds) {
        Ok(lines) => {
            bounds.extend(lines);
            LastStep {
                refused: None,
                bounds,
                whole: true,
            }
        }
        Err(why) => LastStep {
            refused: Some(why),
            bounds,
            whole: false,
        },
    }
}

/// The verdict on a bundle, from nothing but its bytes and the pinned tools, with no seed program named, so its basis
/// names the last step as not run. Nothing here reads a clock, a variable or the machine, so anyone holding those gets
/// this record, byte for byte (S-VERIFY-07).
pub fn verdict_with(bundle: &[u8], pinned_tools: Vec<PinnedTool>, tools: &Tools) -> VerdictRecord {
    let judged = judge(bundle, |app| judge_every_rule(app, tools), |app| last_step(app, bundle, None));
    verdict_record_of(bundle, judged, pinned_tools)
}

/// The verdict as admission's program gives it: with the seed program, which the lock pinned by admission's own source
/// tree, so every step runs. The seed program reads nothing but the bundle, so this too is the same record for anyone
/// holding the same inputs.
pub fn verdict_with_seeds(
    bundle: &[u8],
    pinned_tools: Vec<PinnedTool>,
    tools: &Tools,
    seeds: &SeedTools,
) -> VerdictRecord {
    let judged = judge(
        bundle,
        |app| judge_every_rule(app, tools),
        |app| last_step(app, bundle, Some(seeds)),
    );
    verdict_record_of(bundle, judged, pinned_tools)
}
