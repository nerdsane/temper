//! `checks/49-ir-vocabulary`, first half (S-IR-04, S-IR-06): a lint over the parsed program.
//!
//! The IR's kinds and value types are closed, and a new one is a SPEC change. So is what the closed
//! input schema holds. These lists are SPEC's, kept here because a change to `checks/` needs Sesh's
//! words, which is what a SPEC change needs. Past the lists, no code in a kernel crate may read these
//! types with a catch-all arm, or a `let`'s or an `if let`'s `else`, or an `if` on `==` or `matches!` with
//! an `else`, since that is how a new kind would pass unchecked (v1: "A rule it cannot check still counts
//! as a pass").
//!
//! An action's input reaches a move only as a `CheckedInput`, and S-IR-06 rests on `check_request` being
//! the only thing that builds one, so nothing else may: no other constructor, no `pub` on its field, no
//! literal of it anywhere else, and nothing that changes one after it is built.
//!
//! The expression operators are not this file's to list. The Temper library's normative file is
//! (S-IR-02), through `crates/temper-quint/src/closed.rs`, which `checks/49-quint-skin` holds to it. Here
//! each operator it lists has the one form it lowers to, so an operator the library gains, or an IR form
//! it does not reach, fails this.
//!
//! What this can't see: an `if let`, an `if` on `==` or a `matches!` with no `else`, none of which says
//! what happens to the rest, a type renamed by a `type` alias, and a tuple pattern with `..` before the
//! item it means, whose later items it counts from the wrong end. A bare name is all it reads, so a type
//! of another crate with one of these names is read as that name, and must be matched whole too. The
//! fixtures run the loader and the request check on every case, so what they do with the rest shows
//! there. What the step does with it shows in `step_fixtures.rs` and `checks/49-rules-on-every-move`. What
//! the checker and the verdict code do with it is theirs to show (`checks/43-small-checker`), and not this.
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
/// Where the library's closed operators are, as code the skin compiles.
const CLOSED_OPERATORS_FILE: &str = "crates/temper-quint/src/closed.rs";

