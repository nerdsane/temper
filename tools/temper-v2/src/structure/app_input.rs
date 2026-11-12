
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
mod reading;

use reading::json::Json;
use reading::source::{Scan, std_uses};
use reading::{
    Crate, Result, build_time_checks, closer, constant_items, finish, number, real_path, scans, string_literals, toml,
    workspace,
};

const PANICS: [&str; 20] = [
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "expect",
    "expect_err",
    "handle_alloc_error",
    "panic",
    "panic_any",
    "resume_unwind",
    "todo",
    "unimplemented",
    "unreachable",
    "unreachable_unchecked",
    "unwrap",
    "unwrap_err",
    "unwrap_err_unchecked",
    "unwrap_unchecked",
];
const ENDS_THE_PROCESS: [&str; 2] = ["process::exit", "process::abort"];
const PANIC_CALLS: [&str; 3] = ["panicking", "begin_panic", "panic_fmt"];
const CHECKED_FORMS: [(&str, &str, &str); 36] = [
    ("slice", "split_at", "split_at_checked"),
    ("slice", "split_at_mut", "split_at_mut_checked"),
    ("str", "split_at", "split_at_checked"),
    ("str", "split_at_mut", "split_at_mut_checked"),
    ("RefCell", "borrow", "try_borrow"),
    ("RefCell", "borrow_mut", "try_borrow_mut"),
    ("Vec", "with_capacity", "try_reserve"),
    ("Vec", "reserve", "try_reserve"),
    ("Vec", "reserve_exact", "try_reserve_exact"),
    ("String", "with_capacity", "try_reserve"),
    ("String", "reserve", "try_reserve"),
    ("String", "reserve_exact", "try_reserve_exact"),
    ("VecDeque", "with_capacity", "try_reserve"),
    ("VecDeque", "reserve", "try_reserve"),
    ("VecDeque", "reserve_exact", "try_reserve_exact"),
    ("vec", "from_elem", "try_reserve and resize"),
    ("num", "overflowing_div", "checked_div"),
    ("num", "overflowing_rem", "checked_rem"),
    ("num", "overflowing_div_euclid", "checked_div_euclid"),
    ("num", "overflowing_rem_euclid", "checked_rem_euclid"),
    ("num", "wrapping_div", "checked_div"),
    ("num", "wrapping_rem", "checked_rem"),
    ("num", "wrapping_div_euclid", "checked_div_euclid"),
    ("num", "wrapping_rem_euclid", "checked_rem_euclid"),
    ("num", "saturating_div", "checked_div"),
    ("num", "div_euclid", "checked_div_euclid"),
    ("num", "rem_euclid", "checked_rem_euclid"),
    ("num", "div_ceil", "checked_div"),
    ("num", "next_multiple_of", "checked_next_multiple_of"),
    ("num", "ilog", "checked_ilog"),
    ("num", "ilog2", "checked_ilog2"),
    ("num", "ilog10", "checked_ilog10"),
    ("num", "isqrt", "checked_isqrt"),
    ("num", "pow", "checked_pow"),
    ("num", "abs", "checked_abs"),
    ("num", "next_power_of_two", "checked_next_power_of_two"),
];
const STORE_TRAIT: &str = "Txn";
const RUNTIME_STORE_TYPES: [&str; 2] = ["Ctx", "Txn"];
const STORE_DOORS: [&str; 7] = ["get", "put", "delete", "list", "list_page", "set_timer", "cancel_timer"];
const JOURNAL_DOOR: [&str; 2] = ["JournalWriter", "at"];
const DROPS_A_FAILURE: [&str; 12] = [
    "is_err",
    "is_err_and",
    "is_ok",
    "is_ok_and",
    "iter",
    "map_or",
    "map_or_else",
    "ok",
    "or",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
];
const KEEPS_A_FAILURE: [&str; 9] = [
    "and_then",
    "as_mut",
    "as_ref",
    "err",
    "inspect",
    "inspect_err",
    "map",
    "map_err",
    "or_else",
];
const TEXT_TYPE: &str = "String";
const TEXT_SLICE: &str = "str";
const NAME_TYPE: &str = "Name";
const QUERY_DOORS: [&str; 9] = [
    "execute",
    "execute_batch",
    "prepare",
    "prepare_cached",
    "query",
    "query_and_then",
    "query_map",
    "query_row",
    "raw_sql",
];
const POLICY_TEXT: [&str; 8] = [
    "Entities",
    "EntityTypeName",
    "EntityUid",
    "Expression",
    "Policy",
    "PolicySet",
    "RestrictedExpression",
    "Template",
];
const POLICY_PARSERS: [&str; 4] = ["parse", "from_str", "from_json_str", "from_cedar"];
const SQL_STATEMENTS: [&str; 11] = [
    "SELECT ", "INSERT ", "UPDATE ", "DELETE ", "REPLACE ", "CREATE ", "DROP ", "ALTER ", "PRAGMA ", "ATTACH ", "WITH ",
];
const SQL_CLAUSES: [&str; 4] = [" FROM ", " WHERE ", " VALUES", " SET "];
const POLICY_AND_ODATA_TEXT: [&str; 4] = ["principal ==", "resource ==", "action ==", "$filter="];
const FORMAT_ARGUMENTS: [(&str, &str); 9] = [
    ("new_binary", "Binary"),
    ("new_debug", "Debug"),
    ("new_display", "Display"),
    ("new_lower_exp", "LowerExp"),
    ("new_lower_hex", "LowerHex"),
    ("new_octal", "Octal"),
    ("new_pointer", "Pointer"),
    ("new_upper_exp", "UpperExp"),
    ("new_upper_hex", "UpperHex"),
];
const ONLY_THE_FAILURE: [(&str, &str); 2] = [("Result", "map_err"), ("Option", "ok_or_else")];
const TYPED_FORM_CRATE: &str = "temper_ir";
const DEPTH: &str = "DepthLeft";
const WITH_MIR: &str = "tools/temper-v2/src/structure/rustc-with-mir";
const ONE_UNSAFE_CALL: &str = "one-unsafe-call";
const UNSAFE_FOUND: &str = "unsafe code: kernel crates forbid it";
const EXPECT_FOUND: &str = "expect panics on what an app gave it: return a typed error (temper_ir::errors)";
const FORBIDDEN_LINTS: [&str; 5] = [
    "arithmetic_side_effects",
    "as_conversions",
    "let_underscore_must_use",
    "match_wildcard_for_single_variants",
    "wildcard_enum_match_arm",
];
const OUTSIDE_TYPES: [&str; 27] = [
    "BTreeMap", "BTreeSet", "Box", "Option", "Ordering", "Result", "String", "Vec", "VecDeque", "bool", "char", "f32",
    "f64", "i128", "i16", "i32", "i64", "i8", "isize", "mut", "str", "u128", "u16", "u32", "u64", "u8", "usize",
];
const RUNTIME_CRATES: &str = "temperd";
const NUMBERS: [&str; 10] = ["i16", "i32", "i64", "i128", "isize", "u16", "u32", "u64", "u128", "usize"];

fn main() -> ExitCode {
    finish("app-input", check())
}

fn check() -> Result<Vec<String>> {
    let workspace = workspace()?;
    let root = &workspace.root;
    let kernel: Vec<&Crate> = workspace.crates.iter().filter(|member| member.is_kernel()).collect();
    if kernel.is_empty() {
        return Err("no kernel crate is in the workspace, so there is nothing to read".to_string());
    }
    let sources = read_sources(root, &kernel)?;
    let query_constants: BTreeSet<&str> = sources
        .iter()
        .flat_map(|(_, _, scanned, source)| query_constants(source, &scanned.tokens))
        .collect();
    let mut broken = manifest_rules(root)?;
    broken.extend(clippy_refusals(root, &kernel)?);
    for (member, file, scanned, source) in &sources {
        let mut found = crashes(scanned);
        if member.may(ONE_UNSAFE_CALL) {
            for allowed in [UNSAFE_FOUND, EXPECT_FOUND] {
                if let Some(at) = found.iter().position(|line| line == allowed) {
                    found.remove(at);
                }
            }
        }
        let answers_the_runtime = runtime_trait_impls(&scanned.tokens);
        let untyped = untyped_errors(&scanned.tokens);
        found.extend(
            untyped
                .into_iter()
                .filter(|(at, _)| !(member.may("runtime") && answers_the_runtime[*at]))
                .map(|(_, line)| line),
        );
        found.extend(text_doors(&scanned.tokens));
        found.extend(macro_wildcards(&scanned.tokens));
        found.extend(query_text(source, &scanned.tokens));
        found.extend(query_constants_used(source, &scanned.tokens, &query_constants));
        broken.extend(found.into_iter().map(|line| format!("{file}: {line}")));
    }
    let mut functions_read = 0;
    let mut crossing = Crossing::default();
    for (name, mir) in in_dependency_order(&kernel, compile_to_mir(root, &kernel)?) {
        let text = fs::read_to_string(&mir).map_err(|e| format!("{}: {e}", mir.display()))?;
        let functions = read_functions(root, &text)?;
        functions_read += functions.len();
        let mut found = judge_functions(&name, &functions);
        found.extend(dropped_store_failures(&name, &functions, &mut crossing.store_failures));
        found.extend(text_to_the_store(&name, &functions, &mut crossing));
        broken.extend(found.into_iter().map(|line| format!("{name}: {line}")));
    }
    if functions_read == 0 {
        return Err("the compiler's output held no function, so its form has changed".to_string());
    }
    Ok(broken)
}

fn in_dependency_order(kernel: &[&Crate], files: Vec<(String, PathBuf)>) -> Vec<(String, PathBuf)> {
    let waits_on = |name: &str, pending: &[(String, PathBuf)]| {
        let member = kernel.iter().find(|member| member.name == name);
        let deps = member.map_or(&[][..], |member| &member.dependencies[..]);
        deps.iter().any(|dep| pending.iter().any(|(other, _)| other == dep))
    };
    let mut ordered = Vec::new();
    let mut pending = files;
    while !pending.is_empty() {
        let (ready, later): (Vec<_>, Vec<_>) = pending.iter().cloned().partition(|(name, _)| !waits_on(name, &pending));
        if ready.is_empty() {
            ordered.extend(later);
            break;
        }
        ordered.extend(ready);
        pending = later;
    }
    ordered
}

