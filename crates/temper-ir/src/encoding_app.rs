//! `Canonical` for what `wire.rs` writes: an app's IR, a value, and a whole bundle (S-IR-03).
//!
//! The trait's `encode` can't say a value was too deep. Nothing that deep can be decoded either, so it writes a
//! tag no form starts with, and `BundleContent::to_bytes` is what refuses one at admission.

use alloc::vec::Vec;

use crate::bundle::BundleContent;
use crate::encoding::Canonical;
use crate::errors::InputError;
use crate::kinds::App;
use crate::limits::{DepthLeft, RECURSION};
use crate::values::Value;
use crate::wire::Wire;

/// Writes a value's form, or nothing of it and a byte no form holds there.
fn encode_within_depth<T: Wire>(value: &T, out: &mut Vec<u8>) {
    let start = out.len();
    if value.put(out, DepthLeft::of(RECURSION)).is_err() {
        out.truncate(start);
        out.push(u8::MAX);
    }
}

impl Canonical for App {
    fn encode(&self, out: &mut Vec<u8>) {
        encode_within_depth(self, out);
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        Wire::take(input, at, DepthLeft::of(RECURSION))
    }
}

impl Canonical for Value {
    fn encode(&self, out: &mut Vec<u8>) {
        encode_within_depth(self, out);
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        Wire::take(input, at, DepthLeft::of(RECURSION))
    }
}

impl Canonical for BundleContent {
    fn encode(&self, out: &mut Vec<u8>) {
        encode_within_depth(self, out);
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        Wire::take(input, at, DepthLeft::of(RECURSION))
    }
}
