//! What admission journals and a serving node reads (C-15). They are two programs built from this one crate,
//! so across them "this bundle was admitted" is a record. This file reads one and says one's text, and only
//! `temper-admission` writes one to the store.
//!
//! A record is lines of text: one word and its value. Its last line says it is whole, and nothing in it
//! depends on when or where it was made, so one set of inputs gives one set of bytes (S-VERIFY-07).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::hash::{Hash, bytes_of_hex, hex_of};
use crate::limits::{Amount, CALIBRATION_VERSION, DECIDING_TEXT, PROOF_CHECKER_VERSION, VERIFIER_VERSION};
use crate::values::OpaqueId;

/*~ data { ~*/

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

/*~ } ~*/

/// This release's versions. A serving node links no verifier, so it reads here what admission is keyed by.
/// Moving any of them but the reviewer's re-admits every app in the background (S-EVOLVE-12). The reviewer's says
/// which review contract this release speaks, and each answer also keeps the version of the reviewer that gave it.
pub const THIS_RELEASE: Versions = Versions {
    kernel: 1,
    verifier: VERIFIER_VERSION.value().0,
    proof_checker: PROOF_CHECKER_VERSION.value().0,
    reviewer: 0,
    calibration: CALIBRATION_VERSION.value().0,
};

/// The hash of this release's rule table. Admission won't run unless it is its checker's, so a table that
/// changes can't keep the old key: move `proof_checker` with this.
pub const PROOF_CHECKER_TABLE: &str = "f33762a5aa882d9f7ee9f7c12ad861b27615ecc388556cec0776d38ade5e4e96";

/// The hash of B-04's work limits as `limits.rs` holds them, as the admission check takes it. A verdict's key
/// names the budget it was worked out under, so values that change can't keep the old key: move `calibration`
/// with this.
pub const CALIBRATED_VALUES: &str = "8fc18c4bef0932dd1767b00939396a606ca8222956f6077931377a470358ab6f";

/// The install checks' step comparing a version with its predecessor (S-VERIFY-01, S-EVOLVE-02), as a verdict names it.
pub const STORED_RECORDS: &str = "the evolution check against stored records";

/// How the comparison's line in a verdict's basis, or its refusal, opens, then the version's hash in hex and a colon: for
/// a person to read. What a node reads of it is the record's own `compared_with`.
pub const COMPARED_WITH: &str = "the evolution check against stored records: compared with the version of hash ";

/// How the name of every verdict's file in the store ends.
pub const VERDICT_FILE_ENDING: &str = ".verdict";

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
        format!("{kernel}-{verifier}-{proof_checker}-{reviewer}-{calibration}{VERDICT_FILE_ENDING}")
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

/// What a reviewer answered of one module (S-VERIFY-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewAnswer {
    Pass,
    /// Final for its proposal, with the reasons that go back to the proposer.
    Reject {
        reasons: Vec<String>,
    },
}

/// One answer as admission's verdict record keeps it, so replay and background re-admission never ask again, whichever
/// reviewer version is configured (S-VERIFY-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredReview {
    /// The module's name in its contract.
    pub module: String,
    /// The hash of what the reviewer was given, in hex.
    pub input_hash: String,
    /// The version of the reviewer that answered: for Jev, its model and question-set versions.
    pub reviewer: String,
    pub answer: ReviewAnswer,
}

/// Why the review step refused a bundle, as a type (S-VERIFY-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewRefusal {
    /// The configured reviewer rejected this module.
    Rejected { module: String },
    /// No reviewer is configured, and a bundle with modules needs one.
    NoReviewerConfigured,
    /// The configured reviewer gave no answer on this module.
    ReviewerNotReachable { module: String },
}

impl StoredReview {
    /// `<module> <input hash> <reviewer> pass`, or `reject` and its reasons, as one record line holds it. A reviewer's
    /// version and reasons are its own text, which may hold anything, so they go in hex.
    fn value(&self) -> Result<String, NoText> {
        for word in [&self.module, &self.input_hash] {
            if word.is_empty() || word.contains(' ') {
                return Err(NoText::NotOneWord { value: word.clone() });
            }
        }
        let reviewer = hex_of(self.reviewer.as_bytes());
        let mut value = format!("{} {} {reviewer} ", self.module, self.input_hash);
        match &self.answer {
            ReviewAnswer::Pass => value.push_str(PASS),
            ReviewAnswer::Reject { reasons } => {
                value.push_str(REJECT);
                for reason in reasons {
                    value.push(' ');
                    value.push_str(&hex_of(reason.as_bytes()));
                }
            }
        }
        Ok(value)
    }

