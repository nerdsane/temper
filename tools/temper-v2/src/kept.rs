//! A check's answer kept for its inputs, Sesh's decision 116: "Per commit we check very light only what the commit
//! touches". A script names what it reads in a line `reads = ["path", "crate:<name>", "spec"]`, in a comment or not: a
//! path in the tree, a crate of the workspace with every crate of it that one links and the pinned runtime, or the SPEC
//! this tool is told of. `tracked:<pathspec>` names every tracked file a git pathspec matches, as `tracked:*.qnt`, by
//! its blob. `version:<tool>` names a tool outside the tree by what `<tool> --version` says, and
//! `outside:<absolute path>` or `outside:$VARIABLE` a file or directory outside it by each file's path, size and
//! modification time. A pass on a commit is kept under the hash of what the check reads as that commit has it, and a
//! later commit whose inputs hash the same takes that pass without running the check. A failure is never kept, so a
//! check that failed runs again on every commit. A script with no `reads` line runs on every commit, and so does every
//! check under `TEMPER_V2_FRESH`.
//!
//! Besides what it names, a check reads only what it can be seen to: its own script; the runner that starts it, as
//! `RUNNER` and the variables it passes say; this tool's code, if the script runs this tool; and, if it builds Rust
//! (it, or a file of its own under `checks/` that it names, runs cargo, rustc or this tool, or it names a crate), the
//! cargo settings, the toolchain file, the compiler as `rustc -vV` names it, every member's manifest, since cargo loads
//! them all for a build of any one, and `Cargo.lock`, all of which `--locked` holds a build of any crate to. So a
//! change to this tool's code keeps the passes of checks that don't run it, and a check that builds no Rust keeps its
//! pass through a change to the build's settings.
//!
//! The passes are kept for the machine, not for one tree, in `~/.temper-v2/kept/<check>/<key>` or in `TEMPER_V2_KEPT`,
//! so every tree on it with the same inputs takes the pass one of them earned. Only this tree's own build of the tool
//! takes or keeps one, so a tool built elsewhere, whose code the key would not name, keeps nothing. A gate machine runs
//! only the gate's trees, so what agents' trees keep on theirs never reaches it.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{git, structure};

/// What every build of Rust in the tree reads, whatever it builds.
const BUILD: [&str; 3] = [".cargo", "Cargo.toml", "rust-toolchain.toml"];
/// A script with one of these in it runs this tool, so it reads the tool's code.
const RUNS_THE_TOOL: [&str; 3] = ["-p temper-v2", "temper-v2 --", "target/debug/temper-v2"];
/// This tool's code, and its crate.
const TOOL: (&str, &str) = ("tools/temper-v2", "temper-v2");
/// Where a crate of the workspace may link the pinned runtime from.
const PINNED: &str = "vendor";

pub struct Kept {
    file: PathBuf,
    pub passed_at: Option<String>,
}

impl Kept {
    /// Keeps this commit's pass. Failing to write it only means the check runs again. Trees beside this one may read
    /// it as it is written, so it is written whole beside and then moved into place.
    pub fn record(&self, commit: &str) {
        let Some(dir) = self.file.parent() else { return };
        fs::create_dir_all(dir).ok();
        let beside = self.file.with_extension(format!("new-{}", std::process::id()));
        if fs::write(&beside, format!("{commit}\n")).is_ok() && fs::rename(&beside, &self.file).is_err() {
            fs::remove_file(&beside).ok();
        }
    }
}

/// The paths of a `reads` line, or none if the script has none.
pub fn reads_of(text: &str) -> Option<Vec<String>> {
    let line = text.lines().find(|line| {
        let words = line.trim_start_matches(['#', '/', ' ']);
        words.starts_with("reads = [")
    })?;
    let inside = line.split_once('[')?.1.rsplit_once(']')?.0;
    let names = inside.split(',').map(|word| word.trim().trim_matches('"').to_string());
    Some(names.filter(|name| !name.is_empty()).collect())
}

