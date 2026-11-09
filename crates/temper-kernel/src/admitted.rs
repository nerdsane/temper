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
    /// It is the bundle's previous verdict, and no verdict since has refused the bundle: background
    /// re-admission has not answered yet (S-EVOLVE-12).
    PreviousWhileReadmitting,
    /// It is the bundle's previous verdict, and a verdict since refused the bundle, this release's or one
    /// before it. The moves that touch these rules are refused, each until a later verdict admits it
    /// (S-EVOLVE-12).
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

/// Whether no version of a verdict is ahead of this node's.
fn is_not_ahead(verdict: &Versions, own: &Versions) -> bool {
    verdict.kernel <= own.kernel
        && verdict.verifier <= own.verifier
        && verdict.proof_checker <= own.proof_checker
        && verdict.calibration <= own.calibration
        && verdict.reviewer <= own.reviewer
}

/// Whether a verdict was made by an earlier release than this one, which no version of it is ahead of.
fn is_earlier(verdict: &Versions, own: &Versions) -> bool {
    is_not_ahead(verdict, own) && !is_own_version(verdict, own)
}

/// Which release made a verdict, in the order releases come. A new reviewer is no new release, since a stored
/// review stands, so it only tells apart two verdicts of one release.
fn release(versions: &Versions) -> (u64, u64, u64, u64) {
    (
        versions.kernel,
        versions.verifier,
        versions.proof_checker,
        versions.calibration,
    )
}

fn oldest_first(record: &&VerdictRecord) -> ((u64, u64, u64, u64), u64) {
    (release(&record.key.versions), record.key.versions.reviewer)
}

/// How a bundle stands when served under a previous verdict, from the verdicts of later releases this node is
/// not behind. Any of them refused it, or it would be the one served. A rule one of them rejected stays
/// rejected until a later one gives it an admitting verdict: a release that has not answered yet, or a step
/// that stopped before the rule, says nothing of it (S-EVOLVE-12).
fn standing_since<'a>(served: &Versions, own: &Versions, records: impl Iterator<Item = &'a VerdictRecord>) -> Standing {
    let is_since = |record: &&VerdictRecord| {
        let versions = &record.key.versions;
        is_not_ahead(versions, own) && release(versions) > release(served)
    };
    let mut since: Vec<&VerdictRecord> = records.filter(is_since).collect();
    if since.is_empty() {
        return Standing::PreviousWhileReadmitting;
    }
    since.sort_by_key(oldest_first);
    let mut rejected_rules: Vec<String> = Vec::new();
    for verdict in since.iter().flat_map(|record| &record.rules) {
        rejected_rules.retain(|rule| *rule != verdict.rule);
        if verdict.outcome.is_rejected() {
            rejected_rules.push(verdict.rule.clone());
        }
    }
    Standing::PreviousAfterRejection { rejected_rules }
}

/// What a node at these versions does with this bundle, given the records it holds. The whole key decides:
/// a verdict that names the right bundle under a version this node is not, and is behind, counts for nothing.
pub fn decide_load(bundle: &str, own: &Versions, records: &[VerdictRecord]) -> Load {
    let for_bundle = || records.iter().filter(|record| record.key.bundle == bundle);
    // An admitting one first, since a stored review stands: a refusal under a later reviewer takes nothing
    // from a verdict under an earlier one (S-EVOLVE-12).
    let own_verdict = for_bundle()
        .filter(|record| is_own_version(&record.key.versions, own))
        .max_by_key(|record| (record.is_admitting(), record.key.versions));
    let previous = for_bundle()
        .filter(|record| record.is_admitting() && is_earlier(&record.key.versions, own))
        .max_by_key(oldest_first);
    let (under, standing) = match (own_verdict, previous) {
        (Some(verdict), _) if verdict.is_admitting() => (verdict, Standing::OwnVersion),
        (_, Some(previous)) => (previous, standing_since(&previous.key.versions, own, for_bundle())),
        (_, None) => return Load::Refused,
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
