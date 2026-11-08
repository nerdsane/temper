//! Test functions, however they were produced.

use rustc_hir::Item;
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::sym;

use super::{holds, report, Rule};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a test function: `#[test]`, `#[tokio::test]`, or a macro that writes
    /// either. The `test` and `doctest` cfgs are refused alongside it, in
    /// [`super::SetUp`], so test-only code goes too.
    ///
    /// ### Why this is bad
    /// For a project whose checks are simulations of the real code, a test is a
    /// second, weaker kind of check, and it can't vouch for what it mocks.
    ///
    /// ### Limits
    /// `#[test]` leaves nothing in a compile without `--test`. `cargo check
    /// --all-targets` makes that compile, unless a target sets `test = false`.
    pub STRUCTURE_TEST_CODE,
    Allow,
    "a test function in a crate that holds none"
}

rustc_session::declare_lint_pass!(TestCode => [STRUCTURE_TEST_CODE]);

impl<'tcx> LateLintPass<'tcx> for TestCode {
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        // Every way of writing a test ends at the built-in `#[test]`, and in a
        // `--test` compile that leaves this marker on what it generates.
        let attrs = cx.tcx.hir_attrs(item.hir_id());
        if holds(Rule::NoTests) && attrs.iter().any(|attr| attr.has_name(sym::rustc_test_marker)) {
            report(cx, STRUCTURE_TEST_CODE, item.hir_id(), item.span, "a test function".to_owned());
        }
    }
}
