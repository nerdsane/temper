//! The install gate's rule step, and the gate with it (S-VERIFY-01). What takes no tool is `temper_check::gate`; what
//! needs the solvers is here, and the verdict with them reads no clock, variable or machine state (S-VERIFY-07).

pub use temper_check::gate::STEPS;
use temper_check::gate::{
    Judged, ModuleSteps, ModuleTools, RULE_VERDICTS, STORED_RECORDS, judge, judge_with_modules, verdict_record_of,
};
use temper_ir::kinds::App;
use temper_ir::verdict_record::{PinnedTool, RuleOutcome, RuleVerdict, VerdictRecord};

use crate::proof_budget::ProofStore;
use crate::review::StandInReviewer;
use crate::rules::{RuleJudgement, judge_rules};
use crate::solvers::Tools;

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
        // Every rule is admitted, so the steps after this one run on it, as far as they have landed.
        return Judged::past_the_rules(rules, bounds);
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
        review: Default::default(),
        modules: Vec::new(),
    }
}

/// The verdict on a bundle, from nothing but its bytes and the pinned tools. Nothing here reads a clock,
/// a variable or the machine, so anyone holding those gets this record, byte for byte (S-VERIFY-07).
pub fn verdict_with(bundle: &[u8], pinned_tools: Vec<PinnedTool>, tools: &Tools) -> VerdictRecord {
    verdict_record_of(bundle, judge(bundle, |app| judge_every_rule(app, tools)), pinned_tools)
}

/// The verdict on a bundle with what proves and builds its modules, as the admission program runs it, under the stand-in
/// reviewer (decision 115), which passes only temper-v2's own sample modules and answers nothing else (S-VERIFY-08).
pub fn verdict_of_a_proposal(
    bundle: &[u8],
    pinned_tools: Vec<PinnedTool>,
    tools: &Tools,
    module_tools: &mut dyn ModuleTools,
) -> VerdictRecord {
    verdict_under_the_stand_in(bundle, (pinned_tools, tools), module_tools, StandInReviewer::default())
}

/// The same, under a stand-in that may also pass the sources an operator listed (decision 143, item 10).
pub fn verdict_under_the_stand_in(
    bundle: &[u8],
    (pinned_tools, tools): (Vec<PinnedTool>, &Tools),
    module_tools: &mut dyn ModuleTools,
    mut reviewer: StandInReviewer,
) -> VerdictRecord {
    let steps = ModuleSteps {
        tools: module_tools,
        reviewer: Some(&mut reviewer),
        stored: &[],
    };
    let judged = judge_with_modules(bundle, |app| judge_every_rule(app, tools), steps);
    verdict_record_of(bundle, judged, pinned_tools)
}
