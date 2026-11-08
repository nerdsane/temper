//@ compile-flags: --crate-type=lib
//@ check-pass
//
// `#[expect]` at module scope covers every site inside it.

#[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
mod legacy {
    use std::time::SystemTime;

    #[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
    pub fn a() -> SystemTime {
        SystemTime::now()
    }

    #[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
    pub fn b() -> SystemTime {
        SystemTime::now()
    }
}
