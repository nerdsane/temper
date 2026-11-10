//! The install gate's steps, in order (S-VERIFY-01), and the bundle's hash. Until a step's unit lands, the gate
//! admits nothing it can't check: a bundle naming modules is refused until module review lands, and a new version over
//! stored records is refused at its proposal, since this reads no host state (S-VERIFY-07), so the evolution check here
//! is the one for a first version, which compares nothing and says so. A step that only adds
//! refusals joins when it lands. Each step that lands takes its place here, and the verdict's basis names every step
//! not run.

//!
//! What a gate decides of a bundle with no tool is here, in the core, and what takes tools is `temper-admission`'s,
//! which hands this its rule step: so a run that names no solver reads as admission does, with nothing linked of it.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, RECURSION};
use temper_ir::verdict_record::{Basis, PinnedTool, RuleVerdict, THIS_RELEASE, VerdictKey, VerdictRecord};

use crate::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use crate::evolution::{NOT_CHECKED, compare};
use crate::loader::{Admitted, BundleFile, LoadRefusal, load};
use crate::loader_checks::Ceilings;
use crate::loader_checks::raising::a_move_that_raises;
use crate::sheet::{OffPathFindings, SheetFacts, policy_sheet};

pub const PARSE: &str = "parse and type-check into canonical IR";
pub const RULE_VERDICTS: &str = "a verdict for every rule";
pub const STORED_RECORDS: &str = "the evolution check against stored records";
pub const MODULES: &str = "the modules the spec names, each proved and built from its own source";
const REVIEW: &str = "module review";
pub const VACUITY: &str = "the vacuity and seed checks";

/// Every step, as S-VERIFY-01 lists them.
pub const STEPS: &[&str] = &[PARSE, RULE_VERDICTS, STORED_RECORDS, MODULES, REVIEW, VACUITY];

/// The refusal while no solver was found to ask, which counts as the step failing.
const NO_SOLVER: &str = "a verdict for every rule: no solver was named to run, so this step can't run";
/// The refusal of a bundle naming modules, while their proofs and review have not landed.
const NO_MODULE_STEPS: &str = "the modules the spec names, each proved and built from its own source: this step has not landed, so a bundle naming modules is refused";
/// A bundle whose spec is not text is refused by what reads it, whatever that comes to.
const NOT_TEXT: &str = "parse and type-check into canonical IR: the spec is not UTF-8";
/// What a bundle file is to the one loader: one spec, with no module source until module review lands.
const THE_SPEC: &str = "spec.qnt";
/// Why a bundle the loader took is refused all the same: nothing could serve it.
const NO_STORED_FORM: &str = "its IR has no canonical bytes for a node to serve";
/// What the evolution check compared for a first version, which is every bundle that reaches this gate today: a proposal
/// over a deployed pointer is refused at its route, `new_version_not_checked_yet`, before it gets here; no move commits
/// while the pointer names no bundle; and a deploy commits only from the parent its proposal named. So no record, timer
/// or intent of the app is stored, nothing is compared and no log position is read (S-EVOLVE-02, S-VERIFY-07). A version
/// over stored records keeps stopping at its route until the comparison lands.
pub const FIRST_VERSION_COMPARED: &str = "the evolution check against stored records: a first version, its proposal's parent none: compared with no earlier version, since a move commits only under a deployed pointer and a proposal over one is refused at its route, so no record, timer or intent is stored; read at no log position";

