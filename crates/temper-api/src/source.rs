use temper_ir::hash::bundle_hash;

pub const CLAIMED_BUNDLE_HEADER: &str = "x-temper-claimed-bundle";
pub const CLAIMED_HASH_DIFFERS: &str = "claimed_hash_differs";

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
