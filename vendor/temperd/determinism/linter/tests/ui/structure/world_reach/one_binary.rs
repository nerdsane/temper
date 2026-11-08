//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ check-pass
//
// The scenarios are one binary: it reads its arguments and prints its verdict.
use std::process::ExitCode;

pub fn run() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    println!("{arguments:?}");
    eprintln!("{arguments:?}");
    ExitCode::FAILURE
}
