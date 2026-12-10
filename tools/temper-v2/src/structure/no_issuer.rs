use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../json.rs"]
mod json;
mod real_calls;
#[allow(dead_code)]
#[path = "../source.rs"]
mod source;

use json::Json;
use real_calls::Graph;
use source::{all_files, attributes, scan, source_files};

type Result<T> = std::result::Result<T, String>;

const PINNED: &str = "vendor/temperd";
const KERNEL_CLASSES: [&str; 2] = ["core", "kernel"];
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
const ISSUERS: [&str; 4] = ["issuer", "issuers", "mint", "minter"];
const KEY_FILES: [&str; 5] = ["jks", "key", "p12", "p8", "pfx"];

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
const MAKING: [&str; 18] = [
    "boot",
    "bootstrap",
    "build",
    "builder",
    "create",
    "encode",
    "factory",
    "gen",
    "generate",
    "generator",
    "make",
    "maker",
    "mk",
    "produce",
    "producer",
    "provision",
    "renew",
    "startup",
];
const LOOSELY_MAKING: [&str; 10] = [
    "derive", "fresh", "grant", "init", "new", "random", "refresh", "rotate", "seed", "start",
];
const AT_START: [&str; 5] = ["boot", "bootstrap", "init", "start", "startup"];
const AT_BOOT: [&str; 5] = ["boot", "bootstrap", "reboot", "restart", "startup"];
const BOOT_BY_ITSELF: [&str; 6] = ["activate", "init", "initialize", "main", "setup", "start"];
const AT_BOOT_PAIRS: [(&str, &str); 36] = [
    ("bring", "up"),
    ("set", "up"),
    ("actor", "init"),
    ("actor", "initialize"),
    ("actor", "setup"),
    ("actor", "start"),
    ("cluster", "init"),
    ("cluster", "initialize"),
    ("cluster", "setup"),
    ("cluster", "start"),
    ("first", "init"),
    ("first", "initialize"),
    ("first", "setup"),
    ("first", "start"),
    ("init", "actor"),
    ("init", "cluster"),
    ("init", "node"),
    ("initialize", "actor"),
    ("initialize", "cluster"),
    ("initialize", "node"),
    ("node", "init"),
    ("node", "initialize"),
    ("node", "setup"),
    ("node", "start"),
    ("on", "init"),
    ("on", "initialize"),
    ("on", "setup"),
    ("on", "start"),
    ("setup", "actor"),
    ("setup", "cluster"),
    ("setup", "node"),
    ("start", "actor"),
    ("start", "cluster"),
    ("start", "node"),
    ("start", "path"),
    ("start", "up"),
];
const CREDENTIALS: [&str; 15] = [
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
    "passphrase",
    "passwd",
    "password",
    "passwords",
    "paseto",
];
const TOKENS: [&str; 2] = ["token", "tokens"];
const TOKEN_KINDS: [&str; 7] = ["access", "api", "auth", "bearer", "id", "refresh", "session"];
const OTHER_TOKENS: [&str; 12] = [
    "cancel",
    "cancellation",
    "continuation",
    "cursor",
    "lexer",
    "next",
    "page",
    "parser",
    "resume",
    "shutdown",
    "skip",
    "stop",
];
const LIKE_CREDENTIALS: [&str; 28] = [
    "assertion",
    "auth",
    "authority",
    "capabilities",
    "capability",
    "cert",
    "certificate",
    "certificates",
    "certs",
    "claims",
    "cookie",
    "cookies",
    "identity",
    "key",
    "keys",
    "login",
    "logins",
    "pass",
    "passes",
    "passport",
    "passports",
    "principal",
    "session",
    "sessions",
    "ticket",
    "tickets",
    "voucher",
    "vouchers",
];
const ISSUER_WORDS: [&str; 2] = ["issuer", "issuers"];
const ISSUER_RECORDS: [&str; 5] = ["binding", "bindings", "config", "record", "records"];
const SIGNED_IN: [&str; 8] = [
    "cookie", "cookies", "login", "logins", "logon", "session", "sessions", "signin",
];
const ABOUT_SIGNED_IN: [&str; 10] = [
    "count", "domain", "error", "header", "headers", "hint", "name", "names", "path", "url",
];
const SIGNING_IN: [&str; 3] = ["authenticate", "authenticates", "authenticating"];
const SIGNING_IN_PAIRS: [(&str, &str); 3] = [("auth", "link"), ("magic", "link"), ("sign", "in")];
const PASSES: [&str; 8] = [
    "pass",
    "passes",
    "passport",
    "passports",
    "ticket",
    "tickets",
    "voucher",
    "vouchers",
];
const SIGNED_INTO_ONE: [&str; 5] = ["cert", "certificate", "certificates", "certs", "claims"];
const HELD_CREDENTIALS: [(&[&str], &[&str]); 3] = [
    (&["access", "api", "secret"], &["key", "keys"]),
    (&["client"], &["secret", "secrets"]),
    (
        &["access", "guest", "guests", "visitor", "visitors"],
        &["pass", "passes"],
    ),
];
const OWN_ISSUER: [&str; 12] = [
    "basic", "builtin", "bundled", "default", "dev", "embedded", "internal", "kernel", "local", "simple", "small",
    "static",
];
const KEY_WORDS: [&str; 4] = ["jwk", "jwks", "key", "keys"];
const NEW_KEY_WORDS: [&str; 10] = [
    "create",
    "fresh",
    "gen",
    "generate",
    "init",
    "initialize",
    "provision",
    "random",
    "rotate",
    "wrap",
];
const KEY_MADE: [&str; 2] = ["make", "mk"];
const REAL_SIGNING: [&str; 6] = ["keypair", "sign", "signer", "signers", "signing", "signs"];
const REAL_DERIVING: [&str; 5] = ["argon2", "bcrypt", "hkdf", "pbkdf2", "scrypt"];
const REAL_WRAPPING: [&str; 2] = ["encrypt", "seal"];
const HELD_KEY_WORDS: [&str; 10] = [
    "jwk", "jwks", "key", "keys", "pass", "secret", "secrets", "seed", "token", "tokens",
];
const NONCES: [&str; 2] = ["nonce", "nonces"];
const SEALING: [&str; 4] = ["seal", "seals", "wrap", "wraps"];
const ENCODINGS: [&str; 6] = ["b64", "base64", "bytes", "der", "hex", "pem"];
const LITERAL_WRAPPING: [&str; 19] = [
    "as_bytes",
    "as_ref",
    "as_str",
    "b",
    "Box",
    "br",
    "c",
    "Cow",
    "cr",
    "from",
    "into",
    "Ok",
    "r",
    "return",
    "Some",
    "String",
    "to_owned",
    "to_string",
    "to_vec",
];
const FEWEST_KEY_BYTES: usize = 16;
const SECRETS: [&str; 3] = ["pass", "secret", "secrets"];
const MINTING: [&str; 9] = [
    "mint",
    "mints",
    "minting",
    "remint",
    "remints",
    "reminting",
    "forge",
    "forges",
    "forging",
];
const SIGNATURES: [&str; 2] = ["signature", "signatures"];
const EGRESS_SIGNING: [&str; 8] = [
    "private",
    "sign",
    "signature",
    "signatures",
    "signer",
    "signers",
    "signing",
    "signs",
];
const EGRESS_SIGNS_WITH: [&str; 3] = ["auth", "key", "keys"];
/// The items that carry the authorizer's sealed signing module, by file and name (Rita, decision 224; S-AUTH-09's reading). A
/// destination may name a signing module, an app's admitted artefact that runs sealed, and the authorizer signs what it sends
/// by handing that module the request, the destination's keys and the random bytes the host drew for it, and sending what
/// it answers. That is the one authorizer out signing what it sends, through code the app brought, so the kernel issues no
/// credential of its own. Only these names in these files may say so: a signer anywhere else, or any other name here,
/// still breaks the rule.
const EGRESS_SIGNER_ITEMS: [(&str, &str); 12] = [
    ("crates/temper-egress/src/secret/egress.rs", "signed"),
    ("crates/temper-host/src/node_task.rs", "Signer"),
    ("crates/temper-host/src/node_task.rs", "signer"),
    ("crates/temper-host/src/node_task.rs", "signing"),
    ("crates/temper-host/src/outside.rs", "Signer"),
    ("crates/temper-host/src/outside.rs", "signer"),
    ("crates/temper-host/src/outside.rs", "signing"),
    ("crates/temper-wasm/src/lib.rs", "Signer"),
    ("crates/temper-wasm/src/lib.rs", "sign"),
    ("crates/temper-wasm/src/lib.rs", "signer"),
    ("tools/temper-sim-app/src/bin/temper-sim-app.rs", "modules.signer"),
    ("tools/temper-sim-app/src/bin/temper-sim-app.rs", "signer"),
];
const WHO_SIGNS_IN: [&str; 10] = [
    "guest", "guests", "people", "person", "subject", "subjects", "user", "users", "visitor", "visitors",
];
const OWNED_TEXT: [&str; 4] = ["Bytes", "String", "str", "u8"];
const BARE_VALUES: [&str; 9] = ["Box", "Bytes", "Cow", "Option", "Result", "String", "Vec", "str", "u8"];
const HOLDERS: [&str; 4] = ["admin", "bootstrap", "operator", "superuser"];
const PEOPLE: [&str; 3] = ["admin", "operator", "superuser"];
const NUMBER_SIGN: [&str; 5] = ["bit", "bits", "extend", "has", "magnitude"];
const CONVERSIONS: [&str; 8] = [
    "clone",
    "deserialize",
    "from",
    "from_str",
    "into",
    "to_owned",
    "try_from",
    "try_into",
];
const READING: [&str; 12] = [
    "authenticat",
    "check",
    "decod",
    "expir",
    "pars",
    "present",
    "read",
    "refus",
    "reject",
    "revok",
    "valid",
    "verif",
];
const NOT_READING: [&str; 9] = [
    "checkpoint",
    "checkpoints",
    "readd",
    "readied",
    "readies",
    "readiness",
    "readjust",
    "readmit",
    "ready",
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

fn broken_rules() -> Result<(Vec<String>, usize)> {
    let metadata = cargo_metadata()?;
    let root = metadata.get("workspace_root").str();
    let root = real_path(Path::new(root.ok_or("cargo metadata names no workspace root")?));
    let classes = classes(&root)?;
    let packages = packages(&metadata, &root.join(PINNED));
    let members = metadata.get("workspace_members").arr().iter().filter_map(Json::str);

    let mut broken = Vec::new();
    let mut kernel_dirs = BTreeMap::new();
    let mut egress_dirs = BTreeSet::new();
    let mut kernel = Vec::new();
    for id in members {
        let member = packages.get(id).ok_or(format!("cargo metadata has no package {id}"))?;
        let class = classes.get(&member.name).map(|listed| &listed.class);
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
        kernel.push((member.name.clone(), member.dir.clone()));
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
                kernel_dirs.insert(linked.dir.clone(), linked.name.clone());
                if classes.get(&linked.name).is_some_and(|listed| listed.is_egress_crate) {
                    egress_dirs.insert(linked.dir.clone());
                }
            }
        }
    }

    let mut read = 0;
    let mut code_files = Vec::new();
    for (dir, package) in &kernel_dirs {
        let code = source_files(dir, &root);
        for path in all_files(dir, &root) {
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = String::from_utf8_lossy(&bytes);
            let shown = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
            if holds_a_private_key(&path, &text) {
                broken.push(format!("{shown} holds a private key"));
            }
            read += 1;
            if !code.contains(&path) {
                continue;
            }
            let tokens = scan(&strings_as_names(&text)).tokens;
            if reads_elsewhere(&tokens) {
                broken.push(format!("{shown} brings in code this check would not read"));
            }
            let place = path.strip_prefix(dir).unwrap_or(&path).with_extension("");
            let place = place.to_string_lossy().to_string();
            let functions = functions(&tokens, &place, &shown);
            code_files.push(CodeFile {
                shown,
                place,
                package: package.clone(),
                in_egress: egress_dirs.contains(dir),
                tokens,
                functions,
            });
        }
    }
    if read == 0 {
        return Err("found no file of any kernel crate to read".to_string());
    }
    let depends = kernel_dependencies(&packages);
    let graph = real_calls::read(
        &root,
        &kernel,
        &depends,
        names_after(&code_files, &["struct", "enum", "union", "type", "trait"]),
        names_after(&code_files, &["trait"]),
        associated_types(&code_files),
        outside_crates(&packages),
        parameter_names(&code_files),
    )?;
    let walks = Walks::of(&graph, &code_files)?;
    broken.extend(walks.real_calls_that_issue(&graph));
    for (at, file) in code_files.iter().enumerate() {
        for (name, why) in names_that_issue(file, at, &walks) {
            if EGRESS_SIGNER_ITEMS.contains(&(file.shown.as_str(), name.as_str())) {
                continue;
            }
            broken.push(format!("{}: {name} {why}", file.shown));
        }
    }
    Ok((broken, read))
}

