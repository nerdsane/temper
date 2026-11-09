//! The install gate's steps, in order (S-VERIFY-01), and the bundle's hash. Until a step's unit lands, the gate
//! admits nothing it can't check: a bundle with a rule is refused until the rules' verdicts land, and one naming
//! modules until module review does, while a new version over stored records is refused at its proposal, since this
//! reads no host state (S-VERIFY-07). A step that only adds refusals joins when it lands. Each step that lands takes
//! its place here, and the verdict's basis names every step not run.

use temper_check::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::verdict_record::{Basis, PinnedTool, RuleVerdict, THIS_RELEASE, VerdictKey, VerdictRecord};

const PARSE: &str = "parse and type-check into canonical IR";
const RULE_VERDICTS: &str = "a verdict for every rule";
const EVOLUTION: &str = "the evolution check against stored records";
const MODULES: &str = "the modules the spec names, each proved and built from its own source";
const REVIEW: &str = "module review";
const VACUITY: &str = "the vacuity and seed checks";

/// Every step, as S-VERIFY-01 lists them.
pub const STEPS: &[&str] = &[PARSE, RULE_VERDICTS, EVOLUTION, MODULES, REVIEW, VACUITY];

/// The refusal while the rules' verdicts have not landed, which every later step reads from.
const NO_RULE_VERDICT: &str = "a verdict for every rule: the verifier has not landed, so this step can't run";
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
    steps_not_run: Vec<String>,
}

impl Judged {
    /// Refused for this, at this step, which is the first of the steps not run.
    fn stopped_at(step: &str, why: String) -> Self {
        Judged {
            refused_at: Some(why),
            rules: Vec::new(),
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
            steps_not_run: [EVOLUTION, VACUITY].map(ToString::to_string).to_vec(),
        }
    }
}

fn judge_loaded(app: &App) -> Judged {
    if !app.rules.is_empty() {
        return Judged::stopped_at(RULE_VERDICTS, NO_RULE_VERDICT.to_string());
    }
    if !app.module_contracts.is_empty() {
        return Judged::stopped_at(MODULES, NO_MODULE_STEPS.to_string());
    }
    Judged::admitted_with_nothing_to_ask()
}

fn judge(bundle: &[u8]) -> Judged {
    match core::str::from_utf8(bundle).map(load_bytes) {
        Ok(Ok(app)) => judge_loaded(&app),
        Ok(Err(refusal)) => Judged::stopped_at(PARSE, format!("{PARSE}: {refusal:?}")),
        Err(_) => Judged::stopped_at(PARSE, NOT_TEXT.to_string()),
    }
}

/// The verdict on a bundle, from nothing but its bytes and the pinned tools. Nothing here reads a clock,
/// a variable or the machine, so anyone holding those gets this record, byte for byte (S-VERIFY-07).
pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let judged = judge(bundle);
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
            bounds: Vec::new(),
            steps_not_run: judged.steps_not_run,
        },
    }
}
