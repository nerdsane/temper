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

/*@ verus! { @*/

/*@
/// Whether a verdict was made by this version of everything. One made under an earlier reviewer still counts, since a
/// stored review stands until the app next changes.
pub open spec fn own_version(verdict: Versions, own: Versions) -> bool {
    verdict.kernel == own.kernel && verdict.verifier == own.verifier && verdict.proof_checker == own.proof_checker
        && verdict.calibration == own.calibration && verdict.reviewer <= own.reviewer
}

/// Whether no version of a verdict is ahead of this node's.
pub open spec fn not_ahead(verdict: Versions, own: Versions) -> bool {
    verdict.kernel <= own.kernel && verdict.verifier <= own.verifier && verdict.proof_checker <= own.proof_checker
        && verdict.calibration <= own.calibration && verdict.reviewer <= own.reviewer
}

/// A verdict a node at these versions may serve a bundle under (C-15): one for that bundle, which admits it, made by
/// no version ahead of the node's.
pub(crate) open spec fn may_serve_under(seen: Seen, own: Versions) -> bool {
    seen.for_bundle && seen.admitting && not_ahead(seen.versions, own)
}

/// One of those, of the node's own version.
pub(crate) open spec fn admits_as_own(seen: Seen, own: Versions) -> bool {
    seen.for_bundle && seen.admitting && own_version(seen.versions, own)
}
@*/

/// Whether a verdict was made by this version of everything. One made under an earlier reviewer still
/// counts, since a stored review stands until the app next changes.
fn is_own_version(verdict: &Versions, own: &Versions) -> bool /*@ named is @*/
/*@ ensures is == own_version(*verdict, *own), @*/
{
    verdict.kernel == own.kernel
        && verdict.verifier == own.verifier
        && verdict.proof_checker == own.proof_checker
        && verdict.calibration == own.calibration
        && verdict.reviewer <= own.reviewer
}

/// Whether no version of a verdict is ahead of this node's.
fn is_not_ahead(verdict: &Versions, own: &Versions) -> bool /*@ named is @*/
/*@ ensures is == not_ahead(*verdict, *own), @*/
{
    verdict.kernel <= own.kernel
        && verdict.verifier <= own.verifier
        && verdict.proof_checker <= own.proof_checker
        && verdict.calibration <= own.calibration
        && verdict.reviewer <= own.reviewer
}

/// Whether a verdict was made by an earlier release than this one, which no version of it is ahead of.
fn is_earlier(verdict: &Versions, own: &Versions) -> bool /*@ named is @*/
/*@ ensures is == (not_ahead(*verdict, *own) && !own_version(*verdict, *own)), @*/
{
    is_not_ahead(verdict, own) && !is_own_version(verdict, own)
}

/// What a node reads of one verdict record before it picks one: whether it is for the bundle asked of, whether it
/// admits it, and the versions it was made by.
#[derive(Clone, Copy)]
pub(crate) struct Seen {
    pub(crate) for_bundle: bool,
    pub(crate) admitting: bool,
    pub(crate) versions: Versions,
}

/// Whether one list of five numbers comes before another, at the first place they differ.
const fn sooner(one: (u64, u64, u64, u64, u64), other: (u64, u64, u64, u64, u64)) -> bool {
    let (one_0, one_1, one_2, one_3, one_4) = one;
    let (other_0, other_1, other_2, other_3, other_4) = other;
    if one_0 != other_0 {
        return one_0 < other_0;
    }
    if one_1 != other_1 {
        return one_1 < other_1;
    }
    if one_2 != other_2 {
        return one_2 < other_2;
    }
    if one_3 != other_3 {
        return one_3 < other_3;
    }
    one_4 < other_4
}

/// A verdict's place in the order `Versions` sorts in.
const fn in_order(versions: &Versions) -> (u64, u64, u64, u64, u64) {
    (
        versions.kernel,
        versions.verifier,
        versions.proof_checker,
        versions.reviewer,
        versions.calibration,
    )
}

/// A verdict's place in the order releases come, a reviewer last: a new reviewer is no new release, since a stored
/// review stands, so it only tells apart two verdicts of one release.
const fn in_release_order(versions: &Versions) -> (u64, u64, u64, u64, u64) {
    (
        versions.kernel,
        versions.verifier,
        versions.proof_checker,
        versions.calibration,
        versions.reviewer,
    )
}