struct CodeFile {
    shown: String,
    place: String,
    package: String,
    in_egress: bool,
    tokens: Vec<String>,
    functions: Vec<Function>,
}

fn kernel_dependencies(packages: &HashMap<String, Package>) -> HashMap<String, Vec<String>> {
    let named = |id: &String| packages.get(id).map(|linked| linked.name.clone());
    packages
        .values()
        .filter(|package| !package.from_outside)
        .map(|package| (package.name.clone(), package.links.iter().filter_map(named).collect()))
        .collect()
}

fn outside_crates(packages: &HashMap<String, Package>) -> BTreeSet<String> {
    packages
        .values()
        .filter(|package| package.from_outside || package.is_pinned)
        .flat_map(|package| package.targets.iter().map(|target| target.replace('-', "_")))
        .collect()
}

fn names_after(code_files: &[CodeFile], keywords: &[&str]) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    for file in code_files {
        for pair in file.tokens.windows(2) {
            if keywords.contains(&pair[0].as_str()) {
                named.insert(pair[1].clone());
            }
        }
    }
    named
}

fn parameter_names(code_files: &[CodeFile]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for file in code_files {
        let tokens = &file.tokens;
        for (i, token) in tokens.iter().enumerate() {
            let opens = match token.as_str() {
                "impl" => i + 1,
                "fn" | "struct" | "enum" | "union" | "trait" | "type" => i + 2,
                _ => continue,
            };
            if tokens.get(opens).is_none_or(|token| token != "<") {
                continue;
            }
            let mut depth = 0;
            for (at, token) in tokens.iter().enumerate().skip(opens) {
                match token.as_str() {
                    "<" | "(" | "[" => depth += 1,
                    ">" if tokens[at - 1] == "-" => {}
                    ">" | ")" | "]" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    name if depth == 1
                        && matches!(tokens[at - 1].as_str(), "<" | ",")
                        && name.starts_with(char::is_uppercase) =>
                    {
                        found.insert(name.to_string());
                    }
                    _ => {}
                }
            }
        }
    }
    found
}

