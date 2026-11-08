//! Stable frontend for the determinism lint driver.

mod toolchain;

use std::env;
use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use toolchain::PINNED_TOOLCHAIN;

/// Arguments accepted by the Cargo subcommand frontend.
#[derive(clap::Parser)]
#[command(
    name = "cargo determinism",
    bin_name = "cargo determinism",
    about = "Lint for nondeterministic API usage",
    after_help = "Environment:\n  DETERMINISM_DRIVER_PATH  Override the installed driver binary.\n  DETERMINISM_HOME         Driver install root (default ~/.determinism)."
)]
struct Cli {
    /// Operation to perform with the determinism driver.
    #[command(subcommand)]
    command: Subcommand,
}

/// Driver installation and lint modes exposed to users.
#[derive(clap::Subcommand)]
enum Subcommand {
    /// Check this workspace, failing on findings and stale #[expect] attributes.
    #[command(display_order = 1)]
    Check {
        /// Arguments forwarded to cargo check.
        #[arg(allow_hyphen_values = true, trailing_var_arg = true)]
        cargo_args: Vec<String>,
    },
    /// Apply machine-applicable fixes using cargo fix.
    #[command(display_order = 2)]
    Fix {
        /// Arguments forwarded to cargo fix.
        #[arg(allow_hyphen_values = true, trailing_var_arg = true)]
        cargo_args: Vec<String>,
    },
    /// Install the pinned nightly and driver without changing your default toolchain.
    #[command(display_order = 0)]
    Setup {
        /// Build the driver from a local checkout.
        #[arg(long, value_name = "DIR")]
        path: Option<PathBuf>,
        /// Install this driver version from crates.io.
        #[arg(long, value_name = "REQ", conflicts_with = "path")]
        version: Option<String>,
    },
}

/// Cargo flags that participate in the determinism mode fingerprint.
trait CommandMode {
    /// Add the mode cfg while preserving environment/config precedence.
    fn add_mode_flag(&mut self, mode: &str, encoded: Option<OsString>, plain: Option<OsString>);
}

impl CommandMode for Command {
    /// Make lint severity part of Cargo's compilation fingerprint without replacing
    /// the caller's flags. Cargo merges config arrays when neither env override is set.
    fn add_mode_flag(&mut self, mode: &str, encoded: Option<OsString>, plain: Option<OsString>) {
        let flag = format!("--cfg=temper_determinism_{mode}");
        if let Some(mut flags) = encoded {
            if !flags.is_empty() {
                flags.push("\x1f");
            }
            flags.push(flag);
            self.env("CARGO_ENCODED_RUSTFLAGS", flags);
        } else if let Some(mut flags) = plain {
            flags.push(" ");
            flags.push(flag);
            self.env("RUSTFLAGS", flags);
        } else {
            self.arg("--config")
                .arg(format!("build.rustflags=[\"{flag}\"]"));
        }
    }
}

impl toolchain::Toolchain {
    /// Explain the compiler selection without attributing every failure to version skew.
    fn failure_note(&self) -> String {
        format!("cargo determinism: driver {} used {PINNED_TOOLCHAIN}. If the diagnostics require a newer Rust feature or edition, use a determinism release with a compatible compiler pin or exclude the affected package.", self.driver.display())
    }
}

fn main() -> ExitCode {
    use clap::Parser as _;

    // Cargo includes the subcommand name in argv.
    let mut args = env::args_os().peekable();
    let program = args.next();
    if args.peek().is_some_and(|arg| arg == "determinism") {
        args.next();
    }
    let cli = Cli::parse_from(program.into_iter().chain(args));
    let result = match cli.command {
        Subcommand::Setup { version, path } => {
            let source = path.map_or(
                toolchain::DriverSource::Registry(version),
                toolchain::DriverSource::Path,
            );
            source.setup().map(|()| ExitCode::SUCCESS)
        }
        Subcommand::Check { cargo_args } => run_cargo("check", &cargo_args),
        Subcommand::Fix { cargo_args } => run_cargo("fix", &cargo_args),
    };

    match result {
        Ok(code) => code,
        Err(message) => {
            if writeln!(io::stderr().lock(), "cargo determinism: {message}").is_err() {
                return ExitCode::from(2);
            }
            ExitCode::FAILURE
        }
    }
}

