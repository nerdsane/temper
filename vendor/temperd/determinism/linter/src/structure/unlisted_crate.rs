//! A crate the list does not name.

use rustc_hir::def_id::CRATE_DEF_ID;
use rustc_hir::CRATE_HIR_ID;
use rustc_lint::{LateContext, LateLintPass};

use super::{report, HERE};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a package the list of crates has no row for, when the group is on.
    ///
    /// ### Why this is bad
    /// A rule holds only in the crates the list names, so a new crate would otherwise
    /// be held to none of them and nobody would know.
    pub STRUCTURE_UNLISTED_CRATE,
    Allow,
    "the list of crates does not name this package"
}

rustc_session::declare_lint_pass!(UnlistedCrate => [STRUCTURE_UNLISTED_CRATE]);

impl<'tcx> LateLintPass<'tcx> for UnlistedCrate {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        if HERE.is_none() {
            let message =
                "the list of crates has no row for this package, so no rule holds in it".to_owned();
            report(
                cx,
                STRUCTURE_UNLISTED_CRATE,
                CRATE_HIR_ID,
                cx.tcx.def_span(CRATE_DEF_ID),
                message,
            );
        }
    }
}
