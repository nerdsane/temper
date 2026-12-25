//! `checks/49-read-authorization`, first half (S-READ-01): the program as the compiler reads it, after name resolution, with
//! nothing inlined, so a macro or a derive that builds a value shows up like any other.
//!
//! In the kernel's MIR:
//! - An `AuthorizedRead` is built in one function, `mint`, whose first argument is a `StoredRecord`, and which asks the
//!   authorizer's read question. So no way to mint one from a type and an empty attribute map can compile in unseen.
//! - A `StoredRecord` is built in one function, which reads it from the fold of a log.
//! - A read's reply holds a record only as what `mint` made, and only `run_read` sends one.
//! - Only the functions named here take a record out of a fold, so no second way out of the store can open.
//!
//! In what the kernel's types are made of: a move's answer holds no value, which is what a keyed replay gives back too.
//!
//! In the MIR of every other crate a node links: none reads a log row or names a commit's records, and none makes a
//! machine that no authorizer decides, by `MoveMachine::new` alone or by `MachineFrom` over a table that names no authorizer.
//!
//! What this can't see: a surface that doesn't exist yet. It meets these rules the day it is written.
//!
//! The script builds this file alone, as a program.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Result, Workspace, closer, finish, real_path, scan, workspace};

const KERNEL: &str = "temper-kernel";
const WITH_MIR: &str = "tools/temper-v2/src/structure/rustc-with-mir";
/// The crates a node doesn't link, or whose whole point is what's on a proposal, not what's in a store.
/// temper-simulate runs in a process of its own (`temper-sim-app simulate`, C-15) and folds the actors' snapshots, which
/// carry record data outside the minted authorizer as R1 of S-READ-01 allows; what it answers is what `read::mint` makes.
/// `off_every_node` holds each of these to it: no crate the node's binary links may depend on one.
const NOT_ON_A_NODE: [&str; 4] = ["temper-admission", "temper-simulate", "temper-solvers", "temper-lean"];
/// The crate whose binary is a node, from which every crate a node links is reached.
const THE_NODE: &str = "temper-serve";
/// The core crates, which hold what the machine is made of and serve nothing themselves.
const THE_CORE: [&str; 6] = [
    "temper-ir",
    "temper-step",
    "temper-load",
    "temper-check",
    "temper-quint",
    "temper-quint-parser",
];

/// Who may build what. A constructor shim, `fn Type::Variant(..)`, is the compiler's own.
const ONLY_BUILT_IN: [(&str, &[&str]); 3] = [
    ("AuthorizedRead {", &["read::mint"]),
    // A simulation's record, as its run left it from an actor's snapshot (S-READ-10, R1 of S-READ-01),
    // and an index's fold of its log (`IndexView::stored`, S-READ-04).
    ("StoredRecord {", &["commit::stored", "commit::index::stored", "of_a_simulation"]),
    ("ReadReply::Found(", &["outcome::of", "ReadReply::Found"]),
];

/// Who may take a record out of a fold, and what for. Anything new goes through the authorizer, or says here why not.
const READ_THE_FOLD: [(&str, &[&str]); 2] = [
    (
        "ActorRecords::record(",
        &[
            // What the authorizer is handed.
            "commit::stored",
            // What a commit stores of what its move left.
            "written_records",
            // What the policy is asked about.
            "policy::for_move",
            "policy::for_move::{closure#0}",
            // The status a move's record stood in before it, as its telemetry tells it (S-DOOR-09, Rita's approval of
            // typed non-secret telemetry, 24 November 2026): only the status's variant, a name the app declares, is
            // kept, never a field's value, and it goes to the operator's collector, not to a caller.
            "moved::of",
            // An actor's snapshot, which only the simulation program reads and no caller sees (R1 of S-READ-01), and
            // the record of a simulation's run handed to the authorizer.
            "snapshot::of",
            "of_a_simulation",
            // An actor's checkpoint (S-LOG-10): the fold of its log, written back into that actor's own store in the
            // commit's transaction, which only that actor's machine reads, as where its fold starts. No caller sees it,
            // and every read of a record still goes through the authorizer from the fold it gives.
            // Approved: Rita via hub 28 Nov.
            "checkpoint::checkpoint_row::{closure#0}",
        ],
    ),
    (
        "ActorRecords::ids_of::",
        &[
            "commit::others_of_type",
            // The same snapshot, and the authorizer asked of each of its records for the reader a run as another person
            // needs (S-READ-10).
            "snapshot::of",
            "commit::run_snapshot::{closure#0}",
        ],
    ),
];

