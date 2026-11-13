use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::Instant;

use crate::ledger::{Tree, adds_only_declarations, decls, only_adds_lines};
use crate::{
    IN_BOX, PROTECTED_IF_CHANGED, Result, cargo, check_scripts, determinism, dst, git, git_opt, git_paths, is_ancestor,
    is_build_setting, is_protected, plant, repo_root, run_boxed, run_in_box, structure, systemd_scopes_work,
    tree_is_commit,
};

const TRIES: usize = 5;
const FEW_SEEDS: &str = "3";
/// The checks a push leaves to the background checks; it runs the rest of `checks/` itself.
const IN_THE_BACKGROUND: [&str; 7] = [
    "10-build",
    "20-lint",
    "47-determinism",
    "60-dst",
    "70-plants",
    "71-trace-check-canaries",
    "72-trace-check-against-the-model",
];
const LISTS: [&str; 2] = ["/RED.md", "/mod.rs"];
pub const LISTS_THAT_JUDGE: [&str; 6] = [
    "scenarios/suite/mod.rs",
    "scenarios/suite/apps/mod.rs",
    "crates/temper-sim/src/assertions/mod.rs",
    "crates/temper-sim/src/conformance/mod.rs",
    "scenarios/sim/foundation/mod.rs",
    "checks/explorer/src/fixtures/mod.rs",
];

fn lists_freely(path: &str) -> bool {
    LISTS.iter().any(|list| path.ends_with(list)) && !LISTS_THAT_JUDGE.contains(&path)
}

fn gains_only_a_list(dir: &Path, path: &str, from: &str, to: &str) -> bool {
    lists_freely(path)
        && if path.ends_with("/RED.md") {
            only_adds_lines(dir, path, from, to)
        } else {
            adds_only_declarations(dir, path, from, to)
        }
}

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

fn fast_check(root: &Path, changed: &[String]) -> Result<bool> {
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
        if !IN_THE_BACKGROUND.contains(&name.as_str()) {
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
    Ok(ok)
}

const DECISIONS: &str = "TEMPER_V2_DECISIONS";
/// What run/pushf.sh holds of an approval, which this repo can't see unless it is told where the records are.
const RECORDS: &str = "An approval is read from the records, which are not in this repo: TEMPER_V2_DECISIONS names \
                       their DECISIONS.md, which must hold decision <N> as Sesh's, and the review must be a file under \
                       run/reviews beside it. With no records to read, push takes no approval. Main's own landings go \
                       through the records' run/pushf.sh, which holds the same.";

fn approval(words: &str, decisions: Option<&str>, has_review: &dyn Fn(&str) -> bool) -> Result<String> {
    let words = words.trim();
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
    let item_holds = match item {
        None => true,
        Some(item) => item.is_some_and(plain),
    };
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
    let Some(text) = decisions else {
        return Err(format!("{words:?} can't be read here. {RECORDS}"));
    };
    let Some(title) = text.lines().find(|line| line.starts_with(&heading)) else {
        return Err(format!(
            "{words:?} cites decision {number}, which DECISIONS.md does not hold"
        ));
    };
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
    if !has_review(review) {
        return Err(format!("{words:?} cites {review}, which is no file in the records"));
    }
    Ok(words.to_string())
}

pub fn approval_cases() -> (usize, Vec<String>) {
    let decisions = Some(
        "189. **One (an agent for the lead, 9 November).**\n190. **A ruling (lead, 9 November).**\n191. **One \
         (Sesh, the leading one).**\n- (a) a\n192. **Two.**\n",
    );
    let cases = [
        ("Per decision 192 (h); reviewed run/reviews/x.md", decisions, true),
        ("Per decision 192 (h); reviewed run/reviews/gone.md", decisions, false),
        ("Per decision 192 (h); reviewed run/reviews/x.md", None, false),
        (
            "Sesh, \"raise\", decision 192 (a); reviewed run/reviews/x.md",
            decisions,
            false,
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
    let has_review = |file: &str| file == "run/reviews/x.md";
    for (words, decisions, takes) in cases {
        if approval(words, decisions, &has_review).is_ok() != takes {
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
            return Err(format!(
                "usage: temper-v2 push [--approved \"Per decision <N>[ (<item>)]; reviewed run/reviews/<name>.md\"]\n{RECORDS}"
            ));
        }
    };
    let path = env::var_os(DECISIONS);
    let decisions = match &path {
        None => None,
        Some(path) => {
            Some(fs::read_to_string(path).map_err(|e| format!("{DECISIONS}: {}: {e}", Path::new(path).display()))?)
        }
    };
    let records = path.as_ref().and_then(|path| Path::new(path).parent());
    let has_review = |file: &str| records.is_some_and(|records| records.join(file).is_file());
    let approved = if words.trim().is_empty() {
        String::new()
    } else {
        let line = approval(&words, decisions.as_deref(), &has_review)?;
        if env::var_os(IN_BOX).is_none() {
            println!("push: the approval cites a decision of Sesh's that DECISIONS.md holds, and a review beside it");
        }
        line
    };
    run_in_box()?;
    let start = Instant::now();
    let root = repo_root()?;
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
            println!("push {} on {}", &head[..12], &main[..12]);
            if !fast_check(&root, &changed)? {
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
