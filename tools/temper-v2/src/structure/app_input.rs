//! `checks/45-app-input` (C-03): no bundle, record or request can crash kernel code or be read as code
//! by it. A kernel crate names nothing that panics, takes the program down or reads text as a query,
//! and writes no error as bare text.
//!
//! Which function calls which is the compiler's to say: a method's name alone can't tell `self.0.len()`
//! from a call to the method it sits in. So indexing, shifts, recursion, a depth handed on unspent and
//! text on its way to the store are read from the MIR the compiler emits for each kernel crate. `rustc-with-mir` asks for it for workspace crates alone, which keeps
//! their dependencies those of the normal build and their own output apart from it, so this builds no
//! second copy of the pinned runtime and a later `cargo build` has nothing to do again. The pinned
//! toolchain fixes that text's form, and a run that finds no function is an error.
//!
//! The rest is clippy's, at forbid level in the root manifest, which this holds there and whose refusals
//! it reports as its own: `as`, arithmetic that can overflow, `let _ =` over a result and a wildcard arm
//! over an enum. The release build keeps overflow checks on, so it and the simulator's agree.
//!
//! A failure dropped on its way back from the store is read from the MIR too, whatever it was written as:
//! `.ok()`, `drop(..)`, `let _unused = ..` or `.unwrap_or_default()`. What counts is that it was never read,
//! or was read by a call that puts a value in its place. Any other failure is clippy's, as above.
//!
//! What this can't see: a call through a function pointer kept in data, recursion through another
//! crate, recursion in code the compiler writes, such as `drop` and derived traits, a depth or text kept
//! in a struct's field and read back through another function, a number a function made from text it read
//! for itself and returned, text made in another crate, keys joined from bytes that were never text, a
//! store failure handed back by a function of another crate, a store failure a match looks at and then
//! ignores, as `if let Ok(v) = txn.get(k)` does with no `else`, and a panic inside a call to `std` that has
//! no checked form, such as `Vec::remove`, `Vec::resize`, `str::repeat` or `chunks(0)`. C-03's simulator
//! run with bad bundles, corrupt rows and deep inputs is what catches those. That run needs a kernel that
//! reads them, so `promises/held.txt` holds C-03 until it lands.
//!
//! Neither this nor that run sees a wildcard arm over a tuple or an `Option` of kinds, `(Kind::A, Kind::B)
//! => .., _ => ..` or `Some(Kind::A) => .., _ => ..`: clippy's `wildcard_enum_match_arm` reads only a match
//! on the enum itself, and the MIR keeps no arm's pattern. So a new closed kind passes such a match
//! unnoticed, and what its wildcard arm does with that kind is for a reader to see.
//!
//! The script builds this file alone, as a program (see `reading.rs`).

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