/// The types a move's answer is made of, each read as tokens: none may hold a value of a record.
const A_MOVES_ANSWER: [(&str, &str); 5] = [
    ("crates/temper-kernel/src/commit.rs", "MoveReply"),
    ("crates/temper-kernel/src/commit.rs", "RefusedFor"),
    ("crates/temper-step/src/value_side.rs", "StepError"),
    ("crates/temper-ir/src/errors.rs", "InputError"),
    ("crates/temper-ir/src/errors.rs", "LimitReached"),
];
/// What would let an answer hold a value.
const HOLDS_A_VALUE: [&str; 4] = ["Value", "BTreeMap", "WrittenRecord", "CommitRecord"];

/// What a crate of a node may not name, since it holds a store's rows.
const NOT_ON_A_NODE_PATH: [&str; 3] = ["CommitRecord", "WrittenRecord", "ActorRecords"];

fn main() -> ExitCode {
    finish("read-authorization", workspace().and_then(|ws| check(&ws)))
}

fn check(ws: &Workspace) -> Result<Vec<String>> {
    let mut broken = a_moves_answer_holds_no_value(ws)?;
    off_every_node(ws, &mut broken)?;
    let node_crates: Vec<&str> = ws
        .crates
        .iter()
        .filter(|one| one.is_kernel())
        .map(|one| one.name.as_str())
        .filter(|name| !NOT_ON_A_NODE.contains(name) && !THE_CORE.contains(name))
        .collect();
    let mir = mir_of(ws, &node_crates)?;
    let kernel = mir.get(KERNEL).ok_or_else(|| format!("no MIR was written for {KERNEL}"))?;
    let functions = functions_of(kernel);
    if functions.is_empty() {
        return Err(format!("{KERNEL}'s MIR holds no function, so this read nothing"));
    }
    check_authorizer(&functions, &mut broken);
    the_fold(&functions, &mut broken);
    for (krate, text) in &mir {
        if krate != KERNEL {
            a_node_crate(krate, text, &mut broken);
        }
    }
    Ok(broken)
}

// ---- the authorizer ----

fn check_authorizer(functions: &[Function], broken: &mut Vec<String>) {
    for (built, only_in) in ONLY_BUILT_IN {
        let building: Vec<&Function> = functions
            .iter()
            .filter(|function| function.lines.iter().any(|line| builds(line, built)))
            .collect();
        for function in &building {
            if !only_in.contains(&function.name.as_str()) {
                broken.push(format!("{} builds {built}..., and only {only_in:?} may", function.name));
            }
        }
        if !building.iter().any(|function| function.name == only_in[0]) {
            broken.push(format!("{} no longer builds {built}..., so this no longer reads the authorizer", only_in[0]));
        }
    }
    match functions.iter().find(|function| function.name == "read::mint") {
        None => broken.push("there is no read::mint".to_owned()),
        Some(mint) => {
            if !mint.header.contains("(_1: StoredRecord,") {
                broken.push(format!("mint's first argument is no StoredRecord: {}", mint.header));
            }
            if !mint.calls("Authorizer>::readable(") {
                broken.push("mint asks the authorizer nothing".to_owned());
            }
        }
    }
    let run_read = functions.iter().find(|function| function.name == "commit::run_read");
    match run_read {
        None => broken.push("there is no run_read".to_owned()),
        Some(run_read) => {
            for call in ["AuthorizedRead::mint(", "ReadReply::of(", "ReadReply::to_bytes("] {
                if !run_read.calls(call) {
                    broken.push(format!("run_read doesn't call {call}...), so a read's reply goes around the authorizer"));
                }
            }
            if run_read.calls("write_value(") {
                broken.push("run_read writes a value of its own into a reply".to_owned());
            }
        }
    }
    for function in functions.iter().filter(|function| function.calls("ReadReply::to_bytes(")) {
        if function.name != "commit::run_read" {
            broken.push(format!("{} sends a read's reply, and only run_read may", function.name));
        }
    }
}