/// What a script's answer is kept under at this commit, and the commit it passed at with the same inputs, if one did.
pub fn lookup(tree: &Path, commit: &str, name: &str, script: &Path) -> Option<Kept> {
    if env::var_os("TEMPER_V2_FRESH").is_some() {
        return None;
    }
    let text = fs::read_to_string(script).ok()?;
    let reads = reads_of(&text)?;
    if !own_build(tree) {
        return None;
    }
    let key = key(tree, commit, name, &text, &reads)?;
    let file = store()?.join(name).join(key);
    let passed_at = fs::read_to_string(&file).ok().map(|text| text.trim().to_string());
    Some(Kept { file, passed_at })
}

/// Where this machine keeps its passes.
fn store() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("TEMPER_V2_KEPT") {
        return Some(PathBuf::from(dir));
    }
    Some(PathBuf::from(env::var_os("HOME")?).join(".temper-v2").join("kept"))
}

/// Whether the running `temper-v2` is this tree's own build, in its `target` or in `CARGO_TARGET_DIR`.
fn own_build(tree: &Path) -> bool {
    let Ok(exe) = env::current_exe().and_then(|exe| exe.canonicalize()) else {
        return false;
    };
    let target = env::var_os("CARGO_TARGET_DIR").map_or_else(|| tree.join("target"), PathBuf::from);
    target.canonicalize().is_ok_and(|target| exe.starts_with(target))
}

/// What a check's key holds at a commit: the paths in the tree, what it holds beside them, and what the guard added.
struct Held {
    paths: Vec<String>,
    text: String,
    added: Vec<String>,
}

/// The hash of everything the check reads at this commit. Anything it can't name makes it run.
fn key(tree: &Path, commit: &str, name: &str, script: &str, reads: &[String]) -> Option<String> {
    let Held { paths, mut text, added } = held(tree, commit, name, script, reads, false)?;
    if !added.is_empty() {
        println!(
            "  ({name}: its kept pass also reads {}, which its reads line does not name)",
            added.iter().take(4).cloned().collect::<Vec<_>>().join(", ")
        );
    }
    for path in &paths {
        let id = git(tree, &["rev-parse", "--verify", "--quiet", &format!("{commit}:{path}")]);
        text.push_str(&format!("{path} {}\n", id.unwrap_or_else(|_| "absent".to_string())));
    }
    hash(tree, text.as_bytes())
}

/// What a check with a reads line reads at a commit, as its key holds it.
pub enum Inputs {
    /// Its script has no reads line, so it runs on every commit.
    NoLine,
    /// Its line names something this can't hash, so it runs on every commit.
    Unnamed,
    /// The paths in the tree its key holds, each with all under it.
    Paths(Vec<String>),
}

pub fn inputs(tree: &Path, commit: &str, name: &str, script: &Path) -> Inputs {
    let Ok(text) = fs::read_to_string(script) else {
        return Inputs::Unnamed;
    };
    let Some(reads) = reads_of(&text) else {
        return Inputs::NoLine;
    };
    match held(tree, commit, name, &text, &reads, true) {
        Some(held) => Inputs::Paths(held.paths),
        None => Inputs::Unnamed,
    }
}