/// Names that panic or take the program down when an input reaches them. Comments and strings don't
/// count, and `unwrap_or` is another word.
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
/// What ends the process, under `std`.
const ENDS_THE_PROCESS: [&str; 2] = ["process::exit", "process::abort"];
/// What the compiler calls for a panic, whatever macro or name in the source asked for it.
const PANIC_CALLS: [&str; 3] = ["panicking", "begin_panic", "panic_fmt"];
/// Calls into `std` that panic or abort on a miss, a zero or a size an app claims, and have a form that
/// doesn't: the type or module, the call and that form.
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
/// The seam's doors to the store (`crates/temper-kernel/src/lib.rs`), and those of the pinned runtime that
/// a crate on it holds: its handler context and the transaction that opens onto. All of a door's arguments
/// but the transaction are the key, the value or the page.
const STORE_TRAIT: &str = "Txn";
const RUNTIME_STORE_TYPES: [&str; 2] = ["Ctx", "Txn"];
const STORE_DOORS: [&str; 5] = ["get", "put", "delete", "list", "list_page"];
/// What `Result` does to put a value in a failure's place, so that no one hears of it.
const DROPS_A_FAILURE: [&str; 10] = [
    "is_err_and",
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
/// What `Result` does that leaves the failure in what it returns.
const KEEPS_A_FAILURE: [&str; 11] = [
    "and_then",
    "as_mut",
    "as_ref",
    "err",
    "inspect",
    "inspect_err",
    "is_err",
    "is_ok",
    "map",
    "map_err",
    "or_else",
];
/// The types that hold text. A `&str` stands only as a literal.
const TEXT_TYPE: &str = "String";
const TEXT_SLICE: &str = "str";
/// Calls that read their first argument as a query. Only a literal or a named constant may go there,
/// with the data beside it as bound values. A typed kernel function picks another name.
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
/// Types whose text form the policy engine parses as code.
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
/// How a SQL statement starts, and the clauses that give one away when its head is a variable.
const SQL_STATEMENTS: [&str; 11] = [
    "SELECT ", "INSERT ", "UPDATE ", "DELETE ", "REPLACE ", "CREATE ", "DROP ", "ALTER ", "PRAGMA ", "ATTACH ", "WITH ",
];
const SQL_CLAUSES: [&str; 4] = [" FROM ", " WHERE ", " VALUES", " SET "];
/// Text in the policy language or the OData query language.
const POLICY_AND_ODATA_TEXT: [&str; 4] = ["principal ==", "resource ==", "action ==", "$filter"];
/// What the compiler calls to hand a value to the format machinery, which then calls this trait's `fmt` on
/// it, and the name in `to_string`'s stead.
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
/// What the type that limits recursion is called (`crates/temper-ir/src/limits.rs`).
const DEPTH: &str = "DepthLeft";
/// What builds a workspace crate with its MIR.
const WITH_MIR: &str = "tools/temper-v2/src/structure/rustc-with-mir";
/// The clippy lints C-03 holds at forbid level in the root manifest, past those of C-16.
const FORBIDDEN_LINTS: [&str; 5] = [
    "arithmetic_side_effects",
    "as_conversions",
    "let_underscore_must_use",
    "match_wildcard_for_single_variants",
    "wildcard_enum_match_arm",
];
/// What the compiler can print of a type from outside this crate that holds nothing of it. Any other
/// name may be a type parameter or one of the crate's own types.
const OUTSIDE_TYPES: [&str; 27] = [
    "BTreeMap", "BTreeSet", "Box", "Option", "Ordering", "Result", "String", "Vec", "VecDeque", "bool", "char", "f32",
    "f64", "i128", "i16", "i32", "i64", "i8", "isize", "mut", "str", "u128", "u16", "u32", "u64", "u8", "usize",
];
/// How the names of the pinned runtime's crates start.
const RUNTIME_CRATES: &str = "temperd";
/// The integer types, past the two that a byte of text can be read as.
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
        // A crate on the pinned runtime answers its traits, which say `Result<_, String>`, and nothing
        // else in it may.
        let answers_the_runtime = runtime_trait_impls(&scanned.tokens);
        let untyped = untyped_errors(&scanned.tokens);
        found.extend(
            untyped
                .into_iter()
                .filter(|(at, _)| !(member.may("runtime") && answers_the_runtime[*at]))
                .map(|(_, line)| line),
        );
        found.extend(text_doors(&scanned.tokens));
        found.extend(query_text(source, &scanned.tokens));
        found.extend(query_constants_used(source, &scanned.tokens, &query_constants));
        broken.extend(found.into_iter().map(|line| format!("{file}: {line}")));
    }
    let mut functions_read = 0;
    for (name, mir) in compile_to_mir(root, &kernel)? {
        let text = fs::read_to_string(&mir).map_err(|e| format!("{}: {e}", mir.display()))?;
        let functions = read_functions(root, &text)?;
        functions_read += functions.len();
        broken.extend(
            judge_functions(&functions)
                .into_iter()
                .map(|line| format!("{name}: {line}")),
        );
    }
    if functions_read == 0 {
        return Err("the compiler's output held no function, so its form has changed".to_string());
    }
    Ok(broken)
}

/// Every kernel file with its crate, its tokens and its text.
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

// ---- from the manifest and clippy ----

