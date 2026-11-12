//! Reads Rust source as rustc's own lexer does, so a comment or a string can't hide or fake what a
//! rule looks for. Each branch follows a branch of `rustc_lexer`. Where the two could still part, the
//! rules refuse what would let them: another edition, non-ASCII outside a literal, and a literal or
//! comment that never closes, which rustc refuses too.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Scan {
    /// Words and punctuation, and each literal or lifetime as one token, its quote included.
    pub tokens: Vec<String>,
    /// Where each token lies, as the range of its characters in the source, a BOM left out.
    pub spans: Vec<(usize, usize)>,
    pub comments: Vec<String>,
    /// A literal or comment ran off the end of the file, so this scan lost its place.
    pub unterminated: bool,
}

/// Where a literal or comment that never closes ends.
const NEVER: usize = usize::MAX;

pub fn scan(src: &str) -> Scan {
    let chars: Vec<char> = src.strip_prefix('\u{feff}').unwrap_or(src).chars().collect();
    let piece = |from: usize, to: usize| -> String { chars[from..to].iter().collect() };
    let mut out = Scan {
        tokens: Vec::new(),
        spans: Vec::new(),
        comments: Vec::new(),
        unterminated: false,
    };
    let mut i = shebang_end(&chars);
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && matches!(next, Some('/' | '*')) {
            let end = if next == Some('/') {
                line_end(&chars, i)
            } else {
                block_comment_end(&chars, i)
            };
            if end == NEVER {
                out.unterminated = true;
                break;
            }
            out.comments.push(piece(i, end));
            i = end;
        } else if let Some(end) = literal_end(&chars, i) {
            if end == NEVER {
                out.unterminated = true;
                break;
            }
            out.tokens.push(piece(i, end));
            out.spans.push((i, end));
            i = end;
        } else if is_word(c) {
            let raw = c == 'r' && next == Some('#') && chars.get(i + 2).copied().is_some_and(is_word_start);
            let start = if raw { i + 2 } else { i };
            i = word_end(&chars, start);
            out.tokens.push(piece(start, i));
            out.spans.push((start, i));
        } else if c == ':' && next == Some(':') {
            out.tokens.push("::".to_string());
            out.spans.push((i, i + 2));
            i += 2;
        } else {
            out.tokens.push(c.to_string());
            out.spans.push((i, i + 1));
            i += 1;
        }
    }
    out
}

/// A name that stays one plain word, so it can't reach outside `checks/` or into a result line.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn word_end(chars: &[char], start: usize) -> usize {
    (start..chars.len())
        .find(|&i| !is_word(chars[i]))
        .unwrap_or(chars.len())
}

fn line_end(chars: &[char], start: usize) -> usize {
    (start..chars.len()).find(|&i| chars[i] == '\n').unwrap_or(chars.len())
}

/// A file's first line is a shebang if it opens with `#!` and what follows, past white space and
/// plain comments, is not `[`. rustc drops that line, whatever it holds.
fn shebang_end(chars: &[char]) -> usize {
    if !chars.starts_with(&['#', '!']) {
        return 0;
    }
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut i = 2;
    loop {
        if at(i).is_whitespace() {
            i += 1;
        } else if at(i) == '/' && at(i + 1) == '/' && at(i + 2) != '!' && (at(i + 2) != '/' || at(i + 3) == '/') {
            i = line_end(chars, i);
        } else if at(i) == '/'
            && at(i + 1) == '*'
            && at(i + 2) != '!'
            && (at(i + 2) != '*' || matches!(at(i + 3), '*' | '/'))
        {
            i = block_comment_end(chars, i);
        } else {
            break;
        }
    }
    if at(i) == '[' { 0 } else { line_end(chars, 0) }
}

fn block_comment_end(chars: &[char], start: usize) -> usize {
    let mut depth = 0;
    let mut i = start;
    while i < chars.len() {
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            depth += 1;
            i += 2;
        } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    NEVER
}

/// The end of the literal or lifetime that starts at `i`, if one does, its suffix included.
fn literal_end(chars: &[char], i: usize) -> Option<usize> {
    let c = chars[i];
    let end = if c == '"' {
        string_end(chars, i)
    } else if c == '\'' {
        quote_end(chars, i)
    } else if is_word_start(c) {
        let word_end = word_end(chars, i);
        let word: String = chars[i..word_end].iter().collect();
        match (word.as_str(), chars.get(word_end)) {
            ("r" | "br" | "cr", Some('"' | '#')) => {
                let quote_at = (word_end..chars.len()).find(|&j| chars[j] != '#')?;
                if chars[quote_at] != '"' {
                    return None; // A raw identifier.
                }
                raw_string_end(chars, quote_at, quote_at - word_end)
            }
            ("b" | "c", Some('"')) => string_end(chars, word_end),
            ("b", Some('\'')) => char_end(chars, word_end + 1),
            _ => return None,
        }
    } else {
        return None;
    };
    // `"a"r` is a string with a suffix: the `r` opens nothing.
    let suffix = end != NEVER && chars.get(end).copied().is_some_and(is_word_start);
    Some(if suffix { word_end(chars, end) } else { end })
}

fn string_end(chars: &[char], start: usize) -> usize {
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '"' => return i + 1,
            _ => i += 1,
        }
    }
    NEVER
}

fn raw_string_end(chars: &[char], quote_at: usize, hashes: usize) -> usize {
    let mut i = quote_at + 1;
    while i < chars.len() {
        if chars[i] == '"' && (1..=hashes).all(|n| chars.get(i + n) == Some(&'#')) {
            return i + 1 + hashes;
        }
        i += 1;
    }
    NEVER
}

