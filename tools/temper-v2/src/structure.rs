//! The structure checks: can the wrong thing even compile?
//!
//! `core-build` (C-02), `crate-graph` (C-06) and `no-escapes` (C-16). `checks/crates.txt` is the
//! one file that classifies crates. Exit 1 means a rule is broken; exit 2 means the check could
//! not run. Both fail the gate, but only exit 1 catches a plant.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::json::Json;
use crate::source::{all_files, attributes, has_loose_hash, has_no_std, scan, source_files, std_uses};
use crate::{Result, cargo, is_build_setting, repo_root, toml};

/// The target with no operating system that core crates build for (C-02).
const NO_OS_TARGET: &str = "x86_64-unknown-none";
/// What that build takes, since rustc 1.99.1 crashes compiling poly1305's AVX2 backend for that target: its
/// software backend. It is not a file in the tree, which holds no build settings, and not a variable, which
/// `clean_env` would clear. It is on the build's own command line, under that target's table, so no hosted
/// build reads it.
const NO_OS_RUSTFLAGS: &str = r#"["--cfg", "poly1305_backend=\"soft\""]"#;
/// The pinned runtime. Nothing else under `vendor/` counts as it.
const PINNED: &str = "vendor/temperd";
/// Where a workspace crate may live, so that a scan reaches it.
const MEMBER_DIRS: [&str; 3] = ["crates", "tools", "scenarios"];
/// What `std` holds that reaches no clock, file, socket, process, thread or environment. Only an
/// `os` crate may use the rest. `time` and `io` are named item by item below.
const PURE_STD: [&str; 49] = [
    "alloc",
    "any",
    "array",
    "ascii",
    "assert",
    "assert_eq",
    "assert_ne",
    "borrow",
    "boxed",
    "cell",
    "char",
    "clone",
    "cmp",
    "collections",
    "convert",
    "debug_assert",
    "default",
    "error",
    "f32",
    "f64",
    "fmt",
    "format",
    "future",
    "hash",
    "hint",
    "iter",
    "marker",
    "matches",
    "mem",
    "num",
    "ops",
    "option",
    "panic",
    "pin",
    "prelude",
    "primitive",
    "ptr",
    "rc",
    "result",
    "slice",
    "str",
    "string",
    "sync",
    "task",
    "unreachable",
    "vec",
    "write",
    "writeln",
    "macros",
];
const PURE_STD_ITEMS: [&str; 10] = [
    "time::Duration",
    "io::Error",
    "io::ErrorKind",
    "io::Result",
    "io::Read",
    "io::Write",
    "io::Seek",
    "io::SeekFrom",
    "io::BufRead",
    "io::Cursor",
];
/// The lints kernel crates inherit, every one at forbid level (C-03, C-16).
const FORBIDDEN_LINTS: [&str; 13] = [
    "unsafe_code",
    "allow_attributes",
    "arithmetic_side_effects",
    "as_conversions",
    "dbg_macro",
    "expect_used",
    "let_underscore_must_use",
    "match_wildcard_for_single_variants",
    "panic",
    "todo",
    "unimplemented",
    "unwrap_used",
    "wildcard_enum_match_arm",
];
/// What a crate with `may entry` takes from `std` to be a program: its arguments and its exit code.
const ENTRY_STD_ITEMS: [&str; 3] = ["env::args", "process::ExitCode", "process::exit"];
/// Verus trust escapes, wherever they appear in kernel code. So is any `assume` or `assume_...`.
const TRUST_ESCAPES: [&str; 4] = [
    "external_body",
    "external_fn_specification",
    "external_type_specification",
    "external_trait_specification",
];
/// The only variables a kernel crate may read while it compiles: what its own manifest says.
const MANIFEST_VARIABLES: &str = "CARGO_PKG_";

// ---- the classification ----

const MAY: [&str; 6] = ["http", "os", "runtime", "entry", "build", ONE_UNSAFE_CALL];
/// What `checks/crates.txt` says of the one crate that may hold one `unsafe` call (Sesh, decision 101's item 14: one small
/// crate may use `unsafe` to load precompiled modules). `one_unsafe_call_cmd` holds it to that.
const ONE_UNSAFE_CALL: &str = "one-unsafe-call";
/// That crate's one source file, its name, and what it is held to: its code token by token and its manifest line by line.
pub const ONE_UNSAFE_FILE: &str = "crates/temper-module-load/src/lib.rs";
const ONE_UNSAFE_CRATE: &str = "temper-module-load";
const ONE_UNSAFE_MANIFEST: &str = "crates/temper-module-load/Cargo.toml";
const ONE_UNSAFE_PINNED_CODE: &str = "checks/one-unsafe-call/lib.tokens";
const ONE_UNSAFE_PINNED_MANIFEST: &str = "checks/one-unsafe-call/Cargo.toml.lines";
/// Where a Rust file of v2's own lives, and nowhere under these holds `unsafe` but that one file.
const OWN_CODE: [&str; 3] = ["crates", "scenarios", "tools"];
/// The crate whose source says which engine an artefact is for, with the manifests that pin that engine and the two locks.
const ENGINE_PIN_FILE: &str = "crates/temper-module-engine/src/lib.rs";
const ENGINE_PIN_NAME: &str = "ENGINE_PIN";
const ENGINE_MANIFESTS: [&str; 4] = [
    "crates/temper-wasm/Cargo.toml",
    "crates/temper-module-engine/Cargo.toml",
    "crates/temper-module-load/Cargo.toml",
    "tools/module-compile/Cargo.toml",
];
const ROOT_LOCK: &str = "Cargo.lock";
const COMPILER_LOCK: &str = "tools/module-compile/Cargo.lock";
const COMPILER_MANIFEST: &str = "tools/module-compile/Cargo.toml";
const APPROVED_PACKAGES: &str = "tools/temper-v2/src/outside-packages.txt";
/// wasmtime's features that bring a compiler. A package has one set of features across the root workspace, so if any crate
/// there turned one on, `temper-serve` would link the compiler too.
const COMPILER_FEATURES: [&str; 2] = ["cranelift", "winch"];
/// What those features bring, and all that wasmtime brings of a compiler.
const COMPILER_PACKAGES: [&str; 2] = ["wasmtime-internal-cranelift", "wasmtime-internal-winch"];
const WASMTIME: &str = "wasmtime";
const THE_COMPILING_PROGRAM: &str = "temper-module-compile";

struct Classes {
    crates: BTreeMap<String, (String, Vec<String>)>,
    groups: BTreeMap<String, BTreeSet<String>>,
    uses: BTreeMap<String, BTreeSet<String>>,
}

