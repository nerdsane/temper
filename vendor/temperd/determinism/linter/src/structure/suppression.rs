//! Lowering a lint.

use std::env;

use rustc_hir::attrs::AttributeKind;
use rustc_hir::def_id::CRATE_DEF_ID;
use rustc_hir::{Attribute, CRATE_HIR_ID};
use rustc_lint::{LateContext, LateLintPass, LintContext as _};
use rustc_session::lint::Level;
use rustc_span::{sym, ExpnKind};

use super::{every_attribute, holds, report, Rule, DETERMINISM, GATE};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags `#[allow]`, `#[expect]` and `#[warn]`, however they were produced: by
    /// `cfg_attr`, by a macro, or built from a macro's input, on any node at all. Flags
    /// a hand-written `#[automatically_derived]` too, which many lints skip, and a lint
    /// lowered on the command line, which is where a manifest's `[lints]` table ends up,
    /// `--force-warn` among them, since it lowers a `forbid`.
    ///
    /// ### Why this is bad
    /// A crate that decides for production holds every rule without exception.
    pub STRUCTURE_SUPPRESSION,
    Allow,
    "a lint is lowered in a crate that lowers none"
}

rustc_session::declare_lint_pass!(Suppression => [STRUCTURE_SUPPRESSION]);

impl<'tcx> LateLintPass<'tcx> for Suppression {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        if !holds(Rule::NoSuppression) {
            return;
        }
        for (hir_id, attribute) in every_attribute(cx) {
            // Whose words the attribute's name is. An attribute passed through a macro of
            // the standard library, as `thread_local!` does, has that macro's outer span.
            let (span, named_at) = match attribute {
                Attribute::Parsed(AttributeKind::AutomaticallyDerived(span)) => (*span, *span),
                Attribute::Unparsed(item)
                    if matches!(attribute.name(), Some(sym::allow | sym::expect | sym::warn)) =>
                {
                    (item.span, item.path.span)
                }
                Attribute::Parsed(_) | Attribute::Unparsed(_) => continue,
            };
            // What a derive writes for itself does not count, nor what the compiler writes
            // when it lowers `?` or a test build's `main`: no source can give an attribute that
            // mark.
            let written = named_at.ctxt().outer_expn_data();
            let by_the_compiler =
                matches!(written.kind, ExpnKind::Desugaring(_) | ExpnKind::AstPass(_));
            let by_the_standard_library = written.macro_def_id.is_some_and(|by| {
                matches!(
                    cx.tcx.crate_name(by.krate).as_str(),
                    "core" | "alloc" | "std"
                )
            });
            if !by_the_compiler && !by_the_standard_library {
                let message =
                    "lowers a lint, in a crate that holds every rule without exception".to_owned();
                report(cx, STRUCTURE_SUPPRESSION, hir_id, span, message);
            }
        }
        let options = &cx.sess().opts;
        let gate = env::var_os(GATE).is_some();
        let lowered = options.lint_opts.iter().filter(|(name, level)| {
            // A forced warning lowers a `forbid`, and these are the ones that switch a
            // group of this linter on. A gate sets the other group aside itself.
            let of_this_linter = name.starts_with("structure")
                || name.starts_with("nondeterministic")
                || name == DETERMINISM
                || name == "unexpected_cfgs";
            match level {
                Level::Allow | Level::Warn | Level::Expect => !(gate && name == DETERMINISM),
                Level::ForceWarn => !of_this_linter,
                Level::Deny | Level::Forbid => false,
            }
        });
        let at_the_crate = cx.tcx.def_span(CRATE_DEF_ID);
        for (name, level) in lowered {
            let message = format!(
                "`{name}` is set to {} on the command line, or in a manifest",
                level.as_str()
            );
            report(
                cx,
                STRUCTURE_SUPPRESSION,
                CRATE_HIR_ID,
                at_the_crate,
                message,
            );
        }
        if options.lint_cap.is_some() {
            let message = "`--cap-lints` lowers every lint".to_owned();
            report(
                cx,
                STRUCTURE_SUPPRESSION,
                CRATE_HIR_ID,
                at_the_crate,
                message,
            );
        }
    }
}
