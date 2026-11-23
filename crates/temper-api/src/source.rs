use temper_ir::hash::bundle_hash;
use temper_ir::limits::is_a_whole_commit_id;

pub const CLAIMED_BUNDLE_HEADER: &str = "x-temper-claimed-bundle";
pub const CLAIMED_HASH_DIFFERS: &str = "claimed_hash_differs";
/// Where a proposal names the ref its app source pinned it from: `kind locator path id`, one space between each, as
/// `temper-source` says it pinned (decision 190). The node journals it beside the proposal and takes nothing else from
/// it: no identity, no power, and no fetch.
pub const SOURCE_HEADER: &str = "x-temper-source";
pub const MALFORMED_SOURCE: &str = "malformed_source";

/// Whether a proposal's source names a pinned ref: four parts, none empty, a kind of lower-case letters, digits and
/// dashes, and an id that is a whole object id, 40 or 64 lower-case hex digits, as git names a commit under SHA-1 or
/// SHA-256. A branch, a tag or a short id can move or be ambiguous, so none is a pin.
#[must_use]
pub fn names_a_pin(source: &str) -> bool {
    let parts: Vec<&str> = source.split(' ').collect();
    let [kind, locator, path, id] = parts.as_slice() else {
        return false;
    };
    let lower_hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
    let kind_letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    !kind.is_empty()
        && kind.bytes().all(kind_letter)
        && !locator.is_empty()
        && !path.is_empty()
        && u64::try_from(id.len()).is_ok_and(is_a_whole_commit_id)
        && id.bytes().all(lower_hex)
        && source.bytes().all(|byte| byte.is_ascii_graphic() || byte == b' ')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRef {
    pub locator: String,
    pub path: String,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedRef {
    pub kind: String,
    pub locator: String,
    pub path: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub pinned: PinnedRef,
    pub bundle: Vec<u8>,
    pub claimed: String,
}

impl Resolved {
    #[must_use]
    pub fn of(pinned: PinnedRef, bundle: Vec<u8>) -> Self {
        let claimed = bundle_hash(&bundle);
        Self {
            pinned,
            bundle,
            claimed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotResolved {
    pub why: String,
}

pub trait AppSource {
    fn resolve(&self, asked: &SourceRef) -> Result<Resolved, NotResolved>;
}
