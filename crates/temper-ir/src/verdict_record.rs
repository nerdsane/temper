//! What admission journals and a serving node reads (C-15). They are two programs built from this one crate,
//! so across them "this bundle was admitted" is a record. This file reads one and says one's text, and only
//! `temper-admission` writes one to the store.
//!
//! A record is lines of text: one word and its value. Its last line says it is whole, and nothing in it
//! depends on when or where it was made, so one set of inputs gives one set of bytes (S-VERIFY-07).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::hash::{bytes_of_hex, hex_of};
use crate::limits::{CALIBRATION_VERSION, PROOF_CHECKER_VERSION, VERIFIER_VERSION};
use crate::values::OpaqueId;

/// The versions a verdict is keyed by, beside the bundle's hash. A pinned solver is not one: a solver only
/// proposes and a stored proof still stands, so the solver set goes in the basis (S-EVOLVE-12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Versions {
    pub kernel: u64,
    pub verifier: u64,
    pub proof_checker: u64,
    pub reviewer: u64,
    /// The version of B-04's budget, which is calibrated once.
    pub calibration: u64,
}

/// This release's versions. A serving node links no verifier, so it reads here what admission is keyed by.
/// Moving any of them but the reviewer's re-admits every app in the background (S-EVOLVE-12). The
/// reviewer's is 0 until module review lands, and until then a bundle naming modules is refused.
pub const THIS_RELEASE: Versions = Versions {
    kernel: 1,
    verifier: VERIFIER_VERSION.value().0,
    proof_checker: PROOF_CHECKER_VERSION.value().0,
    reviewer: 0,
    calibration: CALIBRATION_VERSION.value().0,
};

/// The hash of this release's rule table. Admission won't run unless it is its checker's, so a table that
/// changes can't keep the old key: move `proof_checker` with this.
pub const PROOF_CHECKER_TABLE: &str = "363e1314370811d4779b3235f60ddb65f7e7cf2c2d549899ee579cf5a389122b";

/// The hash of B-04's work limits as `limits.rs` holds them, as the admission check takes it. A verdict's key
/// names the budget it was worked out under, so values that change can't keep the old key: move `calibration`
/// with this.
pub const CALIBRATED_VALUES: &str = "8fc18c4bef0932dd1767b00939396a606ca8222956f6077931377a470358ab6f";

/// What a verdict is held under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerdictKey {
    /// The bundle's content hash, in hex.
    pub bundle: String,
    pub versions: Versions,
}

impl VerdictKey {
    /// The name of its file in the store, under the directory named for its bundle.
    pub fn file_name(&self) -> String {
        let Versions {
            kernel,
            verifier,
            proof_checker,
            reviewer,
            calibration,
        } = self.versions;
        format!("{kernel}-{verifier}-{proof_checker}-{reviewer}-{calibration}.verdict")
    }
}

/// One rule's verdict (S-VERIFY-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleOutcome {
    Proven,
    RuntimeEnforced,
    RejectedFalse,
    RejectedNeedsCoordination,
    RejectedNotYetProven,
}

impl RuleOutcome {
    /// How a record says it.
    pub fn word(self) -> &'static str {
        match self {
            RuleOutcome::Proven => "proven",
            RuleOutcome::RuntimeEnforced => "runtime-enforced",
            RuleOutcome::RejectedFalse => "rejected-false",
            RuleOutcome::RejectedNeedsCoordination => "rejected-needs-coordination",
            RuleOutcome::RejectedNotYetProven => "rejected-not-yet-proven",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word {
            "proven" => Some(RuleOutcome::Proven),
            "runtime-enforced" => Some(RuleOutcome::RuntimeEnforced),
            "rejected-false" => Some(RuleOutcome::RejectedFalse),
            "rejected-needs-coordination" => Some(RuleOutcome::RejectedNeedsCoordination),
            "rejected-not-yet-proven" => Some(RuleOutcome::RejectedNotYetProven),
            _ => None,
        }
    }

    pub fn is_rejected(self) -> bool {
        match self {
            RuleOutcome::Proven | RuleOutcome::RuntimeEnforced => false,
            RuleOutcome::RejectedFalse | RuleOutcome::RejectedNeedsCoordination | RuleOutcome::RejectedNotYetProven => {
                true
            }
        }
    }
}

/// A rule and its verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleVerdict {
    pub rule: String,
    pub outcome: RuleOutcome,
}

