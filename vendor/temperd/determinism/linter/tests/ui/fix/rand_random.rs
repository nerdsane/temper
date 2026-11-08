//@ compile-flags: --crate-type=lib
//@ review-fix
//
// A human-reviewed random replacement must preserve types and compile.

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn value() -> u32 {
    rand::random()
    //~^ ERROR: call to nondeterministic `rand::random`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn typed() -> bool {
    rand::random::<bool>()
    //~^ ERROR: call to nondeterministic `rand::random`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn bytes() -> [u8; 16] {
    rand::random()
    //~^ ERROR: call to nondeterministic `rand::random`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn generic<T: temper_sdk::determinism::rand::Random>() -> T
where rand::distr::StandardUniform: rand::distr::Distribution<T> {
    rand::random::<T>()
    //~^ ERROR: call to nondeterministic `rand::random`
}

#[expect(dead_code, reason = "Compile-only lint fixture.")]
fn absolute() -> u64 {
    ::rand::random::<u64>()
    //~^ ERROR: call to nondeterministic `rand::random`
}