impl Classes {
    fn load(root: &Path) -> Result<Classes> {
        let path = root.join("checks/crates.txt");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut classes = Classes {
            crates: BTreeMap::new(),
            groups: BTreeMap::new(),
            uses: BTreeMap::new(),
        };
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                [] => {}
                ["crate", name, class, ref may @ ..] => {
                    if !["core", "kernel", "harness", "tool"].contains(&class) {
                        return Err(format!("{}: {name} has no class called {class}", path.display()));
                    }
                    if let Some(word) = may.iter().find(|m| !MAY.contains(*m)) {
                        return Err(format!("{}: {name} has no permission called {word}", path.display()));
                    }
                    let may = may.iter().map(|m| m.to_string()).collect();
                    classes.crates.insert(name.to_string(), (class.to_string(), may));
                }
                ["group", name, ref members @ ..] => {
                    let members = members.iter().map(|m| m.to_string()).collect();
                    classes.groups.insert(name.to_string(), members);
                }
                ["uses", name, ref deps @ ..] => {
                    let deps = deps.iter().map(|d| d.to_string()).collect();
                    classes.uses.insert(name.to_string(), deps);
                }
                _ => return Err(format!("{}: can't read line: {line}", path.display())),
            }
        }
        Ok(classes)
    }

    fn class(&self, name: &str) -> Option<&str> {
        self.crates.get(name).map(|(class, _)| class.as_str())
    }

    fn may(&self, name: &str, what: &str) -> bool {
        self.crates
            .get(name)
            .is_some_and(|(_, may)| may.iter().any(|m| m == what))
    }

    fn is_kernel(&self, name: &str) -> bool {
        matches!(self.class(name), Some("core" | "kernel"))
    }

    fn in_group(&self, group: &str, name: &str) -> bool {
        self.groups.get(group).is_some_and(|members| members.contains(name))
    }

    fn uses(&self, name: &str, dep: &str) -> bool {
        self.uses.get(name).is_some_and(|deps| deps.contains(dep))
    }
}

// ---- cargo metadata ----

pub struct Member {
    pub name: String,
    pub target_kinds: Vec<String>,
    pub dir: PathBuf,
    edition: String,
    features: Vec<String>,
    deps: Vec<Dep>,
    sources: Vec<PathBuf>,
    build_script: Option<PathBuf>,
}

struct Dep {
    name: String,
    from_registry: bool,
    path: Option<PathBuf>,
}

/// A path with its symlinks resolved, or as written if it does not exist.
pub fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// A failed query is an error and never an empty answer: v1's dependency check passed when its
/// query failed.
fn cargo_metadata(root: &Path, extra: &[&str]) -> Result<Json> {
    let out = cargo()
        .args(["metadata", "--format-version", "1"])
        .args(extra)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

/// The workspace's crates as their manifests declare them, and where it builds. This needs no
/// dependency resolved, so a rule still reads a manifest whose new dependency can't be fetched.
pub fn members(root: &Path) -> Result<(Vec<Member>, PathBuf)> {
    let metadata = cargo_metadata(root, &["--no-deps"])?;
    let mut members = Vec::new();
    for package in metadata.get("packages").arr() {
        let manifest = PathBuf::from(package.get("manifest_path").str().unwrap_or_default());
        let deps = package.get("dependencies").arr().iter().map(|dep| Dep {
            name: dep.get("name").str().unwrap_or_default().to_string(),
            from_registry: dep.get("source").str().is_some(),
            path: dep.get("path").str().map(|p| real_path(Path::new(p))),
        });
        let targets = package.get("targets").arr();
        let target_kinds = targets.iter().flat_map(|t| t.get("kind").arr());
        let sources = targets.iter().filter_map(|t| t.get("src_path").str());
        let is_build = |t: &&Json| t.get("kind").arr().iter().any(|k| k.str() == Some("custom-build"));
        let build_script = targets.iter().find(is_build).and_then(|t| t.get("src_path").str());
        members.push(Member {
            name: package.get("name").str().unwrap_or_default().to_string(),
            dir: real_path(manifest.parent().unwrap_or(Path::new("."))),
            edition: package.get("edition").str().unwrap_or_default().to_string(),
            build_script: build_script.map(|s| real_path(Path::new(s))),
            features: package.get("features").keys().iter().map(|k| k.to_string()).collect(),
            deps: deps.collect(),
            target_kinds: target_kinds.filter_map(|k| k.str().map(str::to_string)).collect(),
            sources: sources.map(|s| real_path(Path::new(s))).collect(),
        });
    }
    let target = metadata.get("target_directory").str().unwrap_or("target");
    Ok((members, PathBuf::from(target)))
}

/// The workspace's crates this one links, itself among them.
pub fn linked_by(root: &Path, name: &str) -> Result<BTreeSet<String>> {
    let (members, _) = members(root)?;
    let mut linked = BTreeSet::from([name.to_string()]);
    let mut left = vec![name.to_string()];
    while let Some(next) = left.pop() {
        let deps = members.iter().filter(|m| m.name == next).flat_map(|m| &m.deps);
        for dep in deps.filter(|dep| members.iter().any(|m| m.name == dep.name)) {
            if linked.insert(dep.name.clone()) {
                left.push(dep.name.clone());
            }
        }
    }
    Ok(linked)
}

/// Reports each broken rule; exit 1 when there is any.
pub fn verdict(check: &str, broken: &[String]) -> Result<bool> {
    for line in broken {
        println!("{check}: {line}");
    }
    if broken.is_empty() {
        println!("{check}: ok");
    }
    Ok(broken.is_empty())
}

/// What rustc read to compile one crate, on every target it has here. Only the compiler can say:
/// `include!`, `#[path]` and `include_str!` take any name, and no scan can follow what a macro builds.
#[derive(Default)]
pub struct Reads {
    pub files: BTreeSet<PathBuf>,
    pub variables: BTreeSet<String>,
}

/// Runs the given cargo over the workspace and gathers what rustc read, for each crate's directory.
pub fn compiler_reads(mut cargo_command: Command, root: &Path) -> Result<HashMap<PathBuf, Reads>> {
    let out = cargo_command
        .args([
            "check",
            "--workspace",
            "--all-targets",
            "--locked",
            "--message-format=json",
        ])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo check: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let first = stderr.lines().find(|l| l.starts_with("error")).unwrap_or_default();
        return Err(format!(
            "the workspace did not compile, so nothing says what it reads: {first}"
        ));
    }
    reads_of_build(&out.stdout, root)
}

/// What rustc read, from a build's JSON messages. It reads rustc's own dep-info, one file for each
/// thing it compiled.
fn reads_of_build(stdout: &[u8], root: &Path) -> Result<HashMap<PathBuf, Reads>> {
    let mut reads: HashMap<PathBuf, Reads> = HashMap::new();
    let stdout = String::from_utf8_lossy(stdout);
    for line in stdout.lines().filter(|l| l.contains("compiler-artifact")) {
        let Ok(message) = Json::parse(line) else { continue };
        let manifest = PathBuf::from(message.get("manifest_path").str().unwrap_or_default());
        let of_crate = reads
            .entry(real_path(manifest.parent().unwrap_or(Path::new("."))))
            .or_default();
        let filenames = message.get("filenames").arr();
        for artifact in filenames
            .iter()
            .filter_map(|f| f.str())
            .filter(|f| f.ends_with(".rmeta"))
        {
            let artifact = Path::new(artifact);
            let stem = artifact.file_stem().unwrap_or_default().to_string_lossy();
            let info = artifact.with_file_name(format!("{}.d", stem.strip_prefix("lib").unwrap_or(&stem)));
            let info = fs::read_to_string(&info).map_err(|e| format!("{}: {e}", info.display()))?;
            read_dep_info(&info, root, of_crate);
        }
    }
    Ok(reads)
}

