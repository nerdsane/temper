//! The install gate's steps, in order (S-VERIFY-01), and the bundle's hash. Until a step's unit lands, the gate
//! admits nothing it can't check: a bundle naming modules is refused until module review lands, and a new version over
//! stored records is refused at its proposal, since this reads no host state (S-VERIFY-07). A step that only adds
//! refusals joins when it lands. Each step that lands takes its place here, and the verdict's basis names every step
//! not run.

use temper_check::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::verdict_record::{Basis, PinnedTool, RuleOutcome, RuleVerdict, THIS_RELEASE, VerdictKey, VerdictRecord};

use crate::proof_budget::ProofStore;
use crate::rules::{RuleJudgement, judge_rules};
use crate::solvers::Tools;

const PARSE: &str = "parse and type-check into canonical IR";
const RULE_VERDICTS: &str = "a verdict for every rule";
const EVOLUTION: &str = "the evolution check against stored records";
const MODULES: &str = "the modules the spec names, each proved and built from its own source";
const REVIEW: &str = "module review";
const VACUITY: &str = "the vacuity and seed checks";

/// Every step, as S-VERIFY-01 lists them.
pub const STEPS: &[&str] = &[PARSE, RULE_VERDICTS, EVOLUTION, MODULES, REVIEW, VACUITY];

/// The refusal while no solver was found to ask, which counts as the step failing.
const NO_SOLVER: &str = "a verdict for every rule: no solver was named to run, so this step can't run";
/// A bundle with a rule stops here for now, whose every rule is admitted: `checks/44-admission-no-modes` holds that no
/// run admits one while its record names a step not run.
const NEXT_STEP_MISSING: &str = "the evolution check against stored records: it has not landed, so this step can't run";
/// The refusal of a bundle naming modules, while their proofs and review have not landed.
const NO_MODULE_STEPS: &str =
    "the modules the spec names, each proved and built from its own source: this step has not landed, so a bundle naming modules is refused";
/// A bundle whose spec is not text is refused by what reads it, whatever that comes to.
const NOT_TEXT: &str = "parse and type-check into canonical IR: the spec is not UTF-8";
/// What a bundle file is to the one loader: one spec, with no module source until module review lands.
const THE_SPEC: &str = "spec.qnt";

/// A bundle's content hash, in hex.
pub fn bundle_hash(bundle: &[u8]) -> String {
    temper_ir::hash::bundle_hash(bundle)
}

/// These bytes through the one loader, which turns a skin into IR and runs only here and in the gate.
fn load_bytes(bundle: &str) -> Result<App, LoadRefusal> {
    let files = [BundleFile {
        path: THE_SPEC.to_string(),
        text: bundle.to_string(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings).map(|admitted| admitted.ir)
}

/// What the steps made of these bytes.
struct Judged {
    refused_at: Option<String>,
    rules: Vec<RuleVerdict>,
    bounds: Vec<String>,
    steps_not_run: Vec<String>,
}

impl Judged {
    /// Refused for this, at this step, which is the first of the steps not run.
    fn stopped_at(step: &str, why: String) -> Self {
        Judged {
            refused_at: Some(why),
            rules: Vec::new(),
            bounds: Vec::new(),
            steps_not_run: STEPS
                .iter()
                .skip_while(|listed| **listed != step)
                .map(ToString::to_string)
                .collect(),
        }
    }

    /// Past every step that can refuse it today: a first version with no rule and no module has nothing the rules'
    /// verdicts, the modules' proofs or their review could say. What has not run is named: the evolution check, which
    /// the proposal stands in for until it lands, and the vacuity and seed checks, which only add refusals.
    fn admitted_with_nothing_to_ask() -> Self {
        Judged {
            refused_at: None,
            rules: Vec::new(),
            bounds: Vec::new(),
            steps_not_run: [EVOLUTION, VACUITY].map(ToString::to_string).to_vec(),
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
            .skip_while(|step| **step != EVOLUTION)
            .map(ToString::to_string)
            .collect(),
    }
}

/// What comes after the first step: a rule needs the solvers, and without one this step can't run.
fn judge_loaded(app: &App, tools: Option<&Tools>) -> Judged {
    if !app.module_contracts.is_empty() {
        return Judged::stopped_at(MODULES, NO_MODULE_STEPS.to_string());
    }
    if app.rules.is_empty() {
        return Judged::admitted_with_nothing_to_ask();
    }
    match tools {
        Some(tools) => judge_every_rule(app, tools),
        None => Judged::stopped_at(RULE_VERDICTS, NO_SOLVER.to_string()),
    }
}

fn judge(bundle: &[u8], tools: Option<&Tools>) -> Judged {
    match core::str::from_utf8(bundle).map(load_bytes) {
        Err(_) => Judged::stopped_at(PARSE, NOT_TEXT.to_string()),
        Ok(Err(refusal)) => Judged::stopped_at(PARSE, format!("{PARSE}: {refusal:?}")),
        Ok(Ok(app)) => judge_loaded(&app, tools),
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

fn record_of(bundle: &[u8], judged: Judged, pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let list = |lines: &[&str]| lines.iter().map(ToString::to_string).collect();
    VerdictRecord {
        key: VerdictKey {
            bundle: bundle_hash(bundle),
            versions: THIS_RELEASE,
        },
        refused_at: judged.refused_at,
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
    }
}
