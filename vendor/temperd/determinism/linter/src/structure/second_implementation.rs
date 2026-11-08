//! A second implementation of what production code implements.

use rustc_hir::{Item, ItemKind};
use rustc_lint::{LateContext, LateLintPass};

use super::{holds, in_a_sample_folder, report, Rule, SEAM};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags an `impl` of one of the traits at the seam of production code, in a
    /// crate outside production and a file outside the sample folders.
    ///
    /// ### Why this is bad
    /// It is a mock of what the real code does, and whatever passes on it says
    /// nothing about the real code.
    pub STRUCTURE_SECOND_IMPLEMENTATION,
    Allow,
    "an implementation of a production trait outside production code"
}

rustc_session::declare_lint_pass!(SecondImplementation => [STRUCTURE_SECOND_IMPLEMENTATION]);

impl<'tcx> LateLintPass<'tcx> for SecondImplementation {
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        let ItemKind::Impl(implementation) = item.kind else {
            return;
        };
        let implemented = implementation.of_trait.and_then(|header| header.trait_ref.trait_def_id());
        let Some(of_trait) = implemented else {
            return;
        };
        let name = cx.tcx.item_name(of_trait);
        if !holds(Rule::NoSecondImplementation)
            || cx.tcx.crate_name(of_trait.krate).as_str() != SEAM.0
            || !SEAM.1.contains(&name.as_str())
        {
            return;
        }
        if !in_a_sample_folder(cx, item.span) {
            let message = format!(
                "a second implementation of `{name}`: only production crates and the sample folders hold one"
            );
            report(cx, STRUCTURE_SECOND_IMPLEMENTATION, item.hir_id(), item.span, message);
        }
    }
}