/// rustc lists each file it read as a line `<path>:`, and each variable as `# env-dep:<name>[=value]`.
fn read_dep_info(text: &str, root: &Path, reads: &mut Reads) {
    for line in text.lines() {
        if let Some(variable) = line.strip_prefix("# env-dep:") {
            let name = variable.split('=').next().unwrap_or(variable);
            reads.variables.insert(name.to_string());
        } else if !line.starts_with('#')
            && let Some(file) = line.strip_suffix(':')
        {
            reads.files.insert(real_path(&root.join(file.replace("\\ ", " "))));
        }
    }
}

/// The files of a crate as path and tokens, read from disk: the Rust files in its directory, and all
/// that rustc read for it, whatever their names or their places. A build script is not the crate.
fn scans(root: &Path, member: &Member, reads: Option<&Reads>) -> Vec<(String, crate::source::Scan)> {
    let in_dir = source_files(&member.dir, root).into_iter().map(|path| real_path(&path));
    let mut files: BTreeSet<PathBuf> = in_dir.collect();
    files.extend(reads.into_iter().flat_map(|r| r.files.iter().cloned()));
    let mut out = Vec::new();
    for path in files.iter().filter(|path| member.build_script.as_ref() != Some(*path)) {
        if let Ok(bytes) = fs::read(path) {
            let shown = path.strip_prefix(root).unwrap_or(path).display().to_string();
            out.push((shown, scan(&String::from_utf8_lossy(&bytes))));
        }
    }
    out
}

/// A file that scan could not read to its end: rustc would refuse it, so scan has lost its place.
fn unreadable(file: &str, scanned: &crate::source::Scan) -> Option<String> {
    scanned
        .unterminated
        .then(|| format!("{file}: a literal or comment never closes, which rustc would refuse"))
}

/// Build settings that reach every compile from inside the tree: a wrapper can swap the target and
/// `--cap-lints` can lower every lint, with no attribute anywhere; a format setting beside a crate
/// turns formatting off there.
fn build_settings(root: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    if root.join(".cargo").exists() {
        broken.push(".cargo/ holds build settings; the checks build with none".to_string());
    }
    for file in all_files(&root.join("crates"), root) {
        let shown = file.strip_prefix(root).unwrap_or(&file).display().to_string();
        if is_build_setting(&shown) {
            broken.push(format!(
                "{shown} changes how one crate is built; only the root's settings count"
            ));
        }
    }
    broken
}

/// Code that would run while the tree builds, so before any check could judge it: a build script or
/// a proc macro in a path crate outside the pinned runtime, unless `checks/crates.txt` lets it, or
/// build settings in the tree. Everything `push` and `check` do after this runs code from the tree,
/// so this asks only what cargo can say without building. A crate with a build script is a protected
/// change to `checks/crates.txt`.
pub fn build_time_code(root: &Path) -> Result<Vec<String>> {
    let classes = Classes::load(root)?;
    let pinned = real_path(&root.join(PINNED));
    let metadata = cargo_metadata(root, &["--locked"])?;
    let mut found = build_settings(root);
    for package in metadata.get("packages").arr() {
        let manifest = real_path(Path::new(package.get("manifest_path").str().unwrap_or_default()));
        if package.get("source").str().is_some() || manifest.starts_with(&pinned) {
            continue;
        }
        let name = package.get("name").str().unwrap_or_default();
        for target in package.get("targets").arr() {
            let kinds = target.get("kind").arr();
            let runs_code = kinds
                .iter()
                .filter_map(|k| k.str())
                .find(|k| matches!(*k, "custom-build" | "proc-macro"));
            if let (Some(kind), false) = (runs_code, classes.may(name, "build")) {
                found.push(format!("{name} has a {kind} target, which runs while the tree builds"));
            }
        }
    }
    Ok(found)
}

// ---- core-build ----

pub fn core_build_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    // A core crate not built yet has nothing to check, so only those in the workspace count.
    let core_members: Vec<&Member> = members
        .iter()
        .filter(|m| classes.class(&m.name) == Some("core"))
        .collect();
    let core: BTreeSet<&str> = core_members.iter().map(|m| m.name.as_str()).collect();
    let core_dirs: BTreeSet<&Path> = core_members.iter().map(|m| m.dir.as_path()).collect();
    if core.is_empty() {
        return Err("no core crate is in the workspace, so there is nothing to build".to_string());
    }
    let mut broken = build_settings(&root);
    let reads = compiler_reads(cargo(), &root);
    for member in core_members {
        let name = member.name.as_str();
        for feature in &member.features {
            broken.push(format!("{name} declares the feature {feature}"));
        }
        for dep in &member.deps {
            // By path and not by name: a crate elsewhere can carry a core crate's name. From outside
            // the tree, only what a `uses` line names, as in crate-graph.
            let in_core = dep.path.as_deref().is_some_and(|path| core_dirs.contains(path));
            let named = dep.from_registry && classes.uses(name, &dep.name);
            if !in_core && !named {
                broken.push(format!(
                    "{name} depends on {}: not in the core, nor an outside crate on its uses line in checks/crates.txt",
                    dep.name
                ));
            }
        }
        for kind in member.target_kinds.iter().filter(|k| *k != "lib") {
            broken.push(format!("{name} has a {kind} target; a core crate is one library"));
        }
        for source in &member.sources {
            if !source.starts_with(&member.dir) {
                broken.push(format!("{name} builds {}, outside its directory", source.display()));
            } else if !has_no_std(&scan(&fs::read_to_string(source).unwrap_or_default()).tokens) {
                broken.push(format!("{name} is not unconditionally #![no_std]"));
            }
        }
        let compiled = reads.as_ref().ok().and_then(|r| r.get(&member.dir));
        for (file, scanned) in scans(&root, member, compiled) {
            if scanned.tokens.iter().any(|t| t == "std") {
                broken.push(format!("{file} names std"));
            }
            broken.extend(unreadable(&file, &scanned));
        }
    }
    // A planted dependency may not even resolve, so a build that can't answer leaves a rule already
    // broken as a finding, and is said beside it: one failure must not hide another.
    match (build_with_no_os(&root, &core), reads) {
        (Ok(reached), Ok(_)) => broken.extend(reached),
        (Ok(reached), Err(error)) => {
            broken.extend(reached);
            if broken.is_empty() {
                return Err(error);
            }
            broken.push(error);
        }
        (Err(error), _) if broken.is_empty() => return Err(error),
        (Err(error), _) => broken.push(error),
    }
    verdict("core-build", &broken)
}