/// A bundle's content hash, in hex.
pub fn bundle_hash(bundle: &[u8]) -> String {
    temper_ir::hash::bundle_hash(bundle)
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
pub struct Judged {
    pub refused_at: Option<String>,
    pub rules: Vec<RuleVerdict>,
    pub bounds: Vec<String>,
    pub steps_not_run: Vec<String>,
    /// What the loader took, if it took these bytes, which its policy sheet is rendered from.
    pub admitted: Option<Admitted>,
}

impl Judged {
    /// Refused for this, at this step, which is the first of the steps not run.
    pub fn stopped_at(step: &str, why: String) -> Self {
        Judged {
            refused_at: Some(why),
            rules: Vec::new(),
            bounds: Vec::new(),
            steps_not_run: STEPS
                .iter()
                .skip_while(|listed| **listed != step)
                .map(ToString::to_string)
                .collect(),
            admitted: None,
        }
    }

    /// Past every step that can refuse it today: a first version with no rule and no module has nothing the rules'
    /// verdicts, the modules' proofs or their review could say, and its evolution check compared it with no earlier
    /// version. What has not run is named: the vacuity and seed checks, which only add refusals.
    fn admitted_with_nothing_to_ask() -> Self {
        Judged {
            refused_at: None,
            rules: Vec::new(),
            bounds: [FIRST_VERSION_COMPARED].map(ToString::to_string).to_vec(),
            steps_not_run: [VACUITY].map(ToString::to_string).to_vec(),
            admitted: None,
        }
    }

    /// Past the rules' step with every rule admitted, and past the evolution check after it, for a first version, with
    /// what that compared. What has not run is named: the vacuity and seed checks, which Sesh lets a first version with
    /// rules and no modules be admitted without while they have not landed (decision 115).
    pub fn past_the_rules(rules: Vec<RuleVerdict>, mut bounds: Vec<String>) -> Self {
        bounds.push(FIRST_VERSION_COMPARED.to_string());
        Judged {
            refused_at: None,
            rules,
            bounds,
            steps_not_run: [VACUITY].map(ToString::to_string).to_vec(),
            admitted: None,
        }
    }
}

/// What the last step, the vacuity and seed checks (S-VERIFY-10), made of an app the steps before it passed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastStep {
    /// Why it refuses the bundle, if it does.
    pub refused: Option<String>,
    /// What it ran and found, for the verdict's basis, each a line with no line's end in it.
    pub bounds: Vec<String>,
    /// Every part of it ran, the seeds included. Until then the basis names the step as not run.
    pub whole: bool,
}

impl LastStep {
    /// Nothing of it ran, as when no tool it needs was named.
    pub fn not_run() -> Self {
        Self::default()
    }
}

/// These steps, but the one named.
fn all_but(steps: Vec<String>, gone: &str) -> Vec<String> {
    steps.into_iter().filter(|step| step != gone).collect()
}

/// A bundle past every step before the last, with what the last made of it.
fn after_the_last(mut judged: Judged, last: LastStep) -> Judged {
    judged.bounds.extend(last.bounds);
    if last.refused.is_some() || last.whole {
        judged.steps_not_run = all_but(judged.steps_not_run, VACUITY);
    }
    if let Some(why) = last.refused {
        judged.refused_at = Some(format!("{VACUITY}: {why}"));
    }
    judged
}

/// What comes after the first step, with what gives a bundle's rules their verdicts and what runs the last step.
fn judge_loaded(app: &App, rule_step: impl FnOnce(&App) -> Judged, last_step: impl FnOnce(&App) -> LastStep) -> Judged {
    if let Some(raises) = a_move_that_raises(app) {
        return Judged::stopped_at(RULE_VERDICTS, format!("{RULE_VERDICTS}: the raising proof: {raises:?}"));
    }
    if !app.module_contracts.is_empty() {
        return Judged::stopped_at(MODULES, NO_MODULE_STEPS.to_string());
    }
    let judged = if app.rules.is_empty() {
        Judged::admitted_with_nothing_to_ask()
    } else {
        rule_step(app)
    };
    if judged.refused_at.is_some() {
        return judged;
    }
    after_the_last(judged, last_step(app))
}

/// The version a proposal replaces, as its deploy left it: its IR and its hash, which a converter names.
pub struct Parent<'a> {
    pub app: &'a App,
    pub hash: &'a [u8],
}

/// Why a version whose records strand is refused, though S-EVOLVE-02 sends such records to Quarantine: no pass after
/// a deploy sends them there yet, and a record left in a state its version does not hold is the silent strand this
/// step is for (L2-167).
const STRANDS_REFUSED: &str = "no pass after a deploy sends a stranded record to Quarantine yet, so a version whose stored records would strand is refused";

