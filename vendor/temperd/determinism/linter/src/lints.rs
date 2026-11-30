//! Lint passes.
//!
//! Rules match resolved definition paths rather than source text.

pub mod address;
pub mod collections;
pub mod concurrency;
pub mod env;
pub mod hasher;
pub mod rand;
pub mod time;
pub mod world;

use core::fmt;
use std::collections::{HashMap, HashSet};
use std::io::{self, Write as _};
use std::sync::LazyLock;

use rustc_errors::Applicability;
use rustc_hir::{def::DefKind, def_id::DefId};
use rustc_hir::{AmbigArg, Expr, ExprKind, HirId, Item, ItemKind, Node, QPath, Ty, TyKind};
use rustc_infer::infer::TyCtxtInferExt as _;
use rustc_lint::{LateContext, LateLintPass, LintContext as _};
use rustc_middle::ty;
use rustc_middle::ty::adjustment::{Adjust, PointerCoercion};
use rustc_session::lint::Lint;
use rustc_span::{sym, Span};
use rustc_trait_selection::infer::InferCtxtExt as _;

use crate::denylist::{Entry, Form};
use crate::path::{
    debug_paths_enabled, def_path_string, definitions_named, real_path, runtime_item, DefinitionPath as _,
};

rustc_session::impl_lint_pass!(Determinism => []);

