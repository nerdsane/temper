//! `checks/46-limits` (C-04): every limit in kernel code is one typed value, defined once in
//! `crates/temper-ir/src/limits.rs` with its unit and its reason, and read from there by every layer.
//!
//! Outside that file a number in a kernel crate counts as a limit until its shape says otherwise. What
//! stands is 0 and 1, a tuple's field, a shift or a bit pattern, a multiplier of something that is not
//! a number, a match arm's range of hex values, or its exact value beside another arm's, an enum's
//! discriminant, what a call such as `rotate_left` takes, and a table of hex values with its length.
//! Anything else moves to that file with a reason, or goes away. A decimal range in a match arm is a
//! limit like any other: `0..=8 =>`. So is the one number a match looks for: `8 => stop, _ => go`. So is what
//! a closure returns, whose closing bar is no bit-or: `.unwrap_or_else(|_| 120_000)`.
//!
//! A reason is said in words, and a SPEC entry's names an ID as well: one whose promise sets the number, so
//! not C-03 or C-04 alone, which only ask for a limit and a reason.
//!
//! A type's width is a number with no digits. `n > u64::from(u16::MAX)` and `.min(u32::MAX.into())` cut work
//! at 65,535 and 4,294,967,295 for no reason but what a type holds, and so does any other use of `T::MAX` or
//! `T::MIN`, whatever `T` is called. What stands is the fallback of a conversion that can't fit,
//! `.unwrap_or(u64::MAX)`, and a type's own top as an amount, `Count(u64::MAX)`, or as a page's size, which
//! says there is no cut at all.
//!
//! Two entries are one resource when, in one unit, what one says it is holds nothing the other doesn't,
//! by its resource or by its name. Words differ, so this can't see two names for one thing.
//!
//! A limit turned into a setting is a parameter, a field or a binding named for a limit whose type holds
//! text or a bare number anywhere in it, which is how one read at run time gets in: `work: &str`,
//! `max_spawns: u64`, `max_retries: Option<u32>`, `max_nonzero: NonZeroU64`, `retry_bound: u32`. It takes the
//! `Limit` or an amount instead. Alone `bound` is another word, what a seal binds or a variable a binder holds,
//! and so it is first in a name: `bound_name`. A setting under another name is for a reader to see.
//!
//! In the other layers (the simulator, the scenarios, the models and the proofs) a model's own search sizes
//! are not limits, but they can't borrow a limit's name. A copy there is what defines a limit's own name, a
//! name that holds all the words of a limit's at any number, since one that differs is the drift this stops
//! (`recursionLimit = 64`, `MAX_TERM_NODES = 5`), or the same words at the same number. What a run counts
//! up from nothing is `let mut`, and no copy of anything. A layer in another language reads the limit out
//! of the one file, as `proofs/lean/checker/translate/proof_to_lean.py` does.
//!
//! The script builds this file alone, as a program (see `reading.rs`).

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::process::ExitCode;

#[allow(dead_code)]
mod reading;

use reading::source::all_files;
use reading::{Item, Result, closer, constant_items, finish, number, scan, scans, string_literals, workspace};

