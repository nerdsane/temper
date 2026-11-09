//! `temper-v2 determinism`: the pinned runtime's determinism linter over every crate that must be
//! deterministic (C-02). It is a rustc driver and compares definitions, so what fools the token scan in
//! `source.rs`, a rename or a re-export does not fool it. It also holds what no lint on code can see:
//! which crates it read at all, and what they read while compiling. The scan stays beside it. Exit 1
//! is a finding and exit 2 means it could not run, as in `structure.rs`. Its structure lints go on from
//! there, over the whole workspace: what each crate may hold and reach, after expansion.
//!
//! What this can't see. A lint reads the crate it compiles, so what a linted crate gets from the
//! pinned runtime is invisible, and that is the design: `temper_sdk`'s `time` and `rand` are real
//! unless configured, `temperd_ownership::Now::sample` is a real clock read that `temper-host` makes
//! on purpose, and a value of a hashed type handed back by a dependency that is not linted names
//! nothing here. Core crates can't reach any of those, since `core-build` refuses outside dependencies
//! that no `uses` line names. For the others, C-17 running seeds twice is what shows it, on as many
//! seeds as `checks/60-dst` repeats.

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::iter;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::json::Json;
use crate::structure::{
    ONE_UNSAFE_FILE, build_time_code, deterministic_crates, left_out, members, program_crates, reads_beyond, real_path,
    verdict,
};
use crate::{Result, cargo, clean_env, repo_root, run_in_box, toml};

/// The driver's own workspace, with its own `rust-toolchain.toml`.
const LINTER: &str = "vendor/temperd/determinism/linter";
const DRIVER: &str = "determinism-linter-driver";
/// A crate can lower a lint's level, and the attribute that does can hide from the scan that refuses
/// it. A forced level stays whatever a crate says, and at a warning one finding does not hide the next.
/// A crate can also drop its `forbid(unsafe_code)`, and `unsafe` reaches anything. Cargo hands this to
/// plain rustc too, where the pinned runtime's crates ignore a name they don't know. By this variable,
/// which outranks every config file: `target.<triple>.rustflags` in a directory above the tree, or in
/// `~/.cargo`, would replace `build.rustflags` and could carry `--cap-lints=allow`.
const FORCED: &str = "--force-warn=determinism\x1f--force-warn=determinism_strict\x1f--force-warn=unsafe_code";
const UNSAFE_LINT: &str = "unsafe_code";
/// What a program takes from the OS to be one: a crate with `may entry`, or a `bin` target of any
/// crate. A library that took it would be reading its caller's input from outside.
const ENTRY_LINT: &str = "nondeterministic_program_entry";
/// What the driver alone says of a finding a macro wrote, which the place it reports does not show.
const FROM_A_MACRO: &str = "change the macro argument to use a deterministic value";
/// Dev is what the simulator runs and release is what ships, and each compiles what the other does not.
const PROFILES: [&[&str]; 2] = [&[], &["--release"]];
/// The one finding the gate keeps: C-17's own scenario decides in hash order on purpose, to show that
/// one seed run twice tells. It must be there, at one place: a second one is a finding, and none at all
/// means this entry is stale or the driver did not read the tree.
const KEPT_FILE: &str = "scenarios/sim/foundation/plant_hashmap_decision_changes_the_trace.rs";
const KEPT_LINT: &str = "nondeterministic_hash_map_type";
/// In the driver's environment, this turns the structure lints on, makes a finding fail the build, and
/// leaves determinism to the run above. No flag or attribute lowers it.
const STRUCTURE_GATE: &str = "DETERMINISM_STRUCTURE";

