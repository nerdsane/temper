//! A check's answer kept for its inputs, Sesh's decision 116: "Per commit we check very light only what the commit
//! touches". A script names what it reads in a line `reads = ["path", "crate:<name>", "spec"]`, in a comment or not: a
//! path in the tree, a crate of the workspace with every crate of it that one links, the pinned runtime and every
//! member's manifest, or the SPEC this tool is told of. Its own file, the lock file, the root manifest, the toolchain
//! file and this tool's own code are always among them, and so is the compiler, as `rustc -vV` names it. A pass on a
//! commit is kept under the hash of all of these as that commit has them, and a later commit whose inputs hash the same
//! takes that pass without running the check. A failure is never kept, so a check that failed runs again on every
//! commit. A script with no `reads` line runs on every commit, and so does every check under `TEMPER_V2_FRESH`.
//! `version:<tool>` names a tool outside the tree by what `<tool> --version` says, and `outside:<absolute path>` or
//! `outside:$VARIABLE` a file or directory outside it by each file's path, size and modification time.
//!
//! The passes are kept for the machine, not for one tree, in `~/.temper-v2/kept/<check>/<key>` or in `TEMPER_V2_KEPT`,
//! so every tree on it with the same inputs takes the pass one of them earned. The key holds the hash of the running
//! `temper-v2` too, so a tool built elsewhere and run on this tree keeps nothing for this tree's tool. A gate machine
//! runs only the gate's trees, so what agents' trees keep on theirs never reaches it.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::{git, structure};

/// What every check reads, whatever it says.
const ALWAYS: [&str; 6] = [
    ".cargo",
    "Cargo.lock",
    "Cargo.toml",
    "clippy.toml",
    "rust-toolchain.toml",
    "tools/temper-v2",
];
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
    let key = key(tree, commit, name, &reads)?;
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

/// The hash of the running `temper-v2`, worked out once a run.
fn tool_hash(tree: &Path) -> Option<String> {
    static HASH: OnceLock<Option<String>> = OnceLock::new();
    HASH.get_or_init(|| {
        let exe = env::current_exe().ok()?;
        git(tree, &["hash-object", "--no-filters", &exe.to_string_lossy()]).ok()
    })
    .clone()
}

/// The hash of everything the check reads at this commit. Anything it can't name makes it run.
fn key(tree: &Path, commit: &str, name: &str, reads: &[String]) -> Option<String> {
    let mut paths: Vec<String> = ALWAYS.iter().map(|path| path.to_string()).collect();
    paths.push(format!("checks/{name}"));
    let mut text = String::new();
    for read in reads {
        if let Some(krate) = read.strip_prefix("crate:") {
            let (members, _) = structure::members(tree).ok()?;
            let linked = structure::linked_by(tree, krate).ok()?;
            if !members.iter().any(|member| member.name == krate) {
                return None;
            }
            for member in members.iter().filter(|member| linked.contains(&member.name)) {
                let dir = member.dir.strip_prefix(tree.canonicalize().ok()?).ok()?;
                paths.push(dir.to_string_lossy().to_string());
            }
            // Cargo loads every member's manifest for a build of any one, so a slip in one outside the crate fails it.
            for member in &members {
                let dir = member.dir.strip_prefix(tree.canonicalize().ok()?).ok()?;
                paths.push(dir.join("Cargo.toml").to_string_lossy().to_string());
            }
            paths.push(PINNED.to_string());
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
    paths.sort();
    paths.dedup();
    for path in &paths {
        let id = git(tree, &["rev-parse", "--verify", "--quiet", &format!("{commit}:{path}")]);
        text.push_str(&format!("{path} {}\n", id.unwrap_or_else(|_| "absent".to_string())));
    }
    text.push_str(&format!("temper-v2 {}\n", tool_hash(tree)?));
    let rustc = Command::new("rustc").arg("-vV").current_dir(tree).output().ok()?;
    if !rustc.status.success() {
        return None;
    }
    text.push_str(&String::from_utf8_lossy(&rustc.stdout));
    hash(tree, text.as_bytes())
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
