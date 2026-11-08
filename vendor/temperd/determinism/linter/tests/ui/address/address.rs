//@ compile-flags: --crate-type=lib
//@ no-rustfix: address diagnostics have no deterministic replacement.

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn format_pointer(x: &u8) -> String {
    format!("{x:p}")
    //~^ ERROR: nondeterministic value formatted with `{:p}`
}

// Reached through a positional argument rather than inline syntax. Matching the
// formatting machinery rather than parsing the format string catches this too.
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn format_pointer_positional(x: &u8) -> String {
    format!("{:p}", x)
    //~^ ERROR: nondeterministic value formatted with `{:p}`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn reference_to_int(x: &u8) -> usize {
    x as *const u8 as usize
    //~^ ERROR: pointer address cast to an integer
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn raw_to_int(x: *const u8) -> usize {
    x as usize
    //~^ ERROR: pointer address cast to an integer
}

pub fn function_address(callback: fn()) -> (usize, usize) {
    let item = function_address as usize;
    //~^ ERROR: pointer address cast to an integer
    //~| WARN: direct cast of function item into an integer
    let pointer = callback as usize;
    //~^ ERROR: pointer address cast to an integer
    (item, pointer)
}