fn read_sources<'a>(root: &Path, kernel: &[&'a Crate]) -> Result<Vec<(&'a Crate, String, Scan, String)>> {
    let mut sources = Vec::new();
    for member in kernel {
        for (file, scanned) in scans(root, &member.dir) {
            let source = fs::read(root.join(&file)).map_err(|e| format!("{file}: {e}"))?;
            sources.push((*member, file, scanned, String::from_utf8_lossy(&source).to_string()));
        }
    }
    Ok(sources)
}


fn manifest_rules(root: &Path) -> Result<Vec<String>> {
    let path = root.join("Cargo.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let entries = toml::entries(&text).map_err(|e| format!("Cargo.toml: {e}"))?;
    let is_set = |key: &str, value: &str| entries.iter().any(|(k, v)| k == key && v == value);
    let mut broken = Vec::new();
    for lint in FORBIDDEN_LINTS {
        let key = format!("workspace.lints.clippy.{lint}");
        if !is_set(&key, "forbid") && !is_set(&format!("{key}.level"), "forbid") {
            broken.push(format!("Cargo.toml: clippy's {lint} is not at forbid level"));
        }
    }
    if !is_set("profile.release.overflow-checks", "true") {
        broken.push(
            "Cargo.toml: the release profile does not set overflow-checks = true, so an overflow would wrap there and panic in the simulator".to_string(),
        );
    }
    let turned_off = |(key, value): &&(String, String)| {
        key.starts_with("profile.") && key.ends_with(".overflow-checks") && value == "false"
    };
    for (key, _) in entries.iter().filter(turned_off) {
        broken.push(format!("Cargo.toml: {key} = false, so an overflow would wrap there and panic in the simulator"));
    }
    Ok(broken)
}

fn clippy_refusals(root: &Path, kernel: &[&Crate]) -> Result<Vec<String>> {
    let mut clippy = Command::new("cargo");
    clippy.args([
        "clippy",
        "--locked",
        "--all-targets",
        "--keep-going",
        "--message-format=json",
    ]);
    for member in kernel {
        clippy.args(["-p", &member.name]);
    }
    let out = clippy
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo clippy: {e}"))?;
    let mut found = BTreeSet::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else { continue };
        let said = message.get("message");
        let is_error = message.get("reason").str() == Some("compiler-message") && said.get("level").str() == Some("error");
        let Some(code) = said.get("code").get("code").str().filter(|_| is_error) else {
            continue;
        };
        let rendered = said.get("rendered").str().unwrap_or_default();
        if !code.starts_with("clippy::") && code != "unsafe_code" {
            return Err(format!("the kernel crates do not build for clippy: {rendered}"));
        }
        let place = rendered.lines().find_map(|line| line.trim_start().strip_prefix("--> "));
        let text = said.get("message").str().unwrap_or_default();
        found.insert(format!("{}: {code}: {text}", place.unwrap_or_default()));
    }
    if found.is_empty() && !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("cargo clippy: {}", stderr.trim()));
    }
    Ok(found.into_iter().collect())
}


fn crashes(scanned: &Scan) -> Vec<String> {
    let tokens = &scanned.tokens;
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let at_build_time = build_time_checks(tokens);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if PANICS.contains(&token.as_str()) && !at_build_time[i] {
            found.push(format!(
                "{token} panics on what an app gave it: return a typed error (temper_ir::errors)"
            ));
        }
        if token == "unsafe" {
            found.push(UNSAFE_FOUND.to_string());
        }
        let before = i.checked_sub(1).map_or("", |j| word(j));
        if token == "_" && word(i + 1) == "=" && !matches!(word(i + 2), "=" | ">") && before != "let" {
            found.push("_ = drops what it is given, a store failure among it: handle it".to_string());
        }
        if token == "intrinsics" && word(i + 1) == "::" && word(i + 2) == "abort" {
            found.push("intrinsics::abort ends the process".to_string());
        }
        if matches!(token.as_str(), "/" | "%") {
            let divisor = if word(i + 1) == "=" { i + 2 } else { i + 1 };
            let is_fixed = number(word(divisor)).is_some_and(|value| value != 0);
            if !is_fixed {
                found.push(format!(
                    "{token} {} may divide by zero: use checked_div or checked_rem",
                    word(divisor)
                ));
            }
        }
    }
    for path in std_uses(tokens) {
        if ENDS_THE_PROCESS.iter().any(|ending| path.starts_with(ending)) {
            found.push(format!("std::{path} ends the process for every tenant on it"));
        }
    }
    found
}

fn macro_wildcards(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token != "macro_rules" || word(i + 1) != "!" {
            continue;
        }
        let name = word(i + 2);
        let Some(close) = closer(tokens, i + 3) else { continue };
        for at in i + 4..close {
            let is_binding = word(at).starts_with(|c: char| c.is_lowercase() || c == '_');
            let heads_an_arm = at.checked_sub(1).is_some_and(|j| matches!(word(j), "{" | "," | "}" | "|"));
            if is_binding && heads_an_arm && word(at + 1) == "=" && word(at + 2) == ">" {
                found.push(format!(
                    "the macro {name} writes a catch-all arm, `{} =>`, which clippy does not read in what a macro wrote: name each kind, or match outside the macro",
                    word(at)
                ));
            }
        }
    }
    found
}

fn untyped_errors(tokens: &[String]) -> Vec<(usize, String)> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let says_nothing = |error: &[&str]| -> Option<String> {
        let plain = error.rsplit(|t| *t == "::").next().unwrap_or_default();
        matches!(plain, ["String"] | ["&", "str"] | ["&", "static", "str"] | ["(", ")"]).then(|| plain.join(" "))
    };
    let mut found = Vec::new();
    for i in 0..tokens.len() {
        if tokens[i] == "Result"
            && word(i + 1) == "<"
            && let Some(error) = says_nothing(&error_type(tokens, i + 1))
        {
            found.push((
                i,
                format!("Result<_, {error}> is an error with no type: return one (temper_ir::errors)"),
            ));
        }
        if tokens[i] == "type" && matches!(word(i + 1), "Err" | "Error") && word(i + 2) == "=" {
            let error: Vec<&str> = tokens[i + 3..]
                .iter()
                .map(String::as_str)
                .take_while(|t| *t != ";")
                .collect();
            if let Some(error) = says_nothing(&error) {
                found.push((
                    i,
                    format!(
                        "type {} = {error} is an error with no type: return one (temper_ir::errors)",
                        word(i + 1)
                    ),
                ));
            }
        }
        if tokens[i] == "Box" && word(i + 1) == "<" && word(i + 2) == "dyn" {
            let close = (i + 3..tokens.len()).find(|&j| matches!(word(j), ">" | "+"));
            if close.is_some_and(|close| word(close - 1) == "Error") {
                found.push((
                    tokens.len(),
                    "Box<dyn Error> is an error with no type: return one (temper_ir::errors)".to_string(),
                ));
            }
        }
    }
    found
}

fn runtime_trait_impls(tokens: &[String]) -> Vec<bool> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut imported = BTreeSet::new();
    for (i, token) in tokens.iter().enumerate() {
        if token == "use" && word(i + 1).starts_with(RUNTIME_CRATES) {
            let statement = tokens[i + 1..].iter().take_while(|t| *t != ";");
            imported.extend(
                statement
                    .map(String::as_str)
                    .filter(|t| t.starts_with(char::is_alphabetic)),
            );
        }
    }
    let mut marked = vec![false; tokens.len() + 1];
    for (i, token) in tokens.iter().enumerate() {
        if token != "impl" {
            continue;
        }
        let mut generics = 0;
        let mut past_the_trait = false;
        let mut from_the_runtime = false;
        let mut at = i + 1;
        while at < tokens.len() && (generics != 0 || !matches!(word(at), "{" | ";")) {
            match word(at) {
                "<" => generics += 1,
                ">" if word(at - 1) != "-" => generics -= 1,
                "for" if generics == 0 && word(at + 1) != "<" => past_the_trait = true,
                name if generics == 0
                    && !past_the_trait
                    && (name.starts_with(RUNTIME_CRATES) || imported.contains(name)) =>
                {
                    from_the_runtime = true;
                }
                _ => {}
            }
            at += 1;
        }
        if past_the_trait
            && from_the_runtime
            && word(at) == "{"
            && let Some(close) = closer(tokens, at)
        {
            marked[at..=close].fill(true);
        }
    }
    marked
}

fn error_type(tokens: &[String], open: usize) -> Vec<&str> {
    let mut depth = 0;
    let mut start = open + 1;
    for i in open..tokens.len() {
        match tokens[i].as_str() {
            ">" if tokens[i - 1] == "-" => {}
            "<" | "(" | "[" => depth += 1,
            ">" | ")" | "]" => {
                depth -= 1;
                if depth == 0 {
                    return tokens[start..i].iter().map(String::as_str).collect();
                }
            }
            "," if depth == 1 => start = i + 1,
            _ => {}
        }
    }
    Vec::new()
}

fn text_doors(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let token = token.as_str();
        let before = i.checked_sub(1).map_or("", |j| word(j));
        if QUERY_DOORS.contains(&token) && word(i + 1) == "(" && before != "fn" && !is_fixed_text(tokens, i + 2) {
            found.push(format!(
                "{token} reads text as a query: give it a literal or a constant, and the data as bound values"
            ));
        }
        let parses_as_type =
            POLICY_TEXT.contains(&token) && word(i + 1) == "::" && POLICY_PARSERS.contains(&word(i + 2));
        let parses_to_type = token == "parse" && word(i + 1) == "::" && POLICY_TEXT.contains(&word(i + 3));
        let parses_to_annotated = token == "parse" && word(i + 1) == "(" && statement_names_policy_text(tokens, i);
        if parses_as_type || parses_to_type || parses_to_annotated {
            found.push("policy text is parsed here: hand the policy engine typed values".to_string());
        }
    }
    found
}

fn statement_names_policy_text(tokens: &[String], i: usize) -> bool {
    let statement = tokens[..i]
        .iter()
        .rev()
        .take_while(|t| !matches!(t.as_str(), ";" | "{" | "}"));
    statement.into_iter().any(|t| POLICY_TEXT.contains(&t.as_str()))
}

