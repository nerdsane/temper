//! Who calls the runtime's harness, and what else a crate calls.

use std::env;
use std::path::Path;

use rustc_hir::def_id::{CrateNum, DefId, CRATE_DEF_ID};
use rustc_hir::{Body, Expr, HirId, Path as HirPath, CRATE_HIR_ID};
use rustc_lint::{LateContext, LateLintPass, LintContext as _};
use rustc_session::cstore::ExternCrate;
use rustc_span::{FileName, RemapPathScopeComponents, Span};

use super::{
    held_in_body, may_reach, named_by_path, real_path, report, resolved, within, Rule, CRATES,
    IO_CRATE, RUNTIME,
};

/// What any crate may call: the standard library, and what `--test` generates.
const ANYONE: &[&str] = &["std", "core", "alloc", "compiler_builtins", "test"];

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a path, a call or a value that lands anywhere but the production crates and
    /// what the package's row names, and a dependency linked past that list when it is
    /// not called at all. Flags a crate named as one of the project's or the standard
    /// library's that is not it.
    ///
    /// ### Why this is bad
    /// One simulator means one way to run the real code, and scenarios that go around
    /// it can drive a run by hand. It goes by what lands where, so a re-export and an
    /// alias are seen through, and what the simulator hands on has to be listed. A new
    /// dependency lands on nothing listed, so a helper crate can't carry the world in:
    /// whatever it does inside, its user names it. A macro or a proc macro leaves no
    /// path behind and ran while compiling, so the dependency itself counts.
    pub STRUCTURE_HARNESS_REACH,
    Allow,
    "a crate reaches past what its row names"
}

rustc_session::declare_lint_pass!(HarnessReach => [STRUCTURE_HARNESS_REACH]);

impl HarnessReach {
    /// Report `definition` if the package being compiled may not call it.
    fn check(cx: &LateContext<'_>, definition: DefId, hir_id: HirId, span: Span) {
        let Some(listed) = may_reach() else {
            return;
        };
        if definition.is_local() || open_to_all(cx, definition.krate) {
            return;
        }
        let real = real_path(cx, definition);
        if !listed.iter().any(|path| within(&real, path)) {
            let message = format!(
                "reaches `{real}`: this crate calls only production crates and what the list names"
            );
            report(cx, STRUCTURE_HARNESS_REACH, hir_id, span, message);
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for HarnessReach {
    // Every value a listed path hands out: a field, a function pointer, `.clone()`, an
    // operator and a `for` loop all run the harness with no path to it.
    fn check_body(&mut self, cx: &LateContext<'tcx>, _: &Body<'tcx>) {
        if may_reach().is_some() {
            for (definition, hir_id, span) in held_in_body(cx) {
                Self::check(cx, definition, hir_id, span);
            }
        }
    }

    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        let Some(listed) = may_reach() else {
            return;
        };
        let at_the_crate = cx.tcx.def_span(CRATE_DEF_ID);
        // Flags that reach this crate reach its dependencies, whose paths say where they are from.
        if !cx.sess().opts.remap_path_prefix.is_empty() {
            let message =
                "`--remap-path-prefix` can say a crate is from where it is not".to_owned();
            report(
                cx,
                STRUCTURE_HARNESS_REACH,
                CRATE_HIR_ID,
                at_the_crate,
                message,
            );
        }
        for &krate in cx.tcx.crates(()) {
            let name = cx.tcx.crate_name(krate);
            if !from_where_it_says(cx, krate) {
                let message = format!("links a crate named `{name}` that is not that crate");
                report(
                    cx,
                    STRUCTURE_HARNESS_REACH,
                    CRATE_HIR_ID,
                    at_the_crate,
                    message,
                );
            }
            let direct = cx
                .tcx
                .extern_crate(krate)
                .is_some_and(ExternCrate::is_direct);
            let named = listed
                .iter()
                .any(|path| path.split("::").next() == Some(name.as_str()));
            if direct && !named && !open_to_all(cx, krate) {
                let message = format!("links `{name}`, and the list does not name that crate");
                report(
                    cx,
                    STRUCTURE_HARNESS_REACH,
                    CRATE_HIR_ID,
                    at_the_crate,
                    message,
                );
            }
        }
    }

    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if let Some(definition) = resolved(cx, expr) {
            Self::check(cx, definition, expr.hir_id, expr.span);
        }
    }

    fn check_path(&mut self, cx: &LateContext<'tcx>, path: &HirPath<'tcx>, hir_id: HirId) {
        for definition in named_by_path(cx, path) {
            Self::check(cx, definition, hir_id, path.span);
        }
    }
}

/// Whether the package being compiled needs no list to call `krate`.
fn open_to_all(cx: &LateContext<'_>, krate: CrateNum) -> bool {
    let name = cx.tcx.crate_name(krate);
    let decides_and_stays_in = |rules: &[Rule]| {
        let goes_out =
            |rule: &Rule| matches!(rule, Rule::ListedReach(may) if may.contains(&IO_CRATE));
        rules.contains(&Rule::NoPanic)
            && rules.iter().any(|rule| matches!(rule, Rule::NoWorld(_)))
            && !rules.iter().any(goes_out)
    };
    ANYONE.contains(&name.as_str())
        || CRATES.iter().any(|(package, rules)| {
            package.replace('-', "_") == name.as_str() && decides_and_stays_in(rules)
        })
}

/// Whether a crate named as the standard library, the runtime or a crate of the list
/// comes from where those do. Any crate can take any name with `[lib] name`.
#[expect(
    clippy::single_call_fn,
    reason = "it answers one question, and the loop asks another"
)]
fn from_where_it_says(cx: &LateContext<'_>, krate: CrateNum) -> bool {
    let name = cx.tcx.crate_name(krate);
    if ANYONE.contains(&name.as_str()) {
        let paths = cx.tcx.crate_extern_paths(krate);
        return paths
            .iter()
            .all(|path| path.starts_with(env!("DETERMINISM_SYSROOT")));
    }
    let listed = CRATES
        .iter()
        .find(|(package, _)| package.replace('-', "_") == name.as_str());
    let of_the_runtime = name.as_str().starts_with(RUNTIME.0);
    if listed.is_none() && !of_the_runtime {
        return true;
    }
    let root_span = cx.tcx.def_span(krate.as_def_id());
    let FileName::Real(file) = cx.sess().source_map().span_to_filename(root_span) else {
        return false;
    };
    let (_, path) = file.embeddable_name(RemapPathScopeComponents::DIAGNOSTICS);
    let here = env::current_dir().unwrap_or_default();
    let inside = path.strip_prefix(&here).unwrap_or(path);
    match listed {
        Some((package, _)) => inside == Path::new(&format!("crates/{package}/src/lib.rs")),
        None => inside.starts_with(RUNTIME.1),
    }
}
