//! `checks/43-no-issuer` (S-AUTH-09): the kernel holds no code or key that issues credentials.
//!
//! An issuer is a plugin, a separate program outside the kernel's crates, so the kernel can only
//! verify. This reads the resolved crate graph and every file of every kernel crate, as tokens:
//!
//! - no kernel crate is an issuer, builds one, or links an issuer or a library made to issue
//!   credentials, whatever features are on;
//! - an issuer's crate is a program;
//! - no name in a kernel crate says it makes a credential, signs, or holds a key to sign with;
//! - no function that runs at boot names a credential, since a start never mints one (S-CLUSTER-02);
//! - no file in a kernel crate holds a private key;
//! - a kernel crate builds nothing from outside its directory, which this check would not read.
//!
//! Two things the kernel does are not issuing, so they pass. Minting a link value with its grant
//! (S-POLICY-11): a name that says `link` is about one, unless it also says credential or whose.
//! Recording the platform issuer at a cluster's first start (S-CLUSTER-02): `issuer` alone only names
//! what the kernel verifies against.
//!
//! The kernel means v2's own crates, so walks stop at the pinned runtime (SPEC, section 0), and of it
//! only the names the kernel links are read. The rules read names, and a function that makes a
//! credential under a name saying nothing of it, with no signing call and no signing library, is out
//! of their reach.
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
use source::{all_files, attributes, scan, source_files};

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
/// What a crate's or a target's name says when it is an issuer.
const ISSUERS: [&str; 4] = ["issuer", "issuers", "mint", "minter"];
/// File kinds that exist to hold a private key.
const KEY_FILES: [&str; 5] = ["jks", "key", "p12", "p8", "pfx"];

/// Words that mean making a credential, whatever is made. Past forms stay out: `issued_at` and
/// `signed_token` are what a verifier reads.
const ISSUING: [&str; 18] = [
    "issue",
    "issues",
    "issuing",
    "reissue",
    "reissues",
    "reissuing",
    "mint",
    "mints",
    "minting",
    "remint",
    "remints",
    "reminting",
    "sign",
    "signs",
    "signing",
    "forge",
    "forges",
    "forging",
];
/// Words that mean making something, so they count only beside a word for what a credential is.
const MAKING: [&str; 16] = [
    "boot",
    "bootstrap",
    "build",
    "create",
    "encode",
    "factory",
    "gen",
    "generate",
    "generator",
    "make",
    "maker",
    "produce",
    "producer",
    "provision",
    "renew",
    "startup",
];
/// Words that can mean making, but beside a parser's token mean something else: `token_start`.
const LOOSELY_MAKING: [&str; 6] = ["derive", "grant", "init", "rotate", "seed", "start"];
/// Words for when, which count only beside a word for issuing: `boot` also counts as making.
const AT_START: [&str; 4] = ["boot", "init", "start", "startup"];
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
/// A parser has tokens too, so this counts only beside a word for issuing, for making or for who holds
/// it, unless one of `TOKEN_KINDS` says it is a credential. A lexer's `make_token` is renamed.
const TOKENS: [&str; 2] = ["token", "tokens"];
const TOKEN_KINDS: [&str; 7] = ["access", "api", "auth", "bearer", "id", "refresh", "session"];
/// Words for what a credential can be made of, which count only beside a word for issuing. Beside
/// one, a key counts too: a start never mints a credential or key (S-CLUSTER-02).
const LIKE_CREDENTIALS: [&str; 16] = [
    "assertion",
    "auth",
    "authority",
    "cert",
    "certificate",
    "certificates",
    "certs",
    "claims",
    "identity",
    "key",
    "keys",
    "pass",
    "passes",
    "principal",
    "session",
    "sessions",
];
const ISSUER_WORDS: [&str; 2] = ["issuer", "issuers"];
const KEY_WORDS: [&str; 2] = ["key", "keys"];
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
        if member.is_an_issuer() {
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
            if linked.name != member.name && linked.is_an_issuer() {
                broken.push(format!("{} links the issuer {}", member.name, linked.name));
            }
            if !linked.from_outside && !linked.is_pinned {
                for source in linked.sources.iter().filter(|source| !source.starts_with(&linked.dir)) {
                    let source = source.display();
                    broken.push(format!("{} builds {source}, outside its directory", linked.name));
                }
                kernel_dirs.insert(linked.dir.clone());
            }
        }
    }

    let mut read = 0;
    for dir in &kernel_dirs {
        let code = source_files(dir, &root);
        for path in all_files(dir, &root) {
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = String::from_utf8_lossy(&bytes);
            let shown = path.strip_prefix(&root).unwrap_or(&path).display();
            if holds_a_private_key(&path, &text) {
                broken.push(format!("{shown} holds a private key"));
            }
            read += 1;
            if !code.contains(&path) {
                continue;
            }
            let tokens = scan(&text).tokens;
            if reads_elsewhere(&tokens) {
                broken.push(format!("{shown} brings in code this check would not read"));
            }
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            for (name, why) in names_that_issue(&tokens, &stem) {
                broken.push(format!("{shown}: {name} {why}"));
            }
        }
    }
    if read == 0 {
        return Err("found no file of any kernel crate to read".to_string());
    }
    Ok((broken, read))
}

