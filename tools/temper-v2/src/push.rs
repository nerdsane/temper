//! `temper-v2 push`: from any checkout, a fast check on what the commits touch, main merged in, and main
//! moved, here and on GitHub, trying again if main moved first. What the fast check leaves out runs on
//! main's tip, in `gate --watch`.
//!
//! A commit on main's first-parent line is one push, so the gate can name the push that broke it, and
//! a red commit stays an ancestor of its green. Sesh's words stay in that commit's message.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::Instant;

use crate::gate::{Red, passes};
use crate::ledger::{Tree, adds_only_declarations, decls, only_adds_lines};
use crate::{
    IN_BOX, PROTECTED_IF_CHANGED, Result, cargo, check_scripts, determinism, dst, git, git_opt, git_paths, is_ancestor,
    is_build_setting, is_protected, plant, repo_root, run_boxed, run_in_box, state_dir, structure, systemd_scopes_work,
    tree_is_commit,
};

/// How often main may move under one push before it says so and stops.
const TRIES: usize = 5;
/// Each seed is run twice, on so many seeds, for what the commits touch. The gate runs them all.
const FEW_SEEDS: &str = "3";
/// Checks a push does not run as they stand: it builds and lints what it touches itself, and the rest
/// take too long for a push.
const AT_THE_GATE: [&str; 7] = [
    "10-build",
    "20-lint",
    "47-determinism",
    "60-dst",
    "70-plants",
    "71-trace-check-canaries",
    "72-trace-check-against-the-model",
];
/// Lines added to these only list something new. The scenarios binary's `main.rs` is not one: it prints the suite's
/// invariants (`--invariants`) and how a seed failed, so a line added to it is a change like any other.
const LISTS: [&str; 2] = ["/RED.md", "/mod.rs"];
/// Lists whose lines also decide what runs or how it is judged, so a line added to one is a change like any other (the
/// lead, about 5:10 pm): the suite's storm and the apps it loads, the simulator's assertions and conformance kit, its
/// foundation scenarios, and the explorer's fixtures. The rules of red hold them too (`adds_only_declarations`).
pub const LISTS_THAT_JUDGE: [&str; 6] = [
    "scenarios/suite/mod.rs",
    "scenarios/suite/apps/mod.rs",
    "crates/temper-sim/src/assertions/mod.rs",
    "crates/temper-sim/src/conformance/mod.rs",
    "scenarios/sim/foundation/mod.rs",
    "checks/explorer/src/fixtures/mod.rs",
];

/// Whether lines added to this file only list something new, and so need no words.
fn lists_freely(path: &str) -> bool {
    LISTS.iter().any(|list| path.ends_with(list)) && !LISTS_THAT_JUDGE.contains(&path)
}

/// A list that gained only what lists something new: lines added to a `RED.md`, or whole module declarations
/// and their scenarios' entries in a `mod.rs` (`adds_only_declarations`, which the rules of red hold too).
fn gains_only_a_list(dir: &Path, path: &str, from: &str, to: &str) -> bool {
    lists_freely(path)
        && if path.ends_with("/RED.md") {
            only_adds_lines(dir, path, from, to)
        } else {
            adds_only_declarations(dir, path, from, to)
        }
}

/// The rule above on paths a change could touch: which files may gain lines with no words.
pub fn list_cases() -> (usize, Vec<String>) {
    let cases = [
        ("scenarios/kernel/timers/mod.rs", true),
        ("scenarios/kernel/timers/RED.md", true),
        ("scenarios/suite/mod.rs", false),
        ("crates/temper-scenarios/src/main.rs", false),
        ("scenarios/suite/invariant.rs", false),
        ("crates/temper-sim/src/conformance/mod.rs", false),
        ("crates/temper-sim/src/assertions/mod.rs", false),
        ("scenarios/suite/apps/mod.rs", false),
        ("scenarios/sim/foundation/mod.rs", false),
        ("checks/explorer/src/fixtures/mod.rs", false),
        ("scenarios/kernel/timersmod.rs", false),
    ];
    let mut broken = vec![];
    for (path, free) in cases {
        if lists_freely(path) != free {
            let verdict = if free {
                "may gain lines with no words"
            } else {
                "needs words for any line it gains"
            };
            broken.push(format!("push's lists: {path} {verdict}, and the rule says otherwise"));
        }
    }
    (cases.len(), broken)
}

