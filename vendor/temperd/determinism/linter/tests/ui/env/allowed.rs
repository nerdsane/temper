//@ compile-flags: --crate-type=lib
//@ check-pass
//
// Compile-time environment access is resolved during the build, so it is the
// same on every run of the resulting binary.

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn build_time() -> &'static str {
    env!("PATH")
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn optional_build_time() -> Option<&'static str> {
    option_env!("SOME_VAR_THAT_NEED_NOT_EXIST")
}
