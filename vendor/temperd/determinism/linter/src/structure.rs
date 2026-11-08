//! The `structure` lints: what a project's crates may hold and reach, after expansion.
//!
//! Each rule is a lint of its own and off by default, so nothing changes for a
//! project that does not ask. [`GATE`] in the environment turns them all on and makes
//! a finding fail the build; `--force-warn=structure` only reports them. Which crate
//! each rule holds in is [`CRATES`], the one list here that belongs to a project, read
//! by package name so that every target of a package is held to it.

pub mod harness_reach;
pub mod kernel_panic;
pub mod second_implementation;
pub mod suppression;
pub mod test_code;
pub mod unlisted_crate;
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
use Rule::{
    ListedCfgs, ListedReach, NoHarness, NoPanic, NoSecondImplementation, NoSuppression, NoTests, NoWorld,
};

/// A crate that decides, and ships in a node.
const KERNEL: &[Rule] = &[NoTests, NoWorld, NoHarness, NoSuppression, ListedCfgs, NoPanic];
/// A crate that decides, and alone touches the operating system or the network.
const KERNEL_WITH_IO: &[Rule] = &[NoTests, NoHarness, NoSuppression, ListedCfgs, NoPanic];
/// The simulator, and what it may call of the runtime. The runtime holds real clocks
/// and files as well as the seams of its simulation, and only a list tells them apart.
const SIMULATOR: &[Rule] = &[
    NoTests,
    NoSecondImplementation,
    NoWorld,
    ListedReach(&[
        HARNESS,
        "temperd_execution::actor::Actor",
        "temperd_execution::core::Execution",
        "temperd_execution::engine",
        "temperd_messaging::router::Output",
        "temperd_messaging::SendError",
        "temperd_ownership::Effect",
        "temperd_ownership::Process",
        "temperd_ownership::Timing",
        "temperd_storage::node::IoId",
        "temperd_storage::node::Notice",
        "temperd_timers::core::Timers",
    ]),
];
/// The scenarios, and what the simulator hands on to them.
const SCENARIOS: &[Rule] = &[
    NoTests,
    NoSecondImplementation,
    NoWorld,
    ListedReach(&[
        "temper_sim",
        "temperd_dst::Step",
        "temperd_dst::schedule::Schedule",
        "temperd_storage::node::IoId",
    ]),
];
/// The build's own tool.
const TOOL: &[Rule] = &[NoTests, NoSecondImplementation, NoHarness];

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

/// In the environment of a run, this makes it a gate. Flags can be replaced or lost, as
/// a target's `rustflags` replace `build.rustflags`, and a build script or a `[env]` table
/// can add to the environment but not take away from it.
pub const GATE: &str = "DETERMINISM_STRUCTURE";
/// The runtime's harness: only the simulator calls it.
const HARNESS: &str = "temperd_dst";
/// The only `cfg` names a crate held to [`ListedCfgs`] may ask after. A switch on what
/// the code means has to be asked for here first.
const LISTED_CFGS: &[&str] = &[];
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

/// Every lint of the group. A function, because rustc tells lints apart by address, and
/// a list built at compile time may hold copies of them.
fn lints() -> [&'static Lint; 7] {
    [
        test_code::STRUCTURE_TEST_CODE,
        second_implementation::STRUCTURE_SECOND_IMPLEMENTATION,
        world_reach::STRUCTURE_WORLD_REACH,
        harness_reach::STRUCTURE_HARNESS_REACH,
        suppression::STRUCTURE_SUPPRESSION,
        kernel_panic::STRUCTURE_KERNEL_PANIC,
        unlisted_crate::STRUCTURE_UNLISTED_CRATE,
    ]
}

/// One rule a crate can be held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// In [`SetUp`] for [`Config`]: no `cfg` but what [`LISTED_CFGS`] names.
    ListedCfgs,
    /// [`harness_reach`], for a crate that runs a simulation: only these, beyond
    /// itself, the standard library, and the production crates that touch no I/O.
    ListedReach(&'static [&'static str]),
    /// [`harness_reach`], for a crate that does not.
    NoHarness,
    /// [`kernel_panic`].
    NoPanic,
    /// [`second_implementation`].
    NoSecondImplementation,
    /// [`suppression`].
    NoSuppression,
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
    /// output too. So the names go from what it expects, whatever a build script or the
    /// command line added to them, and `unexpected_cfgs` reports them at the group's
    /// level. Names rustc does not check are `cfg(true)` and `cfg(false)`, which switch
    /// on nothing, and the nightly `version` and `target` forms, which a stable build
    /// refuses.
    fn set_up(&mut self) {
        // Under a gate no flag has a say. `--cap-lints` is the one thing that beats a
        // forbid, and what a forbid can't beat is a force-warn that got there first. It
        // is forbidden lint by lint, because rustc lets an attribute lower a forbidden
        // group, with a warning.
        let gate = env::var_os(GATE).is_some();
        if gate {
            let gate_owns = |name: &str| name.starts_with("structure") || name == "unexpected_cfgs";
            self.opts.lint_opts.retain(|(name, _)| !gate_owns(name));
            self.opts.lint_opts.extend(lints().map(|lint| (lint.name_lower(), Level::Forbid)));
            self.opts.lint_cap = None;
        }
        let asked = |(name, set): &&(String, Level)| name == "structure" && *set != Level::Allow;
        let given = self.opts.lint_opts.iter().rev().find(asked).map(|(_, set)| *set);
        let level = if gate { Some(Level::Forbid) } else { given };
        if let (Some(on), true) = (level, holds(NoTests)) {
            self.opts.lint_opts.push(("unexpected_cfgs".to_owned(), on));
            self.crate_check_cfg.push("cfg()".to_owned());
            self.psess_created = Some(Box::new(|psess| {
                let expected = &mut psess.check_config.expecteds;
                expected.remove(&sym::test);
                expected.remove(&sym::doctest);
                if holds(ListedCfgs) {
                    expected.retain(|name, _| LISTED_CFGS.contains(&name.as_str()));
                }
            }));
        }
    }
}

impl SetUp for LintStore {
    /// Register every structure lint, its pass, and the group.
    fn set_up(&mut self) {
        self.register_lints(&lints());
        self.register_group(true, "structure", None, lints().map(LintId::of).to_vec());
        self.register_late_pass(|_| Box::new(test_code::TestCode));
        self.register_late_pass(|_| Box::new(second_implementation::SecondImplementation));
        self.register_late_pass(|_| Box::new(world_reach::WorldReach));
        self.register_late_pass(|_| Box::new(harness_reach::HarnessReach));
        self.register_late_pass(|_| Box::new(suppression::Suppression));
        self.register_late_pass(|_| Box::new(kernel_panic::KernelPanic));
        self.register_late_pass(|_| Box::new(unlisted_crate::UnlistedCrate));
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
