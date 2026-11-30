//! Test functions, however they were produced.

use rustc_hir::Item;
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::sym;

use super::{every_attribute, holds, report, Rule};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a test function: `#[test]`, `#[tokio::test]`, or a macro that writes
    /// either, and a code block in a doc comment, which `cargo test --doc` runs. Every
    /// `cfg` is refused alongside it, in [`super::SetUp`], so test-only code goes too.
    ///
    /// ### Why this is bad
    /// For a project whose checks are simulations of the real code, a test is a
    /// second, weaker kind of check, and it can't vouch for what it mocks.
    ///
    /// ### Limits
    /// `#[test]` leaves nothing in a compile without `--test`. `cargo check
    /// --all-targets` makes that compile for the test or the bench profile of a target,
    /// so one hides only under both `test = false` and `bench = false`, where nothing
    /// runs it either. A `main` under `tests/` is `structure_target`'s.
    pub STRUCTURE_TEST_CODE,
    Allow,
    "a test function in a crate that holds none"
}

rustc_session::declare_lint_pass!(TestCode => [STRUCTURE_TEST_CODE]);

impl<'tcx> LateLintPass<'tcx> for TestCode {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        if !holds(Rule::NoTests) {
            return;
        }
        for (hir_id, attribute) in every_attribute(cx) {
            // A fence, or a line indented as one. Either can sit inside a list or a quote,
            // so it looks anywhere in a line.
            let holds_a_code_block = attribute.doc_str().is_some_and(|doc| {
                let text = doc.as_str();
                ["```", "~~~", "    ", "\t"]
                    .iter()
                    .any(|mark| text.contains(mark))
            });
            if holds_a_code_block {
                let message =
                    "a code block in a doc comment, which `cargo test --doc` runs".to_owned();
                report(cx, STRUCTURE_TEST_CODE, hir_id, attribute.span(), message);
            }
        }
    }

    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        // Every way of writing a test ends at the built-in `#[test]`, and in a
        // `--test` compile that leaves this marker on what it generates.
        let attrs = cx.tcx.hir_attrs(item.hir_id());
        if holds(Rule::NoTests)
            && attrs
                .iter()
                .any(|attr| attr.has_name(sym::rustc_test_marker))
        {
            report(
                cx,
                STRUCTURE_TEST_CODE,
                item.hir_id(),
                item.span,
                "a test function".to_owned(),
            );
        }
    }
}