const LIMITS_FILE: &str = "crates/temper-ir/src/limits.rs";
/// The types of a value that is only a number.
const NUMBER_TYPES: [&str; 19] = [
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "f32",
    "f64",
    "Duration",
    "Bytes",
    "Milliseconds",
    "Count",
    "Levels",
];
/// How a type says how much it holds.
const WIDTHS: [&str; 4] = ["MAX", "MIN", "max_value", "min_value"];
/// What a type's top may be handed to, whole: what falls back on it, an amount, and a page's most rows.
const WIDTH_STANDS_IN: [&str; 7] = ["unwrap_or", "map_or", "Bytes", "Milliseconds", "Count", "Levels", "list"];
/// Words of a name that say it holds a limit.
const LIMIT_WORDS: [&str; 6] = ["budget", "cap", "ceiling", "limit", "max", "maximum"];
/// A word that says a name holds a limit only when it ends a longer name: `retry_bound`.
const LIMIT_WORD_LAST: &str = "bound";
/// A word that is also a run's running count, unless it is text.
const LIMIT_WORD_IN_TEXT: &str = "work";
/// The types of text.
const TEXT_TYPES: [&str; 2] = ["str", "String"];
/// How the types that wrap one bare number start.
const NUMBER_WRAPPERS: [&str; 3] = ["NonZero", "AtomicI", "AtomicU"];
/// The one file that holds a limit's value as a bare number: the refusal that reports it.
const REFUSAL_FILE: &str = "crates/temper-ir/src/errors.rs";
/// Calls whose argument is a clock, whatever its value.
const CLOCK_CALLS: [&str; 6] = [
    "from_secs",
    "from_millis",
    "from_micros",
    "from_nanos",
    "from_mins",
    "from_hours",
];
/// Calls whose argument is arithmetic, a base or a width, and no cut on anything.
const ARITHMETIC_CALLS: [&str; 23] = [
    "checked_div",
    "checked_mul",
    "checked_pow",
    "checked_rem",
    "checked_shl",
    "checked_shr",
    "from_digit",
    "from_str_radix",
    "is_digit",
    "overflowing_mul",
    "pow",
    "rotate_left",
    "rotate_right",
    "saturating_div",
    "saturating_mul",
    "saturating_pow",
    "to_digit",
    "wrapping_div",
    "wrapping_mul",
    "wrapping_pow",
    "wrapping_rem",
    "wrapping_shl",
    "wrapping_shr",
];
/// Words of a resource's name that say where it sits, how it is held or how it is measured, and not
/// what it is: "the module's secret buffer" and "the vault's secret value" are one resource, a secret.
const NOT_THE_RESOURCE: [&str; 33] = [
    "a", "an", "app", "budget", "buffer", "bound", "byte", "cap", "ceiling", "count", "door", "each", "for", "host",
    "in", "kernel", "length", "limit", "max", "maximum", "module", "most", "number", "of", "on", "per", "size", "the",
    "to", "total", "value", "vault", "with",
];
/// Words that a value follows, and which end none: `move |_| 15`.
const BEFORE_A_VALUE: [&str; 9] = ["async", "break", "if", "in", "match", "move", "return", "static", "while"];
/// A reason needs this many words to say anything, past the IDs it names.
const FEWEST_WORDS: usize = 3;
/// The entries that ask for a limit and a reason, and whose promise sets no number.
const SET_NO_NUMBER: [&str; 2] = ["C-03", "C-04"];
/// Words that say a number has no reason.
const NO_REASON: [&str; 7] = [
    "arbitrary",
    "guess",
    "invented",
    "placeholder",
    "reasonable",
    "tbd",
    "todo",
];
/// Where the other layers keep what isn't a crate of the workspace.
const OTHER_LAYERS: [&str; 3] = ["models", "proofs", "scenarios"];
/// What a package manager fetched under a layer, which is no layer of ours.
const FETCHED: &str = ".lake";
/// The files a model can hold a constant in.
const MODEL_FILES: [&str; 4] = ["rs", "qnt", "tla", "cfg"];
/// The languages whose strings and comments the Rust scanner can't read, and what opens a line's comment.
const OTHER_LANGUAGES: [(&str, &str); 3] = [("lean", "--"), ("py", "#"), ("sh", "#")];

fn main() -> ExitCode {
    finish("limits", check())
}

fn check() -> Result<Vec<String>> {
    let verifier = Entry {
        name: "VERIFIER_VERSION".to_string(),
        unit: "Count".to_string(),
        resource: "version of the verifier".to_string(),
        value: scan("Count(2)").tokens,
        reason_kind: "Spec".to_string(),
        reason: String::new(),
        span: 0..0,
    };
    for (text, due) in COPIES_CASES {
        let found = copies(&scan(text).tokens, std::slice::from_ref(&verifier));
        if found.is_empty() == due {
            return Err(format!("copies read {text:?} as {found:?}, and a line is due: {due}"));
        }
    }
    for (text, in_the_limits_file, due) in MADE_HERE_CASES {
        let found = made_here(&scan(text).tokens, in_the_limits_file);
        if found.is_empty() == due {
            return Err(format!("made_here read {text:?} as {found:?}, and a line is due: {due}"));
        }
    }
    let workspace = workspace()?;
    let root = &workspace.root;
    let text = fs::read_to_string(root.join(LIMITS_FILE)).map_err(|e| format!("{LIMITS_FILE}: {e}"))?;
    let ids = fs::read_to_string(root.join("promises/ids.txt")).map_err(|e| format!("promises/ids.txt: {e}"))?;
    let ids: BTreeSet<&str> = ids.lines().map(str::trim).collect();

    let tokens = scan(&text).tokens;
    let (entries, mut broken) = read_entries(&text, &tokens);
    broken.extend(judge_entries(&entries, &ids));

    let mut in_an_entry = vec![false; tokens.len()];
    for entry in &entries {
        in_an_entry[entry.span.clone()].fill(true);
    }
    for line in bare_numbers(&tokens, &in_an_entry).into_iter().chain(widths(&tokens, &in_an_entry)) {
        broken.push(format!("{LIMITS_FILE}: {line}, outside any limit"));
    }
    let outside_entries: Vec<String> = tokens
        .iter()
        .zip(&in_an_entry)
        .map(|(token, in_an_entry)| if *in_an_entry { String::new() } else { token.clone() })
        .collect();
    for line in made_here(&outside_entries, true) {
        broken.push(format!(
            "{LIMITS_FILE}: {line}, as an entry of its own and not from a call"
        ));
    }

    let names: BTreeSet<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    for member in workspace.crates.iter().filter(|member| member.is_kernel()) {
        for (file, scanned) in scans(root, &member.dir) {
            if file == LIMITS_FILE {
                continue;
            }
            let tokens = &scanned.tokens;
            let found = bare_constants(tokens, &names)
                .into_iter()
                .chain(bare_numbers(tokens, &vec![false; tokens.len()]))
                .chain(widths(tokens, &vec![false; tokens.len()]))
                .chain(made_here(tokens, false))
                .chain(settings(tokens).into_iter().filter(|_| file != REFUSAL_FILE));
            broken.extend(found.map(|line| format!("{file}: {line}")));
        }
    }

    // Every other layer: what the simulator, the scenarios and the models hold under a limit's name.
    for member in workspace
        .crates
        .iter()
        .filter(|member| !member.is_kernel() && !member.is_tool())
    {
        for (file, scanned) in scans(root, &member.dir) {
            broken.extend(
                copies(&scanned.tokens, &entries)
                    .into_iter()
                    .map(|line| format!("{file}: {line}")),
            );
        }
    }
    for dir in OTHER_LAYERS {
        for path in all_files(&root.join(dir), root) {
            let kind = path.extension().and_then(|kind| kind.to_str()).unwrap_or_default();
            let other_language = OTHER_LANGUAGES.iter().find(|language| language.0 == kind);
            let is_read = MODEL_FILES.contains(&kind) || other_language.is_some();
            if !is_read || path.components().any(|part| part.as_os_str() == FETCHED) {
                continue;
            }
            let shown = path.strip_prefix(root).unwrap_or(&path).display().to_string();
            let bytes = fs::read(&path).map_err(|e| format!("{shown}: {e}"))?;
            let text = String::from_utf8_lossy(&bytes);
            // In a model's own language a quote primes a name, and opens nothing as it would in Rust.
            let scanned = if let Some((language, comment)) = other_language {
                scan(&code_of(language, comment, &text))
            } else if kind == "rs" {
                scan(&text)
            } else {
                scan(&text.replace('\'', " "))
            };
            if scanned.unterminated {
                return Err(format!("{shown}: reading it lost its place, so the rest of it went unread"));
            }
            broken.extend(
                copies(&scanned.tokens, &entries)
                    .into_iter()
                    .map(|line| format!("{shown}: {line}")),
            );
        }
    }
    Ok(broken)
}