fn is_fixed_text(tokens: &[String], start: usize) -> bool {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut i = start;
    if word(i) == "&" {
        i += 1;
    }
    if matches!(word(i), "," | ")") {
        return true;
    }
    let mut last = "";
    while word(i).starts_with(|c: char| c.is_alphabetic() || c == '_') {
        last = word(i);
        i += 1;
        if word(i) != "::" {
            break;
        }
        i += 1;
    }
    let is_constant = !last.is_empty() && last.chars().all(|c| c.is_uppercase() || c.is_ascii_digit() || c == '_');
    is_constant && matches!(word(i), "," | ")")
}

fn query_constants<'a>(source: &str, tokens: &'a [String]) -> Vec<&'a str> {
    let literals = string_literals(source);
    let query_text_at = |at: usize| {
        literals
            .iter()
            .any(|l| reads_as_query(&l.text) && l.tokens_before(source) == at)
    };
    constant_items(tokens)
        .into_iter()
        .filter(|item| item.init.is_empty() && query_text_at(item.init.start))
        .map(|item| tokens[item.name_at].as_str())
        .collect()
}

fn query_constants_used(source: &str, tokens: &[String], constants: &BTreeSet<&str>) -> Vec<String> {
    let in_a_door = |name_at: usize| {
        let mut i = name_at;
        while i >= 2 && tokens[i - 1] == "::" {
            i -= 2;
        }
        if i >= 1 && tokens[i - 1] == "&" {
            i -= 1;
        }
        i >= 2 && tokens[i - 1] == "(" && QUERY_DOORS.contains(&tokens[i - 2].as_str())
    };
    let definitions: Vec<usize> = constant_items(tokens).iter().map(|item| item.name_at).collect();
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if constants.contains(token.as_str()) && !definitions.contains(&i) && !in_a_door(i) {
            found.push(format!(
                "{token} is query or policy text used outside a query door: hand the store and the policy engine typed values"
            ));
        }
    }
    for literal in string_literals(source) {
        for constant in constants {
            if literal.text.contains(&format!("{{{constant}}}")) || literal.text.contains(&format!("{{{constant}:")) {
                found.push(format!(
                    "{constant} is query or policy text built into a string: hand the store and the policy engine typed values"
                ));
            }
        }
    }
    found
}

fn query_text(source: &str, tokens: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let items = constant_items(tokens);
    for literal in string_literals(source).iter().filter(|l| reads_as_query(&l.text)) {
        let at = literal.tokens_before(source);
        let is_all_of_a_constant = items.iter().any(|item| item.init == (at..at));
        let in_a_door = at >= 2 && tokens[at - 1] == "(" && QUERY_DOORS.contains(&tokens[at - 2].as_str());
        if !is_all_of_a_constant && !in_a_door {
            let start: String = literal.text.chars().take(40).collect();
            found.push(format!(
                "{start:?} is query or policy text built here: hand the store and the policy engine typed values"
            ));
        }
    }
    found
}

fn reads_as_query(text: &str) -> bool {
    let trimmed = text.trim_start();
    let lower = trimmed.to_lowercase();
    let is_policy = ["permit", "forbid"].iter().any(|effect| {
        lower
            .strip_prefix(effect)
            .is_some_and(|rest| rest.trim_start().starts_with('('))
    });
    SQL_STATEMENTS.iter().any(|start| trimmed.starts_with(start))
        || SQL_CLAUSES.iter().any(|clause| trimmed.contains(clause))
        || (lower.starts_with("select ") && lower.contains(" from "))
        || (lower.starts_with("update ") && lower.contains(" set "))
        || lower.starts_with("insert into ")
        || lower.starts_with("delete from ")
        || is_policy
        || POLICY_AND_ODATA_TEXT.iter().any(|piece| lower.contains(piece))
}


fn compile_to_mir(root: &Path, kernel: &[&Crate]) -> Result<Vec<(String, PathBuf)>> {
    let mut build = Command::new("cargo");
    build.args(["build", "--locked", "--message-format=json"]);
    for member in kernel {
        build.args(["-p", &member.name]);
    }
    let out = build
        .env("RUSTC_WORKSPACE_WRAPPER", root.join(WITH_MIR))
        .env("CARGO_TARGET_DIR", mir_target(&root))
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "building the kernel crates for their MIR: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut files = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else { continue };
        if message.get("reason").str() != Some("compiler-artifact") {
            continue;
        }
        let kinds = message.get("target").get("kind");
        if kinds.arr().iter().any(|kind| kind.str() == Some("custom-build")) {
            continue;
        }
        let manifest = PathBuf::from(message.get("manifest_path").str().unwrap_or_default());
        let dir = real_path(manifest.parent().unwrap_or(Path::new(".")));
        let Some(member) = kernel.iter().find(|m| m.dir == dir) else {
            continue;
        };
        files.push((member.name.clone(), mir_of_artifact(&message)?));
    }
    Ok(files)
}

fn mir_of_artifact(message: &Json) -> Result<PathBuf> {
    let names = message.get("filenames").arr().iter().filter_map(Json::str);
    let names: Vec<&Path> = names.map(Path::new).collect();
    let in_deps = names.iter().find(|p| p.parent().is_some_and(|d| d.ends_with("deps")));
    let found = match (in_deps, names.first()) {
        (Some(file), _) => with_mir_extension(file),
        (None, Some(binary)) => {
            let inode = fs::metadata(binary)
                .map_err(|e| format!("{}: {e}", binary.display()))?
                .ino();
            let deps = binary.parent().unwrap_or(Path::new(".")).join("deps");
            let entries = fs::read_dir(&deps).map_err(|e| format!("{}: {e}", deps.display()))?;
            let same_file = entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .find(|path| fs::metadata(path).is_ok_and(|m| m.ino() == inode));
            same_file.as_deref().map(with_mir_extension).unwrap_or_default()
        }
        (None, None) => PathBuf::new(),
    };
    if found.is_file() {
        return Ok(found);
    }
    Err(format!("no MIR file was written beside {names:?}"))
}

fn with_mir_extension(file: &Path) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let is_library = matches!(
        file.extension().and_then(|e| e.to_str()),
        Some("rlib" | "rmeta" | "so" | "dylib")
    );
    let stem = if is_library {
        stem.strip_prefix("lib").unwrap_or(&stem)
    } else {
        &stem
    };
    file.with_file_name(format!("{stem}.mir"))
}

#[derive(Default)]
struct Identity {
    path: Vec<String>,
    implements: Option<(String, String)>,
    any_type: bool,
    over_a_parameter: bool,
    derived: bool,
}

#[derive(Default)]
struct Function {
    name: String,
    identity: Identity,
    parameters: String,
    calls: Vec<Callee>,
    named: Vec<Callee>,
    formats: Vec<(String, String)>,
    indexes: bool,
    shifts: bool,
    bodies: Vec<Body>,
}

#[derive(Default)]
struct Body {
    is_closure: bool,
    closure: Option<String>,
    parameters: Vec<usize>,
    types: BTreeMap<usize, String>,
    statements: Vec<Statement>,
    switches: BTreeSet<usize>,
}

struct Statement {
    target: usize,
    value: String,
    reads: Vec<Vec<usize>>,
    call: Option<Callee>,
    named: Vec<Callee>,
    reaches: OnceCell<Vec<usize>>,
}

impl Statement {
    fn reaches(&self, functions: &[Function]) -> &[usize] {
        self.reaches
            .get_or_init(|| self.call.as_ref().map_or_else(Vec::new, |call| targets(functions, call)))
    }
}

enum Callee {
    Path(Vec<String>),
    Through {
        type_name: String,
        type_text: String,
        trait_name: String,
        method: String,
        made: Option<String>,
    },
}

fn read_functions(root: &Path, mir: &str) -> Result<Vec<Function>> {
    let mut functions: BTreeMap<String, Function> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in mir.lines() {
        if let Some(header) = line.strip_prefix("fn ") {
            let open = opening_paren(header).unwrap_or(header.len());
            let full = &header[..open];
            let (name, closure) = match full.find("::{") {
                Some(at) => (&full[..at], true),
                None => (full, false),
            };
            current = None;
            let parameters = header[open..].split(") ->").next().unwrap_or_default();
            let Some(identity) = identify(root, name, parameters)? else {
                continue;
            };
            let derived = identity.derived;
            let function = functions.entry(name.to_string()).or_default();
            function.name = name.to_string();
            function.identity = identity;
            if derived {
                continue;
            }
            if !closure {
                function.parameters = parameters.to_string();
            }
            function.bodies.push(read_signature(parameters, closure));
            current = Some(name.to_string());
        } else if line == "}" {
            current = None;
        } else if let Some(function) = current.as_ref().and_then(|name| functions.get_mut(name)) {
            let line = line.trim();
            if line.starts_with("assert(") && line.contains("index out of bounds") {
                function.indexes = true;
            }
            let amount = line.split(") -> ").next().unwrap_or_default().rsplit(", ").next().unwrap_or_default();
            if line.starts_with("assert(") && line.contains("attempt to shift") && !amount.starts_with("const ") {
                function.shifts = true;
            }
            if let Some(callee) = callee_of(line) {
                if matches!(&callee, Callee::Through { trait_name, .. } if trait_name == "Index" || trait_name == "IndexMut")
                {
                    function.indexes = true;
                }
                function.calls.push(callee);
            }
            function.named.extend(named_as_values(line));
            if let Some(body) = function.bodies.last_mut() {
                function.formats.extend(formatted(line, body));
                read_line(body, line);
            }
        }
    }
    Ok(functions.into_values().collect())
}

fn read_signature(parameters: &str, is_closure: bool) -> Body {
    let mut body = Body {
        is_closure,
        closure: closure_type(parameters).filter(|_| is_closure),
        ..Body::default()
    };
    let mut rest = parameters.trim_start_matches('(');
    while !rest.is_empty() {
        let end = at_top_level(rest, ", ").unwrap_or(rest.len());
        if let Some((local, kind)) = rest[..end].split_once(": ")
            && let Some(local) = local_number(local)
        {
            body.parameters.push(local);
            body.types.insert(local, kind.to_string());
        }
        rest = rest.get(end + ", ".len()..).unwrap_or_default();
    }
    body
}