/// The lints C-03 names, at forbid level, and overflow checks in the release build.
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
    // This reads a shift's check from the build it makes, in the dev profile. With no check, no shift shows.
    if is_set("profile.dev.overflow-checks", "false") {
        broken.push("Cargo.toml: the dev profile sets overflow-checks = false, so the simulator's profile would wrap".to_string());
    }
    Ok(broken)
}

/// What clippy refuses in the kernel crates, once each, since a crate's tests build it again. A failure
/// with no lint behind it is a build that did not run, which is not a broken rule.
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

// ---- from the tokens ----

/// What names a panic, ends the process, divides by something that may be zero, or is unsafe.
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
            found.push("unsafe code: kernel crates forbid it".to_string());
        }
        // `let _ =` is clippy's. It says nothing of this form, which drops a failure just the same.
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

/// `Result<_, String>`, `Result<_, &str>`, `Result<_, ()>`, the same as a trait's `Err` or `Error` type,
/// and `Box<dyn Error>`: an error with no type. Each comes with where it stands, and a `Box` stands
/// nowhere a trait of the runtime could ask for it.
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

/// Which tokens sit in the body of an `impl` of a trait the pinned runtime declares, named by its path
/// or by a `use` of it. One place past the end says no, for what `untyped_errors` says stands nowhere.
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
        // The header, outside its generics: the trait's path, up to a `for` that is no `for<'a>` bound.
        // With no such `for`, this is no trait's impl, or `-> impl Trait` in a signature.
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

/// The last argument of the generics opening at `open`.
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

/// A query door given anything but a literal or a named constant, and policy text being parsed.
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

/// `scan` drops a string, so a literal first argument leaves `(` right before `,` or `)`. A constant is
/// a path that ends in an upper-case name.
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

/// The constants that are all query or policy text.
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

/// A constant of query text goes to a query door whole. Anywhere else, it is on its way to being text
/// built from data, whether a token names it or a format string does.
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

/// A string that reads as a query or as policy, unless it is a query door's first argument or all of
/// a constant. Anywhere else, it is on its way to being text built from data.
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

// ---- from the compiler ----