/// Builds the core for the target with no operating system. Failing because the code reached std
/// breaks the rule, and the compiler's error code says so, not any text the code can print. Failing
/// any other way is not an answer, so it is an error.
fn build_with_no_os(root: &Path, core: &BTreeSet<&str>) -> Result<Vec<String>> {
    let mut command = cargo();
    command.arg("--config");
    command.arg(format!("target.{NO_OS_TARGET}.rustflags={NO_OS_RUSTFLAGS}"));
    command.args(["build", "--locked", "--message-format=json", "--target", NO_OS_TARGET]);
    for name in core {
        command.args(["-p", name]);
    }
    let out = command
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if out.status.success() {
        return Ok(Vec::new());
    }
    let mut reached = Vec::new();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut other = stderr.to_string();
    // Besides reaching std, did it fail? Only this says so, since cargo's stderr always names a crate
    // that failed. It moves no verdict: with std reached this exits 1 either way.
    let mut failed_otherwise = stderr.contains("process didn't exit successfully");
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else { continue };
        let message = message.get("message");
        let text = message.get("message").str().unwrap_or_default();
        let code = message.get("code").get("code").str().unwrap_or_default();
        if matches!(code, "E0463" | "E0433") && text.contains("`std`") {
            reached.push(format!("building for {NO_OS_TARGET}: {text}"));
        } else if let Some(rendered) = message.get("rendered").str() {
            other.push_str(rendered);
            failed_otherwise |= message.get("level").str() == Some("error") && !text.starts_with("aborting due to");
        }
    }
    if reached.is_empty() {
        return Err(format!("the core did not build for {NO_OS_TARGET}:\n{other}"));
    }
    if failed_otherwise {
        reached.push(format!("the core did not build for {NO_OS_TARGET}:\n{other}"));
    }
    Ok(reached)
}

// ---- what must be deterministic ----

/// These whatever class `checks/crates.txt` gives them.
const DETERMINISTIC: [&str; 4] = ["temper-kernel", "temper-host", "temper-sim", "temper-scenarios"];
/// What the linter's driver reads for itself, which is not the crate's doing.
const DRIVER_VARIABLES: [&str; 3] = ["DETERMINISM_FIX", "DETERMINISM_STRUCTURE", "DETERMINISM_DRIVER"];
/// Where the scenarios crate's modules live, by `#[path]`.
const SCENARIOS_DIR: &str = "scenarios";

/// What the determinism linter reads: those, and every core, kernel and harness crate in the
/// workspace but one that may touch the OS, whose job that is.
pub fn deterministic_crates(root: &Path) -> Result<BTreeSet<String>> {
    let classes = Classes::load(root)?;
    let (members, _) = members(root)?;
    let in_class = |m: &&Member| matches!(classes.class(&m.name), Some("core" | "kernel" | "harness"));
    let judged = members.iter().filter(in_class).filter(|m| !classes.may(&m.name, "os"));
    Ok(judged
        .map(|m| m.name.clone())
        .chain(DETERMINISTIC.map(String::from))
        .collect())
}

/// The crates that are programs, and so may take their arguments and set their exit code.
pub fn program_crates(root: &Path) -> Result<BTreeSet<String>> {
    let classes = Classes::load(root)?;
    let named = classes.crates.keys().filter(|name| classes.may(name, "entry"));
    Ok(named.cloned().collect())
}

/// What leaves a crate out of the rules with no failure of its own: a class goes by a crate's name,
/// so a crate must carry its directory's name, and a core crate or one of those above must be there.
/// A kernel crate may not be built yet, and `checks/crates.txt` lists it anyway.
pub fn left_out(root: &Path) -> Result<Vec<String>> {
    let classes = Classes::load(root)?;
    let (members, _) = members(root)?;
    let crates_dir = real_path(&root.join("crates"));
    let mut broken = Vec::new();
    for member in members.iter().filter(|m| m.dir.parent() == Some(crates_dir.as_path())) {
        let dir = member.dir.file_name().unwrap_or_default().to_string_lossy();
        if dir != member.name {
            let name = &member.name;
            broken.push(format!(
                "crates/{dir} calls itself {name}: a crate's class goes by its name"
            ));
        }
    }
    let is_core = |name: &&String| classes.class(name) == Some("core");
    let required = classes.crates.keys().filter(is_core).map(String::as_str);
    for name in required.chain(DETERMINISTIC).collect::<BTreeSet<&str>>() {
        if !members.iter().any(|m| m.name == name) {
            broken.push(format!(
                "{name} must be deterministic, and no crate in the workspace is called that"
            ));
        }
    }
    Ok(broken)
}

/// What these crates read while compiling that they may not, from the messages of a build of them.
/// A build's bytes must depend on nothing but the tree, and one environment's build must compile
/// what another's does: a variable can name the toolchain, and a file can be `/proc/self/environ`.
pub fn reads_beyond(root: &Path, judged: &BTreeSet<String>, stdout: &[u8]) -> Result<Vec<String>> {
    let classes = Classes::load(root)?;
    let (members, _) = members(root)?;
    let scenarios = real_path(&root.join(SCENARIOS_DIR));
    let reads = reads_of_build(stdout, root)?;
    let mut broken = Vec::new();
    for member in members.iter().filter(|m| judged.contains(&m.name)) {
        let Some(read) = reads.get(&member.dir) else { continue };
        let is_harness = classes.class(&member.name) == Some("harness");
        let may_read = |file: &PathBuf| is_harness && file.starts_with(&scenarios);
        let beyond = Reads {
            files: read.files.iter().filter(|f| !may_read(f)).cloned().collect(),
            variables: read
                .variables
                .iter()
                .filter(|v| !DRIVER_VARIABLES.contains(&v.as_str()))
                .cloned()
                .collect(),
        };
        broken.extend(reads_outside(root, member, &beyond));
        // What it may read outside its directory must still be Rust.
        for file in read
            .files
            .iter()
            .filter(|f| may_read(f) && f.extension().is_none_or(|e| e != "rs"))
        {
            let shown = file.strip_prefix(root).unwrap_or(file).display();
            broken.push(format!("{} compiles {shown}, which has no .rs name", member.name));
        }
    }
    Ok(broken)
}

// ---- crate-graph ----

