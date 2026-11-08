//! What the checks of C-03 and C-04 share: the workspace's crates, and what `scan` drops or does not
//! say about a file's tokens.
//!
//! `structure/app_input.rs` and `structure/limits.rs` are each a program of its own, which its script
//! builds alone, so neither is a module of `temper-v2`. They share the tool's own scanner and JSON
//! reader through this file. Exit 1 means a rule is broken; exit 2 means the check could not run. Both
//! fail the gate, but only exit 1 catches a plant.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[path = "../json.rs"]
pub mod json;
#[path = "../source.rs"]
pub mod source;
#[path = "../toml.rs"]
pub mod toml;

use json::Json;
use source::{Scan, source_files};

/// A file's tokens with no literal among them: these rules read the code around a literal, and
/// `string_literals` reads the literal.
pub fn scan(text: &str) -> Scan {
    let is_literal = |token: &String| {
        let unprefixed = token.trim_start_matches(['b', 'c', 'r']);
        // A `#` after a prefix opens a raw string. On its own, it opens an attribute.
        let is_raw = unprefixed.starts_with('#') && unprefixed.len() < token.len();
        unprefixed.starts_with(['"', '\'']) || is_raw
    };
    let mut scanned = source::scan(text);
    scanned.tokens.retain(|token| !is_literal(token));
    scanned
}

pub type Result<T> = std::result::Result<T, String>;

/// A workspace crate, as `checks/crates.txt` classes it.
pub struct Crate {
    pub name: String,
    pub dir: PathBuf,
    /// The packages it links, past those only its tests or its build use.
    pub dependencies: Vec<String>,
    class: Option<String>,
    may: Vec<String>,
}

impl Crate {
    /// A crate that file does not list counts as the kernel, so a new one is not a way past the rules.
    pub fn is_kernel(&self) -> bool {
        !matches!(self.class.as_deref(), Some("harness" | "tool"))
    }

    pub fn is_core(&self) -> bool {
        self.class.as_deref() == Some("core")
    }

    pub fn is_tool(&self) -> bool {
        self.class.as_deref() == Some("tool")
    }

    pub fn may(&self, what: &str) -> bool {
        self.may.iter().any(|may| may == what)
    }
}

pub struct Workspace {
    pub root: PathBuf,
    pub crates: Vec<Crate>,
}

pub fn workspace() -> Result<Workspace> {
    let toplevel = run(Command::new("git").args(["rev-parse", "--show-toplevel"]), "git")?;
    let root = PathBuf::from(toplevel.trim());
    let listed = fs::read_to_string(root.join("checks/crates.txt")).map_err(|e| format!("checks/crates.txt: {e}"))?;
    let metadata = run(
        Command::new("cargo")
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(&root),
        "cargo metadata",
    )?;
    let metadata = Json::parse(&metadata).map_err(|e| format!("cargo metadata: {e}"))?;
    let mut crates = Vec::new();
    for package in metadata.get("packages").arr() {
        let name = package.get("name").str().unwrap_or_default().to_string();
        let manifest = PathBuf::from(package.get("manifest_path").str().unwrap_or_default());
        let dir = real_path(manifest.parent().unwrap_or(Path::new(".")));
        let line = listed
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .find(|words| words.first() == Some(&"crate") && words.get(1) == Some(&name.as_str()));
        let is_linked = |dep: &&Json| dep.get("kind").str().is_none();
        let dependencies = package.get("dependencies").arr().iter().filter(is_linked);
        let dependencies = dependencies.filter_map(|dep| dep.get("name").str()).map(str::to_string).collect();
        crates.push(Crate {
            name,
            dir,
            dependencies,
            class: line
                .as_ref()
                .and_then(|words| words.get(2))
                .map(|class| class.to_string()),
            may: line
                .iter()
                .flat_map(|words| words.iter().skip(3))
                .map(|may| may.to_string())
                .collect(),
        });
    }
    Ok(Workspace { root, crates })
}

pub fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn run(command: &mut Command, what: &str) -> Result<String> {
    let out = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{what}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{what}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// The files of a directory as path and tokens. Every file counts, whatever its name, since a macro's
/// input or `include!` can bring it in.
pub fn scans(root: &Path, dir: &Path) -> Vec<(String, Scan)> {
    let mut found = Vec::new();
    for path in source_files(dir, root) {
        if let Ok(bytes) = fs::read(&path) {
            let shown = path.strip_prefix(root).unwrap_or(&path).display().to_string();
            found.push((shown, scan(&String::from_utf8_lossy(&bytes))));
        }
    }
    found
}

/// Reports each broken rule, and ends with the exit code that says what happened.
pub fn finish(check: &str, outcome: Result<Vec<String>>) -> ExitCode {
    match outcome {
        Ok(broken) if broken.is_empty() => {
            println!("{check}: ok");
            ExitCode::SUCCESS
        }
        Ok(broken) => {
            for line in broken {
                println!("{check}: {line}");
            }
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("{check}: {message}");
            ExitCode::from(2)
        }
    }
}

// ---- constant items ----

/// One `const` or `static` item with a value.
pub struct Item {
    pub keyword: usize,
    pub name_at: usize,
    pub name: String,
    pub ty: Range<usize>,
    pub init: Range<usize>,
    /// Past its closing `;`.
    pub end: usize,
    /// How many braces it sits inside.
    pub depth: usize,
}

pub fn constant_items(tokens: &[String]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut depth = 0_usize;
    for (keyword, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "{" => depth += 1,
            "}" => depth = depth.saturating_sub(1),
            "const" | "static" => items.extend(constant_item(tokens, keyword, depth)),
            _ => {}
        }
    }
    items
}