fn associated_types(code_files: &[CodeFile]) -> HashMap<(String, String), Vec<String>> {
    let mut found: HashMap<(String, String), Vec<String>> = HashMap::new();
    for file in code_files {
        let tokens = &file.tokens;
        let mut depth = 0;
        let mut open: Vec<(i32, String)> = Vec::new();
        let mut head_at = None;
        for (i, token) in tokens.iter().enumerate() {
            match token.as_str() {
                "impl" if head_at.is_none() => head_at = Some(i),
                ";" => head_at = None,
                "{" => {
                    depth += 1;
                    if let Some(head) = head_at.take()
                        && let Some(at) = tokens[head..i].iter().position(|token| token == "for")
                        && let Some(of_trait) = tokens[head..head + at]
                            .iter()
                            .rev()
                            .scan(0, |angle, token| {
                                match token.as_str() {
                                    ">" => *angle += 1,
                                    "<" => *angle -= 1,
                                    _ => {}
                                }
                                Some((*angle, token))
                            })
                            .find(|(angle, token)| *angle == 0 && is_name(token))
                    {
                        open.push((depth, of_trait.1.clone()));
                    }
                }
                "}" => {
                    open.retain(|(at, _)| *at < depth);
                    depth -= 1;
                }
                "type" => {
                    if let (Some((_, of_trait)), Some(name), Some("=")) =
                        (open.last(), tokens.get(i + 1), tokens.get(i + 2).map(String::as_str))
                    {
                        let end = tokens[i..].iter().position(|token| token == ";").map_or(i, |at| i + at);
                        let value = tokens[i + 3..end].iter().filter(|token| is_name(token)).cloned();
                        found.entry((of_trait.clone(), name.clone())).or_default().extend(value);
                    }
                }
                _ => {}
            }
        }
    }
    found
}

fn holds_a_private_key(path: &Path, text: &str) -> bool {
    let kind = path.extension().unwrap_or_default().to_string_lossy();
    let unescaped = text.replace("\\\"", "\"");
    KEY_FILES.contains(&kind.as_ref())
        || (text.contains("-----BEGIN") && text.contains("PRIVATE KEY"))
        || (unescaped.contains("\"kty\"") && unescaped.contains("\"d\""))
}

fn reads_elsewhere(tokens: &[String]) -> bool {
    let is_path = |attribute: &&[String]| attribute.iter().any(|token| token == "path");
    let includes = |(i, token): (usize, &String)| match token.as_str() {
        "include_bytes" | "include_str" => true,
        "include" => tokens
            .get(i + 1)
            .is_some_and(|next| matches!(next.as_str(), "!" | "as")),
        _ => false,
    };
    tokens.iter().enumerate().any(includes) || attributes(tokens).iter().any(is_path)
}

fn strings_as_names(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        let end = match chars[i] {
            '/' if next == Some('/') => (i..chars.len()).find(|&j| chars[j] == '\n').unwrap_or(chars.len()),
            '/' if next == Some('*') => comment_end(&chars, i),
            '\'' if next == Some('\\') => (i + 3..chars.len())
                .find(|&j| chars[j] == '\'')
                .map_or(chars.len(), |j| j + 1),
            '\'' if chars.get(i + 2) == Some(&'\'') => i + 3,
            '"' => {
                let (hashes, text_end, end) = string_end(&chars, i);
                out.truncate(out.len() - hashes);
                out.push_str(&string_as_name(&chars[i + 1..text_end]));
                i = end;
                continue;
            }
            _ => i + 1,
        };
        out.extend(&chars[i..end]);
        i = end;
    }
    out
}

fn comment_end(chars: &[char], start: usize) -> usize {
    let mut depth = 0;
    let mut i = start;
    while i < chars.len() {
        let pair = (chars[i], chars.get(i + 1).copied());
        depth += match pair {
            ('/', Some('*')) => 1,
            ('*', Some('/')) => -1,
            _ => 0,
        };
        i += if matches!(pair, ('/', Some('*')) | ('*', Some('/'))) {
            2
        } else {
            1
        };
        if depth == 0 {
            return i;
        }
    }
    i
}

fn string_end(chars: &[char], quote: usize) -> (usize, usize, usize) {
    let hashes = chars[..quote].iter().rev().take_while(|&&c| c == '#').count();
    let is_raw = quote > hashes && chars[quote - hashes - 1] == 'r';
    if is_raw {
        let closes = |&j: &usize| chars[j] == '"' && (1..=hashes).all(|n| chars.get(j + n) == Some(&'#'));
        return match (quote + 1..chars.len()).find(closes) {
            Some(close) => (hashes, close, close + 1 + hashes),
            None => (hashes, chars.len(), chars.len()),
        };
    }
    let mut i = quote + 1;
    while i < chars.len() && chars[i] != '"' {
        i += if chars[i] == '\\' { 2 } else { 1 };
    }
    (0, i.min(chars.len()), (i + 1).min(chars.len()))
}

const STRING_NAME: &str = "string_literal_";
const STRING_BYTES: &str = "string_bytes_";

fn string_as_name(text: &[char]) -> String {
    let text: String = text.iter().collect();
    if text.contains(char::is_whitespace) {
        return format!(" {STRING_NAME} ");
    }
    let is_word =
        |word: &str| word.len() < FEWEST_KEY_BYTES && word.chars().all(|c| c.is_lowercase() || c.is_ascii_digit());
    let reads_as_words = text.split(|c: char| !c.is_alphanumeric()).all(is_word);
    let kind = if reads_as_words { STRING_NAME } else { STRING_BYTES };
    format!(" {kind}{} ", words(&text).join("_"))
}

struct Package {
    name: String,
    dir: PathBuf,
    from_outside: bool,
    is_program: bool,
    is_pinned: bool,
    targets: Vec<String>,
    sources: Vec<PathBuf>,
    links: Vec<String>,
}

impl Package {
    fn is_an_issuer(&self) -> bool {
        is_an_issuer(&self.name) || self.targets.iter().any(|target| is_an_issuer(target))
    }
}

fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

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

struct Listed {
    class: String,
    is_egress_crate: bool,
}