/// A file in another language with its comments and strings blanked, and with nothing left that the Rust
/// scanner would open: a Lean name can hold a quote, and `/` starts a comment only in Rust. In Python and
/// shell a line ends a statement, which this writes down, as `:` there ends a line and starts no type.
fn code_of(language: &str, comment: &str, text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize, word: &str| word.chars().enumerate().all(|(n, c)| chars.get(i + n) == Some(&c));
    let is_lean = language == "lean";
    let mut code = String::new();
    let mut i = 0;
    while i < chars.len() {
        if at(i, comment) {
            i = (i..chars.len()).find(|&j| chars[j] == '\n').unwrap_or(chars.len());
        } else if is_lean && at(i, "/-") {
            let mut depth = 0;
            while i < chars.len() {
                if at(i, "/-") {
                    depth += 1;
                    i += 2;
                } else if at(i, "-/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if chars[i] == '"' || (chars[i] == '\'' && !is_lean) {
            let quote: String = std::iter::repeat_n(chars[i], 3).collect();
            let closing = if language == "py" && at(i, &quote) { quote } else { chars[i].to_string() };
            i += closing.chars().count();
            while i < chars.len() && !at(i, &closing) {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += closing.chars().count();
            code.push(' ');
        } else {
            match chars[i] {
                '\'' | '/' => code.push(' '),
                '\n' if !is_lean => code.push(';'),
                c => code.push(c),
            }
            i += 1;
        }
    }
    code
}

// ---- the definitions ----

/// One limit as `limits.rs` writes it.
struct Entry {
    name: String,
    unit: String,
    resource: String,
    value: Vec<String>,
    reason_kind: String,
    reason: String,
    span: Range<usize>,
}

/// Every constant at the top of the file must be a limit, in the one form a reader can check.
fn read_entries(text: &str, tokens: &[String]) -> (Vec<Entry>, Vec<String>) {
    let literals = string_literals(text);
    let at: Vec<(usize, &str)> = literals
        .iter()
        .map(|literal| (literal.tokens_before(text), literal.text.as_str()))
        .collect();
    let mut entries = Vec::new();
    let mut broken = Vec::new();
    let is_entry = |item: &&Item| item.depth == 0 && item.name != "_";
    for item in constant_items(tokens).iter().filter(is_entry) {
        match read_entry(item, tokens, &at) {
            Ok(entry) => entries.push(entry),
            Err(why) => broken.push(format!("{LIMITS_FILE}: {}: {why}", item.name)),
        }
    }
    if entries.is_empty() {
        broken.push(format!("{LIMITS_FILE} defines no limit"));
    }
    (entries, broken)
}

fn read_entry(item: &Item, tokens: &[String], literals: &[(usize, &str)]) -> std::result::Result<Entry, String> {
    let words = |range: &Range<usize>| -> Vec<&str> { tokens[range.clone()].iter().map(String::as_str).collect() };
    let ty = words(&item.ty);
    let ["Limit", "<", unit, ">"] = ty[..] else {
        return Err("every constant in this file is a Limit with its unit".to_string());
    };
    let init = words(&item.init);
    let form = "write Limit::new(\"resource\", value, Reason::Kind(\"reason\"))";
    let ["Limit", "::", "new", "(", ",", args @ ..] = &init[..] else {
        return Err(form.to_string());
    };
    let (value, reason) = split_at_comma(args).ok_or(form)?;
    let (["Reason", "::", kind, "(", ")", ")"] | ["Reason", "::", kind, "(", ")", ",", ")"]) = reason[..] else {
        return Err(form.to_string());
    };
    let inside = |literal: &&(usize, &str)| item.init.contains(&literal.0);
    let found: Vec<&(usize, &str)> = literals.iter().filter(inside).collect();
    let [(resource_at, resource), (reason_at, text)] = found[..] else {
        return Err(form.to_string());
    };
    let resource_is_first = *resource_at == item.init.start + 4;
    let reason_is_last = *reason_at == item.init.start + 5 + value.len() + 1 + 4;
    if !resource_is_first || !reason_is_last {
        return Err(form.to_string());
    }
    Ok(Entry {
        name: item.name.clone(),
        unit: unit.to_string(),
        resource: resource.to_string(),
        value: value.iter().map(|word| word.to_string()).collect(),
        reason_kind: kind.to_string(),
        reason: text.to_string(),
        span: item.keyword..item.end,
    })
}

/// What comes before the first comma outside any bracket, and what comes after it.
fn split_at_comma<'a, 'b>(words: &'a [&'b str]) -> Option<(&'a [&'b str], &'a [&'b str])> {
    let mut depth = 0;
    for (i, word) in words.iter().enumerate() {
        match *word {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "," if depth == 0 => return Some((&words[..i], &words[i + 1..])),
            _ => {}
        }
    }
    None
}