/// Whether one verdict of this node's own version comes before another as one to serve under: one that refuses before
/// one that admits, and then in the order `Versions` sorts in.
fn own_before(one: &Seen, other: &Seen) -> bool /*@ named before @*/
/*@
    ensures
        other.admitting && !one.admitting ==> before,
        one.admitting && !other.admitting ==> !before,
@*/
{
    if one.admitting != other.admitting {
        return !one.admitting;
    }
    sooner(in_order(&one.versions), in_order(&other.versions))
}

/// Which verdict a node at these versions serves a bundle under, by its place among those it read, and whether it is
/// of the node's own version (C-15). One of its own version first, an admitting one before one that refuses, so a
/// refusal under a later reviewer takes nothing from a verdict under an earlier one (S-EVOLVE-12); if that one does not
/// admit, the latest admitting one of an earlier release; and none if neither is. Of two that sort alike, the later
/// read.
fn chosen(seen: &[Seen], own: &Versions) -> Option<(usize, bool)> /*@ named chose @*/
/*@
    ensures
        match chose {
            Some((at, mine)) => at < seen@.len() && may_serve_under(seen@[at as int], *own)
                && mine == own_version(seen@[at as int].versions, *own),
            None => forall|at: int| 0 <= at < seen@.len() ==> !may_serve_under(#[trigger] seen@[at], *own),
        },
        !(chose matches Some((_, true))) ==> forall|at: int| 0 <= at < seen@.len() ==>
            !admits_as_own(#[trigger] seen@[at], *own),
@*/
{
    let mut own_best: Option<usize> = None;
    let mut earlier_best: Option<usize> = None;
    for at in 0..seen.len()
    /*@
    invariant
        own_best matches Some(best) ==> best < at && seen@[best as int].for_bundle
            && own_version(seen@[best as int].versions, *own),
        forall|before: int| 0 <= before < at && admits_as_own(#[trigger] seen@[before], *own) ==>
            (own_best matches Some(best) && seen@[best as int].admitting),
        earlier_best matches Some(best) ==> best < at && may_serve_under(seen@[best as int], *own)
            && !own_version(seen@[best as int].versions, *own),
        earlier_best is None ==> forall|before: int| 0 <= before < at ==>
            !(may_serve_under(#[trigger] seen@[before], *own) && !own_version(seen@[before].versions, *own)),
    @*/
    {
        let one = seen.get(at)?;
        if one.for_bundle && is_own_version(&one.versions, own) {
            own_best = match own_best {
                Some(best) if matches!(seen.get(best), Some(kept) if own_before(one, kept)) => Some(best),
                Some(_) | None => Some(at),
            };
        }
        if one.for_bundle && one.admitting && is_earlier(&one.versions, own) {
            earlier_best = match earlier_best {
                Some(best)
                    if matches!(seen.get(best), Some(kept)
                        if sooner(in_release_order(&one.versions), in_release_order(&kept.versions))) =>
                {
                    Some(best)
                }
                Some(_) | None => Some(at),
            };
        }
    }
    match (own_best, earlier_best) {
        (Some(best), _) if matches!(seen.get(best), Some(kept) if kept.admitting) => Some((best, true)),
        (_, Some(best)) => Some((best, false)),
        (Some(_) | None, None) => None,
    }
}

/*@ } @*/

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
    let seen: Vec<Seen> = records
        .iter()
        .map(|record| Seen {
            for_bundle: record.key.bundle == bundle,
            admitting: record.is_admitting(),
            versions: record.key.versions,
        })
        .collect();
    let Some((under, mine)) = chosen(&seen, own).and_then(|(at, mine)| Some((records.get(at)?, mine))) else {
        return Load::Refused;
    };
    let standing = if mine {
        Standing::OwnVersion
    } else {
        let for_bundle = records.iter().filter(|record| record.key.bundle == bundle);
        standing_since(&under.key.versions, own, for_bundle)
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

/// The verdict among a bundle's records that lets a node at these versions load it and holds what it serves, if one does
/// (C-15, S-EVOLVE-08): the record [`decide_load`] serves under, if it holds the bundle's stored IR. A node's program and
/// the simulator's store both read a bundle by this, from the records they find.
pub fn serving_verdict(bundle: &str, own: &Versions, records: Vec<VerdictRecord>) -> Option<VerdictRecord> {
    let Load::Serve { under, .. } = decide_load(bundle, own, &records) else {
        return None;
    };
    records
        .into_iter()
        .find(|record| record.key == under && record.stored.is_some())
}
