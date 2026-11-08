//@ compile-flags: --crate-type=lib
//@no-rustfix: tests diagnostic counts and expectation scopes.
use std::time::SystemTime;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn same_line() {
    let _ = (SystemTime::now(), SystemTime::now());
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
    //~| ERROR: call to nondeterministic `std::time::SystemTime::now`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn separate_scopes() {
    #[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")] let _ = SystemTime::now(); let _ = SystemTime::now();
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn separate_expectations() {
    #[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")] let _ = SystemTime::now(); #[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")] let _ = SystemTime::now();
}

macro_rules! times {
    () => { (SystemTime::now(), SystemTime::now()) };
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn expanded() {
    // rustc coalesces identical rendered diagnostics at the macro call site.
    let _ = times!();
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}

#[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn expected_expansion() {
    let _ = times!();
}

macro_rules! mixed_scopes {
    () => {{
        #[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")] let _ = SystemTime::now();
        let _ = SystemTime::now();
    }};
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn expanded_scopes() {
    mixed_scopes!();
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}