fn judge_entries(entries: &[Entry], ids: &BTreeSet<&str>) -> Vec<String> {
    let mut broken = Vec::new();
    for entry in entries {
        let at = format!("{LIMITS_FILE}: {}", entry.name);
        if let Err(why) = judge_reason(&entry.reason_kind, &entry.reason, ids) {
            broken.push(format!("{at}: {why}"));
        }
        if resource_words(&entry.resource).is_empty() {
            broken.push(format!("{at}: it names no resource: {:?}", entry.resource));
        }
    }
    for (i, entry) in entries.iter().enumerate() {
        for other in &entries[i + 1..] {
            let one_resource = one_thing(&resource_words(&entry.resource), &resource_words(&other.resource))
                || one_thing(&resource_words(&entry.name), &resource_words(&other.name));
            if entry.unit == other.unit && one_resource {
                broken.push(format!(
                    "{LIMITS_FILE}: {} and {} are two values for one resource, {:?} and {:?}: keep one, or say in each what differs",
                    entry.name, other.name, entry.resource, other.resource
                ));
            }
            if entry.unit == other.unit && entry.value == other.value && entry.reason == other.reason {
                broken.push(format!(
                    "{LIMITS_FILE}: {} and {} are one number with one reason, defined twice",
                    entry.name, other.name
                ));
            }
        }
    }
    broken
}

/// A reason is said in words, and those that say there is none don't count. A SPEC entry is named too, by an
/// ID that exists and whose promise sets a number.
fn judge_reason(kind: &str, reason: &str, ids: &BTreeSet<&str>) -> std::result::Result<(), String> {
    let is_part = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-';
    let is_named = |word: &&str| word.contains('-') && word.ends_with(|c: char| c.is_ascii_digit());
    let named: Vec<&str> = reason.split(|c: char| !is_part(c)).filter(is_named).collect();
    if kind == "Spec" {
        if named.is_empty() {
            return Err(format!("its reason names no SPEC entry: {reason:?}"));
        }
        if let Some(unknown) = named.iter().find(|id| !ids.contains(**id)) {
            return Err(format!("its reason names {unknown}, which SPEC does not have"));
        }
        if named.iter().all(|id| SET_NO_NUMBER.contains(id)) {
            return Err(format!(
                "its reason names only {named:?}, which ask for a reason and set no number: name the entry whose promise sets it"
            ));
        }
    }
    let is_an_id = |word: &&str| named.iter().any(|id| word.trim_matches(|c: char| !is_part(c)) == *id);
    if reason.split_whitespace().filter(|word| !is_an_id(word)).count() < FEWEST_WORDS {
        return Err(format!("its reason says too little: {reason:?}"));
    }
    let lower = reason.to_lowercase();
    let says_none = lower
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| NO_REASON.contains(word));
    if let Some(word) = says_none {
        return Err(format!("{word:?} is no reason: {reason:?}"));
    }
    Ok(())
}