fn classes(root: &Path) -> Result<HashMap<String, Listed>> {
    let path = root.join("checks/crates.txt");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let lines = text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    let classes = lines.filter_map(|words| match words[..] {
        ["crate", name, class, ref may @ ..] => Some((
            name.to_string(),
            Listed {
                class: class.to_string(),
                is_egress_crate: may.contains(&"http"),
            },
        )),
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

fn says_a_credential(words: &[String]) -> bool {
    any_of(words, &CREDENTIALS)
        || any_of(words, &["bearer"])
        || (any_of(words, &TOKENS) && any_of(words, &TOKEN_KINDS))
        || says_what_a_caller_holds(words)
}

fn says_what_a_caller_holds(words: &[String]) -> bool {
    words.windows(2).any(|pair| {
        let (first, then) = (pair[0].as_str(), pair[1].as_str());
        HELD_CREDENTIALS
            .iter()
            .any(|(firsts, thens)| firsts.contains(&first) && thens.contains(&then))
    })
}

fn says_it_signs_in(words: &[String]) -> bool {
    let logs_in = |i: usize| {
        let then = words.get(i + 2).map(String::as_str);
        words[i] == "log"
            && matches!(words.get(i + 1).map(String::as_str), Some("in" | "on"))
            && then.is_none_or(|then| then == "as" || WHO_SIGNS_IN.contains(&then))
    };
    any_of(words, &SIGNING_IN)
        || SIGNING_IN_PAIRS.iter().any(|(first, then)| follows(words, first, then))
        || (0..words.len()).any(logs_in)
}

fn says_signed_in(words: &[String]) -> bool {
    let is_about_one = matches!(words, [.., one, about]
        if SIGNED_IN.contains(&one.as_str()) && ABOUT_SIGNED_IN.contains(&about.as_str()));
    let says_making = any_of(words, &MAKING) || any_of(words, &LOOSELY_MAKING);
    any_of(words, &SIGNED_IN) && (!is_about_one || says_making)
}

fn makes_what_is_presented(words: &[String]) -> bool {
    let is_one = |word: &String| PASSES.contains(&word.as_str()) || SIGNED_INTO_ONE.contains(&word.as_str());
    let is_for_someone = words.windows(2).any(|pair| is_one(&pair[0]) && pair[1] == "for");
    is_for_someone || (words.iter().any(is_one) && (any_of(words, &MAKING) || any_of(words, &LOOSELY_MAKING)))
}

fn says_a_key_to_sign_with(words: &[String]) -> bool {
    let has = |list: &[&str]| any_of(words, list);
    let key = has(&KEY_WORDS);
    has(&["signer", "signers", "minter", "minters", "keypair"])
        || follows(words, "key", "pair")
        || (key && has(&["private"]))
        || (has(&["signing"]) && (key || has(&["secret", "secrets", "seed"])))
        || (has(&ISSUER_WORDS) && has(&["private", "secret", "secrets", "signing"]))
        || ((has(&["jwt", "jws", "paseto", "macaroon"]) || has(&TOKENS)) && has(&["private", "secret", "secrets"]))
}

fn breaks(words: &[String]) -> Option<&'static str> {
    let has = |list: &[&str]| any_of(words, list);

    let last_is_a_person = words.last().is_some_and(|last| PEOPLE.contains(&last.as_str()));
    let key = has(&KEY_WORDS);
    if says_a_key_to_sign_with(words) {
        return Some("holds a key that issues credentials");
    }
    if is_about_a_link_value(words) {
        return None;
    }
    let credential = says_a_credential(words);
    let presented = credential || has(&SIGNED_IN) || has(&PASSES);
    let token = presented || (has(&TOKENS) && !has(&OTHER_TOKENS)) || has(&SIGNATURES);
    let what = token || has(&LIKE_CREDENTIALS) || has(&AT_START) || has(&HOLDERS) || has(&ISSUER_WORDS);
    if says_issuing(words) && what {
        return Some("issues a credential");
    }
    if let Some(from) = words.iter().position(|word| word == "from") {
        return breaks(&words[..from]);
    }
    let makes = ((token || (key && has(&ISSUER_WORDS))) && has(&MAKING))
        || (presented && has(&LOOSELY_MAKING))
        || ((token || (key && !has(&["public"])) || has(&SECRETS)) && has(&HOLDERS))
        || (last_is_a_person && (has(&MAKING) || has(&["init", "seed"])));
    let says_making = words
        .iter()
        .any(|word| MAKING.contains(&word.as_str()) && !AT_START.contains(&word.as_str()));
    if makes && (says_making || !words.iter().any(|word| reads(word))) {
        return Some("makes a credential");
    }
    None
}

fn is_about_a_link_value(words: &[String]) -> bool {
    any_of(words, &["link", "links"])
        && !any_of(words, &CREDENTIALS)
        && !says_what_a_caller_holds(words)
        && !any_of(words, &HOLDERS)
        && !any_of(words, &TOKENS)
        && !any_of(words, &SIGNED_IN)
        && !any_of(words, &PASSES)
        && !any_of(words, &SIGNED_INTO_ONE)
        && !says_it_signs_in(words)
}

fn says_issuing(words: &[String]) -> bool {
    let is_the_mark = |i: usize| {
        let next = words.get(i + 1).map(String::as_str);
        words[i] == "signs" && matches!(next, Some("in" | "people"))
    };
    (0..words.len()).any(|i| ISSUING.contains(&words[i].as_str()) && !is_the_mark(i)) || signs_with_hmac(words)
}

fn says_hmac(words: &[String]) -> bool {
    words.iter().any(|word| word.starts_with("hmac"))
}

fn signs_with_hmac(words: &[String]) -> bool {
    says_hmac(words) && !words.iter().any(|word| reads(word))
}

fn signs_a_call(words: &[String]) -> bool {
    let is_made_of_one =
        |word: &String| LIKE_CREDENTIALS.contains(&word.as_str()) && !EGRESS_SIGNS_WITH.contains(&word.as_str());
    let names_what_is_issued = says_a_credential(words)
        || any_of(words, &TOKENS)
        || any_of(words, &ISSUER_WORDS)
        || any_of(words, &HOLDERS)
        || any_of(words, &AT_START)
        || any_of(words, &SIGNED_IN)
        || any_of(words, &PASSES)
        || any_of(words, &WHO_SIGNS_IN)
        || says_it_signs_in(words)
        || words.iter().any(is_made_of_one);
    (any_of(words, &EGRESS_SIGNING) || says_hmac(words)) && !names_what_is_issued
}

fn reads(word: &str) -> bool {
    READING.iter().any(|start| word.starts_with(start)) && !NOT_READING.contains(&word)
}

fn is_name(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

fn signs(token: &str, next: &str) -> bool {
    let said = words(token);
    token.starts_with(|c: char| c.is_lowercase() || c == '_')
        && matches!(next, "(" | "::" | "<")
        && any_of(&said, &["sign"])
        && !any_of(&said, &NUMBER_SIGN)
        && !said.iter().any(|word| reads(word))
}

fn is_an_issuer_type(token: &str) -> bool {
    let said = words(token);
    let Some((last, before)) = said.split_last() else {
        return false;
    };
    token.starts_with(char::is_uppercase)
        && ISSUER_WORDS.contains(&last.as_str())
        && (says_a_credential(before) || any_of(before, &TOKENS) || any_of(before, &OWN_ISSUER))
}

fn says_its_own_issuer(said: &[String]) -> bool {
    any_of(said, &ISSUER_WORDS)
        && !any_of(said, &ISSUER_RECORDS)
        && (says_a_credential(said) || any_of(said, &TOKENS) || any_of(said, &OWN_ISSUER))
}

fn is_a_made_credential(type_name: &str) -> bool {
    let said = words(type_name);
    let last_says = said.last().is_some_and(|last| {
        let last = last.as_str();
        CREDENTIALS.contains(&last)
            || TOKENS.contains(&last)
            || KEY_WORDS.contains(&last)
            || PASSES.contains(&last)
            || last == "bearer"
    });
    last_says && says_a_credential(&said) && !said.iter().any(|word| reads(word))
}

fn can_only_be_a_credential(said: &[String]) -> bool {
    let Some(last) = said.last().map(String::as_str) else {
        return false;
    };
    CREDENTIALS.contains(&last)
        || matches!(last, "bearer" | "secret" | "secrets")
        || (TOKENS.contains(&last) && !any_of(said, &OTHER_TOKENS))
        || (said.len() >= 2 && says_what_a_caller_holds(&said[said.len() - 2..]))
        || (HELD_KEY_WORDS.contains(&last) && says_a_key_to_sign_with(said))
}

fn held_and_written_as(said: &[String]) -> (&[String], &[String]) {
    let held = said.iter().rposition(|word| !ENCODINGS.contains(&word.as_str()));
    said.split_at(held.map_or(0, |last| last + 1))
}

fn is_literal(token: &str) -> bool {
    token.starts_with(STRING_NAME) || token.starts_with(STRING_BYTES)
}

fn is_only_a_literal(value: &[String]) -> bool {
    let names = || value.iter().filter(|token| is_name(token));
    names().any(|name| is_literal(name))
        && names().all(|name| is_literal(name) || LITERAL_WRAPPING.contains(&name.as_str()))
}

fn names_a_key_or_secret(said: &[String]) -> bool {
    (any_of(said, &KEY_WORDS) || any_of(said, &["secret", "secrets"])) && !said.iter().any(|word| reads(word))
}

const GENERATES_AT_RANDOM: [&[&str]; 4] = [&["rand"], &["getrandom"], &["uuid"], &["ring", "rand"]];

fn in_a_random_crate(name: &str) -> bool {
    let path = name.trim_start_matches(|c: char| matches!(c, '<' | '&' | ':' | ' '));
    let parts: Vec<&str> = path.split("::").collect();
    GENERATES_AT_RANDOM.iter().any(|from| parts.starts_with(from))
}

fn says_randomness(name: &str) -> bool {
    let said = words(name);
    let is_random = |word: &String| {
        word.starts_with("rand")
            || word.ends_with("rng")
            || NONCES.contains(&word.as_str())
            || matches!(word.as_str(), "entropy" | "getrandom" | "uuid")
            || (word == "generate" && in_a_random_crate(name))
    };
    !is_literal(name) && (said.first().is_some_and(|first| first == "gen") || said.iter().any(is_random))
}

fn draws_randomness(tokens: &[String]) -> bool {
    let seals = tokens.iter().any(|token| any_of(&words(token), &SEALING));
    tokens
        .iter()
        .any(|token| says_randomness(token) && !(seals && any_of(&words(token), &NONCES)))
}

fn bindings(body: &[String]) -> Vec<(Vec<String>, &[String])> {
    let mut found = Vec::new();
    for (i, name) in body.iter().enumerate().filter(|(_, token)| is_name(token)) {
        let at = |j: usize| body.get(j).map_or("", String::as_str);
        let is_assigned = at(i + 1) == "=" && !matches!(at(i + 2), "=" | ">");
        if !is_assigned && at(i + 1) != ":" {
            continue;
        }
        let is_let = i.checked_sub(1).is_some_and(|before| {
            at(before) == "let" || (at(before) == "mut" && before.checked_sub(1).is_some_and(|b| at(b) == "let"))
        });
        let is_typed = at(i + 1) == ":";
        let rest = &body[i + 2..];
        let mut depth = 0;
        let mut end = rest.len();
        let mut assigned_at = None;
        for (j, token) in rest.iter().enumerate() {
            match token.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" if depth == 0 => {
                    end = j;
                    break;
                }
                ")" | "]" | "}" => depth -= 1,
                ";" if depth == 0 => {
                    end = j;
                    break;
                }
                "," if depth == 0 && !is_let => {
                    end = j;
                    break;
                }
                "=" if depth == 0 && is_let && is_typed && assigned_at.is_none() => assigned_at = Some(j + 1),
                _ => {}
            }
        }
        found.push((words(name), &rest[assigned_at.unwrap_or(0).min(end)..end]));
    }
    found
}

fn draws_at_random_as(body: &[String], names_it: &dyn Fn(&[String]) -> bool) -> bool {
    let bound = bindings(body)
        .into_iter()
        .any(|(said, value)| names_it(&said) && draws_randomness(value));
    let given_as_a_string = body
        .iter()
        .enumerate()
        .any(|(i, token)| is_literal(token) && names_it(&words(token)) && draws_randomness(statement_around(body, i)));
    bound
        || given_as_a_string
        || (0..body.len().saturating_sub(2)).any(|i| {
            let is_filled = body[i] == "&" && body[i + 1] == "mut" && is_name(&body[i + 2]);
            let mut place = body[i + 2..].iter().take_while(|token| is_name(token) || *token == ".");
            is_filled && place.any(|name| names_it(&words(name))) && draws_randomness(statement_around(body, i))
        })
}

fn statement_around(body: &[String], at: usize) -> &[String] {
    let ends = |token: &String| matches!(token.as_str(), ";" | "{" | "}");
    let start = body[..at].iter().rposition(ends).map_or(0, |before| before + 1);
    let end = body[at..].iter().position(ends).map_or(body.len(), |after| at + after);
    &body[start..end]
}

fn holds_key_bytes(tokens: &[String], at: usize) -> bool {
    let name_at = at
        + if tokens.get(at + 1).is_some_and(|t| t == "mut") {
            2
        } else {
            1
        };
    let (Some(name), Some(":")) = (tokens.get(name_at), tokens.get(name_at + 1).map(String::as_str)) else {
        return false;
    };
    let said = words(name);
    let (held, written_as) = held_and_written_as(&said);
    let Some(last) = held.last().map(String::as_str) else {
        return false;
    };
    let is_held_key = HELD_KEY_WORDS.contains(&last);
    let any_literal = can_only_be_a_credential(held) || (is_held_key && written_as.iter().any(|word| word != "bytes"));
    if !is_held_key && !any_literal {
        return false;
    }
    let mut brackets = 0;
    let mut numbers = 0;
    let mut numbers_listed = false;
    for (i, token) in tokens.iter().enumerate().skip(name_at) {
        match token.as_str() {
            "[" | "(" | "{" => brackets += 1,
            "]" | ")" | "}" => brackets -= 1,
            ";" if brackets == 0 => break,
            ";" => {
                let of_bytes = tokens[i - 1].ends_with("u8");
                let length = tokens.get(i + 1).and_then(|length| length.parse::<usize>().ok());
                if of_bytes && length.is_some_and(|length| any_literal || length >= FEWEST_KEY_BYTES) {
                    return true;
                }
            }
            literal if any_literal && (literal.starts_with(STRING_NAME) || literal.starts_with(STRING_BYTES)) => {
                return true;
            }
            literal if literal.len() >= STRING_BYTES.len() + FEWEST_KEY_BYTES && literal.starts_with(STRING_BYTES) => {
                return true;
            }
            number if number.starts_with(|c: char| c.is_ascii_digit()) => {
                numbers += 1;
                numbers_listed |= brackets > 0;
            }
            _ => {}
        }
    }
    numbers >= FEWEST_KEY_BYTES || (any_literal && numbers_listed)
}

struct Walks {
    at_boot: HashMap<(usize, usize), String>,
    recording: HashMap<(usize, usize), String>,
    boot_nodes: HashMap<usize, Option<usize>>,
    recording_nodes: HashMap<usize, Option<usize>>,
}

impl Walks {
    fn of(graph: &Graph, files: &[CodeFile]) -> Result<Walks> {
        let mut index: HashMap<(&str, &str), Vec<(usize, usize)>> = HashMap::new();
        for (at_file, file) in files.iter().enumerate() {
            for (at, function) in file.functions.iter().enumerate() {
                index
                    .entry((file.package.as_str(), function.name.as_str()))
                    .or_default()
                    .push((at_file, at));
            }
        }
        let sources: Vec<Vec<(usize, usize)>> = (0..graph.nodes.len())
            .map(|at| sources_of(graph, at, files, &index))
            .collect();
        let tops = || (0..graph.nodes.len()).filter(|&at| graph.nodes[at].parent.is_none());
        let source_says = |at: usize, says: &dyn Fn(&Function) -> bool| {
            sources[at].iter().any(|&(file, one)| says(&files[file].functions[one]))
        };
        let mut boot: Vec<usize> = tops()
            .filter(|&at| {
                let node = &graph.nodes[at];
                let said_by_itself = || {
                    starts_at_boot(
                        node.name(),
                        &node.path.iter().flat_map(|part| words(part)).collect::<Vec<_>>(),
                    )
                };
                source_says(at, &Function::starts_at_boot) || (sources[at].is_empty() && said_by_itself())
            })
            .collect();
        if !boot.iter().any(|&at| graph.nodes[at].name() == "activate") {
            return Err("the compiler's output holds no `activate`, so there is no boot to walk from".to_string());
        }
        boot.extend(&graph.drops);
        let mut boot_nodes = graph.walk(&boot);
        for main in tops().filter(|&at| graph.nodes[at].name() == "main" && graph.nodes[at].is_free()) {
            boot_nodes.entry(main).or_insert(None);
            for (called, bound) in graph.reached_by(main, &None) {
                boot_nodes.entry(called).or_insert(Some(main));
                if graph.nodes[called].parent == Some(main) {
                    for (inner, _) in graph.reached_by(called, &bound) {
                        boot_nodes.entry(inner).or_insert(Some(called));
                    }
                }
            }
        }
        let recording: Vec<usize> = tops()
            .filter(|&at| source_says(at, &Function::records_the_platform_issuer))
            .collect();
        let recording_nodes = graph.walk(&recording);
        let in_source = |nodes: &HashMap<usize, Option<usize>>| {
            let mut reached = HashMap::new();
            for &at in nodes.keys() {
                for &source in &sources[at] {
                    reached.entry(source).or_insert_with(|| graph.route(nodes, at));
                }
            }
            reached
        };
        Ok(Walks {
            at_boot: in_source(&boot_nodes),
            recording: in_source(&recording_nodes),
            boot_nodes,
            recording_nodes,
        })
    }

    fn real_calls_that_issue(&self, graph: &Graph) -> Vec<String> {
        let mut found = BTreeSet::new();
        for (nodes, when) in [
            (&self.boot_nodes, "at boot"),
            (
                &self.recording_nodes,
                "while recording the platform issuer, which creates no credential and no key",
            ),
        ] {
            for &at in nodes.keys() {
                let node = &graph.nodes[at];
                for call in node.calls.iter().chain(node.values_named()) {
                    if let Some(why) = call_that_issues(&graph.names_of(call)) {
                        let route = graph.route(nodes, at);
                        found.insert(format!(
                            "{} {why} {when}, by calling {}: {route}",
                            graph.shown(at),
                            call.text
                        ));
                    }
                }
            }
        }
        found.into_iter().collect()
    }
}

fn says_a_key_is_made_in(said: &[String]) -> bool {
    matches!(said, [before @ .., made]
        if KEY_MADE.contains(&made.as_str()) && (any_of(before, &KEY_WORDS) || any_of(before, &["secret", "secrets"])))
}

fn call_that_issues(names: &[String]) -> Option<&'static str> {
    let says = |said: &dyn Fn(&[String]) -> bool| names.iter().any(|name| said(&words(name)));
    if names.iter().any(|name| says_randomness(name)) {
        return Some("draws at random");
    }
    let signs = |said: &[String]| {
        (any_of(said, &REAL_SIGNING) || says_hmac(said) || follows(said, "key", "pair"))
            && !any_of(said, &NUMBER_SIGN)
            && !said.iter().any(|word| reads(word))
    };
    if says(&signs) {
        return Some("signs");
    }
    let derives = |said: &[String]| {
        any_of(said, &REAL_DERIVING)
            || follows(said, "keyed", "hash")
            || follows(said, "keyed", "digest")
            || follows(said, "derive", "key")
    };
    if says(&derives) {
        return Some("derives from a secret");
    }
    if says(&|said| any_of(said, &REAL_WRAPPING) || follows(said, "wrap", "key")) {
        return Some("seals");
    }
    None
}