struct Linter {
    channel: String,
    driver: PathBuf,
    library_path: OsString,
    rustc: PathBuf,
    /// When this driver was built and how big it is, which cargo tracks for each crate it reads.
    build: String,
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
        let driver = target.join("debug").join(DRIVER);
        let built = fs::metadata(&driver).map_err(|e| format!("{}: {e}", driver.display()))?;
        Ok(Linter {
            channel,
            build: format!("{:?}-{}", built.modified().map_err(|e| e.to_string())?, built.len()),
            driver,
            library_path: env::join_paths(paths).map_err(|e| e.to_string())?,
            rustc: Path::new(&sysroot).join("bin/rustc"),
        })
    }

    /// `cargo check` under the driver, which cargo uses for workspace members alone, as
    /// `cargo determinism check` has it. Every target and feature. What a `cfg` leaves out even so,
    /// `cfg(not(feature = "x"))` or another target's, the driver refuses to let in at all. The compiler
    /// and its wrappers are named here too, so that no config file outside the tree can name others.
    fn cargo_check(&self, target: &Path) -> Command {
        let mut command = cargo();
        command
            .args(["check", "--quiet", "--locked", "--all-targets", "--all-features"])
            .arg("--message-format=json")
            .env("RUSTUP_TOOLCHAIN", &self.channel)
            .env("RUSTC", &self.rustc)
            .env("RUSTC_WRAPPER", "")
            .env("RUSTC_WORKSPACE_WRAPPER", &self.driver)
            .env("DETERMINISM_DRIVER", &self.build)
            .env("LD_LIBRARY_PATH", &self.library_path)
            .env("CARGO_TARGET_DIR", target)
            .stdin(Stdio::null());
        command
    }

    /// The determinism lints, over these crates.
    fn check(&self, root: &Path, crates: &BTreeSet<String>, target: &Path, profile: &[&str]) -> Result<Output> {
        let mut command = self.cargo_check(target);
        command
            .args(profile)
            .env("CARGO_ENCODED_RUSTFLAGS", FORCED)
            .current_dir(root);
        for name in crates {
            command.args(["-p", name]);
        }
        command.output().map_err(|e| format!("cargo check: {e}"))
    }

    /// The structure lints, over the whole workspace. Going on past a crate with a finding, so one crate's
    /// does not hide another's. No flags, by the variable that outranks every config file. A crate in `judged`
    /// had its findings counted on an earlier pass, and plain rustc builds it on this one, so that what depends
    /// on it is compiled, and linted, at all: a finding fails its crate, and cargo builds nothing on a crate
    /// that failed.
    fn check_structure(&self, root: &Path, target: &Path, judged: &BTreeSet<String>) -> Result<Output> {
        let mut command = self.cargo_check(target);
        if !judged.is_empty() {
            command.env("RUSTC_WORKSPACE_WRAPPER", self.judged_wrapper(target, judged)?);
        }
        command
            .args(["--workspace", "--keep-going"])
            .env("CARGO_ENCODED_RUSTFLAGS", "")
            .env("CARGO_INCREMENTAL", "0")
            .env(STRUCTURE_GATE, "1")
            .current_dir(root)
            .output()
            .map_err(|e| format!("cargo check: {e}"))
    }

    /// The compiler cargo runs for a workspace crate on a pass after the first: plain rustc for these crates,
    /// and the driver under its gate for every other. Its path names the set, and cargo keeps a crate's
    /// output apart by the wrapper that built it, so a crate plain rustc built is never taken later for one the
    /// lints read.
    fn judged_wrapper(&self, target: &Path, judged: &BTreeSet<String>) -> Result<PathBuf> {
        let names: Vec<&str> = judged.iter().map(String::as_str).collect();
        let names = names.join(" ");
        let driver = self.driver.to_string_lossy();
        let plain = |name: &str| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !judged.iter().all(|name| plain(name)) || driver.contains('\'') {
            return Err(format!(
                "a crate's name or the driver's path can't be written in a script: {names} {driver}"
            ));
        }
        // FNV-1a, so the same set is the same directory on every run.
        let hash = names.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        let dir = target.join(format!("judged-{hash:016x}"));
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let wrapper = dir.join("rustc");
        let script = format!(
            "#!/bin/sh\n# temper-v2 determinism: the structure findings of these crates are counted, so plain rustc builds them.\ncase ' {names} ' in\n  *\" $CARGO_PKG_NAME \"*) exec \"$@\" ;;\nesac\nexec '{driver}' \"$@\"\n"
        );
        fs::write(&wrapper, script).map_err(|e| format!("{}: {e}", wrapper.display()))?;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("{}: {e}", wrapper.display()))?;
        Ok(wrapper)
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
    /// The directory of the crate it is in.
    dir: PathBuf,
    in_a_program: bool,
    from_a_macro: bool,
}