fn closure_type(parameters: &str) -> Option<String> {
    let first = parameters.trim_start_matches('(');
    let first = &first[..at_top_level(first, ", ").unwrap_or(first.len())];
    let start = first.find("{closure@")?;
    let end = first[start..].find('}')?;
    Some(first[start..=start + end].to_string())
}

fn read_line(body: &mut Body, line: &str) {
    if let Some(branch) = line.strip_prefix("switchInt(") {
        body.switches.extend(locals_in(branch.split(')').next().unwrap_or_default()));
        return;
    }
    if let Some(declared) = line.strip_prefix("let ") {
        let declared = declared.strip_prefix("mut ").unwrap_or(declared);
        if let Some((local, kind)) = declared.split_once(": ")
            && let Some(local) = local_number(local)
        {
            body.types.insert(local, kind.trim_end_matches(';').to_string());
        }
        return;
    }
    let Some((place, value)) = line.split_once(" = ") else {
        return;
    };
    let Some(&target) = locals_in(place).first() else {
        return;
    };
    let call = callee_of(line);
    let named = named_as_values(line);
    let reads = if call.is_some() {
        let open = opening_paren(value).map_or(0, |at| at + 1);
        let close = value.rfind(") -> ").unwrap_or(value.len());
        let mut reads = Vec::new();
        let mut rest = value.get(open..close).unwrap_or_default();
        while !rest.is_empty() {
            let end = at_top_level(rest, ", ").unwrap_or(rest.len());
            reads.push(locals_in(&rest[..end]));
            rest = rest.get(end + ", ".len()..).unwrap_or_default();
        }
        reads
    } else {
        vec![locals_in(value)]
    };
    body.statements.push(Statement {
        target,
        value: value.to_string(),
        reads,
        call,
        named,
        reaches: OnceCell::new(),
    });
}

fn local_number(word: &str) -> Option<usize> {
    word.strip_prefix('_')?.parse().ok()
}

fn locals_in(text: &str) -> Vec<usize> {
    let code = text.split('"').step_by(2);
    let words = code.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_'));
    words.filter_map(local_number).collect()
}

fn identify(root: &Path, name: &str, parameters: &str) -> Result<Option<Identity>> {
    let Some(start) = name.find("<impl at ") else {
        return Ok(Some(Identity {
            path: split_path(name),
            ..Identity::default()
        }));
    };
    let module: Vec<String> = split_path(name[..start].trim_end_matches("::"));
    let rest = &name[start + "<impl at ".len()..];
    let (span, method) = rest.split_once('>').ok_or_else(|| format!("can't read {name}"))?;
    let method = method.trim_start_matches("::");
    let text = read_span(root, span)?;
    let Some(after_keyword) = text.strip_prefix("impl") else {
        let receiver = parameters.split_once(": ").map(|(_, rest)| rest).unwrap_or_default();
        let receiver = &receiver[..at_top_level(receiver, ", ").unwrap_or(receiver.len())];
        if method != "fmt" || text.is_empty() {
            return Ok(None);
        }
        let trait_name = last_segment(&text);
        return Ok(Some(Identity {
            path: vec![trait_name.clone(), method.to_string()],
            implements: Some((trait_name, last_segment(receiver))),
            derived: true,
            ..Identity::default()
        }));
    };
    let after_generics = skip_generics(after_keyword.trim_start());
    let generics = &after_keyword.trim_start()[..after_keyword.trim_start().len() - after_generics.len()];
    let header = after_generics.split(" where ").next().unwrap_or_default().trim();
    if let Some(at) = top_level_for(header) {
        let trait_name = last_segment(&header[..at]);
        let type_text = &header[at + " for ".len()..];
        let over_a_parameter = type_words(type_text).any(|word| type_words(generics).any(|generic| generic == word));
        return Ok(Some(Identity {
            path: vec![trait_name.clone(), method.to_string()],
            implements: Some((trait_name, last_segment(type_text))),
            over_a_parameter,
            ..Identity::default()
        }));
    }
    let type_name = last_segment(header);
    let any_type = type_name.starts_with('$');
    let mut path = if header.contains("::") { Vec::new() } else { module };
    path.extend([type_name, method.to_string()]);
    Ok(Some(Identity {
        path,
        any_type,
        ..Identity::default()
    }))
}

fn read_span(root: &Path, span: &str) -> Result<String> {
    let cannot = || format!("can't read the span {span}");
    let (start, end) = span.rsplit_once(": ").ok_or_else(cannot)?;
    let mut start_parts = start.rsplitn(3, ':');
    let start_column: usize = start_parts.next().and_then(|n| n.parse().ok()).ok_or_else(cannot)?;
    let start_line: usize = start_parts.next().and_then(|n| n.parse().ok()).ok_or_else(cannot)?;
    let file = start_parts.next().ok_or_else(cannot)?;
    let (end_line, end_column) = end.split_once(':').ok_or_else(cannot)?;
    let end_line: usize = end_line.parse().map_err(|_| cannot())?;
    let end_column: usize = end_column.parse().map_err(|_| cannot())?;
    if !root.join(file).starts_with(root) {
        return Ok(String::new());
    }
    let text = fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))?;
    let mut found = String::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if number < start_line || number > end_line {
            continue;
        }
        let from = if number == start_line { start_column - 1 } else { 0 };
        let to = if number == end_line {
            end_column - 1
        } else {
            line.chars().count()
        };
        found.extend(line.chars().skip(from).take(to.saturating_sub(from)));
        found.push(' ');
    }
    Ok(found.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn opening_paren(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if previous != '-' => depth -= 1,
            '(' if depth == 0 => return Some(at),
            _ => {}
        }
        previous = c;
    }
    None
}

fn callee_of(line: &str) -> Option<Callee> {
    if !line.contains(") -> ") {
        return None;
    }
    let assignment = line.split_once(" = ");
    let call = assignment.map_or(line, |(_, right)| right);
    let name = &call[..opening_paren(call)?];
    let is_terminator = matches!(
        name,
        "assert" | "drop" | "switchInt" | "yield" | "falseEdge" | "falseUnwind"
    );
    if (assignment.is_none() && is_terminator) || name.starts_with("copy ") || name.starts_with("move ") {
        return None;
    }
    Some(parse_callee(name))
}

fn named_as_values(line: &str) -> Vec<Callee> {
    let mut named = Vec::new();
    let mut rest = line;
    while let Some(signature) = rest.find("fn(") {
        rest = &rest[signature..];
        let Some(open) = rest.find('{') else { break };
        let Some(close) = rest[open..].find('}') else { break };
        let inside = &rest[open + 1..open + close];
        if !rest[..open].contains(';') && !inside.contains(['@', '#']) {
            named.push(parse_callee(inside));
        }
        rest = &rest[open + close + 1..];
    }
    if line.contains("ReifyFnPointer")
        && let Some((_, value)) = line.split_once(" = ")
        && let Some(at) = top_level_as(value)
    {
        named.push(parse_callee(&value[..at]));
    }
    named
}

fn formatted(line: &str, body: &Body) -> Option<(String, String)> {
    let declared = |value: &str| {
        let local = locals_in(value).into_iter().next()?;
        body.types.get(&local).cloned()
    };
    let (_, value) = line.split_once(" = ")?;
    if line.contains("PointerCoercion(Unsize") {
        let at = top_level_as(value)?;
        let target = value[at + " as ".len()..].split(" (").next().unwrap_or_default();
        let is_dyn = target.trim_start_matches('&').starts_with("dyn ");
        let name = last_segment(target);
        let is_format = FORMAT_ARGUMENTS.iter().any(|(_, trait_name)| *trait_name == name);
        return (is_dyn && is_format).then(|| Some((name, declared(&value[..at])?))).flatten();
    }
    match callee_of(line)? {
        Callee::Through { trait_name, method, .. } if trait_name == "ToString" && method == "to_string" => {
            Some(("Display".to_string(), declared(value)?))
        }
        Callee::Path(path) => {
            let [.., owner, new] = &path[..] else { return None };
            let format = FORMAT_ARGUMENTS.iter().find(|(name, _)| name == new).filter(|_| owner == "Argument")?;
            Some((format.1.to_string(), declared(value)?))
        }
        Callee::Through { .. } => None,
    }
}

fn parse_callee(name: &str) -> Callee {
    if name.starts_with('<')
        && let Some(close) = closing_angle(name)
        && let Some(at) = top_level_as(&name[1..close])
    {
        let inner = &name[1..close];
        let of_trait = &inner[at + " as ".len()..];
        let method = &name[close + 1..];
        let trait_name = last_segment(of_trait);
        let says_what_it_makes = if trait_name == "Iterator" { method } else { of_trait };
        return Callee::Through {
            type_name: last_segment(&inner[..at]),
            type_text: inner[..at].to_string(),
            trait_name,
            method: split_path(method).pop().unwrap_or_default(),
            made: inside_generics(says_what_it_makes).map(str::to_string),
        };
    }
    let path = split_path(name);
    if let [.., owner, method] = &path[..]
        && owner == TEXT_SLICE
        && method == "parse"
        && let Some((_, made)) = name.rsplit_once("::<")
    {
        let made = made.strip_suffix('>').unwrap_or(made);
        return Callee::Through {
            type_name: last_segment(made),
            type_text: made.to_string(),
            trait_name: "FromStr".to_string(),
            method: "from_str".to_string(),
            made: None,
        };
    }
    Callee::Path(path)
}

fn inside_generics(text: &str) -> Option<&str> {
    let open = text.find('<')?;
    text[open + 1..].strip_suffix('>')
}

