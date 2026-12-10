//! `checks/49-policy-typed`, first half (S-POLICY-02): what the policy data can hold, and what the egress calls.
//!
//! The data's tokens are read first and on their own, so a statement that can name an action by a string is
//! found whether or not anything renders it. Then the compiler's MIR of the authorizer says, after name resolution and
//! with nothing inlined, what it in fact calls.
//!
//! What this can't see: text the authorizer builds and hands to Cedar through an entity id, which Cedar never reads as
//! policy, and which the fixtures hold to by what the authorizer decides.
//!
//! The script builds this file alone, as a program.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Result, Workspace, closer, finish, real_path, scan, workspace};

const POLICY_DATA: &str = "crates/temper-ir/src/kinds/policy.rs";
const POLICY_CRATE: &str = "temper-policy";
const WITH_MIR: &str = "tools/temper-v2/src/structure/rustc-with-mir";
const CEDAR_PACKAGE: &str = "cedar";

/// What a statement is made of, with exactly the variants it may have. A new one is a SPEC change.
const CLOSED: [(&str, &[&str]); 6] = [
    ("Decision", &["Permit", "Forbid"]),
    ("Who", &["Caller", "AgentOfKind", "Group", "Role", "ImportedApp", "Owners"]),
    ("What", &["Moves", "Reads", "ReadsOfApp", "ChangesOfApp"]),
    ("ReadFields", &["All", "Only"]),
    ("AppPart", &["Grants", "EventStream", "PendingWork", "VaultKeys", "Status", "Commits"]),
    (
        "AppChange",
        &[
            "Propose",
            "Deploy",
            "GiveGrant",
            "TakeGrant",
            "ReadProposals",
            "SetApprover",
            "SetEnvelope",
            "SetStandingPolicy",
            "Hold",
            "Rename",
            "Delete",
            "WriteVaultKey",
        ],
    ),
];

/// Types that could hold a name no declaration resolves. The data names things by `Name` under a typed reference.
const FREE_TEXT: [&str; 7] = ["String", "str", "char", "Cow", "Box", "Value", "u8"];

/// In a call's path, what says it reads text or a form of policy that is not the syntax tree. The compiler shortens
/// a path whose last name is unique, so Cedar's own parser can print as plain `parse_policy`, with no crate to go by.
/// So this holds whoever's it is: the authorizer has no text of anyone's to read.
const READS_TEXT: [&str; 5] = ["parse", "from_json", "from_normalized", "::parser::", "::est::"];

/// The one thing Cedar is asked to read: a type's name, since it can make one no other way. These are the authorizer's own
/// fixed names, in one place.
const THE_ONE_READ: &str = "parse::<cedar_policy_core::ast::EntityType>";

/// What the authorizer must call, however the compiler shortens it, so that an authorizer that decides without Cedar, or builds
/// no policy from the syntax tree, fails.
const MUST_CALL: [&str; 2] = ["Authorizer::is_authorized", "StaticPolicy::new"];

fn main() -> ExitCode {
    let data = workspace().and_then(|ws| {
        let broken = policy_data(&ws)?;
        Ok((ws, broken))
    });
    match data {
        Ok((_, broken)) if !broken.is_empty() => finish("policy-typed", Ok(broken)),
        Ok((ws, _)) => finish("policy-typed", check_authorizer(&ws)),
        Err(why) => finish("policy-typed", Err(why)),
    }
}

// ---- the data ----

fn policy_data(ws: &Workspace) -> Result<Vec<String>> {
    let path = ws.root.join(POLICY_DATA);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let scanned = scan(&text);
    if scanned.unterminated {
        return Err(format!("{POLICY_DATA}: a literal or comment never closes"));
    }
    let tokens = scanned.tokens;
    let mut broken = Vec::new();
    for word in FREE_TEXT {
        if tokens.iter().any(|token| token == word) {
            broken.push(format!("{POLICY_DATA} holds {word}, so a statement could name what nothing declares"));
        }
    }
    for (name, allowed) in CLOSED {
        let Some(found) = variants(&tokens, name) else {
            broken.push(format!("{POLICY_DATA} defines no enum {name}"));
            continue;
        };
        for variant in &found {
            if !allowed.contains(&variant.as_str()) {
                broken.push(format!("{name} has the variant {variant}, which SPEC does not list"));
            }
        }
        for variant in allowed {
            if !found.iter().any(|one| one == variant) {
                broken.push(format!("{name} has no variant {variant}"));
            }
        }
    }
    Ok(broken)
}

