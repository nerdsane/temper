//! `checks/43-no-issuer` (S-AUTH-09): the kernel holds no code or key that issues credentials.
//!
//! An issuer is a plugin, a separate program outside the kernel's crates, so the kernel can only
//! verify. This reads the resolved crate graph and every file of every kernel crate, as tokens:
//!
//! - no kernel crate is an issuer, builds one, or links an issuer or a library made to issue
//!   credentials, whatever features are on;
//! - an issuer's crate is a program;
//! - no name in a kernel crate says it makes a credential, signs, or holds a key to sign with, and no
//!   type is named as what issues them, and a string that reads as one name counts as that name;
//! - no function hands back a credential unless its name or the type says it read one, and none that
//!   says it mints hands back only text or bytes, as a credential is, unless it is a link value;
//! - no function whose name says a credential or a token hands back owned text or bytes, whatever its
//!   verb, unless its name says it reads: `subject_of_jwt` and `principal_from_credential` say what they
//!   read it for; none hands back or makes a bare `Token`, outside a lexer or a parser; and none that
//!   says it logs in or makes a session hands back text or bytes, which is what its caller presents next;
//! - no function named only for making is inside what says a credential or a token, or hands back text
//!   or bytes inside an issuer, unless that is a record of one: `impl TokenService { fn create() }` and
//!   `impl Issuer { fn encode() -> String }`, where `impl IssuerBinding { fn encode() -> Vec<u8> }` holds
//!   what the kernel verifies against;
//! - no function signs with an HMAC, outside the door, unless its name says it reads: checking a webhook
//!   needs one, and making a value with a secret the kernel holds is issuing with no signing library. A
//!   digest that is no credential, as a principal id is (S-AUTH-01), takes a keyed hash: an HMAC fails
//!   here whatever it is for, and `blake3::keyed_hash` does not;
//! - no function that runs at boot, or that one of those calls by name in any file of the kernel's
//!   crates, however many calls away, directly, through a path or on a value, names a credential or
//!   makes a new key, since a start never mints either (S-CLUSTER-02). A call on a value can be any
//!   type's, so it counts when one kernel function alone has that name. Boot is the runtime's `activate`,
//!   the seam's `start` and what is named for it. `main` also reaches what serves requests, so what it
//!   calls itself counts and the walk goes no further. A new key is also a name for a key or secret,
//!   bound or passed by `&mut`, in a statement that names randomness;
//! - no file in a kernel crate holds a private key, no constant named for a key or a credential holds
//!   the bytes of one, however its name says they are written out, and no constant, binding or function
//!   whose name can only mean a credential holds any literal at all;
//! - a kernel crate builds nothing from outside its directory, which this check would not read.
//!
//! Three things the kernel does are not issuing, so they pass. Minting a link value with its grant
//! (S-POLICY-11): a name that says `link` is about one, unless it also says credential, whose, or
//! something else a caller could present (a token, a pass, a session or claims).
//! Recording the platform issuer at a cluster's first start (S-CLUSTER-02): `issuer` alone only names
//! what the kernel verifies against. Signing what the one door out sends, for another service to check:
//! in the crate `checks/crates.txt` lets link an HTTP client, a word for signing counts only beside a
//! word for a credential, an issuer or who v1 made one for. A key's bytes count there as anywhere.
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
/// Words that can mean making, but beside a parser's token mean something else: `token_start`.
const LOOSELY_MAKING: [&str; 9] = [
    "derive", "fresh", "grant", "init", "new", "random", "rotate", "seed", "start",
];
/// Words for when, which count only beside a word for issuing: `boot` also counts as making.
const AT_START: [&str; 5] = ["boot", "bootstrap", "init", "start", "startup"];
/// A function runs at boot if its name or where it is defined has one of these, if its name is one of
/// `BOOT_BY_ITSELF`, or if it has one of `AT_BOOT_PAIRS` in order. `start_timer` and `start_attempt` are
/// no boot, and neither is `init_timer`. `activate` is the runtime's start hook.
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
/// Words that can only mean a credential.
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
/// A parser has tokens too, so this counts only beside a word for issuing, for making or for who holds
/// it, unless one of `TOKEN_KINDS` says it is a credential. A lexer's `make_token` is renamed.
const TOKENS: [&str; 2] = ["token", "tokens"];
const TOKEN_KINDS: [&str; 7] = ["access", "api", "auth", "bearer", "id", "refresh", "session"];
/// A token with one of these beside it says what it is, and it is not a credential.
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
/// Words for what a credential can be made of, which count only beside a word for issuing. Beside
/// one, a key counts too: a start never mints a credential or key (S-CLUSTER-02).
const LIKE_CREDENTIALS: [&str; 26] = [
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
/// What the kernel keeps about an issuer it verifies against, whose own text or bytes are no credential.
const ISSUER_RECORDS: [&str; 5] = ["binding", "bindings", "config", "record", "records"];
/// Words for what a person is given to present next, which count beside making or by themselves.
const SIGNED_IN: [&str; 4] = ["login", "logins", "session", "sessions"];
/// What a type's name says before `Issuer` when it is the kernel's own issuer, the words for a
/// credential aside. `PlatformIssuer` and `TenantIssuer` name what the kernel verifies against.
const OWN_ISSUER: [&str; 5] = ["builtin", "default", "embedded", "internal", "local"];
const KEY_WORDS: [&str; 4] = ["jwk", "jwks", "key", "keys"];
/// Beside a key, these say it is new. A start reads store keys, so `make_key` says nothing there.
const NEW_KEY_WORDS: [&str; 5] = ["create", "fresh", "gen", "generate", "random"];
/// What a constant's name ends in when it says it holds a key, beside what can only be a credential.
const HELD_KEY_WORDS: [&str; 8] = ["key", "keys", "pass", "secret", "secrets", "seed", "token", "tokens"];
/// How a constant's name can say its value is written out, past what it holds: `PLATFORM_KEY_HEX`. All
/// but `bytes` can only be a value's: `GRANT_KEY_BYTES` can be a store's key.
const ENCODINGS: [&str; 6] = ["b64", "base64", "bytes", "der", "hex", "pem"];
/// What a literal is wrapped in to make text or bytes of it, which leaves it the literal it was.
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
/// The fewest bytes that count as a key, and more than any one word of a store's key has.
const FEWEST_KEY_BYTES: usize = 16;
/// Words for what a holder can be given in place of a token.
const SECRETS: [&str; 3] = ["pass", "secret", "secrets"];
/// Words that can only mean making: `issue` is a noun too.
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
/// What signing leaves, so making one is signing.
const SIGNATURES: [&str; 2] = ["signature", "signatures"];
/// Words for signing and what it is done with, for what the one door out sends.
const DOOR_SIGNING: [&str; 8] = [
    "private",
    "sign",
    "signature",
    "signatures",
    "signer",
    "signers",
    "signing",
    "signs",
];
/// What owned text or bytes are called in a return type, once `returned_names` has left out what is
/// only borrowed: `String`, `Vec<u8>`, `[u8; 32]`, `Box<str>`.
const OWNED_TEXT: [&str; 4] = ["Bytes", "String", "str", "u8"];
/// What a credential is on the wire and what wraps it, so handing one back says nothing of what is made.
const BARE_VALUES: [&str; 9] = ["Box", "Bytes", "Cow", "Option", "Result", "String", "Vec", "str", "u8"];
/// Who v1's boot made a credential for. No caller kind has these names, so the kernel has no reason to
/// name such a credential except to make one or to check one.
const HOLDERS: [&str; 4] = ["admin", "bootstrap", "operator", "superuser"];
/// Those of them a name can make: `bootstrap_admin` and `provision_operator` say what v1's boot did,
/// and `bootstrap_tenant` and `build_operator_ca_pool` do not.
const PEOPLE: [&str; 3] = ["admin", "operator", "superuser"];
/// Words beside `sign` that mean a number's.
const NUMBER_SIGN: [&str; 5] = ["bit", "bits", "extend", "has", "magnitude"];
/// Trait methods that only turn the one value they take into another.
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
/// The start of a word that says a name only reads what it is given.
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
    let mut door_dirs = BTreeSet::new();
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
                if classes.get(&linked.name).is_some_and(|listed| listed.is_the_door) {
                    door_dirs.insert(linked.dir.clone());
                }
            }
        }
    }

    let mut read = 0;
    let mut code_files = Vec::new();
    for dir in &kernel_dirs {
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
            code_files.push((shown, place, door_dirs.contains(dir), tokens));
        }
    }
    if read == 0 {
        return Err("found no file of any kernel crate to read".to_string());
    }
    // Boot and what it calls need not share a file, or a crate.
    let all_functions: Vec<Function> = code_files
        .iter()
        .flat_map(|(_, place, _, tokens)| functions(tokens, place))
        .collect();
    let boot_calls = calls_at_boot(&all_functions);
    for (shown, place, in_door, tokens) in &code_files {
        for (name, why) in names_that_issue(tokens, place, *in_door, &boot_calls) {
            broken.push(format!("{shown}: {name} {why}"));
        }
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
    // `include` alone is also a plain word: `Filter { include: true }`.
    let includes = |(i, token): (usize, &String)| match token.as_str() {
        "include_bytes" | "include_str" => true,
        "include" => tokens
            .get(i + 1)
            .is_some_and(|next| matches!(next.as_str(), "!" | "as")),
        _ => false,
    };
    tokens.iter().enumerate().any(includes) || attributes(tokens).iter().any(is_path)
}

