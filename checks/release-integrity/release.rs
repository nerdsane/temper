//! What ships is what was built and tested (C-13): the one way a kernel binary is released, and the checks on the way.
//!
//! - `tree`: every package's licence is on the list, no built binary or module is in the tree or in its history, what
//!   builds a binary is pinned by digest, and nothing but `release` can publish.
//! - `build`: the rehearsal. The kernel binaries built twice, at two paths, with the locked set and the pinned toolchain,
//!   come out byte for byte the same, and each, stamped, says what it was built from and is tried.
//! - `advisories`: no package in either lock has a security advisory, unless Sesh approved an exception.
//! - `release <directory>`: all of it for a commit on main where every check passed, from a clean checkout of it on the
//!   machine holding those results, leaving there the binaries and a manifest of their hashes.
//!
//! No step publishes: until Sesh answers (SPEC C-13), no public release exists, the pinned runtime stays in the private
//! repo, and so there is nothing to sign yet. What a publish would sign is the manifest's build hash.
//!
//! This file is a program of its own, built with plain `rustc` by `checks/84-release-integrity`. Exit 0 means all holds,
//! exit 1 that a promise is broken, and exit 2 that this could not tell, which a machine with no network or no pinned
//! tools can't.

#[path = "../../tools/temper-v2/src/json.rs"]
mod json;
#[path = "../../tools/temper-v2/src/toml.rs"]
mod toml;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;

use json::Json;

type Result<T> = std::result::Result<T, String>;

/// The licences C-13 allows, as their SPDX names say them.
const ALLOWED: [&str; 8] = [
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "Zlib",
    "Unicode-3.0",
    "Unicode-DFS-2016",
];
/// C-13's one reading: this counts as Apache-2.0, for this package and what it pulls in, and for no other package.
const ALLOWED_WITH: (&str, &str) = ("Apache-2.0", "LLVM-exception");
const THE_ONE_READING_IS_FOR: &str = "wasmtime";
/// What is in the kernel's dependency set, and what the pinned runtime carries (cleared the same way).
const MANIFESTS: [&str; 2] = ["Cargo.toml", "vendor/temperd/Cargo.toml"];
const LOCKS: [&str; 2] = ["Cargo.lock", "vendor/temperd/Cargo.lock"];
/// Where the words of a copyleft licence would show a crate was vendored whatever its manifest says.
const COPYLEFT_WORDS: [&str; 3] = [
    "GNU GENERAL PUBLIC LICENSE",
    "GNU AFFERO GENERAL PUBLIC",
    "GNU LESSER GENERAL PUBLIC",
];

/// The names no built thing should have.
const BUILT_EXTENSIONS: [&str; 13] = [
    "wasm", "cwasm", "rlib", "rmeta", "a", "o", "so", "dylib", "dll", "exe", "lib", "jar", "class",
];
/// How built things and what could carry one start.
const BUILT_STARTS: [(&[u8], &str); 14] = [
    (b"\x7fELF", "an ELF program or library"),
    (b"\x00\x61\x73\x6d", "a WebAssembly module"),
    (b"!<arch>\n", "an object archive"),
    (b"\xfe\xed\xfa\xce", "a Mach-O program"),
    (b"\xfe\xed\xfa\xcf", "a Mach-O program"),
    (b"\xce\xfa\xed\xfe", "a Mach-O program"),
    (b"\xcf\xfa\xed\xfe", "a Mach-O program"),
    (b"\xca\xfe\xba\xbe", "a Mach-O or Java binary"),
    (b"MZ\x90\0", "a Windows program"),
    (b"\x1f\x8b", "a gzip archive"),
    (b"PK\x03\x04", "a zip archive"),
    (b"\xfd7zXZ\0", "an xz archive"),
    (b"\x28\xb5\x2f\xfd", "a zstd archive"),
    (b"BZh9", "a bzip2 archive"),
];
/// A module's first bytes written out in text, each split so this file holds none of them whole.
const MODULE_IN_BASE64: &str = concat!("AGF", "zbQ");
/// The same, in text with no spaces and in lower case.
const MODULE_IN_TEXT: [&str; 5] = [
    concat!("0061", "736d"),
    concat!("\\", "0asm"),
    concat!("\\", "x00asm"),
    concat!("0x00,", "0x61,0x73,0x6d"),
    concat!("[0,", "97,115,109"),
];
/// The module build's own bytes, the one exception to the text scans (Sesh, decision 164 (r), "Named exception"):
/// `checks/module-build/build.rs` tests that admission refuses a compiled module, so it writes a module's first four
/// bytes, a backslash and a zero then `asm`, on these three lines, each exactly as it stands there: the compiled module
/// a bundle may not hold and the raw bundle whose bytes aren't text (`nothing_else_builds`), and the header its walk of
/// the tree looks for (`none_in_the_tree`). In that one file, in the tree and in its history, the text scans read each
/// of these lines, once, as empty (`without_own_bytes`), and all else as before. Each is split here so this file holds
/// none of them whole. `own_bytes_alone` tries the scan on them and on each near miss, on every run.
const MODULE_BUILD_OWN_BYTES: (&str, [&str; 3]) = (
    "checks/module-build/build.rs",
    [
        concat!(r#"        text: "\"#, r#"0asm".to_string(),"#),
        concat!(
            r#"    let raw = b"temper-bundle\nscorer.rs 8\n\"#,
            r#"0asm\xff\xff\xff\xff\n".to_vec();"#
        ),
        concat!(
            r#"        if file.ends_with(".wasm") || bytes.starts_with(b"\"#,
            r#"0asm") {"#
        ),
    ],
);

/// Files that hosted machines run, none of which the checks would stand behind.
const HOSTED: [&str; 7] = [
    ".github/workflows/",
    ".gitlab-ci",
    ".circleci/",
    ".travis.yml",
    "Jenkinsfile",
    "azure-pipelines",
    ".buildkite/",
];
/// Two words on one line that publish something.
const PUBLISHING: [(&str, &str); 5] = [
    ("cargo", "publish"),
    ("gh", "release"),
    ("docker", "push"),
    ("npm", "publish"),
    ("twine", "upload"),
];
/// What speaks of publishing and can't do it, or is this program.
const NOT_READ_FOR_PUBLISHING: [&str; 7] = [
    "checks/",
    "tools/",
    "plants/",
    "docs/",
    "promises/",
    ".claude/",
    "AGENTS.md",
];

/// The kernel binaries that ship, each its own package's program of that name, and the seed program admission runs as one
/// of its tools, which the lock pins by admission's own source tree, so it ships from the same release (decision 122).
const ADMISSION: &str = "temper-admission";
const SEEDS: &str = "temper-seeds";
const SHIPPED: [(&str, &str); 5] = [
    (ADMISSION, ADMISSION),
    ("temper-serve", "temper-serve"),
    ("temper-sim", SEEDS),
    // The one program serve runs, beside it (C-15, S-READ-10).
    ("temper-sim-app", "temper-sim-app"),
    // What put.sh runs to keep each stored app at a version the release coming in reads (t-v2-ir-bump-keeps-stores-readable).
    ("temper-stores", "temper-stores"),
];
const STAMP_MARK: &[u8] = b"TEMPER-V2-BUILT-FROM:";
const STAMP_ROOM: usize = 146;
/// What admission must have to judge a bundle, and the app `checks/44-admission-no-modes` tries it on.
const ADMISSION_TOOLS: [&str; 5] = ["cvc5", "z3", "module_compile", "verus", "rustc"];
const VERUS: &str = "verus-0.2026.10.26/verus-x86-linux/verus";
const AN_APP: &str = "checks/admission-binary/app.qnt";
const WRITE_APP: &str = "checks/release-integrity/write_app.rs";
const FIRST_STEP: &str = "parse and type-check into canonical IR";

const TOOL_LOCK: &str = "crates/temper-admission/src/tool_lock.rs";
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

const ADVISORY_DB: &str = "https://github.com/RustSec/advisory-db";
/// One RUSTSEC id a line, then where Sesh approved it. A line needs Sesh's words.
const EXCEPTIONS: &str = "checks/release-integrity/advisory-exceptions.txt";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let outcome = match args[..] {
        ["tree"] => whole_tree(Path::new(".")),
        ["build"] => rehearsal(Path::new(".")),
        ["advisories"] => advisories(Path::new(".")),
        ["release", directory] => release(Path::new("."), Path::new(directory)),
        _ => Err("usage: release tree | build | advisories | release <directory>".to_string()),
    };
    match outcome {
        Ok(broken) if broken.is_empty() => ExitCode::SUCCESS,
        Ok(broken) => {
            for line in broken {
                println!("release-integrity: {line}");
            }
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("release-integrity: {message}");
            ExitCode::from(2)
        }
    }
}

