//@ compile-flags: --crate-type=lib
//@no-rustfix: manual diagnostics intentionally remain after fixes.

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn random_value() -> u32 {
    rand::random()
    //~^ ERROR: call to nondeterministic `rand::random`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn generator() {
    let _ = rand::rng();
    //~^ ERROR: call to nondeterministic `rand::rng`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn os_entropy() {
    let _ = rand::rngs::OsRng;
    //~^ ERROR: use of nondeterministic `rand::rngs::OsRng`
}

#[expect(dead_code, reason = "Compile-only lint fixture.")]
fn imported_os_entropy() {
    use rand::rngs::OsRng;
    let _rng = OsRng;
    //~^ ERROR: use of nondeterministic `rand::rngs::OsRng`
}