/// Build a Cargo command that lints workspace members but not dependencies.
#[must_use]
#[inline]
pub fn cargo_with_driver(
    subcommand: &str,
    forwarded: &[String],
    tc: &toolchain::Toolchain,
) -> Command {
    let mut cmd = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.arg(subcommand);
    cmd.args(forwarded);

    cmd.env("RUSTC_WORKSPACE_WRAPPER", &tc.driver);
    cmd.add_mode_flag(
        subcommand,
        env::var_os("CARGO_ENCODED_RUSTFLAGS"),
        env::var_os("RUSTFLAGS"),
    );

    if subcommand == "fix" {
        // Cargo fix needs warnings so it can apply suggestions before rechecking.
        cmd.env("DETERMINISM_FIX", "1");
        // Driver upgrades can leave incompatible incremental lint state behind.
        cmd.env("CARGO_INCREMENTAL", "0");
    } else {
        cmd.env_remove("DETERMINISM_FIX");
    }

    // Cargo and the driver must use the same compiler metadata format.
    cmd.env("RUSTUP_TOOLCHAIN", toolchain::PINNED_TOOLCHAIN);

    // The driver dynamically links rustc.
    let key = if cfg!(windows) {
        "PATH"
    } else if cfg!(target_os = "macos") {
        "DYLD_FALLBACK_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let mut value = OsString::from(&tc.lib_dir);
    if let Some(existing) = env::var_os(key) {
        if !existing.is_empty() {
            value.push(if cfg!(windows) { ";" } else { ":" });
            value.push(existing);
        }
    }
    cmd.env(key, value);

    // Do not invalidate the user's normal Cargo cache.
    if !forwarded
        .iter()
        .any(|arg| arg == "--target-dir" || arg.starts_with("--target-dir="))
    {
        cmd.arg("--target-dir");
        cmd.arg(target_dir());
    }

    cmd
}

#[must_use]
/// Isolated lint build directory beneath Cargo's normal target directory.
#[inline]
pub fn target_dir() -> PathBuf {
    PathBuf::from(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()))
        .join("determinism")
}

/// Run Cargo with the resolved driver and propagate its success status.
fn run_cargo(subcommand: &str, forwarded: &[String]) -> Result<ExitCode, String> {
    let out = match Command::new("rustup")
        .args(["run", PINNED_TOOLCHAIN, "rustc", "--print", "sysroot"])
        .output()
        .map_err(|error| format!("failed to run rustup: {error}\n\nRun `cargo determinism setup` to install the pinned toolchain."))
    {
        Ok(completed) => completed,
        Err(failure) => return Err(failure),
    };
    if !out.status.success() {
        return Err(format!(
            "`rustup run {PINNED_TOOLCHAIN} rustc --print sysroot` failed:\n{}\n\nRun `cargo determinism setup` to install the pinned toolchain.",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let sysroot = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim().to_owned());
    let lib_dir = sysroot.join("lib");

    // A local driver supports development without an install step.
    let driver = if let Some(configured_path) = env::var_os("DETERMINISM_DRIVER_PATH") {
        let path = PathBuf::from(configured_path);
        if !path.is_file() {
            return Err(format!(
                "DETERMINISM_DRIVER_PATH points at {}, which is not a file",
                path.display()
            ));
        }
        path
    } else {
        let path = (match toolchain::driver_root() {
            Ok(completed) => completed,
            Err(failure) => return Err(failure),
        })
        .join("bin")
        .join(toolchain::DRIVER_BINARY_NAME);
        if !path.is_file() {
            return Err(format!(
                "determinism driver not found at {}\n\n\
                     Run `cargo determinism setup` to install it.",
                path.display()
            ));
        }
        path
    };

    let tc = toolchain::Toolchain { driver, lib_dir };

    let status = match cargo_with_driver(subcommand, forwarded, &tc)
        .status()
        .map_err(|error| format!("failed to run cargo: {error}"))
    {
        Ok(completed) => completed,
        Err(failure) => return Err(failure),
    };
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        if writeln!(io::stderr().lock(), "{}", tc.failure_note()).is_err() {
            return Err("failed to write toolchain compatibility note".to_owned());
        }
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests;