/// An enum's variants, from its tokens.
fn variants(tokens: &[String], name: &str) -> Option<Vec<String>> {
    let at = tokens.windows(2).position(|pair| pair[0] == "enum" && pair[1] == name)?;
    let open = at + tokens[at..].iter().position(|token| token == "{")?;
    let close = closer(tokens, open)?;
    let mut found = Vec::new();
    let mut i = open + 1;
    while i < close {
        while tokens[i] == "#" {
            i = closer(tokens, i + 1)? + 1;
        }
        if i >= close {
            break;
        }
        found.push(tokens[i].clone());
        let mut depth = 0;
        while i < close && (tokens[i] != "," || depth != 0) {
            match tokens[i].as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        i += 1;
    }
    Some(found)
}

// ---- the authorizer ----

fn check_authorizer(ws: &Workspace) -> Result<Vec<String>> {
    let mut broken = only_the_authorizer_links_cedar(ws)?;
    let mir = authorizer_mir(ws)?;
    let calls = calls_in(&mir);
    if calls.is_empty() {
        return Err("the authorizer's MIR holds no call, so this read nothing".to_string());
    }
    for must in MUST_CALL {
        if !calls.iter().any(|call| without_generics(call).ends_with(must)) {
            broken.push(format!("{POLICY_CRATE} never calls {must}, so Cedar is not what decides"));
        }
    }
    let mut reads = 0;
    for call in &calls {
        if call.ends_with(THE_ONE_READ) {
            reads += 1;
            continue;
        }
        let path = without_generics(call);
        // `from_str` is `FromStr`, as the last of a path: `from_string` only wraps what it is given.
        if READS_TEXT.iter().any(|word| path.contains(word)) || path.ends_with("::from_str") {
            broken.push(format!("{POLICY_CRATE} calls {call}, which reads text on a serve path"));
        }
    }
    if reads > 1 {
        broken.push(format!("{POLICY_CRATE} reads a type's name in {reads} places, and may in one"));
    }
    Ok(broken)
}

/// What each call in this MIR calls, generics and all. A call is the one statement that ends in where it returns.
fn calls_in(mir: &str) -> Vec<String> {
    let mut calls = Vec::new();
    for line in mir.lines() {
        let line = line.trim();
        if !line.contains(" -> [return:") && !line.contains(" -> unwind") {
            continue;
        }
        let Some((_, right)) = line.split_once(" = ") else {
            continue;
        };
        if let Some(callee) = callee_of(right) {
            calls.push(callee.to_string());
        }
    }
    calls
}

/// The callee: what comes before the arguments' bracket, past any generics.
fn callee_of(right: &str) -> Option<&str> {
    let mut angle = 0_i32;
    let bytes = right.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'<' => angle += 1,
            b'>' if at > 0 && bytes[at - 1] != b'-' => angle -= 1,
            b'(' if angle <= 0 => return Some(&right[..at]),
            _ => {}
        }
    }
    None
}

/// A path with each `::<...>` taken out, which leaves `<T as Trait>::f` as it is.
fn without_generics(path: &str) -> String {
    let mut out = String::new();
    let bytes = path.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if path[at..].starts_with("::<") {
            let mut depth = 0_i32;
            let mut end = at + 2;
            while end < bytes.len() {
                match bytes[end] {
                    b'<' => depth += 1,
                    b'>' if bytes[end - 1] != b'-' => depth -= 1,
                    _ => {}
                }
                end += 1;
                if depth == 0 {
                    break;
                }
            }
            at = end;
            continue;
        }
        out.push(char::from(bytes[at]));
        at += 1;
    }
    out
}

fn only_the_authorizer_links_cedar(ws: &Workspace) -> Result<Vec<String>> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let metadata = Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))?;
    let mut broken = Vec::new();
    for package in metadata.get("packages").arr() {
        let name = package.get("name").str().unwrap_or_default();
        for dep in package.get("dependencies").arr() {
            let dep = dep.get("name").str().unwrap_or_default();
            if dep.starts_with(CEDAR_PACKAGE) && name != POLICY_CRATE {
                broken.push(format!("{name} depends on {dep}, and only {POLICY_CRATE} may evaluate policy"));
            }
        }
    }
    Ok(broken)
}

/// The authorizer's MIR, as the compiler wrote it for this tree.
fn authorizer_mir(ws: &Workspace) -> Result<String> {
    let out = Command::new("cargo")
        .args(["build", "--locked", "--message-format=json", "-p", POLICY_CRATE])
        .env("RUSTC_WORKSPACE_WRAPPER", ws.root.join(WITH_MIR))
        .env("CARGO_TARGET_DIR", mir_target(&ws.root))
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !out.status.success() {
        return Err(format!("building {POLICY_CRATE} for its MIR: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let egress_dir = ws
        .crates
        .iter()
        .find(|krate| krate.name == POLICY_CRATE)
        .map(|krate| krate.dir.clone())
        .ok_or_else(|| format!("{POLICY_CRATE} is not in the workspace"))?;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else {
            continue;
        };
        if message.get("reason").str() != Some("compiler-artifact") {
            continue;
        }
        let manifest = PathBuf::from(message.get("manifest_path").str().unwrap_or_default());
        if real_path(manifest.parent().unwrap_or(Path::new("."))) != egress_dir {
            continue;
        }
        for file in message.get("filenames").arr().iter().filter_map(Json::str) {
            let file = Path::new(file);
            let stem = file.file_stem().unwrap_or_default().to_string_lossy();
            let mir = file.with_file_name(format!("{}.mir", stem.strip_prefix("lib").unwrap_or(&stem)));
            if mir.is_file() {
                return fs::read_to_string(&mir).map_err(|e| format!("{}: {e}", mir.display()));
            }
        }
    }
    Err(format!("no MIR was written for {POLICY_CRATE}"))
}

/// A build through `rustc-with-mir` writes MIR beside what it compiles, so it is a build with a compiler of its own:
/// it goes to a directory of its own, never the target or build directory the other builds of this tree share, so
/// it rebuilds nothing another check reads and nothing rebuilds what it reads.
fn mir_target(root: &std::path::Path) -> std::path::PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), std::path::PathBuf::from);
    root.join(target).join("mir")
}
