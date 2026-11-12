use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::json::Json;
use crate::source::{all_files, attributes, has_loose_hash, has_no_std, scan, source_files, std_uses};
use crate::{Result, cargo, is_build_setting, repo_root, toml};

const NO_OS_TARGET: &str = "x86_64-unknown-none";
const NO_OS_RUSTFLAGS: &str = r#"["--cfg", "poly1305_backend=\"soft\""]"#;
const PINNED: &str = "vendor/temperd";
const MEMBER_DIRS: [&str; 3] = ["crates", "tools", "scenarios"];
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
const ENTRY_STD_ITEMS: [&str; 3] = ["env::args", "process::ExitCode", "process::exit"];
const TRUST_ESCAPES: [&str; 4] = [
    "external_body",
    "external_fn_specification",
    "external_type_specification",
    "external_trait_specification",
];
const MANIFEST_VARIABLES: &str = "CARGO_PKG_";

const MAY: [&str; 6] = ["http", "os", "runtime", "entry", "build", ONE_UNSAFE_CALL];
const ONE_UNSAFE_CALL: &str = "one-unsafe-call";
pub const ONE_UNSAFE_FILE: &str = "crates/temper-module-load/src/lib.rs";
const ONE_UNSAFE_CRATE: &str = "temper-module-load";
const ONE_UNSAFE_MANIFEST: &str = "crates/temper-module-load/Cargo.toml";
const ONE_UNSAFE_PINNED_CODE: &str = "checks/one-unsafe-call/lib.tokens";
const ONE_UNSAFE_PINNED_MANIFEST: &str = "checks/one-unsafe-call/Cargo.toml.lines";
const OWN_CODE: [&str; 3] = ["crates", "scenarios", "tools"];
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
const COMPILER_FEATURES: [&str; 2] = ["cranelift", "winch"];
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

pub fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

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

pub fn verdict(check: &str, broken: &[String]) -> Result<bool> {
    for line in broken {
        println!("{check}: {line}");
    }
    if broken.is_empty() {
        println!("{check}: ok");
    }
    Ok(broken.is_empty())
}

#[derive(Default)]
pub struct Reads {
    pub files: BTreeSet<PathBuf>,
    pub variables: BTreeSet<String>,
}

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

fn scans(root: &Path, member: &Member, reads: Option<&Reads>) -> Vec<(String, crate::source::Scan)> {
    let in_dir = source_files(&member.dir, root).into_iter().map(|path| real_path(&path));
    let mut files: BTreeSet<PathBuf> = in_dir.collect();
    files.extend(reads.into_iter().flat_map(|r| r.files.iter().cloned()));
    let mut scanned = Vec::new();
    let (mut data, mut code) = (BTreeSet::new(), BTreeSet::new());
    let mut unknown = false;
    for path in files.iter().filter(|path| member.build_script.as_ref() != Some(*path)) {
        if let Ok(bytes) = fs::read(path) {
            let shown = path.strip_prefix(root).unwrap_or(path).display().to_string();
            let one = scan(&String::from_utf8_lossy(&bytes));
            // A Rust file the scan could not read whole may hold an include it can't see, so it reads as one.
            if is_rust(path) && (one.unterminated || included(path, &one, &mut data, &mut code)) {
                unknown = true;
            }
            scanned.push((path, shown, one));
        }
    }
    let mut out = Vec::new();
    for (path, shown, mut one) in scanned {
        // A file no Rust source names but as data, by a literal `include_str!` or `include_bytes!` path, is none
        // rustc parses, so a literal of Rust's that never closes there is no file it would refuse: Quint's primed
        // variables in a fixture's marked part read so. A Rust file, one any source names as code (`include!`, a
        // module's `path`), and any file of a crate that may name code in a way this can't read, stay refused.
        if !unknown && !is_rust(path) && data.contains(path) && !code.contains(path) {
            one.unterminated = false;
        }
        out.push((shown, one));
    }
    out
}

fn is_rust(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "rs")
}