/// A PEM block of any kind, a private JSON Web Key, or a file of a kind made to hold one.
fn holds_a_private_key(path: &Path, text: &str) -> bool {
    let kind = path.extension().unwrap_or_default().to_string_lossy();
    KEY_FILES.contains(&kind.as_ref())
        || (text.contains("-----BEGIN") && text.contains("PRIVATE KEY"))
        || (text.contains("\"kty\"") && text.contains("\"d\""))
}

/// What makes rustc read a file the crate's own directory need not hold.
fn reads_elsewhere(tokens: &[String]) -> bool {
    let is_path = |attribute: &&[String]| attribute.iter().any(|token| token == "path");
    tokens.iter().any(|token| token == "include") || attributes(tokens).iter().any(is_path)
}

// ---- the crate graph ----

struct Package {
    name: String,
    dir: PathBuf,
    /// From a registry or git, so the build reads it and this check does not.
    from_outside: bool,
    is_program: bool,
    is_pinned: bool,
    /// Its targets' names and root files.
    targets: Vec<String>,
    sources: Vec<PathBuf>,
    links: Vec<String>,
}

impl Package {
    fn is_an_issuer(&self) -> bool {
        is_an_issuer(&self.name) || self.targets.iter().any(|target| is_an_issuer(target))
    }
}

