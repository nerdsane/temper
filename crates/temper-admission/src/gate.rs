//! The install gate's rule step, and the gate with it (S-VERIFY-01). What takes no tool is `temper_check::gate`; what
//! needs the solvers is here, and the verdict with them reads no clock, variable or machine state (S-VERIFY-07).

pub use temper_check::gate::STEPS;
use temper_check::gate::{Judged, RULE_VERDICTS, STORED_RECORDS, judge, verdict_record_of};
use temper_ir::kinds::App;
use temper_ir::verdict_record::{PinnedTool, RuleOutcome, RuleVerdict, VerdictRecord};

use crate::proof_budget::ProofStore;
use crate::rules::{RuleJudgement, judge_rules};
use crate::solvers::Tools;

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

/// What the gate says of one rule it rejected: which of the three it is and what would fix it, so that an author hears
/// both where a refusal is told and has no need of the record (S-VERIFY-03). A rejected rule always has a fix, and one
/// with none still says what it is.
fn rejected_with_its_fix(judged: &RuleJudgement) -> String {
    let RuleVerdict { rule, outcome } = &judged.verdict;
    match judged.fix {
        Some(fix) => format!("{rule} ({}: {fix})", outcome.word()),
        None => format!("{rule} ({})", outcome.word()),
    }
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

/// The verdict on a bundle, from nothing but its bytes and the pinned tools. Nothing here reads a clock,
/// a variable or the machine, so anyone holding those gets this record, byte for byte (S-VERIFY-07).
pub fn verdict_with(bundle: &[u8], pinned_tools: Vec<PinnedTool>, tools: &Tools) -> VerdictRecord {
    verdict_record_of(bundle, judge(bundle, |app| judge_every_rule(app, tools)), pinned_tools)
}
