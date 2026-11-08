//! `checks/49-ir-vocabulary`, first half (S-IR-04, S-IR-06): a lint over the parsed program.
//!
//! The IR's kinds and value types are closed, and a new one is a SPEC change. So is what the closed
//! input schema holds. These lists are SPEC's, kept here because a change to `checks/` needs Sesh's
//! words, which is what a SPEC change needs. Past the lists, no code in a kernel crate may read these
//! types with a catch-all arm, since that is how a new kind would pass unchecked (v1: "A rule it cannot
//! check still counts as a pass").
//!
//! The operator lists hold the starting set until the Temper library's normative file lands with the
//! parser (S-IR-02). That file, once it is in the tree, is the list to hold them to.
//!
//! What this can't see: dispatch written as `if` and `==`, which the fixtures run against instead, and
//! a type renamed by a `type` alias.
//!
//! The script builds this file alone, as a program.

use std::collections::BTreeSet;
use std::process::ExitCode;

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::{Result, finish, scans, workspace};

const IR_CRATE: &str = "temper-ir";
const SKIN_CRATE: &str = "temper-quint";

/// Every closed enum, with exactly the variants it may have.
const CLOSED_ENUMS: [(&str, &[&str]); 25] = [
    (
        "Kind",
        &[
            "Record",
            "Action",
            "Rule",
            "Timer",
            "Message",
            "Door",
            "ModuleContract",
            "Converter",
            "Policy",
            "PrincipalAndCause",
        ],
    ),
    (
        "ProofMethod",
        &[
            "LoaderKindAndMarkChecks",
            "StepObligationsVacuityWitnessAndTemplate",
            "ExploreThenCheckedProof",
            "SeparateLaterMove",
            "SeparateLaterMoveAsDoor",
            "LoaderMarkChecksWithOutcomesAsInputs",
            "VerusAgainstGeneratedSpecification",
            "ObligationOverOldAndNewIrAndStepRun",
            "CedarDifferentialAndRaisingProof",
            "StepTypesOnlyTheKernelBuilds",
        ],
    ),
    (
        "Type",
        &[
            "Bool",
            "Int",
            "Text",
            "Time",
            "Milliseconds",
            "Blob",
            "Record",
            "List",
            "Set",
            "Map",
            "Sum",
            "Id",
            "ForeignId",
            "User",
            "Principal",
        ],
    ),
    (
        "Value",
        &[
            "Bool",
            "Int",
            "Text",
            "Time",
            "Milliseconds",
            "Blob",
            "Record",
            "List",
            "Set",
            "Map",
            "Sum",
            "Id",
            "ForeignId",
            "User",
            "Principal",
        ],
    ),
    (
        "Expr",
        &[
            "Literal",
            "Bound",
            "This",
            "Table",
            "NextTable",
            "Input",
            "Context",
            "CausedBy",
            "CallerIs",
            "Field",
            "Stamp",
            "Unary",
            "Binary",
            "Many",
            "If",
            "MakeRecord",
            "With",
            "MakeMap",
            "Put",
            "Variant",
            "Match",
            "Bind",
            "Fold",
            "Format",
            "CronNext",
        ],
    ),
    ("Context", &["Now", "Principal", "ActingFor"]),
    (
        "UnaryOp",
        &["Not", "Negate", "Size", "Length", "Head", "Tail", "Keys", "PersonOf"],
    ),
    (
        "BinaryOp",
        &[
            "Implies",
            "Iff",
            "Equal",
            "NotEqual",
            "Add",
            "Subtract",
            "Multiply",
            "Divide",
            "Remainder",
            "Less",
            "LessOrEqual",
            "Greater",
            "GreaterOrEqual",
            "TimePlus",
            "TimeBetween",
            "Contains",
            "Union",
            "Intersection",
            "Difference",
            "IsSubset",
            "Append",
            "Concat",
            "At",
            "Get",
            "ChildId",
        ],
    ),
    ("ManyOp", &["And", "Or", "MakeSet", "MakeList"]),
    ("BindOp", &["ForAll", "Exists", "Filter", "Transform"]),
    ("Sources", &["Absent", "Statuses"]),
    ("Effect", &["Set", "Spawn"]),
    ("Target", &["This", "Child"]),
    (
        "FollowOn",
        &[
            "Intent",
            "Message",
            "ToOtherApp",
            "ArmTimer",
            "CancelTimer",
            "OutsideCall",
            "ModuleCall",
            "Grant",
        ],
    ),
    ("RuleForm", &["SingleRecord", "CrossRecord", "Liveness", "Step"]),
    ("TimerWhen", &["Wait", "Cron"]),
    ("Door", &["Route", "KeyHandle", "Destination"]),
    ("Reach", &["Endpoint", "ConnectionService"]),
    (
        "StreamDecoder",
        &["TextDeltasInServerSentEvents", "TextDeltasInNewlineDelimitedJson"],
    ),
    ("ModuleForm", &["Pure", "Calling"]),
    (
        "CallerKind",
        &["Person", "AgentForPerson", "App", "Platform", "Anonymous"],
    ),
    (
        "Cause",
        &[
            "Request",
            "TimerFire",
            "IntentDelivery",
            "Message",
            "ModuleAnswer",
            "EffectAnswer",
        ],
    ),
    ("InputSource", &["Caller", "Server"]),
    (
        "ServerSource",
        &["Principal", "ActingFor", "CommitTime", "Spec", "StoredBytes"],
    ),
    (
        "BundleLimit",
        &["ModuleFuel", "ModuleMemory", "ModuleCalls", "ChainBound", "BlobSize"],
    ),
];