/// With `paths_only`, what lies outside the tree (a tool's version, a file outside it, the SPEC, the compiler) is
/// left out, so the paths come out on a machine that has none of those.
fn held(tree: &Path, commit: &str, name: &str, script: &str, reads: &[String], paths_only: bool) -> Option<Held> {
    let mut paths: Vec<String> = vec![format!("checks/{name}")];
    let mut text = format!("runner {} {:?}\n", crate::RUNNER, crate::INHERITED);
    let runs_tool = RUNS_THE_TOOL.iter().any(|word| script.contains(word));
    // A check builds Rust if it, or a file of its own under checks/ that it names, runs cargo or rustc.
    let own: Vec<&str> = reads
        .iter()
        .map(String::as_str)
        .filter(|read| read.starts_with("checks/"))
        .collect();
    let helper_builds = || {
        let mut args = vec!["grep", "-q", "-E", "cargo|rustc", commit, "--"];
        args.extend(&own);
        !own.is_empty() && git(tree, &args).is_ok()
    };
    let builds = runs_tool
        || script.contains("cargo")
        || script.contains("rustc")
        || reads.iter().any(|read| read.starts_with("crate:"))
        || helper_builds();
    let members = if builds {
        structure::members(tree).ok()?.0
    } else {
        Vec::new()
    };
    let root = tree.canonicalize().ok()?;
    if runs_tool {
        paths.push(TOOL.0.to_string());
        linked(tree, &members, &root, TOOL.1, &mut paths)?;
    }
    for read in reads {
        if let Some(krate) = read.strip_prefix("crate:") {
            linked(tree, &members, &root, krate, &mut paths)?;
        } else if let Some(spec) = read.strip_prefix("tracked:") {
            // Every tracked file a git pathspec matches, as `*.qnt` or `:(glob)**/RED.md` says, by its blob: what no
            // path can name, a kind of file anywhere in the tree. A pass is kept only for a tree that is its commit,
            // so the index git lists here is that commit's.
            let mut listed: Vec<String> = git(tree, &["ls-files", "-s", "--", spec])
                .ok()?
                .lines()
                .map(str::to_string)
                .collect();
            listed.sort();
            text.push_str(&format!(
                "tracked {spec} {}\n",
                hash(tree, listed.join("\n").as_bytes())?
            ));
            if paths_only {
                paths.extend(
                    listed
                        .iter()
                        .filter_map(|line| line.split_once('\t').map(|(_, path)| path.to_string())),
                );
            }
        } else if paths_only && (read.starts_with("version:") || read.starts_with("outside:") || read == "spec") {
            continue;
        } else if let Some(tool) = read.strip_prefix("version:") {
            // A tool outside the tree, by what it says of its own version.
            let said = Command::new(tool).arg("--version").current_dir(tree).output().ok()?;
            if !said.status.success() {
                return None;
            }
            text.push_str(&format!(
                "{tool} {}{}\n",
                String::from_utf8_lossy(&said.stdout),
                String::from_utf8_lossy(&said.stderr)
            ));
        } else if let Some(place) = read.strip_prefix("outside:") {
            // A file or a directory outside the tree, by an absolute path or `$VARIABLE`: each file's path, size and
            // modification time, as `find` lists them, which is what installing or replacing a tool there changes.
            let place = match place.strip_prefix('$') {
                Some(name) => PathBuf::from(env::var_os(name)?),
                None => PathBuf::from(place),
            };
            if !place.is_absolute() || !place.exists() {
                return None;
            }
            let listed = Command::new("find")
                .arg(&place)
                .args(["-printf", "%P %s %T@\\n"])
                .output()
                .ok()?;
            if !listed.status.success() {
                return None;
            }
            let mut lines: Vec<String> = String::from_utf8_lossy(&listed.stdout)
                .lines()
                .map(str::to_string)
                .collect();
            lines.sort();
            text.push_str(&format!(
                "{} {}\n",
                place.display(),
                hash(tree, lines.join("\n").as_bytes())?
            ));
        } else if read == "spec" {
            let spec = fs::read(env::var_os("TEMPER_V2_SPEC")?).ok()?;
            text.push_str(&format!("spec {}\n", hash(tree, &spec)?));
        } else if read
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return None;
        } else {
            paths.push(read.clone());
        }
    }
    if builds {
        paths.extend(BUILD.iter().map(|path| path.to_string()));
        if script.contains("clippy") {
            paths.push("clippy.toml".to_string());
        }
        // Cargo loads every member's manifest for a build of any one, so a slip in one outside the crate fails it.
        for member in &members {
            paths.push(format!("{}/Cargo.toml", dir_of(&root, member)?));
        }
        // All of it: with `--locked`, cargo holds the whole workspace's resolve to the lock for a build of any crate.
        paths.push("Cargo.lock".to_string());
        if !paths_only {
            let rustc = Command::new("rustc").arg("-vV").current_dir(tree).output().ok()?;
            if !rustc.status.success() {
                return None;
            }
            text.push_str(&String::from_utf8_lossy(&rustc.stdout));
        }
    }
    paths.sort();
    paths.dedup();
    // A line that misses what the script plainly uses would keep a pass that a change there could break, so the key
    // takes that in too, and says so, since the line is what a reader trusts.
    let added = uncovered(tree, commit, name, script, &paths, &members)?;
    for miss in &added {
        match miss.strip_prefix("crate:") {
            Some(krate) => linked(tree, &members, &root, krate, &mut paths)?,
            None => paths.push(miss.clone()),
        }
    }
    paths.sort();
    paths.dedup();
    Some(Held { paths, text, added })
}