/// The files a Rust source names by a literal path in `include_str!` or `include_bytes!`, which the compiler reads as
/// data, and in `include!` or an attribute's `path = "..."` (a module's `#[path]`), which it reads as code, each
/// resolved from the source's own directory as the compiler resolves it. It answers whether the source may name code
/// another way this can't read: an `include!` whose argument is no plain literal (`concat!`, a raw string, a macro's
/// `$p`), or an attribute's `path =` that is no plain literal. Then nothing the crate reads is cleared as data.
fn included(
    source: &Path,
    scanned: &crate::source::Scan,
    data: &mut BTreeSet<PathBuf>,
    code: &mut BTreeSet<PathBuf>,
) -> bool {
    let tokens = &scanned.tokens;
    let Some(dir) = source.parent() else {
        return true;
    };
    let plain = |literal: Option<&String>| {
        literal
            .and_then(|literal| literal.strip_prefix('"'))
            .and_then(|literal| literal.strip_suffix('"'))
            .filter(|path| !path.contains('\\'))
            .map(|path| real_path(&dir.join(path)))
    };
    let is = |at: usize, word: &str| tokens.get(at).is_some_and(|token| token == word);
    let mut unknown = false;
    // How deep inside an attribute's brackets the reading is, `#[` or `#![` opening one.
    let mut in_attribute = 0_usize;
    for (at, token) in tokens.iter().enumerate() {
        let after_a_hash = is(at.wrapping_sub(1), "#");
        let opens_an_attribute = after_a_hash || (is(at.wrapping_sub(1), "!") && is(at.wrapping_sub(2), "#"));
        match token.as_str() {
            "[" if in_attribute > 0 || opens_an_attribute => in_attribute += 1,
            "]" if in_attribute > 0 => in_attribute -= 1,
            "include_str" | "include_bytes" if is(at + 1, "!") => {
                if let (true, Some(path)) = (is(at + 2, "("), plain(tokens.get(at + 3))) {
                    data.insert(path);
                }
            }
            "include" if is(at + 1, "!") => match (is(at + 2, "("), plain(tokens.get(at + 3))) {
                (true, Some(path)) => {
                    code.insert(path);
                }
                _ => unknown = true,
            },
            "path" if in_attribute > 0 && is(at + 1, "=") => match plain(tokens.get(at + 2)) {
                Some(path) => {
                    code.insert(path);
                }
                None => unknown = true,
            },
            _ => {}
        }
    }
    unknown
}

fn unreadable(file: &str, scanned: &crate::source::Scan) -> Option<String> {
    scanned
        .unterminated
        .then(|| format!("{file}: a literal or comment never closes, which rustc would refuse"))
}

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

pub fn core_build_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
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

const DETERMINISTIC: [&str; 4] = ["temper-kernel", "temper-host", "temper-sim", "temper-scenarios"];
const DRIVER_VARIABLES: [&str; 3] = ["DETERMINISM_FIX", "DETERMINISM_STRUCTURE", "DETERMINISM_DRIVER"];
const SCENARIOS_DIR: &str = "scenarios";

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

pub fn program_crates(root: &Path) -> Result<BTreeSet<String>> {
    let classes = Classes::load(root)?;
    let named = classes.crates.keys().filter(|name| classes.may(name, "entry"));
    Ok(named.cloned().collect())
}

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

fn is_pure_std(path: &str) -> bool {
    let module = path.split("::").next().unwrap_or_default();
    PURE_STD.contains(&module) || is_item(path, &PURE_STD_ITEMS)
}

fn is_item(path: &str, items: &[&str]) -> bool {
    items
        .iter()
        .any(|item| path == *item || path.starts_with(&format!("{item}::")))
}

struct Graph {
    names: HashMap<String, String>,
    edges: HashMap<String, Vec<String>>,
    workspace: BTreeSet<String>,
    pinned: BTreeSet<String>,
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
                dep.get("dep_kinds")
                    .arr()
                    .iter()
                    .any(|k| k.get("kind").str() != Some("dev"))
            });
            let linked = linked.filter_map(|dep| dep.get("pkg").str().map(str::to_string));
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

    fn reach(&self, name: &str, stops: &dyn Fn(&str, &str) -> bool) -> BTreeSet<String> {
        let (starts, seen) = self.walk(name, stops);
        seen.difference(&starts)
            .filter_map(|id| self.names.get(*id).cloned())
            .collect()
    }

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
        let is_the_one_call = classes.may(&member.name, ONE_UNSAFE_CALL);
        if !is_the_one_call
            && !entries
                .iter()
                .any(|(key, value)| key == "lints.workspace" && value == "true")
        {
            broken.push(format!("{} does not set [lints] workspace = true", member.name));
        }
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

fn workspace_edition(root: &Path) -> Result<String> {
    let path = root.join("Cargo.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let entries = toml::entries(&text).map_err(|e| format!("Cargo.toml: {e}"))?;
    let edition = entries.into_iter().find(|(key, _)| key == "workspace.package.edition");
    edition
        .map(|(_, value)| value)
        .ok_or("Cargo.toml sets no workspace edition".to_string())
}

fn loose_lints(entries: &[(String, String)]) -> Vec<String> {
    let mut broken = Vec::new();
    let mut seen = BTreeSet::new();
    for (key, value) in entries {
        let Some(lint) = key.strip_prefix("workspace.lints.") else {
            continue;
        };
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