/// A path with its symlinks resolved, or as written if it does not exist.
fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The resolved graph with every feature on, since a feature nothing turns on today is still a way to
/// link an issuer. A failed query is an error and never an empty answer.
fn cargo_metadata() -> Result<Json> {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--locked", "--all-features"])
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
        let targets = package.get("targets").arr();
        let kinds = targets.iter().flat_map(|t| t.get("kind").arr());
        let names = targets.iter().filter_map(|t| t.get("name").str());
        let sources = targets.iter().filter_map(|t| t.get("src_path").str());
        packages.insert(
            package.get("id").str().unwrap_or_default().to_string(),
            Package {
                name: package.get("name").str().unwrap_or_default().to_string(),
                from_outside: package.get("source").str().is_some(),
                is_program: kinds.filter_map(Json::str).any(|kind| kind == "bin"),
                is_pinned: dir.starts_with(&pinned),
                targets: names.map(str::to_string).collect(),
                sources: sources.map(|source| real_path(Path::new(source))).collect(),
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

/// The package and everything it links, up to the pinned runtime: its crates the kernel links are
/// here, and what they link for themselves is not.
fn linked_from<'a>(packages: &'a HashMap<String, Package>, start: &'a str) -> Vec<&'a Package> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    let mut pending = vec![start];
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(package) = packages.get(id) {
            found.push(package);
            if !package.is_pinned {
                pending.extend(package.links.iter().map(String::as_str));
            }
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

fn any_of(words: &[String], list: &[&str]) -> bool {
    words.iter().any(|word| list.contains(&word.as_str()))
}

fn follows(words: &[String], first: &str, second: &str) -> bool {
    words.windows(2).any(|pair| pair[0] == first && pair[1] == second)
}

/// Do these words, read as one name, say a credential?
fn says_a_credential(words: &[String]) -> bool {
    any_of(words, &CREDENTIALS)
        || any_of(words, &["bearer"])
        || (any_of(words, &TOKENS) && any_of(words, &TOKEN_KINDS))
        || follows(words, "api", "key")
}

/// What these words break, read as one name.
fn breaks(words: &[String]) -> Option<&'static str> {
    let has = |list: &[&str]| any_of(words, list);

    let names_a_signer = has(&["signer", "signers", "minter", "minters", "keypair"]) || follows(words, "key", "pair");
    let key = has(&KEY_WORDS);
    if names_a_signer
        || (key && has(&["private"]))
        || (has(&["signing"]) && (key || has(&["secret", "secrets", "seed"])))
        || (has(&ISSUER_WORDS) && has(&["private", "secret", "secrets", "signing"]))
        || ((has(&["jwt", "jws", "paseto", "macaroon"]) || has(&TOKENS)) && has(&["private", "secret", "secrets"]))
    {
        return Some("holds a key that issues credentials");
    }
    // A link value is a bearer reference to a grant and no credential (S-POLICY-11), so a name that
    // says link is about one, unless it says it is a credential or names who v1 made them for.
    if has(&["link", "links"]) && !has(&CREDENTIALS) && !has(&HOLDERS) {
        return None;
    }
    let credential = says_a_credential(words);
    let token = credential || has(&TOKENS);
    let what = token || has(&LIKE_CREDENTIALS) || has(&AT_START) || has(&HOLDERS) || has(&ISSUER_WORDS);
    if has(&ISSUING) && what {
        return Some("issues a credential");
    }
    let makes = ((token || (key && has(&ISSUER_WORDS))) && has(&MAKING))
        || (credential && has(&LOOSELY_MAKING))
        || ((token || key) && has(&HOLDERS));
    if makes && !words.iter().any(|word| reads(word)) {
        return Some("makes a credential");
    }
    None
}

/// Does this word say a name only reads what it is given?
fn reads(word: &str) -> bool {
    READING.iter().any(|start| word.starts_with(start))
}

fn is_name(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

/// Every name in these tokens that says it issues, with what it breaks.
fn names_that_issue(tokens: &[String], stem: &str) -> BTreeMap<String, &'static str> {
    let mut found = BTreeMap::new();
    for (i, token) in tokens.iter().enumerate().filter(|(_, token)| is_name(token)) {
        let next = tokens.get(i + 1).map_or("", String::as_str);
        if token == "sign" && matches!(next, "(" | "::") {
            found.insert(token.clone(), "signs, and the kernel can only verify");
        }
        if let Some(why) = breaks(&words(token)) {
            found.insert(token.clone(), why);
        }
        // `Credential::issue` and `credential.sign` say it across two names, and `Token::AtSign` does not.
        let is_call = |then: &&String| then.starts_with(|c: char| c.is_lowercase() || c == '_');
        if let ("::" | ".", Some(then)) = (next, tokens.get(i + 2).filter(is_call))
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
    /// The names in its body.
    body: Vec<String>,
}

impl Function {
    fn breaks(&self) -> Option<&'static str> {
        let name = words(&self.name);
        // What a type is, is its last word: `Credential` is one, and `CredentialError` is not.
        let kinds: Vec<String> = self
            .returns
            .iter()
            .filter_map(|returned| words(returned).pop())
            .collect();
        if let Some(why) = breaks(&[name.clone(), kinds.clone()].concat()) {
            return Some(why);
        }
        let only_reads = name.iter().any(|word| reads(word));
        // `impl Issuer { fn credential_for() -> Credential }`.
        let hands_one_back = any_of(&kinds, &CREDENTIALS) || any_of(&kinds, &TOKENS);
        if hands_one_back && any_of(&self.within, &ISSUER_WORDS) && !only_reads {
            return Some("makes a credential");
        }
        // `fn on_boot() { let credential = .. }`: nothing at boot has a reason to name one.
        let at_boot = any_of(&name, &["boot", "bootstrap", "startup"]) || follows(&name, "first", "start");
        let names_one = |body_name: &String| {
            let body_name = words(body_name);
            let is_one = says_a_credential(&body_name) || any_of(&body_name, &TOKENS);
            is_one && !body_name.iter().any(|word| reads(word))
        };
        if at_boot && !only_reads && self.body.iter().any(names_one) {
            return Some("makes a credential at boot");
        }
        if !any_of(&name, &ISSUING) {
            return None;
        }
        // `impl Credential { fn issue() }`, or `fn mint()` with nothing to say what it mints.
        let returned_words = self.returns.iter().flat_map(|returned| words(returned));
        let around = [name.clone(), returned_words.collect(), self.within.clone()].concat();
        let is_only_the_verb = name.iter().all(|word| ISSUING.contains(&word.as_str()));
        // A link value (S-POLICY-11) and a value for one read both say what is minted.
        let is_of_a_link_or_a_read = any_of(&around, &["link", "links"]) || around.iter().any(|word| reads(word));
        // `fn issues(&self) -> Vec<Issue>` is a noun, and says what it returns.
        let is_a_noun = name
            .iter()
            .any(|word| kinds.iter().any(|kind| word.starts_with(kind.as_str())));
        let says_nothing = is_only_the_verb && !is_of_a_link_or_a_read && !is_a_noun;
        breaks(&around).or(says_nothing.then_some("says it issues and not what"))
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
                        body: body_names(tokens, i + 2),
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
            ">" if brackets == 0 && tokens[i - 1] == "-" => past_arrow = true,
            "Self" if past_arrow => found.extend(this_type.cloned()),
            name if past_arrow && is_name(name) => found.push(name.to_string()),
            _ => {}
        }
    }
    found
}

/// Each name in a function's body, which a declaration does not have.
fn body_names(tokens: &[String], start: usize) -> Vec<String> {
    let mut found = Vec::new();
    let mut brackets = 0;
    let mut depth = 0;
    for token in tokens.iter().skip(start) {
        match token.as_str() {
            "(" | "[" => brackets += 1,
            ")" | "]" => brackets -= 1,
            ";" if brackets == 0 && depth == 0 => break,
            "{" => depth += 1,
            "}" => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            name if depth > 0 && is_name(name) => found.push(name.to_string()),
            _ => {}
        }
    }
    found
}
