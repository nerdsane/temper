//! `checks/43-no-issuer` (S-AUTH-09): the kernel holds no code or key that issues credentials.
//!
//! An issuer is a plugin, a separate program outside the kernel's crates, so the kernel can only
//! verify. This reads the resolved crate graph and every file of every kernel crate, as tokens:
//!
//! - no kernel crate is an issuer, or links an issuer or a library made to issue credentials;
//! - an issuer's crate is a program;
//! - no name in a kernel crate says it makes a credential, signs, or holds a key to sign with;
//! - no file in a kernel crate holds a private key.
//!
//! Two things the kernel does are not issuing, so they pass. Minting a link value with its grant
//! (S-POLICY-11): a name that says `link` is about one. Recording the platform issuer at a cluster's
//! first start (S-CLUSTER-02): `issuer` alone only names what the kernel verifies against.
//!
//! The kernel means v2's own crates, so walks stop at the pinned runtime (SPEC, section 0). The rules
//! read names, and a function that makes a credential under a name saying nothing of it, with no
//! signing call and no signing library, is out of their reach.
//!
//! The script builds this file alone, as a program, so it is not a module of `temper-v2`. It shares
//! the tool's own scanner and JSON reader. Exit 1 means a rule is broken; exit 2 means the check could
//! not run. Both fail a landing, but only exit 1 catches a plant.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../json.rs"]
mod json;
#[allow(dead_code)]
#[path = "../source.rs"]
mod source;

use json::Json;
use source::{scan, source_files};

type Result<T> = std::result::Result<T, String>;

/// The pinned runtime. Nothing else under `vendor/` counts as it.
const PINNED: &str = "vendor/temperd";
/// A crate of these classes is the kernel, and so is a crate `checks/crates.txt` does not list.
const KERNEL_CLASSES: [&str; 2] = ["core", "kernel"];
/// Libraries that exist to make tokens or certificates. A kernel crate that verifies needs a primitive
/// and none of these, whose signing half would be code in the kernel that issues.
const ISSUING_LIBRARIES: [&str; 12] = [
    "biscuit",
    "biscuit-auth",
    "frank_jwt",
    "josekit",
    "jsonwebtoken",
    "jwt",
    "jwt-compact",
    "jwt-simple",
    "oxide-auth",
    "pasetors",
    "rcgen",
    "rusty_paseto",
];
/// What a crate's name says when it is an issuer.
const ISSUERS: [&str; 4] = ["issuer", "issuers", "mint", "minter"];

/// Words that mean making a credential, whatever is made. Past forms stay out: `issued_at` and
/// `signed_token` are what a verifier reads.
const ISSUING: [&str; 12] = [
    "issue", "issues", "issuing", "mint", "mints", "minting", "sign", "signs", "signing", "forge", "forges", "forging",
];
/// Words that mean making something, so they count only beside a word that can't mean anything else.
const MAKING: [&str; 15] = [
    "boot",
    "bootstrap",
    "build",
    "create",
    "derive",
    "generate",
    "grant",
    "init",
    "make",
    "produce",
    "provision",
    "rotate",
    "seed",
    "start",
    "startup",
];
/// Words that can only mean a credential.
const CREDENTIALS: [&str; 11] = [
    "apikey",
    "cred",
    "credential",
    "credentials",
    "creds",
    "jws",
    "jwt",
    "jwts",
    "macaroon",
    "macaroons",
    "paseto",
];
/// A parser has tokens too, so this counts only beside a word for issuing or for who holds it, unless
/// one of `TOKEN_KINDS` says it is a credential.
const TOKENS: [&str; 2] = ["token", "tokens"];
const TOKEN_KINDS: [&str; 7] = ["access", "api", "auth", "bearer", "id", "refresh", "session"];
/// Words for what a credential can be, which count only beside a word for issuing.
const LIKE_CREDENTIALS: [&str; 8] = [
    "cert",
    "certificate",
    "certificates",
    "certs",
    "pass",
    "passes",
    "session",
    "sessions",
];
/// Who v1's boot made a credential for. No caller kind has these names, so the kernel has no reason to
/// name such a credential except to make one or to check one.
const HOLDERS: [&str; 4] = ["admin", "bootstrap", "operator", "superuser"];
/// The start of a word that says a name only reads what it is given.
const READING: [&str; 11] = [
    "check", "decod", "expir", "pars", "present", "read", "refus", "reject", "revok", "valid", "verif",
];

