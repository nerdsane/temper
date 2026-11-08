//! What a serving node does with a bundle before it loads it (C-15): it loads only a bundle that holds an
//! admitting verdict. A bundle's verdicts are records only admission writes, in a store a serving node only
//! reads, and this decides on what they say, with the whole key and no verifier.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::verdict_record::{VerdictKey, VerdictRecord, Versions};

/// How the verdict a bundle is served under stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It is for this node's own version.
    OwnVersion,
    /// It is the bundle's previous verdict, and background re-admission has not answered yet (S-EVOLVE-12).
    PreviousWhileReadmitting,
    /// It is the bundle's previous verdict, and re-admission refused the bundle: the moves that touch these
    /// rules are refused (S-EVOLVE-12).
    PreviousAfterRejection { rejected_rules: Vec<String> },
}

/// What a serving node does with a bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Serve {
        under: VerdictKey,
        standing: Standing,
    },
    /// It holds no admitting verdict this node may use.
    Refused,
}

/// Whether a verdict was made by this version of everything. One made under an earlier reviewer still
/// counts, since a stored review stands until the app next changes.
fn is_own_version(verdict: &Versions, own: &Versions) -> bool {
    verdict.kernel == own.kernel
        && verdict.verifier == own.verifier
        && verdict.proof_checker == own.proof_checker
        && verdict.calibration == own.calibration
        && verdict.reviewer <= own.reviewer
}

/// Whether a verdict was made by an earlier release than this one, which no version of it is ahead of.
fn is_earlier(verdict: &Versions, own: &Versions) -> bool {
    verdict.kernel <= own.kernel
        && verdict.verifier <= own.verifier
        && verdict.proof_checker <= own.proof_checker
        && verdict.calibration <= own.calibration
        && verdict.reviewer <= own.reviewer
        && !is_own_version(verdict, own)
}

/// What a node at these versions does with this bundle, given the records it holds. The whole key decides:
/// a verdict that names the right bundle under a version this node is not, and is behind, counts for nothing.
pub fn decide_load(bundle: &str, own: &Versions, records: &[VerdictRecord]) -> Load {
    let for_bundle = || records.iter().filter(|record| record.key.bundle == bundle);
    let latest = |record: &&VerdictRecord| record.key.versions;
    // An admitting one first, since a stored review stands: a refusal under a later reviewer takes nothing
    // from a verdict under an earlier one (S-EVOLVE-12).
    let own_verdict = for_bundle()
        .filter(|record| is_own_version(&record.key.versions, own))
        .max_by_key(|record| (record.is_admitting(), record.key.versions));
    let previous = for_bundle()
        .filter(|record| record.is_admitting() && is_earlier(&record.key.versions, own))
        .max_by_key(latest);
    let (under, standing) = match (own_verdict, previous) {
        (Some(verdict), _) if verdict.is_admitting() => (verdict, Standing::OwnVersion),
        (Some(verdict), Some(previous)) => (
            previous,
            Standing::PreviousAfterRejection {
                rejected_rules: verdict.rejected_rules(),
            },
        ),
        (None, Some(previous)) => (previous, Standing::PreviousWhileReadmitting),
        (Some(_) | None, None) => return Load::Refused,
    };
    Load::Serve {
        under: under.key.clone(),
        standing,
    }
}

/// The records among a bundle's files in the store, each a file's name and its text. A file that is no whole
/// record, or that sits under a key its text does not name, is no verdict.
pub fn verdicts_among(bundle: &str, files: &[(String, String)]) -> Vec<VerdictRecord> {
    let read = files.iter().filter_map(|(name, text)| {
        let record = VerdictRecord::read(text)?;
        (record.key.bundle == bundle && *name == record.key.file_name()).then_some(record)
    });
    read.collect()
}
