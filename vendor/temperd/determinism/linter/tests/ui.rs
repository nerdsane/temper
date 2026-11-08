//! UI tests for the determinism lints.
//!
//! `//~` annotations assert diagnostics at each site. `.fixed` files pin
//! machine-applicable rewrites.
//!
//! Regenerate snapshots after an intentional change:
//!
//! ```text
//! cd determinism/linter && cargo test --test ui -- --bless
//! ```

use std::path::{Path, PathBuf};

use std::env;
use ui_test::custom_flags::rustfix::RustfixMode;
use ui_test::dependencies::DependencyBuilder;
use ui_test::diagnostics::rustc::rustc_diagnostics_extractor;
use ui_test::{bless_output_files, error_on_output_conflict};
use ui_test::{color_eyre, Config};

/// Whether an output is a compiler-rendered diagnostic rather than a fix snapshot.
fn rendered_output(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("stderr" | "stdout")
    )
}

fn main() -> color_eyre::Result<()> {
    let mut config = Config::rustc("tests/ui");

    // Explicitly test suggestions a human has chosen to accept, including
    // type-changing replacements that cargo fix must not apply by default.
    config
        .custom_comments
        .insert("review-fix", |parser, _args, span| {
            parser.set_custom_once("rustfix", RustfixMode::Everything, span);
        });

    // Drive our own rustc rather than the toolchain's.
    config.program.program = PathBuf::from(env!("CARGO_BIN_EXE_determinism-linter-driver"));

    // The driver links rustc's dylibs. Integration tests do not go through the
    // shim, so the loader path is set here instead.
    let lib_dir = PathBuf::from(env!("DETERMINISM_SYSROOT")).join("lib");
    let loader_var = if cfg!(target_os = "macos") {
        "DYLD_FALLBACK_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    config
        .program
        .envs
        .push((loader_var.into(), Some(lib_dir.into())));

    // `cargo test` hands its own package's variables on to this process, and to the
    // driver a package's variables say what it is compiling. Fixtures set their own.
    for variable in [
        "OUT_DIR",
        "CARGO_PKG_NAME",
        "CARGO_MANIFEST_DIR",
        "CARGO_CRATE_NAME",
        "CARGO_TARGET_TMPDIR",
    ] {
        config.program.envs.push((variable.into(), None));
    }

    // `-Zui-testing` is what rustc's and clippy's own suites use: it makes
    // diagnostic rendering stable across compiler builds, so a snapshot does
    // not churn on unrelated compiler changes.
    config.program.args.push("-Zui-testing".into());

    config.diagnostic_extractor = |path, stderr| {
        let mut diagnostics = rustc_diagnostics_extractor(path, stderr);
        diagnostics
            .messages_from_unknown_file_or_line
            .retain(|message| {
                !(message.span.is_none()
                    && (message.message.ends_with("warnings emitted")
                        || message.message.ends_with("warning emitted")))
            });
        diagnostics
    };

    // Make `temper-sdk` available to fixtures as an `--extern`. Without it,
    // rustfix's recompile of a `.fixed` snapshot cannot resolve the suggested
    // path, so a rewrite could never be proven to compile.
    config.comment_defaults.base().set_custom(
        "dependencies",
        DependencyBuilder {
            crate_manifest_path: PathBuf::from("tests/fixture-dependencies/Cargo.toml"),
            ..DependencyBuilder::default()
        },
    );

    if env::args().any(|arg| arg == "--bless") {
        config.output_conflict_handling = |path, output, errors, test_config| {
            if !rendered_output(path) {
                bless_output_files(path, output, errors, test_config);
            }
        };
    } else {
        config.output_conflict_handling = |path, output, errors, test_config| {
            if !rendered_output(path) {
                error_on_output_conflict(path, output, errors, test_config);
            }
        };
    }

    ui_test::run_tests(config)
}
