//! Reject unsupported editions without breaking Cargo's compiler probes.

#![cfg(test)]

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::{env, fs, process};

#[test]
fn edition_support_applies_to_check_and_fix() {
    let scratch = env::temp_dir().join(format!("determinism-editions-{}", process::id()));
    fs::create_dir_all(&scratch).unwrap();
    let sysroot = PathBuf::from(env!("DETERMINISM_SYSROOT"));
    for fix in [false, true] {
        for edition in [None, Some("2015"), Some("2018"), Some("2021"), Some("2024")] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_determinism-linter-driver"));
            cmd.env(
                if cfg!(target_os = "macos") {
                    "DYLD_FALLBACK_LIBRARY_PATH"
                } else {
                    "LD_LIBRARY_PATH"
                },
                sysroot.join("lib"),
            );
            if fix {
                cmd.env("DETERMINISM_FIX", "1");
            } else {
                cmd.env_remove("DETERMINISM_FIX");
            }
            cmd.args([
                "--crate-type=lib",
                "--emit=metadata",
                "--crate-name=edition_fixture",
                "--error-format=json",
            ]);
            if let Some(value) = edition {
                cmd.arg(format!("--edition={value}"));
            }
            cmd.arg("--out-dir")
                .arg(&scratch)
                .arg("-")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut child = cmd.spawn().unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(b"pub fn value() -> u8 { 1 }")
                .unwrap();
            let output = child.wait_with_output().unwrap();
            let diagnostics = String::from_utf8(output.stderr).unwrap();
            let supported = edition.is_some_and(|value| value != "2015");
            assert_eq!(
                output.status.success(),
                supported,
                "edition={edition:?}, fix={fix}: {diagnostics}"
            );
            if !supported {
                assert!(
                    diagnostics.contains("Rust 2015 is not supported"),
                    "{diagnostics}"
                );
                assert!(!diagnostics.contains("MachineApplicable"), "{diagnostics}");
            }
        }
    }
    let output = Command::new(env!("CARGO_BIN_EXE_determinism-linter-driver"))
        .env(
            if cfg!(target_os = "macos") {
                "DYLD_FALLBACK_LIBRARY_PATH"
            } else {
                "LD_LIBRARY_PATH"
            },
            sysroot.join("lib"),
        )
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(scratch).unwrap();
}