fn main() -> ExitCode {
    match broken_rules() {
        Ok((broken, _)) if !broken.is_empty() => {
            for line in broken {
                println!("no-issuer: {line}");
            }
            println!("no-issuer: an issuer is a separate program, and the kernel can only verify (S-AUTH-09)");
            ExitCode::FAILURE
        }
        Ok((_, read)) => {
            println!("no-issuer: read {read} files of the kernel's crates: ok");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("no-issuer: {message}");
            ExitCode::from(2)
        }
    }
}

/// Each broken rule, and how many files were read. A check that read nothing has not answered, so it
/// is an error: v1's dependency check passed when its query failed.
fn broken_rules() -> Result<(Vec<String>, usize)> {
    let metadata = cargo_metadata()?;
    let root = metadata.get("workspace_root").str();
    let root = real_path(Path::new(root.ok_or("cargo metadata names no workspace root")?));
    let classes = classes(&root)?;
    let packages = packages(&metadata, &root.join(PINNED));
    let members = metadata.get("workspace_members").arr().iter().filter_map(Json::str);

    let mut broken = Vec::new();
    let mut kernel_dirs = BTreeSet::new();
    for id in members {
        let member = packages.get(id).ok_or(format!("cargo metadata has no package {id}"))?;
        let class = classes.get(&member.name);
        let in_kernel = class.is_none_or(|class| KERNEL_CLASSES.contains(&class.as_str()));
        if is_an_issuer(&member.name) {
            if in_kernel {
                broken.push(format!("{} is an issuer among the kernel's crates", member.name));
            }
            if !member.is_program {
                broken.push(format!("{} is an issuer and not a separate program", member.name));
            }
        }
        if !in_kernel {
            continue;
        }
        for linked in linked_from(&packages, id) {
            if ISSUING_LIBRARIES.contains(&linked.name.as_str()) {
                broken.push(format!(
                    "{} links {}, made to issue credentials",
                    member.name, linked.name
                ));
            }
            if linked.name != member.name && is_an_issuer(&linked.name) {
                broken.push(format!("{} links the issuer {}", member.name, linked.name));
            }
            if !linked.from_outside {
                kernel_dirs.insert(linked.dir.clone());
            }
        }
    }

    let mut read = 0;
    for dir in &kernel_dirs {
        for path in source_files(dir, &root) {
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = String::from_utf8_lossy(&bytes);
            let shown = path.strip_prefix(&root).unwrap_or(&path).display();
            if text.contains("PRIVATE KEY-----") {
                broken.push(format!("{shown} holds a private key"));
            }
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            for (name, why) in names_that_issue(&scan(&text).tokens, &stem) {
                broken.push(format!("{shown}: {name} {why}"));
            }
            read += 1;
        }
    }
    if read == 0 {
        return Err("found no file of any kernel crate to read".to_string());
    }
    Ok((broken, read))
}

// ---- the crate graph ----

struct Package {
    name: String,
    dir: PathBuf,
    /// From a registry or git, so the build reads it and this check does not.
    from_outside: bool,
    is_program: bool,
    is_pinned: bool,
    links: Vec<String>,
}

/// A path with its symlinks resolved, or as written if it does not exist.
fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The resolved graph. A failed query is an error and never an empty answer.
fn cargo_metadata() -> Result<Json> {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--locked"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("cargo metadata: {}", stderr.trim()));
    }
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

/// Each `crate <name> <class>` line of `checks/crates.txt`.
fn classes(root: &Path) -> Result<HashMap<String, String>> {
    let path = root.join("checks/crates.txt");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let lines = text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    let classes = lines.filter_map(|words| match words[..] {
        ["crate", name, class, ..] => Some((name.to_string(), class.to_string())),
        _ => None,
    });
    Ok(classes.collect())
}