// ---- running things ----

/// What a command printed, if it succeeded. A failed command is no answer.
fn ran(command: &mut Command, what: &str) -> Result<Vec<u8>> {
    let out = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{what}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{what}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = ran(
        Command::new("git").arg("-C").arg(root).args(args),
        &format!("git {}", args.join(" ")),
    )?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

fn sha256_of(path: &Path) -> Result<String> {
    let out = ran(Command::new("sha256sum").arg(path), "sha256sum")?;
    let said = String::from_utf8_lossy(&out);
    said.split(' ')
        .next()
        .map(str::to_string)
        .filter(|hash| hash.len() == 64)
        .ok_or(format!("sha256sum said {said}"))
}

/// Every file in this tree as it stands, committed or not, so a patch in the tree is read too.
fn files_here(root: &Path) -> Result<Vec<String>> {
    let out = git(root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"])?;
    let mut files: Vec<String> = out
        .split('\0')
        .filter(|file| !file.is_empty())
        .map(str::to_string)
        .collect();
    files.sort();
    files.dedup();
    Ok(files)
}

/// A place for what this makes, which goes with the build output and is kept between runs.
fn scratch(root: &Path) -> Result<PathBuf> {
    let parent = env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let work = parent.join("release-integrity");
    fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    work.canonicalize().map_err(|e| e.to_string())
}

// ---- the tree ----

fn whole_tree(root: &Path) -> Result<Vec<String>> {
    let parts: [fn(&Path) -> Result<Vec<String>>; 4] = [licences, built_things, pins, ways_to_publish];
    let mut broken = gathered(parts.iter().map(|part| part(root)).collect())?;
    broken.extend(gathered_refuses());
    Ok(broken)
}

/// What the parts found, together. A part that could not run is a finding of its own, "could not run: ...", beside
/// what the others found, so that no finding hides it; with nothing else found, this could not tell.
fn gathered(answers: Vec<Result<Vec<String>>>) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let mut unknown = Vec::new();
    for answer in answers {
        match answer {
            Ok(found) => broken.extend(found),
            Err(message) => unknown.push(message),
        }
    }
    if broken.is_empty() && !unknown.is_empty() {
        return Err(unknown.join("; "));
    }
    broken.extend(unknown.iter().map(|message| format!("could not run: {message}")));
    Ok(broken)
}

/// `gathered` on a part that could not run, beside one that found something and beside one that found nothing.
fn gathered_refuses() -> Vec<String> {
    let found = || Ok(vec!["found".to_string()]);
    let failed = || Err("no history".to_string());
    let cases: [(Vec<Result<Vec<String>>>, Result<Vec<String>>); 3] = [
        (vec![found(), failed()], Ok(vec!["found".to_string(), "could not run: no history".to_string()])),
        (vec![Ok(Vec::new()), failed()], Err("no history".to_string())),
        (vec![found(), Ok(Vec::new())], Ok(vec!["found".to_string()])),
    ];
    let mut broken = Vec::new();
    for (answers, wanted) in cases {
        let said = gathered(answers);
        if said != wanted {
            broken.push(format!("the tree's parts, gathered, say {said:?}, not {wanted:?}"));
        }
    }
    broken
}

// ---- licences ----

fn metadata(root: &Path, manifest: &str) -> Result<Json> {
    let out = ran(
        Command::new("cargo")
            .args(["metadata", "--locked", "--format-version", "1", "--manifest-path"])
            .arg(root.join(manifest)),
        &format!("cargo metadata of {manifest}"),
    )?;
    Json::parse(&String::from_utf8_lossy(&out)).map_err(|e| format!("cargo metadata of {manifest}: {e}"))
}

/// A package's id and everything it depends on, from cargo's own graph.
fn pulled_in_by(metadata: &Json, name: &str) -> BTreeSet<String> {
    let depends: BTreeMap<&str, &[Json]> = metadata
        .get("resolve")
        .get("nodes")
        .arr()
        .iter()
        .map(|node| (node.get("id").str().unwrap_or_default(), node.get("dependencies").arr()))
        .collect();
    let by_name = |package: &&Json| package.get("name").str() == Some(name);
    let mut waiting: Vec<&str> = metadata
        .get("packages")
        .arr()
        .iter()
        .filter(by_name)
        .filter_map(|package| package.get("id").str())
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(id) = waiting.pop() {
        if seen.insert(id.to_string()) {
            waiting.extend(
                depends
                    .get(id)
                    .into_iter()
                    .flat_map(|deps| deps.iter())
                    .filter_map(Json::str),
            );
        }
    }
    seen
}

/// Does an SPDX expression leave a way to take this package under the list? `/` is an old spelling of OR.
fn cleared(expression: &str, one_reading: bool) -> bool {
    let spaced = expression.replace('(', " ( ").replace(')', " ) ").replace('/', " OR ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let mut reader = Expression {
        words: &words,
        at: 0,
        one_reading,
    };
    reader.either().filter(|_| reader.at == words.len()).unwrap_or(false)
}

/// `either := both (OR both)*`, `both := one (AND one)*`, `one := ( either ) | name [WITH name]`. Anything else reads as
/// nothing, so it is not cleared.
struct Expression<'a> {
    words: &'a [&'a str],
    at: usize,
    one_reading: bool,
}

impl Expression<'_> {
    fn next_is(&mut self, word: &str) -> bool {
        let found = self.words.get(self.at) == Some(&word);
        self.at += usize::from(found);
        found
    }

    fn either(&mut self) -> Option<bool> {
        let mut holds = self.both()?;
        while self.next_is("OR") {
            holds |= self.both()?;
        }
        Some(holds)
    }

    fn both(&mut self) -> Option<bool> {
        let mut holds = self.one()?;
        while self.next_is("AND") {
            holds &= self.one()?;
        }
        Some(holds)
    }

    fn one(&mut self) -> Option<bool> {
        if self.next_is("(") {
            let holds = self.either()?;
            return self.next_is(")").then_some(holds);
        }
        let name = *self.words.get(self.at)?;
        self.at += 1;
        if self.next_is("WITH") {
            let exception = *self.words.get(self.at)?;
            self.at += 1;
            return Some(self.one_reading && (name, exception) == ALLOWED_WITH);
        }
        Some(ALLOWED.contains(&name))
    }
}

