//! A scenario's own code in the file that declares it, which the rule of red compares between a red's commit and later
//! commits (W-ledger-file-granularity, approved by Rita, 22 November 2026). It is the text of the function the scenario
//! is named for and of every item of that file the function reaches by name, helpers, constants, types and their
//! `impl`s, and the path each name it reaches through a `use` is bound to. So a change to the file that reaches none
//! of these, a sibling scenario, a new `mod` or `use`, another name added to a `use` list, leaves the scenario's reds
//! counting, and a change to the function or to anything of its file it calls voids them, as a change to the whole
//! file did before. A file with no function of the scenario's name at its top level, or one that does not scan, is
//! the scenario's code whole, as before.

use std::collections::BTreeSet;

use crate::source::scan;

/// Words that name no item, so an item's header or a scenario's body naming one reaches nothing by it.
const KEYWORDS: [&str; 39] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "union",
];

/// The scenario `name`'s code in `text`, the file that declares it: equal at two commits exactly when the rule of red
/// takes the scenario to be the same at both.
pub fn scenario_code(text: &str, name: &str) -> String {
    reached_code(text, name).unwrap_or_else(|| format!("the whole file\n{}", text.trim()))
}

/// One top-level item of a file.
struct Item {
    /// Its source, from its first token (its attributes included) to its last.
    text: String,
    tokens: Vec<String>,
    kind: Kind,
}

enum Kind {
    /// A `fn`, `const`, `static`, `struct`, `enum`, `union`, `type`, `trait`, `mod` or `macro_rules!`, by the name it
    /// defines.
    Defines(String, bool),
    /// An `impl`, by the words of its header: reached when the scenario reaches any of them.
    Implements(Vec<String>),
    /// A `use`, by each name it binds and the path that name is bound to (`*` for a glob, which binds what it binds).
    Uses(Vec<(String, String)>),
    /// Anything else, such as a macro called at the top level: reached when the scenario names any word it holds.
    Other,
}

