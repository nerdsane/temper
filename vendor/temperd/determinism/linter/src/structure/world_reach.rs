//! Reaching the world from code that runs under a seeded scheduler.

use rustc_hir::def_id::DefId;
use rustc_hir::{Body, Expr, ExprKind, HirId, Item, ItemKind, Path};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;

use super::{
    held_in_body, in_a_sample_folder, may_reach_of_the_world, named_by_path, real_path, report,
    resolved, within,
};

/// What `std` itself defines and reaches nothing. The rest of it is the operating system
/// or may be, so a new way to read a clock or a file is refused without anyone naming
/// it. What another crate reaches is `structure_harness_reach`'s, since a row lists those.
const PURE_STD: &[&str] = &["std::process::ExitCode", "std::process::Termination"];
/// What decides in hash order, which the sample folders may do on purpose: a sample there
/// can plant it, to show the same seed giving two traces.
const HASH_ORDER: &[&str] = &["std::collections::hash", "std::hash::random"];
/// The processor's counter and random numbers, the one world `core` holds.
const CORE_WORLD: &str = "core::core_arch";

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a path, a call or a value that lands on a thread, task, clock, socket,
    /// file, process or source of randomness, by where the definition really is. Of
    /// `std`, it flags all but what is known to reach nothing.
    ///
    /// ### Why this is bad
    /// Under a seeded scheduler all of those go through the scheduler. Anything else
    /// makes a run depend on the machine, and the same seed stops meaning the same run.
    ///
    /// ### Limits
    /// A lint reads the crate it compiles. What a dependency does inside a function
    /// it hands out shows only if that dependency is linted too, or if the result's
    /// type gives it away. So the rule holds in every crate of the project that a
    /// simulation links, and `structure_harness_reach` lists what it may call beyond
    /// them, since the runtime under the scheduler holds real clocks and files too.
    pub STRUCTURE_WORLD_REACH,
    Allow,
    "code under a seeded scheduler reaches the world directly"
}

rustc_session::declare_lint_pass!(WorldReach => [STRUCTURE_WORLD_REACH]);

impl WorldReach {
    /// Report `definition` if it reaches the world.
    fn check(cx: &LateContext<'_>, definition: DefId, hir_id: HirId, span: Span) {
        let Some(this_crate_may) = may_reach_of_the_world() else {
            return;
        };
        let real = real_path(cx, definition);
        let in_list = |list: &[&str]| list.iter().any(|path| within(&real, path));
        let reaches = within(&real, CORE_WORLD) || within(&real, "std") && !in_list(PURE_STD);
        let planted = in_list(HASH_ORDER) && in_a_sample_folder(cx, span);
        if reaches && !planted && !in_list(this_crate_may) {
            let message =
                format!("reaches `{real}`, and only the seeded scheduler may reach the world");
            report(cx, STRUCTURE_WORLD_REACH, hir_id, span, message);
        }
    }

    /// Report what leaves the language altogether, and names nothing a path could show.
    fn check_outside_the_language(cx: &LateContext<'_>, hir_id: HirId, span: Span) {
        let message = "leaves the language by `extern` or `asm!`, and only the seeded scheduler may reach the world";
        report(cx, STRUCTURE_WORLD_REACH, hir_id, span, message.to_owned());
    }
}

impl<'tcx> LateLintPass<'tcx> for WorldReach {
    // Every value, named or not: its type says what it holds.
    fn check_body(&mut self, cx: &LateContext<'tcx>, _: &Body<'tcx>) {
        if may_reach_of_the_world().is_some() {
            for (definition, hir_id, span) in held_in_body(cx) {
                Self::check(cx, definition, hir_id, span);
            }
        }
    }

    // Every call.
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if may_reach_of_the_world().is_none() {
            return;
        }
        if let Some(definition) = resolved(cx, expr) {
            Self::check(cx, definition, expr.hir_id, expr.span);
        }
        if matches!(expr.kind, ExprKind::InlineAsm(_)) {
            Self::check_outside_the_language(cx, expr.hir_id, expr.span);
        }
    }

    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        let outside = matches!(
            item.kind,
            ItemKind::ForeignMod { .. } | ItemKind::GlobalAsm { .. }
        );
        if outside && may_reach_of_the_world().is_some() {
            Self::check_outside_the_language(cx, item.hir_id(), item.span);
        }
    }

    // Every path written: in a `use`, a type or a bound.
    fn check_path(&mut self, cx: &LateContext<'tcx>, path: &Path<'tcx>, hir_id: HirId) {
        for definition in named_by_path(cx, path) {
            Self::check(cx, definition, hir_id, path.span);
        }
    }
}