/// The enums code must read whole, since each is what a tool has to treat case by case. `Value` is
/// left out: a function of two values refuses a pair it has no meaning for, and the type says which.
const NO_CATCH_ALL: [&str; 16] = [
    "Kind",
    "ProofMethod",
    "Type",
    "Expr",
    "UnaryOp",
    "BinaryOp",
    "ManyOp",
    "BindOp",
    "Sources",
    "Effect",
    "FollowOn",
    "RuleForm",
    "TimerWhen",
    "Door",
    "Reach",
    "InputSource",
];

/// Every closed struct, with exactly the fields it may have: one app's lists, one row of the transition
/// table, and what a request and the kernel's values reach a move through.
const CLOSED_STRUCTS: [(&str, &[&str]); 6] = [
    (
        "App",
        &[
            "records",
            "actions",
            "rules",
            "timers",
            "imports",
            "doors",
            "module_contracts",
            "converters",
            "policy",
            "limits",
        ],
    ),
    (
        "Action",
        &[
            "name",
            "record",
            "sources",
            "input",
            "guard",
            "effects",
            "follow_ons",
            "published",
        ],
    ),
    ("InputSchema", &["keys"]),
    ("InputKey", &["name", "ty", "source"]),
    ("CheckedInput", &["values"]),
    ("ServerValues", &["principal", "commit_time", "stored_bytes"]),
];

/// What a host function or a callback would be written with. An expression is data all the way down.
const HOST_CODE: [&str; 4] = ["dyn", "Fn", "FnMut", "FnOnce"];
/// A map no schema closes: its keys are any text.
const TEXT_KEYED: [&str; 2] = ["BTreeMap", "HashMap"];

fn main() -> ExitCode {
    finish("ir-vocabulary", check())
}