fn sources_of(
    graph: &Graph,
    at: usize,
    files: &[CodeFile],
    index: &HashMap<(&str, &str), Vec<(usize, usize)>>,
) -> Vec<(usize, usize)> {
    let mut top = at;
    while let Some(parent) = graph.nodes[top].parent {
        top = parent;
    }
    let node = &graph.nodes[top];
    if node.derived {
        return Vec::new();
    }
    let Some(named) = index.get(&(node.package.as_str(), node.name())) else {
        return Vec::new();
    };
    let of = |&(file, one): &(usize, usize)| &files[file].functions[one];
    let narrowed = |keep: &dyn Fn(&Function) -> bool| -> Vec<(usize, usize)> {
        named.iter().copied().filter(|one| keep(of(one))).collect()
    };
    let first_nonempty = |choices: Vec<Vec<(usize, usize)>>| {
        choices
            .into_iter()
            .find(|choice| !choice.is_empty())
            .unwrap_or_default()
    };
    if let Some((file, text)) = &node.impl_at {
        let header: Vec<String> = scan(text.strip_prefix("impl").unwrap_or(text))
            .tokens
            .iter()
            .filter(|token| is_name(token))
            .flat_map(|token| words(token))
            .collect();
        let is_it = |function: &Function| {
            matches!(&function.holder, Holder::Impl(said)
                if said.len().min(header.len()) > 0 && said[..said.len().min(header.len())] == header[..said.len().min(header.len())])
        };
        return first_nonempty(vec![
            narrowed(&|function| function.file == *file && is_it(function)),
            narrowed(&|function| function.file == *file),
        ]);
    }
    let modules = &node.path[..node.path.len().saturating_sub(1)];
    let is_default_body = |function: &Function| {
        matches!(&function.holder, Holder::Trait(said)
            if modules.last().is_some_and(|owner| { let owner = words(owner); said.starts_with(&owner) }))
    };
    let around_it = |function: &Function| {
        modules
            .iter()
            .all(|module| words(module).iter().all(|word| function.within.contains(word)))
    };
    let is_free = |function: &Function| matches!(function.holder, Holder::Free);
    first_nonempty(vec![
        narrowed(&is_default_body),
        narrowed(&|function| is_free(function) && around_it(function)),
        narrowed(&is_free),
        narrowed(&around_it),
        named.clone(),
    ])
}