pub fn crate_graph_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    let pinned = root.join(PINNED);
    let mut broken = Vec::new();
    let reads = compiler_reads(cargo(), &root);
    let edition = workspace_edition(&root)?;

    let crates_dir = root.join("crates");
    if !crates_dir.is_dir() {
        return Err(format!("{} is missing", crates_dir.display()));
    }
    for file in all_files(&crates_dir, &root) {
        let dir = real_path(file.parent().unwrap_or(&crates_dir));
        if file.ends_with("Cargo.toml") && !members.iter().any(|m| m.dir == dir) {
            broken.push(format!("{} is under crates/ but not in the workspace", dir.display()));
        }
    }
    for member in &members {
        let name = member.name.as_str();
        if !MEMBER_DIRS.iter().any(|dir| member.dir.starts_with(root.join(dir))) {
            broken.push(format!(
                "{name} lives at {}, where no check looks",
                member.dir.display()
            ));
        }
        let Some(class) = classes.class(name) else {
            broken.push(format!("{name} is not listed in checks/crates.txt"));
            continue;
        };
        // Editions lex differently: `cr"a"` is a raw string only from 2021 on.
        if member.edition != edition {
            broken.push(format!(
                "{name} is on edition {}, not the workspace's {edition}",
                member.edition
            ));
        }
        for dep in &member.deps {
            let dep_name = dep.name.as_str();
            if class == "tool" {
                broken.push(format!("{name} is std-only but depends on {dep_name}"));
            }
            if dep.from_registry && classes.is_kernel(name) && !classes.uses(name, dep_name) {
                broken.push(format!(
                    "{name} depends on {dep_name} from outside; checks/crates.txt does not say it uses it"
                ));
            }
            if dep.path.as_deref().is_some_and(|p| p.starts_with(&pinned)) && !classes.may(name, "runtime") {
                broken.push(format!("{name} depends on the pinned runtime ({dep_name})"));
            }
        }
        let direct: BTreeSet<&str> = member.deps.iter().map(|d| d.name.as_str()).collect();
        broken.extend(link_rules(&classes, name, &Linked::all(&direct)));
        if class != "tool" && !classes.may(name, "os") {
            let is_entry = classes.may(name, "entry");
            let allowed = |p: &&String| is_pure_std(p) || (is_entry && is_item(p, &ENTRY_STD_ITEMS));
            let compiled = reads.as_ref().ok().and_then(|r| r.get(&member.dir));
            for (file, scanned) in scans(&root, member, compiled) {
                for path in std_uses(&scanned.tokens).iter().filter(|p| !allowed(p)) {
                    let what = if path.is_empty() {
                        "std by another name".to_string()
                    } else {
                        format!("std::{path}")
                    };
                    broken.push(format!("{file} reaches {what}; only the I/O crate may"));
                }
                broken.extend(unreadable(&file, &scanned));
            }
        }
    }

    // Then what is really linked, through every dependency. If the rules above are already broken,
    // the graph may not resolve, and it has nothing to add.
    match cargo_metadata(&root, &["--locked"]) {
        Ok(full) => {
            let graph = Graph::new(&full, &pinned);
            for (name, dir) in graph.strays() {
                broken.push(format!(
                    "{name} is a path crate at {dir}, neither in the workspace nor the pinned runtime"
                ));
            }
            for member in &members {
                let name = member.name.as_str();
                // What a permitted crate links is that crate's business, and so is what lies under
                // an outside crate that a `uses` line names. A crate that may not touch the OS still
                // can't do so itself, and an HTTP client below a `uses` line is still an HTTP client.
                let http = graph.reach(name, &|_, dep| classes.may(dep, "http"));
                let os_stops = |parent: &str, dep: &str| {
                    classes.may(dep, "os") || classes.may(dep, "http") || classes.uses(parent, dep)
                };
                let os = graph.reach(name, &os_stops);
                let all = graph.linked(name);
                let (all, http, os) = (strs(&all), strs(&http), strs(&os));
                for line in link_rules(
                    &classes,
                    name,
                    &Linked {
                        all: &all,
                        http: &http,
                        os: &os,
                    },
                ) {
                    if !broken.contains(&line) {
                        broken.push(line);
                    }
                }
            }
        }
        Err(error) if broken.is_empty() => return Err(error),
        Err(_) => {}
    }
    if let (Err(error), true) = (&reads, broken.is_empty()) {
        return Err(error.clone());
    }
    verdict("crate-graph", &broken)
}

fn strs(set: &BTreeSet<String>) -> BTreeSet<&str> {
    set.iter().map(String::as_str).collect()
}

/// What a crate links: everything, and what it answers for under each permission's rule.
struct Linked<'a> {
    all: &'a BTreeSet<&'a str>,
    http: &'a BTreeSet<&'a str>,
    os: &'a BTreeSet<&'a str>,
}

impl<'a> Linked<'a> {
    fn all(direct: &'a BTreeSet<&'a str>) -> Linked<'a> {
        Linked {
            all: direct,
            http: direct,
            os: direct,
        }
    }
}

/// The rules about what a crate links, for its direct dependencies or through all of them.
fn link_rules(classes: &Classes, name: &str, linked: &Linked) -> Vec<String> {
    let mut broken = Vec::new();
    for dep in linked.http {
        if classes.in_group("http-client", dep) && !classes.may(name, "http") {
            broken.push(format!("{name} links the HTTP client {dep}; only the door may"));
        }
    }
    for dep in linked.os {
        if classes.in_group("os-crate", dep) && !classes.may(name, "os") {
            broken.push(format!(
                "{name} links {dep}, which touches the OS; only the I/O crate may"
            ));
        }
    }
    for dep in linked.all {
        if name == "temper-serve" && classes.in_group("no-serve", dep) {
            broken.push(format!("temper-serve links {dep}; serving links no solver or verifier"));
        }
        if name == "temper-check" && classes.class(dep) != Some("core") {
            broken.push(format!(
                "temper-check links {dep}; the checking library links no runtime"
            ));
        }
        if classes.is_kernel(name) && classes.in_group("gate-only", dep) {
            broken.push(format!("{name} links {dep}, which only the gate may"));
        }
        if classes.is_kernel(name) && matches!(classes.class(dep), Some("harness" | "tool")) {
            broken.push(format!("{name} links {dep}, which ships in no node binary"));
        }
    }
    broken
}

/// Is this use of `std` one that reaches nothing outside the program? An empty path is a `std`
/// the scan can't follow.
fn is_pure_std(path: &str) -> bool {
    let module = path.split("::").next().unwrap_or_default();
    PURE_STD.contains(&module) || is_item(path, &PURE_STD_ITEMS)
}

fn is_item(path: &str, items: &[&str]) -> bool {
    items
        .iter()
        .any(|item| path == *item || path.starts_with(&format!("{item}::")))
}

/// The resolved dependency graph. Walks stop at the pinned runtime: what it links for itself, its
/// own bucket client and node transport included, is its own business.
struct Graph {
    names: HashMap<String, String>,
    edges: HashMap<String, Vec<String>>,
    workspace: BTreeSet<String>,
    pinned: BTreeSet<String>,
    /// The path crates that are neither workspace members nor the pinned runtime: name and place.
    strays: Vec<(String, String)>,
}