fn check() -> Result<Vec<String>> {
    let workspace = workspace()?;
    let root = &workspace.root;
    let mut broken = Vec::new();
    let mut scanned_ir = false;
    for member in workspace.crates.iter().filter(|member| member.is_kernel()) {
        let files = scans(root, &member.dir);
        for (file, scan) in &files {
            let found = catch_alls(&scan.tokens).into_iter().chain(hidden_names(&scan.tokens));
            broken.extend(found.map(|line| format!("{file}: {line}")));
        }
        if member.name == SKIN_CRATE {
            for (file, scan) in &files {
                broken.extend(
                    built_by_the_skin(&scan.tokens)
                        .into_iter()
                        .map(|line| format!("{file}: {line}")),
                );
            }
        }
        if member.name == IR_CRATE {
            scanned_ir = true;
            let tokens: Vec<(&str, &[String])> = files
                .iter()
                .map(|(file, scan)| (file.as_str(), scan.tokens.as_slice()))
                .collect();
            broken.extend(closed_lists(&tokens));
            for (file, scan) in &files {
                broken.extend(
                    ir_holds_only_data(&scan.tokens)
                        .into_iter()
                        .map(|line| format!("{file}: {line}")),
                );
            }
        }
    }
    if !scanned_ir {
        return Err(format!(
            "{IR_CRATE} is not in the workspace, so there is nothing to read"
        ));
    }
    Ok(broken)
}

// ---- the closed lists ----

fn closed_lists(files: &[(&str, &[String])]) -> Vec<String> {
    let mut broken = Vec::new();
    for (name, expected) in CLOSED_ENUMS {
        match definition(files, "enum", name) {
            Ok((tokens, at)) => broken.extend(differs(name, "variant", expected, &enum_variants(tokens, at))),
            Err(why) => broken.push(why),
        }
    }
    for (name, expected) in CLOSED_STRUCTS {
        match definition(files, "struct", name) {
            Ok((tokens, at)) => broken.extend(differs(name, "field", expected, &struct_fields(tokens, at))),
            Err(why) => broken.push(why),
        }
    }
    broken
}