fn names_that_issue(file: &CodeFile, at_file: usize, walks: &Walks) -> BTreeMap<String, String> {
    let (tokens, place, in_egress) = (&file.tokens, file.place.as_str(), file.in_egress);
    let may_sign = |said: &[String]| in_egress && signs_a_call(said);
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    if says_its_own_issuer(&words(place)) {
        found.insert("its file".to_string(), "is named as an issuer".to_string());
    }
    for (i, token) in tokens.iter().enumerate().filter(|(_, token)| is_name(token)) {
        let next = tokens.get(i + 1).map_or("", String::as_str);
        let said = words(token);
        if signs(token, next) && !may_sign(&said) {
            found.insert(token.clone(), "signs, and the kernel can only verify".to_string());
        }
        let is_a_module = i.checked_sub(1).is_some_and(|before| tokens[before] == "mod");
        if is_an_issuer_type(token) || (is_a_module && says_its_own_issuer(&said)) {
            found.insert(token.clone(), "is named as an issuer".to_string());
        }
        if matches!(token.as_str(), "const" | "static") && holds_key_bytes(tokens, i) {
            let name = tokens.get(i + 1).filter(|name| *name != "mut").or(tokens.get(i + 2));
            found.insert(
                name.cloned().unwrap_or_default(),
                "holds the bytes of a key or a credential".to_string(),
            );
        }
        if let Some(why) = breaks(&said).filter(|_| !may_sign(&said)) {
            found.insert(token.clone(), why.to_string());
        }
        let is_call = |then: &&String| then.starts_with(|c: char| c.is_lowercase() || c == '_');
        if let ("::" | ".", Some(then)) = (next, tokens.get(i + 2).filter(is_call)) {
            let across = [said, words(then)].concat();
            if let Some(why) = breaks(&across).filter(|_| !may_sign(&across)) {
                found.insert(format!("{token}{next}{then}"), why.to_string());
            }
        }
    }
    for (at, function) in file.functions.iter().enumerate() {
        let at_boot = walks.at_boot.get(&(at_file, at));
        let recording = walks.recording.get(&(at_file, at));
        let why = function
            .holds_or_makes_a_key(at_boot.is_some(), recording.is_some())
            .map(|why| match at_boot.or(recording) {
                Some(route) => format!("{why}: {route}"),
                None => why.to_string(),
            })
            .or_else(|| {
                (!may_sign(&function.said_around()))
                    .then(|| function.breaks())
                    .flatten()
                    .map(str::to_string)
            });
        if let Some(why) = why {
            found.entry(function.name.clone()).or_insert(why);
        }
    }
    found
}

enum Holder {
    Free,
    Impl(Vec<String>),
    Trait(Vec<String>),
}

fn starts_at_boot(name: &str, within: &[String]) -> bool {
    let by_itself = match name {
        "main" => false,
        "start" => follows(within, "actor", "machine"),
        name => BOOT_BY_ITSELF.contains(&name),
    };
    by_itself || is_named_for_boot(name, within)
}

fn is_named_for_boot(name: &str, within: &[String]) -> bool {
    let name = words(name);
    any_of(&name, &AT_BOOT)
        || any_of(within, &AT_BOOT)
        || AT_BOOT_PAIRS
            .iter()
            .any(|(first, then)| follows(&name, first, then) || follows(within, first, then))
}

struct Function {
    name: String,
    returns: Vec<String>,
    answers: Vec<String>,
    within: Vec<String>,
    body: Vec<String>,
    body_past_labels: Vec<String>,
    tokens: Vec<String>,
    file: String,
    holder: Holder,
}

