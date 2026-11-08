//! The serving binary's library. So far it holds what serve decides before it loads a bundle (C-15): serve
//! loads only a bundle that holds an admitting verdict. It links no verifier, and it only reads the store
//! admission writes.

use temper_io::{IoFailure, files_in, read_text};
use temper_ir::verdict_record::{VerdictKey, VerdictRecord, Versions};

/// How the verdict a bundle is served under stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It is for this serve's own version.
    OwnVersion,
    /// It is the bundle's previous verdict, and background re-admission has not answered yet (S-EVOLVE-12).
    PreviousWhileReadmitting,
    /// It is the bundle's previous verdict, and re-admission refused the bundle: the moves that touch these
    /// rules are refused (S-EVOLVE-12).
    PreviousAfterRejection { rejected_rules: Vec<String> },
}

/// What serve does with a bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Serve {
        under: VerdictKey,
        standing: Standing,
    },
    /// It holds no admitting verdict that serve may use.
    Refused,
}

/// Whether a verdict was made by this version of everything. One made under an earlier reviewer still
/// counts, since a stored review stands until the app next changes.
fn is_own_version(verdict: &Versions, own: &Versions) -> bool {
    verdict.kernel == own.kernel
        && verdict.verifier == own.verifier
        && verdict.proof_checker == own.proof_checker
        && verdict.budget == own.budget
        && verdict.reviewer <= own.reviewer
}

/// Whether a verdict was made by an earlier release than this one, which no version of it is ahead of.
fn is_earlier(verdict: &Versions, own: &Versions) -> bool {
    verdict.kernel <= own.kernel
        && verdict.verifier <= own.verifier
        && verdict.proof_checker <= own.proof_checker
        && verdict.budget <= own.budget
        && verdict.reviewer <= own.reviewer
        && !is_own_version(verdict, own)
}

/// What serve at these versions does with this bundle, given what the store holds. The whole key decides:
/// a verdict that names the right bundle under a version serve is not, and is ahead of, counts for nothing.
pub fn decide_load(bundle: &str, own: &Versions, records: &[VerdictRecord]) -> Load {
    let for_bundle = || records.iter().filter(|record| record.key.bundle == bundle);
    let latest = |record: &&VerdictRecord| record.key.versions;
    let own_verdict = for_bundle()
        .filter(|record| is_own_version(&record.key.versions, own))
        .max_by_key(latest);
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

/// The records the store holds for a bundle. A file that is no whole record, or that sits under a key its
/// text does not name, is no verdict. A store with nothing for this bundle holds none.
pub fn read_verdicts(store: &str, bundle: &str) -> Result<Vec<VerdictRecord>, IoFailure> {
    if bundle.is_empty() || !bundle.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return Ok(Vec::new());
    }
    let directory = format!("{store}/{bundle}");
    let files = match files_in(&directory) {
        Ok(files) => files,
        Err(failure) if failure.is_not_found() => Vec::new(),
        Err(failure) => return Err(failure),
    };
    let mut records = Vec::new();
    for file in files {
        if let Some(record) = VerdictRecord::read(&read_text(&file)?)
            && record.key.bundle == bundle
            && file == format!("{directory}/{}", record.key.file_name())
        {
            records.push(record);
        }
    }
    Ok(records)
}
