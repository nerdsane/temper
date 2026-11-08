//@ compile-flags: --crate-type=lib -Dstructure -Aunused_mut -Wdead_code
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//
// Levels from the command line, which is where a manifest's `[lints]` table ends up.
// They report at the start of the crate.
pub fn first_item() {}
//~^ ERROR: `unused_mut` is set to allow
//~| ERROR: `dead_code` is set to warn
