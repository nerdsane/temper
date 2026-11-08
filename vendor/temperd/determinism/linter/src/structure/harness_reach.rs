//! Who calls the runtime's harness, and what the harness crates call.

use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, HirId, Path};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;

use super::{holds, real_path, report, resolved, within, Rule, CRATES, HARNESS, HERE, KERNEL};

/// What any crate may call: the standard library, and what `--test` generates.
const ANYONE: &[&str] = &["std", "core", "alloc", "test"];

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a path or a call that lands on the runtime's harness, from a crate
    /// other than the simulator. In the simulator and the scenarios, flags whatever
    /// lands anywhere but the production crates and what the project's list names.
    ///
    /// ### Why this is bad
    /// One simulator means one way to run the real code, and scenarios that go around
    /// it can drive a run by hand. It goes by what lands where, so a re-export is seen
    /// through, and what the simulator hands on to scenarios has to be listed. A new
    /// dependency lands on nothing listed, so a helper crate can't carry the world in.
    pub STRUCTURE_HARNESS_REACH,
    Allow,
    "a crate reaches past the one simulator"
}

rustc_session::declare_lint_pass!(HarnessReach => [STRUCTURE_HARNESS_REACH]);

impl HarnessReach {
    /// Report `definition` if the package being compiled may not call it.
    fn check(cx: &LateContext<'_>, definition: DefId, hir_id: HirId, span: Span) {
        if definition.is_local() {
            return;
        }
        let real = real_path(cx, definition);
        if holds(Rule::NoHarness) && within(&real, HARNESS) {
            let message = format!("reaches `{real}`: only the simulator calls the runtime's harness");
            report(cx, STRUCTURE_HARNESS_REACH, hir_id, span, message);
        }
        let krate = cx.tcx.crate_name(definition.krate);
        let production = CRATES.iter().any(|(name, rules)| {
            let in_code = name.replace('-', "_");
            *rules == KERNEL && in_code == krate.as_str()
        });
        if production || ANYONE.contains(&krate.as_str()) {
            return;
        }
        for rule in HERE.unwrap_or_default() {
            if let Rule::ListedReach(listed) = *rule {
                if !listed.iter().any(|path| within(&real, path)) {
                    let message =
                        format!("reaches `{real}`: this crate calls only production crates and what the list names");
                    report(cx, STRUCTURE_HARNESS_REACH, hir_id, span, message);
                }
            }
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for HarnessReach {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if let Some(definition) = resolved(cx, expr) {
            Self::check(cx, definition, expr.hir_id, expr.span);
        }
    }

    fn check_path(&mut self, cx: &LateContext<'tcx>, path: &Path<'tcx>, hir_id: HirId) {
        if let Some(definition) = path.res.opt_def_id() {
            Self::check(cx, definition, hir_id, path.span);
        }
    }
}