fn reached_code(text: &str, name: &str) -> Option<String> {
    let items = items(text)?;
    let start = items
        .iter()
        .position(|item| matches!(&item.kind, Kind::Defines(defined, true) if defined == name))?;
    let mut reached = vec![false; items.len()];
    reached[start] = true;
    let mut names: BTreeSet<&str> = words(&items[start].tokens).collect();
    loop {
        let mut grew = false;
        for (at, item) in items.iter().enumerate() {
            let reaches = match &item.kind {
                Kind::Defines(defined, _) => names.contains(defined.as_str()),
                Kind::Implements(header) => header.iter().any(|word| names.contains(word.as_str())),
                Kind::Uses(_) => false,
                Kind::Other => words(&item.tokens).any(|word| names.contains(word)),
            };
            if reaches && !reached[at] {
                reached[at] = true;
                names.extend(words(&item.tokens));
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    let mut bound = BTreeSet::new();
    for item in &items {
        if let Kind::Uses(bindings) = &item.kind {
            let reached_names = bindings
                .iter()
                .filter(|(bound_as, _)| bound_as == "*" || names.contains(bound_as.as_str()));
            bound.extend(reached_names.map(|(bound_as, path)| format!("use {bound_as} = {path}")));
        }
    }
    let code = items
        .iter()
        .zip(&reached)
        .filter(|(_, reached)| **reached)
        .map(|(item, _)| item.text.as_str());
    let mut out = vec![format!("the code of {name}")];
    out.extend(code.map(str::to_string));
    out.extend(bound);
    Some(out.join("\n"))
}

fn words(tokens: &[String]) -> impl Iterator<Item = &str> {
    tokens
        .iter()
        .map(String::as_str)
        .filter(|token| token.starts_with(|c: char| c.is_alphabetic() || c == '_') && !KEYWORDS.contains(token))
}

/// The file's top-level items, each ending at a `;` outside any bracket or at the `}` that closes its body, or none if
/// the file does not scan or its brackets do not balance.
fn items(text: &str) -> Option<Vec<Item>> {
    let scanned = scan(text);
    if scanned.unterminated {
        return None;
    }
    let chars: Vec<char> = text.strip_prefix('\u{feff}').unwrap_or(text).chars().collect();
    let tokens = &scanned.tokens;
    let mut items = Vec::new();
    let mut first = 0;
    let mut depth: usize = 0;
    for (at, token) in tokens.iter().enumerate() {
        let ends = match token.as_str() {
            "{" | "(" | "[" => {
                depth += 1;
                false
            }
            "}" | ")" | "]" => {
                depth = depth.checked_sub(1)?;
                depth == 0 && token == "}" && tokens.get(at + 1).is_none_or(|next| next != ";")
            }
            ";" => depth == 0,
            _ => false,
        };
        if ends {
            items.push(item(&chars, &scanned.spans, tokens, first, at)?);
            first = at + 1;
        }
    }
    if depth != 0 {
        return None;
    }
    if first < tokens.len() {
        items.push(item(&chars, &scanned.spans, tokens, first, tokens.len() - 1)?);
    }
    Some(items)
}

fn item(chars: &[char], spans: &[(usize, usize)], tokens: &[String], first: usize, last: usize) -> Option<Item> {
    let (from, to) = (spans.get(first)?.0, spans.get(last)?.1);
    let own = tokens.get(first..=last)?;
    Some(Item {
        text: chars.get(from..to)?.iter().collect(),
        tokens: own.to_vec(),
        kind: kind(own),
    })
}

fn kind(tokens: &[String]) -> Kind {
    let at = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut i = 0;
    // Its attributes, `#[..]`, and its visibility, `pub` or `pub(..)`.
    loop {
        if at(i) == "#" {
            i += 1;
            if at(i) == "!" {
                i += 1;
            }
            i = past_group(tokens, i);
        } else if at(i) == "pub" {
            i += 1;
            if at(i) == "(" {
                i = past_group(tokens, i);
            }
        } else {
            break;
        }
    }
    // A function's qualifiers, `const fn` among them, and `extern "C"`.
    loop {
        match at(i) {
            "async" | "unsafe" | "default" => i += 1,
            "const" if matches!(at(i + 1), "fn" | "unsafe" | "async" | "extern") => i += 1,
            "extern" => {
                i += 1;
                if at(i).starts_with('"') {
                    i += 1;
                }
            }
            _ => break,
        }
    }
    match at(i) {
        "fn" | "const" | "static" | "struct" | "enum" | "union" | "type" | "trait" | "mod" => {
            let named = if at(i + 1) == "mut" { at(i + 2) } else { at(i + 1) };
            Kind::Defines(named.to_string(), at(i) == "fn")
        }
        "macro_rules" if at(i + 1) == "!" => Kind::Defines(at(i + 2).to_string(), false),
        "impl" => {
            let header = tokens[i..].iter().take_while(|token| *token != "{");
            Kind::Implements(
                words(&header.cloned().collect::<Vec<_>>())
                    .map(str::to_string)
                    .collect(),
            )
        }
        "use" => {
            let mut bindings = Vec::new();
            let mut j = i + 1;
            use_tree(tokens, &mut j, String::new(), &mut bindings);
            Kind::Uses(bindings)
        }
        _ => Kind::Other,
    }
}

/// The index past the bracket group that opens at `i`, or `i` if none opens there.
fn past_group(tokens: &[String], i: usize) -> usize {
    if !matches!(tokens.get(i).map(String::as_str), Some("[" | "(" | "{")) {
        return i;
    }
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(i) {
        match token.as_str() {
            "[" | "(" | "{" => depth += 1,
            "]" | ")" | "}" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// The names one `use` tree binds, from `i`, each with the path it is bound to.
fn use_tree(tokens: &[String], i: &mut usize, prefix: String, out: &mut Vec<(String, String)>) {
    let mut path = prefix;
    let mut last = String::new();
    while let Some(token) = tokens.get(*i).map(String::as_str) {
        match token {
            "{" => {
                *i += 1;
                loop {
                    if tokens.get(*i).is_none_or(|t| t == "}") {
                        *i += 1;
                        return;
                    }
                    use_tree(tokens, i, path.clone(), out);
                    match tokens.get(*i).map(String::as_str) {
                        Some(",") => *i += 1,
                        Some("}") => {
                            *i += 1;
                            return;
                        }
                        _ => return,
                    }
                }
            }
            "*" => {
                *i += 1;
                out.push(("*".to_string(), format!("{path}*")));
                return;
            }
            "::" => {
                path.push_str("::");
                *i += 1;
            }
            "," | "}" | ";" => {
                if !last.is_empty() {
                    out.push((last, path));
                }
                return;
            }
            "as" => {
                let alias = tokens.get(*i + 1).cloned().unwrap_or_default();
                *i += 2;
                out.push((alias, path));
                return;
            }
            word => {
                path.push_str(word);
                // `self` in a list binds the name of the path it ends.
                last = if word == "self" {
                    path.trim_end_matches("::self")
                        .rsplit("::")
                        .next()
                        .unwrap_or_default()
                        .to_string()
                } else {
                    word.to_string()
                };
                *i += 1;
            }
        }
    }
    if !last.is_empty() {
        out.push((last, path));
    }
}

/// Cases of the scenario's code, run by `temper-v2 ledger-check` as its other cases are: each pair of texts of one
/// file, and whether the scenario `it` is the same in both.
pub fn cases() -> (usize, Vec<String>) {
    const BASE: &str = "use super::{thing, other};\nuse crate::shared::*;\n\nconst N: u32 = 1;\n\nstruct Kept(u32);\n\n\
                        impl Kept {\n    fn add(&mut self) { self.0 += N; }\n}\n\nfn helper(kept: &mut Kept) { \
                        kept.add(); thing(N); }\n\n/// The scenario.\npub fn it(seed: u64) { let mut kept = Kept(0); \
                        helper(&mut kept); }\n\npub fn sibling(seed: u64) { other(seed); }\n\npub const SCENARIOS: \
                        &[Entry] = &[Entry { name: \"it\", run: it }];\n";
    let edit = |from: &str, to: &str| BASE.replacen(from, to, 1);
    let cases: Vec<(&str, String, bool)> = vec![
        ("nothing changes", BASE.to_string(), true),
        (
            "a sibling scenario's body changes",
            edit("other(seed);", "other(seed + 1);"),
            true,
        ),
        (
            "a sibling scenario is added to the list",
            edit("run: it }", "run: it }, Entry { name: \"new\", run: new }"),
            true,
        ),
        ("a new module is declared", format!("mod added;\n{BASE}"), true),
        (
            "a new function is added",
            format!("{BASE}fn added() {{ other(1); }}\n"),
            true,
        ),
        (
            "another name is added to a use list it reaches",
            edit("{thing, other}", "{thing, other, more}"),
            true,
        ),
        (
            "its doc comment changes",
            edit("/// The scenario.", "/// The scenario, said again."),
            true,
        ),
        (
            "only whitespace between items changes",
            edit("\n\npub fn sibling", "\n\n\npub fn sibling"),
            true,
        ),
        (
            "its own body changes",
            edit("helper(&mut kept); }", "helper(&mut kept); helper(&mut kept); }"),
            false,
        ),
        (
            "a helper it calls changes",
            edit("kept.add(); thing(N);", "thing(N);"),
            false,
        ),
        (
            "a constant it reaches changes",
            edit("const N: u32 = 1;", "const N: u32 = 2;"),
            false,
        ),
        (
            "an impl of a type it reaches changes",
            edit("self.0 += N;", "self.0 += N + N;"),
            false,
        ),
        (
            "a use it reaches is bound to another path",
            edit(
                "use super::{thing, other};",
                "use super::other;\nuse crate::elsewhere::thing;",
            ),
            false,
        ),
        (
            "a glob use changes",
            edit("crate::shared::*", "crate::others::*"),
            false,
        ),
        (
            "an attribute is added to it",
            edit("pub fn it(", "#[inline]\npub fn it("),
            false,
        ),
        (
            "it is gone from the file",
            edit("pub fn it(seed: u64)", "pub fn it_was(seed: u64)"),
            false,
        ),
    ];
    let before = scenario_code(BASE, "it");
    let mut broken = Vec::new();
    for (what, after, same) in &cases {
        if (scenario_code(after, "it") == before) != *same {
            let verdict = if *same {
                "must be the same, and was not"
            } else {
                "must differ, and did not"
            };
            broken.push(format!("the scenario's code: when {what}, it {verdict}"));
        }
    }
    let whole = "fn scenario() {}\n";
    if scenario_code(whole, "it") == scenario_code("fn scenario() { edited(); }\n", "it") {
        broken.push("the scenario's code: a file with no function of its name is not compared whole".to_string());
    }
    (cases.len() + 1, broken)
}
