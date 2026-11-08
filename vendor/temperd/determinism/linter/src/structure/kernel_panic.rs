//! Panicking in code that decides.

use rustc_hir::Expr;
use rustc_lint::{LateContext, LateLintPass};

use super::{holds, real_path, report, resolved, within, Rule};

/// Where a panic is, by where the definition really is. Every panicking macro of the
/// standard library, `assert!` among them, ends in one of these modules.
const PANICS: &[&str] = &[
    "core::option::Option::unwrap",
    "core::option::Option::expect",
    "core::result::Result::unwrap",
    "core::result::Result::expect",
    "core::result::Result::unwrap_err",
    "core::result::Result::expect_err",
    "core::panicking",
    "std::panicking",
    "std::rt::begin_panic",
    "std::panic::panic_any",
    "std::panic::resume_unwind",
];

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a call to `unwrap` or `expect`, or to whatever a panicking macro expands
    /// to, after expansion.
    ///
    /// ### Why this is bad
    /// Code that decides has a way to say it could not go on. Clippy's lints for this
    /// go by the macro a user wrote, so one inside a macro of the project gets past them.
    ///
    /// ### Limits
    /// It sees what a crate calls. An index out of range, an overflow, and a function
    /// of a dependency that panics inside are not calls to these.
    pub STRUCTURE_KERNEL_PANIC,
    Allow,
    "a panic in code that decides"
}

rustc_session::declare_lint_pass!(KernelPanic => [STRUCTURE_KERNEL_PANIC]);

impl<'tcx> LateLintPass<'tcx> for KernelPanic {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if !holds(Rule::NoPanic) {
            return;
        }
        if let Some(definition) = resolved(cx, expr) {
            let real = real_path(cx, definition);
            if PANICS.iter().any(|path| within(&real, path)) {
                let message =
                    format!("reaches `{real}`, and a kernel crate returns an error instead");
                report(cx, STRUCTURE_KERNEL_PANIC, expr.hir_id, expr.span, message);
            }
        }
    }
}