/// The words of a name, each in the singular, however it runs them together: `maxRecursion`.
fn name_words(name: &str) -> Vec<String> {
    let mut parted = String::new();
    let mut previous = ' ';
    for c in name.chars() {
        if previous.is_lowercase() && c.is_uppercase() {
            parted.push(' ');
        }
        parted.push(c);
        previous = c;
    }
    let lower = parted.to_lowercase();
    let words = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let singular = words.map(|word| match word.strip_suffix('s') {
        Some(stem) if !stem.ends_with('s') && !stem.is_empty() => stem,
        _ => word,
    });
    singular.map(str::to_string).collect()
}

/// The words that say what a resource is. A constant's name counts as words too.
fn resource_words(resource: &str) -> BTreeSet<String> {
    let words = name_words(resource).into_iter();
    words.filter(|word| !NOT_THE_RESOURCE.contains(&word.as_str())).collect()
}

/// Does one of these hold nothing the other doesn't? A name with no words of its own says nothing.
fn one_thing(one: &BTreeSet<String>, other: &BTreeSet<String>) -> bool {
    !one.is_empty() && !other.is_empty() && (one.is_subset(other) || other.is_subset(one))
}

// ---- constants and numbers elsewhere ----

/// A constant that is only a number, whatever its value and however it is written. One that reads a
/// limit may stand.
fn bare_constants(tokens: &[String], names: &BTreeSet<&str>) -> Vec<String> {
    let mut found = Vec::new();
    for item in constant_items(tokens) {
        let ty_ends_in_number = tokens[item.ty.clone()].last().is_some_and(|last| {
            let last = last.as_str();
            NUMBER_TYPES.contains(&last) || last.starts_with("NonZero")
        });
        let init = &tokens[item.init.clone()];
        let starts_with_number = init.first().is_some_and(|first| number(first).is_some());
        let reads_a_limit = init.iter().any(|word| names.contains(word.as_str()));
        if (ty_ends_in_number || starts_with_number) && !reads_a_limit {
            found.push(format!(
                "the constant {} is a bare number: define it in {LIMITS_FILE} with its unit and reason, or remove it",
                item.name
            ));
        }
    }
    found
}

fn is_hex_or_bits(token: &str) -> bool {
    matches!(token.get(..2), Some("0x" | "0o" | "0b"))
}

/// Which tokens sit inside an attribute, or inside an `enum`'s body: `(attributes, enums)`.
fn marked_spans(tokens: &[String]) -> (Vec<bool>, Vec<bool>) {
    let mut attributes = vec![false; tokens.len()];
    let mut enums = vec![false; tokens.len()];
    for i in 0..tokens.len() {
        let next = tokens.get(i + 1).map_or("", String::as_str);
        if tokens[i] == "#" && (next == "[" || next == "!") {
            let open = if next == "!" { i + 2 } else { i + 1 };
            if let Some(close) = closer(tokens, open) {
                attributes[i..=close].fill(true);
            }
        }
        if tokens[i] == "enum" {
            let open = (i..tokens.len()).find(|&j| tokens[j] == "{");
            if let Some((open, close)) = open.and_then(|open| Some((open, closer(tokens, open)?))) {
                enums[open..=close].fill(true);
            }
        }
    }
    (attributes, enums)
}

