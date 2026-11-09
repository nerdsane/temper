//! `checks/49-bundle-hash`, first half (S-EVOLVE-08): every power lives inside the admitted bundle.
//!
//! A route, a key handle, a destination, a policy, a statement, a module contract and an app's IR come from one
//! place: the skin's lowering at admission, and the IR crate's decoder after it. So the compiler's dump of every
//! target of each kernel crate, after name resolution and macro expansion, must show none of them built anywhere
//! else, and no kernel code may add to what an app's IR holds: a route as an ordinary record, a label or a setting
//! would be one of those. Reading them, as every door does, is what they are for.
//!
//! Each of them must be seen built at least once, so one that is renamed can't go on being built unread. What this
//! can't see: a second type that plays a route and is none. Whatever that serves is outside the IR's
//! `doors`, which is what S-DOOR-11's serving reads, and SPEC's plant for this entry is a route made of the IR's
//! own kinds. The script builds this file alone, as a program.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Crate, Result, Workspace, finish, scans, workspace};

/// The kinds that hold a power, as they sit in the IR.
const POWERS: [&str; 8] = [
    "kinds::door::Route",
    "kinds::door::KeyHandle",
    "kinds::door::Destination",
    "kinds::door::Door::",
    "kinds::policy::Policy",
    "kinds::policy::Statement",
    "kinds::module::ModuleContract",
    "kinds::App",
];
/// What may build them: the crate, and the module of it.
const MAY_BUILD: [(&str, &str); 2] = [("temper-ir", "encoding"), ("temper-quint", "lower_app")];
/// An app's lists that hold a power.
const HELD_LISTS: [&str; 4] = ["doors", "statements", "module_contracts", "policy"];
/// What adds to a list or replaces it.
const WRITES: [&str; 5] = ["push", "extend", "insert", "append", "retain"];

fn main() -> ExitCode {
    let built = std::env::args().nth(1).unwrap_or_default();
    finish("powers-inside", check(Path::new(&built)))
}

fn check(built: &Path) -> Result<Vec<String>> {
    let ws = workspace()?;
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    let metadata = Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))?;
    let mut broken = Vec::new();
    let mut functions = 0;
    let kernel: Vec<&Crate> = ws.crates.iter().filter(|member| member.is_kernel()).collect();
    if kernel.is_empty() {
        return Err("no kernel crate is in the workspace, so there is nothing to read".to_string());
    }
    let mut seen_built: BTreeSet<&str> = BTreeSet::new();
    for krate in &kernel {
        functions += read_dump(&ws, &metadata, krate, built, &mut |line, in_pattern, is_struct_expr, owner, span| {
            let Some(path) = into_the_ir(line) else { return };
            let power = POWERS.iter().find(|power| {
                if power.ends_with("::") {
                    path.starts_with(*power)
                } else {
                    path == **power || path.strip_prefix(**power).is_some_and(|rest| rest.starts_with("::{constructor"))
                }
            });
            let Some(power) = power else {
                return;
            };
            // Naming a type is no building. A struct's expression and a variant's constructor outside a pattern are.
            let builds = !in_pattern && (is_struct_expr || path.contains("{constructor"));
            if !builds {
                return;
            }
            seen_built.insert(*power);
            let allowed = MAY_BUILD
                .iter()
                .any(|(name, module)| krate.name == *name && owner.starts_with(module))
                || (krate.name == "temper-ir" && is_the_types_own(owner, path));
            if !allowed {
                let finding = format!("{span}: {} builds {path}: it comes only from an admitted bundle", krate.name);
                if !broken.contains(&finding) {
                    broken.push(finding);
                }
            }
        })?;
        for (file, scan) in scans(&ws.root, &krate.dir) {
            let allowed = file.ends_with("temper-quint/src/lower_app.rs") || file.contains("temper-ir/src/encoding");
            if allowed {
                continue;
            }
            let tokens = &scan.tokens;
            for at in 0..tokens.len().saturating_sub(3) {
                if tokens[at] != "." || !HELD_LISTS.contains(&tokens[at + 1].as_str()) {
                    continue;
                }
                let replaces = tokens[at + 2] == "=" && tokens[at + 3] != "=";
                let adds = tokens[at + 2] == "." && WRITES.contains(&tokens[at + 3].as_str());
                if replaces || adds {
                    broken.push(format!("{file}: writes an app's {}: it comes only from an admitted bundle", tokens[at + 1]));
                }
            }
        }
    }
    if functions == 0 {
        return Err("the compiler's dumps hold no function, so this read nothing".to_string());
    }
    // The skin's lowering and the decoder do build them, so a dump that shows none has lost its way.
    if seen_built.is_empty() {
        return Err("the dumps show no power built at all, so this read nothing".to_string());
    }
    // And one that shows none of one kind has lost that kind: a type renamed is a power this no longer reads.
    for power in POWERS.iter().filter(|power| !seen_built.contains(*power)) {
        broken.push(format!("no kernel crate builds {power}, so what holds that power now goes unread"));
    }
    Ok(broken)
}