impl Function {
    fn is_named_for_boot(&self) -> bool {
        is_named_for_boot(&self.name, &self.within)
    }

    fn records_the_platform_issuer(&self) -> bool {
        let said = [words(&self.name), self.within.clone()].concat();
        any_of(&said, &["platform"]) && any_of(&said, &ISSUER_WORDS) && !self.only_reads()
    }

    fn starts_at_boot(&self) -> bool {
        starts_at_boot(&self.name, &self.within)
    }

    fn said_around(&self) -> Vec<String> {
        let returned = self.returns.iter().flat_map(|returned| words(returned));
        let name_and_returned = words(&self.name).into_iter().chain(returned);
        name_and_returned.chain(self.within.iter().cloned()).collect()
    }

    fn only_reads(&self) -> bool {
        CONVERSIONS.contains(&self.name.as_str()) || words(&self.name).iter().any(|word| reads(word))
    }

    fn says_a_token(&self, said: &[String]) -> bool {
        any_of(said, &TOKENS) && !any_of(said, &OTHER_TOKENS) && !any_of(&self.within, &OTHER_TOKENS)
    }

    fn holds_or_makes_a_key(&self, called_at_boot: bool, called_recording: bool) -> Option<&'static str> {
        let name = words(&self.name);
        let can_only_hold_one = |said: &[String]| {
            let (held, _) = held_and_written_as(said);
            let is_of_a_lexer = any_of(said, &TOKENS) && !self.says_a_token(said);
            can_only_be_a_credential(held) && !is_of_a_lexer && !said.iter().any(|word| reads(word))
        };
        let binds_a_literal = bindings(&self.tokens)
            .into_iter()
            .any(|(said, value)| can_only_hold_one(&said) && is_only_a_literal(value));
        if binds_a_literal || (can_only_hold_one(&name) && is_only_a_literal(&self.tokens)) {
            return Some("holds the bytes of a key or a credential");
        }
        let is_what_a_caller_presents = |said: &[String]| {
            let is_presented = can_only_hold_one(said)
                || says_signed_in(said)
                || any_of(said, &PASSES)
                || (any_of(said, &ISSUER_WORDS) && names_a_key_or_secret(said));
            is_presented && !is_about_a_link_value(said) && !said.iter().any(|word| reads(word))
        };
        if draws_at_random_as(&self.tokens, &is_what_a_caller_presents) {
            return Some("draws a credential at random, and the kernel can only verify");
        }
        let names_a_new_key = |body_name: &String| {
            let body_name = words(body_name);
            let holds_a_secret = any_of(&body_name, &KEY_WORDS) || any_of(&body_name, &["secret", "secrets"]);
            let says_new_first = body_name
                .iter()
                .position(|word| word == "new")
                .is_some_and(|new| names_a_key_or_secret(&body_name[new..]));
            let is_a_new_key = any_of(&body_name, &["keygen"])
                || (holds_a_secret && any_of(&body_name, &NEW_KEY_WORDS))
                || says_a_key_is_made_in(&body_name)
                || says_new_first;
            is_a_new_key && !body_name.iter().any(|word| reads(word))
        };
        let at_boot = called_at_boot || self.is_named_for_boot() || BOOT_BY_ITSELF.contains(&self.name.as_str());
        let names_a_credential = |body_name: &String| {
            let said = words(body_name);
            let is_one = says_a_credential(&said) || self.says_a_token(&said);
            is_one && !said.iter().any(|word| reads(word))
        };
        let makes_a_key_where_it_is = says_a_key_is_made_in(&[self.within.clone(), name].concat());
        let names_a_new_one = !self.only_reads()
            && (makes_a_key_where_it_is
                || names_a_new_key(&self.name)
                || self.body_past_labels.iter().any(names_a_new_key));
        let makes_a_new_key = names_a_new_one || draws_at_random_as(&self.tokens, &names_a_key_or_secret);
        let names_at_boot = !self.only_reads()
            && (names_a_credential(&self.name)
                || names_a_new_key(&self.name)
                || self.body.iter().any(names_a_credential)
                || self.body_past_labels.iter().any(names_a_new_key));
        if at_boot && (makes_a_new_key || names_at_boot || draws_randomness(&self.tokens)) {
            return Some("makes a credential or key at boot");
        }
        ((called_recording || self.records_the_platform_issuer()) && makes_a_new_key)
            .then_some("makes a key while recording the platform issuer, which creates none")
    }

    fn breaks(&self) -> Option<&'static str> {
        let name = words(&self.name);
        let kinds: Vec<String> = self
            .returns
            .iter()
            .filter_map(|returned| words(returned).pop())
            .collect();
        if let Some(why) = breaks(&[name.clone(), kinds.clone()].concat()) {
            return Some(why);
        }
        let is_a_conversion = CONVERSIONS.contains(&self.name.as_str());
        let only_reads = self.only_reads();
        let handed_back = if only_reads { &self.answers } else { &self.returns };
        let says_a_token = |said: &[String]| self.says_a_token(said);
        if handed_back.iter().any(|returned| is_a_made_credential(returned)) && !is_a_conversion {
            return Some("makes a credential");
        }
        let said_of_what_is_back = name
            .split(|word| word == "of" || word == "from")
            .next()
            .unwrap_or_default();
        let hands_back_text = handed_back
            .iter()
            .any(|returned| OWNED_TEXT.contains(&returned.as_str()));
        let says_what_is_presented = says_a_credential(said_of_what_is_back)
            || says_a_token(said_of_what_is_back)
            || says_it_signs_in(said_of_what_is_back)
            || says_signed_in(said_of_what_is_back)
            || makes_what_is_presented(said_of_what_is_back);
        if says_what_is_presented && !is_about_a_link_value(said_of_what_is_back) && hands_back_text && !is_a_conversion
        {
            return Some(
                "hands back a credential as text or bytes: a verifier answers with a typed principal or a bool, \
                 and past `of` or `from` a name says what it read",
            );
        }
        let is_a_token =
            |said: &[String]| said.last().is_some_and(|last| TOKENS.contains(&last.as_str())) && says_a_token(said);
        let is_what_is_presented = |said: &[String]| {
            said.last()
                .is_some_and(|last| SIGNED_IN.contains(&last.as_str()) || PASSES.contains(&last.as_str()))
        };
        let returns_a_token = |type_name: &String| {
            let said = words(type_name);
            (is_a_token(&said) || is_what_is_presented(&said)) && !(only_reads && said.iter().any(|word| reads(word)))
        };
        let makes_a_token = |body_name: &String| {
            let said = words(body_name);
            let Some((made, type_name)) = said.split_last() else {
                return false;
            };
            let is_made = LOOSELY_MAKING.contains(&made.as_str()) || made == "from";
            body_name.starts_with(char::is_uppercase) && is_made && is_a_token(type_name)
        };
        let is_named_as_other = any_of(&name, &OTHER_TOKENS);
        if !is_a_conversion
            && !is_named_as_other
            && (handed_back.iter().any(returns_a_token) || (!only_reads && self.body.iter().any(makes_a_token)))
        {
            return Some("makes a credential");
        }
        let names_hmac = |body_name: &String| !is_literal(body_name) && says_hmac(&words(body_name));
        if !(only_reads && !hands_back_text) && (says_hmac(&name) || self.body.iter().any(names_hmac)) {
            return Some(
                "signs with an HMAC, and the kernel can only verify: a digest that is no credential, as a \
                 principal id is (S-AUTH-01), takes a keyed hash such as blake3::keyed_hash, and the one authorizer \
                 says it signs what it sends",
            );
        }
        let leads_with_one = name.first().is_some_and(|first| {
            let first = std::slice::from_ref(first);
            says_a_credential(first) || any_of(first, &TOKENS)
        });
        let hands_one_back = any_of(&kinds, &TOKENS) || leads_with_one;
        if hands_one_back && any_of(&self.within, &ISSUER_WORDS) && !only_reads {
            return Some("makes a credential");
        }
        let is_a_constructor = matches!(name.as_slice(), [word] if matches!(word.as_str(), "new" | "fresh"));
        let hands_back_its_own_type = handed_back.iter().any(|returned| {
            !BARE_VALUES.contains(&returned.as_str()) && words(returned).iter().all(|word| self.within.contains(word))
        });
        let makes_loosely = (hands_back_text || hands_back_its_own_type)
            && name
                .iter()
                .all(|word| MAKING.contains(&word.as_str()) || LOOSELY_MAKING.contains(&word.as_str()));
        let only_says_making =
            is_a_constructor || makes_loosely || name.iter().all(|word| MAKING.contains(&word.as_str()));
        let within_reads = self.within.iter().any(|word| reads(word));
        let within_an_issuer = any_of(&self.within, &ISSUER_WORDS) && !any_of(&self.within, &ISSUER_RECORDS);
        let within_what_is_presented = any_of(&self.within, &SIGNED_IN) || any_of(&self.within, &PASSES);
        let where_says_what = says_a_credential(&self.within)
            || says_a_token(&self.within)
            || (hands_back_text && (within_an_issuer || within_what_is_presented));
        if only_says_making && where_says_what && !within_reads {
            return Some("makes a credential");
        }
        if !any_of(&name, &ISSUING) {
            return None;
        }
        let around = self.said_around();
        let is_only_the_verb = name.iter().all(|word| ISSUING.contains(&word.as_str()));
        let is_of_a_link_or_a_read = is_about_a_link_value(&around) || around.iter().any(|word| reads(word));
        let is_a_noun = name
            .iter()
            .any(|word| kinds.iter().any(|kind| word.starts_with(kind.as_str())));
        let says_by_its_type = self
            .returns
            .iter()
            .any(|returned| !BARE_VALUES.contains(&returned.as_str()) && !returned.ends_with("Error"));
        let says_what = is_of_a_link_or_a_read || is_a_noun || says_by_its_type;
        breaks(&around)
            .or((any_of(&name, &MINTING) && !says_what).then_some("mints, and its type does not say what"))
            .or((is_only_the_verb && !says_what).then_some("says it issues and not what"))
    }
}

