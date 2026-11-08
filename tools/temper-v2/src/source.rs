//! Reads Rust source as tokens, so a comment or a string can't hide or fake what a rule looks for.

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

/// Every path reached through `std`, with `use` groups spread out: `std::{fs, time::Instant}`
/// gives `fs` and `time::Instant`. `use std as other` and `extern crate std` give `as`.
pub fn std_paths(tokens: &[String]) -> Vec<String> {
    let mut paths = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token != "std" {
            continue;
        }
        match tokens.get(i + 1).map(String::as_str) {
            Some("::") => {
                spread(tokens, i + 2, String::new(), &mut paths);
            }
            Some("as" | ";") => paths.push("as".to_string()),
            _ => {}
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

/// Every `.rs` file under `dir`, sorted, skipping build output.
pub fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else { continue };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                if entry.file_name() != "target" {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}