fn handed_on(callee: &Callee) -> Option<Callee> {
    let Callee::Through {
        trait_name,
        method,
        made: Some(made),
        ..
    } = callee
    else {
        return None;
    };
    let (to_trait, to_method) = match (trait_name.as_str(), method.as_str()) {
        ("Into", "into") => ("From", "from"),
        ("TryInto", "try_into") => ("TryFrom", "try_from"),
        ("Iterator", "collect") => ("FromIterator", "from_iter"),
        _ => return None,
    };
    let mut made = made.as_str();
    while to_trait == "FromIterator" && matches!(last_segment(made).as_str(), "Result" | "Option") {
        let inner = inside_generics(made)?;
        made = &inner[..at_top_level(inner, ", ").unwrap_or(inner.len())];
    }
    let type_name = last_segment(made);
    let type_text = if OUTSIDE_TYPES.contains(&type_name.as_str()) { type_name.clone() } else { made.to_string() };
    Some(Callee::Through {
        type_name,
        type_text,
        trait_name: to_trait.to_string(),
        method: to_method.to_string(),
        made: None,
    })
}

fn split_path(path: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut segment = String::new();
    let mut depth = 0;
    let mut previous = ' ';
    for c in path.chars() {
        match c {
            '<' => depth += 1,
            '>' if previous != '-' => depth -= 1,
            ':' if depth == 0 => {
                if !segment.is_empty() {
                    segments.push(std::mem::take(&mut segment));
                }
            }
            _ if depth == 0 => segment.push(c),
            _ => {}
        }
        previous = c;
    }
    if !segment.is_empty() {
        segments.push(segment);
    }
    segments
}

fn closing_angle(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if previous != '-' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
        previous = c;
    }
    None
}

fn skip_generics(text: &str) -> &str {
    match closing_angle(text) {
        Some(close) if text.starts_with('<') => text[close + 1..].trim_start(),
        _ => text,
    }
}

fn at_top_level(text: &str, word: &str) -> Option<usize> {
    let mut depth = 0;
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        match c {
            '<' | '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '>' if previous != '-' => depth -= 1,
            _ if depth == 0 && text[at..].starts_with(word) => return Some(at),
            _ => {}
        }
        previous = c;
    }
    None
}

fn top_level_for(text: &str) -> Option<usize> {
    at_top_level(text, " for ")
}

fn top_level_as(text: &str) -> Option<usize> {
    at_top_level(text, " as ")
}

fn last_segment(text: &str) -> String {
    let mut text = text.trim();
    loop {
        let before = text;
        text = text.trim_start_matches('&').trim_start();
        if text.starts_with('\'') {
            text = text.split_once(' ').map_or("", |(_, rest)| rest);
        }
        text = text.strip_prefix("mut ").unwrap_or(text);
        text = text.strip_prefix("dyn ").unwrap_or(text);
        if text == before {
            break;
        }
    }
    split_path(text).pop().unwrap_or_default()
}

const PLAIN_TEXT_BY_COUNT: [(&str, &str, &str); 2] = [
    ("temper-ir", "Name", "Arc<String>"),
    ("temper-ir", "Text", "Arc<Vec<u8>>"),
];

fn is_plain_text_by_count(krate: &str, function: &Function, call: &Callee) -> bool {
    let Callee::Through { type_text, .. } = call else {
        return false;
    };
    let path = &function.identity.path;
    let owner = match &function.identity.implements {
        Some((_, of_type)) => of_type.as_str(),
        None if path.len() >= 2 => path[path.len() - 2].as_str(),
        None => "",
    };
    PLAIN_TEXT_BY_COUNT
        .iter()
        .any(|row| row.0 == krate && row.1 == owner && row.2 == type_text.trim_start_matches('&').trim())
}

fn judge_functions(krate: &str, functions: &[Function]) -> Vec<String> {
    let edges: Vec<Vec<usize>> = functions
        .iter()
        .map(|function| {
            let reached = function.calls.iter().chain(&function.named);
            let reached = reached.filter(|call| !is_plain_text_by_count(krate, function, call));
            let called = reached.flat_map(|call| targets(functions, call));
            let formatted = function.formats.iter();
            let formatted = formatted.flat_map(|(trait_name, kind)| format_targets(functions, trait_name, kind));
            called.chain(formatted).collect()
        })
        .collect();
    let mut found = Vec::new();
    for (index, function) in functions.iter().enumerate() {
        if function.indexes {
            found.push(format!(
                "{} indexes with [], which panics when it misses: use get",
                function.name
            ));
        }
        if function.shifts {
            found.push(format!(
                "{} shifts by an amount that is no constant, which panics past the type's width: use checked_shl or checked_shr",
                function.name
            ));
        }
        for call in &function.calls {
            match call {
                Callee::Path(path) => {
                    found.extend(crash_in_a_call(path, functions).map(|what| format!("{}: {what}", function.name)));
                }
                Callee::Through {
                    trait_name, method, ..
                } if matches!(trait_name.as_str(), "Iterator" | "Sum" | "Product")
                    && matches!(method.as_str(), "sum" | "product") =>
                {
                    found.push(format!(
                        "{}: {method} panics when what it adds up overflows: fold with a checked or saturating form",
                        function.name
                    ));
                }
                Callee::Through { .. } => {}
            }
        }
        let reached = reached_from(&edges, index);
        if !reached[index] {
            continue;
        }
        let takes_depth = function
            .parameters
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == DEPTH);
        let spends_depth = calls_depth(function, "deeper");
        if !takes_depth {
            found.push(format!(
                "{} is recursive and takes no {DEPTH}: give it the typed depth limit",
                function.name
            ));
        } else if !spends_depth {
            found.push(format!(
                "{} is recursive and never calls {DEPTH}::deeper, so its limit limits nothing",
                function.name
            ));
        }
        let starts_again = functions
            .iter()
            .zip(&reached)
            .find(|(other, seen)| **seen && calls_depth(other, "of"));
        if let Some((other, _)) = starts_again {
            found.push(format!(
                "{} is recursive and reaches {DEPTH}::of through {}, which starts its limit again",
                function.name, other.name
            ));
        }
        found.extend(depth_handed_on(functions, &edges, index));
    }
    found.extend(policy_text_parsed(functions));
    found
}

fn policy_text_parsed(functions: &[Function]) -> Vec<String> {
    let names_policy_text = |kind: &str| type_words(kind).any(|word| POLICY_TEXT.contains(&word));
    let parses_policy = |statement: &Statement| match &statement.call {
        Some(Callee::Path(path)) => {
            let name = &statement.value[..opening_paren(&statement.value).unwrap_or(0)];
            let made = name.rsplit_once("::<").map_or("", |(_, made)| made);
            path.last().is_some_and(|last| POLICY_PARSERS.contains(&last.as_str())) && names_policy_text(made)
        }
        Some(Callee::Through { type_text, method, .. }) => {
            POLICY_PARSERS.contains(&method.as_str()) && names_policy_text(type_text)
        }
        None => false,
    };
    let parsing = functions
        .iter()
        .filter(|f| f.bodies.iter().any(|b| b.statements.iter().any(parses_policy)));
    parsing
        .map(|f| {
            format!(
                "{} parses policy text: hand the policy engine typed values",
                f.name
            )
        })
        .collect()
}

fn flows(
    body: &Body,
    starts: BTreeSet<usize>,
    through_buffers: bool,
    stops: &dyn Fn(&Statement) -> bool,
) -> BTreeSet<usize> {
    let mut held = starts;
    loop {
        let before = held.len();
        for statement in &body.statements {
            if stops(statement) {
                continue;
            }
            let reads = statement.reads.iter().flatten();
            if reads.clone().any(|local| held.contains(local)) {
                held.insert(statement.target);
                if through_buffers && statement.call.is_some() {
                    held.extend(reads.clone().filter(|local| is_buffer(body, **local)));
                }
            }
            if through_buffers && statement.value.starts_with("&mut ") && held.contains(&statement.target) {
                held.extend(reads);
            }
        }
        if held.len() == before {
            return held;
        }
    }
}

fn is_buffer(body: &Body, local: usize) -> bool {
    body.types
        .get(&local)
        .is_some_and(|kind| kind.starts_with("&mut ") && (kind.contains("Vec<") || kind.contains(TEXT_TYPE)))
}

fn depth_handed_on(functions: &[Function], edges: &[Vec<usize>], index: usize) -> Vec<String> {
    let function = &functions[index];
    let is_depth = |kind: &String| last_segment(kind) == DEPTH;
    let spends = |statement: &Statement| {
        matches!(&statement.call, Some(Callee::Path(path)) if path.len() >= 2 && path[path.len() - 2] == DEPTH && path[path.len() - 1] == "deeper")
    };
    let mut found = Vec::new();
    for body in &function.bodies {
        let parameters = body.parameters.iter().copied();
        let mut starts: BTreeSet<usize> = parameters.filter(|p| body.types.get(p).is_some_and(is_depth)).collect();
        if body.is_closure {
            let captured = body.statements.iter().filter(|s| s.value.contains(&format!("{DEPTH})")));
            starts.extend(captured.map(|s| s.target));
        }
        let held = flows(body, starts, false, &spends);
        for statement in &body.statements {
            let Some(call) = &statement.call else { continue };
            let gets_it = statement.reads.iter().flatten().any(|local| held.contains(local));
            let in_its_cycle = || {
                targets(functions, call)
                    .into_iter()
                    .any(|target| target == index || reached_from(edges, target)[index])
            };
            if gets_it && !spends(statement) && in_its_cycle() {
                found.push(format!(
                    "{} hands on the {DEPTH} it took unspent, in a call that comes back to it: call deeper first",
                    function.name
                ));
                break;
            }
        }
    }
    found
}

#[derive(Clone, Copy, PartialEq)]
enum DoorPart {
    Key,
    Value,
    Number,
}

impl DoorPart {
    fn of(door: &str, at: usize) -> Self {
        match (door, at) {
            ("put", 2) | ("set_timer", 3) => Self::Value,
            ("set_timer", 2 | 4) => Self::Number,
            _ => Self::Key,
        }
    }
}

fn store_method<'a>(functions: &[Function], statement: &'a Statement) -> Option<&'a str> {
    match statement.call.as_ref()? {
        Callee::Through { trait_name, method, .. } => (trait_name == STORE_TRAIT).then_some(method),
        call @ Callee::Path(path) => {
            let [.., owner, method] = &path[..] else { return None };
            let is_runtime = RUNTIME_STORE_TYPES.contains(&owner.as_str()) && targets(functions, call).is_empty();
            is_runtime.then_some(method)
        }
    }
}