/// Past a lifetime, or a char literal. `'r"a"` is the lifetime `'r` and then a string: a quote before
/// a word is a lifetime unless the quote closes one character later.
fn quote_end(chars: &[char], start: usize) -> usize {
    let first = chars.get(start + 1).copied().unwrap_or('\0');
    let second = chars.get(start + 2).copied();
    if second == Some('\'') || !(is_word_start(first) || first.is_ascii_digit()) {
        return char_end(chars, start + 1);
    }
    let raw = first == 'r' && second == Some('#') && chars.get(start + 3).copied().is_some_and(is_word_start);
    let end = word_end(chars, if raw { start + 3 } else { start + 1 });
    if chars.get(end) == Some(&'\'') { end + 1 } else { end }
}

/// The end of a char literal whose body starts at `start`.
fn char_end(chars: &[char], start: usize) -> usize {
    let first = chars.get(start).copied();
    if chars.get(start + 1) == Some(&'\'') && first != Some('\\') {
        return start + 2;
    }
    let mut i = start;
    while let Some(&c) = chars.get(i) {
        match c {
            '\'' => return i + 1,
            '/' => return NEVER,
            '\n' if chars.get(i + 1) != Some(&'\'') => return NEVER,
            '\\' => i += 2,
            _ => i += 1,
        }
    }
    NEVER
}

/// Each attribute's tokens, inner or outer, inside its brackets.
pub fn attributes(tokens: &[String]) -> Vec<&[String]> {
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token != "#" {
            continue;
        }
        let bang = tokens.get(i + 1).is_some_and(|t| t == "!");
        let open = if bang { i + 2 } else { i + 1 };
        if tokens.get(open).is_none_or(|t| t != "[") {
            continue;
        }
        let mut depth = 0;
        for (j, inner) in tokens.iter().enumerate().skip(open) {
            match inner.as_str() {
                "[" => depth += 1,
                "]" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                found.push(&tokens[open + 1..j]);
                break;
            }
        }
    }
    found
}

/// A `#` that opens no attribute. Handed to a macro with its brackets apart, it writes one that no
/// reader or lint sees.
pub fn has_loose_hash(tokens: &[String]) -> bool {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    (0..tokens.len()).any(|i| word(i) == "#" && word(i + 1) != "[" && !(word(i + 1) == "!" && word(i + 2) == "["))
}

/// Is `#![no_std]` written as itself at the top level? Under a `cfg_attr` it would hold only for
/// the targets that `cfg_attr` names.
pub fn has_no_std(tokens: &[String]) -> bool {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "{" | "(" => depth += 1,
            "}" | ")" => depth -= 1,
            "#" if depth == 0 => {
                let next: Vec<&str> = tokens[i + 1..].iter().take(4).map(String::as_str).collect();
                if next == ["!", "[", "no_std", "]"] {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Every use of `std`, with `use` groups spread out: `std::{fs, time::Instant}` gives `fs` and
/// `time::Instant`. A `std` that no path follows, such as `use std as other` or a macro given `std`,
/// gives an empty string, since no scan can follow where it goes.
pub fn std_uses(tokens: &[String]) -> Vec<String> {
    let mut paths = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token != "std" {
            continue;
        }
        if tokens.get(i + 1).is_some_and(|t| t == "::") {
            spread(tokens, i + 2, String::new(), &mut paths);
        } else {
            paths.push(String::new());
        }
    }
    paths
}

/// Collects the paths starting at token `i`, under `prefix`, and returns where it stopped.
fn spread(tokens: &[String], mut i: usize, mut path: String, paths: &mut Vec<String>) -> usize {
    loop {
        match tokens.get(i).map(String::as_str) {
            Some("{") => {
                i += 1;
                loop {
                    i = spread(tokens, i, path.clone(), paths);
                    while !matches!(tokens.get(i).map(String::as_str), Some("," | "}") | None) {
                        i += 1;
                    }
                    if tokens.get(i).map(String::as_str) != Some(",") {
                        return i + 1;
                    }
                    i += 1;
                    if tokens.get(i).map(String::as_str) == Some("}") {
                        return i + 1;
                    }
                }
            }
            Some("*") => {
                path.push('*');
                paths.push(path);
                return i + 1;
            }
            Some(word) if word.chars().all(is_word) => {
                path.push_str(word);
                i += 1;
                if tokens.get(i).map(String::as_str) != Some("::") {
                    paths.push(path);
                    return i;
                }
                path.push_str("::");
                i += 1;
            }
            _ => {
                paths.push(path);
                return i;
            }
        }
    }
}

/// Every file under `dir`, whatever its name or its directory's name, and through symlinks, since
/// rustc reads any of them: only the build output under `root` is left out.
pub fn all_files(dir: &Path, root: &Path) -> Vec<PathBuf> {
    let build_output = root.join("target");
    let mut files = Vec::new();
    let mut visited = BTreeSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        if next == build_output || !visited.insert(next.canonicalize().unwrap_or_else(|_| next.clone())) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&next) else { continue };
        for path in entries.filter_map(|e| e.ok()).map(|e| e.path()) {
            if path.is_dir() {
                pending.push(path);
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// The Rust files under `dir`. What `include!` or `#[path]` brings in under any other name, only the
/// compiler can say: see `structure::compiler_reads`.
pub fn source_files(dir: &Path, root: &Path) -> Vec<PathBuf> {
    let is_rust = |path: &PathBuf| path.extension().is_some_and(|e| e == "rs");
    all_files(dir, root).into_iter().filter(is_rust).collect()
}