/// Every closed enum, with exactly the variants it may have.
const CLOSED_ENUMS: [(&str, &[&str]); 24] = [
    (
        "Kind",
        &[
            "Record",
            "Action",
            "Rule",
            "Timer",
            "Message",
            "Integration",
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
            "SeparateLaterMoveAsIntegration",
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
            "Bytes",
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
            "Bytes",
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
            // Decision 164 (s): a move's own id, which a make's id reads.
            "OwnId",
            // Decision 191 (j): the record whose message the move takes, which the kernel hands it.
            "Sender",
            "Table",
            "NextTable",
            "Input",
            "Context",
            "CausedBy",
            "CallerIs",
            "AgentKindIs",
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
            "Digest",
            "Calendar",
        ],
    ),
    (
        "CalendarPart",
        &["Year", "Month", "Day", "Hour", "Minute", "Second", "Weekday"],
    ),
    ("Context", &["Now", "Principal", "ActingFor"]),
    ("Sources", &["Absent", "Statuses", "Opening", "Imported"]),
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
            // Decision 146: a make, a follow-on on the status its move leaves, and one on what an optional id holds.
            "Make",
            "WhenLeft",
            "WhenHolds",
        ],
    ),
    (
        "RuleForm",
        // S-IR-04's liveness rule is either over the tables (Liveness) or over each record of one type, read as This
        // (RecordLiveness): both are the one kind SPEC names, liveness, and the second reads one actor (the lead, 12
        // November: phase 1 of the liveness scoping is no SPEC change).
        &["SingleRecord", "CrossRecord", "Liveness", "RecordLiveness", "Step", "Policy"],
    ),
    ("AggregateForm", &["CountOfRecords", "CountWhere", "SumOfField"]),
    ("TimerWhen", &["Wait", "Cron", "WhileIn"]),
    ("Integration", &["Route", "KeyHandle", "Destination", "Mark"]),
    ("WireHint", &["KeepsTextForm", "ShortLivedReply"]),
    ("Reach", &["Endpoint", "ConnectionService"]),
    (
        "StreamDecoder",
        &["TextDeltasInServerSentEvents", "TextDeltasInNewlineDelimitedJson"],
    ),
    ("ModuleForm", &["Pure", "Calling", "Signing", "Verifying"]),
    (
        "CallerKind",
        &["Person", "AgentForPerson", "App", "Platform", "Anonymous", "Hook"],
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
const NO_CATCH_ALL: [&str; 19] = [
    "Kind",
    "ProofMethod",
    "Type",
    "Expr",
    "UnaryOp",
    "BinaryOp",
    "ManyOp",
    "BindOp",
    "CalendarPart",
    "Sources",
    "Effect",
    "FollowOn",
    "RuleForm",
    "AggregateForm",
    "TimerWhen",
    "Integration",
    "WireHint",
    "Reach",
    "InputSource",
];

/// Each operator and form the library lists, and the one thing it lowers to. A word with no `::` is what
/// the skin reads whole, with no operator of the IR's own: a value it computes as it lowers, or a form.
const LIBRARY_OPERATORS: [(&str, &str); 98] = [
    ("and", "ManyOp::And"),
    ("or", "ManyOp::Or"),
    ("not", "UnaryOp::Not"),
    ("implies", "BinaryOp::Implies"),
    ("iff", "BinaryOp::Iff"),
    ("eq", "BinaryOp::Equal"),
    ("neq", "BinaryOp::NotEqual"),
    ("if", "Expr::If"),
    ("match", "Expr::Match"),
    ("iadd", "BinaryOp::Add"),
    ("isub", "BinaryOp::Subtract"),
    ("imul", "BinaryOp::Multiply"),
    ("idiv", "BinaryOp::Divide"),
    ("imod", "BinaryOp::Remainder"),
    ("iuminus", "UnaryOp::Negate"),
    ("ilt", "BinaryOp::Less"),
    ("ilte", "BinaryOp::LessOrEqual"),
    ("igt", "BinaryOp::Greater"),
    ("igte", "BinaryOp::GreaterOrEqual"),
    ("Set", "ManyOp::MakeSet"),
    ("contains", "BinaryOp::Contains"),
    ("in", "BinaryOp::Contains"),
    ("union", "BinaryOp::Union"),
    ("intersect", "BinaryOp::Intersection"),
    ("exclude", "BinaryOp::Difference"),
    ("subseteq", "BinaryOp::IsSubset"),
    ("size", "UnaryOp::Size"),
    ("filter", "BindOp::Filter"),
    ("map", "BindOp::Transform"),
    ("forall", "BindOp::ForAll"),
    ("exists", "BindOp::Exists"),
    ("fold", "Expr::Fold"),
    ("List", "ManyOp::MakeList"),
    ("nth", "BinaryOp::At"),
    ("append", "BinaryOp::Append"),
    ("concat", "BinaryOp::Concat"),
    ("head", "UnaryOp::Head"),
    ("tail", "UnaryOp::Tail"),
    ("length", "UnaryOp::Length"),
    ("select", "BindOp::Filter"),
    ("foldl", "Expr::Fold"),
    ("Map", "Expr::MakeMap"),
    ("keys", "UnaryOp::Keys"),
    ("get", "BinaryOp::Get"),
    ("put", "Expr::Put"),
    ("set", "Expr::Put"),
    ("setBy", "Expr::Put"),
    ("mapBy", "Expr::MakeMap"),
    ("field", "Expr::Field"),
    ("with", "Expr::With"),
    ("after", "BinaryOp::TimePlus"),
    ("between", "BinaryOp::TimeBetween"),
    ("milliseconds", "a literal"),
    ("seconds", "a literal"),
    ("minutes", "a literal"),
    ("hours", "a literal"),
    ("whole_days", "a literal"),
    ("format", "Expr::Format"),
    ("as_text", "a place in a format"),
    ("child_id", "BinaryOp::ChildId"),
    ("person_of", "UnaryOp::PersonOf"),
    ("parent_of", "UnaryOp::ParentOf"),
    ("acting_for", "Expr::Context"),
    ("own_id", "Expr::OwnId"),
    ("sender", "Expr::Sender"),
    // Decisions 174 and 191 (p): a make's id left to the kernel, which the skin reads whole, as no expression.
    ("minted_id", "a make's minted id"),
    ("created_at", "Expr::Stamp"),
    ("updated_at", "Expr::Stamp"),
    ("cron_next", "Expr::CronNext"),
    ("is_person", "Expr::CallerIs"),
    ("is_agent", "Expr::CallerIs"),
    ("is_app", "Expr::CallerIs"),
    ("is_platform", "Expr::CallerIs"),
    ("is_anonymous", "Expr::CallerIs"),
    ("agent_kind_is", "Expr::AgentKindIs"),
    ("by_request", "Expr::CausedBy"),
    ("by_timer", "Expr::CausedBy"),
    ("by_intent", "Expr::CausedBy"),
    ("by_message", "Expr::CausedBy"),
    ("digest", "Expr::Digest"),
    ("utc_year", "Expr::Calendar"),
    ("utc_month", "Expr::Calendar"),
    ("utc_day", "Expr::Calendar"),
    ("utc_hour", "Expr::Calendar"),
    ("utc_minute", "Expr::Calendar"),
    ("utc_second", "Expr::Calendar"),
    ("utc_weekday", "Expr::Calendar"),
    ("by_module_answer", "Expr::CausedBy"),
    ("by_effect_answer", "Expr::CausedBy"),
    ("require", "a guard's link"),
    ("rule", "a rule"),
    ("rule_proved", "a rule"),
    ("step_rule", "a rule"),
    ("leads_to", "a rule"),
    ("leads_to_by", "a rule"),
    ("each_leads_to", "a rule"),
    ("each_leads_to_by", "a rule"),
    ("policy_rule", "a rule"),
];
/// The closed enums whose every variant is an operator the library lists.
const OPERATOR_ENUMS: [&str; 4] = ["UnaryOp", "BinaryOp", "ManyOp", "BindOp"];
/// The names in the skin's lists of what it lowers.
const CLOSED_OPERATOR_LISTS: [&str; 2] = ["OPERATORS", "FORMS"];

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
            "integrations",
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
            "sentence",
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
/// A key's words that make it text, on whatever path.
const TEXT_KEY_WORDS: [&str; 2] = ["String", "str"];
/// What a map outside the IR holds, if it can carry an undeclared key to a move.
const REACHES_A_MOVE: [&str; 2] = ["Value", "Expr"];

fn main() -> ExitCode {
    finish("ir-vocabulary", check())
}

fn check() -> Result<Vec<String>> {
    let workspace = workspace()?;
    let root = &workspace.root;
    let mut broken = rule_reads_each_shape();
    let mut scanned_ir = false;
    for member in workspace.crates.iter().filter(|member| member.is_kernel()) {
        let files = scans(root, &member.dir);
        for (file, scan) in &files {
            let found = catch_alls(&scan.tokens)
                .into_iter()
                .chain(else_catch_alls(&scan.tokens))
                .chain(hidden_names(&scan.tokens))
                .chain(checked_input_built_elsewhere(&scan.tokens))
                .chain(text_keyed_maps(&scan.tokens, member.name == IR_CRATE));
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
            broken.extend(the_one_builder_of_checked_input(&tokens));
            broken.extend(operators_are_the_librarys(root, &tokens)?);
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

/// Holds the library's operators to the IR's: each the library lists lowers to something this file names,
/// each the file names is one the library lists, and each operator of the IR is reached by one.
fn operators_are_the_librarys(root: &std::path::Path, files: &[(&str, &[String])]) -> Result<Vec<String>> {
    let path = root.join(CLOSED_OPERATORS_FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{CLOSED_OPERATORS_FILE}: {e}"))?;
    let listed = closed_names(&reading::source::scan(&text).tokens);
    if listed.is_empty() {
        return Err(format!("{CLOSED_OPERATORS_FILE} lists no closed operator, so there is nothing to read"));
    }
    let mine: BTreeSet<&str> = LIBRARY_OPERATORS.iter().map(|(name, _)| *name).collect();
    let mut broken = Vec::new();
    for name in listed.iter().map(String::as_str).filter(|name| !mine.contains(name)) {
        broken.push(format!(
            "the library lists the operator {name}, which this file does not say the form of"
        ));
    }
    for name in mine.iter().filter(|name| !listed.iter().any(|one| one == *name)) {
        broken.push(format!("this file says the form of {name}, which the library does not list"));
    }
    for op_enum in OPERATOR_ENUMS {
        let reached: Vec<&str> = LIBRARY_OPERATORS
            .iter()
            .filter_map(|(_, form)| form.split_once("::"))
            .filter(|(of, _)| *of == op_enum)
            .map(|(_, variant)| variant)
            .collect();
        match definition(files, "enum", op_enum) {
            Ok((tokens, at)) => broken.extend(differs(op_enum, "variant", &reached, &enum_variants(tokens, at))),
            Err(why) => broken.push(why),
        }
    }
    for (name, form) in LIBRARY_OPERATORS {
        if let Some((of, variant)) = form.split_once("::") {
            let declared = definition(files, "enum", of).map(|(tokens, at)| enum_variants(tokens, at));
            if !declared.is_ok_and(|variants| variants.iter().any(|one| one == variant)) {
                broken.push(format!("{name} lowers to {form}, which the IR does not have"));
            }
        }
    }
    Ok(broken)
}

/// The words in the skin's lists, each quoted as the source writes it.
fn closed_names(tokens: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for list in CLOSED_OPERATOR_LISTS {
        let Some(at) = tokens.windows(2).position(|pair| pair[0] == "const" && pair[1] == list) else {
            continue;
        };
        let Some(equals) = (at..tokens.len()).find(|&i| tokens[i] == "=") else {
            continue;
        };
        let Some(close) = closer(tokens, equals + 1) else {
            continue;
        };
        found.extend(
            tokens[equals + 1..close]
                .iter()
                .filter_map(|token| token.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')))
                .map(str::to_string),
        );
    }
    found
}

/// A map keyed by text, on whatever path its key type is written. In the IR any such map holds keys no
/// schema closes. Past it, one that holds what a move reads is how an undeclared key would reach one.
fn text_keyed_maps(tokens: &[String], in_the_ir: bool) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        if !TEXT_KEYED.contains(&token.as_str()) || word(at + 1) != "<" {
            continue;
        }
        let end = generics_end(tokens, at + 1);
        let held = &tokens[at + 2..end.saturating_sub(1).max(at + 2)];
        let key_end = {
            let mut depth = 0;
            held.iter()
                .position(|word| {
                    match word.as_str() {
                        "<" | "(" | "[" => depth += 1,
                        ">" | ")" | "]" => depth -= 1,
                        _ => {}
                    }
                    depth == 0 && word == ","
                })
                .unwrap_or(held.len())
        };
        let (key, value) = held.split_at(key_end);
        let text_key = key.iter().any(|word| TEXT_KEY_WORDS.contains(&word.as_str()));
        let reaches_a_move = value.iter().any(|word| REACHES_A_MOVE.contains(&word.as_str()));
        if text_key && (in_the_ir || reaches_a_move) {
            found.push(format!(
                "{token}<{}, ...> holds keys no schema closes, which is how an undeclared key reaches a move",
                key.concat()
            ));
        }
    }
    found
}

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

// ---- what builds a checked input ----

/// What may be derived on a `CheckedInput`: nothing that makes one from anything but another one.
const CHECKED_INPUT_DERIVES: [&str; 4] = ["Clone", "Debug", "PartialEq", "Eq"];

/// The body of the `fn` at `at`, once its name and signature are past: its opening brace, and its closing one.
fn fn_body(tokens: &[String], at: usize) -> Option<(usize, usize)> {
    let mut depth = 0;
    for i in at + 1..tokens.len() {
        match tokens[i].as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            ";" if depth == 0 => return None,
            "{" if depth == 0 => return Some((i, closer(tokens, i)?)),
            _ => {}
        }
    }
    None
}

/// The tokens of the `fn` at `at`'s signature, past its name, up to its body or its `;`.
fn fn_signature(tokens: &[String], at: usize) -> &[String] {
    let mut depth = 0;
    for i in at + 1..tokens.len() {
        match tokens[i].as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            ";" | "{" if depth == 0 => return &tokens[at + 1..i],
            _ => {}
        }
    }
    &tokens[at + 1..]
}

/// Everything in one file that builds a `CheckedInput`, or changes one, past `check_request`: a literal, a function
/// of it that gives one back, and a function of it that takes itself to change. Its derives and its field are
/// `the_one_builder_of_checked_input`'s to read, in the one place it is defined, and the compiler holds a field
/// that is private to its own module.
fn checked_input_built_elsewhere(tokens: &[String]) -> Vec<String> {
    let self_type = self_types(tokens);
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let is_checked_input = |i: usize| self_type[i].as_deref() == Some("CheckedInput");
    // The one function of `InputSchema` that may hold a literal, as far as it goes.
    let the_check = (0..tokens.len()).find(|&at| {
        tokens[at] == "fn" && word(at + 1) == "check_request" && self_type[at].as_deref() == Some("InputSchema")
    });
    let allowed = the_check.and_then(|at| fn_body(tokens, at));
    let mut found = Vec::new();
    for at in 0..tokens.len() {
        let before = at.checked_sub(1).map_or("", |i| tokens[i].as_str());
        let literal = (tokens[at] == "CheckedInput" && word(at + 1) == "{" && !matches!(before, "struct" | "impl" | "for"))
            || (tokens[at] == "Self" && word(at + 1) == "{" && is_checked_input(at));
        if literal && !allowed.is_some_and(|(open, close)| open < at && at < close) {
            found.push("a CheckedInput literal outside check_request: only the schema's own check builds one".to_string());
        }
        if tokens[at] == "fn" && is_checked_input(at) {
            let name = word(at + 1);
            let signature = fn_signature(tokens, at);
            let gives_back = signature
                .windows(2)
                .position(|pair| pair[0] == "-" && pair[1] == ">")
                .is_some_and(|arrow| {
                    signature[arrow..]
                        .iter()
                        .any(|one| one == "Self" || one == "CheckedInput")
                });
            if gives_back {
                found.push(format!(
                    "CheckedInput::{name} gives back a CheckedInput: only check_request builds one"
                ));
            }
            if signature.windows(2).any(|pair| pair[0] == "mut" && pair[1] == "self") {
                found.push(format!(
                    "CheckedInput::{name} changes what its schema checked: a CheckedInput is only read"
                ));
            }
        }
    }
    found
}

/// The one place `CheckedInput` is defined, which must be closed, and the one function that builds it.
fn the_one_builder_of_checked_input(files: &[(&str, &[String])]) -> Vec<String> {
    let mut broken = Vec::new();
    match definition(files, "struct", "CheckedInput") {
        Ok((tokens, at)) => broken.extend(checked_input_definition(tokens, at)),
        Err(why) => broken.push(why),
    }
    let builds = |tokens: &[String]| {
        let self_type = self_types(tokens);
        (0..tokens.len()).any(|at| {
            tokens[at] == "fn"
                && tokens.get(at + 1).is_some_and(|name| name == "check_request")
                && self_type[at].as_deref() == Some("InputSchema")
                && fn_signature(tokens, at).iter().any(|one| one == "CheckedInput")
        })
    };
    if !files.iter().any(|(_, tokens)| builds(tokens)) {
        broken.push("InputSchema::check_request does not give back a CheckedInput, which S-IR-06 rests on".to_string());
    }
    broken
}

/// What the `struct CheckedInput` at `at` says: no field anyone else can name, and no derive that builds one.
fn checked_input_definition(tokens: &[String], at: usize) -> Vec<String> {
    let mut broken = Vec::new();
    let opens = (at..tokens.len()).find(|&i| matches!(tokens[i].as_str(), "{" | "(" | ";"));
    let close = opens.and_then(|open| closer(tokens, open));
    if let (Some(open), Some(close)) = (opens, close)
        && tokens[open + 1..close].iter().any(|token| token == "pub")
    {
        broken.push("CheckedInput has a pub field: anyone could write its values".to_string());
    }
    // Back past any `pub` and every attribute above the definition.
    let mut i = at;
    if i > 0 && tokens[i - 1] == "pub" {
        i -= 1;
    }
    while i > 0 && tokens[i - 1] == "]" {
        let mut depth = 0;
        let mut start = i - 1;
        loop {
            match tokens[start].as_str() {
                "]" => depth += 1,
                "[" => depth -= 1,
                _ => {}
            }
            if depth == 0 || start == 0 {
                break;
            }
            start -= 1;
        }
        let attribute = &tokens[start..i];
        if attribute.get(1).is_some_and(|word| word == "derive") {
            for derived in attribute[2..].iter().filter(|word| word.starts_with(|c: char| c.is_alphabetic())) {
                if !CHECKED_INPUT_DERIVES.contains(&derived.as_str()) {
                    broken.push(format!("CheckedInput derives {derived}, which builds one past check_request"));
                }
            }
        }
        i = start.saturating_sub(1);
    }
    broken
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
        i = arm_body_end(tokens, i, close) + 1;
    }
    arms
}

/// The comma that ends an arm's body, or where the match closes. A comma inside a bracket, a type's
/// generics or a closure's parameters is not it.
fn arm_body_end(tokens: &[String], start: usize, close: usize) -> usize {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut i = start;
    let mut depth = 0;
    while i < close && (tokens[i] != "," || depth != 0) {
        match tokens[i].as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "::" if word(i + 1) == "<" => {
                i = generics_end(tokens, i + 1);
                continue;
            }
            "as" => {
                i = past_type_path(tokens, i + 1);
                continue;
            }
            "<" if i == start || matches!(word(i - 1), "(" | "[" | "{" | "," | "&" | "=" | ">") => {
                i = generics_end(tokens, i);
                continue;
            }
            "|" if word(i + 1) != "|" && starts_a_closure(word(i.wrapping_sub(1)), i == start) => {
                i = closure_parameters_end(tokens, i, close);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

/// Past the `<...>` that opens at `open`. An arrow's `>` closes nothing.
fn generics_end(tokens: &[String], open: usize) -> usize {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        match token.as_str() {
            ">" if i > 0 && matches!(tokens[i - 1].as_str(), "-" | "=") => {}
            "<" => depth += 1,
            ">" => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            ";" | "{" | "}" => return i,
            _ => {}
        }
    }
    tokens.len()
}

/// Past a type's path and generics, as a cast writes it.
fn past_type_path(tokens: &[String], start: usize) -> usize {
    let mut i = start;
    while i < tokens.len() {
        match tokens[i].as_str() {
            "&" | "::" | "mut" => i += 1,
            "<" => i = generics_end(tokens, i),
            word if word.starts_with(|c: char| c.is_alphanumeric() || c == '_') => i += 1,
            _ => break,
        }
        if !tokens.get(i).is_some_and(|next| matches!(next.as_str(), "::" | "<")) {
            break;
        }
    }
    i
}

/// A `|` that opens a closure's parameters follows no value, so an `or` of two values does not open one.
fn starts_a_closure(before: &str, at_the_start: bool) -> bool {
    at_the_start || matches!(before, "(" | "[" | "{" | "," | "=" | ">" | "move" | "&" | "return")
}

fn closure_parameters_end(tokens: &[String], open: usize, close: usize) -> usize {
    let mut depth = 0;
    for i in open + 1..close {
        match tokens[i].as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "|" if depth == 0 => return i + 1,
            _ => {}
        }
    }
    close
}

/// A `match` whose arms name a closed enum in some place of the pattern, and which also has an arm that
/// takes whatever is left in that place: the whole pattern, a tuple's item or a wrapper's content.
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
        let mut named: Vec<(Place, String)> = Vec::new();
        let mut takes_all: Vec<Place> = Vec::new();
        for arm in arms(tokens, open, close) {
            let mut reading = Reading {
                tokens,
                self_type: &self_type,
                named: Vec::new(),
                takes_all: Vec::new(),
            };
            reading.pattern(arm.start, arm.end, &Vec::new());
            named.extend(reading.named);
            if !arm.guarded {
                takes_all.extend(reading.takes_all);
            }
        }
        let caught = named
            .iter()
            .find(|(place, _)| takes_all.iter().any(|all| place.starts_with(all)));
        if let Some((_, name)) = caught {
            found.push(format!(
                "a match on {name} has a catch-all arm, so a new case would pass it unchecked: name every case"
            ));
        }
    }
    found
}

