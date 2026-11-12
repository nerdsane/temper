//! Reaching the world from code that runs under a seeded scheduler.

use std::mem;

use rustc_hir::def_id::DefId;
use rustc_hir::{Body, Expr, ExprKind, HirId, Item, ItemKind, Node, Path};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;

use super::pure_cache::{of_the_cell, PureCaches};
use super::{
    held_in_body, in_a_sample_folder, may_reach_of_the_world, named_by_path, real_path, report,
    resolved, within,
};

/// What `std` itself defines and reaches nothing. The rest of it is the operating system
/// or may be, so a new way to read a clock or a file is refused without anyone naming
/// it. What another crate reaches is `structure_harness_reach`'s, since a row lists those.
pub const PURE_STD: &[&str] = &["std::process::ExitCode", "std::process::Termination"];
/// What decides in hash order, which the sample folders may do on purpose: a sample there
/// can plant it, to show the same seed giving two traces.
const HASH_ORDER: &[&str] = &["std::collections::hash", "std::hash::random"];
/// The processor's counter and random numbers, the one world `core` holds.
pub const CORE_WORLD: &str = "core::core_arch";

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
    /// A process-wide static is `std`'s, and holds for one seed's run whatever an earlier
    /// one put there. A pure cache is no finding (`structure/pure_cache.rs`): a `OnceLock`
    /// only ever asked `get_or_init`, by an initialiser whose every reach reads none of
    /// those, holding what can't change once made (Sesh, decision 164 (n)).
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

#[derive(Default)]
pub struct WorldReach {
    /// This crate's pure caches.
    caches: PureCaches,
    /// What a `use` names of a cache's cell, said only if one of its lines no pure cache holds is said too.
    uses: Vec<(HirId, Span, String)>,
    /// Whether a line of a cache's cell was said that no pure cache holds.
    cell_said: bool,
}

rustc_session::impl_lint_pass!(WorldReach => [STRUCTURE_WORLD_REACH]);

impl WorldReach {
    /// Report `definition` if it reaches the world.
    fn check(&mut self, cx: &LateContext<'_>, definition: DefId, hir_id: HirId, span: Span) {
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
            if of_the_cell(&real) {
                if self.caches.hold(hir_id) {
                    return;
                }
                if is_a_use(cx, hir_id) {
                    self.uses.push((hir_id, span, message));
                    return;
                }
                self.cell_said = true;
            }
            report(cx, STRUCTURE_WORLD_REACH, hir_id, span, message);
        }
    }

    /// Whether a value at this place is a pure cache's cell, as its static or its `get_or_init` holds it.
    fn held_by_a_cache(&self, cx: &LateContext<'_>, definition: DefId, hir_id: HirId) -> bool {
        self.caches.hold(hir_id) && of_the_cell(&real_path(cx, definition))
    }

    /// Report what leaves the language altogether, and names nothing a path could show.
    fn check_outside_the_language(cx: &LateContext<'_>, hir_id: HirId, span: Span) {
        let message = "leaves the language by `extern` or `asm!`, and only the seeded scheduler may reach the world";
        report(cx, STRUCTURE_WORLD_REACH, hir_id, span, message.to_owned());
    }
}

impl<'tcx> LateLintPass<'tcx> for WorldReach {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        if may_reach_of_the_world().is_some() {
            self.caches = PureCaches::of(cx);
        }
    }

    // A `use` of a cache's cell reaches nothing itself, and is said if any line of the cell is.
    fn check_crate_post(&mut self, cx: &LateContext<'tcx>) {
        if self.cell_said || self.caches.is_empty() {
            for (hir_id, span, message) in mem::take(&mut self.uses) {
                report(cx, STRUCTURE_WORLD_REACH, hir_id, span, message);
            }
        }
    }

    // Every value, named or not: its type says what it holds.
    fn check_body(&mut self, cx: &LateContext<'tcx>, _: &Body<'tcx>) {
        if may_reach_of_the_world().is_some() {
            let held = held_in_body(cx, |definition, hir_id| {
                self.held_by_a_cache(cx, definition, hir_id)
            });
            for (definition, hir_id, span) in held {
                self.check(cx, definition, hir_id, span);
            }
        }
    }

    // Every call.
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if may_reach_of_the_world().is_none() {
            return;
        }
        if let Some(definition) = resolved(cx, expr) {
            self.check(cx, definition, expr.hir_id, expr.span);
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
            self.check(cx, definition, hir_id, path.span);
        }
    }
}

/// Whether this place is a `use`.
fn is_a_use(cx: &LateContext<'_>, hir_id: HirId) -> bool {
    matches!(cx.tcx.hir_node(hir_id), Node::Item(item) if matches!(item.kind, ItemKind::Use(..)))
}
