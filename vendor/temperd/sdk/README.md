# Temper SDK

Runtime support for Temper applications. The `determinism` module provides
deterministic replacements for Rust clocks, randomness, and hash collections.

```sh
cargo add temper-sdk
```

## Usage

Install deterministic state for a scope:

```rust
use temper_sdk::determinism;

let output = determinism::scope(determinism::Config::seeded(42), || {
    let time = determinism::time::now();
    let value: u64 = determinism::rand::random();
    format!("{time:?} {value}")
});
```

`scope_async` installs the same state around each poll. Without configuration,
the SDK uses system time, passthrough entropy, and std's randomized hashing.
Use `install(Config::seeded(seed))` for a process-wide deterministic default;
scopes override it temporarily.

Seeded time and entropy are stable parts of the crate's reproducibility
contract. Passthrough collections use std's randomized `RandomState`. Seeded
collections use a separate seed-derived stream of hash keys, captured when
each collection is created. Hash iteration order is reproducible for identical operations on an
identical binary, but is not stable across Rust or `hashbrown` versions; do not
persist or transmit it.

`Config::passthrough()` entropy is not cryptographic. Use a dedicated OS-backed
generator for keys, nonces, and tokens. This runtime does not make scheduling
deterministic.

`time::Instant` retains its originating clock, so `elapsed()` keeps measuring
that clock after its scope exits. Duration comparisons borrow the earlier instant.
`checked_duration_since` returns `None` across different clocks;
`saturating_duration_since` rejects those comparisons. Clone a configuration to
share its clock domain across scopes.

## Async tests

For async time-travel tests, enable the optional `tokio` feature and run
the test future with `determinism::testing::tokio_time_travel(42, async { ... })`. Advance
SDK clock reads and Tokio timers with `determinism::testing::advance_tokio_time(duration).await`.
The `determinism::testing` module documents these helpers.
Default builds remain dependency-free; `tokio` adds Tokio.

## Compatibility

The `temper-sdk` crate supports Rust 1.95 and newer. Seeded entropy, byte-to-value
mapping, and seeded hashes are part of the replay contract; changes to those
outputs are breaking changes.

## Development

From the repository root:

```sh
cargo test -p temper-sdk --all-features
```
