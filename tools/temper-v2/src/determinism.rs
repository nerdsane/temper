//! `temper-v2 determinism`: the pinned runtime's determinism linter over every crate that must be
//! deterministic (C-02). It is a rustc driver and judges resolved paths, so what fools the token scan
//! in `source.rs` does not fool it. The scan stays, for the files, sockets and processes this has no
//! lint for. Exit 1 is a finding and exit 2 means it could not run, as in `structure.rs`.

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::iter;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::json::Json;
use crate::structure::{deterministic_crates, members, real_path, verdict};
use crate::{Result, cargo, clean_env, repo_root, run_in_box, toml};

/// The driver's own workspace, with its own `rust-toolchain.toml`.
const LINTER: &str = "vendor/temperd/determinism/linter";
const DRIVER: &str = "determinism-linter-driver";
/// A crate can lower a lint's level, and the attribute that does can hide from the scan that refuses
/// it. A forced level stays whatever a crate says, and at a warning one finding does not hide the next.
/// Cargo hands this to plain rustc too, where the pinned runtime's crates ignore a name they don't know.
const FORCED: &str = r#"build.rustflags=["--force-warn=determinism"]"#;
/// Dev is what the simulator runs and release is what ships, and each compiles what the other does not.
const PROFILES: [&[&str]; 2] = [&[], &["--release"]];
/// The one finding the gate keeps: C-17's own scenario decides in hash order on purpose, to show that
/// one seed run twice tells. It must be there, at one place: a second one is a finding, and none at all
/// means this entry is stale or the driver did not read the tree.
const KEPT_FILE: &str = "scenarios/sim/foundation/plant_hashmap_decision_changes_the_trace.rs";
const KEPT_LINT: &str = "nondeterministic_hash_map_type";

struct Linter {
    channel: String,
    driver: PathBuf,
    library_path: OsString,
}

impl Linter {
    /// Builds the driver from the tree. In the linter's directory rustup reads its toolchain file and
    /// fetches what that names, so a toolchain that can't be had stops here and says so.
    fn build(root: &Path, target: &Path) -> Result<Linter> {
        let dir = root.join(LINTER);
        let channel = pinned_channel(&dir)?;
        let mut rustc = Command::new("rustc");
        clean_env(&mut rustc).args(["--print", "sysroot"]).current_dir(&dir);
        let sysroot = run(&mut rustc).map_err(|why| {
            format!("the determinism linter's toolchain {channel} can't be had, so nothing was linted: {why}")
        })?;
        let sysroot = String::from_utf8_lossy(&sysroot.stdout).trim().to_string();

        let mut build = cargo();
        build
            .args(["build", "--locked", "--bin", DRIVER])
            .env("CARGO_TARGET_DIR", target)
            .current_dir(&dir);
        run(&mut build).map_err(|why| format!("the determinism linter did not build with {channel}: {why}"))?;

        // The driver links this toolchain's rustc as a dynamic library.
        let inherited = env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
        let paths = iter::once(Path::new(&sysroot).join("lib")).chain(env::split_paths(&inherited));
        Ok(Linter {
            channel,
            driver: target.join("debug").join(DRIVER),
            library_path: env::join_paths(paths).map_err(|e| e.to_string())?,
        })
    }

    /// `cargo check` under the driver, which cargo uses for workspace members alone, as
    /// `cargo determinism check` has it. Every target and feature, so nothing compiled goes unread.
    fn check(&self, root: &Path, crates: &BTreeSet<String>, target: &Path, profile: &[&str]) -> Result<Output> {
        let mut command = cargo();
        command
            .args(["check", "--quiet", "--locked", "--all-targets", "--all-features"])
            .args(["--message-format=json", "--config", FORCED])
            .args(profile);
        for name in crates {
            command.args(["-p", name]);
        }
        command
            .env("RUSTUP_TOOLCHAIN", &self.channel)
            .env("RUSTC_WORKSPACE_WRAPPER", &self.driver)
            .env("LD_LIBRARY_PATH", &self.library_path)
            .env("CARGO_TARGET_DIR", target)
            .current_dir(root)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cargo check: {e}"))
    }
}

