//! `temper-v2 push`: from any checkout, a fast check on what the commits touch, main merged in, and
//! main moved, here and on GitHub, trying again if main moved first. What the fast check leaves out runs
//! on main's tip in `gate --watch`.
//!
//! A commit on main's first-parent line is one push, so the gate can name the push that broke it, and a
//! red commit stays an ancestor of its green.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::gate::Red;
use crate::ledger::{Decl, Tree, decls, only_adds_lines};
use crate::{
    PROTECTED_IF_CHANGED, Result, cargo, check_scripts, git, git_opt, git_paths, is_ancestor, is_protected, now,
    plant, repo_root, run_boxed, run_in_box, state_dir, structure, systemd_scopes_work, tree_is_commit,
};

/// How often main may move under one push before it says so and stops.
const TRIES: usize = 5;
/// Each seed is run twice, on so many seeds, for what the commits touch. The gate runs them all.
const FEW_SEEDS: &str = "3";
/// Checks a push does not run as they stand: it builds and lints what it touches itself, and the
/// rest take too long for a push and run on main.
const NOT_IN_A_PUSH: [&str; 7] = [
    "10-build",
    "20-lint",
    "47-determinism",
    "60-dst",
    "70-plants",
    "71-trace-check-canaries",
    "72-trace-check-against-the-model",
];
const SCENARIOS: &str = "temper-scenarios";
/// Lines added to these only list something new.
const LISTS: [&str; 2] = ["/mod.rs", "crates/temper-scenarios/src/main.rs"];

pub struct Pushed {
    pub commit: String,
    pub time: u64,
    pub secs: u64,
    pub approved: String,
}

/// The pushes on record here, oldest first.
pub fn recent(state: &Path) -> Vec<Pushed> {
    let text = fs::read_to_string(state.join("pushes")).unwrap_or_default();
    let parse = |line: &str| {
        let mut words = line.splitn(4, ' ');
        Some(Pushed {
            commit: words.next()?.to_string(),
            time: words.next()?.parse().ok()?,
            secs: words.next()?.parse().ok()?,
            approved: words.next().unwrap_or_default().to_string(),
        })
    };
    text.lines().filter_map(parse).collect()
}

fn remember(state: &Path, pushed: &Pushed) -> Result<()> {
    use std::io::Write;
    let line = format!(
        "{} {} {} {}\n",
        pushed.commit,
        pushed.time,
        pushed.secs,
        pushed.approved.replace(['\n', '\r'], " ")
    );
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.join("pushes"))
        .map_err(|e| e.to_string())?;
    file.write_all(line.as_bytes()).map_err(|e| e.to_string())
}

/// What in this change could loosen what judges, and so needs Sesh's words. Adding a check, a scenario,
/// a plant or a model needs none, and neither does a line that lists one, or one added to a `RED.md`.
fn protected_changes(dir: &Path, from: &str, to: &str) -> Result<Vec<String>> {
    let mut hits = Vec::new();
    let range = format!("{from}..{to}");
    for change in git_paths(dir, &["diff", "--name-status", "--no-renames", &range])?.chunks(2) {
        let [status, path] = change else { continue };
        let guarded = PROTECTED_IF_CHANGED.iter().any(|p| path.starts_with(p));
        let lists = path.ends_with("/RED.md") || LISTS.iter().any(|list| path.ends_with(list));
        let free = status == "A" || (status == "M" && lists && only_adds_lines(dir, path, from, to));
        if is_protected(path) || (guarded && !free) {
            hits.push(format!("{status} {path:?}"));
        }
    }
    let lock_at = |commit: &str| git_opt(dir, &["show", &format!("{commit}:Cargo.lock")]).unwrap_or_default();
    if external_set(&lock_at(from)) != external_set(&lock_at(to)) {
        hits.push("Cargo.lock: the external dependency set changed".to_string());
    }
    Ok(hits)
}