/// Why a version whose rules differ from its parent's is refused: whether a new rule holds of every state the old
/// version allows takes the prover over both versions, which has not landed, and a step that can't run fails.
const RULES_CHANGED: &str = "a rule that is new or changed in this version would have to hold of every state the old version allows, which takes the prover over both versions, and that has not landed";

/// The evolution check of this version against the one it replaces (S-EVOLVE-02): what it compared, or why it refuses,
/// each line naming the record type, which part of the strand definition it fails and what would fix it (S-EVOLVE-13).
pub fn compared_with(app: &App, parent: &Parent<'_>) -> Result<Vec<String>, String> {
    let compared = compare(parent.app, app, parent.hash);
    let mut said: Vec<String> = compared.refused.iter().map(|refused| refused.says()).collect();
    if !compared.strands.is_empty() {
        said.push(STRANDS_REFUSED.to_string());
        said.extend(compared.strands.iter().map(|strand| strand.says()));
    }
    if app.rules != parent.app.rules {
        said.push(RULES_CHANGED.to_string());
    }
    if !said.is_empty() {
        return Err(format!("{STORED_RECORDS}: {}", said.join("; ")));
    }
    let parent_hash = parent.hash.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    Ok(alloc::vec![format!(
        "{STORED_RECORDS}: compared with the version of hash {parent_hash}: every status, field, timer and action its records, timers and intents can hold is this version's, no type changes its group or gains a unique key, and its rules are the old version's, which every stored state already met; not checked: {NOT_CHECKED}"
    )])
}

/// What the gate makes of these bytes, given its rule step and its last step.
pub fn judge(
    bundle: &[u8],
    rule_step: impl FnOnce(&App) -> Judged,
    last_step: impl FnOnce(&App) -> LastStep,
) -> Judged {
    match core::str::from_utf8(bundle).map(load_bytes) {
        Err(_) => Judged::stopped_at(PARSE, NOT_TEXT.to_string()),
        Ok(Err(refusal)) => {
            let instead = refusal
                .instead()
                .map(|instead| format!(": instead, {instead}"))
                .unwrap_or_default();
            Judged::stopped_at(PARSE, format!("{PARSE}: {refusal:?}{instead}"))
        }
        Ok(Ok(admitted)) => {
            let judged = judge_loaded(&admitted.ir, rule_step, last_step);
            Judged {
                admitted: Some(admitted),
                ..judged
            }
        }
    }
}

/// The verdict on a bundle from nothing but its bytes, with no solver named: past its first step a rule stops this, a
/// step that can't run counting as failed.
pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let judged = judge(
        bundle,
        |_| Judged::stopped_at(RULE_VERDICTS, NO_SOLVER.to_string()),
        |_| LastStep::not_run(),
    );
    verdict_record_of(bundle, judged, pinned_tools)
}

/// The record of what the gate made of a bundle, with the policy sheet of one the loader took (S-POLICY-08), which shows
/// every verdict and what it rests on. No check off the admission path has run on a bundle still here. It reads no
/// clock, variable or machine.
pub fn verdict_record_of(bundle: &[u8], judged: Judged, pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let list = |lines: &[&str]| lines.iter().map(ToString::to_string).collect();
    let mut record = VerdictRecord {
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
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        modules: Vec::new(),
    };
    if let Some(admitted) = &judged.admitted {
        let sheet = policy_sheet(&SheetFacts {
            app: &admitted.ir,
            templates: &admitted.templates,
            record: &record,
            off_path: &OffPathFindings::default(),
        });
        record.sheet = sheet.lines();
        record.published = sheet.published_lines();
        if record.is_admitting() {
            let depth = || DepthLeft::of(RECURSION);
            match value_to_ir_bytes(&admitted.ir, depth(), depth()) {
                Ok(stored) => record.stored = Some(stored.as_slice().to_vec()),
                Err(why) => record.refused_at = Some(format!("{PARSE}: {NO_STORED_FORM}: {why:?}")),
            }
        }
    }
    record
}