/// What in this change could loosen what judges, and so needs Sesh's words. Adding a check, a scenario,
/// a plant or a model needs none, and neither does a line that lists one.
fn protected_changes(dir: &Path, from: &str, to: &str) -> Result<Vec<String>> {
    let mut hits = Vec::new();
    let range = format!("{from}..{to}");
    for change in git_paths(dir, &["diff", "--name-status", "--no-renames", &range])?.chunks(2) {
        let [status, path] = change else { continue };
        let guarded = PROTECTED_IF_CHANGED.iter().any(|p| path.starts_with(p));
        let free = status == "A" || (status == "M" && gains_only_a_list(dir, path, from, to));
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

/// Each package from outside the tree in a `Cargo.lock`, with its version and source, so a swap of one
/// crate for another and a version bump both show.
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

/// Move main here too. A checkout that has it out follows, unless someone is working in it.
fn follow_here(root: &Path, top: &str) {
    let listing = git(root, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let holders = listing
        .split("\n\n")
        .filter(|tree| tree.contains("branch refs/heads/main"));
    let holder = holders
        .into_iter()
        .find_map(|tree| tree.lines().next()?.strip_prefix("worktree "));
    let Some(holder) = holder else {
        git(root, &["update-ref", "refs/heads/main", top]).ok();
        return;
    };
    if git(Path::new(holder), &["merge", "--quiet", "--ff-only", top]).is_err() {
        println!("note: {holder} has main out and could not follow it to {}", &top[..12]);
    }
}

fn run_cargo(root: &Path, args: &[&str]) -> Result<bool> {
    let start = Instant::now();
    let mut command = cargo();
    let out = command.args(args).current_dir(root).stdin(Stdio::null()).output();
    let out = out.map_err(|e| format!("cargo: {e}"))?;
    println!("  {} ({:.1}s)", args[0], start.elapsed().as_secs_f64());
    if !out.status.success() {
        println!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(out.status.success())
}

/// The workspace's crates under these paths. A change to what all crates build from reaches them all.
fn touched_crates(root: &Path, changed: &[String]) -> Result<BTreeSet<String>> {
    let (members, _) = structure::members(root)?;
    let is_shared =
        |p: &String| p == "Cargo.toml" || p == "Cargo.lock" || p.starts_with("vendor/") || is_build_setting(p);
    let shared = changed.iter().any(is_shared);
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let inside =
        |member: &&structure::Member| shared || changed.iter().any(|path| root.join(path).starts_with(&member.dir));
    Ok(members
        .iter()
        .filter(inside)
        .map(|member| member.name.clone())
        .collect())
}

/// Which scenarios these changes touch. A scenario's own file touches it, a file of theirs that speaks
/// for none is shared with those beside it, and code the scenarios binary links touches them all.
fn touched_scenarios(root: &Path, changed: &[String], crates: &BTreeSet<String>) -> Result<Vec<String>> {
    let all = decls(root, &Tree::Work);
    let scenarios = all.iter().filter(|decl| decl.file.starts_with("scenarios/"));
    let linked = structure::linked_by(root, "temper-scenarios")?;
    let reaches_all = crates.iter().any(|name| linked.contains(name));
    let beside = |path: &str| Path::new(path).parent().map(Path::to_path_buf);
    let declares = |path: &String| all.iter().any(|decl| decl.file == *path);
    let in_scenarios = |path: &&String| path.starts_with("scenarios/") && path.ends_with(".rs");
    let shared: Vec<_> = changed
        .iter()
        .filter(in_scenarios)
        .filter(|p| !declares(p))
        .filter_map(|p| beside(p))
        .collect();
    let touched =
        |file: &String| reaches_all || changed.contains(file) || beside(file).is_some_and(|dir| shared.contains(&dir));
    let names: BTreeSet<String> = scenarios
        .filter(|decl| touched(&decl.file))
        .map(|decl| decl.check.clone())
        .collect();
    Ok(names.into_iter().collect())
}

/// The fast check, on this checkout as it stands.
fn fast_check(root: &Path, changed: &[String], red: Option<&Red>) -> Result<bool> {
    // The tree judges itself here, so nothing in it runs until cargo says no code of ours runs as it builds.
    let found = structure::build_time_code(root)?;
    if !found.is_empty() {
        println!("{}", found.join("\n"));
        return Ok(false);
    }
    let crates = touched_crates(root, changed)?;
    let mut ok = run_cargo(root, &["fmt", "--all", "--check"])?;
    if !crates.is_empty() {
        let mut clippy = vec!["clippy", "--all-targets", "--locked"];
        clippy.extend(crates.iter().flat_map(|name| ["-p", name.as_str()]));
        clippy.extend(["--", "-D", "warnings"]);
        ok &= run_cargo(root, &clippy)?;
    }
    ok &= run_cargo(root, &["build", "--workspace", "--all-targets", "--locked"])?;
    if !ok {
        return Ok(false);
    }

    let boxed = systemd_scopes_work();
    for script in check_scripts(root)? {
        let name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
        if !AT_THE_GATE.contains(&name.as_str()) {
            let start = Instant::now();
            let out = run_boxed(root, &script, boxed).map_err(|e| format!("{name}: {e}"))?;
            println!("  {name} ({:.1}s)", start.elapsed().as_secs_f64());
            if !out.status.success() {
                println!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                ok = false;
            }
        }
    }
    let start = Instant::now();
    ok &= determinism::lint_touched(root, &crates)?;
    println!("  determinism ({:.1}s)", start.elapsed().as_secs_f64());
    // One that stopped applying would stop the gate an hour from now, and asking git takes no time.
    for dir in ["plants", "guard-canaries"] {
        let patches = git_paths(root, &["ls-files", "--", dir])?;
        for patch in patches.iter().filter(|p| p.ends_with(".patch")) {
            if git(root, &["apply", "--check", "--whitespace=nowarn", patch]).is_err() {
                println!("  {patch} no longer applies. Move it to the code, as the same bug");
                ok = false;
            }
        }
    }
    if !ok {
        return Ok(false);
    }

    let start = Instant::now();
    let scenarios = touched_scenarios(root, changed, &crates)?;
    if !scenarios.is_empty() {
        let args = [&scenarios.join(","), "--seeds", FEW_SEEDS, "--twice"].map(str::to_string);
        let passed = dst::dst_cmd(&args)?;
        println!(
            "  {} scenarios ({:.1}s)",
            scenarios.len(),
            start.elapsed().as_secs_f64()
        );
        if !passed {
            println!("a scenario is red. Red stays here: commit it, then the code, and push them together");
            return Ok(false);
        }
    }
    let plants = plant::load(root, &Tree::Work);
    let own = decls(root, &Tree::Work)
        .into_iter()
        .filter(|decl| changed.contains(&decl.file));
    let own: BTreeSet<String> = own.map(|decl| decl.check).collect();
    for touched in plants
        .iter()
        .filter(|p| changed.contains(&p.file) || own.contains(&p.check))
    {
        ok &= plant::plant_cmd(&[format!("{}/{}", touched.id, touched.name)])?;
    }
    Ok(ok && red.map_or(Ok(true), |red| passes(&red.item, root))?)
}

/// Names the records' DECISIONS.md, for `approval`.
const DECISIONS: &str = "TEMPER_V2_DECISIONS";

/// The line a push writes for Sesh's approval, if these words carry it (decision 192 (h)): a citation,
/// `Per decision <N> (<item>); reviewed <review file>`, whose number the records' DECISIONS.md holds when it is given
/// here, as his own words stay there and no agent writes in his name; or the older `Sesh, "<his words>", decision <N>`,
/// written after `Approved: `.
fn approval(words: &str, decisions: Option<&str>) -> std::result::Result<String, String> {
    let words = words.trim();
    if words.starts_with("Sesh, ") {
        return Ok(format!("Approved: {words}"));
    }
    // `Per decision <N>[ (<item>)]; reviewed ...`: a decision with no lettered item, as 165, is cited by its number.
    let cited = words
        .strip_prefix("Per decision ")
        .and_then(|rest| rest.split_once("; reviewed "));
    let cited = cited.map(|(head, reviewed)| match head.split_once(" (") {
        Some((number, item)) => (number, Some(item.strip_suffix(')')), reviewed),
        None => (head, None, reviewed),
    });
    let Some((number, item, reviewed)) = cited else {
        return Err(format!(
            "{words:?} is no approval: cite it `Per decision <N>[ (<item>)]; reviewed <review file>` (decision 192 (h))"
        ));
    };
    let plain = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric());
    // An item, where one is given, is plain and closed.
    let item_holds = match item {
        None => true,
        Some(item) => item.is_some_and(plain),
    };
    // The review a citation names is one of the records' reviews, `run/reviews/<name>.md`.
    let review = reviewed.split_whitespace().next().unwrap_or_default();
    let a_review = review
        .strip_prefix("run/reviews/")
        .is_some_and(|name| name.ends_with(".md") && !name.contains(".."));
    if !number.chars().all(|c| c.is_ascii_digit()) || !plain(number) || !item_holds || !a_review {
        return Err(format!(
            "{words:?}: a citation is `Per decision <N>[ (<item>)]; reviewed run/reviews/<name>.md`"
        ));
    }
    let heading = format!("{number}. ");
    if let Some(text) = decisions {
        let Some(title) = text.lines().find(|line| line.starts_with(&heading)) else {
            return Err(format!(
                "{words:?} cites decision {number}, which DECISIONS.md does not hold"
            ));
        };
        // A ruling of the lead's is no approval of Sesh's (LANDING.md rule 7): its title says so.
        let bold = title.split("**").nth(1).unwrap_or_default();
        let brackets = bold
            .split('(')
            .skip(1)
            .map(|rest| rest.split(')').next().unwrap_or_default());
        let says_lead = |text: &str| {
            text.split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| word == "lead")
        };
        if brackets.into_iter().any(says_lead) {
            return Err(format!(
                "{words:?} cites decision {number}, which is the lead's ruling, not Sesh's words"
            ));
        }
    }
    Ok(words.to_string())
}

/// `approval` on a few words, for ledger-check.
pub fn approval_cases() -> (usize, Vec<String>) {
    let decisions = Some(
        "189. **One (an agent for the lead, 9 November).**\n190. **A ruling (lead, 9 November).**\n191. **One \
         (Sesh, the leading one).**\n- (a) a\n192. **Two.**\n",
    );
    let cases = [
        ("Per decision 192 (h); reviewed run/reviews/x.md", decisions, true),
        ("Per decision 192 (h); reviewed run/reviews/x.md", None, true),
        (
            "Sesh, \"raise\", decision 192 (a); reviewed run/reviews/x.md",
            decisions,
            true,
        ),
        ("Per decision 999 (a); reviewed run/reviews/x.md", decisions, false),
        ("Per decision 190 (a); reviewed run/reviews/x.md", decisions, false),
        ("Per decision 189 (a); reviewed run/reviews/x.md", decisions, false),
        ("Per decision 191 (a); reviewed run/reviews/x.md", decisions, true),
        ("Per decision 192 (h); reviewed run/pushf.sh", decisions, false),
        (
            "Per decision 192 (h); reviewed run/reviews/../../x.md",
            decisions,
            false,
        ),
        ("Per decision 19 (a); reviewed run/reviews/x.md", decisions, false),
        ("Per decision 192; reviewed run/reviews/x.md", decisions, true),
        ("Per decision 999; reviewed run/reviews/x.md", decisions, false),
        ("Per decision 192 (); reviewed run/reviews/x.md", decisions, false),
        ("Per decision 192 (h) ; reviewed run/reviews/x.md", decisions, false),
        ("Per decision 192 h; reviewed run/reviews/x.md", decisions, false),
        ("Per decision 192 (h) reviewed run/reviews/x.md", decisions, false),
        ("Per decision 192 (h); reviewed ", decisions, false),
        ("Per decision one (h); reviewed run/reviews/x.md", None, false),
        ("looks good", decisions, false),
    ];
    let mut broken = vec![];
    for (words, decisions, takes) in cases {
        if approval(words, decisions).is_ok() != takes {
            broken.push(format!(
                "push's approvals: {words:?} must be taken: {takes}, and is not"
            ));
        }
    }
    (cases.len(), broken)
}

pub fn push_cmd(args: &[String]) -> Result<bool> {
    let words = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => String::new(),
        ["--approved", words] => words.to_string(),
        _ => {
            return Err(
                "usage: temper-v2 push [--approved \"Per decision <N> (<item>); reviewed <review file>\"]".to_string(),
            );
        }
    };
    // The records' DECISIONS.md, where TEMPER_V2_DECISIONS names it, so a citation's number is checked; elsewhere only
    // its form is. It is read before the push goes into its box, whose environment holds only what checks inherit.
    let decisions = match env::var_os(DECISIONS) {
        None => None,
        Some(path) => {
            Some(fs::read_to_string(&path).map_err(|e| format!("{DECISIONS}: {}: {e}", Path::new(&path).display()))?)
        }
    };
    let approved = if words.trim().is_empty() {
        String::new()
    } else {
        let line = approval(&words, decisions.as_deref())?;
        match (words.trim().starts_with("Sesh, "), &decisions, env::var_os(IN_BOX)) {
            (_, _, Some(_)) => {}
            (true, _, None) => println!("push: the approval is in the older form, and its decision is not checked"),
            (false, Some(_), None) => println!("push: the approval cites a decision of Sesh's that DECISIONS.md holds"),
            (false, None, None) => {
                println!("push: the approval's form is checked, not its number: {DECISIONS} names no file")
            }
        }
        line
    };
    run_in_box()?;
    let start = Instant::now();
    let root = repo_root()?;
    let state = state_dir(&root)?;
    if !tree_is_commit(&root)? {
        return Err("this checkout has changes that are not committed".to_string());
    }
    let mut checked = false;
    for _ in 0..TRIES {
        git(
            &root,
            &[
                "fetch",
                "--quiet",
                "origin",
                "+refs/heads/main:refs/remotes/origin/main",
            ],
        )?;
        let main = git(&root, &["rev-parse", "refs/remotes/origin/main"])?;
        if git(&root, &["merge", "--quiet", "--no-edit", &main]).is_err() {
            git(&root, &["merge", "--abort"]).ok();
            println!("main does not merge in here: merge it yourself, and push again");
            return Ok(false);
        }
        let head = git(&root, &["rev-parse", "HEAD"])?;
        if is_ancestor(&root, &head, &main) {
            println!("nothing to push: main has all this checkout has");
            return Ok(true);
        }
        if !checked {
            let changed = git_paths(
                &root,
                &["diff", "--name-only", "--no-renames", &format!("{main}..{head}")],
            )?;
            let protected = protected_changes(&root, &main, &head)?;
            if !protected.is_empty() && approved.trim().is_empty() {
                println!(
                    "these need Sesh's approval: push again with --approved \"Per decision <N> (<item>); reviewed <review \
                     file>\""
                );
                println!("  {}", protected.join("\n  "));
                return Ok(false);
            }
            let red = Red::read(&state);
            if let Some(red) = red
                .as_ref()
                .filter(|red| !changed.iter().any(|path| red.area.contains(path)))
            {
                println!(
                    "the line is stopped, and this push touches nothing of what stopped it:\n  {}",
                    red.line()
                );
                println!("  a fix touches a file the breaking push changed or what failed, and makes it pass");
                return Ok(false);
            }
            println!("push {} on {}", &head[..12], &main[..12]);
            if !fast_check(&root, &changed, red.as_ref())? {
                println!("not pushed");
                return Ok(false);
            }
            checked = true;
        } else if !run_cargo(&root, &["build", "--workspace", "--all-targets", "--locked"])? {
            println!("main moved, and with it merged in this no longer builds: not pushed");
            return Ok(false);
        }
        if !tree_is_commit(&root)? || git(&root, &["rev-parse", "HEAD"])? != head {
            return Err("the checkout changed while it was checked".to_string());
        }
        // A single commit on main with no words to keep goes as it is. Anything else is one commit on main
        // with the same tree, whose other parent is what was checked.
        let single =
            git_opt(&root, &["rev-parse", "--verify", "--quiet", &format!("{head}^")]).as_deref() == Some(&main);
        let top = if single && approved.is_empty() {
            head
        } else {
            let subject = git(&root, &["log", "-1", "--format=%s", &head])?;
            let words = if approved.is_empty() {
                String::new()
            } else {
                format!("\n\n{approved}")
            };
            let message = format!("{subject}{words}\n\nCo-Authored-By: Claude Code <noreply@anthropic.com>");
            let tree = format!("{head}^{{tree}}");
            git(&root, &["commit-tree", &tree, "-p", &main, "-p", &head, "-m", &message])?
        };
        match git(&root, &["push", "--quiet", "origin", &format!("{top}:refs/heads/main")]) {
            Ok(_) => {
                git(&root, &["merge", "--quiet", "--ff-only", &top])?;
                follow_here(&root, &top);
                println!("pushed {} to main in {}s", &top[..12], start.elapsed().as_secs());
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