/// The bracket that holds token `i`.
fn opener(tokens: &[String], i: usize) -> Option<usize> {
    let mut depth = 0;
    for j in (0..i).rev() {
        match tokens[j].as_str() {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
                if depth == 0 {
                    return Some(j);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// Which tokens are the length in the type of a constant whose value lists its items, so that the
/// compiler holds the two equal.
fn table_lengths(tokens: &[String]) -> Vec<bool> {
    let mut lengths = vec![false; tokens.len()];
    for item in constant_items(tokens) {
        let lists_its_items = tokens
            .get(item.init.start)
            .is_some_and(|first| first == "[" || first == "&")
            && !tokens[item.init.clone()].iter().any(|token| token == ";");
        if lists_its_items {
            lengths[item.ty.clone()].fill(true);
        }
    }
    lengths
}

/// Which bars close a closure's parameters, so that what follows is its result and no bit-or's right side:
/// `|_| 15`. A bar opens them where no value stands before it to be or-ed, and the next bar at its own depth
/// closes them, with nothing between that parameters can't hold. Doubled, a bar is `||`, which holds none.
fn closing_bars(tokens: &[String]) -> Vec<bool> {
    let mut closing = vec![false; tokens.len()];
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] != "|" {
            i += 1;
        } else if tokens.get(i + 1).is_some_and(|next| next == "|") {
            i += 2;
        } else if let Some(close) = closing_bar(tokens, i).filter(|_| i == 0 || !ends_a_value(tokens, i - 1)) {
            closing[close] = true;
            i = close + 1;
        } else {
            i += 1;
        }
    }
    closing
}

/// The next bar at this one's depth, if nothing before it says these are no parameters.
fn closing_bar(tokens: &[String], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (at, token) in tokens.iter().enumerate().skip(open + 1) {
        match token.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" | "=" | ";" if depth == 0 => return None,
            ")" | "]" | "}" => depth -= 1,
            "|" if depth == 0 => return Some(at),
            _ => {}
        }
    }
    None
}

/// Can a value end at this token, for a bar after it to or? `scan` leaves no literal to see. A block may be one,
/// but a closure can follow one too, and that closure's result must not pass for a bit pattern, so it is none here.
fn ends_a_value(tokens: &[String], at: usize) -> bool {
    let token = tokens[at].as_str();
    let is_word = token.starts_with(|c: char| c.is_alphanumeric() || c == '_');
    (is_word && !BEFORE_A_VALUE.contains(&token)) || matches!(token, ")" | "]" | "?")
}

/// Every number that may be a limit, unless `skip` marks it.
fn bare_numbers(tokens: &[String], skip: &[bool]) -> Vec<String> {
    let (attributes, enums) = marked_spans(tokens);
    let tables = table_lengths(tokens);
    let closing = closing_bars(tokens);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let Some(value) = number(token) else { continue };
        if skip[i] || attributes[i] || tables[i] {
            continue;
        }
        let call = opener(tokens, i)
            .filter(|&open| tokens[open] == "(" && open > 0)
            .map_or("", |open| tokens[open - 1].as_str());
        let is_clock = CLOCK_CALLS.contains(&call);
        let is_a_result = i > 0 && closing[i - 1];
        if !is_clock && (value <= 1 || ARITHMETIC_CALLS.contains(&call) || stands(tokens, i, enums[i], is_a_result)) {
            continue;
        }
        let from = i.saturating_sub(3);
        let shown = tokens[from..tokens.len().min(i + 3)].join(" ");
        found.push(format!(
            "the bare number {token}, in `{shown}`: define it in {LIMITS_FILE} with its unit and reason, or remove it"
        ));
    }
    found
}

/// `T::MAX` or `T::MIN`, whatever `T` is called here, anywhere but handed whole to what `WIDTH_STANDS_IN` names.
fn widths(tokens: &[String], skip: &[bool]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token != "::" || !WIDTHS.contains(&word(i + 1)) || skip[i] {
            continue;
        }
        let owner = i.checked_sub(1).map_or("", |j| tokens[j].as_str());
        let before = i.checked_sub(2).map_or("", |j| tokens[j].as_str());
        let is_whole = matches!(before, "(" | ",") && matches!(word(i + 2), ")" | ",");
        let call = opener(tokens, i).filter(|&open| tokens[open] == "(" && open > 0);
        let call = call.map_or("", |open| tokens[open - 1].as_str());
        if !(is_whole && WIDTH_STANDS_IN.contains(&call)) {
            let shown = tokens[i.saturating_sub(4)..tokens.len().min(i + 6)].join(" ");
            found.push(format!(
                "the width {owner}::{}, in `{shown}`, is a limit with no reason: define it in {LIMITS_FILE} with its unit and reason, or remove it",
                word(i + 1)
            ));
        }
    }
    found
}

/// Does this number's shape say it is not a limit?
fn stands(tokens: &[String], i: usize, in_enum: bool, is_a_result: bool) -> bool {
    let before = |n: usize| i.checked_sub(n).map_or("", |j| tokens[j].as_str());
    let after = |n: usize| tokens.get(i + n).map_or("", String::as_str);
    let is_number = |word: &str| number(word).is_some();
    let is_operand =
        |word: &str| matches!(word, ")" | "]") || word.starts_with(|c: char| c.is_alphabetic() || c == '_');

    // A tuple's field, or a float's fraction.
    if before(1) == "." && before(2) != "." {
        return true;
    }
    if in_enum && before(1) == "=" {
        return true;
    }
    // A table of hex values.
    let in_list = matches!(before(1), "[" | ",") && matches!(after(1), "]" | ",");
    if is_hex_or_bits(&tokens[i]) && in_list && opener(tokens, i).is_some_and(|open| tokens[open] == "[") {
        return true;
    }
    if is_arm_pattern(tokens, i) {
        return is_hex_or_bits(&tokens[i]) || numbered_arms(tokens, i) > 1;
    }
    // A shift, or a compound assignment that is not a sum.
    let shift_at = |n: usize| matches!((before(n), before(n + 1)), ("<", "<") | (">", ">"));
    if shift_at(1) && !is_number(before(3)) {
        return true;
    }
    if before(1) == "=" && (shift_at(2) || matches!(before(2), "*" | "/" | "%" | "&" | "|" | "^")) {
        return true;
    }
    // A bit pattern. Doubled, these are `&&` and `||`, and a lone `&` after no operand is a reference.
    let doubled_before = before(1) == before(2);
    if matches!(before(1), "&" | "|" | "^") && !doubled_before && !is_a_result && is_operand(before(2)) {
        return true;
    }
    if matches!(after(1), "&" | "|" | "^") && after(1) != after(2) {
        return true;
    }
    // A multiplier of something that is not a number.
    if matches!(before(1), "*" | "/" | "%") && is_operand(before(2)) {
        return true;
    }
    matches!(after(1), "*" | "/" | "%") && !is_number(after(2))
}