/// The one place a type is defined, and where its keyword is.
fn definition<'a>(
    files: &[(&str, &'a [String])],
    keyword: &str,
    name: &str,
) -> std::result::Result<(&'a [String], usize), String> {
    let mut found = Vec::new();
    for (_, tokens) in files {
        for at in 0..tokens.len().saturating_sub(1) {
            if tokens[at] == keyword && tokens[at + 1] == name {
                found.push((*tokens, at));
            }
        }
    }
    match found[..] {
        [one] => Ok(one),
        [] => Err(format!("{IR_CRATE} does not define the {keyword} {name} SPEC needs")),
        _ => Err(format!("{IR_CRATE} defines the {keyword} {name} twice")),
    }
}

fn differs(name: &str, what: &str, expected: &[&str], found: &[String]) -> Vec<String> {
    let expected_set: BTreeSet<&str> = expected.iter().copied().collect();
    let found_set: BTreeSet<&str> = found.iter().map(String::as_str).collect();
    let mut broken = Vec::new();
    for extra in found_set.difference(&expected_set) {
        broken.push(format!(
            "{name} has the {what} {extra}, which SPEC does not list: a new one is a SPEC change"
        ));
    }
    for missing in expected_set.difference(&found_set) {
        broken.push(format!("{name} has no {what} {missing}, which SPEC lists"));
    }
    broken
}

/// The bracket that closes the one at `open`.
fn closer(tokens: &[String], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        match token.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Past any attributes starting at `i`.
fn past_attributes(tokens: &[String], mut i: usize) -> usize {
    while tokens.get(i).is_some_and(|token| token == "#") {
        match closer(tokens, i + 1) {
            Some(close) => i = close + 1,
            None => return tokens.len(),
        }
    }
    i
}

/// The body of the type whose keyword is at `at`: past its name and generics, to its closing brace.
fn body(tokens: &[String], at: usize) -> Option<(usize, usize)> {
    let open = (at..tokens.len()).find(|&i| matches!(tokens[i].as_str(), "{" | ";" | "("))?;
    if tokens[open] != "{" {
        return None;
    }
    Some((open, closer(tokens, open)?))
}

fn enum_variants(tokens: &[String], at: usize) -> Vec<String> {
    let Some((open, close)) = body(tokens, at) else {
        return Vec::new();
    };
    let mut variants = Vec::new();
    let mut i = open + 1;
    while i < close {
        i = past_attributes(tokens, i);
        if i >= close {
            break;
        }
        variants.push(tokens[i].clone());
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
    variants
}

fn struct_fields(tokens: &[String], at: usize) -> Vec<String> {
    let Some((open, close)) = body(tokens, at) else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    let mut i = open + 1;
    while i < close {
        i = past_attributes(tokens, i);
        if tokens.get(i).is_some_and(|token| token == "pub") {
            i += 1;
            if tokens.get(i).is_some_and(|token| token == "(") {
                i = closer(tokens, i).map_or(close, |close_of_pub| close_of_pub + 1);
            }
        }
        if i >= close {
            break;
        }
        fields.push(tokens[i].clone());
        let mut depth = 0;
        while i < close && (tokens[i] != "," || depth != 0) {
            match tokens[i].as_str() {
                ">" if tokens[i - 1] == "-" => {}
                "<" | "(" | "[" | "{" => depth += 1,
                ">" | ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        i += 1;
    }
    fields
}

// ---- what the IR may hold ----

fn ir_holds_only_data(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let token = token.as_str();
        if token == "non_exhaustive" {
            found.push("#[non_exhaustive] leaves a closed list open to whoever reads it".to_string());
        }
        if HOST_CODE.contains(&token) {
            found.push(format!(
                "{token} would let host-language code sit in the IR: an expression is data"
            ));
        }
        if token == "fn" && word(i + 1) == "(" {
            found.push(
                "a function pointer would let host-language code sit in the IR: an expression is data".to_string(),
            );
        }
        if TEXT_KEYED.contains(&token) && word(i + 1) == "<" && word(i + 2) == "String" {
            found.push(format!(
                "{token}<String, ...> holds keys no schema closes, which is how an undeclared key reaches a move"
            ));
        }
    }
    found
}

/// A skin turns an author's text into IR, so it names neither of what only the kernel builds.
fn built_by_the_skin(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if matches!(token.as_str(), "Principal" | "Cause") && word(i + 1) == "::" {
            found.push(format!("{token}:: in a skin: only the kernel builds a {token}"));
        }
    }
    found
}

// ---- catch-alls ----

/// A `use` that hides a closed enum's name, so that its arms no longer say whose they are.
fn hidden_names(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    let mut in_use = false;
    for (i, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "use" => in_use = true,
            ";" => in_use = false,
            name if in_use && NO_CATCH_ALL.contains(&name) => {
                let is_glob = word(i + 1) == "::" && word(i + 2) == "*";
                let is_grouped = word(i + 1) == "::" && word(i + 2) == "{";
                if is_glob || is_grouped || word(i + 1) == "as" {
                    found.push(format!(
                        "this use hides whose arms name {name}, which code must read whole: write {name}:: in each"
                    ));
                }
            }
            _ => {}
        }
    }
    found
}

/// Which type `Self` is at each token, from the `impl` blocks around it.
fn self_types(tokens: &[String]) -> Vec<Option<String>> {
    let mut types = vec![None; tokens.len()];
    for (i, token) in tokens.iter().enumerate() {
        let before = i.checked_sub(1).map_or("", |j| tokens[j].as_str());
        if token != "impl" || !matches!(before, "" | "}" | ";" | "]" | "{" | "unsafe") {
            continue;
        }
        let Some(open) = (i..tokens.len()).find(|&j| tokens[j] == "{") else {
            continue;
        };
        let header = &tokens[i + 1..open];
        let header = header.split(|word| word == "where").next().unwrap_or_default();
        let mut depth = 0;
        let mut last = None;
        for (at, word) in header.iter().enumerate() {
            match word.as_str() {
                ">" if at > 0 && header[at - 1] == "-" => {}
                "<" => depth += 1,
                ">" => depth -= 1,
                _ if depth == 0 && word.starts_with(|c: char| c.is_alphabetic()) && word != "for" => {
                    last = Some(word.clone());
                }
                _ => {}
            }
        }
        if let Some(close) = closer(tokens, open) {
            types[open..=close].fill(last);
        }
    }
    types
}

/// One arm of a `match`: its pattern's tokens, up to any guard.
struct Arm {
    start: usize,
    end: usize,
    guarded: bool,
}

fn arms(tokens: &[String], open: usize, close: usize) -> Vec<Arm> {
    let mut arms = Vec::new();
    let mut i = open + 1;
    while i < close {
        i = past_attributes(tokens, i);
        if i >= close {
            break;
        }
        let start = i;
        let mut depth = 0;
        let mut guard = None;
        while i < close {
            match tokens[i].as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "if" if depth == 0 && guard.is_none() => guard = Some(i),
                "=" if depth == 0 && tokens[i + 1] == ">" => break,
                _ => {}
            }
            i += 1;
        }
        arms.push(Arm {
            start,
            end: guard.unwrap_or(i),
            guarded: guard.is_some(),
        });
        // The arm's body: a block, which may end the arm with no comma, or an expression up to one.
        i += 2;
        if tokens.get(i).is_some_and(|token| token == "{") {
            let Some(end) = closer(tokens, i) else { break };
            i = end + 1;
            let goes_on = tokens.get(i).is_some_and(|token| matches!(token.as_str(), "." | "?"));
            if !goes_on {
                if tokens.get(i).is_some_and(|token| token == ",") {
                    i += 1;
                }
                continue;
            }
        }
        depth = 0;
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
    arms
}

/// A `match` whose arms name a closed enum and which also has an arm that takes whatever is left.
fn catch_alls(tokens: &[String]) -> Vec<String> {
    let self_type = self_types(tokens);
    let mut found = Vec::new();
    for at in 0..tokens.len() {
        if tokens[at] != "match" {
            continue;
        }
        let mut depth = 0;
        let mut open = None;
        for i in at + 1..tokens.len() {
            match tokens[i].as_str() {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                "{" if depth == 0 => {
                    open = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let Some(open) = open else { continue };
        let Some(close) = closer(tokens, open) else { continue };
        let arms = arms(tokens, open, close);
        let named = arms.iter().find_map(|arm| names_closed_enum(tokens, arm, &self_type));
        let catches_all = arms.iter().any(|arm| {
            let pattern = &tokens[arm.start..arm.end];
            let plain = pattern.first().map(String::as_str);
            let is_binding = plain.is_some_and(|word| word == "_" || word.starts_with(|c: char| c.is_lowercase()));
            !arm.guarded && pattern.len() == 1 && is_binding
        });
        if let (Some(name), true) = (named, catches_all) {
            found.push(format!(
                "a match on {name} has a catch-all arm, so a new case would pass it unchecked: name every case"
            ));
        }
    }
    found
}

/// The closed enum a pattern names, at its top or under the one wrapper that keeps it there.
fn names_closed_enum(tokens: &[String], arm: &Arm, self_type: &[Option<String>]) -> Option<String> {
    let pattern = &tokens[arm.start..arm.end];
    let wrapped = pattern
        .first()
        .is_some_and(|first| matches!(first.as_str(), "Some" | "Ok" | "Err"));
    let allowed_depth = if wrapped { 1 } else { 0 };
    let mut depth = 0;
    for (at, word) in pattern.iter().enumerate() {
        match word.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            name if depth <= allowed_depth && pattern.get(at + 1).is_some_and(|next| next == "::") => {
                let resolved = if name == "Self" {
                    self_type[arm.start + at].as_deref()
                } else {
                    Some(name)
                };
                if let Some(resolved) = resolved.filter(|resolved| NO_CATCH_ALL.contains(resolved)) {
                    return Some(resolved.to_string());
                }
            }
            _ => {}
        }
    }
    None
}