/// A `let` or an `if let` whose pattern names a closed enum, with an `else`: that `else` takes all the rest
/// at once, as a catch-all arm does. And an `if` on `==`, `!=` or `matches!` with a closed enum's case, with an
/// `else`.
fn else_catch_alls(tokens: &[String]) -> Vec<String> {
    let self_type = self_types(tokens);
    let mut found = Vec::new();
    for at in 0..tokens.len() {
        let name = match tokens[at].as_str() {
            "let" => pattern_with_an_else(tokens, &self_type, at),
            "if" => comparison_with_an_else(tokens, &self_type, at)
                .or_else(|| matches_with_an_else(tokens, &self_type, at)),
            _ => None,
        };
        if let Some(name) = name {
            found.push(format!(
                "an else on {name} takes every other case, so a new case would pass it unchecked: \
                 match it and name each"
            ));
        }
    }
    found
}

/// The closed enum this `let`'s pattern names, if the `let` has an `else`.
fn pattern_with_an_else(tokens: &[String], self_type: &[Option<String>], at: usize) -> Option<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut depth = 0;
    let mut pattern_end = None;
    let mut equals = None;
    for i in at + 1..tokens.len() {
        match tokens[i].as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            ";" if depth == 0 => return None,
            ":" if depth == 0 && pattern_end.is_none() => pattern_end = Some(i),
            "=" if depth == 0 && !matches!(word(i + 1), "=" | ">") => {
                equals = Some(i);
                break;
            }
            _ => {}
        }
    }
    let equals = equals?;
    let mut reading = Reading {
        tokens,
        self_type,
        named: Vec::new(),
        takes_all: Vec::new(),
    };
    reading.pattern(at + 1, pattern_end.unwrap_or(equals), &Vec::new());
    let (_, name) = reading.named.into_iter().next()?;
    let in_a_condition = at > 0 && matches!(tokens[at - 1].as_str(), "if" | "&" | "while");
    let has_else = if in_a_condition {
        block_then_else(tokens, equals + 1)
    } else {
        let_has_else(tokens, equals + 1)
    };
    has_else.then_some(name)
}