/// Each package from outside the tree in a `Cargo.lock`, with its version and source, so a swap of
/// one crate for another and a version bump both show.
fn external_set(lock: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for package in lock.split("[[package]]") {
        let field = |key: &str| package.lines().find_map(|l| l.strip_prefix(key));
        if let (Some(name), Some(version), Some(source)) = (field("name = "), field("version = "), field("source = ")) {
            set.insert(format!("{name} {version} {source}"));
        }
    }
    set
}

/// Fetches main from GitHub, and returns where it stands there.
fn fetch_main(root: &Path) -> Result<String> {
    git(root, &["fetch", "--quiet", "origin", "+refs/heads/main:refs/remotes/origin/main"])?;
    git(root, &["rev-parse", "refs/remotes/origin/main"])
}

/// Main as a first-parent line of pushes: a single commit on main goes as it is, and anything else
/// as a commit on main with the same tree, whose other parent is what was checked.
fn push_commit(root: &Path, main: &str, head: &str) -> Result<String> {
    let first_parent = git_opt(root, &["rev-parse", "--verify", "--quiet", &format!("{head}^")]);
    if first_parent.as_deref() == Some(main) {
        return Ok(head.to_string());
    }
    let subject = git(root, &["log", "-1", "--format=%s", head])?;
    let message = format!("{subject}\n\nCo-Authored-By: Claude Code <noreply@anthropic.com>");
    let tree = format!("{head}^{{tree}}");
    git(root, &["commit-tree", &tree, "-p", main, "-p", head, "-m", &message])
}

