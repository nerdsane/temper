//! rustc driver implementing the determinism lints.

#![feature(rustc_private)]

extern crate rustc_ast;
extern crate rustc_driver;
extern crate rustc_errors;
extern crate rustc_hir;
extern crate rustc_infer;
extern crate rustc_interface;
extern crate rustc_lexer;
extern crate rustc_lint;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;
extern crate rustc_trait_selection;

mod denylist;
mod lints;
mod path;

use rustc_driver::{Callbacks, Compilation};
use rustc_interface::interface::{Compiler, Config};
use rustc_lint::LintId;
use rustc_session::config::Externs;
use rustc_span::Symbol;
use std::{env, path::Path, process::ExitCode};

/// Register determinism diagnostics and track mode-specific compilation state.
struct DeterminismCallbacks;

impl Callbacks for DeterminismCallbacks {
    fn after_crate_root_parsing(
        &mut self,
        compiler: &Compiler,
        _krate: &mut rustc_ast::Crate,
    ) -> Compilation {
        if compiler.sess.edition().is_rust_2015() {
            compiler.sess.dcx().fatal("Rust 2015 is not supported by the determinism linter; migrate this package to Rust 2018 or newer before running check or fix");
        }
        Compilation::Continue
    }

    fn config(&mut self, config: &mut Config) {
        // Load the runtime's metadata even before user code references it, so
        // automatic fixes can check whether their replacement API exists.
        config.opts.externs = Externs::new(
            config
                .opts
                .externs
                .iter()
                .map(|(name, original_entry)| {
                    let mut entry = original_entry.clone();
                    if name == "temper_sdk" {
                        entry.force = true;
                    }
                    (name.clone(), entry)
                })
                .collect(),
        );
        config.register_lints = Some(Box::new(move |sess, store| {
            // Target-specific Cargo rustflags can override build.rustflags,
            // including the frontend's mode cfg. Track the mode as well so
            // those configurations cannot reuse diagnostics of the other mode.
            sess.psess.env_depinfo.lock().insert((
                Symbol::intern("DETERMINISM_FIX"),
                env::var("DETERMINISM_FIX")
                    .ok()
                    .map(|value| Symbol::intern(&value)),
            ));
            // Cargo reuses a crate's diagnostics until something it tracks changes,
            // and the wrapper that made them is not among those. A caller can name
            // this driver here, so another driver's diagnostics are not replayed.
            sess.psess.env_depinfo.lock().insert((
                Symbol::intern("DETERMINISM_DRIVER"),
                env::var("DETERMINISM_DRIVER")
                    .ok()
                    .map(|value| Symbol::intern(&value)),
            ));
            let all = &*lints::ALL_LINTS;
            store.register_lints(all);
            let strict = &*lints::STRICT_LINTS;
            store.register_lints(strict);

            // Let callers enable every rule as `determinism`.
            store.register_group(
                true,
                "determinism",
                None,
                all.iter().map(|lint| LintId::of(lint)).collect(),
            );
            store.register_group(
                true,
                "determinism_strict",
                None,
                strict.iter().map(|lint| LintId::of(lint)).collect(),
            );

            store.register_late_pass(|_| Box::new(lints::Determinism::default()));
        }));
    }
}

/// Classify compiler-wrapper arguments without mistaking Rust source files for rustc.
trait RustcPath {
    /// Whether this argument names a rustc executable.
    fn is_rustc_path(&self) -> bool;
}

impl RustcPath for str {
    fn is_rustc_path(&self) -> bool {
        let path = Path::new(self);
        if self.starts_with('-')
            || path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"))
        {
            return false;
        }
        path.file_stem()
            .is_some_and(|stem| stem == "rustc" || stem == "rustc.exe")
    }
}

fn main() -> ExitCode {
    rustc_driver::install_ice_hook("https://github.com/nerdsane/temper/issues/new", |_| ());

    let mut args: Vec<String> = env::args().collect();

    // Cargo passes the real rustc as argv[1]; UI tests invoke us directly.
    if args.get(1).is_some_and(|arg| arg.as_str().is_rustc_path()) {
        args.remove(0);
    }

    if env::var_os("DETERMINISM_FIX").is_some() {
        args.push("-Wdeterminism".into());
    } else {
        args.push("-Dunfulfilled_lint_expectations".into());
    }

    // rustc needs the sysroot captured when this driver was built.
    if !args
        .iter()
        .any(|arg| arg == "--sysroot" || arg.starts_with("--sysroot="))
    {
        args.push("--sysroot".into());
        args.push(env!("DETERMINISM_SYSROOT").into());
    }

    rustc_driver::catch_with_exit_code(|| {
        rustc_driver::run_compiler(&args, &mut DeterminismCallbacks);
    })
}

#[cfg(test)]
mod tests {
    use super::RustcPath as _;

    #[test]
    fn recognizes_compiler_wrapper_arguments() {
        for path in ["rustc", "/toolchain/bin/rustc", "/toolchain/bin/rustc.exe"] {
            assert!(path.is_rustc_path(), "{path}");
        }
        for path in ["--version", "rustc.rs", "rustc.RS", "src/main.rs", "cargo"] {
            assert!(!path.is_rustc_path(), "{path}");
        }
    }
}