/// Every package in the kernel's set and the pinned runtime's, and any manifest under `crates/` or `vendor/` neither
/// links, since a vendored crate is in the repo whatever depends on it.
fn licences(root: &Path) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let mut read = BTreeSet::new();
    for manifest in MANIFESTS {
        let metadata = metadata(root, manifest)?;
        let under = pulled_in_by(&metadata, THE_ONE_READING_IS_FOR);
        for package in metadata.get("packages").arr() {
            let (name, version) = (
                package.get("name").str().unwrap_or("?"),
                package.get("version").str().unwrap_or("?"),
            );
            let id = package.get("id").str().unwrap_or_default();
            read.insert(package.get("manifest_path").str().unwrap_or_default().to_string());
            match package.get("license").str() {
                Some(licence) if cleared(licence, under.contains(id)) => {}
                Some(licence) => broken.push(format!(
                    "{name} {version} is licensed {licence}, which is not on C-13's list"
                )),
                None => broken.push(format!(
                    "{name} {version} names no licence, so it is not on C-13's list"
                )),
            }
        }
    }
    let here = root.canonicalize().map_err(|e| e.to_string())?;
    for file in files_here(root)? {
        let in_scope = file.starts_with("vendor/") || file.starts_with("crates/");
        if !in_scope {
            continue;
        }
        let path = root.join(&file);
        if file.ends_with("Cargo.toml") && !read.contains(here.join(&file).to_string_lossy().as_ref()) {
            let text = fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
            let entries = toml::entries(&text).map_err(|e| format!("{file}: {e}"))?;
            for (key, value) in entries {
                let bad = match key.as_str() {
                    "package.license" => !cleared(&value, false),
                    "package.license-file" => true,
                    _ => false,
                };
                if bad {
                    broken.push(format!("{file} says {key} = {value}, which is not on C-13's list"));
                }
            }
        }
        if !path.is_file() {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| format!("{file}: {e}"))?;
        let holds = |words: &&&str| bytes.windows(words.len()).any(|window| window == words.as_bytes());
        if let Some(words) = COPYLEFT_WORDS.iter().find(holds) {
            broken.push(format!(
                "{file} holds the words {words:?}, and no copyleft crate may enter"
            ));
        }
    }
    Ok(broken)
}

// ---- no built thing in the repo ----

/// What makes these bytes a built thing, if anything does. Text that holds a module's first bytes counts: a build can
/// be committed as a literal as well as a file.
fn built_kind(path: &str, bytes: &[u8]) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if let Some((_, extension)) = name.rsplit_once('.') {
        if BUILT_EXTENSIONS.contains(&extension) {
            return Some(format!("a .{extension} file"));
        }
    }
    if let Some((_, kind)) = BUILT_STARTS.iter().find(|(start, _)| bytes.starts_with(start)) {
        return Some((*kind).to_string());
    }
    let holds = |text: &[u8], needle: &str| text.windows(needle.len()).any(|window| window == needle.as_bytes());
    let text = without_own_bytes(path, bytes);
    if holds(&text, MODULE_IN_BASE64) {
        return Some("a WebAssembly module in base64".to_string());
    }
    let squeezed: Vec<u8> = text
        .iter()
        .filter(|byte| !byte.is_ascii_whitespace())
        .map(u8::to_ascii_lowercase)
        .collect();
    MODULE_IN_TEXT
        .iter()
        .find(|needle| holds(&squeezed, needle))
        .map(|needle| format!("a WebAssembly module written out as {needle}"))
}

/// What the text scans read of a file: all of it, but in the module build, each of its own lines, once and exactly as
/// it stands there, as an empty line (Sesh, decision 164 (r)). A line that differs by a byte is read whole.
fn without_own_bytes<'a>(path: &str, bytes: &'a [u8]) -> Cow<'a, [u8]> {
    let (place, own) = MODULE_BUILD_OWN_BYTES;
    if path != place {
        return Cow::Borrowed(bytes);
    }
    let mut left = own.to_vec();
    let lines: Vec<&[u8]> = bytes
        .split(|byte| *byte == b'\n')
        .map(|line| match left.iter().position(|own| own.as_bytes() == line) {
            Some(at) => {
                left.remove(at);
                &b""[..]
            }
            None => line,
        })
        .collect();
    Cow::Owned(lines.join(&b'\n'))
}

/// `built_kind` on the module build's own bytes, where they are, and on each near miss of them: the same bytes anywhere
/// else, in that file or another, and other bytes in their place, are each still a module written out.
fn own_bytes_alone() -> Vec<String> {
    let (place, own) = MODULE_BUILD_OWN_BYTES;
    let module = MODULE_IN_TEXT[1];
    let own: Vec<String> = own.iter().map(|line| line.to_string()).collect();
    let file_of = |lines: &[String]| format!("fn main() {{\n{}\n}}\n", lines.join("\n")).into_bytes();
    let with = |more: String| file_of(&[own.clone(), vec![more]].concat());
    let changed = |at: usize, to: String| {
        let mut lines = own.clone();
        lines[at] = to;
        file_of(&lines)
    };
    let under_another = format!("vendor/{place}");
    // What each is, where, its bytes, and whether the scan should find a module there.
    let mut cases: Vec<(String, &str, Vec<u8>, bool)> = vec![
        ("its own lines, where they are".into(), place, file_of(&own), false),
        (
            "its own lines in another file".into(),
            "checks/module-build/common.rs",
            file_of(&own),
            true,
        ),
        (
            "its own lines under another folder".into(),
            under_another.as_str(),
            file_of(&own),
            true,
        ),
        (
            "the same bytes on a line of their own in it".into(),
            place,
            with(format!("    let planted = b\"{module}\";")),
            true,
        ),
        (
            "the same bytes in a comment in it".into(),
            place,
            with(format!("    // {module}")),
            true,
        ),
    ];
    let whole_header = format!("{module}\\x01\\0\\0\\0");
    let others = [
        ("a whole module header", whole_header.as_str()),
        ("the same bytes written another way", MODULE_IN_TEXT[2]),
        ("the same bytes as numbers", MODULE_IN_TEXT[3]),
        ("the same bytes in base64", MODULE_IN_BASE64),
    ];
    for (at, line) in own.iter().enumerate() {
        let number = at + 1;
        cases.push((format!("its line {number} twice"), place, with(line.clone()), true));
        for (what, by) in others {
            let other = changed(at, line.replacen(module, by, 1));
            cases.push((format!("{what} in its line {number}"), place, other, true));
        }
        let again = format!("{line} // {module}");
        cases.push((
            format!("the same bytes again on its line {number}"),
            place,
            changed(at, again),
            true,
        ));
    }
    let mut broken = Vec::new();
    for (what, path, bytes, wanted) in cases {
        match (built_kind(path, &bytes), wanted) {
            (Some(kind), false) => broken.push(format!("the module build's own bytes, {what}, are taken for {kind}")),
            (None, true) => broken.push(format!(
                "{what}, at {path}, is not found, and it holds a module's bytes"
            )),
            _ => {}
        }
    }
    broken
}

/// Every file in the tree as it stands, and every file in the history behind it, since "ever" means history too.
fn built_things(root: &Path) -> Result<Vec<String>> {
    let mut broken: BTreeSet<String> = own_bytes_alone().into_iter().collect();
    for file in files_here(root)? {
        let path = root.join(&file);
        if !path.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| format!("{file}: {e}"))?;
        if let Some(kind) = built_kind(&file, &bytes) {
            broken.insert(format!("{file} is {kind}, and no built binary or module is committed"));
        }
    }
    for (commit_path, bytes) in blobs_in_history(root)? {
        if let Some(kind) = built_kind(&commit_path, &bytes) {
            broken.insert(format!(
                "{commit_path}, in this history, is {kind}, and no built binary or module is ever committed"
            ));
        }
    }
    Ok(broken.into_iter().collect())
}