fn builds(line: &str, built: &str) -> bool {
    line.split_once(" = ").is_some_and(|(_, right)| right.starts_with(built))
}

// ---- the fold ----

fn the_fold(functions: &[Function], broken: &mut Vec<String>) {
    for (call, may) in READ_THE_FOLD {
        let reading: BTreeSet<&str> = functions
            .iter()
            .filter(|function| function.calls(call))
            .map(|function| function.name.as_str())
            .collect();
        if reading.is_empty() {
            broken.push(format!("nothing calls {call}...), so this no longer reads the fold"));
        }
        for name in reading {
            if !may.contains(&name) {
                broken.push(format!("{name} takes a record out of a fold, by {call}...), and not through the authorizer"));
            }
        }
    }
}

// ---- a move's answer ----

fn a_moves_answer_holds_no_value(ws: &Workspace) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    for (file, name) in A_MOVES_ANSWER {
        let text = fs::read_to_string(ws.root.join(file)).map_err(|e| format!("{file}: {e}"))?;
        let scanned = scan(&text);
        if scanned.unterminated {
            return Err(format!("{file}: a literal or comment never closes"));
        }
        let tokens = scanned.tokens;
        let Some(at) = tokens
            .windows(2)
            .position(|pair| (pair[0] == "enum" || pair[0] == "struct") && pair[1] == name)
        else {
            return Err(format!("{file} defines no {name}, so this reads nothing"));
        };
        let open = at + tokens[at..].iter().position(|token| token == "{").ok_or(format!("{name} has no body"))?;
        let close = closer(&tokens, open).ok_or(format!("{name} never closes"))?;
        for token in &tokens[open..close] {
            if HOLDS_A_VALUE.contains(&token.as_str()) {
                broken.push(format!("{name} holds {token}, so a move's answer could say what the authorizer never decided"));
            }
        }
    }
    Ok(broken)
}

// ---- the other crates of a node ----

/// A crate read as off a node is one the node's binary never links: none of the crates it reaches depends on it.
fn off_every_node(ws: &Workspace, broken: &mut Vec<String>) -> Result<()> {
    let by_name: BTreeMap<&str, &[String]> =
        ws.crates.iter().map(|one| (one.name.as_str(), one.dependencies.as_slice())).collect();
    if !by_name.contains_key(THE_NODE) {
        return Err(format!("no crate is named {THE_NODE}, so this can't say what a node links"));
    }
    let mut reached = BTreeSet::from([THE_NODE]);
    let mut next = vec![THE_NODE];
    while let Some(name) = next.pop() {
        for dependency in by_name.get(name).copied().unwrap_or_default() {
            if let Some((known, _)) = by_name.get_key_value(dependency.as_str())
                && reached.insert(known)
            {
                next.push(known);
            }
        }
    }
    for name in NOT_ON_A_NODE {
        if reached.contains(name) {
            broken.push(format!("{THE_NODE} links {name}, which this reads as off a node"));
        }
    }
    Ok(())
}

fn a_node_crate(krate: &str, mir: &str, broken: &mut Vec<String>) {
    let functions = functions_of(mir);
    // A table a node serves says which authorizer decides it, and that authorizer is Cedar's.
    let says_its_egress = functions.iter().any(|function| {
        function.name.ends_with("::policy")
            && function.header.contains("Authorizer")
            && function.calls("CedarAuthorizer::new(")
    });
    for function in &functions {
        let names_it = |line: &String| line.contains("MachineFrom");
        if !says_its_egress && (function.header.contains("MachineFrom") || function.lines.iter().any(names_it)) {
            broken.push(format!("{krate}: {} serves a table no authorizer decides", function.name));
        }
        for name in NOT_ON_A_NODE_PATH {
            let names_it = |line: &String| line.contains(name);
            if function.header.contains(name) || function.lines.iter().any(names_it) {
                broken.push(format!("{krate}: {} names {name}", function.name));
            }
        }
        if function.calls("MoveMachine::new(") && !function.calls("MoveMachine::under_policy(") {
            broken.push(format!("{krate}: {} makes a machine under no authorizer", function.name));
        }
    }
}

// ---- MIR ----