/// Whether the `{` that ends a condition from here opens a block with an `else` after it.
fn block_then_else(tokens: &[String], start: usize) -> bool {
    let mut depth = 0;
    for i in start..tokens.len() {
        match tokens[i].as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            "{" if depth == 0 => {
                return closer(tokens, i).is_some_and(|close| tokens.get(close + 1).is_some_and(|next| next == "else"));
            }
            ";" if depth == 0 => return false,
            _ => {}
        }
    }
    false
}

/// Whether a plain `let`'s value, from here, ends in an `else` that is the `let`'s own.
fn let_has_else(tokens: &[String], start: usize) -> bool {
    let mut depth = 0;
    let mut open_ifs = 0;
    for token in tokens.iter().skip(start) {
        match token.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "if" if depth == 0 => open_ifs += 1,
            "else" if depth == 0 => {
                if open_ifs == 0 {
                    return true;
                }
                open_ifs -= 1;
            }
            ";" if depth == 0 => return false,
            _ => {}
        }
    }
    false
}

/// The closed enum whose case this `if` compares with, if the `if` has an `else`.
fn comparison_with_an_else(tokens: &[String], self_type: &[Option<String>], at: usize) -> Option<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut depth = 0;
    let mut open = None;
    for i in at + 1..tokens.len() {
        match tokens[i].as_str() {
            "let" if depth == 0 => return None,
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            "{" if depth == 0 => {
                open = Some(i);
                break;
            }
            _ => {}
        }
    }
    let open = open?;
    if !block_then_else(tokens, at + 1) {
        return None;
    }
    let compares = (at + 1..open).any(|i| word(i + 1) == "=" && matches!(word(i), "=" | "!"));
    if !compares {
        return None;
    }
    (at + 1..open).find_map(|i| {
        if word(i + 1) != "::" {
            return None;
        }
        let resolved = if word(i) == "Self" {
            self_type[i].as_deref()
        } else {
            Some(word(i))
        };
        resolved
            .filter(|resolved| NO_CATCH_ALL.contains(resolved))
            .map(str::to_string)
    })
}