fn packages(metadata: &Json, pinned: &Path) -> HashMap<String, Package> {
    let pinned = real_path(pinned);
    let mut packages = HashMap::new();
    for package in metadata.get("packages").arr() {
        let manifest = real_path(Path::new(package.get("manifest_path").str().unwrap_or_default()));
        let dir = manifest.parent().unwrap_or(Path::new(".")).to_path_buf();
        let kinds = package.get("targets").arr().iter().flat_map(|t| t.get("kind").arr());
        packages.insert(
            package.get("id").str().unwrap_or_default().to_string(),
            Package {
                name: package.get("name").str().unwrap_or_default().to_string(),
                from_outside: package.get("source").str().is_some(),
                is_program: kinds.filter_map(Json::str).any(|kind| kind == "bin"),
                is_pinned: dir.starts_with(&pinned),
                links: Vec::new(),
                dir,
            },
        );
    }
    for node in metadata.get("resolve").get("nodes").arr() {
        // A dev dependency links only into tests, which do not land.
        let linked = node.get("deps").arr().iter().filter(|dep| {
            let kinds = dep.get("dep_kinds").arr().iter();
            kinds.map(|k| k.get("kind").str()).any(|kind| kind != Some("dev"))
        });
        let linked = linked.filter_map(|dep| dep.get("pkg").str().map(str::to_string));
        if let Some(package) = packages.get_mut(node.get("id").str().unwrap_or_default()) {
            package.links = linked.collect();
        }
    }
    packages
}

/// The package and everything it links, up to the pinned runtime, which stays out.
fn linked_from<'a>(packages: &'a HashMap<String, Package>, start: &'a str) -> Vec<&'a Package> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    let mut pending = vec![start];
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(package) = packages.get(id).filter(|package| !package.is_pinned) {
            found.push(package);
            pending.extend(package.links.iter().map(String::as_str));
        }
    }
    found
}

fn is_an_issuer(crate_name: &str) -> bool {
    words(crate_name).iter().any(|word| ISSUERS.contains(&word.as_str()))
}

// ---- names ----

/// An identifier's words in lower case: `bootIssue_OperatorJWT` is boot, issue, operator, jwt.
fn words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut found = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|before| chars[before]);
        let after_lower = before.is_some_and(|b| b.is_lowercase() || b.is_numeric());
        let ends_capitals =
            before.is_some_and(char::is_uppercase) && chars.get(i + 1).is_some_and(|n| n.is_lowercase());
        if !c.is_alphanumeric() || (c.is_uppercase() && (after_lower || ends_capitals)) {
            found.extend((!word.is_empty()).then(|| std::mem::take(&mut word)));
        }
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        }
    }
    found.extend((!word.is_empty()).then_some(word));
    found
}

/// What these words break, read as one name.
fn breaks(words: &[String]) -> Option<&'static str> {
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let follows = |first: &str, second: &str| words.windows(2).any(|pair| pair[0] == first && pair[1] == second);

    let names_a_signer = has(&["signer", "signers", "keypair"]) || follows("key", "pair");
    if names_a_signer
        || (has(&["signing"]) && has(&["key", "keys", "secret", "secrets", "seed"]))
        || (has(&["issuer", "issuers"]) && has(&["private", "secret", "secrets", "signing"]))
        || ((has(&["jwt", "jws", "paseto", "macaroon"]) || has(&TOKENS)) && has(&["private", "secret", "secrets"]))
    {
        return Some("holds a key that issues credentials");
    }
    if has(&["link", "links"]) {
        return None; // A link value is a bearer reference to a grant and no credential (S-POLICY-11).
    }
    let credential = has(&CREDENTIALS) || (has(&TOKENS) && has(&TOKEN_KINDS)) || follows("api", "key");
    let token = credential || has(&TOKENS);
    let at_boot = has(&["boot", "startup"]);
    let issuing_what = token || at_boot || has(&LIKE_CREDENTIALS) || has(&HOLDERS) || has(&["issuer", "issuers"]);
    if has(&ISSUING) && issuing_what {
        return Some("issues a credential");
    }
    let reads = |word: &String| READING.iter().any(|start| word.starts_with(start));
    if !words.iter().any(reads) && ((credential && has(&MAKING)) || (token && has(&HOLDERS))) {
        return Some("makes a credential");
    }
    None
}