fn pinned_channel(linter: &Path) -> Result<String> {
    let path = linter.join("rust-toolchain.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let entries = toml::entries(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let channel = entries.into_iter().find(|(key, _)| key == "toolchain.channel");
    channel
        .map(|(_, value)| value)
        .ok_or_else(|| format!("{} names no channel", path.display()))
}

/// Runs a command with nothing on its input. Not running, or failing, is its stderr as an error.
fn run(command: &mut Command) -> Result<Output> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out)
}

/// One place a lint fired, whichever of a crate's targets reported it.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Finding {
    shown: String,
    file: String,
    lint: String,
}

fn messages(stdout: &[u8]) -> Vec<Json> {
    let text = String::from_utf8_lossy(stdout);
    text.lines().filter_map(|line| Json::parse(line).ok()).collect()
}

/// What the driver reports: its own lints, and an expectation no finding met. The compiler's error
/// code is what says so, and not any text the code can print.
fn findings(lines: &[Json]) -> BTreeSet<Finding> {
    let mut found = BTreeSet::new();
    for message in lines.iter().map(|line| line.get("message")) {
        let lint = message.get("code").get("code").str().unwrap_or_default();
        if !lint.starts_with("nondeterministic_") && lint != "unfulfilled_lint_expectations" {
            continue;
        }
        let spans = message.get("spans").arr();
        let file = spans.first().and_then(|span| span.get("file_name").str());
        let file = file.unwrap_or_default();
        let rendered = message.get("rendered").str().unwrap_or_default();
        let place = rendered.lines().find_map(|l| l.trim_start().strip_prefix("--> "));
        let text = message.get("message").str().unwrap_or_default();
        found.insert(Finding {
            shown: format!("{}: {lint}: {text}", place.unwrap_or(file)),
            file: file.to_string(),
            lint: lint.to_string(),
        });
    }
    found
}

/// Why a run ended without an answer: what the compiler refused, and what cargo said.
fn refused(lines: &[Json], stderr: &[u8]) -> String {
    let rendered = lines.iter().map(|line| line.get("message")).filter_map(|message| {
        let is_error = message.get("level").str() == Some("error");
        message.get("rendered").str().filter(|_| is_error)
    });
    let rendered: Vec<&str> = rendered.collect();
    format!("{}\n{}", String::from_utf8_lossy(stderr).trim(), rendered.join(""))
}

pub fn determinism_cmd() -> Result<bool> {
    run_in_box()?;
    let root = repo_root()?;
    lint(&root, &deterministic_crates(&root)?, &PROFILES)
}

/// Those of these crates that must be deterministic, in the profile the simulator runs. The gate
/// reads them all in both.
pub fn lint_touched(root: &Path, touched: &BTreeSet<String>) -> Result<bool> {
    let crates: BTreeSet<String> = deterministic_crates(root)?.intersection(touched).cloned().collect();
    if crates.is_empty() {
        return Ok(true);
    }
    lint(root, &crates, &PROFILES[..1])
}

fn lint(root: &Path, crates: &BTreeSet<String>, profiles: &[&[&str]]) -> Result<bool> {
    let (_, target) = members(root)?;
    let target = target.join("determinism");
    let linter = Linter::build(root, &target.join("driver"))?;
    let kept_file = real_path(&root.join(KEPT_FILE));
    let reads_the_kept_one = crates.contains("temper-scenarios");

    let mut broken = BTreeSet::new();
    for profile in profiles {
        let out = linter.check(root, crates, &target.join("check"), profile)?;
        let lines = messages(&out.stdout);
        let (kept, others): (Vec<Finding>, Vec<Finding>) = findings(&lines)
            .into_iter()
            .partition(|f| f.lint == KEPT_LINT && real_path(&root.join(&f.file)) == kept_file);
        broken.extend(others.into_iter().map(|f| f.shown));
        if !out.status.success() {
            // A build that can't finish adds nothing to a finding already made.
            if broken.is_empty() {
                let why = refused(&lines, &out.stderr);
                return Err(format!(
                    "cargo check under the linter did not finish, so it judged nothing:\n{why}"
                ));
            }
            continue;
        }
        if reads_the_kept_one && kept.len() != 1 {
            let found = kept.len();
            broken.insert(format!(
                "{KEPT_FILE}: {KEPT_LINT} is kept at one place, and the linter under {profile:?} found {found}"
            ));
        }
    }
    verdict("determinism", &broken.into_iter().collect::<Vec<_>>())
}