/// Move main here too. A checkout that has it out follows, unless someone is working in it.
fn follow_here(root: &Path, top: &str) {
    let listing = git(root, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let mut path = None;
    for line in listing.lines() {
        if let Some(at) = line.strip_prefix("worktree ") {
            path = Some(at.to_string());
        } else if line == "branch refs/heads/main"
            && let Some(at) = &path
        {
            if git(Path::new(at), &["merge", "--quiet", "--ff-only", top]).is_err() {
                println!("note: {at} has main out and could not follow it to {}", &top[..12]);
            }
            return;
        }
    }
    git(root, &["update-ref", "refs/heads/main", top]).ok();
}

fn run_cargo(root: &Path, what: &str, args: &[&str]) -> Result<bool> {
    let start = Instant::now();
    let out = cargo()
        .args(args)
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("cargo {what}: {e}"))?;
    println!("  {what} ({:.1}s)", start.elapsed().as_secs_f64());
    if !out.status.success() {
        println!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
    Ok(out.status.success())
}

/// The crates under these paths, by what cargo says of the workspace. A change to anything that all
/// crates build from reaches them all.
fn touched_crates(root: &Path, changed: &[String]) -> Result<(BTreeSet<String>, bool)> {
    let (members, _) = structure::members(root)?;
    let everything = changed
        .iter()
        .any(|path| path == "Cargo.toml" || path == "Cargo.lock" || path.starts_with("vendor/") || crate::is_build_setting(path));
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut crates = BTreeSet::new();
    for member in &members {
        let inside = |path: &String| root.join(path).starts_with(&member.dir);
        if everything || changed.iter().any(inside) {
            crates.insert(member.name.clone());
        }
    }
    Ok((crates, everything))
}

/// Which scenarios these changes touch. A scenario's own file touches it. A file of theirs that speaks
/// for none is shared with those beside it. Code the scenarios binary links touches them all.
fn touched_scenarios(root: &Path, changed: &[String], crates: &BTreeSet<String>) -> Result<Vec<String>> {
    let tree = Tree::Work;
    let all: Vec<Decl> = decls(root, &tree);
    let scenarios = all.iter().filter(|decl| decl.file.starts_with("scenarios/"));
    let scenarios: Vec<&Decl> = scenarios.collect();
    let linked = structure::linked_by(root, SCENARIOS)?;
    let names = |pick: &dyn Fn(&Decl) -> bool| -> Vec<String> {
        let picked = scenarios.iter().filter(|decl| pick(decl));
        let set: BTreeSet<String> = picked.map(|decl| decl.check.clone()).collect();
        set.into_iter().collect()
    };
    if crates.iter().any(|name| linked.contains(name)) {
        return Ok(names(&|_| true));
    }
    let beside = |path: &str| Path::new(path).parent().map(Path::to_path_buf);
    let rust = changed.iter().filter(|path| path.starts_with("scenarios/") && path.ends_with(".rs"));
    let mut own = BTreeSet::new();
    let mut shared = BTreeSet::new();
    for path in rust {
        if root.join(path).exists() && scenarios.iter().any(|decl| decl.file == *path) {
            own.insert(path.clone());
        } else {
            shared.extend(beside(path));
        }
    }
    let is_touched = |decl: &Decl| own.contains(&decl.file) || beside(&decl.file).is_some_and(|dir| shared.contains(&dir));
    Ok(names(&is_touched))
}

/// A plant is touched when its own patch changed, or when its check is a scenario whose own file did.
fn touched_plants(root: &Path, changed: &[String]) -> Vec<String> {
    let tree = Tree::Work;
    let own: BTreeSet<String> = decls(root, &tree)
        .into_iter()
        .filter(|decl| changed.contains(&decl.file))
        .map(|decl| decl.check)
        .collect();
    let plants = plant::load(root, &tree);
    let touched = plants.iter().filter(|p| changed.contains(&p.file) || own.contains(&p.check));
    touched.map(|p| format!("{}/{}", p.id, p.name)).collect()
}

/// The patches of plants and canaries are bugs in code that moves, and one that stops applying fails
/// the gate. Which would be a nasty surprise an hour from now, when asking git takes no time.
fn patches_that_no_longer_apply(root: &Path) -> Result<Vec<String>> {
    let mut stale = Vec::new();
    for dir in ["plants", "guard-canaries"] {
        for patch in git_paths(root, &["ls-files", "--", dir])? {
            if patch.ends_with(".patch") && git(root, &["apply", "--check", "--whitespace=nowarn", &patch]).is_err() {
                stale.push(patch);
            }
        }
    }
    Ok(stale)
}

/// The fast check, on this checkout as it stands.
fn fast_check(root: &Path, changed: &[String], red: Option<&Red>) -> Result<bool> {
    let (crates, everything) = touched_crates(root, changed)?;
    let mut ok = run_cargo(root, "fmt", &["fmt", "--all", "--check"])?;
    if !crates.is_empty() {
        let mut clippy = vec!["clippy", "--all-targets", "--locked"];
        if everything {
            clippy.push("--workspace");
        } else {
            clippy.extend(crates.iter().flat_map(|name| ["-p", name.as_str()]));
        }
        clippy.extend(["--", "-D", "warnings"]);
        ok &= run_cargo(root, "clippy", &clippy)?;
    }
    ok &= run_cargo(root, "build", &["build", "--workspace", "--all-targets", "--locked"])?;
    if !ok {
        return Ok(false);
    }

    let boxed = systemd_scopes_work();
    for script in check_scripts(root)? {
        let name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
        if NOT_IN_A_PUSH.contains(&name.as_str()) {
            continue;
        }
        let start = Instant::now();
        let out = run_boxed(root, &script, boxed).map_err(|e| format!("{name}: {e}"))?;
        println!("  {name} ({:.1}s)", start.elapsed().as_secs_f64());
        if !out.status.success() {
            println!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            ok = false;
        }
    }
    let start = Instant::now();
    ok &= crate::determinism::lint_touched(root, &crates)?;
    println!("  determinism ({:.1}s)", start.elapsed().as_secs_f64());
    let stale = patches_that_no_longer_apply(root)?;
    for patch in &stale {
        println!("  {patch} no longer applies. Move it to the code, as the same bug");
        ok = false;
    }
    if !ok {
        return Ok(false);
    }

    let start = Instant::now();
    let scenarios = touched_scenarios(root, changed, &crates)?;
    if !scenarios.is_empty() {
        let args: Vec<String> = [&scenarios.join(","), "--seeds", FEW_SEEDS, "--twice"].map(str::to_string).to_vec();
        let passed = crate::dst::dst_cmd(&args);
        println!("  {} scenarios ({:.1}s)", scenarios.len(), start.elapsed().as_secs_f64());
        if !passed? {
            println!("a scenario is red. Red stays on your side: commit it, then the code, and push both together");
            return Ok(false);
        }
    }
    for key in touched_plants(root, changed) {
        ok &= plant::plant_cmd(std::slice::from_ref(&key))?;
    }
    if let Some(red) = red {
        ok &= red.failed.passes(root)?;
    }
    Ok(ok)
}

pub fn push_cmd(args: &[String]) -> Result<bool> {
    let mut approved = String::new();
    let mut flags = args.iter();
    while let Some(arg) = flags.next() {
        match arg.as_str() {
            "--approved" => approved = flags.next().cloned().ok_or("--approved needs Sesh's words")?,
            other => return Err(format!("push: unknown flag {other}")),
        }
    }
    run_in_box()?;
    let start = Instant::now();
    let root = repo_root()?;
    let state = state_dir(&root)?;
    if !tree_is_commit(&root)? {
        return Err("this checkout has changes that are not committed".to_string());
    }
    let mut checked = false;
    for _ in 0..TRIES {
        let main = fetch_main(&root)?;
        if git(&root, &["merge", "--quiet", "--no-edit", &main]).is_err() {
            git(&root, &["merge", "--abort"]).ok();
            println!("main does not merge in here: merge it yourself, and push again");
            return Ok(false);
        }
        let head = git(&root, &["rev-parse", "HEAD"])?;
        if is_ancestor(&root, &head, &main) {
            println!("nothing to push: this checkout has nothing main does not");
            return Ok(true);
        }
        if !checked {
            let range = format!("{main}..{head}");
            let changed = git_paths(&root, &["diff", "--name-only", "--no-renames", &range])?;
            let protected = protected_changes(&root, &main, &head)?;
            if !protected.is_empty() {
                println!("protected changes:\n  {}", protected.join("\n  "));
                if approved.trim().is_empty() {
                    println!("these need Sesh's words: push again with --approved \"<Sesh's words, and where>\"");
                    return Ok(false);
                }
                println!("approved: {approved}");
            }
            let red = Red::read(&state);
            if let Some(red) = &red
                && !red.is_touched_by(&changed)
            {
                println!("the line is stopped, and this push touches nothing of what stopped it:\n  {}", red.line());
                println!("  a fix touches a file the breaking push changed or what failed, and makes it pass");
                return Ok(false);
            }
            println!("push {} on {}", &head[..12], &main[..12]);
            if !fast_check(&root, &changed, red.as_ref())? {
                println!("not pushed");
                return Ok(false);
            }
            checked = true;
        } else if !run_cargo(&root, "build", &["build", "--workspace", "--all-targets", "--locked"])? {
            println!("main moved, and with it merged in this no longer builds: not pushed");
            return Ok(false);
        }
        if !tree_is_commit(&root)? || git(&root, &["rev-parse", "HEAD"])? != head {
            return Err("the checkout changed while it was checked".to_string());
        }
        let top = push_commit(&root, &main, &head)?;
        match git(&root, &["push", "--quiet", "origin", &format!("{top}:refs/heads/main")]) {
            Ok(_) => {
                git(&root, &["merge", "--quiet", "--ff-only", &top])?;
                follow_here(&root, &top);
                let secs = start.elapsed().as_secs();
                remember(
                    &state,
                    &Pushed {
                        commit: top.clone(),
                        time: now(),
                        secs,
                        approved,
                    },
                )?;
                println!("pushed {} to main in {secs}s", &top[..12]);
                return Ok(true);
            }
            Err(error) if error.contains("rejected") || error.contains("fetch first") => {
                println!("main moved: merging it in and trying again");
            }
            Err(error) => return Err(error),
        }
    }
    println!("main moved {TRIES} times under this push: not pushed");
    Ok(false)
}