/// Builds the kernel crates, each with its MIR. The artifact lines say which file is this tree's, since
/// a build directory can be shared. Returns crate and MIR file.
fn compile_to_mir(root: &Path, kernel: &[&Crate]) -> Result<Vec<(String, PathBuf)>> {
    let mut build = Command::new("cargo");
    build.args(["build", "--locked", "--message-format=json"]);
    for member in kernel {
        build.args(["-p", &member.name]);
    }
    let out = build
        .env("RUSTC_WORKSPACE_WRAPPER", root.join(WITH_MIR))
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
        // A build script runs at build time, on what the tree holds and no app's input.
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

/// A library's artifact names its file under `deps/`, with the hash the MIR file shares. A binary's
/// names only the copy above it, which is a hard link to that file.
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

/// Who a function is.
#[derive(Default)]
struct Identity {
    /// Its path, with an inherent method under its type's name and a trait's under the trait's.
    path: Vec<String>,
    /// The trait and the type's name, for a method of a trait impl.
    implements: Option<(String, String)>,
    /// Inside an impl a macro wrote, whose type's name only the macro knows.
    any_type: bool,
    /// A trait's impl for a type its own generics decide, which a type from anywhere can be.
    over_a_parameter: bool,
    /// A derive wrote it, so only its name is read.
    derived: bool,
}

/// One function as the compiler wrote it, with its closures folded in.
#[derive(Default)]
struct Function {
    /// What the compiler calls it.
    name: String,
    identity: Identity,
    /// Its signature's parameters.
    parameters: String,
    calls: Vec<Callee>,
    /// The functions it names without calling them, which what it hands them to can call.
    named: Vec<Callee>,
    /// What it hands the format machinery to call: the trait, and the type as its local declares it.
    formats: Vec<(String, String)>,
    indexes: bool,
    /// By an amount the compiler can't see is a constant, which panics past the type's width.
    shifts: bool,
    /// Its own body, then its closures', each with its own numbering of locals.
    bodies: Vec<Body>,
}

/// A function's or a closure's MIR, as what flows where.
#[derive(Default)]
struct Body {
    is_closure: bool,
    /// The locals its signature takes, in order.
    parameters: Vec<usize>,
    /// Each local's type, as the compiler prints it.
    types: BTreeMap<usize, String>,
    statements: Vec<Statement>,
    /// The locals a branch reads.
    switches: BTreeSet<usize>,
}

/// `target = value`, the value being a call or anything else.
struct Statement {
    target: usize,
    value: String,
    /// The locals the value reads, argument by argument for a call.
    reads: Vec<Vec<usize>>,
    call: Option<Callee>,
}

/// What a call names.
enum Callee {
    /// `Expr::eval`, `m2::parse` or `solo`.
    Path(Vec<String>),
    /// `<Expr as Walk>::walk`.
    Through {
        type_name: String,
        /// The whole type, with its generics.
        type_text: String,
        trait_name: String,
        method: String,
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
            // A shift by a constant the compiler has held to the type's width.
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

/// A body with what its signature, `(_1: &E, _2: DepthLeft`, says.
fn read_signature(parameters: &str, is_closure: bool) -> Body {
    let mut body = Body {
        is_closure,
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

/// What a line of a body says: `let mut _3: T;` or `_3 = ...;`. A place on the left writes to its local.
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
    });
}

/// The number in `_12`.
fn local_number(word: &str) -> Option<usize> {
    word.strip_prefix('_')?.parse().ok()
}

/// The locals a piece of MIR names, in order, outside its string constants.
fn locals_in(text: &str) -> Vec<usize> {
    let code = text.split('"').step_by(2);
    let words = code.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_'));
    words.filter_map(local_number).collect()
}

/// Who a function is, or `None` for what a derive wrote: a recursive type holds itself through a
/// pointer type, so a derive's call back into it goes through code outside this crate. A derived `fmt`
/// stands by name alone, so that formatting its type can be told from formatting a type parameter.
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

/// The source text a span like `src/lib.rs:7:1: 7:10` covers, on one line.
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
    // A macro from outside the tree wrote this one, and nothing in the tree says what it holds.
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

/// Where a call's or a signature's arguments open, outside any generics.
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

/// What a line of MIR calls, if it is a call.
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

/// The functions a line of MIR names as values. A function's type prints its path in braces after its
/// signature, `fn(&'a N) -> u64 {depth}`, and a cast to a pointer starts from its path,
/// `walk as fn(&N) -> u64 (PointerCoercion(ReifyFnPointer(Safe), Implicit))`.
fn named_as_values(line: &str) -> Vec<Callee> {
    let mut named = Vec::new();
    let mut rest = line;
    while let Some(signature) = rest.find("fn(") {
        rest = &rest[signature..];
        let Some(open) = rest.find('{') else { break };
        let Some(close) = rest[open..].find('}') else { break };
        let inside = &rest[open + 1..open + close];
        // What the compiler made has no path: `{closure@src/lib.rs:7:1}` or `{constant#0}`.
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

/// What a line of MIR hands the format machinery, whose `fmt` it then calls with no call in this crate to
/// show for it: an argument of `format!` or `write!`, what `to_string` is called on, and what a `Formatter`'s
/// `field` takes as `&dyn Debug`. The type comes from its local's declaration, where a type from another
/// crate shows its path, as a call's generics don't show it.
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
        return Callee::Through {
            type_name: last_segment(&inner[..at]),
            type_text: inner[..at].to_string(),
            trait_name: last_segment(&inner[at + " as ".len()..]),
            method: split_path(&name[close + 1..]).pop().unwrap_or_default(),
        };
    }
    Callee::Path(split_path(name))
}

/// The segments of a path, with its generics gone.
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

/// Where the `>` closing a text's first `<` is.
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

/// A type's or a trait's plain name: `Box` for `&'a mut alloc::boxed::Box<T>`.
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

fn judge_functions(functions: &[Function]) -> Vec<String> {
    let edges: Vec<Vec<usize>> = functions
        .iter()
        .map(|function| {
            let reached = function.calls.iter().chain(&function.named);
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
        // Whatever a recursive function reaches can hand it new levels, so nothing it reaches may make them.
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
    found.extend(text_to_the_store(functions));
    found.extend(dropped_store_failures(functions));
    found
}

/// `t.parse()`, whatever says what it makes: a turbofish, a binding's type or the function's return type,
/// and `FromStr::from_str(t)`. The source says that only in the first two. The compiler says it in all.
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

/// Which locals of a body may hold what `starts` holds. A statement's target holds what its value reads,
/// unless `stops` says the statement makes something new. With `through_buffers`, text handed to a call
/// also stays in any buffer that call was handed to write to, however it got a `&mut` to it.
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

/// A `&mut` to a buffer, which text handed to a call can end up in.
fn is_buffer(body: &Body, local: usize) -> bool {
    body.types
        .get(&local)
        .is_some_and(|kind| kind.starts_with("&mut ") && (kind.contains("Vec<") || kind.contains(TEXT_TYPE)))
}

/// A call in a function's own cycle handed the depth it took, on a path that has not spent it. A long
/// `not` chain down that path recurses with no limit, however the other paths spend theirs (L2-180).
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
        // A closure takes what it captured out of itself.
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

/// What a door's argument is for. `put`'s second past the transaction is the row's value, and all the
/// others say which rows.
#[derive(Clone, Copy, PartialEq)]
enum DoorPart {
    Key,
    Value,
}

impl DoorPart {
    fn of(door: &str, at: usize) -> Self {
        if door == "put" && at == 2 { Self::Value } else { Self::Key }
    }
}

/// The method of the store's transaction this statement calls, on the seam's trait or on one of the
/// runtime's types. A type of this crate that happens to share such a name holds no store.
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

/// The door of the store this statement calls.
fn door_called<'a>(functions: &[Function], statement: &'a Statement) -> Option<&'a str> {
    store_method(functions, statement).filter(|method| STORE_DOORS.contains(method))
}

/// A failure of the store that nobody hears of. It comes from a call to the store's transaction, or to a
/// function here that returns what such a call returned.
fn dropped_store_failures(functions: &[Function]) -> Vec<String> {
    let is_result = |body: &Body, local: usize| {
        body.types.get(&local).is_some_and(|kind| last_segment(kind) == "Result")
    };
    let fails = |body: &Body, statement: &Statement, returns_failure: &[bool]| {
        let from_here = statement.call.as_ref().is_some_and(|call| {
            targets(functions, call).into_iter().any(|target| returns_failure[target])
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
                        "{} drops a store failure {how}: hand it on, or match it and act on it",
                        function.name
                    ));
                }
            }
        }
    }
    found.into_iter().collect()
}

