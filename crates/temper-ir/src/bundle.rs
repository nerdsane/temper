//! A bundle's identity: the hash over its canonical bytes (S-EVOLVE-08).
//!
//! The bytes hold the encoding's version, the lowered IR, the spec's source text, each module source's hash
//! and the bundle's parents, so the file the gate checks is bound to what was admitted, a comment edit is a
//! new version, and bundle history is a DAG. Only `BundleContent::hash` makes a `BundleHash` from a bundle, and
//! every verdict, approval and deploy names one, so each applies to no other bundle. Serve holds these bytes
//! and reads them with `BundleContent::decode`, the IR crate's one decoder, and never parses a skin.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::encoding::{IrBytes, from_ir_bytes, to_ir_bytes};
use crate::errors::{InputError, LimitReached};
use crate::hash::{Hash, sha256};
use crate::kinds::App;
use crate::limits::{DepthLeft, RECURSION};
use crate::wire::Wire;

/// What a bundle is, in full.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleContent {
    pub ir: App,
    /// The spec file as it was admitted.
    pub spec_source: String,
    /// The hash of each Rust module source the spec names.
    pub module_sources: BTreeSet<Vec<u8>>,
    /// The hash of each bundle this one follows.
    pub parents: BTreeSet<Vec<u8>>,
}

/// A bundle's identity. The kernel computes one, and no caller or app can say one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BundleHash(Hash);

impl BundleHash {
    pub fn bytes(&self) -> &[u8] {
        &self.0.0
    }

    /// The hash in lower-case hex.
    pub fn hex(&self) -> String {
        self.0.hex()
    }
}

impl BundleContent {
    /// The canonical bytes, or the limit a value too deep to encode reached.
    pub fn to_bytes(&self) -> Result<IrBytes, LimitReached> {
        self.put(&mut Vec::new(), DepthLeft::of(RECURSION))?;
        Ok(to_ir_bytes(self))
    }

    /// The kernel's hash over the canonical bytes.
    pub fn hash(&self) -> Result<BundleHash, LimitReached> {
        Ok(BundleHash(sha256(self.to_bytes()?.as_slice())))
    }

    /// The one decoder of stored bytes. Bytes that are not the canonical form of what they decode to are refused.
    pub fn decode(bytes: &[u8]) -> Result<Self, InputError> {
        from_ir_bytes(bytes)
    }
}
