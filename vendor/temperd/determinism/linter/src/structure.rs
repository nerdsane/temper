//! The `structure` lints: what a project's crates may hold and reach, after expansion.
//!
//! Each rule is a lint of its own and off by default, so nothing changes for a
//! project that does not ask. `--force-warn=structure` turns them all on where no
//! attribute can lower them. Which crate each rule holds in is [`CRATES`], the one
//! list here that belongs to a project, read by package name so that every target
//! of a package is held to it.

pub mod second_implementation;
pub mod test_code;
pub mod world_reach;

use std::env;
use std::sync::LazyLock;

use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind, HirId};
use rustc_interface::interface::Config;
use rustc_lint::{LateContext, LintId, LintStore};
use rustc_middle::ty::print::{with_no_trimmed_paths, with_no_visible_paths};
use rustc_session::lint::{Level, Lint};
use rustc_span::{sym, Span};

use crate::path::DefinitionPath as _;
use Rule::{NoSecondImplementation, NoTests, NoWorld};

/// A crate that decides, and ships in a node.
const KERNEL: &[Rule] = &[NoTests, NoWorld];
/// A crate that decides, and alone touches the operating system or the network.
const KERNEL_WITH_IO: &[Rule] = &[NoTests];
/// The simulator.
const SIMULATOR: &[Rule] = &[NoTests, NoSecondImplementation, NoWorld];
/// The scenarios it runs.
const SCENARIOS: &[Rule] = &[NoTests, NoSecondImplementation, NoWorld];
/// The build's own tool.
const TOOL: &[Rule] = &[NoTests, NoSecondImplementation];

/// Which crate each rule holds in, by package name.
static CRATES: &[(&str, &[Rule])] = &[
    ("temper-ir", KERNEL),
    ("temper-step", KERNEL),
    ("temper-check", KERNEL),
    ("temper-kernel", KERNEL),
    ("temper-quint", KERNEL),
    ("temper-host", KERNEL),
    ("temper-api", KERNEL),
    ("temper-wasm", KERNEL),
    ("temper-policy", KERNEL),
    ("temper-serve", KERNEL),
    ("temper-admission", KERNEL),
    ("temper-egress", KERNEL_WITH_IO),
    ("temper-io", KERNEL_WITH_IO),
    ("temper-sim", SIMULATOR),
    ("temper-scenarios", SCENARIOS),
    ("temper-v2", TOOL),
];

/// Where a crate outside production may still implement [`SEAM`], from the workspace root.
const SAMPLE_FOLDERS: &[&str] = &["scenarios/sim/foundation", "scenarios/host/conformance"];
/// The traits only production code implements, and the crate that defines them.
const SEAM: (&str, &[&str]) = ("temper_kernel", &["ActorMachine", "Txn"]);

/// The row of the package being compiled, which cargo names.
static HERE: LazyLock<Option<&'static [Rule]>> = LazyLock::new(|| {
    let Ok(package) = env::var("CARGO_PKG_NAME") else {
        return None;
    };
    let row = CRATES.iter().find(|(name, _)| *name == package);
    row.map(|(_, rules)| *rules)
});

/// One rule a crate can be held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// [`second_implementation`].
    NoSecondImplementation,
    /// [`test_code`].
    NoTests,
    /// [`world_reach`].
    NoWorld,
}

/// Set the group up on what the driver hands its callbacks.
pub trait SetUp {
    /// Prepare this for the group.
    fn set_up(&mut self);
}

impl SetUp for Config {
    /// Have rustc refuse the `cfg` a rule refuses.
    ///
    /// A `cfg` that evaluates false leaves nothing for a lint pass to see, but rustc
    /// checks every name it parses, in `#[cfg]`, `cfg_attr` and `cfg!`, inside macro
    /// output too. So the names go from what it expects, and `unexpected_cfgs` reports
    /// them at the group's level.
    fn set_up(&mut self) {
        let given = self.opts.lint_opts.iter().rev().find(|(name, _)| name == "structure");
        let level = given.map(|(_, set)| *set).filter(|set| *set != Level::Allow);
        if let (Some(on), true) = (level, holds(NoTests)) {
            self.opts.lint_opts.push(("unexpected_cfgs".to_owned(), on));
            self.crate_check_cfg.push("cfg()".to_owned());
            self.psess_created = Some(Box::new(|psess| {
                let expected = &mut psess.check_config.expecteds;
                expected.remove(&sym::test);
                expected.remove(&sym::doctest);
            }));
        }
    }
}

impl SetUp for LintStore {
    /// Register every structure lint, its pass, and the group.
    fn set_up(&mut self) {
        let lints: &[&'static Lint] = &[
            test_code::STRUCTURE_TEST_CODE,
            second_implementation::STRUCTURE_SECOND_IMPLEMENTATION,
            world_reach::STRUCTURE_WORLD_REACH,
        ];
        self.register_lints(lints);
        self.register_group(true, "structure", None, lints.iter().map(|lint| LintId::of(lint)).collect());
        self.register_late_pass(|_| Box::new(test_code::TestCode));
        self.register_late_pass(|_| Box::new(second_implementation::SecondImplementation));
        self.register_late_pass(|_| Box::new(world_reach::WorldReach));
    }
}

/// Whether the package being compiled is held to `rule`.
fn holds(rule: Rule) -> bool {
    HERE.is_some_and(|rules| rules.contains(&rule))
}

/// Where a definition really lives, whichever path or re-export named it.
fn real_path(cx: &LateContext<'_>, definition: DefId) -> String {
    let shown = with_no_trimmed_paths!(with_no_visible_paths!(cx.tcx.def_path_str(definition)));
    shown.strip_generics().replace("::::", "::")
}

/// Report at the code the user wrote, under the lint levels of `hir_id`.
fn report(cx: &LateContext<'_>, lint: &'static Lint, hir_id: HirId, span: Span, message: String) {
    cx.tcx.node_span_lint(lint, hir_id, span.source_callsite(), |diag| {
        diag.primary_message(message);
    });
}

/// The definition an expression calls or names, however it got there.
fn resolved(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<DefId> {
    if let ExprKind::Path(qpath) = &expr.kind {
        cx.qpath_res(qpath, expr.hir_id).opt_def_id()
    } else if matches!(expr.kind, ExprKind::MethodCall(..)) {
        cx.typeck_results().type_dependent_def_id(expr.hir_id)
    } else {
        None
    }
}

/// Whether `real_path` is `path`, or something inside it.
fn within(real_path: &str, path: &str) -> bool {
    real_path
        .strip_prefix(path)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}