/// The type's own definition and what is derived on it copy what is there, and hold no way to make a new one.
fn is_the_types_own(owner: &str, path: &str) -> bool {
    let of_kinds = owner.starts_with("kinds");
    let derived = owner.ends_with("::clone") || owner.ends_with("::default");
    let declares = owner == path || path.strip_prefix(owner).is_some_and(|rest| rest.starts_with("::"));
    of_kinds && (derived || declares)
}

/// The path into the IR this line names, if it names one: `kinds::door::Route`.
fn into_the_ir(line: &str) -> Option<&str> {
    let (_, after) = line.split_once(" ~ temper_ir[")?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

fn local_path(line: &str) -> Option<&str> {
    let (_, after) = line.split_once(" ~ ")?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

/// What picks each of a crate's targets for `cargo rustc`: its library and each program.
fn targets_of(metadata: &Json, krate: &Crate) -> Result<Vec<Vec<String>>> {
    let mut targets = Vec::new();
    for package in metadata.get("packages").arr() {
        if package.get("name").str() != Some(krate.name.as_str()) {
            continue;
        }
        for target in package.get("targets").arr() {
            let name = target.get("name").str().unwrap_or_default().to_string();
            let kind = target.get("kind").arr().first().and_then(|kind| kind.str()).unwrap_or_default();
            match kind {
                "bin" | "test" | "bench" | "example" => targets.push(vec![format!("--{kind}"), name]),
                "custom-build" => {}
                _ => targets.push(vec!["--lib".to_string()]),
            }
        }
    }
    if targets.is_empty() {
        return Err(format!("cargo metadata names no target of {}", krate.name));
    }
    Ok(targets)
}

/// Runs the compiler's dump of each of a crate's targets and walks it. Returns how many functions it saw.
fn read_dump(
    ws: &Workspace,
    metadata: &Json,
    krate: &Crate,
    built: &Path,
    visit: &mut dyn FnMut(&str, bool, bool, &str, &str),
) -> Result<usize> {
    let mut functions = 0;
    for target in targets_of(metadata, krate)? {
        functions += read_target(ws, krate, &target, built, visit)?;
    }
    Ok(functions)
}

/// One target's dump, walked each line with whether it sits in a pattern or in a struct's expression, and what in
/// the crate holds it.
fn read_target(
    ws: &Workspace,
    krate: &Crate,
    target: &[String],
    built: &Path,
    visit: &mut dyn FnMut(&str, bool, bool, &str, &str),
) -> Result<usize> {
    let said = built.join("dump-said");
    let mut command = Command::new("cargo");
    command
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", &krate.name])
        .args(target)
        .current_dir(&ws.root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", built.join("dump"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(File::create(&said).map_err(|e| format!("{}: {e}", said.display()))?));
    command.args(["--", "-Zunpretty=hir-tree"]);
    let mut child = command.spawn().map_err(|e| format!("cargo rustc: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo rustc gave no output")?;
    let mut opened_patterns: Vec<usize> = Vec::new();
    // A struct's expression or pattern is `kind: Struct(`, `Resolved(`, and then its path. An item's is not.
    let mut after_struct = false;
    let mut struct_path_next = false;
    let mut owner = String::new();
    let mut span = String::new();
    let mut functions = 0;
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| format!("reading {}'s dump: {e}", krate.name))?;
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        while opened_patterns.last().is_some_and(|opened| *opened >= indent) {
            opened_patterns.pop();
        }
        if trimmed.starts_with("pat: Pat {") || trimmed.starts_with("Pat {") {
            opened_patterns.push(indent);
        }
        if after_struct {
            struct_path_next = trimmed == "Resolved(";
        }
        after_struct = trimmed == "kind: Struct(";
        let is_struct_path = struct_path_next && trimmed.starts_with("DefId(");
        if is_struct_path {
            struct_path_next = false;
        }
        if let Some(place) = trimmed.strip_prefix("span: ").map(|place| place.trim_end_matches(',')) {
            span.clear();
            span.push_str(place);
        }
        if (trimmed.starts_with("hir_id: HirId(DefId(0:") || trimmed.starts_with("owner_id: DefId(0:"))
            && let Some(found) = local_path(trimmed)
        {
            owner.clear();
            owner.push_str(found);
        }
        if trimmed.starts_with("kind: Fn") {
            functions += 1;
        }
        visit(trimmed, !opened_patterns.is_empty(), is_struct_path, &owner, &span);
    }
    let status = child.wait().map_err(|e| format!("cargo rustc: {e}"))?;
    if !status.success() {
        let stderr = std::fs::read_to_string(&said).unwrap_or_default();
        return Err(format!("{} did not compile: {stderr}", krate.name));
    }
    Ok(functions)
}