    fn read(value: &str) -> Option<StoredReview> {
        let text_of = |hex: &str| String::from_utf8(bytes_of_hex(hex)?).ok();
        let mut words = value.split(' ');
        let module = words.next()?.to_string();
        let input_hash = words.next()?.to_string();
        let reviewer = text_of(words.next()?)?;
        let answer = match words.next()? {
            PASS => ReviewAnswer::Pass,
            REJECT => ReviewAnswer::Reject {
                reasons: words.by_ref().map(text_of).collect::<Option<_>>()?,
            },
            _ => return None,
        };
        words.next().is_none().then_some(StoredReview {
            module,
            input_hash,
            reviewer,
            answer,
        })
    }
}

impl ReviewRefusal {
    fn value(&self) -> Result<String, NoText> {
        let named = |word: &str, module: &str| {
            if module.is_empty() || module.contains(' ') {
                return Err(NoText::NotOneWord {
                    value: module.to_string(),
                });
            }
            Ok(format!("{word} {module}"))
        };
        match self {
            ReviewRefusal::Rejected { module } => named(REJECTED, module),
            ReviewRefusal::NoReviewerConfigured => Ok(NO_REVIEWER.to_string()),
            ReviewRefusal::ReviewerNotReachable { module } => named(NOT_REACHABLE, module),
        }
    }

    fn read(value: &str) -> Option<ReviewRefusal> {
        match value.split_once(' ') {
            None if value == NO_REVIEWER => Some(ReviewRefusal::NoReviewerConfigured),
            Some((REJECTED, module)) if !module.contains(' ') => Some(ReviewRefusal::Rejected {
                module: module.to_string(),
            }),
            Some((NOT_REACHABLE, module)) if !module.contains(' ') => Some(ReviewRefusal::ReviewerNotReachable {
                module: module.to_string(),
            }),
            _ => None,
        }
    }
}

/// How a record says a review's answer and why the step refused.
const PASS: &str = "pass";
const REJECT: &str = "reject";
const REJECTED: &str = "rejected";
const NO_REVIEWER: &str = "no-reviewer-configured";
const NOT_REACHABLE: &str = "reviewer-not-reachable";

/// What the review step made of a bundle's modules (S-VERIFY-08).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleReviews {
    /// Each answer a reviewer gave, under its version and the input hash.
    pub answers: Vec<StoredReview>,
    pub refused: Option<ReviewRefusal>,
}