/// One function of a MIR dump.
struct Function {
    /// Its path, without what an `impl` line says: `read::mint`, `<impl>` left out.
    name: String,
    header: String,
    lines: Vec<String>,
}

impl Function {
    /// Does this call what starts this way, whatever it passes?
    fn calls(&self, call: &str) -> bool {
        self.lines
            .iter()
            .any(|line| line.contains(" -> ") && line.contains(call) && line.contains(" = "))
    }
}

fn functions_of(mir: &str) -> Vec<Function> {
    let mut functions = Vec::new();
    let mut open: Option<Function> = None;
    for line in mir.lines() {
        if let Some(function) = open.as_mut() {
            if line == "}" {
                functions.extend(open.take());
            } else {
                function.lines.push(line.trim().to_owned());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("fn ")
            && line.ends_with('{')
        {
            open = Some(Function {
                name: path_of(rest),
                header: line.to_owned(),
                lines: Vec::new(),
            });
        }
    }
    functions
}

/// A function's path as a dump gives it, with each `<impl at ...>` taken out.
fn path_of(rest: &str) -> String {
    let mut out = String::new();
    let mut angle = 0_i32;
    let bytes = rest.as_bytes();
    let mut skipping = 0_i32;
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'<' if rest[at..].starts_with("<impl at ") || skipping > 0 => {
                skipping += 1;
                continue;
            }
            b'>' if skipping > 0 && bytes[at - 1] != b'-' => {
                skipping -= 1;
                continue;
            }
            _ if skipping > 0 => continue,
            b'<' => angle += 1,
            b'>' if at > 0 && bytes[at - 1] != b'-' => angle -= 1,
            b'(' if angle <= 0 => break,
            _ => {}
        }
        out.push(char::from(*byte));
    }
    out.replace("::::", "::")
}

/// Each named crate's MIR, as the compiler wrote it for this tree.
fn mir_of(ws: &Workspace, crates: &[&str]) -> Result<BTreeMap<String, String>> {
    let mut args = vec!["build", "--locked", "--message-format=json"];
    for name in crates {
        args.extend(["-p", name]);
    }
    let out = Command::new("cargo")
        .args(&args)
        .env("RUSTC_WORKSPACE_WRAPPER", ws.root.join(WITH_MIR))
        .env("CARGO_TARGET_DIR", mir_target(&ws.root))
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !out.status.success() {
        return Err(format!("building for MIR: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut found = BTreeMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else {
            continue;
        };
        if message.get("reason").str() != Some("compiler-artifact") {
            continue;
        }
        let manifest = PathBuf::from(message.get("manifest_path").str().unwrap_or_default());
        let dir = real_path(manifest.parent().unwrap_or(Path::new(".")));
        let Some(krate) = ws.crates.iter().find(|one| one.dir == dir && crates.contains(&one.name.as_str())) else {
            continue;
        };
        let target = message.get("target").get("kind").arr();
        if !target.iter().filter_map(Json::str).any(|kind| kind == "lib" || kind == "rlib") {
            continue;
        }
        for file in message.get("filenames").arr().iter().filter_map(Json::str) {
            let file = Path::new(file);
            let stem = file.file_stem().unwrap_or_default().to_string_lossy();
            let mir = file.with_file_name(format!("{}.mir", stem.strip_prefix("lib").unwrap_or(&stem)));
            if mir.is_file() {
                let text = fs::read_to_string(&mir).map_err(|e| format!("{}: {e}", mir.display()))?;
                found.insert(krate.name.clone(), text);
                break;
            }
        }
    }
    for name in crates {
        if !found.contains_key(*name) && ws.crates.iter().any(|one| one.name == *name) {
            let has_lib = ws
                .crates
                .iter()
                .find(|one| one.name == *name)
                .is_some_and(|one| one.dir.join("src/lib.rs").is_file());
            if has_lib {
                return Err(format!("no MIR was written for {name}"));
            }
        }
    }
    Ok(found)
}

/// A build through `rustc-with-mir` writes MIR beside what it compiles, so it is a build with a compiler of its own:
/// it goes to a directory of its own, never the target or build directory the other builds of this tree share, so
/// it rebuilds nothing another check reads and nothing rebuilds what it reads.
fn mir_target(root: &std::path::Path) -> std::path::PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), std::path::PathBuf::from);
    root.join(target).join("mir")
}