fn blobs_in_history(root: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let listed = git(root, &["rev-list", "--objects", "HEAD"])?;
    let objects: Vec<(String, String)> = listed
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(_, path)| !path.is_empty())
        .map(|(id, path)| (id.to_string(), path.to_string()))
        .collect();
    let mut batch = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git cat-file: {e}"))?;
    let (Some(mut input), Some(mut output)) = (batch.stdin.take(), batch.stdout.take()) else {
        return Err("git cat-file gave no pipes".to_string());
    };
    let ids: Vec<String> = objects.iter().map(|(id, _)| id.clone()).collect();
    let feeder = thread::spawn(move || {
        for id in ids {
            if writeln!(input, "{id}").is_err() {
                return;
            }
        }
    });
    let mut all = Vec::new();
    output.read_to_end(&mut all).map_err(|e| format!("git cat-file: {e}"))?;
    feeder.join().map_err(|_| "feeding git cat-file failed".to_string())?;
    let status = batch.wait().map_err(|e| format!("git cat-file: {e}"))?;
    if !status.success() {
        return Err(format!("git cat-file: {status}"));
    }
    let mut blobs = Vec::new();
    let mut rest = &all[..];
    for (id, path) in objects {
        let end = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or("git cat-file ended early")?;
        let header = String::from_utf8_lossy(&rest[..end]).to_string();
        let words: Vec<&str> = header.split(' ').collect();
        let [said_id, kind, size] = words[..] else {
            return Err(format!("git cat-file said {header}"));
        };
        if said_id != id {
            return Err(format!("git cat-file answered {said_id} for {id}"));
        }
        let size: usize = size.parse().map_err(|_| format!("git cat-file said {header}"))?;
        let body = rest.get(end + 1..end + 1 + size).ok_or("git cat-file ended early")?;
        if kind == "blob" {
            blobs.push((path, body.to_vec()));
        }
        rest = rest.get(end + 2 + size..).ok_or("git cat-file ended early")?;
    }
    Ok(blobs)
}

// ---- pins ----

/// The lock's rows: name, version and sha256, in the order the source says them.
fn lock_rows(root: &Path) -> Result<BTreeMap<String, (String, String)>> {
    let path = root.join(TOOL_LOCK);
    let text = fs::read_to_string(&path).map_err(|e| format!("{TOOL_LOCK}: {e}"))?;
    let (_, rows) = text.split_once("pub const LOCK").ok_or("the tool lock has no LOCK")?;
    let (rows, _) = rows.split_once("];").ok_or("the tool lock's LOCK does not end")?;
    let literals: Vec<&str> = rows.split('"').skip(1).step_by(2).collect();
    let in_threes = literals.chunks_exact(3);
    if literals.len() % 3 != 0 || literals.is_empty() {
        return Err(format!("the tool lock's LOCK holds {} literals", literals.len()));
    }
    Ok(in_threes
        .map(|row| (row[0].to_string(), (row[1].to_string(), row[2].to_string())))
        .collect())
}

/// Where the tool the lock names is, as this tree's toolchain and this machine resolve it.
fn tool_here(root: &Path, tool: &str) -> Result<PathBuf> {
    let toolchain = |name: &str| -> Result<PathBuf> {
        let out = ran(
            Command::new("rustup").args(["which", name]).current_dir(root),
            "rustup which",
        )?;
        Ok(PathBuf::from(String::from_utf8_lossy(&out).trim()))
    };
    match tool {
        "rustc" | "cargo" => toolchain(tool),
        "rust-lld" => {
            let rustc = toolchain("rustc")?;
            let said = ran(Command::new(&rustc).arg("-vV"), "rustc -vV")?;
            let said = String::from_utf8_lossy(&said).to_string();
            let host = said
                .lines()
                .find_map(|line| line.strip_prefix("host: "))
                .ok_or("rustc names no host")?;
            let sysroot = ran(
                Command::new(&rustc).args(["--print", "sysroot"]),
                "rustc --print sysroot",
            )?;
            let sysroot = String::from_utf8_lossy(&sysroot).trim().to_string();
            Ok(Path::new(&sysroot).join("lib/rustlib").join(host).join("bin/rust-lld"))
        }
        "cc" => {
            let path = env::var_os("PATH").unwrap_or_default();
            let found = env::split_paths(&path)
                .map(|dir| dir.join("cc"))
                .find(|file| file.is_file());
            found
                .ok_or("no cc on the search path")?
                .canonicalize()
                .map_err(|e| e.to_string())
        }
        other => Err(format!("{other} is no tool that builds a binary")),
    }
}

fn one_tool(
    root: &Path,
    rows: &BTreeMap<String, (String, String)>,
    tool: &str,
    broken: &mut Vec<String>,
) -> Result<()> {
    let Some((_, sha256)) = rows.get(tool) else {
        broken.push(format!("{TOOL_LOCK} pins no {tool}, which builds what ships"));
        return Ok(());
    };
    let path = tool_here(root, tool)?;
    let here = sha256_of(&path)?;
    if here != *sha256 {
        broken.push(format!(
            "{tool} at {} is sha256 {here}, and the lock pins {sha256}",
            path.display()
        ));
    }
    Ok(())
}

/// The toolchain as the lock pins it; each outside package by its checksum; each image by a digest.
fn pins(root: &Path) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let rows = lock_rows(root)?;
    let toolchain =
        fs::read_to_string(root.join("rust-toolchain.toml")).map_err(|e| format!("rust-toolchain.toml: {e}"))?;
    let entries = toml::entries(&toolchain)?;
    let channel = entries
        .iter()
        .find(|(key, _)| key == "toolchain.channel")
        .map(|(_, value)| value.as_str());
    let exact = |text: &str| text.split('.').count() == 3 && text.split('.').all(|part| part.parse::<u32>().is_ok());
    match channel {
        Some(channel) if !exact(channel) => {
            broken.push(format!("the toolchain is {channel}, which names no one release"))
        }
        Some(channel) => {
            for tool in ["rustc", "cargo", "rust-lld"] {
                if rows.get(tool).is_some_and(|(version, _)| version != channel) {
                    broken.push(format!(
                        "the toolchain is {channel}, and the lock pins {tool} at another version"
                    ));
                }
            }
        }
        None => broken.push("rust-toolchain.toml names no channel".to_string()),
    }
    for tool in ["rustc", "cargo", "rust-lld"] {
        one_tool(root, &rows, tool, &mut broken)?;
    }
    for lock in LOCKS {
        let text = fs::read_to_string(root.join(lock)).map_err(|e| format!("{lock}: {e}"))?;
        for entry in text.split("[[package]]").skip(1) {
            let field = |key: &str| {
                entry
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .map(|value| value.trim_matches('"'))
            };
            let name = field("name = ").unwrap_or("?");
            let (source, checksum) = (field("source = "), field("checksum = "));
            let pinned = match source {
                None => true,
                Some(CRATES_IO) => checksum.is_some_and(|sum| sum.len() == 64),
                Some(other) => {
                    other.starts_with("git+") && other.rsplit_once('#').is_some_and(|(_, rev)| rev.len() == 40)
                }
            };
            if !pinned {
                broken.push(format!("{lock} holds {name} from {source:?} with no digest"));
            }
        }
    }
    for file in files_here(root)? {
        let name = file.rsplit('/').next().unwrap_or(&file).to_ascii_lowercase();
        let is_image_file =
            name.starts_with("dockerfile") || name.starts_with("containerfile") || name.ends_with(".dockerfile");
        let may_name_an_image = name.ends_with(".yml") || name.ends_with(".yaml");
        if !is_image_file && !may_name_an_image {
            continue;
        }
        let text = fs::read_to_string(root.join(&file)).unwrap_or_default();
        for line in text.lines() {
            let line = line.trim_start();
            let names_one = if is_image_file {
                line.to_ascii_uppercase().starts_with("FROM ")
            } else {
                line.starts_with("image:")
            };
            if names_one && !line.contains("@sha256:") {
                broken.push(format!("{file} names an image by no digest: {line}"));
            }
        }
    }
    Ok(broken)
}