/// A tool the verdict was made with: the pinned solver set and toolchain (S-VERIFY-07).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedTool {
    pub name: String,
    pub version: String,
    pub sha256: String,
}

/// One actor's log, and the position of it the evolution check read (S-VERIFY-07).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogPosition {
    pub actor: OpaqueId,
    pub position: u64,
}

impl LogPosition {
    /// A log position from a record's `<actor> <position>`. An actor's name is one word, and a record holds no
    /// other, so anything else here is no position.
    fn read(value: &str) -> Option<LogPosition> {
        let (actor, position) = value.split_once(' ')?;
        Some(LogPosition {
            actor: OpaqueId::parse(actor).ok()?,
            position: position.parse().ok()?,
        })
    }
}

/// What a verdict rests on (S-VERIFY-03, S-VERIFY-01).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Basis {
    pub pinned_tools: Vec<PinnedTool>,
    pub trusted_base: Vec<String>,
    pub not_yet_proven: Vec<String>,
    pub kernel_facts: Vec<String>,
    pub bounds: Vec<String>,
    pub steps_not_run: Vec<String>,
}

/// One journaled verdict on a whole bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerdictRecord {
    pub key: VerdictKey,
    /// The gate step that refused the bundle, if one did, and why.
    pub refused_at: Option<String>,
    pub rules: Vec<RuleVerdict>,
    /// What the evolution result also depends on: one position per actor it read.
    pub log_positions: Vec<LogPosition>,
    pub basis: Basis,
    /// The app's policy sheet (S-POLICY-08), line by line, as admission rendered it from the bundle's IR. A bundle the
    /// loader refused has none.
    pub sheet: Vec<String>,
    /// What anyone holding the app's id may read of its sheet: each action it publishes, with its shape (S-TENANT-02).
    pub published: Vec<String>,
    /// What this verdict admits, as the IR's canonical bytes of the one loader's `App`, which is what a node decodes and
    /// serves, so it serves only what a verdict named (S-EVOLVE-08). A verdict that admits nothing has none.
    pub stored: Option<Vec<u8>>,
    /// What this verdict lets a node run of each module, by the hash of what admission compiled, so a node loads nothing
    /// else (C-15). Each is `<the module's name> <that hash, in hex>`.
    pub modules: Vec<String>,
}

/// `value` from `<word> <value>`.
fn value_of<'a>(line: Option<&'a str>, word: &str) -> Option<&'a str> {
    line?.strip_prefix(word)?.strip_prefix(' ')
}

fn version_of(line: Option<&str>, word: &str) -> Option<u64> {
    value_of(line, word)?.parse().ok()
}

/// Why a record has no text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoText {
    /// A value would break a record's one-line-per-value form.
    NotOneLine { value: String },
    /// An actor's name would break a log position's `<actor> <position>` form.
    NotOneWord { value: String },
}

/// `<word> <value>` as one line of a record, which has no way to hold a newline.
fn line(text: &mut String, word: &str, value: &str) -> Result<(), NoText> {
    if value.contains('\n') {
        return Err(NoText::NotOneLine {
            value: value.to_string(),
        });
    }
    text.push_str(word);
    text.push(' ');
    text.push_str(value);
    text.push('\n');
    Ok(())
}

impl VerdictRecord {
    /// A record's text. Its fields' order is fixed, and it holds nothing but them, so one record has one text.
    pub fn text(&self) -> Result<String, NoText> {
        let mut text = String::from("temper-verdict\n");
        let versions = &self.key.versions;
        line(&mut text, "bundle", &self.key.bundle)?;
        line(&mut text, "kernel", &versions.kernel.to_string())?;
        line(&mut text, "verifier", &versions.verifier.to_string())?;
        line(&mut text, "proof-checker", &versions.proof_checker.to_string())?;
        line(&mut text, "reviewer", &versions.reviewer.to_string())?;
        line(&mut text, "budget", &versions.calibration.to_string())?;
        if let Some(step) = &self.refused_at {
            line(&mut text, "refused-at", step)?;
        }
        for rule in &self.rules {
            line(&mut text, "rule", &format!("{} {}", rule.rule, rule.outcome.word()))?;
        }
        for read in &self.log_positions {
            let actor = read.actor.to_string();
            if actor.contains(' ') {
                return Err(NoText::NotOneWord { value: actor });
            }
            line(&mut text, "log-position", &format!("{} {}", read.actor, read.position))?;
        }
        let basis = &self.basis;
        for tool in &basis.pinned_tools {
            line(
                &mut text,
                "tool",
                &format!("{} {} {}", tool.name, tool.version, tool.sha256),
            )?;
        }
        let lists = [
            ("trusted-base", &basis.trusted_base),
            ("not-yet-proven", &basis.not_yet_proven),
            ("kernel-fact", &basis.kernel_facts),
            ("bound", &basis.bounds),
            ("step-not-run", &basis.steps_not_run),
            ("sheet", &self.sheet),
            ("published", &self.published),
            ("module", &self.modules),
        ];
        for (word, values) in lists {
            for value in values {
                line(&mut text, word, value)?;
            }
        }
        if let Some(stored) = &self.stored {
            line(&mut text, "stored", &hex_of(stored))?;
        }
        text.push_str("end\n");
        Ok(text)
    }

