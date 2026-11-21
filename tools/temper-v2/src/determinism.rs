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
    ONE_UNSAFE_FILE, build_time_code, deterministic_crates, left_out, members, pinned_crates_linked, program_crates,
    reads_beyond, real_path, verdict,
};
use crate::{Result, cargo, clean_env, repo_root, run_in_box, toml};

const LINTER: &str = "vendor/temperd/determinism/linter";
const DRIVER: &str = "determinism-linter-driver";
const FORCED: &str = "--force-warn=determinism\x1f--force-warn=determinism_strict\x1f--force-warn=unsafe_code";
const UNSAFE_LINT: &str = "unsafe_code";
const ENTRY_LINT: &str = "nondeterministic_program_entry";
const FROM_A_MACRO: &str = "change the macro argument to use a deterministic value";
const PROFILES: [&[&str]; 2] = [&[], &["--release"]];
const STRUCTURE_GATE: &str = "DETERMINISM_STRUCTURE";

struct Linter {
    channel: String,
    driver: PathBuf,
    library_path: OsString,
    rustc: PathBuf,
    build: String,
}

impl Linter {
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

    fn check(
        &self,
        root: &Path,
        crates: &BTreeSet<String>,
        pinned: &BTreeSet<&PathBuf>,
        target: &Path,
        profile: &[&str],
    ) -> Result<Output> {
        let mut command = self.cargo_check(target);
        if !pinned.is_empty() {
            command.env("RUSTC_WRAPPER", self.pinned_wrapper(target, pinned)?);
        }
        command
            .args(profile)
            .env("CARGO_ENCODED_RUSTFLAGS", FORCED)
            .current_dir(root);
        for name in crates {
            command.args(["-p", name]);
        }
        command.output().map_err(|e| format!("cargo check: {e}"))
    }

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

    /// A wrapper that builds these pinned crates, which are not the workspace's and so not wrapped by Cargo's workspace
    /// wrapper, through the driver too. Cargo runs it around everything, the workspace wrapper included, so anything
    /// else it hands on as Cargo gave it.
    fn pinned_wrapper(&self, target: &Path, pinned: &BTreeSet<&PathBuf>) -> Result<PathBuf> {
        let dirs: Vec<String> = pinned.iter().map(|dir| dir.to_string_lossy().into_owned()).collect();
        let driver = self.driver.to_string_lossy();
        if dirs.iter().any(|dir| dir.contains('\'')) || driver.contains('\'') {
            return Err(format!(
                "a pinned crate's directory or the driver's path can't be written in a script: {} {driver}",
                dirs.join(" ")
            ));
        }
        let quoted: Vec<String> = dirs.iter().map(|dir| format!("'{dir}'")).collect();
        let hash = dirs.join(" ").bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        let dir = target.join(format!("pinned-{hash:016x}"));
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let wrapper = dir.join("rustc");
        let script = format!(
            "#!/bin/sh\n# temper-v2 determinism: the pinned runtime's crates the deterministic ones link are linted with them.\ncase \"$CARGO_MANIFEST_DIR\" in\n  {}) exec '{driver}' \"$@\" ;;\nesac\nexec \"$@\"\n",
            quoted.join("|")
        );
        fs::write(&wrapper, script).map_err(|e| format!("{}: {e}", wrapper.display()))?;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("{}: {e}", wrapper.display()))?;
        Ok(wrapper)
    }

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

fn run(command: &mut Command) -> Result<Output> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out)
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Finding {
    shown: String,
    file: String,
    lint: String,
    dir: PathBuf,
    in_a_program: bool,
    from_a_macro: bool,
}

fn messages(stdout: &[u8]) -> Vec<Json> {
    let text = String::from_utf8_lossy(stdout);
    text.lines().filter_map(|line| Json::parse(line).ok()).collect()
}

fn is_determinism_finding(lint: &str) -> bool {
    lint.starts_with("nondeterministic_") || lint == "unfulfilled_lint_expectations" || lint == UNSAFE_LINT
}

fn is_structure_finding(lint: &str) -> bool {
    lint.starts_with("structure_") || lint == "unexpected_cfgs"
}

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
    let judged = deterministic_crates(root)?;
    // What the simulator runs of the pinned runtime is held as the crates that link it are.
    let pinned = pinned_crates_linked(root, crates)?;
    let pinned_dirs: BTreeSet<&PathBuf> = pinned.values().collect();
    let pinned_real: BTreeSet<PathBuf> = pinned.values().map(|dir| real_path(dir)).collect();
    let dirs: BTreeSet<&PathBuf> = members
        .iter()
        .filter(|m| judged.contains(&m.name))
        .map(|m| &m.dir)
        .chain(&pinned_real)
        .collect();
    let programs = program_crates(root)?;
    let program_dirs: BTreeSet<&PathBuf> = members
        .iter()
        .filter(|m| programs.contains(&m.name))
        .map(|m| &m.dir)
        .collect();

    let mut broken: BTreeSet<String> = left_out(root)?.into_iter().chain(build_time_code(root)?).collect();
    let linter = Linter::build(root, &target.join("driver"))?;
    let one_call_file = real_path(&root.join(ONE_UNSAFE_FILE));

    for profile in profiles {
        let out = linter.check(root, crates, &pinned_dirs, &target.join("check"), profile)?;
        let lines = messages(&out.stdout);
        let found = findings(&lines, is_determinism_finding)
            .into_iter()
            .filter(|f| dirs.contains(&f.dir));
        let found = found.filter(|f| !(f.lint == ENTRY_LINT && (f.in_a_program || program_dirs.contains(&f.dir))));
        let (one_call, others): (Vec<Finding>, Vec<Finding>) = found
            .partition(|f| f.lint == UNSAFE_LINT && !f.from_a_macro && real_path(&root.join(&f.file)) == one_call_file);
        if one_call.len() > 1 {
            broken.extend(one_call.into_iter().map(|f| f.shown));
        }
        broken.extend(others.into_iter().map(|f| f.shown));
        if !out.status.success() {
            if broken.is_empty() {
                let why = refused(&lines, &out.stderr);
                return Err(format!(
                    "cargo check under the linter did not finish, so it judged nothing:\n{why}"
                ));
            }
            continue;
        }
        broken.extend(reads_beyond(root, &judged, &out.stdout)?);
    }
    verdict("determinism", &broken.into_iter().collect::<Vec<_>>())
}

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