// ---- ways to publish ----

/// The files of `checks/` that are no check, as `tools/temper-v2`'s `CHECK_DATA` names them.
const CHECK_DATA: [&str; 2] = ["crates.txt", "dst-seeds"];

/// Every check in `checks/` at this commit, by name.
fn checks_at(root: &Path, commit: &str) -> Result<Vec<String>> {
    let listed = git(root, &["ls-tree", commit, "--", "checks/"])?;
    let files = listed.lines().filter_map(|entry| entry.split_once('\t'));
    let files = files.filter(|(what, _)| what.split_whitespace().nth(1) == Some("blob"));
    let names = files.filter_map(|(_, path)| path.strip_prefix("checks/"));
    Ok(names.filter(|name| !CHECK_DATA.contains(name)).map(str::to_string).collect())
}

/// Did every check pass at this commit, which main stood at? Each check in `checks/` at that very commit has an answer
/// in the commit's records here, whole runs' and every part run's together, and each answer passed, so a run of some of
/// the checks does not count, nor does a commit main's first-parent line doesn't hold. Why not, if not.
fn landed(root: &Path, results: &Path, main: &str, commit: &str) -> std::result::Result<(), String> {
    let mut answers: BTreeMap<String, bool> = BTreeMap::new();
    let mut found = false;
    let (whole, check, part) = (commit.to_string(), format!("{commit}.check"), format!("{commit}.part"));
    let of_it = |name: &str| name == whole || name == check || name == part || name.starts_with(&format!("{part}."));
    let entries = fs::read_dir(results).into_iter().flatten().filter_map(|entry| entry.ok());
    let named = entries.filter(|entry| of_it(&*entry.file_name().to_string_lossy()));
    let mut files: Vec<PathBuf> = named.map(|entry| entry.path()).collect();
    files.sort();
    for file in files {
        let Ok(record) = fs::read_to_string(file) else {
            continue;
        };
        found = true;
        let lines: Vec<&str> = record.lines().collect();
        if !lines.contains(&format!("commit={commit}").as_str()) {
            return Err(format!("the record for {commit} is another commit's"));
        }
        if !lines.contains(&"ok=true") {
            return Err(format!("the checks did not all pass at {commit}"));
        }
        for said in lines.iter().filter_map(|line| line.strip_prefix("check=")) {
            let (name, verdict) = said.split_once(' ').unwrap_or((said, ""));
            let passed = verdict.split(' ').next() == Some("ok");
            *answers.entry(name.to_string()).or_insert(true) &= passed;
        }
    }
    if !found {
        return Err(format!("{commit} has no record here"));
    }
    if let Some((name, _)) = answers.iter().find(|(_, passed)| !**passed) {
        return Err(format!("{name} failed at {commit}"));
    }
    for name in checks_at(root, commit)? {
        if !answers.contains_key(&name) {
            return Err(format!("{name} has no answer at {commit}"));
        }
    }
    let line = git(root, &["rev-list", "--first-parent", main]).map_err(|_| format!("main does not hold {commit}"))?;
    if !line.lines().any(|stood| stood == commit) {
        return Err(format!("main's first-parent line does not hold {commit}"));
    }
    Ok(())
}

/// `landed` on what an actual history gives: a commit on main where every check passed, and each way of not being one.
fn landed_refuses(root: &Path) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let head = git(root, &["rev-parse", "HEAD"])?;
    let Ok(parent) = git(root, &["rev-parse", "HEAD^"]) else {
        return Err("this history has only one commit, so a landing can't be tried".to_string());
    };
    let results = scratch(root)?.join("results");
    fs::remove_dir_all(&results).ok();
    fs::create_dir_all(&results).map_err(|e| e.to_string())?;
    let (of_parent, of_head) = (checks_at(root, &parent)?, checks_at(root, &head)?);
    let Some((one, rest)) = of_parent.split_first() else {
        return Err(format!("{parent} has no checks, so a landing can't be tried"));
    };
    let one = std::slice::from_ref(one);
    let answers = |checks: &[String], verdict: &str| -> String {
        checks.iter().map(|name| format!("check={name} {verdict} 1.0\n")).collect()
    };
    let record = |commit: &str, file: &str, ok: bool, checks: &[String], verdict: &str| -> Result<()> {
        let text = format!("commit={commit}\ntime=1\nok={ok}\n{}", answers(checks, verdict));
        fs::write(results.join(file), text).map_err(|e| e.to_string())
    };
    let (whole, part) = (format!("{parent}.check"), format!("{parent}.part"));
    let mut says = |what: &str, wanted: bool, answer: std::result::Result<(), String>| {
        if answer.is_ok() != wanted {
            broken.push(format!(
                "a release is {} when {what}: {answer:?}",
                if wanted { "refused" } else { "allowed" }
            ));
        }
    };
    says(
        "no check ran at the commit",
        false,
        landed(root, &results, &head, &parent),
    );
    record(&parent, &whole, true, &of_parent, "ok")?;
    says(
        "every check passed and main holds the commit",
        true,
        landed(root, &results, &head, &parent),
    );
    says(
        "main does not hold the commit",
        false,
        landed(root, &results, &parent, &head),
    );
    record(&head, &format!("{head}.check"), true, &of_head, "ok")?;
    says(
        "main does not hold the commit, whatever its record",
        false,
        landed(root, &results, &parent, &head),
    );
    record(&parent, &part, true, one, "FAIL")?;
    says(
        "a part's record says a check failed at the commit",
        false,
        landed(root, &results, &head, &parent),
    );
    fs::remove_file(results.join(&part)).map_err(|e| e.to_string())?;
    record(&parent, &whole, false, &of_parent, "ok")?;
    says(
        "a record of the commit does not say ok",
        false,
        landed(root, &results, &head, &parent),
    );
    record(&parent, &whole, true, rest, "ok")?;
    says(
        "the checks that ran at the commit leave one out",
        false,
        landed(root, &results, &head, &parent),
    );
    record(&parent, &part, true, one, "ok")?;
    says(
        "a part's record answers for the check the whole run left out",
        true,
        landed(root, &results, &head, &parent),
    );
    fs::remove_file(results.join(&whole)).map_err(|e| e.to_string())?;
    let before = format!("commit={parent}\ntime=1\nok=true\ngate=true\n{}", answers(rest, "ok"));
    fs::write(results.join(&parent), before).map_err(|e| e.to_string())?;
    says(
        "a record written before, with its gate= line, answers with a part's",
        true,
        landed(root, &results, &head, &parent),
    );
    fs::remove_file(results.join(&part)).map_err(|e| e.to_string())?;
    record(&parent, &format!("{part}.1"), true, one, "FAIL")?;
    record(&parent, &format!("{part}.2"), true, one, "ok")?;
    says(
        "two part runs at the commit answer one check, and one of them is red",
        false,
        landed(root, &results, &head, &parent),
    );
    fs::remove_file(results.join(format!("{part}.1"))).map_err(|e| e.to_string())?;
    says(
        "a part run's own record answers for the check the rest left out",
        true,
        landed(root, &results, &head, &parent),
    );
    let line = git(root, &["rev-list", "--first-parent", &head])?;
    let line: BTreeSet<&str> = line.lines().collect();
    let merges = git(root, &["rev-list", "--first-parent", "--merges", &head])?;
    let mut seconds = merges.lines().filter_map(|merge| git(root, &["rev-parse", &format!("{merge}^2")]).ok());
    let Some(second) = seconds.find(|second| !line.contains(second.as_str())) else {
        return Err("main's first-parent line has no merge, so a second parent can't be tried".to_string());
    };
    record(&second, &format!("{second}.check"), true, &checks_at(root, &second)?, "ok")?;
    says(
        "every check passed at a commit that reached main only as a merge's second parent",
        false,
        landed(root, &results, &head, &second),
    );
    fs::write(results.join(&parent), format!("commit={head}\nok=true\n")).map_err(|e| e.to_string())?;
    says(
        "the record is another commit's",
        false,
        landed(root, &results, &head, &parent),
    );
    Ok(broken)
}