/// The closed enum a `matches!` in this `if`'s condition names, if the `if` has an `else`. A guard's `if` opens no
/// block of its own, so the block after its arrow is not its.
fn matches_with_an_else(tokens: &[String], self_type: &[Option<String>], at: usize) -> Option<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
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
            "=" if depth == 0 && word(i + 1) == ">" => return None,
            ";" if depth == 0 => return None,
            _ => {}
        }
    }
    let open = open?;
    if !block_then_else(tokens, at + 1) {
        return None;
    }
    (at + 1..open)
        .filter(|&i| tokens[i] == "matches" && word(i + 1) == "!" && word(i + 2) == "(")
        .find_map(|i| matched_enum(tokens, self_type, i + 2))
}

/// The closed enum the pattern of the `matches!` whose bracket opens at `open` names: its second argument, up to
/// any guard.
fn matched_enum(tokens: &[String], self_type: &[Option<String>], open: usize) -> Option<String> {
    let close = closer(tokens, open)?;
    let arguments = split_at(tokens, open + 1, close, ",");
    let (from, to) = *arguments.get(1)?;
    let guard = split_at(tokens, from, to, "if");
    let (from, to) = *guard.first()?;
    let mut reading = Reading {
        tokens,
        self_type,
        named: Vec::new(),
        takes_all: Vec::new(),
    };
    reading.pattern(from, to, &Vec::new());
    reading.named.into_iter().next().map(|(_, name)| name)
}

