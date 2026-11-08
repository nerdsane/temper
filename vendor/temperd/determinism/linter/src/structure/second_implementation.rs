//! A second implementation of what production code implements.

use rustc_hir::{GenericParamKind, Item, ItemKind};
use rustc_lint::{LateContext, LateLintPass};

use super::{holds, in_a_sample_folder, report, Rule, SEAM};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags an `impl` of one of the traits at the seam of production code, in a
    /// crate outside production and a file outside the sample folders, and one over a
    /// type parameter anywhere.
    ///
    /// ### Why this is bad
    /// It is a mock of what the real code does, and whatever passes on it says
    /// nothing about the real code.
    ///
    /// ### Limits
    /// A production `impl` can still take behaviour in by a `dyn` or a function pointer
    /// in a field. A lint can't tell that from a field that holds data, so that is left
    /// to whoever reads production code.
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
        let implemented = implementation
            .of_trait
            .and_then(|header| header.trait_ref.trait_def_id());
        let Some(of_trait) = implemented else {
            return;
        };
        let name = cx.tcx.item_name(of_trait);
        if cx.tcx.crate_name(of_trait.krate).as_str() != SEAM.0 || !SEAM.1.contains(&name.as_str())
        {
            return;
        }
        // Another crate supplies the behaviour by way of a type parameter, with no `impl`
        // of its own to see, so production code can't take one either.
        let takes_a_type = implementation
            .generics
            .params
            .iter()
            .any(|parameter| !matches!(parameter.kind, GenericParamKind::Lifetime { .. }));
        if takes_a_type {
            let message =
                format!("an implementation of `{name}` over a type another crate can supply");
            report(
                cx,
                STRUCTURE_SECOND_IMPLEMENTATION,
                item.hir_id(),
                item.span,
                message,
            );
        }
        if !holds(Rule::NoSecondImplementation) {
            return;
        }
        if !in_a_sample_folder(cx, item.span) {
            let message = format!(
                "a second implementation of `{name}`: only production crates and the sample folders hold one"
            );
            report(
                cx,
                STRUCTURE_SECOND_IMPLEMENTATION,
                item.hir_id(),
                item.span,
                message,
            );
        }
    }
}