/// Which tokens sit in a `const _` item. What one asserts holds when the build runs, and no input ever
/// reaches it, so it is how a relation SPEC states between two limits fails the build.
pub fn build_time_checks(tokens: &[String]) -> Vec<bool> {
    let mut marked = vec![false; tokens.len()];
    for item in constant_items(tokens).iter().filter(|item| item.name == "_") {
        marked[item.keyword..item.end].fill(true);
    }
    marked
}

fn constant_item(tokens: &[String], keyword: usize, depth: usize) -> Option<Item> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let name_at = if word(keyword + 1) == "mut" {
        keyword + 2
    } else {
        keyword + 1
    };
    let is_name = word(name_at).starts_with(|c: char| c.is_alphabetic() || c == '_');
    if !is_name || word(name_at + 1) != ":" {
        return None;
    }
    let ty_start = name_at + 2;
    let equals = end_of_type(tokens, ty_start)?;
    let mut end = equals + 1;
    let mut inner = 0;
    while word(end) != ";" || inner != 0 {
        match word(end) {
            "" => return None,
            "(" | "[" | "{" => inner += 1,
            ")" | "]" | "}" => inner -= 1,
            _ => {}
        }
        end += 1;
    }
    Some(Item {
        keyword,
        name_at,
        name: word(name_at).to_string(),
        ty: ty_start..equals,
        init: equals + 1..end,
        end: end + 1,
        depth,
    })
}

/// The `=` that ends a constant's type. A const generic, or a constant with no value, has none.
fn end_of_type(tokens: &[String], start: usize) -> Option<usize> {
    let mut inner = 0;
    for i in start..tokens.len() {
        match tokens[i].as_str() {
            ">" if tokens[i - 1] == "-" => {}
            "<" | "(" | "[" => inner += 1,
            ">" | ")" | "]" if inner > 0 => inner -= 1,
            "=" if inner == 0 => return Some(i),
            ";" | "," | ">" | ")" | "]" | "{" | "}" if inner == 0 => return None,
            _ => {}
        }
    }
    None
}

/// The bracket that closes the one at `open`.
pub fn closer(tokens: &[String], open: usize) -> Option<usize> {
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

// ---- numbers ----

/// A number's value. A number too big to read, or a float's exponent, counts as big.
pub fn number(token: &str) -> Option<u128> {
    if !token.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let clean: String = token.chars().filter(|c| *c != '_').collect();
    let (digits, radix) = match clean.get(..2) {
        Some("0x") => (&clean[2..], 16),
        Some("0o") => (&clean[2..], 8),
        Some("0b") => (&clean[2..], 2),
        _ => (clean.as_str(), 10),
    };
    let end = digits.find(|c: char| !c.is_digit(radix)).unwrap_or(digits.len());
    if digits[end..].starts_with(['e', 'E']) {
        return Some(u128::MAX);
    }
    Some(u128::from_str_radix(&digits[..end], radix).unwrap_or(u128::MAX))
}

// ---- string literals ----

/// A string in the source, which `scan` drops so that it can't fake a token. Some rules need to read
/// what one says.
pub struct Literal {
    /// Where its opening quote is, as a count of chars.
    at: usize,
    pub text: String,
}

impl Literal {
    /// How many tokens `scan` gives before this literal, which is the index of what follows it.
    pub fn tokens_before(&self, source: &str) -> usize {
        let before: String = source.chars().take(self.at).collect();
        scan(&before).tokens.len()
    }
}

pub fn string_literals(source: &str) -> Vec<Literal> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        match chars[i] {
            '/' if next == Some('/') => {
                i = (i..chars.len()).find(|&j| chars[j] == '\n').unwrap_or(chars.len());
            }
            '/' if next == Some('*') => i = past_block_comment(&chars, i),
            '"' => {
                let end = closing_quote(&chars, i);
                found.push(Literal {
                    at: i,
                    text: chars[i + 1..end].iter().collect(),
                });
                i = end + 1;
            }
            '\'' => i = past_quote(&chars, i),
            c if c.is_alphanumeric() || c == '_' => {
                let start = i;
                while chars.get(i).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let quote_at = (i..chars.len()).find(|&j| chars[j] != '#').unwrap_or(chars.len());
                if matches!(word.as_str(), "r" | "br" | "cr") && chars.get(quote_at) == Some(&'"') {
                    let hashes = quote_at - i;
                    let closes = |j: &usize| chars[*j] == '"' && (1..=hashes).all(|n| chars.get(j + n) == Some(&'#'));
                    let end = (quote_at + 1..chars.len()).find(closes).unwrap_or(chars.len());
                    found.push(Literal {
                        at: start,
                        text: chars[quote_at + 1..end].iter().collect(),
                    });
                    i = end + 1 + hashes;
                }
            }
            _ => i += 1,
        }
    }
    found
}

fn past_block_comment(chars: &[char], start: usize) -> usize {
    let mut depth = 0;
    let mut i = start;
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        if chars[i] == '/' && next == Some('*') {
            depth += 1;
            i += 2;
        } else if chars[i] == '*' && next == Some('/') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                break;
            }
        } else {
            i += 1;
        }
    }
    i
}

fn closing_quote(chars: &[char], start: usize) -> usize {
    let mut i = start + 1;
    while i < chars.len() && chars[i] != '"' {
        i += if chars[i] == '\\' { 2 } else { 1 };
    }
    i.min(chars.len())
}

/// Past a char literal, or past just the quote of a lifetime.
fn past_quote(chars: &[char], start: usize) -> usize {
    if chars.get(start + 1) == Some(&'\\') {
        let close = (start + 2..chars.len()).find(|&j| chars[j] == '\'');
        close.map_or(chars.len(), |j| j + 1)
    } else if chars.get(start + 2) == Some(&'\'') {
        start + 3
    } else {
        start + 1
    }
}