/// This source with each string a name, so the rules read what it says: `scan` drops strings, and
/// `put("operator_credential", ..)` would say nothing. Prose stays dropped, and so does what a comment
/// or a character holds.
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

/// Where a block comment ends, past any nested in it.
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

/// How many `#` a string at this quote is raw with, where its text ends, and where it ends. A string
/// nothing closes ends with the file, since any file here may not be Rust.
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

/// How a string comes out as a name: one that reads as words, as a store's key does, or one that does
/// not, as a key's bytes do.
const STRING_NAME: &str = "string_literal_";
const STRING_BYTES: &str = "string_bytes_";

/// A string with a space in it is prose, such as a refusal's hint: "renew your credential". What it
/// says counts for nothing, and that it is a literal still does.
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

/// What a `crate <name> <class> [may ...]` line of `checks/crates.txt` says.
struct Listed {
    class: String,
    /// It may link an HTTP client, so it is the one door out.
    is_the_door: bool,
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
                is_the_door: may.contains(&"http"),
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
    let last_is_a_person = words.last().is_some_and(|last| PEOPLE.contains(&last.as_str()));
    let key = has(&KEY_WORDS);
    if names_a_signer
        || (key && has(&["private"]))
        || (has(&["signing"]) && (key || has(&["secret", "secrets", "seed"])))
        || (has(&ISSUER_WORDS) && has(&["private", "secret", "secrets", "signing"]))
        || ((has(&["jwt", "jws", "paseto", "macaroon"]) || has(&TOKENS)) && has(&["private", "secret", "secrets"]))
    {
        return Some("holds a key that issues credentials");
    }
    if is_about_a_link_value(words) {
        return None;
    }
    let credential = says_a_credential(words);
    let token = credential || (has(&TOKENS) && !has(&OTHER_TOKENS)) || has(&SIGNATURES);
    let what = token || has(&LIKE_CREDENTIALS) || has(&AT_START) || has(&HOLDERS) || has(&ISSUER_WORDS);
    if says_issuing(words) && what {
        return Some("issues a credential");
    }
    // `build_principal_from_credential` reads one, and `make_credential_from_claims` makes one.
    if let Some(from) = words.iter().position(|word| word == "from") {
        return breaks(&words[..from]);
    }
    let makes = ((token || (key && has(&ISSUER_WORDS))) && has(&MAKING))
        || (credential && has(&LOOSELY_MAKING))
        || ((token || (key && !has(&["public"])) || has(&SECRETS)) && has(&HOLDERS))
        || (last_is_a_person && (has(&MAKING) || has(&["init", "seed"])));
    // `verify_fresh_credential` only reads, and `check_or_make_credential` does not.
    let says_making = words
        .iter()
        .any(|word| MAKING.contains(&word.as_str()) && !AT_START.contains(&word.as_str()));
    if makes && (says_making || !words.iter().any(|word| reads(word))) {
        return Some("makes a credential");
    }
    None
}

