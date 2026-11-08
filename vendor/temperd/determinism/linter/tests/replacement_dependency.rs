//! Integration coverage for replacement availability and generic bounds.

#![cfg(test)]
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, process};

/// Source of a crate compiled directly for dependency-resolution tests.
#[derive(Clone, Copy)]
enum FixtureSource<'source> {
    /// Existing SDK source, compiled with the same lint cap as before.
    File(&'source Path),
    /// A minimal mock API supplied through the compiler's standard input.
    Stdin(&'source [u8]),
}

fn assert_guidance(stderr: &str) {
    assert!(stderr.contains("cargo add temper-sdk"), "{stderr}");
    assert!(
        !stderr.contains("\"suggestion_applicability\":\"MachineApplicable\""),
        "{stderr}"
    );
}

/// Review suggestions remain available without being applied by cargo fix.
fn assert_review_required(diagnostics: &str) {
    assert!(
        diagnostics.contains("\"suggestion_applicability\":\"MaybeIncorrect\""),
        "{diagnostics}"
    );
    assert!(
        !diagnostics.contains("\"suggestion_applicability\":\"MachineApplicable\""),
        "{diagnostics}"
    );
}

#[test]
fn automatic_fixes_require_an_available_runtime_api() {
    let scratch = env::temp_dir().join(format!("determinism-dependency-{}", process::id()));
    fs::create_dir_all(&scratch).unwrap();
    let sysroot = PathBuf::from(env!("DETERMINISM_SYSROOT"));
    let runtime = scratch.join("libtemper_sdk.rlib");
    let diagnose = |dependency: Option<&str>, source: &str, random: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_determinism-linter-driver"));
        cmd.env(
            if cfg!(target_os = "macos") {
                "DYLD_FALLBACK_LIBRARY_PATH"
            } else {
                "LD_LIBRARY_PATH"
            },
            sysroot.join("lib"),
        )
        .env_remove("DETERMINISM_FIX")
        .args([
            "--edition=2021",
            "--crate-type=lib",
            "--emit=metadata",
            "--error-format=json",
        ])
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .arg("--out-dir")
        .arg(&scratch);
        if let Some(name) = dependency {
            cmd.arg("--extern")
                .arg(format!("{name}={}", runtime.display()));
        }
        if random {
            cmd.arg("--extern")
                .arg(format!("rand={}", scratch.join("librand.rlib").display()));
        }
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let compiled = child.wait_with_output().unwrap();
        assert!(!compiled.status.success());
        String::from_utf8(compiled.stderr).unwrap()
    };
    let clock = "pub fn clock() -> std::time::SystemTime { std::time::SystemTime::now() }";
    assert_guidance(&diagnose(None, clock, false));
    compile_fixture(
        &sysroot,
        &runtime,
        "temper_sdk",
        FixtureSource::File(Path::new("../../sdk/src/lib.rs")),
    );
    assert_guidance(&diagnose(Some("renamed_runtime"), clock, false));
    let clock_diagnostics = diagnose(Some("temper_sdk"), clock, false);
    assert!(
        clock_diagnostics.contains("\"suggestion_applicability\":\"MachineApplicable\""),
        "{clock_diagnostics}"
    );
    assert!(
        !clock_diagnostics.contains("cargo add temper-sdk"),
        "{clock_diagnostics}"
    );

    let instant_source = "pub fn clock() -> std::time::Instant { std::time::Instant::now() }";
    let instant_diagnostics = diagnose(Some("temper_sdk"), instant_source, false);
    assert_review_required(&instant_diagnostics);

    compile_fixture(
        &sysroot,
        &scratch.join("librand.rlib"),
        "rand",
        FixtureSource::Stdin(b"pub fn random<T>() -> T { panic!() }"),
    );
    let random_diagnostics = diagnose(
        Some("temper_sdk"),
        "pub fn value() -> u64 { rand::random() }",
        true,
    );
    assert_review_required(&random_diagnostics);
    assert!(
        random_diagnostics.contains("not cryptographic"),
        "{random_diagnostics}"
    );
    for source in [
        "pub fn value() -> char { rand::random() }",
        "pub fn value() -> (u32, bool) { rand::random() }",
        "pub fn value<T>() -> T { rand::random() }",
    ] {
        let stderr = diagnose(Some("temper_sdk"), source, true);
        assert!(
            stderr.contains("that bound could not be proven"),
            "{stderr}"
        );
        assert!(
            !stderr.contains("\"suggestion_applicability\":\"MachineApplicable\""),
            "{stderr}"
        );
    }
    fs::remove_dir_all(&scratch).unwrap();
}

/// Compile either SDK source or a mock dependency with identical output handling.
fn compile_fixture(sysroot: &Path, output: &Path, name: &str, source: FixtureSource<'_>) {
    let mut cmd = Command::new(sysroot.join("bin/rustc"));
    cmd.args(["--crate-name", name, "--crate-type=rlib", "--edition=2021"])
        .arg("-o")
        .arg(output)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match source {
        FixtureSource::File(path) => {
            cmd.arg("--cap-lints=allow").arg(path);
        }
        FixtureSource::Stdin(_) => {
            cmd.arg("-").stdin(Stdio::piped());
        }
    }
    let mut child = cmd.spawn().unwrap();
    if let FixtureSource::Stdin(bytes) = source {
        child.stdin.take().unwrap().write_all(bytes).unwrap();
    }
    let compiled = child.wait_with_output().unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
}