fn messages(stdout: &[u8]) -> Vec<Json> {
    let text = String::from_utf8_lossy(stdout);
    text.lines().filter_map(|line| Json::parse(line).ok()).collect()
}

/// What the driver reports for determinism: its own lints, and an expectation no finding met.
fn is_determinism_finding(lint: &str) -> bool {
    lint.starts_with("nondeterministic_") || lint == "unfulfilled_lint_expectations" || lint == UNSAFE_LINT
}

/// What the driver reports for structure: its own lints, and a `cfg` it took off rustc's list.
fn is_structure_finding(lint: &str) -> bool {
    lint.starts_with("structure_") || lint == "unexpected_cfgs"
}

/// The findings of one run. The compiler's error code is what says so, and not any text the code can print.
fn findings(lines: &[Json], counts: fn(&str) -> bool) -> BTreeSet<Finding> {
    let mut found = BTreeSet::new();
    for line in lines {
        let message = line.get("message");
        let lint = message.get("code").get("code").str().unwrap_or_default();
        if !counts(lint) {
            continue;
        }
        let spans = message.get("spans").arr();
        let file = spans.first().and_then(|span| span.get("file_name").str());
        let file = file.unwrap_or_default();
        let rendered = message.get("rendered").str().unwrap_or_default();
        let place = rendered.lines().find_map(|l| l.trim_start().strip_prefix("--> "));
        let text = message.get("message").str().unwrap_or_default();
        let manifest = PathBuf::from(line.get("manifest_path").str().unwrap_or_default());
        let children = message.get("children").arr();
        let kinds = line.get("target").get("kind").arr();
        found.insert(Finding {
            shown: format!("{}: {lint}: {text}", place.unwrap_or(file)),
            file: file.to_string(),
            lint: lint.to_string(),
            dir: real_path(manifest.parent().unwrap_or(Path::new("."))),
            in_a_program: kinds.iter().any(|kind| kind.str() == Some("bin")),
            from_a_macro: children.iter().any(|c| c.get("message").str() == Some(FROM_A_MACRO)),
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
    let deterministic = lint(&root, &deterministic_crates(&root)?, &PROFILES)?;
    let structure = lint_structure(&root)?;
    Ok(deterministic && structure)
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
    let (members, target) = members(root)?;
    let target = target.join("determinism");
    // A crate this builds on the way to those is read as well, and it counts if it must be
    // deterministic. Anything else it passes through, the crate that touches the OS, is its own business.
    let judged = deterministic_crates(root)?;
    let dirs: BTreeSet<&PathBuf> = members
        .iter()
        .filter(|m| judged.contains(&m.name))
        .map(|m| &m.dir)
        .collect();
    let programs = program_crates(root)?;
    let program_dirs: BTreeSet<&PathBuf> = members
        .iter()
        .filter(|m| programs.contains(&m.name))
        .map(|m| &m.dir)
        .collect();

    let mut broken: BTreeSet<String> = left_out(root)?.into_iter().chain(build_time_code(root)?).collect();
    let linter = Linter::build(root, &target.join("driver"))?;
    let kept_file = real_path(&root.join(KEPT_FILE));
    let reads_the_kept_one = crates.contains("temper-scenarios");
    let one_call_file = real_path(&root.join(ONE_UNSAFE_FILE));

    for profile in profiles {
        let out = linter.check(root, crates, &target.join("check"), profile)?;
        let lines = messages(&out.stdout);
        let found = findings(&lines, is_determinism_finding)
            .into_iter()
            .filter(|f| dirs.contains(&f.dir));
        let found = found.filter(|f| !(f.lint == ENTRY_LINT && (f.in_a_program || program_dirs.contains(&f.dir))));
        // A macro reports at its call, and one call can name it any number of times.
        let (kept, others): (Vec<Finding>, Vec<Finding>) =
            found.partition(|f| f.lint == KEPT_LINT && !f.from_a_macro && real_path(&root.join(&f.file)) == kept_file);
        // Sesh's one exception, one small crate's one call to load a precompiled module (decision 101's item 14), and it
        // stays at one place: a second one in that file is a finding, and `checks/49-one-unsafe-call` says it is that call.
        let (one_call, others): (Vec<Finding>, Vec<Finding>) = others
            .into_iter()
            .partition(|f| f.lint == UNSAFE_LINT && !f.from_a_macro && real_path(&root.join(&f.file)) == one_call_file);
        if one_call.len() > 1 {
            broken.extend(one_call.into_iter().map(|f| f.shown));
        }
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
        broken.extend(reads_beyond(root, &judged, &out.stdout)?);
        if reads_the_kept_one && kept.len() != 1 {
            let found = kept.len();
            broken.insert(format!(
                "{KEPT_FILE}: {KEPT_LINT} is kept at one place, and the linter under {profile:?} found {found}"
            ));
        }
    }
    verdict("determinism", &broken.into_iter().collect::<Vec<_>>())
}

/// The structure lints, over every crate of the workspace. What the pinned runtime's crates say under
/// plain rustc is no finding: `unexpected_cfgs` is rustc's own lint too.
///
/// A finding fails its crate, and cargo compiles nothing that depends on a crate that failed, so one finding in
/// `temper-io` once left every crate above it unread. So this goes again, with each crate that had a finding built
/// by plain rustc, until a pass finds no crate it had not judged.
fn lint_structure(root: &Path) -> Result<bool> {
    let (members, target) = members(root)?;
    let target = target.join("determinism");
    let linter = Linter::build(root, &target.join("driver"))?;
    let name_of: Vec<(&PathBuf, &str)> = members.iter().map(|m| (&m.dir, m.name.as_str())).collect();
    let mut judged: BTreeSet<String> = BTreeSet::new();
    let mut broken: BTreeSet<String> = BTreeSet::new();
    loop {
        let out = linter.check_structure(root, &target.join("structure"), &judged)?;
        let lines = messages(&out.stdout);
        let mut failed = BTreeSet::new();
        for found in findings(&lines, is_structure_finding) {
            // A judged crate's findings were counted when the driver built it, and plain rustc says only its own.
            let crate_of = name_of.iter().find(|(dir, _)| **dir == found.dir);
            if let Some((_, name)) = crate_of.filter(|(_, name)| !judged.contains(*name)) {
                failed.insert((*name).to_string());
                broken.insert(found.shown);
            }
        }
        if out.status.success() {
            break;
        }
        let new: Vec<String> = failed.difference(&judged).cloned().collect();
        if new.is_empty() {
            if broken.is_empty() {
                let why = refused(&lines, &out.stderr);
                return Err(format!(
                    "cargo check with the structure lints did not finish, so it judged nothing:\n{why}"
                ));
            }
            // Something failed past every finding counted, so what depends on it was not read.
            if !judged.is_empty() {
                let names: Vec<&str> = judged.iter().map(String::as_str).collect();
                broken.insert(format!(
                    "cargo check did not finish with {} built by plain rustc, so what depends on what failed was not linted:\n{}",
                    names.join(", "),
                    refused(&lines, &out.stderr)
                ));
            }
            break;
        }
        judged.extend(new);
    }
    verdict("structure lints", &broken.into_iter().collect::<Vec<_>>())
}