/// How the failure in this local goes unheard: it goes to a call that puts a value in its place or throws
/// it away, or nothing ever reads it. Whatever else reads it is someone hearing of it. A `Result` of its
/// own methods that keeps the failure is followed, as is a plain move or borrow.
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
                    let place = ["move ", "copy ", "&mut ", "&"]
                        .iter()
                        .find_map(|form| value.strip_prefix(form));
                    place.is_some_and(|place| local_number(place).is_some())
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

/// Text built from data, on its way to the store. Two rows can't be told apart once a record `a/b` with
/// a field `c` and a record `a` with a field `b/c` make one key, so no key holds text in any form. A
/// row's value carries its records' text by right, but only as a typed value: in the form `Canonical`
/// writes, which says where each piece ends. Any other text in a value runs together the same way.
fn text_to_the_store(functions: &[Function]) -> Vec<String> {
    let reach_a_door = functions.iter().any(|f| {
        let mut statements = f.bodies.iter().flat_map(|b| &b.statements);
        statements.any(|s| door_called(functions, s).is_some())
    });
    if !reach_a_door {
        return Vec::new();
    }
    let mut found = text_at_a_door(functions, DoorPart::Key);
    found.extend(text_at_a_door(functions, DoorPart::Value));
    found
}

/// Text at this part of a door. It gets there from a local that holds it, from a function of this crate
/// that returns it, and through one that hands its parameter on.
fn text_at_a_door(functions: &[Function], part: DoorPart) -> Vec<String> {
    let mut returns_text = vec![false; functions.len()];
    let mut lets_text_out = vec![false; functions.len()];
    let mut door_parameters: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); functions.len()];
    // A door's first argument is the transaction.
    let into_a_door = |statement: &Statement, door_parameters: &[BTreeSet<usize>], held: &BTreeSet<usize>| {
        let holds = |reads: &[usize]| reads.iter().any(|local| held.contains(local));
        if let Some(door) = door_called(functions, statement) {
            let mut judged = statement.reads.iter().enumerate().skip(1);
            return judged.any(|(at, reads)| DoorPart::of(door, at) == part && holds(reads));
        }
        let Some(call) = &statement.call else { return false };
        targets(functions, call).into_iter().any(|target| {
            door_parameters[target]
                .iter()
                .any(|at| statement.reads.get(*at).is_some_and(|reads| holds(reads)))
        })
    };
    let typed = |statement: &Statement, lets_text_out: &[bool]| {
        part == DoorPart::Value && writes_typed_form(functions, statement, lets_text_out)
    };
    // What a function returned stays text, past a number read out of it. Text this body holds or was
    // handed stays text even there, since it may be what the number was made from.
    let text_in = |body: &Body, handed: BTreeSet<usize>, returns_text: &[bool], lets_text_out: &[bool]| {
        let mut starts = text_locals(body);
        starts.extend(handed);
        let mut held = flows(body, starts, true, &|s| typed(s, lets_text_out));
        let is_returned = |s: &&Statement| {
            let reached = s.call.as_ref().map(|call| targets(functions, call)).unwrap_or_default();
            reached.into_iter().any(|target| returns_text[target])
        };
        let returned = body.statements.iter().filter(is_returned).map(|s| s.target).collect();
        held.extend(flows(body, returned, true, &|s| typed(s, lets_text_out) || is_number_field(s)));
        held
    };
    loop {
        let mut changed = false;
        for (index, function) in functions.iter().enumerate() {
            for body in function.bodies.iter().filter(|body| !body.is_closure) {
                let held = text_in(body, BTreeSet::new(), &returns_text, &lets_text_out);
                if !returns_text[index] && held.contains(&0) {
                    returns_text[index] = true;
                    changed = true;
                }
                // Bytes it was handed, or read out of what it was handed, may be text, which only its
                // caller can tell.
                let handed = body.parameters.iter().copied().filter(|p| holds_bytes(body, *p));
                let read = body.statements.iter().filter(|s| reads_bytes_field(s)).map(|s| s.target);
                let through = text_in(body, handed.chain(read).collect(), &returns_text, &lets_text_out);
                let in_a_buffer = body.parameters.iter().any(|p| is_buffer(body, *p) && through.contains(p));
                if !lets_text_out[index] && (through.contains(&0) || in_a_buffer) {
                    lets_text_out[index] = true;
                    changed = true;
                }
                for (at, parameter) in body.parameters.iter().enumerate() {
                    let held = flows(body, BTreeSet::from([*parameter]), true, &|s| typed(s, &lets_text_out));
                    let reaches = body
                        .statements
                        .iter()
                        .any(|statement| into_a_door(statement, &door_parameters, &held));
                    if reaches && door_parameters[index].insert(at) {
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
        for body in &function.bodies {
            let held = text_in(body, BTreeSet::new(), &returns_text, &lets_text_out);
            if body.statements.iter().any(|s| into_a_door(s, &door_parameters, &held)) {
                found.insert(match part {
                    DoorPart::Key => format!(
                        "{} hands text to the store, where two values can make one row: build the key from typed values",
                        function.name
                    ),
                    DoorPart::Value => format!(
                        "{} hands text to the store in a row's value, where two values can read as one: write it with Canonical",
                        function.name
                    ),
                });
            }
        }
    }
    found.into_iter().collect()
}

/// `_4 = copy (_3.1: u64)`: a number read out of a field, which is a number whatever sat beside it, as in
/// `let (records, position) = fold_log(txn)?`, whose error can hold text.
fn is_number_field(statement: &Statement) -> bool {
    let value = statement.value.trim_end_matches(';');
    let place = value.strip_prefix("copy ").or_else(|| value.strip_prefix("move "));
    let inside = place.and_then(|place| place.strip_prefix('(')?.strip_suffix(')'));
    let kind = inside.and_then(|inside| Some(inside.rsplit_once(": ")?.1));
    kind.is_some_and(|kind| NUMBERS.contains(&kind))
}

/// A call that leaves text in no form but a typed one: `Canonical::encode`, whose form `temper-ir` proves,
/// or a function of this crate that lets none out any other way, as its own body says.
fn writes_typed_form(functions: &[Function], statement: &Statement, lets_text_out: &[bool]) -> bool {
    let Some(call) = &statement.call else { return false };
    let reached = targets(functions, call);
    if reached.is_empty() {
        return matches!(call, Callee::Through { trait_name, method, .. } if trait_name == "Canonical" && method == "encode");
    }
    reached.iter().all(|target| !lets_text_out[*target])
}

fn is_bytes(kind: &str) -> bool {
    kind.contains("[u8]") || kind.contains("Vec<u8>")
}

/// A parameter that hands bytes in, not a buffer it was given to write to.
fn holds_bytes(body: &Body, local: usize) -> bool {
    body.types.get(&local).is_some_and(|kind| is_bytes(kind)) && !is_buffer(body, local)
}

/// `_4 = &((*_1).2: Vec<u8>)`: bytes read out of a field.
fn reads_bytes_field(statement: &Statement) -> bool {
    let field = statement.value.rsplit_once(": ").map(|(_, kind)| kind);
    statement.call.is_none() && field.is_some_and(|kind| kind.ends_with(");") && is_bytes(kind))
}

/// The locals of a body that hold text: any that a `String` is in, and any with a `str` in them that is
/// more than a literal or a number's own form.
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

/// Is all this local holds what `format!` makes of one number and the literals around it? That is the
/// number's own form, and whether the number came from text is `flows` to say, which follows it through
/// the format. Two numbers can run together, as `1` and `23` do with `12` and `3`, so they stay text. Any
/// other call on the way may be what made it, so it stays text then too.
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
                // A crate on `std` prints `std::fmt::format` as bare `format`, and a function of its own by
                // that name takes something else.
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

/// Does this function call this method of the type that limits recursion?
fn calls_depth(function: &Function, method: &str) -> bool {
    function.calls.iter().any(|call| {
        matches!(call, Callee::Path(path) if path.len() >= 2 && path[path.len() - 2] == DEPTH && path[path.len() - 1] == method)
    })
}

/// What a call ends in, if it can only crash. The compiler prints a path as short as it can tell apart
/// from every other, so `std::process::exit` can be just `exit`, unless this crate has one of its own.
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

/// Which functions a call from this one can end up in, itself only if it is recursive.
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

/// The names in a type as the compiler or the source writes it, past its lifetimes and array lengths.
fn type_words(text: &str) -> impl Iterator<Item = &str> {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\'');
    let words = text.split(move |c: char| !is_part(c));
    words.filter(|word| word.starts_with(|c: char| c.is_alphabetic() || c == '_'))
}

/// The `fmt`s of this crate that formatting a value of this type can reach. A type that this crate gives
/// the trait goes to that impl, inside `Box<_>`, `&_` or a list as well. A path says a type stands on its own
/// and is no parameter. A word with no path and no impl here can be a parameter, or `dyn` or `impl` can
/// say so, and that reaches every impl of the trait. A macro wrote an impl for a type only it knows.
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

/// The functions of this crate a call can reach. A call through a trait on a type no impl here names,
/// such as a type parameter, can reach any of that trait's methods of that name. On a type that holds
/// nothing of this crate, such as `usize` or `[u8]`, it can reach only a default body or an impl over a
/// type parameter: the orphan rule leaves nothing else that a type from outside could be.
fn targets(functions: &[Function], callee: &Callee) -> Vec<usize> {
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

/// Does this path name this function? Either may leave off or add the module it sits in, since the
/// compiler prints a name as short as it can tell apart: `fn walk` is reified as `audit::walk`. A longer
/// path to a free function goes through modules of this crate, so not through a type (`Vec::push` is no
/// free `push`) or a crate named by itself (`core::str::parse` is no free `parse`).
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
