//@ compile-flags: --crate-type=lib
//@ check-pass
//
// Neither comparing pointers nor converting between pointer types exposes an
// address as a value, so neither is flagged.

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn compare(a: *const u8, b: *const u8) -> bool {
    a == b
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn repoint(a: *const u8) -> *const u32 {
    a as *const u32
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn int_to_pointer(a: usize) -> *const u8 {
    a as *const u8
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn display_not_pointer(x: &u8) -> String {
    format!("{x}")
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn numeric_cast(x: u64) -> usize {
    x as usize
}
