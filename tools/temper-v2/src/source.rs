//! Reads Rust source as tokens, so a comment or a string can't hide or fake what a rule looks for.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Scan {
    pub tokens: Vec<String>,
    pub comments: Vec<String>,
}

pub fn scan(src: &str) -> Scan {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Scan {
        tokens: Vec::new(),
        comments: Vec::new(),
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && next == Some('/') {
            let end = (i..chars.len()).find(|&j| chars[j] == '\n').unwrap_or(chars.len());
            out.comments.push(chars[i..end].iter().collect());
            i = end;
        } else if c == '/' && next == Some('*') {
            let end = block_comment_end(&chars, i);
            out.comments.push(chars[i..end].iter().collect());
            i = end;
        } else if c == '"' {
            i = string_end(&chars, i);
        } else if c == '\'' {
            i = quote_end(&chars, i);
        } else if is_word(c) {
            let start = i;
            while chars.get(i).copied().is_some_and(is_word) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let after = chars.get(i).copied();
            if matches!(word.as_str(), "r" | "br" | "cr") && matches!(after, Some('"' | '#')) {
                let quote_at = (i..chars.len()).find(|&j| chars[j] != '#').unwrap_or(chars.len());
                if chars.get(quote_at) == Some(&'"') {
                    i = raw_string_end(&chars, quote_at, quote_at - i);
                } else {
                    i = quote_at; // A raw identifier: the word after `r#` is the token.
                }
            } else if matches!(word.as_str(), "b" | "c") && after == Some('"') {
                i = string_end(&chars, i);
            } else if word == "b" && after == Some('\'') {
                i = quote_end(&chars, i);
            } else {
                out.tokens.push(word);
            }
        } else if c == ':' && next == Some(':') {
            out.tokens.push("::".to_string());
            i += 2;
        } else {
            out.tokens.push(c.to_string());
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
    i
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
    i
}

fn raw_string_end(chars: &[char], quote_at: usize, hashes: usize) -> usize {
    let mut i = quote_at + 1;
    while i < chars.len() {
        if chars[i] == '"' && (1..=hashes).all(|n| chars.get(i + n) == Some(&'#')) {
            return i + 1 + hashes;
        }
        i += 1;
    }
    i
}

/// Past a char literal, or past just the quote of a lifetime.
fn quote_end(chars: &[char], start: usize) -> usize {
    if chars.get(start + 1) == Some(&'\\') {
        let mut i = start + 3;
        while i < chars.len() && chars[i] != '\'' {
            i += 1;
        }
        i + 1
    } else if chars.get(start + 2) == Some(&'\'') {
        start + 3
    } else {
        start + 1
    }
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

/// The files under `dir` that hold code: all of them but manifests and prose, read as Rust whatever
/// their extension, because `include!` takes any name.
pub fn source_files(dir: &Path, root: &Path) -> Vec<PathBuf> {
    let is_code = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default();
        name != "Cargo.toml" && name != "Cargo.lock" && path.extension().is_none_or(|e| e != "md")
    };
    all_files(dir, root).into_iter().filter(is_code).collect()
}
