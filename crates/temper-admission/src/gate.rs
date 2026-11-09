//! The install gate's steps, in order (S-VERIFY-01), and the bundle's hash. A step that can't run counts
//! as failed, so until a step's unit lands the gate admits nothing it can't check. Each step that lands
//! takes its place here. The verdict's basis names every step not run.

use temper_check::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use temper_check::checker::hash::sha256;
use temper_check::loader::{Admitted, BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_check::sheet::{OffPathFindings, SheetFacts, policy_sheet};
use temper_ir::encoding::to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::verdict_record::{Basis, PinnedTool, RuleOutcome, RuleVerdict, THIS_RELEASE, VerdictKey, VerdictRecord};

use crate::proof_budget::ProofStore;
use crate::rules::{RuleJudgement, judge_rules};
use crate::solvers::Tools;

/// Every step, as S-VERIFY-01 lists them.
pub const STEPS: &[&str] = &[
    "parse and type-check into canonical IR",
    "a verdict for every rule",
    "the evolution check against stored records",
    "the modules the spec names, each proved and built from its own source",
    "module review",
    "the vacuity and seed checks",
];

/// The refusal while no solver was found to ask, which counts as the step failing.
const NO_SOLVER: &str = "a verdict for every rule: no solver was named to run, so this step can't run";
/// The step that gives every rule its verdict.
const RULE_VERDICTS: &str = "a verdict for every rule";
/// The step after it, which has not landed, so that a bundle whose every rule is admitted still stops there.
const NEXT_STEP: &str = "the evolution check against stored records";
const NEXT_STEP_MISSING: &str = "the evolution check against stored records: it has not landed, so this step can't run";
/// A bundle whose spec is not text is refused by what reads it, whatever that comes to.
const NOT_TEXT: &str = "parse and type-check into canonical IR: the spec is not UTF-8";
/// A bundle the one loader refused, with what it refused it for.
const REFUSED_BY_THE_LOADER: &str = "parse and type-check into canonical IR";
/// What a bundle file is to the one loader: one spec, with no module source until module review lands.
const THE_SPEC: &str = "spec.qnt";

/// A bundle's content hash, in hex. It is taken over the IR's canonical form, which starts with the
/// encoding's version, so the version, and the Temper library it versions, is inside the hash.
pub fn bundle_hash(bundle: &[u8]) -> String {
    sha256(to_ir_bytes(&bundle.to_vec()).as_slice()).hex()
}

/// These bytes through the one loader, which turns a skin into IR and runs only here and in the gate.
fn load_bytes(bundle: &str) -> Result<Admitted, LoadRefusal> {
    let files = [BundleFile {
        path: THE_SPEC.to_string(),
        text: bundle.to_string(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
}

/// What the steps made of these bytes.
struct Judged {
    refused_at: String,
    rules: Vec<RuleVerdict>,
    bounds: Vec<String>,
    steps_not_run: Vec<String>,
    /// What the loader took, if it took these bytes, which its policy sheet is rendered from.
    admitted: Option<Admitted>,
    /// Each run where a journal-only send is refused.
    refused_sends: Vec<String>,
}

impl Judged {
    fn stopped_at(refused_at: String, steps_run: usize) -> Self {
        Judged {
            refused_at,
            rules: Vec::new(),
            bounds: Vec::new(),
            steps_not_run: STEPS.iter().skip(steps_run).map(ToString::to_string).collect(),
            admitted: None,
            refused_sends: Vec::new(),
        }
    }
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
        Err(failure) => return Judged::stopped_at(format!("{RULE_VERDICTS}: it could not run: {failure:?}"), 1),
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
        refused_at,
        rules,
        bounds,
        steps_not_run: STEPS
            .iter()
            .skip_while(|step| **step != NEXT_STEP)
            .map(ToString::to_string)
            .collect(),
        admitted: None,
        refused_sends: judged.refused_sends,
    }
}

fn judge(bundle: &[u8], tools: Option<&Tools>) -> Judged {
    match core::str::from_utf8(bundle).map(load_bytes) {
        Err(_) => Judged::stopped_at(NOT_TEXT.to_string(), 0),
        Ok(Err(refusal)) => Judged::stopped_at(format!("{REFUSED_BY_THE_LOADER}: {refusal:?}"), 0),
        Ok(Ok(admitted)) => {
            let judged = match tools {
                Some(tools) => judge_every_rule(&admitted.ir, tools),
                None => Judged::stopped_at(NO_SOLVER.to_string(), 1),
            };
            Judged {
                admitted: Some(admitted),
                ..judged
            }
        }
    }
}

/// The verdict on a bundle from nothing but its bytes, with no solver named: past its first step this stops, a step
/// that can't run counting as failed.
pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    record_of(bundle, judge(bundle, None), pinned_tools)
}

/// The verdict on a bundle, from nothing but its bytes and the pinned tools. Nothing here reads a clock,
/// a variable or the machine, so anyone holding those gets this record, byte for byte (S-VERIFY-07).
pub fn verdict_with(bundle: &[u8], pinned_tools: Vec<PinnedTool>, tools: &Tools) -> VerdictRecord {
    record_of(bundle, judge(bundle, Some(tools)), pinned_tools)
}

/// The record of what the steps made of these bytes, with the policy sheet of a bundle the loader took (S-POLICY-08),
/// which shows every verdict and what it rests on. No check off the admission path has run on a bundle still here.
fn record_of(bundle: &[u8], judged: Judged, pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let list = |lines: &[&str]| lines.iter().map(ToString::to_string).collect();
    let mut record = VerdictRecord {
        key: VerdictKey {
            bundle: bundle_hash(bundle),
            versions: THIS_RELEASE,
        },
        refused_at: Some(judged.refused_at),
        rules: judged.rules,
        log_positions: Vec::new(),
        basis: Basis {
            pinned_tools,
            trusted_base: list(&TRUSTED_BASE),
            not_yet_proven: list(&NOT_YET_PROVEN),
            kernel_facts: Vec::new(),
            bounds: judged.bounds,
            steps_not_run: judged.steps_not_run,
        },
        sheet: Vec::new(),
        published: Vec::new(),
    };
    if let Some(admitted) = &judged.admitted {
        let sheet = policy_sheet(&SheetFacts {
            app: &admitted.ir,
            templates: &admitted.templates,
            record: &record,
            refused_sends: &judged.refused_sends,
            off_path: &OffPathFindings::default(),
        });
        record.sheet = sheet.lines();
        record.published = sheet.published_lines();
    }
    record
}
