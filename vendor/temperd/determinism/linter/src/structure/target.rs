//! What a package on the list builds.

use std::env;
use std::path::Path;

use rustc_hir::def_id::{CRATE_DEF_ID, LOCAL_CRATE};
use rustc_hir::CRATE_HIR_ID;
use rustc_lint::{LateContext, LateLintPass, LintContext as _};

use super::{report, OTHER_BINARIES};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a package with a build script, and a target that is not the package's own
    /// library or binary: an integration test or benchmark with `harness = false`, an
    /// example, a second binary but for those [`OTHER_BINARIES`] names, or a `[lib] name`
    /// of its choosing. Flags a package whose name is not the name of its directory, too.
    ///
    /// ### Why this is bad
    /// The list goes by package name, in the environment cargo sets. A build script can
    /// overwrite that with `cargo:rustc-env`, or switch code with `cargo:rustc-cfg`
    /// only when it sees a gate, and a package can take the name of a laxer row. A plain
    /// `main` under `tests/` is a test nothing else can recognize.
    pub STRUCTURE_TARGET,
    Allow,
    "a package builds more than its library and binary, or runs a build script"
}

rustc_session::declare_lint_pass!(Target => [STRUCTURE_TARGET]);

impl<'tcx> LateLintPass<'tcx> for Target {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        let found = |message: &str| {
            let at_the_crate = cx.tcx.def_span(CRATE_DEF_ID);
            report(
                cx,
                STRUCTURE_TARGET,
                CRATE_HIR_ID,
                at_the_crate,
                message.to_owned(),
            );
        };
        // Cargo sets this only for a package with a build script, and a build script can
        // add to what the compile sees but not take this away.
        if env::var_os("OUT_DIR").is_some() {
            found("this package has a build script, which can write what its compile sees, the row it is held to included");
        }
        // Cargo sets these for what it compiles, and outside cargo there is no target.
        let (Ok(package), Ok(directory), true) = (
            env::var("CARGO_PKG_NAME"),
            env::var("CARGO_MANIFEST_DIR"),
            env::var_os("CARGO_CRATE_NAME").is_some(),
        ) else {
            return;
        };
        let is_example = cx
            .sess()
            .io
            .output_dir
            .as_ref()
            .is_some_and(|out| out.ends_with("examples"));
        let is_test_or_benchmark = env::var_os("CARGO_TARGET_TMPDIR").is_some();
        let compiled_as = cx.tcx.crate_name(LOCAL_CRATE);
        let is_named_otherwise = compiled_as.as_str() != package.replace('-', "_")
            && !OTHER_BINARIES.contains(&(package.as_str(), compiled_as.as_str()));
        if is_example || is_test_or_benchmark || is_named_otherwise {
            found("a package on the list builds its library and its binary, under its own name, and nothing else");
        }
        if !Path::new(&directory).ends_with(&package) {
            found("this package does not have the name of its directory, and the list goes by the name");
        }
    }
}