fn is_name(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

/// Every name in these tokens that says it issues, with what it breaks.
fn names_that_issue(tokens: &[String], stem: &str) -> BTreeMap<String, &'static str> {
    let mut found = BTreeMap::new();
    for (i, token) in tokens.iter().enumerate().filter(|(_, token)| is_name(token)) {
        let next = tokens.get(i + 1).map_or("", String::as_str);
        if token == "sign" && next == "(" {
            found.insert(token.clone(), "signs, and the kernel can only verify");
        }
        if let Some(why) = breaks(&words(token)) {
            found.insert(token.clone(), why);
        }
        // `Credential::issue` and `credential.sign` say it across two names.
        if let ("::" | ".", Some(then)) = (next, tokens.get(i + 2).filter(|then| is_name(then)))
            && let Some(why) = breaks(&[words(token), words(then)].concat())
        {
            found.insert(format!("{token}{next}{then}"), why);
        }
    }
    for function in functions(tokens, stem) {
        if let Some(why) = function.breaks() {
            found.entry(function.name).or_insert(why);
        }
    }
    found
}

/// A function, with what its name leaves to the rest of its signature and to where it is defined.
struct Function {
    name: String,
    /// The names in its return type, with `Self` as the last word of the `impl` around it.
    returns: Vec<String>,
    /// The words of the file, modules, `impl` blocks and traits around it.
    within: Vec<String>,
}

impl Function {
    fn breaks(&self) -> Option<&'static str> {
        let name = words(&self.name);
        // What a type is, is its last word: `Credential` is one, and `CredentialError` is not.
        let returned_kinds = self.returns.iter().filter_map(|returned| words(returned).pop());
        if let Some(why) = breaks(&[name.clone(), returned_kinds.collect()].concat()) {
            return Some(why);
        }
        if !name.iter().any(|word| ISSUING.contains(&word.as_str())) {
            return None;
        }
        // `impl Credential { fn issue() }`, or `fn mint()` with nothing to say what it mints.
        let returned_words = self.returns.iter().flat_map(|returned| words(returned));
        let around = [name.clone(), returned_words.collect(), self.within.clone()].concat();
        let is_only_the_verb = name.iter().all(|word| ISSUING.contains(&word.as_str()));
        let is_of_a_link = around.iter().any(|word| word == "link" || word == "links");
        breaks(&around).or((is_only_the_verb && !is_of_a_link).then_some("says it issues and not what"))
    }
}

fn functions(tokens: &[String], stem: &str) -> Vec<Function> {
    let mut found = Vec::new();
    let mut depth = 0;
    let mut around: Vec<(i32, Vec<String>)> = Vec::new();
    let mut head: Option<Vec<String>> = None;
    for (i, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "{" => {
                depth += 1;
                around.extend(head.take().map(|words| (depth, words)));
            }
            "}" => {
                depth -= 1;
                around.retain(|(opened_at, _)| *opened_at <= depth);
            }
            ";" => head = None,
            "impl" | "mod" | "trait" => head = head.take().or(Some(Vec::new())),
            "fn" => {
                if let Some(name) = tokens.get(i + 1).filter(|name| is_name(name)) {
                    let within = around.iter().flat_map(|(_, words)| words).cloned();
                    let this_type = around.last().and_then(|(_, words)| words.last());
                    found.push(Function {
                        name: name.clone(),
                        returns: returned_names(tokens, i + 2, this_type),
                        within: words(stem).into_iter().chain(within).collect(),
                    });
                }
            }
            name => {
                if let (true, Some(head)) = (is_name(name), head.as_mut()) {
                    head.extend(words(name));
                }
            }
        }
    }
    found
}

/// Each name after `->`, from a function's parameters to its body.
fn returned_names(tokens: &[String], start: usize, this_type: Option<&String>) -> Vec<String> {
    let mut found = Vec::new();
    let mut brackets = 0;
    let mut past_arrow = false;
    for (i, token) in tokens.iter().enumerate().skip(start) {
        match token.as_str() {
            "(" | "[" => brackets += 1,
            ")" | "]" => brackets -= 1,
            "{" | ";" | "where" if brackets == 0 => break,
            ">" if tokens[i - 1] == "-" => past_arrow = true,
            "Self" if past_arrow => found.extend(this_type.cloned()),
            name if past_arrow && is_name(name) => found.push(name.to_string()),
            _ => {}
        }
    }
    found
}