fn door_called<'a>(functions: &[Function], statement: &'a Statement) -> Option<&'a str> {
    if let Some(Callee::Path(path)) = &statement.call
        && let [.., owner, method] = &path[..]
        && [owner.as_str(), method.as_str()] == JOURNAL_DOOR
    {
        return Some(method);
    }
    store_method(functions, statement).filter(|method| STORE_DOORS.contains(method))
}

fn dropped_store_failures(name: &str, functions: &[Function], below: &mut Vec<Exported>) -> Vec<String> {
    let is_result = |body: &Body, local: usize| {
        body.types.get(&local).is_some_and(|kind| last_segment(kind) == "Result")
    };
    let from_below = |call: &Callee| {
        let handed = handed_on(call);
        let mut calls = std::iter::once(call).chain(&handed);
        calls.any(|call| below.iter().any(|exported| exported.is_called_by(call) || exported.may_be_called_by(call)))
    };
    let fails = |body: &Body, statement: &Statement, returns_failure: &[bool]| {
        let from_here = statement.call.as_ref().is_some_and(|call| {
            from_below(call) || targets(functions, call).into_iter().any(|target| returns_failure[target])
        });
        is_result(body, statement.target) && (from_here || store_method(functions, statement).is_some())
    };
    let mut returns_failure = vec![false; functions.len()];
    loop {
        let mut changed = false;
        for (index, function) in functions.iter().enumerate() {
            for body in function.bodies.iter().filter(|body| !body.is_closure) {
                let failing = body.statements.iter().filter(|s| fails(body, s, &returns_failure));
                let held = flows(body, failing.map(|s| s.target).collect(), false, &|_| false);
                if !returns_failure[index] && is_result(body, 0) && held.contains(&0) {
                    returns_failure[index] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut found = BTreeSet::new();
    for function in functions {
        for body in &function.bodies {
            for statement in body.statements.iter().filter(|s| fails(body, s, &returns_failure)) {
                if let Some(how) = how_it_is_dropped(body, statement.target) {
                    found.insert(format!(
                        "{} drops a store failure {how}: hand it on, or match it and read what it says",
                        function.name
                    ));
                }
            }
        }
    }
    let krate = name.replace('-', "_");
    let exported: Vec<Exported> = functions
        .iter()
        .zip(&returns_failure)
        .filter(|(_, returns)| **returns)
        .map(|(function, _)| Exported {
            krate: krate.clone(),
            path: function.identity.path.clone(),
            implements: function.identity.implements.clone(),
            ..Exported::default()
        })
        .collect();
    below.extend(exported);
    found.into_iter().collect()
}

fn variant_read(value: &str, local: usize) -> Option<&str> {
    [format!("(_{local} as "), format!("((*_{local}) as ")].iter().find_map(|opens| {
        let at = value.find(opens.as_str())? + opens.len();
        value[at..].split(')').next()
    })
}

fn how_it_is_dropped(body: &Body, start: usize) -> Option<String> {
    let mut held = BTreeSet::from([start]);
    let mut pending = vec![start];
    let mut heard = false;
    while let Some(local) = pending.pop() {
        heard |= body.switches.contains(&local) || (local != start && body.parameters.contains(&local));
        for statement in &body.statements {
            if !statement.reads.iter().flatten().any(|read| *read == local) {
                continue;
            }
            let follows = match &statement.call {
                Some(Callee::Path(path)) => {
                    let last_two = path.get(path.len().saturating_sub(2)..).unwrap_or_default();
                    let last_two: Vec<&str> = last_two.iter().map(String::as_str).collect();
                    match last_two[..] {
                        ["mem", method @ ("drop" | "forget")] => return Some(format!("with {method}")),
                        ["Result", method] if DROPS_A_FAILURE.contains(&method) => {
                            return Some(format!("with {method}"));
                        }
                        ["Result", method] => KEEPS_A_FAILURE.contains(&method),
                        _ => false,
                    }
                }
                Some(Callee::Through { trait_name, .. }) if trait_name == "IntoIterator" => {
                    return Some("by iterating over it".to_string());
                }
                Some(Callee::Through { .. }) => false,
                None => {
                    let value = statement.value.trim_end_matches(';');
                    let variant = variant_read(value, local);
                    if value.starts_with("discriminant(") || variant == Some("Ok") {
                        continue;
                    }
                    let place = ["move ", "copy ", "&mut ", "&"]
                        .iter()
                        .find_map(|form| value.strip_prefix(form));
                    place.is_some_and(|place| local_number(place).is_some() || variant.is_some())
                }
            };
            if !follows {
                heard = true;
            } else if held.insert(statement.target) {
                pending.push(statement.target);
            }
        }
    }
    (!heard && !held.contains(&0)).then(|| "by never reading it".to_string())
}

#[derive(Default)]
struct Crossing {
    key: Vec<Exported>,
    value: Vec<Exported>,
    store_failures: Vec<Exported>,
}

#[derive(Default)]
struct Exported {
    krate: String,
    path: Vec<String>,
    implements: Option<(String, String)>,
    door_parameters: BTreeSet<usize>,
    returns_text: bool,
    fills_a_buffer: bool,
}

impl Callee {
    fn name(&self) -> &str {
        match self {
            Self::Path(path) => path.last().map_or("", String::as_str),
            Self::Through { method, .. } => method,
        }
    }
}

impl Exported {
    fn is_called_by(&self, call: &Callee) -> bool {
        match call {
            Callee::Path(path) => {
                let from_the_crate = path.first() == Some(&self.krate);
                let inside = if from_the_crate { &path[1..] } else { &path[..] };
                let shorter = inside.len().min(self.path.len());
                self.implements.is_none()
                    && shorter > 0
                    && inside[inside.len() - shorter..] == self.path[self.path.len() - shorter..]
                    && (inside.len() <= self.path.len() || from_the_crate)
            }
            Callee::Through {
                type_name,
                trait_name,
                method,
                ..
            } => {
                let implemented = self.implements.as_ref();
                let is_impl = implemented.is_some_and(|(name, of_type)| name == trait_name && of_type == type_name);
                let is_default = implemented.is_none() && self.path.iter().rev().nth(1) == Some(trait_name);
                self.path.last() == Some(method) && (is_impl || is_default)
            }
        }
    }

    fn may_be_called_by(&self, call: &Callee) -> bool {
        let Callee::Through {
            type_text,
            trait_name,
            method,
            ..
        } = call
        else {
            return false;
        };
        let of_this_trait = self.implements.as_ref().is_some_and(|(name, _)| name == trait_name);
        of_this_trait
            && self.path.last() == Some(method)
            && !type_words(type_text).all(|word| OUTSIDE_TYPES.contains(&word))
    }
}

fn text_to_the_store(name: &str, functions: &[Function], crossing: &mut Crossing) -> Vec<String> {
    let krate = name.replace('-', "_");
    let reach_a_door = functions.iter().any(|f| {
        let mut statements = f.bodies.iter().flat_map(|b| &b.statements);
        statements.any(|s| {
            let into_a_crate_with_one = |call: &Callee| {
                let mut exported = crossing.key.iter().chain(&crossing.value);
                exported.any(|e| !e.door_parameters.is_empty() && e.is_called_by(call))
            };
            door_called(functions, s).is_some() || s.call.as_ref().is_some_and(into_a_crate_with_one)
        })
    });
    let (mut found, key) = text_at_a_door(&krate, functions, DoorPart::Key, &crossing.key, reach_a_door);
    let (more, value) = text_at_a_door(&krate, functions, DoorPart::Value, &crossing.value, reach_a_door);
    found.extend(more);
    crossing.key.extend(key);
    crossing.value.extend(value);
    found
}

fn text_at_a_door(
    krate: &str,
    functions: &[Function],
    part: DoorPart,
    imported: &[Exported],
    reach_a_door: bool,
) -> (Vec<String>, Vec<Exported>) {
    let mut returns_text = vec![false; functions.len()];
    let mut lets_text_out = vec![false; functions.len()];
    let mut fills_a_buffer = vec![false; functions.len()];
    let mut door_parameters: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); functions.len()];
    let mut imported_named: BTreeMap<&str, Vec<&Exported>> = BTreeMap::new();
    for exported in imported {
        if let Some(name) = exported.path.last() {
            imported_named.entry(name).or_default().push(exported);
        }
    }
    let imported_by = |call: &Callee| -> Vec<&Exported> {
        let handed = handed_on(call);
        let mut found = Vec::new();
        for call in std::iter::once(call).chain(&handed) {
            let named = imported_named.get(call.name()).map_or(&[][..], |named| &named[..]);
            found.extend(named.iter().copied().filter(|exported| exported.is_called_by(call)));
        }
        found
    };
    let into_a_door = |statement: &Statement,
                       body: &Body,
                       door_parameters: &[BTreeSet<usize>],
                       held: &BTreeSet<usize>| {
        let holds = |reads: &[usize]| reads.iter().any(|local| held.contains(local));
        let holds_at = |at: &usize| statement.reads.get(*at).is_some_and(|reads| holds(reads));
        if let Some(door) = door_called(functions, statement) {
            let is_timer = door.ends_with("_timer");
            let is_named_whole = |at: usize, reads: &[usize]| {
                is_timer && at == 1 && reads.iter().all(|local| is_whole_name(body, *local, held))
            };
            let mut judged = statement.reads.iter().enumerate().skip(1);
            let is_text_here = |at: usize, reads: &Vec<usize>| holds(reads) && !is_named_whole(at, reads);
            return judged.any(|(at, reads)| DoorPart::of(door, at) == part && is_text_here(at, reads));
        }
        let Some(call) = &statement.call else { return false };
        let here = statement.reaches(functions);
        if here.is_empty() {
            return imported_by(call).iter().any(|exported| exported.door_parameters.iter().any(holds_at));
        }
        here.iter().any(|target| door_parameters[*target].iter().any(holds_at))
    };
    let typed = |statement: &Statement, lets_text_out: &[bool]| {
        part == DoorPart::Value && writes_typed_form(krate, functions, statement, lets_text_out)
    };
    let text_in = |function: &Function,
                   body: &Body,
                   handed: BTreeSet<usize>,
                   returns_text: &[bool],
                   fills_a_buffer: &[bool],
                   lets_text_out: &[bool]| {
        let mut starts = text_locals(body);
        if function.identity.implements.as_ref().is_some_and(|(name, _)| name == STORE_TRAIT) {
            starts.retain(|local| !body.parameters.contains(local));
        }
        starts.extend(handed);
        let mut held = flows(body, starts, true, &|s| typed(s, lets_text_out));
        let mut returned = BTreeSet::new();
        for s in body.statements.iter().filter(|s| !typed(s, lets_text_out)) {
            let from_here = s.reaches(functions).iter().any(|target| returns_text[*target]);
            let named_here = s.named.iter().any(|named| targets(functions, named).iter().any(|target| returns_text[*target]));
            let from_outside: Vec<&Exported> = s.call.iter().chain(&s.named).flat_map(|call| imported_by(call)).collect();
            if from_here || named_here || from_outside.iter().any(|exported| exported.returns_text) {
                returned.insert(s.target);
            }
            let fills_here = part == DoorPart::Key && s.reaches(functions).iter().any(|target| fills_a_buffer[*target]);
            if fills_here || from_outside.iter().any(|exported| exported.fills_a_buffer) {
                returned.extend(s.reads.iter().flatten().filter(|local| is_buffer(body, **local)));
            }
        }
        held.extend(flows(body, returned, true, &|s| typed(s, lets_text_out) || is_number_field(s)));
        held
    };
    let reaches_a_door = |function: &Function, held: &[BTreeSet<usize>], door_parameters: &[BTreeSet<usize>]| {
        function.bodies.iter().zip(held).any(|(body, held)| {
            body.statements.iter().any(|statement| into_a_door(statement, body, door_parameters, held))
        })
    };
    loop {
        let mut changed = false;
        for (index, function) in functions.iter().enumerate() {
            let nothing = vec![BTreeSet::new(); function.bodies.len()];
            let own_bodies = |held: Vec<BTreeSet<usize>>| {
                let bodies = function.bodies.iter().zip(held);
                bodies.filter(|(body, _)| !body.is_closure).collect::<Vec<_>>()
            };
            let text_through = |handed: Vec<BTreeSet<usize>>| {
                across_closures(function, handed, &|body, start| {
                    text_in(function, body, start, &returns_text, &fills_a_buffer, &lets_text_out)
                })
            };
            let own_text = own_bodies(text_through(nothing.clone()));
            let returns = own_text.iter().any(|(_, held)| held.contains(&0));
            let fills = own_text.iter().any(|(body, held)| {
                body.parameters.iter().any(|p| is_buffer(body, *p) && held.contains(p))
            });
            let handed = function.bodies.iter().map(|body| {
                let handed = body.parameters.iter().copied().filter(|p| holds_bytes(body, *p));
                let read = body.statements.iter().filter(|s| reads_bytes_field(s)).map(|s| s.target);
                handed.chain(read).collect()
            });
            let through = own_bodies(text_through(handed.collect()));
            let lets_out = through.iter().any(|(body, held)| {
                held.contains(&0) || body.parameters.iter().any(|p| is_buffer(body, *p) && held.contains(p))
            });
            if returns && !returns_text[index] {
                returns_text[index] = true;
                changed = true;
            }
            if fills && !fills_a_buffer[index] {
                fills_a_buffer[index] = true;
                changed = true;
            }
            if lets_out && !lets_text_out[index] {
                lets_text_out[index] = true;
                changed = true;
            }
            let own_bodies_at = function.bodies.iter().enumerate().filter(|(_, body)| reach_a_door && !body.is_closure);
            for (body_at, body) in own_bodies_at {
                for (at, parameter) in body.parameters.iter().enumerate() {
                    let mut starts = nothing.clone();
                    starts[body_at].insert(*parameter);
                    let held = across_closures(function, starts, &|body, start| {
                        flows(body, start, true, &|s| typed(s, &lets_text_out))
                    });
                    if reaches_a_door(function, &held, &door_parameters) && door_parameters[index].insert(at) {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut found = BTreeSet::new();
    for function in functions {
        let nothing = vec![BTreeSet::new(); function.bodies.len()];
        let held = across_closures(function, nothing, &|body, start| {
            text_in(function, body, start, &returns_text, &fills_a_buffer, &lets_text_out)
        });
        if reaches_a_door(function, &held, &door_parameters) {
            found.insert(if part == DoorPart::Key {
                format!(
                    "{} hands text to the store, where two values can make one row or one timer: build the key from typed values",
                    function.name
                )
            } else {
                format!(
                    "{} hands text to the store in a row's value or a timer's payload, where two values can read as one: write it with Canonical",
                    function.name
                )
            });
        }
    }
    let exported = functions.iter().enumerate().map(|(index, function)| Exported {
        krate: krate.to_string(),
        path: function.identity.path.clone(),
        implements: function.identity.implements.clone(),
        door_parameters: door_parameters[index].clone(),
        returns_text: returns_text[index] && comes_out_as_text(function),
        fills_a_buffer: fills_a_buffer[index],
    });
    let exported = exported.filter(|e| e.returns_text || e.fills_a_buffer || !e.door_parameters.is_empty());
    (found.into_iter().collect(), exported.collect())
}

fn comes_out_as_text(function: &Function) -> bool {
    let own_body = function.bodies.iter().find(|body| !body.is_closure);
    let Some(kind) = own_body.and_then(|body| body.types.get(&0)) else { return false };
    let works = match inside_generics(kind).filter(|_| last_segment(kind) == "Result") {
        Some(inner) => &inner[..at_top_level(inner, ", ").unwrap_or(inner.len())],
        None => kind,
    };
    is_bytes(works) || type_words(works).any(|word| word == TEXT_TYPE || word == TEXT_SLICE)
}

fn across_closures(
    function: &Function,
    starts: Vec<BTreeSet<usize>>,
    flow: &dyn Fn(&Body, BTreeSet<usize>) -> BTreeSet<usize>,
) -> Vec<BTreeSet<usize>> {
    let bodies = &function.bodies;
    let run_all = |starts: &[BTreeSet<usize>]| -> Vec<BTreeSet<usize>> {
        bodies.iter().zip(starts).map(|(body, start)| flow(body, start.clone())).collect()
    };
    let mut starts = starts;
    let mut held = run_all(&starts);
    if !bodies.iter().any(|body| body.closure.is_some()) {
        return held;
    }
    loop {
        let mut grown = starts.clone();
        for (at, body) in bodies.iter().enumerate() {
            for (inner_at, inner) in bodies.iter().enumerate() {
                let Some(closure) = &inner.closure else { continue };
                let naming = body.statements.iter().filter(|s| s.value.contains(closure.as_str()));
                let naming: Vec<&Statement> = naming.collect();
                let only_a_failure = naming.iter().any(|s| makes_only_a_failure(s));
                for statement in naming {
                    if held[inner_at].contains(&0) && !only_a_failure {
                        grown[at].insert(statement.target);
                    }
                    let names_it = |local: &&usize| {
                        let kind = body.types.get(*local);
                        kind.is_some_and(|kind| kind.contains(closure.as_str()))
                    };
                    let mut beside = statement.reads.iter().flatten().filter(|local| !names_it(local));
                    if statement.call.is_some() && beside.any(|local| held[at].contains(local)) {
                        grown[inner_at].extend(inner.parameters.iter().skip(1));
                    }
                    for (field, reads) in captures(statement, closure).iter().enumerate() {
                        let taken = inner.statements.iter().filter(|s| takes_capture(s, field));
                        let taken: Vec<usize> = taken.map(|s| s.target).collect();
                        if reads.iter().any(|local| held[at].contains(local)) {
                            grown[inner_at].extend(&taken);
                        }
                        if taken.iter().any(|local| is_buffer(inner, *local) && held[inner_at].contains(local)) {
                            grown[at].extend(reads);
                        }
                    }
                }
            }
        }
        if grown == starts {
            return held;
        }
        starts = grown;
        held = run_all(&starts);
    }
}

fn is_whole_name(body: &Body, local: usize, held: &BTreeSet<usize>) -> bool {
    let writes_of = |local: usize| body.statements.iter().filter(move |s| s.target == local);
    let is_as_str = |s: &Statement| {
        let Some(Callee::Path(path)) = &s.call else { return false };
        matches!(&path[..], [.., owner, method] if owner == NAME_TYPE && method == "as_str")
    };
    let mut names = Vec::new();
    let mut pending = vec![local];
    let mut seen = BTreeSet::new();
    while let Some(at) = pending.pop() {
        if !seen.insert(at) {
            continue;
        }
        if writes_of(at).next().is_none() {
            return false;
        }
        for write in writes_of(at) {
            if is_as_str(write) {
                names.extend(write.reads.iter().flatten());
            } else if write.call.is_none() {
                pending.extend(write.reads.iter().flatten());
            } else {
                return false;
            }
        }
    }
    while let Some(at) = names.pop() {
        if !seen.insert(at) {
            continue;
        }
        for write in writes_of(at) {
            let is_a_name = body.types.get(&at).is_some_and(|kind| type_words(kind).any(|word| word == NAME_TYPE));
            if write.call.is_none() {
                names.extend(write.reads.iter().flatten());
            } else if held.contains(&at) && is_a_name {
                return false;
            }
        }
    }
    true
}

fn makes_only_a_failure(statement: &Statement) -> bool {
    let Some(Callee::Path(path)) = &statement.call else { return false };
    let [.., owner, method] = &path[..] else { return false };
    ONLY_THE_FAILURE.iter().any(|(a, b)| a == owner && b == method)
}

fn captures(statement: &Statement, closure: &str) -> Vec<Vec<usize>> {
    let Some(fields) = statement.value.strip_prefix(closure) else { return Vec::new() };
    let fields = fields.trim_start().trim_start_matches('{');
    let mut rest = fields.trim_end_matches(';').trim_end_matches('}').trim();
    let mut reads = Vec::new();
    while !rest.is_empty() {
        let end = at_top_level(rest, ", ").unwrap_or(rest.len());
        reads.push(locals_in(&rest[..end]));
        rest = rest.get(end + ", ".len()..).unwrap_or_default();
    }
    reads
}

fn takes_capture(statement: &Statement, field: usize) -> bool {
    let value = &statement.value;
    value.contains(&format!("(*_1).{field}: ")) || value.contains(&format!("(_1.{field}: "))
}

fn is_number_field(statement: &Statement) -> bool {
    let value = statement.value.trim_end_matches(';');
    let place = value.strip_prefix("copy ").or_else(|| value.strip_prefix("move "));
    let inside = place.and_then(|place| place.strip_prefix('(')?.strip_suffix(')'));
    let kind = inside.and_then(|inside| Some(inside.rsplit_once(": ")?.1));
    kind.is_some_and(|kind| NUMBERS.contains(&kind))
}

fn writes_typed_form(krate: &str, functions: &[Function], statement: &Statement, lets_text_out: &[bool]) -> bool {
    let Some(call) = &statement.call else { return false };
    let reached = statement.reaches(functions);
    let is_encode = matches!(call, Callee::Through { trait_name, method, .. } if trait_name == "Canonical" && method == "encode");
    if is_encode && (reached.is_empty() || krate == TYPED_FORM_CRATE) {
        return true;
    }
    !reached.is_empty() && reached.iter().all(|target| !lets_text_out[*target])
}

fn is_bytes(kind: &str) -> bool {
    kind.contains("[u8]") || kind.contains("Vec<u8>")
}

fn holds_bytes(body: &Body, local: usize) -> bool {
    body.types.get(&local).is_some_and(|kind| is_bytes(kind)) && !is_buffer(body, local)
}

fn reads_bytes_field(statement: &Statement) -> bool {
    let field = statement.value.rsplit_once(": ").map(|(_, kind)| kind);
    statement.call.is_none() && field.is_some_and(|kind| kind.ends_with(");") && is_bytes(kind))
}

fn text_locals(body: &Body) -> BTreeSet<usize> {
    let names = |kind: &str, name: &str| type_words(kind).any(|word| word == name);
    let only_literals = |local: usize| {
        let mut writes = body.statements.iter().filter(|s| s.target == local).peekable();
        writes.peek().is_some() && writes.all(|s| s.value.starts_with("const "))
    };
    let text = body.types.iter().filter(|(local, kind)| {
        (names(kind, TEXT_TYPE) || (names(kind, TEXT_SLICE) && !only_literals(**local)))
            && !formats_one_number(body, **local)
    });
    text.map(|(local, _)| *local).collect()
}

fn formats_one_number(body: &Body, local: usize) -> bool {
    let mut pending = vec![local];
    let mut seen = BTreeSet::new();
    let mut numbers = 0;
    while let Some(at) = pending.pop() {
        if !seen.insert(at) {
            continue;
        }
        for statement in body.statements.iter().filter(|s| s.target == at) {
            let path: &[String] = match &statement.call {
                Some(Callee::Path(path)) => path,
                Some(Callee::Through {
                    type_name, trait_name, ..
                }) if type_name == TEXT_TYPE && trait_name == "Deref" => &[],
                Some(Callee::Through { .. }) => return false,
                None => &[],
            };
            let last_two = path.get(path.len().saturating_sub(2)..).unwrap_or_default();
            let last_two: Vec<&str> = last_two.iter().map(String::as_str).collect();
            match last_two[..] {
                ["Argument", new] if new.starts_with("new_") => {
                    let name = statement.value.split('(').next().unwrap_or_default();
                    let kind = name.rsplit_once("::<").map(|(_, kind)| kind.trim_end_matches('>'));
                    if !kind.is_some_and(|kind| NUMBERS.contains(&kind)) {
                        return false;
                    }
                    numbers += 1;
                }
                [] | ["Arguments", "new"] | ["fmt", "format"] | ["must_use"] => {
                    pending.extend(statement.reads.iter().flatten());
                }
                ["format"] if statement.reads.iter().flatten().all(|read| {
                    body.types.get(read).is_some_and(|kind| kind.contains("fmt::Arguments"))
                }) =>
                {
                    pending.extend(statement.reads.iter().flatten());
                }
                _ => return false,
            }
        }
    }
    numbers == 1
}

fn calls_depth(function: &Function, method: &str) -> bool {
    function.calls.iter().any(|call| {
        matches!(call, Callee::Path(path) if path.len() >= 2 && path[path.len() - 2] == DEPTH && path[path.len() - 1] == method)
    })
}

fn crash_in_a_call(path: &[String], functions: &[Function]) -> Option<String> {
    let last = path.last()?.as_str();
    let owner = path.iter().rev().nth(1).map_or("", String::as_str);
    if path.iter().any(|segment| PANIC_CALLS.contains(&segment.as_str())) {
        return Some("it panics on what an app gave it: return a typed error (temper_ir::errors)".to_string());
    }
    let is_ending = matches!(last, "exit" | "abort");
    let is_own = functions.iter().any(|function| names_function(path, function));
    if is_ending && (matches!(owner, "process" | "intrinsics") || (path.len() == 1 && !is_own)) {
        return Some(format!("{last} ends the process for every tenant on it"));
    }
    let checked = CHECKED_FORMS.iter().find(|form| form.0 == owner && form.1 == last)?;
    Some(format!(
        "{owner}::{last} can panic or abort on what an app gave it: use {}, and return a typed error",
        checked.2
    ))
}

fn reached_from(edges: &[Vec<usize>], start: usize) -> Vec<bool> {
    let mut seen = vec![false; edges.len()];
    let mut pending: Vec<usize> = edges[start].clone();
    while let Some(next) = pending.pop() {
        if !seen[next] {
            seen[next] = true;
            pending.extend(&edges[next]);
        }
    }
    seen
}

fn type_words(text: &str) -> impl Iterator<Item = &str> {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\'');
    let words = text.split(move |c: char| !is_part(c));
    words.filter(|word| word.starts_with(|c: char| c.is_alphabetic() || c == '_'))
}

fn format_targets(functions: &[Function], trait_name: &str, kind: &str) -> Vec<usize> {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\'' | ':');
    let words: Vec<&str> = kind
        .split(move |c: char| !is_part(c))
        .filter(|word| word.starts_with(|c: char| c.is_alphabetic() || c == '_'))
        .collect();
    let plain = |word: &str| word.rsplit("::").next().unwrap_or_default().to_string();
    let impls: Vec<(usize, &str, bool)> = functions
        .iter()
        .enumerate()
        .filter_map(|(at, f)| {
            let (name, of_type) = f.identity.implements.as_ref()?;
            let is_fmt = name == trait_name && f.identity.path.last().is_some_and(|last| last == "fmt");
            is_fmt.then_some((at, of_type.as_str(), f.identity.derived))
        })
        .collect();
    let has_impl = |word: &str| impls.iter().any(|(_, of_type, _)| *of_type == plain(word));
    let may_be_anything = words.iter().any(|word| {
        matches!(*word, "dyn" | "impl") || (!word.contains("::") && !OUTSIDE_TYPES.contains(word) && !has_impl(word))
    });
    let holds_its_own = words.iter().any(|word| !OUTSIDE_TYPES.contains(&plain(word).as_str()));
    let reached = impls.iter().filter(|(_, of_type, derived)| {
        !derived
            && (may_be_anything
                || words.iter().any(|word| plain(word) == *of_type)
                || (of_type.starts_with('$') && holds_its_own))
    });
    reached.map(|(at, ..)| *at).collect()
}

fn targets(functions: &[Function], callee: &Callee) -> Vec<usize> {
    let mut found = named_targets(functions, callee);
    if let Some(handed) = handed_on(callee) {
        found.extend(named_targets(functions, &handed));
    }
    found
}

fn named_targets(functions: &[Function], callee: &Callee) -> Vec<usize> {
    let indexed = functions.iter().enumerate();
    match callee {
        Callee::Path(path) => indexed
            .filter(|(_, f)| names_function(path, f))
            .map(|(i, _)| i)
            .collect(),
        Callee::Through {
            type_name,
            type_text,
            trait_name,
            method,
            ..
        } => {
            let of_trait: Vec<(usize, &Function)> = indexed
                .filter(|(_, f)| !f.identity.derived && f.identity.path.last() == Some(method))
                .filter(|(_, f)| {
                    let path = &f.identity.path;
                    let implements = f.identity.implements.as_ref();
                    let is_impl = implements.is_some_and(|(name, _)| name == trait_name);
                    let is_default = implements.is_none() && path.len() >= 2 && path[path.len() - 2] == *trait_name;
                    is_impl || is_default
                })
                .collect();
            let of_type = |f: &Function| {
                let implements = f.identity.implements.as_ref();
                implements.is_some_and(|(_, name)| name == type_name)
            };
            let exact: Vec<usize> = of_trait.iter().filter(|(_, f)| of_type(f)).map(|(i, _)| *i).collect();
            if !exact.is_empty() {
                return exact;
            }
            let is_outside = type_words(type_text).all(|word| OUTSIDE_TYPES.contains(&word));
            let could_be = |f: &Function| !is_outside || f.identity.implements.is_none() || f.identity.over_a_parameter;
            of_trait.iter().filter(|(_, f)| could_be(f)).map(|(i, _)| *i).collect()
        }
    }
}

fn names_function(path: &[String], function: &Function) -> bool {
    let identity = &function.identity;
    let own = &identity.path;
    if identity.implements.is_some() {
        return false;
    }
    if !function.name.contains("<impl at ") {
        let shorter = path.len().min(own.len());
        let is_module = |segment: &String| segment.starts_with(|c: char| c.is_lowercase() || c == '_');
        let is_outside = |segment: &String| {
            ["core", "std", "alloc"].contains(&segment.as_str()) || segment.starts_with(RUNTIME_CRATES) || segment.starts_with("temper_")
        };
        let longer_is_inside = path.len() <= own.len()
            || (path[..path.len() - shorter].iter().all(is_module) && !path.first().is_some_and(is_outside));
        return shorter > 0 && path[path.len() - shorter..] == own[own.len() - shorter..] && longer_is_inside;
    }
    if path.len() < 2 || own.len() < 2 || path.last() != own.last() {
        return false;
    }
    if identity.any_type {
        return true;
    }
    let shorter = path.len().min(own.len());
    path[path.len() - shorter..] == own[own.len() - shorter..]
}

fn mir_target(root: &std::path::Path) -> std::path::PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), std::path::PathBuf::from);
    root.join(target).join("mir")
}