fn functions(tokens: &[String], place: &str, file: &str) -> Vec<Function> {
    let mut found = Vec::new();
    let mut depth = 0;
    let mut around: Vec<(i32, Vec<String>, &str)> = Vec::new();
    let mut head: Option<(Vec<String>, &str)> = None;
    for (i, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "{" => {
                depth += 1;
                around.extend(head.take().map(|(words, keyword)| (depth, words, keyword)));
            }
            "}" => {
                depth -= 1;
                around.retain(|(opened_at, ..)| *opened_at <= depth);
            }
            ";" => head = None,
            "impl" | "mod" | "trait" => {
                let words = head.take().map(|(words, _)| words).unwrap_or_default();
                head = Some((words, token.as_str()));
            }
            "fn" => {
                if let Some(name) = tokens.get(i + 1).filter(|name| is_name(name)) {
                    let within = around.iter().flat_map(|(_, words, _)| words).cloned();
                    let this_type = around.last().map(|(_, words, _)| words.join("_"));
                    let body_tokens = body_of(tokens, i + 2);
                    let (returns, answers) = returned_names(tokens, i + 2, this_type.as_ref());
                    let (body, body_past_labels) = body_names(body_tokens);
                    let holder = around.iter().rev().find_map(|(_, words, keyword)| match *keyword {
                        "impl" => Some(Holder::Impl(words.clone())),
                        "trait" => Some(Holder::Trait(words.clone())),
                        _ => None,
                    });
                    found.push(Function {
                        name: name.clone(),
                        returns,
                        answers,
                        within: words(place).into_iter().chain(within).collect(),
                        body,
                        body_past_labels,
                        tokens: body_tokens.to_vec(),
                        file: file.to_string(),
                        holder: holder.unwrap_or(Holder::Free),
                    });
                }
            }
            name => {
                if let (true, Some((head, _))) = (is_name(name), head.as_mut()) {
                    head.extend(words(name));
                }
            }
        }
    }
    found
}

fn returned_names(tokens: &[String], start: usize, this_type: Option<&String>) -> (Vec<String>, Vec<String>) {
    let mut found = Vec::new();
    let mut answers = Vec::new();
    let mut brackets = 0;
    let mut past_arrow = false;
    let mut open = Vec::new();
    let mut refused_within = None;
    for (i, token) in tokens.iter().enumerate().skip(start) {
        match token.as_str() {
            "(" | "[" => brackets += 1,
            ")" | "]" => brackets -= 1,
            "{" | ";" | "where" if brackets == 0 => break,
            ">" if tokens[i - 1] == "-" => past_arrow |= brackets == 0,
            "<" if past_arrow => open.push((tokens[i - 1] == "Result", brackets)),
            ">" if past_arrow => {
                if refused_within == Some(open.len()) {
                    refused_within = None;
                }
                open.pop();
            }
            "," if refused_within.is_none() && open.last() == Some(&(true, brackets)) => {
                refused_within = Some(open.len());
            }
            _ if !past_arrow || !is_name(token) || is_borrowed(tokens, i) => {}
            name => {
                let name = if name == "Self" {
                    this_type.cloned()
                } else {
                    Some(name.to_string())
                };
                if refused_within.is_none() {
                    answers.extend(name.clone());
                }
                found.extend(name);
            }
        }
    }
    (found, answers)
}

fn is_borrowed(tokens: &[String], at: usize) -> bool {
    let is_ref = |back: usize| at.checked_sub(back).is_some_and(|i| tokens[i] == "&");
    is_ref(1) || is_ref(2) || (tokens[at - 1] == "mut" && is_ref(3))
}

fn body_of(tokens: &[String], start: usize) -> &[String] {
    let mut brackets = 0;
    let mut depth = 0;
    let mut opened = start;
    for (i, token) in tokens.iter().enumerate().skip(start) {
        match token.as_str() {
            "(" | "[" => brackets += 1,
            ")" | "]" => brackets -= 1,
            ";" if brackets == 0 && depth == 0 => return &[],
            "{" => {
                if depth == 0 {
                    opened = i + 1;
                }
                depth += 1;
            }
            "}" => {
                depth -= 1;
                if depth == 0 {
                    return &tokens[opened..i];
                }
            }
            _ => {}
        }
    }
    &[]
}

fn body_names(body: &[String]) -> (Vec<String>, Vec<String>) {
    let mut found = Vec::new();
    let mut past_labels = Vec::new();
    for (i, name) in body.iter().enumerate().filter(|(_, token)| is_name(token)) {
        let at = |j: usize| body.get(j).map_or("", String::as_str);
        let is_variant = name.starts_with(char::is_uppercase)
            && i.checked_sub(1).is_some_and(|before| at(before) == "::")
            && !matches!(at(i + 1), "(" | "{" | "::");
        let is_arm = is_literal(name)
            && (at(i + 1) == "=" && at(i + 2) == ">"
                || i.checked_sub(2)
                    .is_some_and(|before| at(before) == "=" && at(before + 1) == ">"));
        let then = body.get(i + 2).filter(|then| is_name(then));
        let pair = match (at(i + 1), then) {
            ("::" | "." | "=", Some(then)) => Some(format!("{name}_{then}")),
            _ => None,
        };
        let leads_a_variant = at(i + 1) == "::"
            && then.is_some_and(|then| then.starts_with(char::is_uppercase) && !matches!(at(i + 3), "(" | "{" | "::"));
        found.push(name.to_string());
        found.extend(pair.clone());
        if !is_variant && !is_arm {
            past_labels.push(name.to_string());
            if !leads_a_variant {
                past_labels.extend(pair);
            }
        }
    }
    (found, past_labels)
}
