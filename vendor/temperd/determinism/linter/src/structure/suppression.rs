//! Lowering a lint.

use rustc_hir::attrs::AttributeKind;
use rustc_hir::def_id::CRATE_DEF_ID;
use rustc_hir::{Attribute, CRATE_HIR_ID};
use rustc_lint::{LateContext, LateLintPass, LintContext as _};
use rustc_session::lint::Level;
use rustc_span::sym;

use super::{holds, report, Rule};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags `#[allow]`, `#[expect]` and `#[warn]`, however they were produced: by
    /// `cfg_attr`, by a macro, or built from a macro's input. Flags a hand-written
    /// `#[automatically_derived]` too, which many lints skip, and a lint lowered on
    /// the command line, which is where a manifest's `[lints]` table ends up.
    ///
    /// ### Why this is bad
    /// A crate that decides for production holds every rule without exception.
    pub STRUCTURE_SUPPRESSION,
    Allow,
    "a lint is lowered in a crate that lowers none"
}

rustc_session::declare_lint_pass!(Suppression => [STRUCTURE_SUPPRESSION]);

impl<'tcx> LateLintPass<'tcx> for Suppression {
    fn check_attribute(&mut self, cx: &LateContext<'tcx>, attr: &'tcx Attribute) {
        let span = match attr {
            Attribute::Parsed(AttributeKind::AutomaticallyDerived(span)) => *span,
            Attribute::Unparsed(item) if matches!(attr.name(), Some(sym::allow | sym::expect | sym::warn)) => {
                item.span
            }
            Attribute::Parsed(_) | Attribute::Unparsed(_) => return,
        };
        // What a derive writes for itself does not count.
        let written_by = span.ctxt().outer_expn_data().macro_def_id;
        let by_the_standard_library =
            written_by.is_some_and(|by| matches!(cx.tcx.crate_name(by.krate).as_str(), "core" | "alloc" | "std"));
        if holds(Rule::NoSuppression) && !by_the_standard_library {
            let message = "lowers a lint, in a crate that holds every rule without exception".to_owned();
            report(cx, STRUCTURE_SUPPRESSION, cx.last_node_with_lint_attrs, span, message);
        }
    }

    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        if !holds(Rule::NoSuppression) {
            return;
        }
        let options = &cx.sess().opts;
        let lowered = options.lint_opts.iter().filter(|(_, level)| {
            matches!(level, Level::Allow | Level::Warn | Level::Expect)
        });
        let at_the_crate = cx.tcx.def_span(CRATE_DEF_ID);
        for (name, level) in lowered {
            let message = format!("`{name}` is set to {} on the command line, or in a manifest", level.as_str());
            report(cx, STRUCTURE_SUPPRESSION, CRATE_HIR_ID, at_the_crate, message);
        }
        if options.lint_cap.is_some() {
            let message = "`--cap-lints` lowers every lint".to_owned();
            report(cx, STRUCTURE_SUPPRESSION, CRATE_HIR_ID, at_the_crate, message);
        }
    }
}