/// A link value is a bearer reference to a grant and no credential (S-POLICY-11), so a name that says
/// link is about one, unless it says it is a credential, names who v1 made them for, or says it is
/// something else a caller could present: UniKon's 60-second pass is what a link value replaces.
fn is_about_a_link_value(words: &[String]) -> bool {
    any_of(words, &["link", "links"])
        && !any_of(words, &CREDENTIALS)
        && !any_of(words, &HOLDERS)
        && !any_of(words, &TOKENS)
        && !any_of(words, &["claims", "pass", "passes", "session", "sessions"])
}

/// Is one of these a word for issuing? An issuer's mark that it signs people in (S-AUTH-02) is not: it
/// says what a credential verified against that issuer may yield, and the kernel makes nothing by it.
fn says_issuing(words: &[String]) -> bool {
    let is_the_mark = |i: usize| {
        let next = words.get(i + 1).map(String::as_str);
        words[i] == "signs" && matches!(next, Some("in" | "people"))
    };
    (0..words.len()).any(|i| ISSUING.contains(&words[i].as_str()) && !is_the_mark(i)) || signs_with_hmac(words)
}

/// Do these words name an HMAC? A secret the kernel holds issues with no signing library, as a key does.
fn says_hmac(words: &[String]) -> bool {
    words.iter().any(|word| word.starts_with("hmac"))
}

/// Do they name one, and not say they read? Checking a webhook's signature makes an HMAC too.
fn signs_with_hmac(words: &[String]) -> bool {
    says_hmac(words) && !words.iter().any(|word| reads(word))
}