/// Nothing but `release` could publish: no hosted workflow, no command in a script or a crate, no package cargo would
/// send, and `release` itself takes only a commit on main where every check passed.
fn ways_to_publish(root: &Path) -> Result<Vec<String>> {
    let mut broken = landed_refuses(root)?;
    for file in files_here(root)? {
        if HOSTED.iter().any(|hosted| file.starts_with(hosted)) {
            broken.push(format!(
                "{file} is run by a hosted machine, and a release runs only from a commit where every check passed"
            ));
        }
        if NOT_READ_FOR_PUBLISHING.iter().any(|spoken| file.starts_with(spoken)) || file.ends_with(".md") {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(&file)) else {
            continue;
        };
        for line in text.lines() {
            let words: Vec<&str> = line.split(|c: char| !c.is_alphanumeric()).collect();
            if PUBLISHING
                .iter()
                .any(|(first, second)| words.contains(first) && words.contains(second))
            {
                broken.push(format!(
                    "{file} publishes outside a commit where every check passed: {}",
                    line.trim()
                ));
            }
        }
    }
    let here = root.canonicalize().map_err(|e| e.to_string())?;
    for manifest in MANIFESTS {
        for package in metadata(root, manifest)?.get("packages").arr() {
            let in_the_repo = package.get("source").str().is_none()
                && package
                    .get("manifest_path")
                    .str()
                    .is_some_and(|path| Path::new(path).starts_with(&here));
            let never = matches!(package.get("publish"), Json::Arr(registries) if registries.is_empty());
            if in_the_repo && !never {
                let name = package.get("name").str().unwrap_or("?");
                broken.push(format!(
                    "{name} can be sent to a registry: its manifest needs publish = false"
                ));
            }
        }
    }
    Ok(broken)
}

// ---- the build ----

/// One kernel binary, built, stamped and tried.
struct Built {
    program: String,
    build: String,
    shipped: String,
    path: PathBuf,
}

/// The source's content hash: the git tree of the files as they stand, in an index of its own.
fn content_hash(root: &Path, work: &Path) -> Result<String> {
    let index = work.join("index");
    fs::remove_file(&index).ok();
    let in_own_index = |args: &[&str]| -> Result<String> {
        let out = ran(
            Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .env("GIT_INDEX_FILE", &index),
            "git, for the content hash",
        )?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    };
    in_own_index(&["add", "--all", "--force", "--", ".", ":(exclude,top)target"])?;
    let tree = in_own_index(&["write-tree"]);
    fs::remove_file(&index).ok();
    tree
}

/// A copy of the tree as it stands, at this path, since a build must not depend on where it was made. It keeps each
/// file's time, so what is built here stays fresh until a commit changes it.
fn copy_tree(root: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        fs::remove_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    for file in files_here(root)? {
        let (from, into) = (root.join(&file), to.join(&file));
        let Ok(meta) = from.symlink_metadata() else { continue };
        if let Some(parent) = into.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if meta.is_symlink() {
            let link = fs::read_link(&from).map_err(|e| e.to_string())?;
            symlink(link, &into).map_err(|e| e.to_string())?;
        } else if meta.is_file() {
            fs::copy(&from, &into).map_err(|e| format!("{file}: {e}"))?;
            let modified = meta.modified().map_err(|e| format!("{file}: {e}"))?;
            let copied = fs::File::options()
                .write(true)
                .open(&into)
                .map_err(|e| format!("{file}: {e}"))?;
            copied.set_modified(modified).map_err(|e| format!("{file}: {e}"))?;
        }
    }
    Ok(())
}

/// A release build of these programs: the locked set, the toolchain the tree pins, and nothing of this machine's paths
/// or environment in the bytes.
fn build(tree: &Path, target: &Path) -> Result<()> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    let cargo_home = env::var_os("CARGO_HOME").map_or_else(|| Path::new(&home).join(".cargo"), PathBuf::from);
    let prefixes = [(tree, "/temper"), (target, "/target"), (cargo_home.as_path(), "/cargo")]
        .map(|(path, as_named)| format!("{}={as_named}", path.display()));
    let rust_flags: Vec<String> = prefixes
        .iter()
        .map(|prefix| format!("--remap-path-prefix={prefix}"))
        .collect();
    let c_flags: Vec<String> = prefixes
        .iter()
        .map(|prefix| format!("-ffile-prefix-map={prefix}"))
        .collect();
    let mut command = Command::new("cargo");
    command.args(["build", "-q", "--release", "--locked"]);
    for (package, program) in SHIPPED {
        command.args(["-p", package, "--bin", program]);
    }
    command.current_dir(tree).env_clear();
    for name in [
        "PATH",
        "HOME",
        "CARGO_HOME",
        "RUSTUP_HOME",
        "CARGO_BUILD_JOBS",
        "TMPDIR",
    ] {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }
    let flags = |all: &[String]| all.join(" ");
    command
        .env("CARGO_TARGET_DIR", target)
        .env("CARGO_INCREMENTAL", "0")
        .env("RUSTFLAGS", flags(&rust_flags))
        .env("CFLAGS", flags(&c_flags))
        .env("CXXFLAGS", flags(&c_flags))
        .env("SOURCE_DATE_EPOCH", "0")
        .env("TZ", "UTC")
        .env("LC_ALL", "C");
    ran(&mut command, "the release build").map(|_| ())
}

/// Where the blanks of the stamp start, if these bytes hold exactly one.
fn stamp_place(bytes: &[u8]) -> std::result::Result<Option<usize>, String> {
    let blank = [STAMP_MARK, &[b' '; STAMP_ROOM]].concat();
    let places: Vec<usize> = bytes
        .windows(blank.len())
        .enumerate()
        .filter(|(_, window)| *window == blank.as_slice())
        .map(|(at, _)| at)
        .collect();
    match places[..] {
        [] => Ok(None),
        [one] => Ok(Some(one + STAMP_MARK.len())),
        _ => Err(format!("{} stamps", places.len())),
    }
}

/// The search path a run of admission needs, with each tool found as `checks/44-admission-no-modes` finds it.
fn tools_for_admission(work: &Path) -> Result<PathBuf> {
    let dir = work.join("tools");
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let home = PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?);
    let path = env::var_os("PATH").unwrap_or_default();
    let solvers = env::var_os("TEMPER_V2_SOLVERS").map_or_else(|| home.join("opt/solvers"), PathBuf::from);
    for tool in ADMISSION_TOOLS {
        let mut candidates = vec![];
        match tool {
            // module_compile is built by `tools/module-compile/pinned.sh` and put beside the solvers on each machine
            // (decision 118), as checks/44-admission-no-modes finds it.
            "cvc5" | "z3" | "module_compile" => candidates.push(solvers.join(tool)),
            "verus" => candidates.extend([home.join("opt").join(VERUS), home.join(".local/opt").join(VERUS)]),
            _ => {}
        }
        candidates.extend(env::split_paths(&path).map(|dir| dir.join(tool)));
        let found = if tool == "rustc" {
            let out = ran(Command::new("rustup").args(["which", "rustc"]), "rustup which rustc")?;
            Some(PathBuf::from(String::from_utf8_lossy(&out).trim()))
        } else {
            candidates.into_iter().find(|file| file.is_file())
        };
        let found = found.ok_or(format!("no {tool} here, so admission can't be tried"))?;
        symlink(found, dir.join(tool)).map_err(|e| e.to_string())?;
    }
    Ok(dir)
}

