//@ compile-flags: --crate-type=lib
//@ rustc-env: DETERMINISM_STRUCTURE=1
//@ rustc-env: CARGO_PKG_NAME=temper-v2
//@ check-pass
//
// The tool reads its environment and its clock. That is for the determinism gate to rule on,
// in the crates that one holds in, and a `--workspace` run here would otherwise stop at it.
pub fn the_clock() -> std::time::Instant {
    std::time::Instant::now()
}

#[expect(nondeterministic_process_id)]
pub fn the_process() -> u32 {
    std::process::id()
}
