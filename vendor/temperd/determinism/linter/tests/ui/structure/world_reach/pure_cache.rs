//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ check-pass
//@ aux-build: ../auxiliary/temper_check.rs
//
// A static may cache for the whole process what a crate that links no `std` makes of a constant, as the scenarios
// cache a spec's text, its bundle and its app (Sesh, decision 164 (n)). Nothing its initialiser can reach reads a
// clock, a file, the network, randomness or input, and what it holds can't change once made, so every seed's run
// finds the same value there, whichever ran first.
#![allow(determinism)]

use std::sync::{Arc, OnceLock};

const SPEC: &str = "module sample {}";
const LATER_SPEC: &str = "module later {}";

/// A spec's whole text, as the core crate writes it.
fn written(spec: &str) -> String {
    temper_check::generated(spec)
}

/// A spec's text, through the core crate's loader.
fn loaded(text: &str) -> Vec<u8> {
    let files = [text.to_owned()];
    temper_check::loaded(&files[0])
}

/// The sample's whole spec.
pub fn sample_bundle() -> &'static str {
    static HELD: OnceLock<String> = OnceLock::new();
    HELD.get_or_init(|| written(SPEC))
}

/// The sample's app, made from the cache above.
pub fn sample_app() -> &'static Vec<u8> {
    static HELD: OnceLock<Vec<u8>> = OnceLock::new();
    HELD.get_or_init(|| loaded(sample_bundle()))
}

/// The later version's app, made from no cache.
pub fn later_app() -> &'static Vec<u8> {
    static HELD: OnceLock<Vec<u8>> = OnceLock::new();
    HELD.get_or_init(|| loaded(&written(LATER_SPEC)))
}

/// A copy of what is cached, as `later_hash` hands one out.
pub fn later_text() -> String {
    static HELD: OnceLock<String> = OnceLock::new();
    HELD.get_or_init(|| written(LATER_SPEC)).clone()
}

fn length_of_the_spec() -> usize {
    SPEC.len()
}

/// A function named as the initialiser is walked as a closure is.
pub fn length() -> usize {
    static HELD: OnceLock<usize> = OnceLock::new();
    *HELD.get_or_init(length_of_the_spec)
}

/// An `Arc`'s counts say how many share what it holds, and a `&` can't change what it holds.
pub fn shared() -> Arc<String> {
    static HELD: OnceLock<Arc<String>> = OnceLock::new();
    Arc::clone(HELD.get_or_init(|| Arc::new(written(SPEC))))
}