/// A bundle the loader takes: an app with its marked part from the one generator, built from what this build built.
fn a_bundle_the_loader_takes(root: &Path, target: &Path, work: &Path) -> Result<PathBuf> {
    let deps = target.join("release/deps");
    let newest = fs::read_dir(&deps)
        .map_err(|e| format!("{}: {e}", deps.display()))?
        .filter_map(|entry| entry.ok().map(|one| one.path()))
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("libtemper_check-") && name.ends_with(".rlib")
        })
        .max_by_key(|path| fs::metadata(path).and_then(|meta| meta.modified()).ok())
        .ok_or("this build holds no temper-check")?;
    let writer = work.join("write_app");
    ran(
        Command::new("rustc")
            .args(["--edition", "2024", "--cap-lints", "allow", "-o"])
            .arg(&writer)
            .arg("-L")
            .arg(format!("dependency={}", deps.display()))
            .arg("--extern")
            .arg(format!("temper_check={}", newest.display()))
            .arg(root.join(WRITE_APP))
            .current_dir(root),
        "building what writes the app",
    )?;
    let bundle = work.join("bundle.qnt");
    ran(
        Command::new(&writer).arg(root.join(AN_APP)).arg(&bundle),
        "writing the app's marked part",
    )?;
    Ok(bundle)
}

/// The built program tried as it will ship: admission judges a bundle the loader takes, with no environment, in an empty
/// directory, and comes past the first step.
fn try_admission(
    root: &Path,
    program: &Path,
    seeds: &Path,
    target: &Path,
    work: &Path,
    broken: &mut Vec<String>,
) -> Result<()> {
    let tools = tools_for_admission(work)?;
    symlink(seeds, tools.join(SEEDS)).map_err(|e| e.to_string())?;
    let empty = fresh_dir(&work.join("empty"))?;
    let bundle = a_bundle_the_loader_takes(root, target, work)?;
    let store = work.join("store");
    if store.exists() {
        fs::remove_dir_all(&store).map_err(|e| e.to_string())?;
    }
    let out = Command::new(program)
        .arg("--bundle")
        .arg(&bundle)
        .arg("--store")
        .arg(&store)
        .env_clear()
        .env("PATH", &tools)
        .current_dir(&empty)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("running {}: {e}", program.display()))?;
    let told = String::from_utf8_lossy(&out.stdout).to_string();
    let lines: Vec<&str> = told.lines().collect();
    match lines.last() {
        Some(last) if last.contains("will not run") => {
            return Err(format!(
                "the release's admission would not run with what this machine holds: {last}"
            ));
        }
        Some(last) if last.contains(FIRST_STEP) => broken.push(format!(
            "the release's admission stopped at its first step, so this tried only that: {last}"
        )),
        Some(last) if last.starts_with("admission: admitted") => {}
        // checks/admission-binary/app.qnt is an app the install checks admit: a release whose admission refuses it
        // can't admit what it has to, whatever step it refused it at.
        Some(last) if last.starts_with("admission: refused") => broken.push(format!(
            "the release's admission refused checks/admission-binary/app.qnt, which it has to admit: {last}"
        )),
        other => broken.push(format!("the release's admission gave no verdict: {other:?}")),
    }
    if fs::read_dir(&store).map_or(true, |mut written| written.next().is_none()) {
        broken.push("the release's admission journaled nothing".to_string());
    }
    Ok(())
}

