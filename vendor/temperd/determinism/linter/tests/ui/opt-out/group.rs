//@ compile-flags: --crate-type=lib
//@ check-pass
//
// The `determinism` group name works wherever a lint name does, so a whole
// module can opt out of every rule at once.

use std::collections::HashMap;
use std::time::SystemTime;

#[allow(determinism, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
mod exempt {
    use super::*;

    #[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
    pub fn time() -> SystemTime {
        SystemTime::now()
    }

    #[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
    pub fn map() -> HashMap<u8, u8> {
        HashMap::new()
    }
}