/// One journaled verdict on a whole bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerdictRecord {
    pub key: VerdictKey,
    /// The install checks' step that refused the bundle, if one did, and why.
    pub refused_at: Option<String>,
    pub rules: Vec<RuleVerdict>,
    /// What the evolution result also depends on: one position per actor it read.
    pub log_positions: Vec<LogPosition>,
    /// The version the evolution check compared the bundle with, by its hash in hex, the one its `parent` file names:
    /// none for a first version, or for a bundle refused before that step ran (S-EVOLVE-02, S-EVOLVE-03).
    pub compared_with: Option<String>,
    pub basis: Basis,
    /// The app's policy sheet (S-POLICY-08), line by line, as admission rendered it from the bundle's IR. A bundle the
    /// loader refused has none.
    pub sheet: Vec<String>,
    /// What anyone holding the app's id may read of its sheet: each action it publishes, with its shape (S-TENANT-02).
    pub published: Vec<String>,
    /// What this verdict admits, as the IR's canonical bytes of the one loader's `App`, which is what a node decodes and
    /// serves, so it serves only what a verdict named (S-EVOLVE-08). A verdict that admits nothing has none.
    pub stored: Option<Vec<u8>>,
    /// What the review step made of the bundle's modules (S-VERIFY-08).
    pub review: ModuleReviews,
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
    /// What the evolution step said of the version this was compared with, for a person to read: each line of its basis
    /// that opens with `COMPARED_WITH` and that version's hash. Only these lines: a line of how a seed ran is admission's
    /// seed program's, which no node reads (checks/85-suite-verdicts-are-admissions).
    pub fn compared_with_lines<'a>(&'a self, parent: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.basis.bounds.iter().map(String::as_str).filter(move |line| {
            line.strip_prefix(COMPARED_WITH)
                .is_some_and(|rest| rest.starts_with(parent))
        })
    }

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
        if let Some(parent) = &self.compared_with {
            line(&mut text, "compared-with", parent)?;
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
        for answer in &self.review.answers {
            line(&mut text, "review-answer", &answer.value()?)?;
        }
        if let Some(refused) = &self.review.refused {
            line(&mut text, "review-refused", &refused.value()?)?;
        }
        text.push_str("end\n");
        Ok(text)
    }

    /// Why the bundle is refused, if it is, by the first thing that refused it: the step of the install checks that
    /// refused it, or else the first rule it rejected, by its name and its outcome. A review's refusal is its own
    /// (`review`), and a verdict that admits says none.
    #[must_use]
    pub fn refusal(&self) -> Option<String> {
        self.refused_at.clone().or_else(|| {
            let rejected = self.rules.iter().find(|rule| rule.outcome.is_rejected())?;
            Some(format!("rule {} {}", rejected.rule, rejected.outcome.word()))
        })
    }

    /// What an admission's end is decided on, and nothing else, in a text whose size its making bounds: its key, why
    /// it was refused ([`Self::refusal`], a rejected rule by its name there), the version it was compared with, what
    /// it rests on, and its review's refusal, each text past [`DECIDING_TEXT`] cut to its start with the sha256 and
    /// length of the whole. It holds no rule lines, so it names no tools (`read` takes a record with no rules and no
    /// tools, as a verdict on no rule asked no solver), and none of the seed program's lines, which no production
    /// crate reads by name (checks/85-suite-verdicts-are-admissions). A control actor decides the end of an admission
    /// on these alone ([`Self::is_admitting`] under its key, C-15), so this is what its request carries, and the
    /// request stays within a few kilobytes however large the app or its refusal (one ported app's whole verdict was 37
    /// MB, past the 4 MB a message may hold, and an evolution step's refusal of many field changes can be as long).
    /// The whole record stays in the admission store, where every node that serves the bundle reads it, and the
    /// caller of the admission is told its whole refusal.
    #[must_use]
    pub fn deciding(&self) -> Self {
        let module = |module: &String| cut_word(module);
        let review = self.review.refused.as_ref().map(|refused| match refused {
            ReviewRefusal::Rejected { module: name } => ReviewRefusal::Rejected { module: module(name) },
            ReviewRefusal::NoReviewerConfigured => ReviewRefusal::NoReviewerConfigured,
            ReviewRefusal::ReviewerNotReachable { module: name } => {
                ReviewRefusal::ReviewerNotReachable { module: module(name) }
            }
        });
        let all = |values: &[String]| -> Vec<String> {
            if values.is_empty() {
                Vec::new()
            } else {
                alloc::vec![cut(&values.join("; "))]
            }
        };
        Self {
            key: self.key.clone(),
            refused_at: self.refusal().as_deref().map(cut),
            rules: Vec::new(),
            log_positions: Vec::new(),
            compared_with: self.compared_with.clone(),
            basis: Basis {
                trusted_base: all(&self.basis.trusted_base),
                not_yet_proven: all(&self.basis.not_yet_proven),
                ..Basis::default()
            },
            sheet: Vec::new(),
            published: Vec::new(),
            stored: None,
            review: ModuleReviews {
                answers: Vec::new(),
                refused: review,
            },
            modules: Vec::new(),
        }
    }

    /// Whether this verdict lets a bundle be served: no step of the install checks refused it, its review refused
    /// nothing and no rule is rejected. One it holds back ([`Self::holds`]) is served only once the pointer names it,
    /// which it does only after each hold is answered, as the app's control actor decides.
    pub fn is_admitting(&self) -> bool {
        self.refused_at.is_none()
            && self.review.refused.is_none()
            && !self.rules.iter().any(|rule| rule.outcome.is_rejected())
    }

    /// The rules this verdict rejected.
    pub fn rejected_rules(&self) -> Vec<String> {
        let rejected = self.rules.iter().filter(|rule| rule.outcome.is_rejected());
        rejected.map(|rule| rule.rule.clone()).collect()
    }

    /// Whether this verdict judged its bundle as a version over this one, by its hash in hex, empty for none
    /// (S-EVOLVE-03): it compared the bundle with that version, or it is a first version's and there is none, or it
    /// refused the bundle before the comparison ran, which no version it replaces changes. Any other verdict is not this
    /// proposal's, and admits nothing for it.
    pub fn is_over(&self, parent: &str) -> bool {
        match self.compared_with.as_deref() {
            Some(compared) => compared == parent,
            None if parent.is_empty() => true,
            None => !self.is_admitting() && self.basis.steps_not_run.iter().any(|step| step == STORED_RECORDS),
        }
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
            compared_with: None,
            basis: Basis::default(),
            sheet: Vec::new(),
            published: Vec::new(),
            stored: None,
            review: ModuleReviews::default(),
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
                "compared-with" => {
                    Hash::of_hex(value)?;
                    record.compared_with = Some(value.to_string());
                }
                // A verdict journaled before 28 Nov that held its version for the app's approver (the hold S-EVOLVE-06 dropped on
                // 27 Nov): the version it judges is admitted as any valid version is now, and a bundle its approver
                // answered was deployed under it, so a node must still load it. Nothing writes this line any more.
                "held-for" if value == "approver" => {}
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
                "review-answer" => record.review.answers.push(StoredReview::read(value)?),
                "review-refused" => record.review.refused = Some(ReviewRefusal::read(value)?),
                _ => return None,
            }
        }
        let basis = &record.basis;
        let names_its_tools = !basis.pinned_tools.is_empty() || record.rules.is_empty();
        let has_basis = names_its_tools && !basis.trusted_base.is_empty() && !basis.not_yet_proven.is_empty();
        (whole && has_basis).then_some(record)
    }

    /// Each action the vacuity search showed neither enabled nor dead, by its label, from the basis lines
    /// [`not_shown_line`] wrote, or the first such line that does not read as one.
    pub fn not_shown(&self) -> Result<Vec<String>, BadVacuityLine> {
        let mut found = Vec::new();
        for line in &self.basis.bounds {
            if let Some(rest) = line.strip_prefix(NOT_SHOWN) {
                if rest.is_empty() {
                    return Err(BadVacuityLine { line: line.clone() });
                }
                found.push(rest.to_string());
            }
        }
        Ok(found)
    }

    /// Each action whose inputs had more assignments than its search's budget, from the basis lines [`skipped_line`]
    /// wrote, or the first such line that does not read as one.
    pub fn skipped(&self) -> Result<Vec<SkippedAction>, BadVacuityLine> {
        let mut found = Vec::new();
        for line in &self.basis.bounds {
            if let Some(rest) = line.strip_prefix(SKIPPED) {
                let Some((action, count)) = rest.rsplit_once(' ') else {
                    return Err(BadVacuityLine { line: line.clone() });
                };
                if action.is_empty() {
                    return Err(BadVacuityLine { line: line.clone() });
                }
                let assignments = if count == UNCOUNTABLE {
                    None
                } else {
                    let Ok(parsed) = count.parse() else {
                        return Err(BadVacuityLine { line: line.clone() });
                    };
                    Some(parsed)
                };
                found.push(SkippedAction {
                    action: action.to_string(),
                    assignments,
                });
            }
        }
        Ok(found)
    }
}