fn fresh_dir(path: &Path) -> Result<PathBuf> {
    if path.exists() {
        fs::remove_dir_all(path).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(path).map_err(|e| e.to_string())?;
    Ok(path.to_path_buf())
}

/// Each kernel binary this tree holds, built twice and compared, then stamped with this commit and tried.
fn build_stamp_and_try(root: &Path, commit: &str, content: &str, broken: &mut Vec<String>) -> Result<Vec<Built>> {
    let work = scratch(root)?;
    let places = [
        (work.join("tree-a"), work.join("target-a")),
        (work.join("deeper/tree-b"), work.join("target-b")),
    ];
    // One after the other, since a memory-limited box holds one release build's largest crates at a time.
    for (tree, target) in &places {
        copy_tree(root, tree)?;
        build(tree, target)?;
    }
    let out = fresh_dir(&work.join("out"))?;
    let mut built = Vec::new();
    for (_, program) in SHIPPED {
        let one = places[0].1.join("release").join(program);
        let other = places[1].1.join("release").join(program);
        let bytes = fs::read(&one).map_err(|e| format!("{}: {e}", one.display()))?;
        if bytes != fs::read(&other).map_err(|e| format!("{}: {e}", other.display()))? {
            broken.push(format!(
                "{program} built twice from one tree gave two binaries: sha256 {} and {}",
                sha256_of(&one)?,
                sha256_of(&other)?
            ));
            continue;
        }
        let build_hash = sha256_of(&one)?;
        let Some(place) = stamp_place(&bytes).map_err(|e| format!("{program} holds {e}"))? else {
            broken.push(format!(
                "{program} holds no stamp, so it can't say what it was built from"
            ));
            continue;
        };
        let words = format!("{commit} {content} {build_hash}");
        if words.len() != STAMP_ROOM {
            return Err(format!("{words} does not fill the stamp"));
        }
        let mut stamped = bytes;
        stamped[place..place + STAMP_ROOM].copy_from_slice(words.as_bytes());
        let path = out.join(program);
        fs::write(&path, &stamped).map_err(|e| format!("{}: {e}", path.display()))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;

        // It says what it was stamped with, from no environment and an empty directory. Admission has no modes, so it
        // says so when told nothing, and temper-serve when asked.
        let said = format!("built from commit {commit}, content {content}, build {build_hash}");
        let empty = fresh_dir(&work.join("empty"))?;
        let run = Command::new(&path)
            .args(if program == ADMISSION {
                None
            } else {
                Some("--built-from")
            })
            .env_clear()
            .current_dir(&empty)
            .stdin(Stdio::null())
            .output();
        let run = run.map_err(|e| format!("{program}: {e}"))?;
        let told = String::from_utf8_lossy(&run.stdout).to_string();
        if told.lines().next().is_none_or(|first| !first.contains(&said)) {
            broken.push(format!("{program} was stamped and does not say so: {told}"));
        }
        built.push(Built {
            program: program.to_string(),
            build: build_hash,
            shipped: sha256_of(&path)?,
            path,
        });
    }
    // Admission runs the seed program as one of its tools, so it is tried once both are stamped.
    let stamped = |name: &str| built.iter().find(|one| one.program == name).map(|one| one.path.clone());
    if let (Some(admission), Some(seeds)) = (stamped(ADMISSION), stamped(SEEDS)) {
        try_admission(root, &admission, &seeds, &places[0].1, &work, broken)?;
    }
    Ok(built)
}

fn rehearsal(root: &Path) -> Result<Vec<String>> {
    let work = scratch(root)?;
    let commit = git(root, &["rev-parse", "HEAD"])?;
    let content = content_hash(root, &work)?;
    let mut broken = Vec::new();
    let built = build_stamp_and_try(root, &commit, &content, &mut broken)?;
    for one in &built {
        println!(
            "release-integrity: {} rebuilds to one build, {}, and says so",
            one.program, one.build
        );
    }
    Ok(broken)
}

// ---- advisories ----

/// A version as numbers. A pre-release reads as its release, which is how the lock's few read here.
fn numbers(version: &str) -> Vec<u64> {
    let plain = version.split(['-', '+']).next().unwrap_or(version);
    plain.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

/// Does this version meet one comparison of a version requirement, as the advisory database writes them?
fn meets(version: &[u64], comparison: &str) -> bool {
    let comparison = comparison.trim();
    let (operator, wanted) = [">=", "<=", ">", "<", "=", "^", "~"]
        .iter()
        .find_map(|operator| comparison.strip_prefix(operator).map(|rest| (*operator, rest.trim())))
        .unwrap_or(("^", comparison));
    let wanted = numbers(wanted);
    let padded = |numbers: &[u64]| -> [u64; 3] { [0, 1, 2].map(|at| numbers.get(at).copied().unwrap_or(0)) };
    let (have, full) = (padded(version), padded(&wanted));
    // The first number that may not change: a caret's first non-zero one, a tilde's minor if named.
    let same_up_to = |places: usize| have[..places] == full[..places];
    match operator {
        ">=" => have >= full,
        "<=" => have <= full,
        ">" => have > full,
        "<" => have < full,
        "=" => same_up_to(wanted.len().min(3)),
        "~" => have >= full && same_up_to(wanted.len().min(2)),
        _ => {
            let places = full
                .iter()
                .position(|number| *number != 0)
                .map_or(wanted.len().min(3), |at| (at + 1).min(wanted.len().max(1)));
            have >= full && same_up_to(places)
        }
    }
}

/// Does this version meet a requirement, its comparisons separated by commas?
fn meets_all(version: &[u64], requirement: &str) -> bool {
    requirement.split(',').all(|comparison| meets(version, comparison))
}

/// The database as it stands today: an old copy can't say nothing is wrong today.
fn advisory_database(root: &Path) -> Result<PathBuf> {
    let held = scratch(root)?.join("advisory-db");
    if held.join(".git").exists() {
        git(&held, &["fetch", "--quiet", "--depth", "1", "origin", "HEAD"])?;
        git(&held, &["reset", "--quiet", "--hard", "FETCH_HEAD"])?;
    } else {
        let parent = held.parent().ok_or("the database has no place")?;
        git(
            parent,
            &["clone", "--quiet", "--depth", "1", ADVISORY_DB, "advisory-db"],
        )?;
    }
    Ok(held)
}

/// A vulnerability in a package in either lock, read directly from the RustSec database. An informational advisory, as
/// `cargo audit` counts them, is said and is no finding.
fn advisories(root: &Path) -> Result<Vec<String>> {
    let database = advisory_database(root)?;
    let exceptions = fs::read_to_string(root.join(EXCEPTIONS)).map_err(|e| format!("{EXCEPTIONS}: {e}"))?;
    let approved: BTreeSet<&str> = exceptions
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    let mut packages = BTreeSet::new();
    for lock in LOCKS {
        let text = fs::read_to_string(root.join(lock)).map_err(|e| format!("{lock}: {e}"))?;
        for entry in text.split("[[package]]").skip(1) {
            let field = |key: &str| {
                entry
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .map(|value| value.trim_matches('"').to_string())
            };
            if field("source = ").is_some() {
                packages.insert((
                    field("name = ").unwrap_or_default(),
                    field("version = ").unwrap_or_default(),
                    lock,
                ));
            }
        }
    }
    if packages.is_empty() {
        return Err("the locks hold no package, so nothing was read".to_string());
    }
    let mut read = 0;
    let mut broken = Vec::new();
    for (name, version, lock) in &packages {
        let Ok(files) = fs::read_dir(database.join("crates").join(name)) else {
            continue;
        };
        for file in files {
            let path = file.map_err(|e| e.to_string())?.path();
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut parts = text.split("```");
            let front = parts
                .nth(1)
                .and_then(|fenced| fenced.strip_prefix("toml"))
                .ok_or(format!("{} has no front matter", path.display()))?;
            let title = parts
                .next()
                .and_then(|rest| rest.lines().find_map(|line| line.strip_prefix("# ")))
                .unwrap_or("no title");
            let entries = toml::entries(front).map_err(|e| format!("{}: {e}", path.display()))?;
            read += 1;
            let values = |key: &'static str| {
                entries
                    .iter()
                    .filter(move |(found, _)| found == key)
                    .map(|(_, value)| value.as_str())
            };
            let id = values("advisory.id").next().unwrap_or("an advisory");
            let locked = numbers(version);
            let fixed = values("versions.patched")
                .chain(values("versions.unaffected"))
                .any(|requirement| meets_all(&locked, requirement));
            if fixed || values("advisory.withdrawn").next().is_some() {
                continue;
            }
            if let Some(kind) = values("advisory.informational").next() {
                println!("release-integrity: informational, {kind}: {id}: {name} {version}");
            } else if approved.contains(id) {
                println!("release-integrity: approved by Sesh: {id}: {name} {version}");
            } else {
                broken.push(format!("{id}: {name} {version} in {lock}: {title}"));
            }
        }
    }
    if read == 0 {
        return Err("no advisory in the database names a package here, so it read nothing".to_string());
    }
    println!(
        "release-integrity: {} packages against {read} advisories on them",
        packages.len()
    );
    Ok(broken)
}

// ---- the release ----

/// Everything, from a clean checkout of a commit on main where every check passed. It leaves the binaries and their
/// manifest.
fn release(root: &Path, into: &Path) -> Result<Vec<String>> {
    let work = scratch(root)?;
    git(
        root,
        &[
            "fetch",
            "--quiet",
            "origin",
            "+refs/heads/main:refs/remotes/origin/main",
        ],
    )?;
    let commit = git(root, &["rev-parse", "HEAD"])?;
    let main = git(root, &["rev-parse", "refs/remotes/origin/main"])?;
    let content = content_hash(root, &work)?;
    if content != git(root, &["rev-parse", "HEAD^{tree}"])? {
        return Ok(vec![format!(
            "the files here are not commit {commit}, so they can't be released"
        )]);
    }
    let common = PathBuf::from(git(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    let results = common.join("temper-v2/results");
    if let Err(why) = landed(root, &results, &main, &commit) {
        return Ok(vec![format!(
            "a release runs only from a commit on main where every check passed: {why}"
        )]);
    }
    let mut broken = whole_tree(root)?;
    broken.extend(advisories(root)?);
    let rows = lock_rows(root)?;
    one_tool(root, &rows, "cc", &mut broken)?;
    if !broken.is_empty() {
        return Ok(broken);
    }
    let built = build_stamp_and_try(root, &commit, &content, &mut broken)?;
    if !broken.is_empty() {
        return Ok(broken);
    }
    fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    let rustc = rows.get("rustc").ok_or("the lock pins no rustc")?;
    let mut manifest = format!(
        "commit {commit}\ncontent {content}\nlock {}\nrustc {} {}\n",
        sha256_of(&root.join(LOCKS[0]))?,
        rustc.0,
        rustc.1
    );
    for one in built {
        fs::copy(&one.path, into.join(&one.program)).map_err(|e| format!("{}: {e}", one.program))?;
        manifest.push_str(&format!(
            "binary {} build {} shipped {}\n",
            one.program, one.build, one.shipped
        ));
    }
    fs::write(into.join("MANIFEST"), &manifest).map_err(|e| e.to_string())?;
    print!("{manifest}");
    Ok(Vec::new())
}