/// The compiled-in deny-list.
static ENTRIES: &[Entry] = &[
    // --- time ---
    Entry {
        lint: time::NONDETERMINISTIC_SYSTEM_TIME_ELAPSED,
        path: &["std", "time", "SystemTime", "elapsed"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "elapsed reads the real wall clock internally, even when the timestamp came from a deterministic clock",
    },
    Entry {
        lint: time::NONDETERMINISTIC_INSTANT_ELAPSED,
        path: &["std", "time", "Instant", "elapsed"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "elapsed reads the real monotonic clock internally, so its result depends on machine speed and load",
    },
    Entry {
        lint: time::NONDETERMINISTIC_SYSTEM_TIME_NOW,
        path: &["std", "time", "SystemTime", "now"],
        form: Form::Call,
        replacement: Some(("::temper_sdk::determinism::time::now", Applicability::MachineApplicable)),
        label: None,
        reason: "the wall clock returns a different value on every run",
    },
    Entry {
        lint: time::NONDETERMINISTIC_INSTANT_NOW,
        path: &["std", "time", "Instant", "now"],
        form: Form::Call,
        replacement: Some(("::temper_sdk::determinism::time::Instant::now", Applicability::MaybeIncorrect)),
        label: None,
        reason: "monotonic elapsed time depends on machine speed and load",
    },
    // --- randomness ---
    Entry {
        lint: rand::NONDETERMINISTIC_RANDOM_VALUE,
        path: &["rand", "random"],
        form: Form::Call,
        replacement: Some(("::temper_sdk::determinism::rand::random", Applicability::MaybeIncorrect)),
        label: None,
        reason: "a randomly seeded generator produces a different sequence on every run",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_THREAD_RNG,
        path: &["rand", "rng"],
        form: Form::Call,
        replacement: Some(("::temper_sdk::determinism::rand::rng", Applicability::MaybeIncorrect)),
        label: None,
        reason: "the thread-local generator is seeded from the operating system",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_THREAD_RNG,
        path: &["rand", "thread_rng"],
        form: Form::Call,
        replacement: Some(("::temper_sdk::determinism::rand::rng", Applicability::MaybeIncorrect)),
        label: None,
        reason: "the thread-local generator is seeded from the operating system",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["rand", "rngs", "OsRng"],
        form: Form::Type,
        replacement: None,
        label: None,
        reason: "the operating system entropy source cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["ring", "rand", "SystemRandom"],
        form: Form::Type,
        replacement: None,
        label: None,
        reason: "ring's system generator reads the operating system entropy source, which cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["getrandom", "getrandom"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "getrandom reads the operating system entropy source, which cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["getrandom", "getrandom_uninit"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "getrandom reads the operating system entropy source, which cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["getrandom", "fill"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "getrandom reads the operating system entropy source, which cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["getrandom", "fill_uninit"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "getrandom reads the operating system entropy source, which cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["getrandom", "u32"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "getrandom reads the operating system entropy source, which cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_OS_RNG,
        path: &["getrandom", "u64"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "getrandom reads the operating system entropy source, which cannot be seeded",
    },
    Entry {
        lint: rand::NONDETERMINISTIC_RANDOM_VALUE,
        path: &["uuid", "Uuid", "new_v4"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "a version 4 UUID is drawn from the operating system entropy source on every call",
    },
    // --- hashers ---
    Entry {
        lint: hasher::NONDETERMINISTIC_RANDOM_HASH_STATE,
        path: &["std", "hash", "RandomState"],
        form: Form::Type,
        replacement: Some(("::temper_sdk::determinism::collections::RandomState", Applicability::MaybeIncorrect)),
        label: None,
        reason: "RandomState is seeded from the operating system once per process",
    },
    Entry {
        lint: hasher::NONDETERMINISTIC_DEFAULT_HASHER,
        path: &["std", "hash", "DefaultHasher"],
        form: Form::Type,
        replacement: Some(("::temper_sdk::determinism::collections::FixedHasher", Applicability::MaybeIncorrect)),
        label: None,
        reason: "hash values are not guaranteed stable across processes or releases",
    },
    // --- iteration order ---
    Entry {
        lint: collections::NONDETERMINISTIC_HASH_MAP_TYPE,
        path: &["std", "collections", "HashMap"],
        form: Form::Type,
        replacement: Some(("::temper_sdk::determinism::collections::HashMap", Applicability::MaybeIncorrect)),
        label: None,
        reason: "hash map iteration order differs between runs",
    },
    Entry {
        lint: collections::NONDETERMINISTIC_HASH_SET_TYPE,
        path: &["std", "collections", "HashSet"],
        form: Form::Type,
        replacement: Some(("::temper_sdk::determinism::collections::HashSet", Applicability::MaybeIncorrect)),
        label: None,
        reason: "hash set iteration order differs between runs",
    },
    // --- concurrency and scheduling ---
    Entry {
        lint: concurrency::NONDETERMINISTIC_THREAD_SLEEP,
        path: &["std", "thread", "sleep"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "blocks on real time, bypassing virtual time and cooperative timeouts; in async code, use an awaited timer such as tokio::time::sleep",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_THREAD_SPAWN,
        path: &["std", "thread", "spawn"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the scheduler chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "spawn"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_THREAD_SPAWN,
        path: &["std", "thread", "Builder", "spawn"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the scheduler chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_THREAD_SPAWN,
        path: &["std", "thread", "scoped", "spawn_scoped"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the scheduler chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_THREAD_SPAWN,
        path: &["std", "thread", "Scope", "spawn"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the scheduler chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "spawn_blocking"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "spawn_local"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "runtime", "Handle", "spawn"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "runtime", "Handle", "spawn_blocking"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "runtime", "Runtime", "spawn"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "runtime", "Runtime", "spawn_blocking"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "JoinSet", "spawn"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "JoinSet", "spawn_on"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "JoinSet", "spawn_local"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "JoinSet", "spawn_local_on"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "JoinSet", "spawn_blocking"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "JoinSet", "spawn_blocking_on"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TASK_SPAWN,
        path: &["tokio", "task", "LocalSet", "spawn_local"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the executor chooses the interleaving, which differs between runs",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TIMED_WAIT,
        path: &["std", "sync", "mpsc", "Receiver", "recv_timeout"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "whether it times out depends on real time",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TIMED_WAIT,
        path: &["std", "sync", "mpsc", "Receiver", "recv_deadline"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "whether it times out depends on real time",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TIMED_WAIT,
        path: &["std", "sync", "Condvar", "wait_timeout"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "whether it times out depends on real time",
    },
    Entry {
        lint: concurrency::NONDETERMINISTIC_TIMED_WAIT,
        path: &["std", "sync", "Condvar", "wait_timeout_while"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "whether it times out depends on real time",
    },
    // --- ambient environment ---
    Entry {
        lint: env::NONDETERMINISTIC_ENV_VAR,
        path: &["std", "env", "var"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the value comes from outside the program",
    },
    Entry {
        lint: env::NONDETERMINISTIC_ENV_VAR,
        path: &["std", "env", "vars"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the environment comes from outside the program, and iteration order with it",
    },
    Entry {
        lint: env::NONDETERMINISTIC_ENV_VAR,
        path: &["std", "env", "var_os"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the value comes from outside the program",
    },
    Entry {
        lint: env::NONDETERMINISTIC_ENV_VAR,
        path: &["std", "env", "vars_os"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the environment comes from outside the program, and iteration order with it",
    },
    Entry {
        lint: env::NONDETERMINISTIC_PROCESS_ID,
        path: &["std", "process", "id"],
        form: Form::Call,
        replacement: None,
        label: None,
        reason: "the process id differs on every run",
    },
    // --- address-derived values ---
    Entry {
        lint: address::NONDETERMINISTIC_POINTER_FORMAT,
        // `{:p}` lowers to this constructor.
        path: &["core", "fmt", "rt", "Argument", "new_pointer"],
        form: Form::Call,
        replacement: None,
        label: Some("value formatted with `{:p}`"),
        reason: "a formatted address depends on the allocator and on ASLR",
    },
    Entry {
        lint: address::NONDETERMINISTIC_POINTER_FORMAT,
        // The same formatting, called by hand on a reference.
        path: &["core", "fmt", "Pointer", "fmt"],
        form: Form::Call,
        replacement: None,
        label: Some("value formatted as a pointer"),
        reason: "a formatted address depends on the allocator and on ASLR",
    },
];

/// What printing or hashing a value reads. For a function pointer, that is its address.
const READS_AN_ADDRESS: [&str; 2] = ["core::fmt::Debug", "core::hash::Hash"];

/// Every lint registered by the driver, deduplicated by name.
pub static ALL_LINTS: LazyLock<Vec<&'static Lint>> = LazyLock::new(|| {
    let mut lints: Vec<&'static Lint> = ENTRIES.iter().map(|entry| entry.lint).collect();
    lints.push(address::NONDETERMINISTIC_POINTER_ADDRESS_CAST);
    // rand::rng and rand::thread_rng share a lint.
    lints.sort_by_key(|lint| lint.name);
    lints.dedup_by_key(|lint| lint.name);
    lints
});

/// The `determinism_strict` group: what a project whose code must take nothing from the world asks
/// for on top of `determinism`. They flag what's fine in most programs, such as comparing two pointers.
///
/// Read at run time, like [`ALL_LINTS`]. rustc tells lints apart by address, and a list made at compile
/// time can hold another copy of a lint than the pass reports, whose level no flag then reaches.
pub static STRICT_LINTS: LazyLock<[&'static Lint; 5]> = LazyLock::new(|| {
    [
        address::NONDETERMINISTIC_POINTER_VALUE,
        address::NONDETERMINISTIC_FUNCTION_ADDRESS,
        world::NONDETERMINISTIC_WORLD_ACCESS,
        world::NONDETERMINISTIC_PROGRAM_ENTRY,
        world::NONDETERMINISTIC_CONDITIONAL_CODE,
    ]
});

/// A late lint pass retaining the original identity of each reported site.
#[derive(Default)]
pub struct Determinism {
    /// Original sites, before mapping macro expansions to user call sites.
    reported: HashSet<(&'static str, HirId, Span)>,
    /// The definitions each entry names, by its place in [`ENTRIES`].
    named: HashMap<DefId, Vec<usize>>,
}

/// Resolved expression identity and the context needed to assess a rewrite.
#[derive(Clone, Copy)]
struct Site<'tcx> {
    /// Whether this is a function reference rather than an immediate call.
    function_value: bool,
    /// HIR node whose lint expectations and local levels govern the diagnostic.
    hir_id: HirId,
    /// Inferred call result, used to prove SDK random-trait compatibility.
    result_ty: Option<ty::Ty<'tcx>>,
    /// Syntactic path that can be replaced without deleting arguments or types.
    rewrite_span: Option<Span>,
    /// Original source span before mapping macro expansions to call sites.
    span: Span,
}

impl Determinism {
    /// Report pointer-to-integer casts that expose process-dependent addresses.
    fn check_address_cast<'tcx>(
        &mut self,
        cx: &LateContext<'tcx>,
        expr: &Expr<'tcx>,
        source: &Expr<'tcx>,
    ) {
        let typeck = cx.typeck_results();
        let from = typeck.expr_ty(source);
        let to = typeck.expr_ty(expr);

        // Only a pointer-or-reference to integer cast leaks an address.
        // Pointer-to-pointer casts and integer-to-pointer casts do not.
        let from_is_address = matches!(
            from.kind(),
            ty::RawPtr(..) | ty::Ref(..) | ty::FnDef(..) | ty::FnPtr(..)
        );
        let to_is_integer = matches!(to.kind(), ty::Int(..) | ty::Uint(..));
        if from_is_address && to_is_integer {
            if !self.first_report(
                address::NONDETERMINISTIC_POINTER_ADDRESS_CAST,
                expr.hir_id,
                expr.span,
            ) {
                return;
            }
            let span = report_span(expr.span);
            cx.span_lint(address::NONDETERMINISTIC_POINTER_ADDRESS_CAST, span, |diag| {
                diag.primary_message("pointer address cast to an integer");
                diag.note("the address varies between runs, so a value derived from it is not reproducible");
                diag.help(
                    "if this is an identity or a hash, derive it from stable data instead; \
                     if the address itself is needed, use `#[expect(nondeterministic_pointer_address_cast)]`",
                );
            });
        }
    }

    /// Report the first enabled entry matching `def_id` and `form`.
    fn check_def_with_rewrite<'tcx>(
        &mut self,
        cx: &LateContext<'tcx>,
        def_id: DefId,
        form: Form,
        site: Site<'tcx>,
    ) {
        // A definition first: what the crate calls it is up to the crate. `extern
        // crate std as os` prints `os::time::Instant::now`, and a dependency's root
        // re-export prints `dependency::Instant::now`.
        let shown = def_path_string(cx, def_id);
        let real = real_path(cx, def_id);
        let named = self.named.get(&def_id).map_or(&[][..], Vec::as_slice);
        for (place, entry) in ENTRIES.iter().enumerate() {
            if entry.form != form {
                continue;
            }
            if named.contains(&place) || shown.matches_def_path(entry.path) || real.matches_def_path(entry.path) {
                if !self.first_report(entry.lint, site.hir_id, site.span) {
                    return;
                }
                if debug_paths_enabled() {
                    debug_output(
                        cx,
                        format_args!(
                            "determinism-debug: MATCHED {} lint={} from_expansion={}",
                            def_path_string(cx, def_id),
                            entry.lint.name,
                            site.span.from_expansion()
                        ),
                    );
                }
                // Under a rename, say what it really is.
                let name = if shown.matches_def_path(entry.path) { shown } else { entry.path.join("::") };
                site.emit(cx, entry, &name);
                return;
            }
        }
        self.check_world(cx, &real, site.hir_id, site.span);
    }

    /// Report a definition that lies outside the program, by where it really is.
    fn check_world(&mut self, cx: &LateContext<'_>, real: &str, hir_id: HirId, span: Span) {
        let real = real.strip_generics();
        let Some(lint) = world::lint_for(&real) else {
            return;
        };
        if self.first_report(lint, hir_id, span) {
            cx.tcx.node_span_lint(lint, hir_id, report_span(span), |diag| {
                diag.primary_message(format!("reaches `{real}`, outside the program"));
                diag.note("a run must depend on nothing but its seed");
            });
        }
    }

    /// Report a value that holds a raw pointer, before and after any coercion, since
    /// a reference can become one with no cast: `core::ptr::hash(&x, &mut state)`.
    fn check_pointer_value<'tcx>(&mut self, cx: &LateContext<'tcx>, expr: &Expr<'tcx>) {
        let typeck = cx.typeck_results();
        let types = [typeck.expr_ty_opt(expr), typeck.expr_ty_adjusted_opt(expr)];
        let holds_one = |held: ty::Ty<'tcx>| {
            held.walk().filter_map(|part| part.as_type()).any(|part| match part.kind() {
                ty::RawPtr(..) => true,
                ty::Adt(adt, _) => cx.tcx.is_diagnostic_item(sym::NonNull, adt.did()),
                _ => false,
            })
        };
        if !types.into_iter().flatten().any(holds_one) {
            return;
        }
        let lint = address::NONDETERMINISTIC_POINTER_VALUE;
        if self.first_report(lint, expr.hir_id, expr.span) {
            cx.tcx.node_span_lint(lint, expr.hir_id, report_span(expr.span), |diag| {
                diag.primary_message("value holds a raw pointer");
                diag.note("without unsafe, all that code can do with a pointer is read its address, which differs on every run");
            });
        }
    }

    /// Report a function pointer handed to what prints or hashes it: to a generic
    /// bound, which is how `{:?}` and `Hash::hash` both ask, or as `dyn Debug`, which
    /// is how `#[derive(Debug)]` does.
    fn check_function_address<'tcx>(&mut self, cx: &LateContext<'tcx>, expr: &Expr<'tcx>) {
        let tcx = cx.tcx;
        let typeck = cx.typeck_results();
        let holds_one = |held: ty::Ty<'tcx>| {
            held.walk()
                .filter_map(|part| part.as_type())
                .any(|part| matches!(part.kind(), ty::FnPtr(..)))
        };
        let reads = |def_id: DefId| READS_AN_ADDRESS.contains(&real_path(cx, def_id).as_str());

        let called = match &expr.kind {
            ExprKind::Path(qpath) => cx.qpath_res(qpath, expr.hir_id).opt_def_id(),
            ExprKind::MethodCall(..) => typeck.type_dependent_def_id(expr.hir_id),
            _ => None,
        };
        let is_function = |&def_id: &DefId| matches!(tcx.def_kind(def_id), DefKind::Fn | DefKind::AssocFn);
        let by_bound = called.filter(is_function).is_some_and(|def_id| {
            let args = typeck.node_args(expr.hir_id);
            args.len() == tcx.generics_of(def_id).count()
                && tcx
                    .predicates_of(def_id)
                    .instantiate(tcx, args)
                    .predicates
                    .iter()
                    .filter_map(|clause| clause.as_trait_clause())
                    .any(|bound| holds_one(bound.skip_binder().self_ty()) && reads(bound.def_id()))
        });

        let mut before = typeck.expr_ty_opt(expr);
        let by_coercion = typeck.expr_adjustments(expr).iter().any(|step| {
            let from = before.replace(step.target);
            matches!(step.kind, Adjust::Pointer(PointerCoercion::Unsize))
                && from.is_some_and(holds_one)
                && step.target.walk().filter_map(|part| part.as_type()).any(|part| {
                    matches!(part.kind(), ty::Dynamic(traits, ..)
                        if traits.principal_def_id().is_some_and(reads))
                })
        });

        let lint = address::NONDETERMINISTIC_FUNCTION_ADDRESS;
        if (by_bound || by_coercion) && self.first_report(lint, expr.hir_id, expr.span) {
            cx.tcx.node_span_lint(lint, expr.hir_id, report_span(expr.span), |diag| {
                diag.primary_message("function pointer printed or hashed");
                diag.note("that reads its address, which moves with the binary's load address on every run");
            });
        }
    }

    /// Record a site without conflating distinct expressions or lint scopes.
    fn first_report(&mut self, lint: &'static Lint, hir_id: HirId, span: Span) -> bool {
        self.reported.insert((lint.name, hir_id, span))
    }
}

impl<'tcx> LateLintPass<'tcx> for Determinism {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        for (place, entry) in ENTRIES.iter().enumerate() {
            for def_id in definitions_named(cx.tcx, entry.path) {
                self.named.entry(def_id).or_default().push(place);
            }
        }
        world::check_conditional_code(cx);
    }

    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        if matches!(item.kind, ItemKind::ForeignMod { .. } | ItemKind::GlobalAsm { .. }) {
            leaves_the_language(cx, item.hir_id(), item.span);
        }
    }

    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        self.check_pointer_value(cx, expr);
        self.check_function_address(cx, expr);
        if matches!(expr.kind, ExprKind::InlineAsm(_)) {
            leaves_the_language(cx, expr.hir_id, expr.span);
        }
        if let Some(def_id) = expr.callee_def_id(cx) {
            if debug_paths_enabled() {
                debug_output(
                    cx,
                    format_args!("determinism-debug: call -> {}", def_path_string(cx, def_id)),
                );
            }
            // Rewrite only the path, preserving generics and arguments.
            let rewrite = expr.callee_path_span_without_args();
            self.check_def_with_rewrite(
                cx,
                def_id,
                Form::Call,
                Site {
                    hir_id: expr.hir_id,
                    span: expr.span,
                    rewrite_span: rewrite,
                    result_ty: Some(cx.typeck_results().expr_ty(expr)),
                    function_value: false,
                },
            );
        }
        if let ExprKind::Path(qpath) = &expr.kind {
            // The enclosing call already reports its callee; other function
            // paths are references such as bindings and callback arguments.
            let direct_callee = matches!(cx.tcx.parent_hir_node(expr.hir_id),
                Node::Expr(parent) if matches!(parent.kind,
                    ExprKind::Call(callee, _) if callee.hir_id == expr.hir_id));
            if !direct_callee {
                if let Some(def_id) = cx.qpath_res(qpath, expr.hir_id).opt_def_id() {
                    let (form, definition) = if matches!(cx.tcx.def_kind(def_id), DefKind::Ctor(..))
                    {
                        (Form::Type, cx.tcx.parent(def_id))
                    } else {
                        (Form::Call, def_id)
                    };
                    self.check_def_with_rewrite(
                        cx,
                        definition,
                        form,
                        Site {
                            hir_id: expr.hir_id,
                            span: expr.span,
                            rewrite_span: None,
                            result_ty: None,
                            function_value: true,
                        },
                    );
                }
            }
        }
        if let ExprKind::Cast(source, _) = expr.kind {
            self.check_address_cast(cx, expr, source);
        }
    }

    fn check_ty(&mut self, cx: &LateContext<'tcx>, ty: &'tcx Ty<'tcx, AmbigArg>) {
        if let TyKind::Path(QPath::Resolved(_, path)) = ty.kind {
            if let Some(def_id) = path.res.opt_def_id() {
                // Preserve generic arguments when replacing the type path.
                let rewrite = Some(path_span_without_args(path));
                self.check_def_with_rewrite(
                    cx,
                    def_id,
                    Form::Type,
                    Site {
                        hir_id: ty.hir_id,
                        span: ty.span,
                        rewrite_span: rewrite,
                        result_ty: None,
                        function_value: false,
                    },
                );
            }
        }
    }
}

/// Resolved-call and rewrite-span views of one HIR expression.
trait CallExpression<'tcx> {
    /// Definition called by this expression, if statically known.
    fn callee_def_id(&self, cx: &LateContext<'tcx>) -> Option<DefId>;
    /// Callee path excluding generic arguments, when a path can be rewritten.
    fn callee_path_span_without_args(&self) -> Option<Span>;
}

impl<'tcx> CallExpression<'tcx> for Expr<'tcx> {
    /// Resolve the callee of a call or method call to its definition.
    fn callee_def_id(&self, cx: &LateContext<'tcx>) -> Option<DefId> {
        match self.kind {
            ExprKind::Call(callee, _) => match &callee.kind {
                ExprKind::Path(qpath) => cx.qpath_res(qpath, callee.hir_id).opt_def_id(),
                ExprKind::ConstBlock(_)
                | ExprKind::Array(_)
                | ExprKind::Call(..)
                | ExprKind::MethodCall(..)
                | ExprKind::Use(..)
                | ExprKind::Tup(_)
                | ExprKind::Binary(..)
                | ExprKind::Unary(..)
                | ExprKind::Lit(_)
                | ExprKind::Cast(..)
                | ExprKind::Type(..)
                | ExprKind::DropTemps(_)
                | ExprKind::Let(_)
                | ExprKind::If(..)
                | ExprKind::Loop(..)
                | ExprKind::Match(..)
                | ExprKind::Closure(_)
                | ExprKind::Block(..)
                | ExprKind::Assign(..)
                | ExprKind::AssignOp(..)
                | ExprKind::Field(..)
                | ExprKind::Index(..)
                | ExprKind::AddrOf(..)
                | ExprKind::Break(..)
                | ExprKind::Continue(_)
                | ExprKind::Ret(_)
                | ExprKind::Become(_)
                | ExprKind::InlineAsm(_)
                | ExprKind::OffsetOf(..)
                | ExprKind::Struct(..)
                | ExprKind::Repeat(..)
                | ExprKind::Yield(..)
                | ExprKind::UnsafeBinderCast(..)
                | ExprKind::Err(_) => None,
            },
            ExprKind::MethodCall(..) => cx.typeck_results().type_dependent_def_id(self.hir_id),
            ExprKind::ConstBlock(_)
            | ExprKind::Array(_)
            | ExprKind::Use(..)
            | ExprKind::Tup(_)
            | ExprKind::Binary(..)
            | ExprKind::Unary(..)
            | ExprKind::Lit(_)
            | ExprKind::Cast(..)
            | ExprKind::Type(..)
            | ExprKind::DropTemps(_)
            | ExprKind::Let(_)
            | ExprKind::If(..)
            | ExprKind::Loop(..)
            | ExprKind::Match(..)
            | ExprKind::Closure(_)
            | ExprKind::Block(..)
            | ExprKind::Assign(..)
            | ExprKind::AssignOp(..)
            | ExprKind::Field(..)
            | ExprKind::Index(..)
            | ExprKind::Path(_)
            | ExprKind::AddrOf(..)
            | ExprKind::Break(..)
            | ExprKind::Continue(_)
            | ExprKind::Ret(_)
            | ExprKind::Become(_)
            | ExprKind::InlineAsm(_)
            | ExprKind::OffsetOf(..)
            | ExprKind::Struct(..)
            | ExprKind::Repeat(..)
            | ExprKind::Yield(..)
            | ExprKind::UnsafeBinderCast(..)
            | ExprKind::Err(_) => None,
        }
    }
    /// The span of a call's callee path, excluding generic arguments.
    ///
    /// `None` when the callee has no path to rewrite — a method call, or a callee
    /// computed by an expression — in which case no suggestion is offered at all.
    /// Substituting a path over something that is not a path produces broken code,
    /// and a machine-applicable rewrite is applied without review.
    fn callee_path_span_without_args(&self) -> Option<Span> {
        let ExprKind::Call(callee, _) = self.kind else {
            return None;
        };
        let ExprKind::Path(qpath) = &callee.kind else {
            return None;
        };
        match qpath {
            QPath::Resolved(_, path) => Some(path_span_without_args(path)),
            // `SystemTime::now` is type-relative: the type is the qself and `now`
            // is the trailing segment, with any turbofish attached to the segment.
            QPath::TypeRelative(qself, segment) => Some(qself.span.to(segment.ident.span)),
        }
    }
}

impl<'tcx> Site<'tcx> {
    /// Diagnostics must flow through the standard lint API for `#[expect]`
    /// expectations to be honoured. Never emit raw.
    fn emit(self, cx: &LateContext<'tcx>, entry: &Entry, rendered_path: &str) {
        let from_macro = self.span.from_expansion();
        let span = report_span(self.span);

        cx.tcx.node_span_lint(entry.lint, self.hir_id, span, |diag| {
        diag.primary_message(match (entry.label, entry.form) {
            (Some(label), _) => format!("nondeterministic {label}"),
            (None, Form::Call) if !self.function_value => format!("call to nondeterministic `{rendered_path}`"),
            (None, Form::Call) => format!("reference to nondeterministic `{rendered_path}`"),
            (None, Form::Type) => format!("use of nondeterministic `{rendered_path}`"),
        });
        diag.note(entry.reason);
        diag.help(format!(
            "if intentional, use `#[expect({})]` to record the exception",
            entry.lint.name_lower(),
        ));

        // Never offer a rewrite for macro-generated code. The span now points
        // at the macro call, so applying a suggestion there would replace the
        // whole invocation rather than the offending expression.
        if from_macro {
            if entry.replacement.is_some() {
                diag.note(
                    "the flagged expression comes from a macro expansion, so no rewrite is offered",
                );
            }
            diag.help(
                "change the macro argument to use a deterministic value",
            );
            return;
        }

        match (entry.replacement, self.rewrite_span) {
            // A fully-qualified path, deliberately: no `use` statement is
            // needed and no import block or manifest is edited, so the fix
            // stays a single same-file span — which is what rustfix applies
            // reliably.
            (Some((replacement, applicability)), Some(rewrite_span)) => {
                if applicability == Applicability::MachineApplicable && !runtime_item(cx, replacement).is_some_and(|definition| matches!(cx.tcx.def_kind(definition), DefKind::Fn)) {
                    diag.help(format!(
                        "automatic fix requires `{replacement}`; add the runtime dependency \
                         with `cargo add temper-sdk` in this package, then rerun \
                         `cargo determinism fix`",
                    ));
                    return;
                }
                if entry.lint.name == rand::NONDETERMINISTIC_RANDOM_VALUE.name
                    && !self.implements_random(cx)
                {
                    diag.help(format!(
                        "use `{replacement}` only after ensuring the result type implements \
                         `temper_sdk::determinism::rand::Random`; no automatic fix is offered \
                         because that bound could not be proven",
                    ));
                    return;
                }
                diag.span_suggestion(
                    rewrite_span,
                    "use the deterministic replacement",
                    replacement,
                    applicability,
                );
                if applicability == Applicability::MaybeIncorrect {
                    if entry.lint.name == rand::NONDETERMINISTIC_RANDOM_VALUE.name {
                        diag.note("this rewrite requires review: SDK randomness is not cryptographic and seeded output is predictable; do not use it for secrets, tokens, or nonces");
                    } else {
                        diag.note("this rewrite is not applied automatically because it is observable in a signature");
                    }
                }
            }
            // A replacement exists but there is nothing safe to substitute it
            // over, so describe it instead of risking a broken rewrite.
            (Some((replacement, _)), None) => {
                diag.help(format!(
                    "consider `{replacement}` instead; changing a function value can change \
                     its type, so no automatic fix is offered"
                ));
            }
            (None, _) => {
                diag.help(match entry.lint.name {
                    name if name == time::NONDETERMINISTIC_SYSTEM_TIME_ELAPSED.name =>
                        "use `temper_sdk::determinism::time::now().duration_since(timestamp)` \
                         to measure elapsed time with the configured clock",
                    name if name == time::NONDETERMINISTIC_INSTANT_ELAPSED.name =>
                        "create the starting instant with `temper_sdk::determinism::time::Instant::now()` \
                         and use its `elapsed()` method; a std instant cannot be converted automatically",
                    _ => "no deterministic replacement exists for this API; restructure the code",
                });
            }
        }
    });
    }
    /// Prove the inferred result implements the SDK trait under current generic bounds.
    fn implements_random(&self, cx: &LateContext<'tcx>) -> bool {
        let Some(ty) = self.result_ty else {
            return false;
        };
        let Some(trait_id) = runtime_item(cx, "::temper_sdk::determinism::rand::Random") else {
            return false;
        };
        if !matches!(cx.tcx.def_kind(trait_id), DefKind::Trait) {
            return false;
        }
        let (infcx, param_env) = cx.tcx.infer_ctxt().build_with_typing_env(cx.typing_env());
        infcx
            .type_implements_trait(trait_id, [ty], param_env)
            .must_apply_modulo_regions()
    }
}
/// The span of `path` up to its last identifier, excluding generic arguments.
///
/// Used as the rewrite target for a type, so a suggestion replaces
/// `std::collections::HashMap` and leaves `<u8, u8>` in place.
fn path_span_without_args(path: &rustc_hir::Path<'_>) -> Span {
    // Include a leading global separator, but leave generic arguments intact.
    path.segments
        .last()
        .map_or(path.span, |last| path.span.with_hi(last.ident.span.hi()))
}

/// Where to report a diagnostic for `span`.
///
/// Inside a macro expansion, report at the user's call site instead. rustc
/// discards a lint emitted at a span belonging to a std macro expansion, which
/// is where `{:p}` lives once `format_args!` has been desugared, so without
/// this the rule would silently never fire. An `#[expect]` also has to be
/// writable where the user can see the code.
fn report_span(span: Span) -> Span {
    if span.from_expansion() {
        span.source_callsite()
    } else {
        span
    }
}

/// Report what leaves the language altogether, and has no path to show.
fn leaves_the_language(cx: &LateContext<'_>, hir_id: HirId, span: Span) {
    cx.tcx.node_span_lint(world::NONDETERMINISTIC_WORLD_ACCESS, hir_id, report_span(span), |diag| {
        diag.primary_message("leaves the language by `extern` or `asm!`");
        diag.note("a run must depend on nothing but its seed");
    });
}

/// Surface debug-output failures through the compiler's diagnostic channel.
fn debug_output(cx: &LateContext<'_>, message: fmt::Arguments<'_>) {
    if let Err(error) = writeln!(io::stderr().lock(), "{message}") {
        cx.sess()
            .dcx()
            .err(format!("could not write determinism debug output: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::{Applicability, ALL_LINTS, ENTRIES};

    #[test]
    fn every_lint_has_nondeterministic_prefix() {
        for lint in ALL_LINTS.iter() {
            assert!(
                lint.name_lower().starts_with("nondeterministic_"),
                "lint {} must use the determinism namespace",
                lint.name
            );
        }
    }

    #[test]
    fn only_compatible_replacements_are_machine_applicable() {
        for entry in ENTRIES {
            let expected = match entry.lint.name_lower().as_str() {
                "nondeterministic_system_time_now" => Some(Applicability::MachineApplicable),
                "nondeterministic_instant_now"
                | "nondeterministic_random_value"
                | "nondeterministic_thread_rng"
                | "nondeterministic_random_hash_state"
                | "nondeterministic_default_hasher"
                | "nondeterministic_hash_map_type"
                | "nondeterministic_hash_set_type" => Some(Applicability::MaybeIncorrect),
                _ => None,
            };
            assert_eq!(
                entry.replacement.map(|(_, applicability)| applicability),
                expected,
                "{}",
                entry.lint.name
            );
        }
    }
}