/// Where in a pattern a value is read: the tuple items and wrappers that lead to it.
type Place = Vec<String>;

/// What the arms of one `match` read, place by place.
struct Reading<'a> {
    tokens: &'a [String],
    self_type: &'a [Option<String>],
    named: Vec<(Place, String)>,
    takes_all: Vec<Place>,
}

impl Reading<'_> {
    /// Reads the pattern from `start` up to `end`, which is at this place.
    fn pattern(&mut self, start: usize, end: usize, place: &Place) {
        let tokens = self.tokens;
        let alternatives = split_at(tokens, start, end, "|");
        if alternatives.len() > 1 {
            for (from, to) in alternatives {
                self.pattern(from, to, place);
            }
            return;
        }
        // A reference or a binding mode says nothing about what is read.
        let mut start = start;
        while start < end && matches!(tokens[start].as_str(), "&" | "ref" | "mut") {
            start += 1;
        }
        if start >= end {
            return;
        }
        // A wrapper keeps its content at the top, under a place of its own.
        let first = tokens[start].as_str();
        if matches!(first, "Some" | "Ok" | "Err")
            && tokens.get(start + 1).is_some_and(|next| next == "(")
            && closer(tokens, start + 1) == Some(end - 1)
        {
            let inside = [place.as_slice(), &[first.to_string()]].concat();
            self.pattern(start + 2, end - 1, &inside);
            return;
        }
        // A tuple is several values read at once, each in its own place.
        if matches!(first, "(" | "[") && closer(tokens, start) == Some(end - 1) {
            for (item, (from, to)) in split_at(tokens, start + 1, end - 1, ",").into_iter().enumerate() {
                let inside = [place.as_slice(), &[item.to_string()]].concat();
                self.pattern(from, to, &inside);
            }
            return;
        }
        if end - start == 1 {
            let is_binding =
                first == "_" || (first.starts_with(|c: char| c.is_lowercase()) && !matches!(first, "true" | "false"));
            if is_binding {
                self.takes_all.push(place.clone());
            }
            return;
        }
        if let Some(name) = self.closed_enum(start, end) {
            self.named.push((place.clone(), name));
        }
    }

    /// The closed enum this one value's pattern names, outside anything it holds. What `Foo::Bar(..)`
    /// holds is not read here, since this match is on `Foo`.
    fn closed_enum(&self, start: usize, end: usize) -> Option<String> {
        let tokens = self.tokens;
        let mut depth = 0;
        for at in start..end {
            match tokens[at].as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                name if depth == 0 && tokens.get(at + 1).is_some_and(|next| next == "::") => {
                    let resolved = if name == "Self" {
                        self.self_type[at].as_deref()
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
}

/// The stretches of a pattern between each `separator` outside any bracket.
fn split_at(tokens: &[String], start: usize, end: usize, separator: &str) -> Vec<(usize, usize)> {
    let mut stretches = Vec::new();
    let mut from = start;
    let mut depth = 0;
    let mut at = start;
    while at < end {
        match tokens[at].as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "::" if tokens.get(at + 1).is_some_and(|next| next == "<") => {
                at = generics_end(tokens, at + 1);
                continue;
            }
            word if depth == 0 && word == separator => {
                stretches.push((from, at));
                from = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    stretches.push((from, end));
    stretches
}

// ---- the rule itself ----

/// What the catch-all rule must say of each shape of match, tried on its own text, so that a rule
/// switched off shows up whatever the tree holds today.
const SHAPES: [(&str, bool); 47] = [
    // A `matches!` with an `else` takes the rest as any `else` does. With none it says nothing of them.
    ("if matches!(f, RuleForm::SingleRecord { .. }) { false } else { true }", true),
    ("if !matches!(k, Kind::Record) { a } else { b }", true),
    ("if d && matches!(k, Kind::Record) { a } else { b }", true),
    ("if matches!(k, Kind::Record | Kind::Action) { a } else { b }", true),
    ("if matches!(o, Some(Kind::Record)) { a } else { b }", true),
    ("if matches!(k, Kind::Record if d) { a } else { b }", true),
    ("if matches!(k, Kind::Record) { a } else if d { b }", true),
    ("if d { a } else if matches!(k, Kind::Record) { b } else { c }", true),
    ("if let Some(k) = o && matches!(k, Kind::Record) { a } else { b }", true),
    ("let x = if matches!(k, Kind::Record) { a } else { b };", true),
    ("if matches!(k, Kind::Record) { a }", false),
    ("if matches!(f, Foo::Bar(Kind::Record)) { a } else { b }", false),
    ("match x { y if matches!(k, Kind::Record) => 1, z => if d { a } else { b } }", false),
    // An arm's body that holds a comma outside any bracket ends where that body ends.
    ("match k { Kind::Record => f::<A, B>(), _ => 2 }", true),
    ("match k { Kind::Record => x.collect::<BTreeMap<A, B>>(), other => 2 }", true),
    ("match k { Kind::Record => x as BTreeMap<A, B>, _ => 2 }", true),
    ("match k { Kind::Record => <A as T<B, C>>::f(), _ => 2 }", true),
    ("match k { Kind::Record => |a, b| a, _ => 2 }", true),
    ("match k { Kind::Record => a < b, _ => 2 }", true),
    ("match k { Kind::Record => a < b, Kind::Action => c > d }", false),
    // An `else` takes the rest as a catch-all does.
    ("let Kind::Record = k else { return };", true),
    ("let (Kind::Record, _) = k else { return };", true),
    ("let Some(Kind::Record) = k else { return };", true),
    ("if let Kind::Record = k { a } else { b }", true),
    ("if let Kind::Record = k && d { a } else { b }", true),
    ("if d && let Kind::Record = k { a } else { b }", true),
    ("if k == Kind::Record { a } else { b }", true),
    ("if let Kind::Record = k { a }", false),
    ("if k == Kind::Record { a }", false),
    ("let Foo::Bar(k) = f else { return };", false),
    ("match k { Kind::Record => 1, _ => 2 }", true),
    ("match k { Kind::Record => 1, other => 2 }", true),
    ("match k { Self::Record => 1, _ => 2 }", false),
    (
        "impl Kind { fn f(k: K) { match k { Self::Record => 1, _ => 2 } } }",
        true,
    ),
    ("match (k, d) { (Kind::Record, _) => 1, _ => 2 }", true),
    ("match (k, d) { (Kind::Record, _) => 1, other => 2 }", true),
    ("match (k, d) { (Kind::Record, _) => 1, (_, _) => 2 }", true),
    (
        "match (k, d) { (Kind::Record, true) => 1, (_, false) => 2, (other, true) => 3 }",
        true,
    ),
    (
        "match (d, (k, e)) { (_, (Kind::Record, _)) => 1, (_, (_, x)) => 2 }",
        true,
    ),
    ("match o { Some(Kind::Record) => 1, Some(_) => 2, None => 3 }", true),
    ("match o { Some((Kind::Record, _)) => 1, _ => 2 }", true),
    ("match r { &(Kind::Record | Kind::Action, _) => 1, _ => 2 }", true),
    ("match k { Kind::Record => 1, Kind::Action => 2 }", false),
    ("match (k, d) { (Kind::Record, _) => 1, (Kind::Action, _) => 2 }", false),
    (
        "match (k, d) { (Kind::Record, true) => 1, (Kind::Record, false) => 2, (Kind::Action, x) => 3 }",
        false,
    ),
    ("match f { Foo::Bar(Kind::Record) => 1, _ => 2 }", false),
    ("match k { Kind::Record => 1, _ if d => 2, Kind::Action => 3 }", false),
];

/// What the text-key rule must say of each map, tried on its own text: inside the IR, and past it.
const MAP_SHAPES: [(&str, bool, bool); 11] = [
    ("x: BTreeMap<String, Value>", true, true),
    ("x: BTreeMap<alloc::string::String, Value>", true, true),
    ("x: HashMap<std::string::String, Value>", true, true),
    ("x: BTreeMap<&str, Value>", true, true),
    ("x: BTreeMap<&'a str, Expr>", true, true),
    ("x: BTreeMap<Box<str>, Value>", true, true),
    ("x: BTreeMap<String, Vec<Value>>", true, true),
    ("x: BTreeMap<String, Ty>", true, false),
    ("x: BTreeMap<&'a str, Vec<String>>", true, false),
    ("x: BTreeMap<Name, Value>", false, false),
    ("x: BTreeMap<Value, String>", false, false),
];

fn rule_reads_each_map() -> Vec<String> {
    let mut broken = Vec::new();
    for (shape, in_the_ir, past_it) in MAP_SHAPES {
        let tokens = reading::scan(shape).tokens;
        for (inside, caught) in [(true, in_the_ir), (false, past_it)] {
            if text_keyed_maps(&tokens, inside).is_empty() == caught {
                let says = if caught { "misses" } else { "wrongly refuses" };
                broken.push(format!("the text-key rule {says} `{shape}`, in the IR: {inside}"));
            }
        }
    }
    broken
}

/// What the rule on building a `CheckedInput` must say of each shape, tried on its own text, in the one place it
/// is defined.
const CHECKED_INPUT_SHAPES: [(&str, bool); 15] = [
    ("#[derive(Clone)] pub struct CheckedInput { values: V } impl InputSchema { fn check_request() -> R<CheckedInput> { Ok(CheckedInput { values }) } }", false),
    ("impl CheckedInput { pub fn get(&self, key: &N) -> Option<&V> { self.values.get(key) } }", false),
    ("impl CheckedInput { pub fn keys(&self) -> impl Iterator<Item = &N> { self.values.keys() } }", false),
    ("fn read(input: &CheckedInput) -> V { input.get(k) }", false),
    ("fn run(s: &InputSchema) -> R<CheckedInput> { s.check_request(r) }", false),
    ("impl CheckedInput { pub fn from_stored(values: M) -> Self { Self { values } } }", true),
    ("impl CheckedInput { fn from_stored(values: M) -> Result<Self, E> { Err(e) } }", true),
    ("impl CheckedInput { fn from_stored(values: M) -> CheckedInput { make(values) } }", true),
    ("impl From<M> for CheckedInput { fn from(values: M) -> Self { make(values) } }", true),
    ("impl Default for CheckedInput { fn default() -> Self { make() } }", true),
    ("impl CheckedInput { fn set(&mut self, key: N, value: V) { self.values.insert(key, value); } }", true),
    ("fn make(values: M) -> R { CheckedInput { values } }", true),
    ("impl InputSchema { fn other() -> R { CheckedInput { values } } }", true),
    ("impl Other { fn check_request() -> R { CheckedInput { values } } }", true),
    ("fn make(values: M) -> R { crate::schema::CheckedInput { values } }", true),
];

/// What the rule on its definition must say of each shape, tried on its own text.
const CHECKED_INPUT_DEFINITIONS: [(&str, bool); 6] = [
    ("#[derive(Clone, Debug, PartialEq, Eq)] pub struct CheckedInput { values: V }", false),
    ("pub struct CheckedInput { pub values: V }", true),
    ("pub struct CheckedInput { pub(crate) values: V }", true),
    ("pub struct CheckedInput(pub V);", true),
    ("#[derive(Clone, Default)] pub struct CheckedInput { values: V }", true),
    ("#[derive(Clone)] #[derive(Deserialize)] pub struct CheckedInput { values: V }", true),
];

fn rule_reads_each_checked_input() -> Vec<String> {
    let mut broken = Vec::new();
    for (shape, caught) in CHECKED_INPUT_SHAPES {
        if checked_input_built_elsewhere(&reading::scan(shape).tokens).is_empty() == caught {
            let says = if caught { "misses" } else { "wrongly refuses" };
            broken.push(format!("the CheckedInput rule {says} `{shape}`"));
        }
    }
    for (shape, caught) in CHECKED_INPUT_DEFINITIONS {
        let tokens = reading::scan(shape).tokens;
        let at = tokens.windows(2).position(|pair| pair[0] == "struct" && pair[1] == "CheckedInput");
        if at.is_none_or(|at| checked_input_definition(&tokens, at).is_empty()) == caught {
            let says = if caught { "misses" } else { "wrongly refuses" };
            broken.push(format!("the CheckedInput definition rule {says} `{shape}`"));
        }
    }
    broken
}

fn rule_reads_each_shape() -> Vec<String> {
    let mut broken = rule_reads_each_map();
    broken.extend(rule_reads_each_checked_input());
    for (shape, caught) in SHAPES {
        let tokens = reading::scan(shape).tokens;
        let missed = catch_alls(&tokens).is_empty() && else_catch_alls(&tokens).is_empty();
        if missed == caught {
            let says = if caught { "misses" } else { "wrongly refuses" };
            broken.push(format!("the catch-all rule {says} `{shape}`"));
        }
    }
    broken
}