impl Graph {
    fn new(metadata: &Json, pinned_dir: &Path) -> Graph {
        let mut graph = Graph {
            names: HashMap::new(),
            edges: HashMap::new(),
            workspace: metadata
                .get("workspace_members")
                .arr()
                .iter()
                .filter_map(|id| id.str().map(str::to_string))
                .collect(),
            pinned: BTreeSet::new(),
            strays: Vec::new(),
        };
        for package in metadata.get("packages").arr() {
            let id = package.get("id").str().unwrap_or_default().to_string();
            let name = package.get("name").str().unwrap_or_default().to_string();
            // Through symlinks: the runtime under another name is still the runtime.
            let manifest = real_path(Path::new(package.get("manifest_path").str().unwrap_or_default()));
            let dir = manifest.parent().unwrap_or(Path::new(".")).to_path_buf();
            if dir.starts_with(pinned_dir) {
                graph.pinned.insert(id.clone());
            } else if package.get("source").str().is_none() && !graph.workspace.contains(&id) {
                graph.strays.push((name.clone(), dir.display().to_string()));
            }
            graph.names.insert(id, name);
        }
        for node in metadata.get("resolve").get("nodes").arr() {
            let id = node.get("id").str().unwrap_or_default().to_string();
            let linked = node.get("deps").arr().iter().filter(|dep| {
                // A dev dependency links only into tests, which do not land.
                dep.get("dep_kinds")
                    .arr()
                    .iter()
                    .any(|k| k.get("kind").str() != Some("dev"))
            });
            let linked = linked.filter_map(|dep| dep.get("pkg").str().map(str::to_string));
            // cargo's graph lists what a weak feature might bring, as wasmtime's `wasmtime-cranelift?/component-model`
            // does, though nothing builds it. Sesh, on this edit for when `temper-serve` links modules: "all yes". What
            // that node's own features turn on still counts, and `one-unsafe-call` fails if a root crate turns one on.
            let features = node.get("features").arr();
            let compiler_on = features
                .iter()
                .any(|one| one.str().is_some_and(|word| COMPILER_FEATURES.contains(&word)));
            let names = &graph.names;
            let is_wasmtime = names.get(&id).is_some_and(|name| name == WASMTIME);
            let linked = linked.filter(|dep| {
                let brought = names
                    .get(dep)
                    .is_some_and(|name| COMPILER_PACKAGES.contains(&name.as_str()));
                compiler_on || !is_wasmtime || !brought
            });
            let linked: Vec<String> = linked.collect();
            graph.edges.insert(id, linked);
        }
        graph
    }

    fn strays(&self) -> &[(String, String)] {
        &self.strays
    }

    /// The workspace crate of this name, and every package it reaches, going no further down than
    /// `stops(parent, dep)` says: a package it stops at is still reached.
    fn walk(&self, name: &str, stops: &dyn Fn(&str, &str) -> bool) -> (BTreeSet<&String>, BTreeSet<&String>) {
        let starts: BTreeSet<&String> = self
            .workspace
            .iter()
            .filter(|id| self.names.get(*id).is_some_and(|n| n == name))
            .collect();
        let name_of = |id: &String| self.names.get(id).map_or("", String::as_str);
        let mut seen = BTreeSet::new();
        let mut pending: Vec<(&String, bool)> = starts.iter().map(|id| (*id, true)).collect();
        while let Some((id, go_on)) = pending.pop() {
            let new = seen.insert(id);
            if !new || !go_on || self.pinned.contains(id) {
                continue;
            }
            for dep in self.edges.get(id).into_iter().flatten() {
                pending.push((dep, !stops(name_of(id), name_of(dep))));
            }
        }
        (starts, seen)
    }

    /// The names of what `name` reaches, itself excluded.
    fn reach(&self, name: &str, stops: &dyn Fn(&str, &str) -> bool) -> BTreeSet<String> {
        let (starts, seen) = self.walk(name, stops);
        seen.difference(&starts)
            .filter_map(|id| self.names.get(*id).cloned())
            .collect()
    }

    /// The names of everything `name` links, itself excluded.
    fn linked(&self, name: &str) -> BTreeSet<String> {
        self.reach(name, &|_, _| false)
    }

    fn reaches_pinned(&self, name: &str) -> bool {
        self.walk(name, &|_, _| false)
            .1
            .iter()
            .any(|id| self.pinned.contains(*id))
    }
}

/// A scenario counts only if it runs the simulator over the pinned runtime's real engine (C-09).
/// Says why not, when it does not.
pub fn scenarios_miss_the_simulator(root: &Path, binary: &str) -> Result<Option<String>> {
    let full = cargo_metadata(root, &["--locked"])?;
    let graph = Graph::new(&full, &root.join(PINNED));
    if !graph.linked(binary).contains("temper-sim") {
        return Ok(Some(format!("{binary} does not link temper-sim")));
    }
    if !graph.reaches_pinned("temper-sim") {
        return Ok(Some("temper-sim does not link the pinned runtime".to_string()));
    }
    Ok(None)
}

/// The unit tests and doc tests the compiler itself finds in the workspace, however they are spelled.
pub fn compiled_unit_tests(root: &Path) -> Result<Vec<String>> {
    let out = cargo()
        .args(["test", "--workspace", "--locked", "--", "--list"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo test: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "listing tests failed:\n{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let listed = String::from_utf8_lossy(&out.stdout).to_string();
    let tests = listed
        .lines()
        .filter(|l| l.ends_with(": test") || l.ends_with(": benchmark"));
    Ok(tests.map(str::to_string).collect())
}

// ---- no-escapes ----

pub fn no_escapes_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    let mut broken = build_settings(&root);
    let reads = compiler_reads(cargo(), &root);

    let manifest = root.join("Cargo.toml");
    let manifest = fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    broken.extend(loose_lints(
        &toml::entries(&manifest).map_err(|e| format!("Cargo.toml: {e}"))?,
    ));

    for member in members.iter().filter(|m| classes.is_kernel(&m.name)) {
        let path = member.dir.join("Cargo.toml");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let entries = toml::entries(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        // The one crate that may not, since the workspace's forbid can't be lowered for one call: `one-unsafe-call` holds
        // its manifest to the workspace's list with that one line lowered to deny.
        let is_the_one_call = classes.may(&member.name, ONE_UNSAFE_CALL);
        if !is_the_one_call
            && !entries
                .iter()
                .any(|(key, value)| key == "lints.workspace" && value == "true")
        {
            broken.push(format!("{} does not set [lints] workspace = true", member.name));
        }
        // These run code at build time, or read what no scan reads.
        for kind in member
            .target_kinds
            .iter()
            .filter(|k| matches!(k.as_str(), "custom-build" | "proc-macro"))
        {
            broken.push(format!("{} has a {kind} target", member.name));
        }
        for source in member.sources.iter().filter(|s| !s.starts_with(&member.dir)) {
            broken.push(format!(
                "{} builds {}, outside its directory",
                member.name,
                source.display()
            ));
        }
        let compiled = reads.as_ref().ok().and_then(|r| r.get(&member.dir));
        broken.extend(compiled.map_or(Vec::new(), |r| reads_outside(&root, member, r)));
        for (file, scanned) in scans(&root, member, compiled) {
            let mut one_expect_left = is_the_one_call;
            for escape in escapes(&scanned.tokens) {
                // Its one call's own: `one-unsafe-call` says which, token by token, and a second is still an escape.
                if std::mem::take(&mut one_expect_left) && escape == "lint suppression #[expect]" {
                    continue;
                }
                broken.push(format!("{file}: {escape}"));
            }
            broken.extend(unreadable(&file, &scanned));
            for comment in &scanned.comments {
                let is_escape = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).ends_with("-ok");
                if comment.split_whitespace().any(is_escape) {
                    broken.push(format!("{file}: escape comment: {}", comment.trim()));
                }
            }
        }
    }
    if let (Err(error), true) = (&reads, broken.is_empty()) {
        return Err(error.clone());
    }
    verdict("no-escapes", &broken)
}

/// `checks/49-one-unsafe-call`: the one exception to the rule against `unsafe` is one call in one crate, and it stays that.
pub fn one_unsafe_call_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let mut broken = Vec::new();
    let allowed: Vec<&String> = classes
        .crates
        .keys()
        .filter(|name| classes.may(name, ONE_UNSAFE_CALL))
        .collect();
    if allowed.len() != 1 || allowed.first().is_none_or(|name| *name != ONE_UNSAFE_CRATE) {
        broken.push(format!(
            "checks/crates.txt lets {allowed:?} hold an unsafe call, and only {ONE_UNSAFE_CRATE} may"
        ));
    }
    broken.extend(unsafe_anywhere_else(&root));
    broken.extend(the_one_crate_as_pinned(&root)?);
    broken.extend(the_compiler_stays_apart(&root)?);
    broken.extend(the_engine_is_pinned(&root)?);
    verdict("one-unsafe-call", &broken)
}