/// `8 =>`, `2 | 3 =>` and `0x80..=0xbf =>`, but not the guard in `n if n > 8 =>` or the limit in
/// `0..=8 =>`.
fn is_arm_pattern(tokens: &[String], i: usize) -> bool {
    let word = |j: usize| tokens.get(j).map_or("", String::as_str);
    let before = i.checked_sub(1).map_or("", |j| tokens[j].as_str());
    let before_that = i.checked_sub(2).map_or("", |j| tokens[j].as_str());
    if matches!(before, "<" | ">") || (before == "=" && before_that != ".") {
        return false;
    }
    let in_a_range = before == "." || before == "=" || word(i + 1) == ".";
    if in_a_range && !is_hex_or_bits(&tokens[i]) {
        return false;
    }
    let mut j = i + 1;
    loop {
        let in_range_or_list = matches!(word(j), "." | "|") || number(word(j)).is_some();
        if in_range_or_list || (word(j) == "=" && number(word(j + 1)).is_some()) {
            j += 1;
        } else {
            return word(j) == "=" && word(j + 1) == ">";
        }
    }
}

/// How many arms of the match around token `i` a number heads. A match with one of them is `n == 8`
/// written another way, and `0 | 1 | 2 =>` is `n < 3`, while a match that takes several apart is reading a tag
/// or a length. A number after a bar, or at the end of a range, sits in an arm another number already heads.
fn numbered_arms(tokens: &[String], i: usize) -> usize {
    let Some(open) = opener(tokens, i) else { return 0 };
    let Some(close) = closer(tokens, open) else { return 0 };
    let mut depth = 0;
    let mut arms = 0;
    for j in open + 1..close {
        match tokens[j].as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            token if depth == 0 && number(token).is_some() && is_arm_pattern(tokens, j) => {
                let goes_on_an_arm = matches!(tokens[j - 1].as_str(), "|" | "." | "=");
                if !goes_on_an_arm {
                    arms += 1;
                }
            }
            _ => {}
        }
    }
    arms
}

/// A parameter, a field or a binding named for a limit, with text or a bare number anywhere in its type.
fn settings(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if word(i + 1) != ":" {
            continue;
        }
        let kind = type_at(tokens, i + 2);
        let holds = |is_it: &dyn Fn(&str) -> bool| kind.iter().any(|word| is_it(word));
        let words = name_words(token);
        let ends_in_a_bound = words.len() > 1 && words.last().is_some_and(|word| word == LIMIT_WORD_LAST);
        let names_a_limit = ends_in_a_bound || words.iter().any(|word| LIMIT_WORDS.contains(&word.as_str()));
        let is_text = holds(&|word| TEXT_TYPES.contains(&word));
        let is_plain_number = holds(&|word| {
            let is_plain = NUMBER_TYPES.contains(&word) && word.starts_with(['u', 'i', 'f']);
            is_plain || NUMBER_WRAPPERS.iter().any(|wrapper| word.starts_with(wrapper))
        });
        if (is_text && (names_a_limit || words.iter().any(|word| word == LIMIT_WORD_IN_TEXT)))
            || (is_plain_number && names_a_limit)
        {
            let kind = kind.join(" ");
            found.push(format!(
                "`{token}: {kind}` holds a limit as a setting: take the Limit or an amount from {LIMITS_FILE}, or remove it"
            ));
        }
    }
    found
}

/// The tokens of the type starting here. In a struct literal this is a value, whose type ends at the first
/// thing a type can't hold: `.`, `as`, or a call.
fn type_at(tokens: &[String], start: usize) -> &[String] {
    let is_function_type = |word: &str| matches!(word, "fn" | "Fn" | "FnMut" | "FnOnce");
    let mut depth = 0_usize;
    let mut at = start;
    while let Some(token) = tokens.get(at) {
        let before = at.checked_sub(1).map_or("", |j| tokens[j].as_str());
        match token.as_str() {
            "." | "as" | "?" => break,
            "(" if at > start && before.starts_with(char::is_alphabetic) && !is_function_type(before) => break,
            "<" | "(" | "[" => depth += 1,
            ">" if before == "-" => {}
            ">" | ")" | "]" => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            "," | ";" | "=" | "{" | "}" | "|" if depth == 0 => break,
            _ => {}
        }
        at += 1;
    }
    &tokens[start..at]
}

