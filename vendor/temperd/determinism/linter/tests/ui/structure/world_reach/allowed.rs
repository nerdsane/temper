//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ check-pass
//
// What sits beside the world and reaches nothing, and what is not a way out.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Duration;

pub fn exit_status() -> ExitCode {
    ExitCode::from(2)
}

pub fn plain_data() -> (Duration, BTreeMap<u8, std::net::Ipv4Addr>) {
    (Duration::from_secs(1), BTreeMap::new())
}