    /// Whether this verdict lets a bundle be served: no gate step refused it and no rule is rejected.
    pub fn is_admitting(&self) -> bool {
        self.refused_at.is_none() && !self.rules.iter().any(|rule| rule.outcome.is_rejected())
    }

    /// The rules this verdict rejected.
    pub fn rejected_rules(&self) -> Vec<String> {
        let rejected = self.rules.iter().filter(|rule| rule.outcome.is_rejected());
        rejected.map(|rule| rule.rule.clone()).collect()
    }

    /// The record this text is, or nothing if it is any less: a record cut short, one that names less than its
    /// whole key, or one whose basis leaves out what each verdict carries (S-VERIFY-03): the solver set it rests
    /// on, what of C-12's trusted base it rests on and what C-12 has not yet proven. Serve links neither list, so
    /// it can only hold that each is there. While C-12 has anything left to prove, a record with none has lost it.
    /// A verdict on no rule asked no solver, so it has no solver set to leave out.
    pub fn read(text: &str) -> Option<VerdictRecord> {
        let mut lines = text.lines();
        if lines.next()? != "temper-verdict" {
            return None;
        }
        let bundle = value_of(lines.next(), "bundle")?.to_string();
        let versions = Versions {
            kernel: version_of(lines.next(), "kernel")?,
            verifier: version_of(lines.next(), "verifier")?,
            proof_checker: version_of(lines.next(), "proof-checker")?,
            reviewer: version_of(lines.next(), "reviewer")?,
            calibration: version_of(lines.next(), "budget")?,
        };
        let mut record = VerdictRecord {
            key: VerdictKey { bundle, versions },
            refused_at: None,
            rules: Vec::new(),
            log_positions: Vec::new(),
            basis: Basis::default(),
            sheet: Vec::new(),
            published: Vec::new(),
            stored: None,
            modules: Vec::new(),
        };
        let mut whole = false;
        for line in lines {
            if whole {
                return None;
            }
            if line == "end" {
                whole = true;
                continue;
            }
            let (word, value) = line.split_once(' ')?;
            let basis = &mut record.basis;
            match word {
                "refused-at" => record.refused_at = Some(value.to_string()),
                "rule" => {
                    let (rule, outcome) = value.split_once(' ')?;
                    record.rules.push(RuleVerdict {
                        rule: rule.to_string(),
                        outcome: RuleOutcome::from_word(outcome)?,
                    });
                }
                "log-position" => record.log_positions.push(LogPosition::read(value)?),
                "tool" => {
                    let mut parts = value.split(' ');
                    basis.pinned_tools.push(PinnedTool {
                        name: parts.next()?.to_string(),
                        version: parts.next()?.to_string(),
                        sha256: parts.next()?.to_string(),
                    });
                }
                "trusted-base" => basis.trusted_base.push(value.to_string()),
                "not-yet-proven" => basis.not_yet_proven.push(value.to_string()),
                "kernel-fact" => basis.kernel_facts.push(value.to_string()),
                "bound" => basis.bounds.push(value.to_string()),
                "step-not-run" => basis.steps_not_run.push(value.to_string()),
                "sheet" => record.sheet.push(value.to_string()),
                "published" => record.published.push(value.to_string()),
                "module" => record.modules.push(value.to_string()),
                "stored" => record.stored = Some(bytes_of_hex(value)?),
                _ => return None,
            }
        }
        let basis = &record.basis;
        let names_its_tools = !basis.pinned_tools.is_empty() || record.rules.is_empty();
        let has_basis = names_its_tools && !basis.trusted_base.is_empty() && !basis.not_yet_proven.is_empty();
        (whole && has_basis).then_some(record)
    }
}
