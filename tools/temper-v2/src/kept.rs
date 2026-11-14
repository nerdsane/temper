use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{git, git_paths, structure};

const BUILD: [&str; 3] = [".cargo", "Cargo.toml", "rust-toolchain.toml"];
const RUNS_THE_TOOL: [&str; 3] = ["-p temper-v2", "temper-v2 --", "target/debug/temper-v2"];
const TOOL: (&str, &str) = ("tools/temper-v2", "temper-v2");
const PINNED: &str = "vendor";

pub struct Kept {
    file: PathBuf,
    pub passed_at: Option<String>,
}

impl Kept {
    pub fn record(&self, commit: &str) {
        let Some(dir) = self.file.parent() else { return };
        fs::create_dir_all(dir).ok();
        let beside = self.file.with_extension(format!("new-{}", std::process::id()));
        if fs::write(&beside, format!("{commit}\n")).is_ok() && fs::rename(&beside, &self.file).is_err() {
            fs::remove_file(&beside).ok();
        }
    }
}

pub fn reads_of(text: &str) -> Option<Vec<String>> {
    let line = text.lines().find(|line| {
        let words = line.trim_start_matches(['#', '/', ' ']);
        words.starts_with("reads = [")
    })?;
    let inside = line.split_once('[')?.1.rsplit_once(']')?.0;
    let names = inside.split(',').map(|word| word.trim().trim_matches('"').to_string());
    Some(names.filter(|name| !name.is_empty()).collect())
}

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

fn store() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("TEMPER_V2_KEPT") {
        return Some(PathBuf::from(dir));
    }
    Some(PathBuf::from(env::var_os("HOME")?).join(".temper-v2").join("kept"))
}

fn own_build(tree: &Path) -> bool {
    let Ok(exe) = env::current_exe().and_then(|exe| exe.canonicalize()) else {
        return false;
    };
    let target = env::var_os("CARGO_TARGET_DIR").map_or_else(|| tree.join("target"), PathBuf::from);
    target.canonicalize().is_ok_and(|target| exe.starts_with(target))
}

struct Held {
    paths: Vec<String>,
    text: String,
    added: Vec<String>,
}

fn key(tree: &Path, commit: &str, name: &str, script: &str, reads: &[String]) -> Option<String> {
    let Held { paths, mut text, added } = held(tree, commit, name, script, reads, false, false)?;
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

pub enum Inputs {
    NoLine,
    Unnamed,
    Paths(Vec<String>),
}

/// `temper-v2 inputs <check>...`: each check's name, a tab, and its inputs as `inputs` gives them from this tree's
/// files at HEAD, space-separated, or `no reads line` or `unnamed` (checks/86-reads-name-what-builds reads them).
pub fn inputs_cmd(names: &[String]) -> crate::Result<bool> {
    let tree = crate::repo_root()?;
    for name in names {
        let said = match inputs(&tree, "HEAD", name, &tree.join("checks").join(name)) {
            Inputs::Paths(paths) => paths.join(" "),
            Inputs::NoLine => "no reads line".to_string(),
            Inputs::Unnamed => "unnamed".to_string(),
        };
        println!("{name}\t{said}");
    }
    Ok(true)
}

pub fn inputs(tree: &Path, commit: &str, name: &str, script: &Path) -> Inputs {
    let Ok(text) = fs::read_to_string(script) else {
        return Inputs::Unnamed;
    };
    inputs_of(tree, commit, name, &text, false)
}

/// What `checks/<name>` reads as `commit` holds it: its script and its helpers from `commit`, not from `tree`'s files,
/// and a crate graph only while `tree`'s manifests are `commit`'s, since `cargo metadata` reads the files.
pub fn inputs_at(tree: &Path, commit: &str, name: &str) -> Inputs {
    let Ok(text) = git(tree, &["show", &format!("{commit}:checks/{name}")]) else {
        return Inputs::Unnamed;
    };
    inputs_of(tree, commit, name, &text, true)
}

fn inputs_of(tree: &Path, commit: &str, name: &str, text: &str, from_commit: bool) -> Inputs {
    let Some(reads) = reads_of(text) else {
        return Inputs::NoLine;
    };
    match held(tree, commit, name, text, &reads, true, from_commit) {
        Some(held) => Inputs::Paths(held.paths),
        None => Inputs::Unnamed,
    }
}

fn manifests_are(tree: &Path, commit: &str) -> bool {
    let specs = [
        ":(glob)**/Cargo.toml",
        ":(glob)**/Cargo.lock",
        ":(glob)**/.cargo/**",
        ":(glob)**/rust-toolchain*",
    ];
    let none = |args: [&str; 4]| {
        let args: Vec<&str> = args.into_iter().chain(specs).collect();
        git(tree, &args).is_ok_and(|said| said.is_empty())
    };
    none(["diff", "--name-only", commit, "--"]) && none(["ls-files", "--others", "--exclude-standard", "--"])
}

fn held(
    tree: &Path,
    commit: &str,
    name: &str,
    script: &str,
    reads: &[String],
    paths_only: bool,
    from_commit: bool,
) -> Option<Held> {
    let mut paths: Vec<String> = vec![format!("checks/{name}")];
    let mut text = format!("runner {} {:?}\n", crate::RUNNER, crate::INHERITED);
    let runs_tool = RUNS_THE_TOOL.iter().any(|word| script.contains(word));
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
        if from_commit && !manifests_are(tree, commit) {
            return None;
        }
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
            let mut listed: Vec<String> = if from_commit {
                let empty = git(tree, &["hash-object", "-t", "tree", "/dev/null"]).ok()?;
                let args = ["diff", "--name-only", empty.as_str(), commit, "--", spec];
                let named = git_paths(tree, &args).ok()?;
                named.iter().map(|path| format!("{commit}\t{path}")).collect()
            } else {
                git(tree, &["ls-files", "-s", "--", spec])
                    .ok()?
                    .lines()
                    .map(str::to_string)
                    .collect()
            };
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
        for member in &members {
            paths.push(format!("{}/Cargo.toml", dir_of(&root, member)?));
        }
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
    let added = uncovered(tree, commit, name, script, &paths, &members, from_commit)?;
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

fn uncovered(
    tree: &Path,
    commit: &str,
    name: &str,
    script: &str,
    paths: &[String],
    members: &[structure::Member],
    from_commit: bool,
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
            if (path.starts_with("checks/") || path.ends_with(".rs")) && !seen.contains(&path) && files.contains(&path)
            {
                seen.push(path.clone());
                let helper = if from_commit {
                    git(tree, &["show", &format!("{commit}:{path}")])
                } else {
                    fs::read_to_string(tree.join(&path)).map_err(|e| e.to_string())
                };
                if let Ok(helper) = helper {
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

fn dir_of(root: &Path, member: &structure::Member) -> Option<String> {
    Some(member.dir.strip_prefix(root).ok()?.to_string_lossy().to_string())
}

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