/// What the script, or a file of its own under `checks/` that it names, plainly uses and its key does not cover yet: a
/// path in the tree it names outside a comment, and a workspace crate it builds with `-p`. The paths are what the key
/// holds: a path covers itself and all under it. A path named only in a message makes the key hold one file more.
fn uncovered(
    tree: &Path,
    commit: &str,
    name: &str,
    script: &str,
    paths: &[String],
    members: &[structure::Member],
) -> Option<Vec<String>> {
    let files = tracked(tree, commit)?;
    let covered = |path: &str| {
        paths.iter().any(|held| {
            path == held
                || path
                    .strip_prefix(held.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    let mut missed = Vec::new();
    let mut seen = vec![format!("checks/{name}")];
    let mut texts: Vec<(String, Option<String>)> = vec![(script.to_string(), None)];
    while let Some(text) = texts.pop() {
        let mut named = named_paths(&text.0, &files);
        if let Some(file) = &text.1 {
            named.extend(rust_brings_in(file, &text.0, &files));
        }
        for path in named {
            // A helper of its own, or a Rust file it compiles, is read for what it names and brings in in turn.
            if (path.starts_with("checks/") || path.ends_with(".rs")) && !seen.contains(&path) && files.contains(&path)
            {
                seen.push(path.clone());
                if let Ok(helper) = fs::read_to_string(tree.join(&path)) {
                    texts.push((helper, path.ends_with(".rs").then(|| path.clone())));
                }
            }
            if !covered(&path) && !missed.contains(&path) {
                missed.push(path);
            }
        }
        for krate in built_crates(&text.0) {
            let Some(member) = members.iter().find(|member| member.name == krate) else {
                continue;
            };
            let root = tree.canonicalize().ok()?;
            let dir = dir_of(&root, member)?;
            if !covered(&dir) && !missed.contains(&format!("crate:{krate}")) {
                missed.push(format!("crate:{krate}"));
            }
        }
    }
    Some(missed)
}

/// Every path git tracks at this commit, with each directory above one, read once a run.
fn tracked(tree: &Path, commit: &str) -> Option<std::sync::Arc<std::collections::BTreeSet<String>>> {
    type Listed = std::sync::Mutex<Option<(String, std::sync::Arc<std::collections::BTreeSet<String>>)>>;
    static LISTED: std::sync::OnceLock<Listed> = std::sync::OnceLock::new();
    let listed = LISTED.get_or_init(|| std::sync::Mutex::new(None));
    let mut listed = listed.lock().ok()?;
    if let Some((at, files)) = listed.as_ref()
        && at == commit
    {
        return Some(files.clone());
    }
    let mut files = std::collections::BTreeSet::new();
    for file in git(tree, &["ls-tree", "-r", "--name-only", commit]).ok()?.lines() {
        let mut path = String::new();
        for part in file.split('/') {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            files.insert(path.clone());
        }
    }
    let files = std::sync::Arc::new(files);
    *listed = Some((commit.to_string(), files.clone()));
    Some(files)
}

/// The paths in the tree a text names outside its comments: each run of path characters that starts a top directory
/// of the tree and goes on below it, cut back to the longest part of it git tracks.
fn named_paths(text: &str, files: &std::collections::BTreeSet<String>) -> Vec<String> {
    let path_char = |c: char| c.is_ascii_alphanumeric() || "_./-".contains(c);
    let mut found = Vec::new();
    for line in text.lines() {
        let words = line.trim_start();
        if words.starts_with('#') || words.starts_with("//") {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let mut at = 0;
        while at < chars.len() {
            let starts = path_char(chars[at]) && (at == 0 || !path_char(chars[at - 1]) || chars[at - 1] == '/');
            if !starts {
                at += 1;
                continue;
            }
            let end = (at..chars.len()).find(|&i| !path_char(chars[i])).unwrap_or(chars.len());
            let word: String = chars[at..end].iter().collect();
            at = end.max(at + 1);
            let word = word.trim_end_matches(['.', '/']);
            let Some((top, _)) = word.split_once('/') else {
                continue;
            };
            if !files.contains(top) || word.split('/').any(|part| part.is_empty() || part == "..") {
                continue;
            }
            // The longest part of it that git tracks, below the top directory.
            let mut path = word.to_string();
            while !files.contains(&path) {
                match path.rsplit_once('/') {
                    Some((above, _)) => path = above.to_string(),
                    None => break,
                }
            }
            if path.contains('/') && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

/// What a Rust file brings in from beside it when it is compiled: `#[path]` modules, a module's file by its name, and
/// `include!`, `include_str!` and `include_bytes!`, each a tracked path from the tree's root.
fn rust_brings_in(file: &str, text: &str, files: &std::collections::BTreeSet<String>) -> Vec<String> {
    let dir = file.rsplit_once('/').map_or("", |(dir, _)| dir);
    let stem = file
        .rsplit_once('/')
        .map_or(file, |(_, name)| name)
        .trim_end_matches(".rs");
    let join = |relative: &str| -> Option<String> {
        let mut parts: Vec<&str> = if dir.is_empty() {
            Vec::new()
        } else {
            dir.split('/').collect()
        };
        for part in relative.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                part => parts.push(part),
            }
        }
        let path = parts.join("/");
        files.contains(&path).then_some(path)
    };
    let quoted = |line: &str, after: &str| -> Option<String> {
        let rest = line.split_once(after)?.1;
        let rest = rest.split_once('"')?.1;
        Some(rest.split_once('"')?.0.to_string())
    };
    let mut found = Vec::new();
    let mut path_attr: Option<String> = None;
    for line in text.lines() {
        let words = line.trim();
        if words.starts_with("//") {
            continue;
        }
        if words.starts_with("#[path") {
            path_attr = quoted(words, "#[path");
            continue;
        }
        for macro_name in ["include!(", "include_str!(", "include_bytes!("] {
            if let Some(found_path) = quoted(words, macro_name).and_then(|relative| join(&relative)) {
                found.push(found_path);
            }
        }
        let declared = words.strip_prefix("pub ").unwrap_or(words);
        let declared = declared.strip_prefix("pub(crate) ").unwrap_or(declared);
        if let Some(name) = declared.strip_prefix("mod ").and_then(|rest| rest.strip_suffix(';')) {
            let candidates = match path_attr.take() {
                Some(relative) => vec![relative],
                None => vec![
                    format!("{name}.rs"),
                    format!("{name}/mod.rs"),
                    format!("{stem}/{name}.rs"),
                ],
            };
            found.extend(candidates.iter().filter_map(|relative| join(relative)));
        } else if !words.starts_with("#[") {
            path_attr = None;
        }
    }
    found
}

/// The crates a text builds by name, each after `-p` or `--package`.
fn built_crates(text: &str) -> Vec<String> {
    let words: Vec<String> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#') && !line.trim_start().starts_with("//"))
        .flat_map(|line| line.split(|c: char| c.is_whitespace() || "\"',[]()".contains(c)))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect();
    let mut found = Vec::new();
    for pair in words.windows(2) {
        if (pair[0] == "-p" || pair[0] == "--package") && !pair[1].starts_with(['$', '-']) && !found.contains(&pair[1])
        {
            found.push(pair[1].clone());
        }
    }
    found
}

/// A member's directory, from the tree's root.
fn dir_of(root: &Path, member: &structure::Member) -> Option<String> {
    Some(member.dir.strip_prefix(root).ok()?.to_string_lossy().to_string())
}

/// A workspace crate a check reads: its directory and those of every crate of the workspace it links, and the pinned
/// runtime it may link from.
fn linked(tree: &Path, members: &[structure::Member], root: &Path, krate: &str, paths: &mut Vec<String>) -> Option<()> {
    if !members.iter().any(|member| member.name == krate) {
        return None;
    }
    let names = structure::linked_by(tree, krate).ok()?;
    for member in members.iter().filter(|member| names.contains(&member.name)) {
        paths.push(dir_of(root, member)?);
    }
    paths.push(PINNED.to_string());
    Some(())
}

/// Git's hash of these bytes.
fn hash(tree: &Path, bytes: &[u8]) -> Option<String> {
    let mut child = Command::new("git")
        .args(["hash-object", "--stdin"])
        .current_dir(tree)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(bytes).ok()?;
    let out = child.wait_with_output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