/// `Limit::new` makes a limit wherever it is called. `Limit { .. }` can be written only where its private fields are seen,
/// in limits.rs, so a `Limit {` anywhere else is another item of that name, as `RefusedBy::Limit` is (decision 157, Sesh
/// item 14 (c)). In limits.rs, where the fields are seen, outside an entry it still makes one.
fn made_here(tokens: &[String], in_the_limits_file: bool) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let written = in_the_limits_file && word(i + 1) == "{";
        if token == "Limit" && (written || (word(i + 1) == "::" && word(i + 2) == "new")) {
            found.push(format!("a limit is made only in {LIMITS_FILE}"));
        }
    }
    found
}

/// What `copies` read wrong before decision 157, against a limit `VERIFIER_VERSION` of `Count(2)` whose resource is
/// "version of the verifier", and what it must still find: a file's text, and whether a line is due.
const COPIES_CASES: [(&str, bool); 5] = [
    ("Row::Released { to, version } => !(*version == 2 && *to == Status::Paid),", false),
    ("let version = 2;", false),
    ("let verifier_version = 2;", true),
    ("const VERSION_OF_THE_VERIFIER: u64 = 2;", true),
    ("const VERIFIER_VERSION: u64 = 3;", true),
];

/// What `made_here` read wrong before decision 157, and what it must still find: a file's text, whether it is limits.rs,
/// and whether a line is due.
const MADE_HERE_CASES: [(&str, bool, bool); 5] = [
    ("Self::Limit { resource, unit, most, set_by } => {}", false, false),
    ("RefusedBy::Limit { resource: what, unit, most: 1, set_by }", false, false),
    ("pub enum RefusedBy { Limit { resource: String, most: u64 } }", false, false),
    ("const MOST: Limit<Count> = Limit::new(\"most\", Count(2), reason);", false, true),
    ("const MOST: Limit<Count> = Limit { resource: \"most\", value: Count(2), reason };", true, true),
];

/// What defines a limit again in another layer, rather than reading it: its own name at any number, a
/// name that holds all its words at any number, or a name with the same words at the same number.
fn copies(tokens: &[String], entries: &[Entry]) -> Vec<String> {
    let reads = |item: &Item| {
        let init = &tokens[item.init.clone()];
        init.iter().any(|t| entries.iter().any(|entry| entry.name == *t))
    };
    let is_read: Vec<usize> = constant_items(tokens)
        .iter()
        .filter(|item| reads(item))
        .map(|item| item.keyword)
        .collect();
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let before = i.checked_sub(1).map_or("", |j| tokens[j].as_str());
        let defines = matches!(before, "const" | "static" | "val" | "def" | "var" | "let" | "mut");
        let number = assigned_number(tokens, i);
        let keyword = i.saturating_sub(if before == "mut" { 2 } else { 1 });
        if !(defines || number.is_some()) || is_read.contains(&keyword) {
            continue;
        }
        let words = resource_words(token);
        let is_copy = |entry: &&Entry| {
            let name = resource_words(&entry.name);
            // A copy at the same number holds all of the limit's name's words, or all of its resource's: one word they
            // share, such as a model's `version`, says no more than that word (decision 157, Sesh item 14 (d)).
            let said = resource_words(&entry.resource);
            let same_words = (!name.is_empty() && name.is_subset(&words)) || (!said.is_empty() && said.is_subset(&words));
            let holds_its_name = !name.is_empty() && name.is_subset(&words);
            *token == entry.name
                || (holds_its_name && number.is_some() && before != "mut")
                || (same_words && number.is_some() && number == entry_number(entry))
        };
        if let Some(entry) = entries.iter().find(is_copy) {
            found.push(format!(
                "{token} is a second copy of {}: read it from {LIMITS_FILE}",
                entry.name
            ));
        }
    }
    found
}

/// The number the name at `i` is set to: `NAME = 8` in a model's settings, `NAME == 8` in TLA+,
/// `NAME: u64 = 8` in Rust or Quint and `NAME: Levels = Levels(8)` as an amount.
fn assigned_number(tokens: &[String], i: usize) -> Option<u128> {
    let word = |j: usize| tokens.get(j).map_or("", String::as_str);
    let mut at = i + 1;
    if word(at) == ":" {
        at += 1;
        while !matches!(word(at), "=" | ";" | "{" | "}" | "") {
            at += 1;
        }
    }
    if word(at) != "=" {
        return None;
    }
    at += if word(at + 1) == "=" { 2 } else { 1 };
    if word(at + 1) == "(" {
        at += 2;
    }
    product(tokens.get(at..)?)
}

/// `8` or `8 * 1024` at the start of these tokens.
fn product(tokens: &[String]) -> Option<u128> {
    let mut value = number(tokens.first()?)?;
    let mut at = 1;
    while tokens.get(at).is_some_and(|token| token == "*") {
        value = value.saturating_mul(number(tokens.get(at + 1)?)?);
        at += 2;
    }
    Some(value)
}

/// The number an entry holds, as `Levels(128)` or `Bytes(8 * 1024)` writes it.
fn entry_number(entry: &Entry) -> Option<u128> {
    let open = entry.value.iter().position(|token| token == "(")?;
    product(entry.value.get(open + 1..)?)
}
