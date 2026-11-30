//@ compile-flags: --crate-type=lib

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn read_var() {
    let _ = std::env::var("PATH");
    //~^ ERROR: call to nondeterministic `std::env::var`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn read_vars() {
    for _ in std::env::vars() {}
    //~^ ERROR: call to nondeterministic `std::env::vars`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn pid() -> u32 {
    std::process::id()
    //~^ ERROR: call to nondeterministic `std::process::id`
}

pub fn os_environment() {
    let _ = std::env::var_os("PATH");
    //~^ ERROR: call to nondeterministic `std::env::var_os`
    let _ = std::env::vars_os();
    //~^ ERROR: call to nondeterministic `std::env::vars_os`
}

pub fn aliased_os_environment() {
    use std::env::{var_os as read, vars_os as all};
    let _ = read("PATH");
    //~^ ERROR: call to nondeterministic `std::env::var_os`
    let _ = all();
    //~^ ERROR: call to nondeterministic `std::env::vars_os`
}

pub fn os_environment_callbacks() {
    let read = std::env::var_os::<&str>;
    //~^ ERROR: reference to nondeterministic `std::env::var_os`
    let all = std::env::vars_os;
    //~^ ERROR: reference to nondeterministic `std::env::vars_os`
    let _ = (read("PATH"), all());
}