fn read_here(root: &Path, file: &str) -> Result<String> {
    fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))
}

/// `unsafe`, as a word of code, in any Rust file of v2's own: one, in the one file, and none anywhere else.
fn unsafe_anywhere_else(root: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    let mut in_the_one_file = 0_usize;
    for dir in OWN_CODE {
        let files = all_files(&root.join(dir), root);
        for file in files.iter().filter(|file| file.extension().is_some_and(|e| e == "rs")) {
            let shown = file.strip_prefix(root).unwrap_or(file).display().to_string();
            let Ok(text) = fs::read_to_string(file) else {
                broken.push(format!("{shown} does not read, so what it holds is not known"));
                continue;
            };
            let times = scan(&text).tokens.iter().filter(|token| *token == "unsafe").count();
            if shown == ONE_UNSAFE_FILE {
                in_the_one_file = times;
            } else if times > 0 {
                broken.push(format!("{shown} holds unsafe, and only {ONE_UNSAFE_FILE} may"));
            }
        }
    }
    if in_the_one_file != 1 {
        broken.push(format!(
            "{ONE_UNSAFE_FILE} holds unsafe {in_the_one_file} times, and may hold it once"
        ));
    }
    broken
}

/// The crate holds its manifest and one source file, each as pinned here: changing what it does means changing a file under
/// `checks/`, which is a protected change.
fn the_one_crate_as_pinned(root: &Path) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let dir = root.join(ONE_UNSAFE_MANIFEST.trim_end_matches("/Cargo.toml"));
    for file in all_files(&dir, root) {
        let shown = file.strip_prefix(root).unwrap_or(&file).display().to_string();
        if shown != ONE_UNSAFE_FILE && shown != ONE_UNSAFE_MANIFEST {
            broken.push(format!(
                "{shown}: {ONE_UNSAFE_CRATE} holds its manifest and one source file, and no more"
            ));
        }
    }
    let code = scan(&read_here(root, ONE_UNSAFE_FILE)?).tokens.join(" ");
    if code != read_here(root, ONE_UNSAFE_PINNED_CODE)?.trim() {
        broken.push(format!(
            "{ONE_UNSAFE_FILE} is not what {ONE_UNSAFE_PINNED_CODE} holds, so {ONE_UNSAFE_CRATE} has grown past its one call"
        ));
    }
    let lines_of = |text: &str| -> Vec<String> {
        let kept = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));
        kept.map(str::to_string).collect()
    };
    if lines_of(&read_here(root, ONE_UNSAFE_MANIFEST)?) != lines_of(&read_here(root, ONE_UNSAFE_PINNED_MANIFEST)?) {
        broken.push(format!(
            "{ONE_UNSAFE_MANIFEST} is not what {ONE_UNSAFE_PINNED_MANIFEST} holds: its lints, its dependencies or their features moved"
        ));
    }
    // Its lints are the workspace's, with the one lowered from forbid to deny.
    let ours =
        toml::entries(&read_here(root, ONE_UNSAFE_MANIFEST)?).map_err(|e| format!("{ONE_UNSAFE_MANIFEST}: {e}"))?;
    let workspace = toml::entries(&read_here(root, "Cargo.toml")?).map_err(|e| format!("Cargo.toml: {e}"))?;
    let lints_of = |entries: &[(String, String)], prefix: &str| -> BTreeSet<(String, String)> {
        let each = entries
            .iter()
            .filter_map(|(key, value)| Some((key.strip_prefix(prefix)?.to_string(), value.clone())));
        each.collect()
    };
    let as_the_workspace = lints_of(&workspace, "workspace.lints.")
        .into_iter()
        .map(|(lint, level)| {
            let level = if lint == "rust.unsafe_code" {
                "deny".to_string()
            } else {
                level
            };
            (lint, level)
        });
    if lints_of(&ours, "lints.") != as_the_workspace.collect() {
        broken.push(format!(
            "{ONE_UNSAFE_MANIFEST}'s lints are not the workspace's with unsafe_code at deny"
        ));
    }
    Ok(broken)
}

/// The packages a lock names, each with its version and where it is from.
fn locked_packages(text: &str) -> Vec<(String, String, Option<String>)> {
    let mut packages = Vec::new();
    for block in text.split("[[package]]").skip(1) {
        let field = |word: &str| {
            let line = block
                .lines()
                .find_map(|line| line.strip_prefix(word)?.strip_prefix(" = "));
            line.map(|value| value.trim_matches('"').to_string())
        };
        if let (Some(name), Some(version)) = (field("name"), field("version")) {
            packages.push((name, version, field("source")));
        }
    }
    packages
}

/// No crate of the root workspace turns a compiler on, so nothing there can bring one into what serve links, and the program
/// that does link one takes only what the root's own list of outside packages allows. A lock can't say this: it lists what a
/// weak feature might bring, which `wasmtime-cranelift?/component-model` does, and which nothing builds.
fn the_compiler_stays_apart(root: &Path) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let metadata = cargo_metadata(root, &["--locked"])?;
    let packages = metadata.get("packages").arr();
    let id_of = |wanted: &str| packages.iter().find(|p| p.get("name").str() == Some(wanted));
    let wasmtime = id_of("wasmtime").and_then(|package| package.get("id").str());
    let nodes = metadata.get("resolve").get("nodes").arr();
    let node = nodes.iter().find(|node| node.get("id").str() == wasmtime);
    let Some(node) = node else {
        return Err("the root workspace's graph holds no wasmtime, so this read nothing".to_string());
    };
    let on: Vec<&str> = node
        .get("features")
        .arr()
        .iter()
        .filter_map(|feature| feature.str())
        .collect();
    for feature in COMPILER_FEATURES {
        if on.contains(&feature) {
            broken.push(format!(
                "a crate of the root workspace turns on wasmtime's {feature}, which then reaches temper-serve: only {COMPILER_MANIFEST} may"
            ));
        }
    }
    if id_of(THE_COMPILING_PROGRAM).is_some() {
        broken.push(format!(
            "{THE_COMPILING_PROGRAM} is in the root workspace's graph, and its features with it"
        ));
    }
    let approved = read_here(root, APPROVED_PACKAGES)?;
    let approved: BTreeSet<&str> = approved.lines().collect();
    for (name, version, source) in locked_packages(&read_here(root, COMPILER_LOCK)?) {
        let Some(source) = source else { continue };
        if !approved.contains(format!("{name} {version} {source}").as_str()) {
            broken.push(format!(
                "{COMPILER_LOCK} holds {name} {version}, which {APPROVED_PACKAGES} has no line for"
            ));
        }
    }
    let manifest =
        toml::entries(&read_here(root, COMPILER_MANIFEST)?).map_err(|e| format!("{COMPILER_MANIFEST}: {e}"))?;
    if !manifest
        .iter()
        .any(|(key, value)| key == "lints.rust.unsafe_code" && value == "forbid")
    {
        broken.push(format!("{COMPILER_MANIFEST} does not forbid unsafe_code"));
    }
    Ok(broken)
}