/// Do these words, in the one door out, say only that it signs what it sends? That uses a key from the
/// vault, for another service to check, and issues nothing of this cluster's.
fn signs_a_call(words: &[String]) -> bool {
    let names_what_is_issued = says_a_credential(words)
        || any_of(words, &TOKENS)
        || any_of(words, &ISSUER_WORDS)
        || any_of(words, &HOLDERS)
        || any_of(words, &AT_START);
    (any_of(words, &DOOR_SIGNING) || says_hmac(words)) && !names_what_is_issued
}

/// Does this word say a name only reads what it is given?
fn reads(word: &str) -> bool {
    READING.iter().any(|start| word.starts_with(start))
}

fn is_name(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

/// A name, with what follows it, that calls or defines signing: `Token::AtSign` does not, and neither
/// does `sign_bit`.
fn signs(token: &str, next: &str) -> bool {
    let said = words(token);
    token.starts_with(|c: char| c.is_lowercase() || c == '_')
        && matches!(next, "(" | "::" | "<")
        && any_of(&said, &["sign"])
        && !any_of(&said, &NUMBER_SIGN)
        && !said.iter().any(|word| reads(word))
}

/// A type named as what issues: `CredentialIssuer` or `DefaultIssuer`, and not `PlatformIssuer`.
fn is_an_issuer_type(token: &str) -> bool {
    let said = words(token);
    let Some((last, before)) = said.split_last() else {
        return false;
    };
    token.starts_with(char::is_uppercase)
        && ISSUER_WORDS.contains(&last.as_str())
        && (says_a_credential(before) || any_of(before, &TOKENS) || any_of(before, &OWN_ISSUER))
}

/// What a type is, is its last word: `Credential` and `AccessToken` are one, and `CredentialError` and
/// `TokenKind` are not. `VerifiedCredential` says it was read.
fn is_a_made_credential(type_name: &str) -> bool {
    let said = words(type_name);
    let last_says = said.last().is_some_and(|last| {
        let last = last.as_str();
        CREDENTIALS.contains(&last) || TOKENS.contains(&last) || KEY_WORDS.contains(&last) || last == "bearer"
    });
    last_says && says_a_credential(&said) && !said.iter().any(|word| reads(word))
}

/// Can a constant with this name, read to its last word, only hold a credential? `STORE_KEY` and
/// `PAGE_TOKEN` can hold anything, and `PASSWORD_FIELD` says where one goes.
fn can_only_be_a_credential(said: &[String]) -> bool {
    let Some(last) = said.last().map(String::as_str) else {
        return false;
    };
    CREDENTIALS.contains(&last)
        || matches!(last, "bearer" | "secret" | "secrets")
        || (TOKENS.contains(&last) && !any_of(said, &OTHER_TOKENS))
        || said.ends_with(&["api".to_string(), "key".to_string()])
        || said.ends_with(&["secret".to_string(), "key".to_string()])
}

/// A name with how it says its value is written out left off: `platform_key_hex` holds a `platform_key`.
fn held_and_written_as(said: &[String]) -> (&[String], &[String]) {
    let held = said.iter().rposition(|word| !ENCODINGS.contains(&word.as_str()));
    said.split_at(held.map_or(0, |last| last + 1))
}

fn is_literal(token: &str) -> bool {
    token.starts_with(STRING_NAME) || token.starts_with(STRING_BYTES)
}

/// Is this value a string, however it is turned into text or bytes, with no call that looks one up?
/// `vault.get("platform")` takes a literal and holds none.
fn is_only_a_literal(value: &[String]) -> bool {
    let names = || value.iter().filter(|token| is_name(token));
    names().any(|name| is_literal(name))
        && names().all(|name| is_literal(name) || LITERAL_WRAPPING.contains(&name.as_str()))
}

/// Do these words say a word for a key or a secret, with nothing to say it was only read?
fn names_a_key_or_secret(said: &[String]) -> bool {
    (any_of(said, &KEY_WORDS) || any_of(said, &["secret", "secrets"])) && !said.iter().any(|word| reads(word))
}

/// Does this name say a random value, past what a literal says?
fn says_randomness(name: &str) -> bool {
    let said = words(name);
    let is_random = |word: &String| {
        word.starts_with("rand")
            || word.ends_with("rng")
            || matches!(word.as_str(), "entropy" | "generate" | "getrandom" | "uuid")
    };
    // `gen_bytes` makes one, and `next_gen` counts.
    !is_literal(name) && (said.first().is_some_and(|first| first == "gen") || said.iter().any(is_random))
}

/// What a body binds a value to: `let key = ..`, `let key: [u8; 32] = ..`, `key = ..` or a field's
/// `key: ..`, as the name's words and the tokens of its value.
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
        // A `let`'s type can hold what would end a field: `HashMap<K, V>`. Past `=`, `=` is a comparison.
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

/// Does this body make a new key: a binding named for a key or secret whose value names randomness, or
/// such a name passed by `&mut` in a statement that does? `let key = ctx.random_bytes(32)` and
/// `rng.fill(&mut key)`, where `let key = b"root"` and `txn.get(&mut key)` read a store.
fn makes_a_key(body: &[String]) -> bool {
    let bound = bindings(body)
        .into_iter()
        .any(|(said, value)| names_a_key_or_secret(&said) && value.iter().any(|token| says_randomness(token)));
    bound
        || (0..body.len().saturating_sub(2)).any(|i| {
            let is_filled = body[i] == "&" && body[i + 1] == "mut" && is_name(&body[i + 2]);
            let mut place = body[i + 2..].iter().take_while(|token| is_name(token) || *token == ".");
            is_filled
                && place.any(|name| names_a_key_or_secret(&words(name)))
                && statement_around(body, i).iter().any(|token| says_randomness(token))
        })
}

/// The tokens of the statement around this one, whatever opens or closes a block.
fn statement_around(body: &[String], at: usize) -> &[String] {
    let ends = |token: &String| matches!(token.as_str(), ";" | "{" | "}");
    let start = body[..at].iter().rposition(ends).map_or(0, |before| before + 1);
    let end = body[at..].iter().position(ends).map_or(body.len(), |after| at + after);
    &body[start..end]
}

/// Does this `const` or `static`, at this token, hold a key's bytes under a name that says it is one?
/// A name that says what it holds is written out, other than as bytes, or that can only mean a
/// credential, holds one in any literal, however short: "changeme" reads as a word.
fn holds_key_bytes(tokens: &[String], at: usize) -> bool {
    let name_at = at
        + if tokens.get(at + 1).is_some_and(|t| t == "mut") {
            2
        } else {
            1
        };
    // `const fn` and `*const Key` are no constants.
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

/// Every call made on the way from what starts at boot, however many calls away, and those `main` makes
/// itself. One on a value counts when one kernel function alone has that name, a declaration with no
/// body being no second one: `self.platform.prepare(txn)` may be any type's where `prepare` is common.
fn calls_at_boot(functions: &[Function]) -> Vec<&Call> {
    let mut named: HashMap<&str, usize> = HashMap::new();
    for function in functions.iter().filter(|function| !function.tokens.is_empty()) {
        *named.entry(function.name.as_str()).or_default() += 1;
    }
    let can_be_followed = |call: &&Call| !call.on_value || named.get(call.name.as_str()) == Some(&1);
    let mut reached: Vec<bool> = functions.iter().map(Function::starts_at_boot).collect();
    loop {
        let calls: Vec<&Call> = functions
            .iter()
            .zip(&reached)
            .filter(|(_, reached)| **reached)
            .flat_map(|(function, _)| &function.calls)
            .filter(&can_be_followed)
            .collect();
        let mut more = false;
        for (function, reached) in functions.iter().zip(&mut reached) {
            if !*reached && calls.iter().any(|call| function.is_called_by(call)) {
                *reached = true;
                more = true;
            }
        }
        if !more {
            let of_main = functions
                .iter()
                .filter(|function| function.name == "main")
                .flat_map(|function| &function.calls)
                .filter(&can_be_followed);
            return calls.into_iter().chain(of_main).collect();
        }
    }
}

/// Every name in these tokens that says it issues, with what it breaks.
fn names_that_issue(
    tokens: &[String],
    place: &str,
    in_door: bool,
    boot_calls: &[&Call],
) -> BTreeMap<String, &'static str> {
    let may_sign = |said: &[String]| in_door && signs_a_call(said);
    let mut found = BTreeMap::new();
    for (i, token) in tokens.iter().enumerate().filter(|(_, token)| is_name(token)) {
        let next = tokens.get(i + 1).map_or("", String::as_str);
        let said = words(token);
        if signs(token, next) && !may_sign(&said) {
            found.insert(token.clone(), "signs, and the kernel can only verify");
        }
        if is_an_issuer_type(token) {
            found.insert(token.clone(), "is named as an issuer");
        }
        if matches!(token.as_str(), "const" | "static") && holds_key_bytes(tokens, i) {
            let name = tokens.get(i + 1).filter(|name| *name != "mut").or(tokens.get(i + 2));
            found.insert(
                name.cloned().unwrap_or_default(),
                "holds the bytes of a key or a credential",
            );
        }
        if let Some(why) = breaks(&said).filter(|_| !may_sign(&said)) {
            found.insert(token.clone(), why);
        }
        // `Credential::issue` and `credential.sign` say it across two names, and `Token::AtSign` does not.
        let is_call = |then: &&String| then.starts_with(|c: char| c.is_lowercase() || c == '_');
        if let ("::" | ".", Some(then)) = (next, tokens.get(i + 2).filter(is_call)) {
            let across = [said, words(then)].concat();
            if let Some(why) = breaks(&across).filter(|_| !may_sign(&across)) {
                found.insert(format!("{token}{next}{then}"), why);
            }
        }
    }
    for function in functions(tokens, place) {
        if may_sign(&function.said_around()) {
            continue;
        }
        let called_at_boot = boot_calls.iter().any(|call| function.is_called_by(call));
        if let Some(why) = function.breaks(called_at_boot, in_door) {
            found.entry(function.name).or_insert(why);
        }
    }
    found
}

/// A call a function's body makes, by name, whichever file or crate holds what it calls.
struct Call {
    name: String,
    /// The type a path calls it on: `String::new()` is not this crate's `fn new`, and
    /// `crate::access::prepare()` or `prepare()` is whichever `prepare` a `use` brought in.
    on_type: Option<String>,
    /// Which type it is on takes more than a name to tell: `id.process()`, `Vec::<u8>::new()`.
    on_value: bool,
}

/// A function, with what its name leaves to the rest of its signature and to where it is defined.
struct Function {
    name: String,
    /// The names in its return type, with `Self` as the last word of the `impl` around it.
    returns: Vec<String>,
    /// The words of the file's path in its crate, and of the modules, `impl` blocks and traits around it.
    within: Vec<String>,
    /// The names in its body.
    body: Vec<String>,
    /// Its body's tokens, which a declaration does not have.
    tokens: Vec<String>,
    /// What it calls.
    calls: Vec<Call>,
}

impl Function {
    /// Does its name or where it is defined say it runs at boot?
    fn is_named_for_boot(&self) -> bool {
        let name = words(&self.name);
        any_of(&name, &AT_BOOT)
            || any_of(&self.within, &AT_BOOT)
            || AT_BOOT_PAIRS.iter().any(|(first, then)| follows(&name, first, then))
    }

    /// Does what this calls, in any file of the kernel's crates and however many calls away, run at boot?
    /// `main` also reaches what serves requests, so only what it calls itself counts (`calls_at_boot`),
    /// and a `start` off the seam can be any type's. The seam's `start` runs before its holder serves
    /// anything.
    fn starts_at_boot(&self) -> bool {
        let by_itself = match self.name.as_str() {
            "main" => false,
            "start" => follows(&self.within, "actor", "machine"),
            name => BOOT_BY_ITSELF.contains(&name),
        };
        by_itself || self.is_named_for_boot()
    }

    fn is_called_by(&self, call: &Call) -> bool {
        let is_on_this = |on_type: &String| words(on_type).iter().all(|word| self.within.contains(word));
        call.name == self.name && call.on_type.as_ref().is_none_or(is_on_this)
    }

    /// Its name's words, then those of what it hands back and of where it is defined.
    fn said_around(&self) -> Vec<String> {
        let returned = self.returns.iter().flat_map(|returned| words(returned));
        let name_and_returned = words(&self.name).into_iter().chain(returned);
        name_and_returned.chain(self.within.iter().cloned()).collect()
    }

    fn breaks(&self, called_at_boot: bool, in_door: bool) -> Option<&'static str> {
        let name = words(&self.name);
        let kinds: Vec<String> = self
            .returns
            .iter()
            .filter_map(|returned| words(returned).pop())
            .collect();
        if let Some(why) = breaks(&[name.clone(), kinds.clone()].concat()) {
            return Some(why);
        }
        let only_reads = name.iter().any(|word| reads(word)) || CONVERSIONS.contains(&self.name.as_str());
        // Inside a lexer or a parser a bare token is what it reads: `impl Lexer { fn start() }`.
        let among_other_tokens = any_of(&self.within, &OTHER_TOKENS);
        let says_a_token =
            |said: &[String]| any_of(said, &TOKENS) && !any_of(said, &OTHER_TOKENS) && !among_other_tokens;
        // `fn bring_up() -> Credential`: a kernel that only verifies gets one by reading what it is given,
        // and a function that does so says so, as does the type of what it read: `VerifiedCredential`.
        if self.returns.iter().any(|returned| is_a_made_credential(returned)) && !only_reads {
            return Some("makes a credential");
        }
        // `construct_jwt() -> String` and `to_jwt() -> Vec<u8>`: a credential is text or bytes, so a name
        // that says one hands one back, whatever its verb. Past `of` or `from` it says what is read.
        let said_of_what_is_back = name
            .split(|word| word == "of" || word == "from")
            .next()
            .unwrap_or_default();
        let hands_back_text = self
            .returns
            .iter()
            .any(|returned| OWNED_TEXT.contains(&returned.as_str()));
        // `create_session() -> String` and `login() -> Result<String, _>`: `login_name` says something else.
        let starts_a_session = any_of(said_of_what_is_back, &SIGNED_IN)
            && (said_of_what_is_back.len() == 1
                || any_of(said_of_what_is_back, &MAKING)
                || any_of(said_of_what_is_back, &LOOSELY_MAKING));
        if (says_a_credential(said_of_what_is_back) || says_a_token(said_of_what_is_back) || starts_a_session)
            && !is_about_a_link_value(said_of_what_is_back)
            && hands_back_text
            && !only_reads
        {
            return Some("hands back a credential as text or bytes, and its name does not say it reads one");
        }
        // `fn login() -> Result<Token, String>` and `Token::new(sub)`: what a type is, is its last word, so
        // `TokenKind` is none, and only a type's name opens a body's name with a capital.
        let is_a_token =
            |said: &[String]| said.last().is_some_and(|last| TOKENS.contains(&last.as_str())) && says_a_token(said);
        let returns_a_token = |type_name: &String| is_a_token(&words(type_name));
        let makes_a_token = |body_name: &String| {
            let said = words(body_name);
            let Some((made, type_name)) = said.split_last() else {
                return false;
            };
            let is_made = LOOSELY_MAKING.contains(&made.as_str()) || made == "from";
            body_name.starts_with(char::is_uppercase) && is_made && is_a_token(type_name)
        };
        let is_named_as_other = any_of(&name, &OTHER_TOKENS);
        if !only_reads
            && !is_named_as_other
            && (self.returns.iter().any(returns_a_token) || self.body.iter().any(makes_a_token))
        {
            return Some("makes a credential");
        }
        // `fn session_value(..) { Hmac::new_from_slice(secret) }`: only a name that reads may make one.
        let names_hmac = |body_name: &String| !is_literal(body_name) && says_hmac(&words(body_name));
        if !in_door && !only_reads && (says_hmac(&name) || self.body.iter().any(names_hmac)) {
            return Some(
                "signs with an HMAC, and the kernel can only verify: a digest that is no credential, as a \
                 principal id is (S-AUTH-01), takes a keyed hash such as blake3::keyed_hash",
            );
        }
        // `fn default_secret() -> &'static str { "changeme" }` and `let secret = "changeme"`.
        let can_only_hold_one = |said: &[String]| {
            let (held, _) = held_and_written_as(said);
            let is_of_a_lexer = any_of(said, &TOKENS) && !says_a_token(said);
            can_only_be_a_credential(held) && !is_of_a_lexer && !said.iter().any(|word| reads(word))
        };
        let binds_a_literal = bindings(&self.tokens)
            .into_iter()
            .any(|(said, value)| can_only_hold_one(&said) && is_only_a_literal(value));
        if binds_a_literal || (can_only_hold_one(&name) && is_only_a_literal(&self.tokens)) {
            return Some("holds the bytes of a key or a credential");
        }
        // `impl Issuer { fn token_for() -> String }`, where `audience_of_token` reads one.
        let leads_with_one = name.first().is_some_and(|first| {
            let first = std::slice::from_ref(first);
            says_a_credential(first) || any_of(first, &TOKENS)
        });
        let hands_one_back = any_of(&kinds, &TOKENS) || leads_with_one;
        if hands_one_back && any_of(&self.within, &ISSUER_WORDS) && !only_reads {
            return Some("makes a credential");
        }
        // `mod credentials { fn make() }` and `impl TokenService { fn create() }`: what is made is said by
        // where it is. An issuer's name alone says only what the kernel verifies against, so there it takes
        // text or bytes: `impl Issuer { fn encode() -> String }`, and not `impl IssuerBuilder { fn build() ->
        // IssuerBinding }` or `impl IssuerBinding { fn encode() -> Vec<u8> }`.
        let only_says_making = name.iter().all(|word| MAKING.contains(&word.as_str()));
        let within_reads = self.within.iter().any(|word| reads(word));
        let within_an_issuer = any_of(&self.within, &ISSUER_WORDS) && !any_of(&self.within, &ISSUER_RECORDS);
        let where_says_what =
            says_a_credential(&self.within) || says_a_token(&self.within) || (hands_back_text && within_an_issuer);
        if only_says_making && where_says_what && !within_reads {
            return Some("makes a credential");
        }
        // `fn on_boot() { let credential = .. }` and `fn generate_key_at_boot()`: nothing at boot has a
        // reason to name one, or a new key.
        let at_boot = called_at_boot || self.is_named_for_boot() || BOOT_BY_ITSELF.contains(&self.name.as_str());
        let names_one = |body_name: &String| {
            let body_name = words(body_name);
            let is_a_token = says_a_token(&body_name);
            let holds_a_secret = any_of(&body_name, &KEY_WORDS) || any_of(&body_name, &["secret", "secrets"]);
            // `new_key` says it is new, where `StoreKey::new` is a store's.
            let says_new_first = body_name
                .iter()
                .position(|word| word == "new")
                .is_some_and(|new| names_a_key_or_secret(&body_name[new..]));
            let is_a_new_key = any_of(&body_name, &["keygen"])
                || (holds_a_secret && any_of(&body_name, &NEW_KEY_WORDS))
                || says_new_first;
            let is_one = says_a_credential(&body_name) || is_a_token || is_a_new_key;
            is_one && !body_name.iter().any(|word| reads(word))
        };
        // A name can say it only reads, and what it binds to randomness says otherwise.
        if at_boot
            && (makes_a_key(&self.tokens)
                || (!only_reads && (names_one(&self.name) || self.body.iter().any(names_one))))
        {
            return Some("makes a credential or key at boot");
        }
        if !any_of(&name, &ISSUING) {
            return None;
        }
        // `impl Credential { fn issue() }`, or `fn mint()` with nothing to say what it mints.
        let around = self.said_around();
        let is_only_the_verb = name.iter().all(|word| ISSUING.contains(&word.as_str()));
        // A link value (S-POLICY-11) and a value for one read both say what is minted.
        let is_of_a_link_or_a_read = any_of(&around, &["link", "links"]) || around.iter().any(|word| reads(word));
        // `fn issues(&self) -> Vec<Issue>` is a noun, and says what it returns.
        let is_a_noun = name
            .iter()
            .any(|word| kinds.iter().any(|kind| word.starts_with(kind.as_str())));
        // `fn mint_running() -> RunningScope` says by its type what it makes, and that a credential it is
        // not, or `breaks` would have said so. `fn mint_value() -> String` could hand back anything.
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

fn functions(tokens: &[String], place: &str) -> Vec<Function> {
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
                    let body_tokens = body_of(tokens, i + 2);
                    let (body, calls) = body_names(body_tokens);
                    found.push(Function {
                        name: name.clone(),
                        returns: returned_names(tokens, i + 2, this_type),
                        within: words(place).into_iter().chain(within).collect(),
                        body,
                        tokens: body_tokens.to_vec(),
                        calls,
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

/// Each name after `->`, from a function's parameters to its body, but for what it only borrows: a
/// function that hands back `&Credential` made nothing.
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
            _ if !past_arrow || !is_name(token) || is_borrowed(tokens, i) => {}
            "Self" => found.extend(this_type.cloned()),
            name => found.push(name.to_string()),
        }
    }
    found
}

/// Is the type at this token behind a `&`, past `mut` or a lifetime, whose quote `scan` drops?
fn is_borrowed(tokens: &[String], at: usize) -> bool {
    let is_ref = |back: usize| at.checked_sub(back).is_some_and(|i| tokens[i] == "&");
    is_ref(1) || is_ref(2) || (tokens[at - 1] == "mut" && is_ref(3))
}

/// A function's body, inside its braces, from its parameters on. A declaration has none.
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

/// Each name in a function's body, and each it calls: `prepare()`, `self.prepare()` and
/// `crate::access::prepare()`, and on a value, `id.process()`, or on what a `<` opened,
/// `Vec::<u8>::new()`, which may be any type's.
fn body_names(body: &[String]) -> (Vec<String>, Vec<Call>) {
    let mut found = Vec::new();
    let mut calls = Vec::new();
    let before = |i: usize, back: usize| i.checked_sub(back).map_or("", |at| body[at].as_str());
    for (i, name) in body.iter().enumerate().filter(|(_, token)| is_name(token)) {
        found.push(name.to_string());
        // `PlatformKey::generate` and `key = random_bytes(32)` say it across two names.
        let then = body.get(i + 2).filter(|then| is_name(then));
        if let (Some("::" | "." | "="), Some(then)) = (body.get(i + 1).map(String::as_str), then) {
            found.push(format!("{name}_{then}"));
        }
        if body.get(i + 1).is_some_and(|next| next == "(") {
            let on = before(i, 2);
            let call = |on_type, on_value| Call {
                name: name.to_string(),
                on_type,
                on_value,
            };
            match before(i, 1) {
                "." if on != "self" => calls.push(call(None, true)),
                "::" if on == ">" => calls.push(call(None, true)),
                "::" if on.starts_with(char::is_uppercase) && on != "Self" => {
                    calls.push(call(Some(on.to_string()), false));
                }
                _ => calls.push(call(None, false)),
            }
        }
    }
    (found, calls)
}
