//! Install and locate the pinned toolchain and driver.

use core::fmt;
use std::env;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The nightly used to build the driver and lint workspace crates.
pub const PINNED_TOOLCHAIN: &str = "nightly-2026-02-08";

/// Platform-specific executable filename for the driver.
pub const DRIVER_BINARY_NAME: &str = if cfg!(windows) {
    "determinism-linter-driver.exe"
} else {
    "determinism-linter-driver"
};

/// Driver executable and dynamic libraries needed to run it.
#[derive(Debug)]
pub struct Toolchain {
    /// Installed or explicitly configured driver executable.
    pub driver: PathBuf,
    /// Directory containing the rustc dylibs required by the driver.
    pub lib_dir: PathBuf,
}

/// Where `setup` gets the driver's source.
pub enum DriverSource {
    /// A local checkout.
    Path(PathBuf),
    /// Published on crates.io, optionally pinned to a version requirement.
    Registry(Option<String>),
}

impl DriverSource {
    /// Select the exact matching release unless the caller explicitly overrides it.
    fn add_source_args(&self, cmd: &mut Command) {
        match self {
            Self::Registry(version_req) => {
                cmd.arg("determinism-linter");
                cmd.args([
                    "--version",
                    version_req
                        .as_deref()
                        .unwrap_or(concat!("=", env!("CARGO_PKG_VERSION"))),
                ]);
            }
            Self::Path(path) => {
                cmd.arg("--path").arg(path);
            }
        }
    }

    /// Install the pinned toolchain and build the driver against it.
    pub fn setup(&self) -> Result<(), String> {
        let installed = rustup()
            .args(["toolchain", "list"])
            .output()
            .is_ok_and(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .any(|line| line.trim_start().starts_with(PINNED_TOOLCHAIN))
            });
        if installed {
            if let Err(failure) = status(format_args!(
                "determinism: toolchain {PINNED_TOOLCHAIN} already installed"
            )) {
                return Err(failure);
            }
        } else {
            if let Err(failure) = status(format_args!("determinism: installing toolchain {PINNED_TOOLCHAIN} (this does not change your default)")) { return Err(failure); }
            if let Err(failure) = run(rustup().args([
                "toolchain",
                "install",
                PINNED_TOOLCHAIN,
                "--profile",
                "minimal",
            ])) {
                return Err(failure);
            }
        }

        if let Err(failure) = status(format_args!(
            "determinism: ensuring rustc-dev and llvm-tools are present"
        )) {
            return Err(failure);
        }
        if let Err(failure) = run(rustup().args([
            "component",
            "add",
            "rustc-dev",
            "llvm-tools",
            "--toolchain",
            PINNED_TOOLCHAIN,
        ])) {
            return Err(failure);
        }

        let root = match driver_root() {
            Ok(completed) => completed,
            Err(failure) => return Err(failure),
        };
        if let Err(failure) = status(format_args!(
            "determinism: building determinism-linter into {} (one-time compile, a few minutes)",
            root.display()
        )) {
            return Err(failure);
        }
        let mut cmd = rustup();
        cmd.args(["run", PINNED_TOOLCHAIN, "cargo", "install"]);
        self.add_source_args(&mut cmd);
        cmd.arg("--root").arg(&root);
        cmd.arg("--locked");
        if let Err(failure) = run(&mut cmd) {
            return Err(failure);
        }

        if let Err(failure) = status(format_args!(
            "determinism: setup complete. Run `cargo determinism check`."
        )) {
            return Err(failure);
        }
        Ok(())
    }
}

/// Start a command using the rustup executable on PATH.
fn rustup() -> Command {
    Command::new("rustup")
}

/// Where `cargo determinism setup` installs the driver.
pub fn driver_root() -> Result<PathBuf, String> {
    if let Some(dir) = env::var_os("DETERMINISM_HOME") {
        return Ok(PathBuf::from(dir));
    }
    let home = match env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .ok_or_else(|| "neither HOME nor USERPROFILE is set; set DETERMINISM_HOME to the driver install directory".to_owned()) { Ok(completed) => completed, Err(failure) => return Err(failure), };
    Ok(Path::new(&home).join(".determinism"))
}

/// Execute a setup step, preserving command context when it fails.
fn run(cmd: &mut Command) -> Result<(), String> {
    let status = match cmd.status().map_err(|error| {
        format!(
            "failed to spawn {}: {error}",
            cmd.get_program().to_string_lossy()
        )
    }) {
        Ok(completed) => completed,
        Err(failure) => return Err(failure),
    };
    if !status.success() {
        return Err(format!(
            "{} exited with {}",
            cmd.get_program().to_string_lossy(),
            status.code().unwrap_or(-1)
        ));
    }
    Ok(())
}

/// Write one setup status line and retain output failures in the command result.
fn status(message: fmt::Arguments<'_>) -> Result<(), String> {
    writeln!(io::stdout().lock(), "{message}")
        .map_err(|error| format!("failed to write setup status: {error}"))
}

#[cfg(test)]
mod tests;