/// How a basis line naming an action the vacuity search showed neither enabled nor dead opens, then its label. Only
/// [`not_shown_line`] writes one and only [`VerdictRecord::not_shown`] reads one.
const NOT_SHOWN: &str = "vacuity: not-shown ";

/// How a basis line naming an action whose inputs were past its search's budget opens, then its label and how many
/// assignments its inputs have ([`UNCOUNTABLE`] past 64 bits). Only [`skipped_line`] writes one and only
/// [`VerdictRecord::skipped`] reads one.
const SKIPPED: &str = "vacuity: skipped ";

/// A count of assignments past what 64 bits hold.
const UNCOUNTABLE: &str = "uncountable";

/// An action whose inputs had more assignments than its search's budget, so the search left them out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedAction {
    pub action: String,
    /// How many, or none past what 64 bits count.
    pub assignments: Option<u64>,
}

/// A basis line that opens as a vacuity list's line but does not read as one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadVacuityLine {
    pub line: String,
}

/// The basis line naming this action as not shown enabled or dead.
#[must_use]
pub fn not_shown_line(action: &str) -> String {
    format!("{NOT_SHOWN}{action}")
}

/// The basis line naming this action as skipped over its search's budget.
#[must_use]
pub fn skipped_line(skipped: &SkippedAction) -> String {
    match skipped.assignments {
        Some(count) => format!("{SKIPPED}{} {count}", skipped.action),
        None => format!("{SKIPPED}{} {UNCOUNTABLE}", skipped.action),
    }
}

/// The most bytes of one text a verdict's deciding part keeps whole ([`DECIDING_TEXT`]).
fn deciding_text_most() -> usize {
    usize::try_from(DECIDING_TEXT.value().get()).unwrap_or(usize::MAX)
}

/// This text, or, past [`DECIDING_TEXT`], its first half's worth and the sha256 and length of the whole.
fn cut(text: &str) -> String {
    let most = deciding_text_most();
    if text.len() <= most {
        return text.to_string();
    }
    let end = text.floor_char_boundary(most / 2);
    let whole = crate::hash::sha256(text.as_bytes()).hex();
    format!("{}... (sha256 {whole} of {} bytes)", &text[..end], text.len())
}

/// The same for a text a record holds as one word: past the bound, the sha256 and length of the whole, with no space.
fn cut_word(word: &str) -> String {
    if word.len() <= deciding_text_most() {
        return word.to_string();
    }
    format!(
        "sha256-{}-of-{}-bytes",
        crate::hash::sha256(word.as_bytes()).hex(),
        word.len()
    )
}