/// One engine, named the same everywhere: both locks hold one version of wasmtime, each manifest pins exactly it, and the
/// pin written into each artefact says it.
fn the_engine_is_pinned(root: &Path) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let versions_in = |lock: &str| -> Result<BTreeSet<String>> {
        let packages = locked_packages(&read_here(root, lock)?);
        let wasmtime = packages.into_iter().filter(|(name, ..)| name == "wasmtime");
        Ok(wasmtime.map(|(_, version, _)| version).collect())
    };
    let (in_root, in_compiler) = (versions_in(ROOT_LOCK)?, versions_in(COMPILER_LOCK)?);
    if in_root.len() != 1 || in_root != in_compiler {
        broken.push(format!(
            "{ROOT_LOCK} locks wasmtime {in_root:?} and {COMPILER_LOCK} {in_compiler:?}, and they must be one version"
        ));
    }
    let Some(version) = in_root.first() else {
        return Ok(broken);
    };
    let pinned = format!("version = \"={version}\"");
    for manifest in ENGINE_MANIFESTS {
        if !read_here(root, manifest)?
            .lines()
            .any(|line| line.starts_with("wasmtime = ") && line.contains(&pinned))
        {
            broken.push(format!("{manifest} does not pin wasmtime with {pinned}"));
        }
    }
    let source = scan(&read_here(root, ENGINE_PIN_FILE)?).tokens;
    let named = source.iter().position(|token| token == ENGINE_PIN_NAME);
    let literal = named
        .and_then(|at| source.get(at..))
        .and_then(|rest| rest.iter().find(|token| token.starts_with('"')));
    if !literal.is_some_and(|text| text.contains(&format!("wasmtime {version}\""))) {
        broken.push(format!(
            "{ENGINE_PIN_FILE}'s {ENGINE_PIN_NAME} says {literal:?}, not wasmtime {version}"
        ));
    }
    Ok(broken)
}

/// A kernel crate compiles only Rust files in its own directory, and reads no variable but what its
/// manifest says. With no `cfg` in it, the compiler's list is the whole of its code.
fn reads_outside(root: &Path, member: &Member, reads: &Reads) -> Vec<String> {
    let name = member.name.as_str();
    let mut broken = Vec::new();
    for file in &reads.files {
        let shown = file.strip_prefix(root).unwrap_or(file).display().to_string();
        if !file.starts_with(&member.dir) {
            broken.push(format!("{name} compiles {shown}, outside its directory"));
        } else if file.extension().is_none_or(|e| e != "rs") {
            broken.push(format!("{name} compiles {shown}, which has no .rs name"));
        }
    }
    for variable in reads.variables.iter().filter(|v| !v.starts_with(MANIFEST_VARIABLES)) {
        broken.push(format!("{name} reads the variable {variable} while it compiles"));
    }
    broken
}

/// The edition every crate inherits, from the root manifest.
fn workspace_edition(root: &Path) -> Result<String> {
    let path = root.join("Cargo.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let entries = toml::entries(&text).map_err(|e| format!("Cargo.toml: {e}"))?;
    let edition = entries.into_iter().find(|(key, _)| key == "workspace.package.edition");
    edition
        .map(|(_, value)| value)
        .ok_or("Cargo.toml sets no workspace edition".to_string())
}

/// Every workspace lint must be at forbid level, and none of the required ones may be missing.
fn loose_lints(entries: &[(String, String)]) -> Vec<String> {
    let mut broken = Vec::new();
    let mut seen = BTreeSet::new();
    for (key, value) in entries {
        let Some(lint) = key.strip_prefix("workspace.lints.") else {
            continue;
        };
        // A lint is `tool.name = "level"`, or a table holding `level`, `priority` and the like.
        let parts: Vec<&str> = lint.split('.').collect();
        let (name, level) = match parts[..] {
            [_, name] => (name, value.as_str()),
            [_, name, "level"] => (name, value.as_str()),
            _ => continue,
        };
        seen.insert(name.to_string());
        if level != "forbid" {
            broken.push(format!("workspace lint {name} is at {level}, not forbid"));
        }
    }
    for lint in FORBIDDEN_LINTS.iter().filter(|lint| !seen.contains(**lint)) {
        broken.push(format!("workspace lint {lint} is missing"));
    }
    broken
}

/// Lint suppressions, expect attributes, Verus trust escapes, mutation-skip markers, and what would
/// let code past the lints or the scans (C-16): any `cfg`, since code the checks' own builds leave
/// out is code no lint reads (`cfg(not(clippy))`, `cfg(not(debug_assertions))`), a `#` that writes an
/// attribute through a macro, and non-ASCII outside a literal, where rustc's reading and this one's
/// could part.
fn escapes(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    if has_loose_hash(tokens) {
        found.push("a # that opens no attribute, which through a macro can write one".to_string());
    }
    if let Some(token) = tokens.iter().find(|t| !t.is_ascii() && !t.contains(['"', '\''])) {
        found.push(format!("{token:?}: non-ASCII outside a literal"));
    }
    let is_cfg = |t: &String| matches!(t.as_str(), "cfg" | "cfg_attr");
    let cfg_macro = (0..tokens.len()).any(|i| word(i) == "cfg" && word(i + 1) == "!");
    if cfg_macro || attributes(tokens).iter().any(|attribute| attribute.iter().any(is_cfg)) {
        found.push("a cfg: code the checks' builds leave out is code no lint reads".to_string());
    }
    for attribute in attributes(tokens) {
        let has = |name: &str| attribute.iter().any(|t| t == name);
        for suppression in ["allow", "expect", "warn"] {
            if has(suppression) {
                found.push(format!("lint suppression #[{suppression}]"));
            }
        }
        // Built from macro input, it could be any of these, and the token would not be here.
        if has("$") {
            found.push("an attribute built from a macro's input".to_string());
        }
        if has("verifier") && attribute.iter().any(|t| t.starts_with("external")) {
            found.push("Verus trust escape verifier external".to_string());
        }
        if has("rustfmt") {
            found.push("#[rustfmt::...], which takes code out of the one format".to_string());
        }
    }
    for i in 0..tokens.len() {
        if TRUST_ESCAPES.contains(&word(i)) || word(i).starts_with("assume_") {
            found.push(format!("Verus trust escape {}", word(i)));
        }
        if matches!(word(i), "assume" | "admit") && word(i + 1) == "(" {
            found.push(format!("Verus trust escape {}()", word(i)));
        }
        if word(i) == "mutants" && word(i + 1) == "::" {
            found.push(format!("mutation-skip marker mutants::{}", word(i + 2)));
        }
    }
    found
}
