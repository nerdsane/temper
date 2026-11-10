//! `checks/43-no-issuer` (S-AUTH-09): the kernel holds no code or key that issues credentials.
//!
//! An issuer is a plugin, a separate program outside the kernel's crates, so the kernel can only
//! verify. This reads the resolved crate graph and every file of every kernel crate, as tokens:
//!
//! - no kernel crate is an issuer, builds one, or links an issuer or a library made to issue
//!   credentials, whatever features are on;
//! - an issuer's crate is a program;
//! - no name in a kernel crate says it makes a credential, signs, or holds a key to sign with, and no
//!   type, module or file is named as what issues them (`SimpleIssuer`, `mod builtin_issuer`,
//!   `default_issuer.rs`), and a string that reads as one name counts as that name;
//! - no function hands back a credential unless the type says it was read, and none that says it mints
//!   hands back only text or bytes, as a credential is, unless it is a link value;
//! - no function whose name says a credential or a token, or that it signs someone in or what they are
//!   given for it (`authenticate`, `operator_login`, `user_session`, `create_cookie`), or that it makes
//!   what a caller presents (`create_guest_pass`, `encode_claims`), hands back owned text or bytes, whatever
//!   its verb, which is what its caller presents next. Past `of` or `from` a name says what it read:
//!   `subject_of_jwt` and `principal_from_credential` hand back what they read it for. None hands back a
//!   bare `Token`, outside a lexer or a parser, or a `Session` or a pass, unless it reads and the type says
//!   it was read, or makes a `Token`. A word that reads excuses none of this, since a verifier answers
//!   with a typed principal or a bool, and what it refuses with is no answer:
//!   `verify_token() -> Result<Principal, String>`. A conversion turns one value into another;
//! - no function named only for making, `new` and `fresh` included, is inside what says a credential or a
//!   token, or hands back text or bytes inside an issuer, unless that is a record of one: `impl TokenService
//!   { fn create() }` and `impl Issuer { fn encode() -> String }`, where `impl IssuerBinding { fn encode() ->
//!   Vec<u8> }` holds what the kernel verifies against. A word that can mean something else, such as `start`
//!   or `rotate`, counts when it hands back text, bytes or the type it sits in;
//! - no function signs with an HMAC unless its name says it reads and it answers with no text or bytes, or
//!   in the door says it signs what the door sends: checking a webhook needs one, and making a value with
//!   a secret the kernel holds is issuing with no signing library. A digest that is no credential, as a
//!   principal id is (S-AUTH-01), takes a keyed hash: an HMAC fails here whatever it is for, and
//!   `blake3::keyed_hash` does not;
//! - no function, on any path, draws a value at random under a name that can only mean what a caller
//!   presents, or an issuer's key: `let api_key = random_bytes(32)`, `Enrolled { api_token: hex(&nonce.0) }`.
//!   A nonce counts, since that is how randomness reaches the kernel from the shell (section 0), unless
//!   what it goes to seals, and a link value is the one such value the kernel may draw (S-POLICY-11);
//! - no function that runs at boot, or that one of those really calls in any kernel crate, however many calls away,
//!   names a credential or makes a new key, since a start never mints either (S-CLUSTER-02), and none of them makes a
//!   real call that draws at random, signs, derives from a secret or seals, whatever it and all that lead to it are
//!   called. Which function calls which is the compiler's to say (`real_calls.rs`), and what it can't resolve, a trait
//!   object, a function pointer or a type parameter no call on the way has said, counts as reaching everything it
//!   could. Boot is the runtime's `activate`, the seam's `start` and what is named for it, by its name or where it is
//!   defined. `main` also reaches what serves requests, so what it calls itself counts and the walk goes no further. A
//!   new key is also a name for a key or secret, bound, passed by `&mut` or given as a string, in a statement that
//!   names randomness, and what a key table is told to make, sealed or not: `fn init_platform_key`, `fn key_make` and
//!   `Keys::make`. An action's name, a variant nothing calls or a string on a match's arrow,
//!   makes no key (`PlatformAction::RotateKeys => "rotate_keys"`), and still counts if it names a credential;
//! - no function that records the platform issuer, or that one of those really calls, makes a new key or such a call,
//!   since that move creates none (S-CLUSTER-02). It is one journaled move in the cluster's platform log, so it can run
//!   through a kernel-run actor's handler, where the walk from boot does not go;
//! - no file in a kernel crate holds a private key, no constant named for a key or a credential holds
//!   the bytes of one, however its name says they are written out, and no constant, binding or function
//!   whose name can only mean a credential holds any literal at all;
//! - a kernel crate builds nothing from outside its directory, which this check would not read.
//!
//! Three things the kernel does are not issuing, so they pass. Minting a link value with its grant
//! (S-POLICY-11): a name that says `link` is about one, unless it also says credential, whose, or
//! something else a caller could present (a token, a pass, a session, a login or claims): a login link
//! signs a person in, and is no bearer reference to one grant.
//! Recording the platform issuer at a cluster's first start (S-CLUSTER-02): `issuer` alone only names
//! what the kernel verifies against. Signing what the one door out sends, for another service to check:
//! in the crate `checks/crates.txt` lets link an HTTP client, a word for signing counts only beside a
//! word for a credential, an issuer, who v1 made one for, what a caller presents or who presents it, so
//! `sign_request` passes there, and `sign_claims` and `sign_session` do not. A key's bytes count there as
//! anywhere, and so does a new key or a credential at boot.
//!
//! The kernel means v2's own crates, so walks stop at the pinned runtime (SPEC, section 0), and of it
//! only the names the kernel links are read. Off boot's path the rules read names, and a function that makes a
//! credential under a name saying nothing of it, with no signing call and no signing library, is out of their reach,
//! as is what the door signs under a name that says only that it signs. On boot's path a credential that takes no
//! outside call to make, built from a literal or by arithmetic of its own under names that say nothing, is out of
//! theirs too.
//!
//! The rules that read a type's name stay because each catches what a walk from boot can't: an issuer off boot's path
//! (`is_an_issuer_type`, `is_a_made_credential`, `returns_a_token`, `makes_a_token`, `where_says_what` in
//! `Function::breaks`), or on it a credential made with no outside call (`names_a_credential`), or a key told to be
//! made in a table of keys with no call to seal it (`says_a_key_is_made_in`), which the walk's call to `seal` can't see.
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
mod real_calls;
#[allow(dead_code)]
#[path = "../source.rs"]
mod source;

use json::Json;
use real_calls::Graph;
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
const LOOSELY_MAKING: [&str; 10] = [
    "derive", "fresh", "grant", "init", "new", "random", "refresh", "rotate", "seed", "start",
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
/// What the kernel keeps about an issuer it verifies against, whose own text or bytes are no credential.
const ISSUER_RECORDS: [&str; 5] = ["binding", "bindings", "config", "record", "records"];
/// Words for what a person is given to present next, which count beside making or by themselves.
const SIGNED_IN: [&str; 8] = [
    "cookie", "cookies", "login", "logins", "logon", "session", "sessions", "signin",
];
/// What a name's last word says, right after one of those, when it is about one and not one:
/// `login_name` and `cookie_header`.
const ABOUT_SIGNED_IN: [&str; 10] = [
    "count", "domain", "error", "header", "headers", "hint", "name", "names", "path", "url",
];
/// A name that says one of these says it signs someone in: `authenticate_user`, `log_in`, `magic_link`.
const SIGNING_IN: [&str; 3] = ["authenticate", "authenticates", "authenticating"];
const SIGNING_IN_PAIRS: [(&str, &str); 3] = [("auth", "link"), ("magic", "link"), ("sign", "in")];
/// What a caller can be given to present in place of a token: UniKon's 60-second pass is what a link
/// value replaces. A compiler has passes too, so these count beside making or for whom it is made, or as
/// the type handed back.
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
/// What a credential is signed from or wraps, which count only made into text or bytes: `encode_claims`.
/// Typed, or left unmade, they mean what a verifier reads, a move's claims or a node's certificate.
const SIGNED_INTO_ONE: [&str; 5] = ["cert", "certificate", "certificates", "certs", "claims"];
/// Two words that together say what a caller holds: `access_key`, `client_secret` and `guest_pass`.
const HELD_CREDENTIALS: [(&[&str], &[&str]); 3] = [
    (&["access", "api", "secret"], &["key", "keys"]),
    (&["client"], &["secret", "secrets"]),
    (
        &["access", "guest", "guests", "visitor", "visitors"],
        &["pass", "passes"],
    ),
];
/// What a type's, a module's or a file's name says with `Issuer` when it is the kernel's own issuer, the
/// words for a credential aside. `PlatformIssuer` and `TenantIssuer` name what the kernel verifies against.
const OWN_ISSUER: [&str; 12] = [
    "basic", "builtin", "bundled", "default", "dev", "embedded", "internal", "kernel", "local", "simple", "small",
    "static",
];
const KEY_WORDS: [&str; 4] = ["jwk", "jwks", "key", "keys"];
/// Beside a key, these say it is new. A start reads store keys, so `make_key` says nothing there, and
/// `unwrap_key` is no `wrap_key`.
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
/// A key table's own word for storing a new key, which says it past what it is called on: `key_table.make`.
const KEY_MADE: [&str; 2] = ["make", "mk"];
/// What the compiler's resolved path says when a call signs, whatever it was called in the source.
const REAL_SIGNING: [&str; 6] = ["keypair", "sign", "signer", "signers", "signing", "signs"];
/// What it says when a call derives a value from a secret.
const REAL_DERIVING: [&str; 5] = ["argon2", "bcrypt", "hkdf", "pbkdf2", "scrypt"];
/// What it says when a call seals a value under a key, as a new key is before it is kept.
const REAL_WRAPPING: [&str; 2] = ["encrypt", "seal"];
/// What a constant's name ends in when it says it holds a key, beside what can only be a credential.
const HELD_KEY_WORDS: [&str; 10] = [
    "jwk", "jwks", "key", "keys", "pass", "secret", "secrets", "seed", "token", "tokens",
];
/// A nonce is what the shell's randomness comes as (section 0), and what it goes to when it only makes one
/// sealing unlike another.
const NONCES: [&str; 2] = ["nonce", "nonces"];
const SEALING: [&str; 4] = ["seal", "seals", "wrap", "wraps"];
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
/// What the door signs with, of the words for what a credential can be made of: the rest are what it
/// has no reason to sign.
const DOOR_SIGNS_WITH: [&str; 3] = ["auth", "key", "keys"];
/// Who a value is signed for when it signs them in, where the door signs what it sends.
const WHO_SIGNS_IN: [&str; 10] = [
    "guest", "guests", "people", "person", "subject", "subjects", "user", "users", "visitor", "visitors",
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
/// Words that start like one of those and read nothing. Ready is the start path's own word (S-CLUSTER-06),
/// and a checkpoint is what a start stores.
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
    let mut kernel_dirs = BTreeMap::new();
    let mut door_dirs = BTreeSet::new();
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
                if classes.get(&linked.name).is_some_and(|listed| listed.is_the_door) {
                    door_dirs.insert(linked.dir.clone());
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
                in_door: door_dirs.contains(dir),
                tokens,
                functions,
            });
        }
    }
    if read == 0 {
        return Err("found no file of any kernel crate to read".to_string());
    }
    // Boot and what it calls need not share a file, or a crate, and which is which is the compiler's to say.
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
            broken.push(format!("{}: {name} {why}", file.shown));
        }
    }
    Ok((broken, read))
}

/// One file of a kernel crate, as the rules read it.
struct CodeFile {
    shown: String,
    place: String,
    package: String,
    in_door: bool,
    tokens: Vec<String>,
    functions: Vec<Function>,
}

/// Each kernel package's dependencies among the workspace, past those only its tests use.
fn kernel_dependencies(packages: &HashMap<String, Package>) -> HashMap<String, Vec<String>> {
    let named = |id: &String| packages.get(id).map(|linked| linked.name.clone());
    packages
        .values()
        .filter(|package| !package.from_outside)
        .map(|package| (package.name.clone(), package.links.iter().filter_map(named).collect()))
        .collect()
}

/// What a path can start with when it goes outside the kernel: the crates of everything linked from outside, the
/// pinned runtime's included.
fn outside_crates(packages: &HashMap<String, Package>) -> BTreeSet<String> {
    packages
        .values()
        .filter(|package| package.from_outside || package.is_pinned)
        .flat_map(|package| package.targets.iter().map(|target| target.replace('-', "_")))
        .collect()
}

/// Every name the source gives after one of these words: a type's or a trait's, so that any other word in a type
/// can be a type parameter.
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

/// Every name a kernel `impl`, `fn`, `trait` or type declares as a type parameter: `T` and `U` of `impl<'a, T: Into<A>,
/// U, const N: usize>`.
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

/// What each kernel trait's associated types are, across its impls, as the words of each `type Term = Value;`: a call
/// that prints `<S as ValueSide>::Term` says one of these.
fn associated_types(code_files: &[CodeFile]) -> HashMap<(String, String), Vec<String>> {
    let mut found: HashMap<(String, String), Vec<String>> = HashMap::new();
    for file in code_files {
        let tokens = &file.tokens;
        let mut depth = 0;
        // The trait of each `impl .. for ..` still open, at the depth inside it.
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

/// A PEM block of any kind, a private JSON Web Key, or a file of a kind made to hold one. An ordinary
/// Rust string escapes a key's quotes, where a raw string or a `.json` file does not.
fn holds_a_private_key(path: &Path, text: &str) -> bool {
    let kind = path.extension().unwrap_or_default().to_string_lossy();
    let unescaped = text.replace("\\\"", "\"");
    KEY_FILES.contains(&kind.as_ref())
        || (text.contains("-----BEGIN") && text.contains("PRIVATE KEY"))
        || (unescaped.contains("\"kty\"") && unescaped.contains("\"d\""))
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

/// Do these words say the function signs someone in, whatever else they say? A log is the kernel's own
/// word, so `log_in` and `log_in_user` count, and `log_in_order` does not.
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

/// Do these words, read as what a function hands back, say what a person presents once signed in?
/// `operator_login` and `session_for` do, and `login_name` is about one, unless it says it makes it.
fn says_signed_in(words: &[String]) -> bool {
    let is_about_one = matches!(words, [.., one, about]
        if SIGNED_IN.contains(&one.as_str()) && ABOUT_SIGNED_IN.contains(&about.as_str()));
    let says_making = any_of(words, &MAKING) || any_of(words, &LOOSELY_MAKING);
    any_of(words, &SIGNED_IN) && (!is_about_one || says_making)
}

/// Do these words say a function makes a pass, or what a credential is signed from, for its caller to
/// present: `create_ticket`, `pass_for` and `encode_claims`? `first_pass` and `judge_claims` do not.
fn makes_what_is_presented(words: &[String]) -> bool {
    let is_one = |word: &String| PASSES.contains(&word.as_str()) || SIGNED_INTO_ONE.contains(&word.as_str());
    let is_for_someone = words.windows(2).any(|pair| is_one(&pair[0]) && pair[1] == "for");
    is_for_someone || (words.iter().any(is_one) && (any_of(words, &MAKING) || any_of(words, &LOOSELY_MAKING)))
}

/// Do these words say a key to sign with: `signing_key`, `private_key`, `token_secret`?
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

/// What these words break, read as one name.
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
    // `create_session`, `GuestPass::new` and `Cookie::new`: what is signed in with counts as a credential
    // does beside making, where a move's claims and a node's certificate need not.
    let presented = credential || has(&SIGNED_IN) || has(&PASSES);
    let token = presented || (has(&TOKENS) && !has(&OTHER_TOKENS)) || has(&SIGNATURES);
    let what = token || has(&LIKE_CREDENTIALS) || has(&AT_START) || has(&HOLDERS) || has(&ISSUER_WORDS);
    if says_issuing(words) && what {
        return Some("issues a credential");
    }
    // `build_principal_from_credential` reads one, and `make_credential_from_claims` makes one.
    if let Some(from) = words.iter().position(|word| word == "from") {
        return breaks(&words[..from]);
    }
    let makes = ((token || (key && has(&ISSUER_WORDS))) && has(&MAKING))
        || (presented && has(&LOOSELY_MAKING))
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
/// something else a caller could present: UniKon's 60-second pass is what a link value replaces, and a
/// login link is what a person presents to sign in.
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
/// vault, for another service to check, and issues nothing of this cluster's. `sign_claims` and
/// `sign_session` name what a caller presents, which the door never signs.
fn signs_a_call(words: &[String]) -> bool {
    let is_made_of_one =
        |word: &String| LIKE_CREDENTIALS.contains(&word.as_str()) && !DOOR_SIGNS_WITH.contains(&word.as_str());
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
    (any_of(words, &DOOR_SIGNING) || says_hmac(words)) && !names_what_is_issued
}

/// Does this word say a name only reads what it is given?
fn reads(word: &str) -> bool {
    READING.iter().any(|start| word.starts_with(start)) && !NOT_READING.contains(&word)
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

/// Do these words, read as a module's name or a file's path, say what `is_an_issuer_type` does of a type:
/// `default_issuer`, `issuer/builtin` or `token_issuer`? `issuer_binding` holds what the kernel verifies
/// against, and `issuer` alone only names it.
fn says_its_own_issuer(said: &[String]) -> bool {
    any_of(said, &ISSUER_WORDS)
        && !any_of(said, &ISSUER_RECORDS)
        && (says_a_credential(said) || any_of(said, &TOKENS) || any_of(said, &OWN_ISSUER))
}

/// What a type is, is its last word: `Credential` and `AccessToken` are one, and `CredentialError` and
/// `TokenKind` are not. `VerifiedCredential` says it was read.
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

/// Can a constant with this name, read to its last word, only hold a credential or a key to sign with?
/// `STORE_KEY` and `PAGE_TOKEN` can hold anything, `PASSWORD_FIELD` says where one goes, and `SIGNING_KEY`
/// says what it holds even in the door, which signs with what the vault gives it.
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

/// Where `generate` draws at random: a name in one of these crates (Sesh, decision 143, item 8). Anywhere else it makes
/// something of what it was given, as a key pair made from a seed is, and says nothing of where its bytes come from.
const GENERATES_AT_RANDOM: [&[&str]; 4] = [&["rand"], &["getrandom"], &["uuid"], &["ring", "rand"]];

/// Is this name, as the compiler resolved it, in a crate whose `generate` draws at random?
fn in_a_random_crate(name: &str) -> bool {
    let path = name.trim_start_matches(|c: char| matches!(c, '<' | '&' | ':' | ' '));
    let parts: Vec<&str> = path.split("::").collect();
    GENERATES_AT_RANDOM.iter().any(|from| parts.starts_with(from))
}

/// Does this name say a random value, past what a literal says?
fn says_randomness(name: &str) -> bool {
    let said = words(name);
    let is_random = |word: &String| {
        word.starts_with("rand")
            || word.ends_with("rng")
            || NONCES.contains(&word.as_str())
            || matches!(word.as_str(), "entropy" | "getrandom" | "uuid")
            || (word == "generate" && in_a_random_crate(name))
    };
    // `gen_bytes` makes one, and `next_gen` counts.
    !is_literal(name) && (said.first().is_some_and(|first| first == "gen") || said.iter().any(is_random))
}

/// Do these tokens draw on randomness? A nonce handed to what seals only makes one sealing unlike another,
/// so `secret: seal(&key, &nonce, bound, plain)` holds what it was given.
fn draws_randomness(tokens: &[String]) -> bool {
    let seals = tokens.iter().any(|token| any_of(&words(token), &SEALING));
    tokens
        .iter()
        .any(|token| says_randomness(token) && !(seals && any_of(&words(token), &NONCES)))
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

/// Does this body draw a value at random under a name these words pass: a binding whose value names
/// randomness, or such a name passed by `&mut` or given as a string in a statement that does?
/// `let key = ctx.random_bytes(32)`, `rng.fill(&mut key)` and `put("key", rng.next())`, where
/// `let key = b"root"` and `txn.get(&mut key)` read a store.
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

/// What boot and the platform issuer's one write reach, by what the compiler says each function calls.
struct Walks {
    /// Each function of each file boot reaches, as its file's and its own place, with how it got there.
    at_boot: HashMap<(usize, usize), String>,
    /// The same, from what records the platform issuer.
    recording: HashMap<(usize, usize), String>,
    boot_nodes: HashMap<usize, Option<usize>>,
    recording_nodes: HashMap<usize, Option<usize>>,
}

impl Walks {
    /// Boot is the runtime's `activate`, the seam's `start` and what is named for it, by its name or where it is
    /// defined, and every `Drop` a value going away runs. `main` also reaches what serves requests, so only what
    /// it calls itself counts, and the walk goes no further. Finding no `activate` means the form of what the
    /// compiler wrote has changed, or there is no start to read: a walk from nothing would pass.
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

    /// Each call boot or the platform issuer's one write really makes into what signs, draws at random or wraps
    /// a key, whatever it and all that lead to it are called.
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

/// Do these words say a key table is told to make a key: `KeyTable::make` and `self.keys.make(..)`, or
/// `make` inside what says a key? `make_key` can build a store's key, and says it the other way round.
fn says_a_key_is_made_in(said: &[String]) -> bool {
    matches!(said, [before @ .., made]
        if KEY_MADE.contains(&made.as_str()) && (any_of(before, &KEY_WORDS) || any_of(before, &["secret", "secrets"])))
}

/// What a real call does that a node's boot never may, by what the compiler resolved it to and whatever anything on
/// the way to it is called, an alias included: a credential is drawn at random, signed or derived from a secret, and
/// a key is drawn or wrapped. The kernel's own functions count too, so a helper of ours that wraps one says so.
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

/// The functions in the source a function the compiler wrote is, or as near as the two say: the source's file
/// and `impl` for a method, and the modules around it for anything else. A closure is its maker. What a derive or
/// a macro from outside wrote is in no file, so a name finds nothing and only what it calls counts.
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

/// Every name in this file that says it issues, with what it breaks.
fn names_that_issue(file: &CodeFile, at_file: usize, walks: &Walks) -> BTreeMap<String, String> {
    let (tokens, place, in_door) = (&file.tokens, file.place.as_str(), file.in_door);
    let may_sign = |said: &[String]| in_door && signs_a_call(said);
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
        // `Credential::issue` and `credential.sign` say it across two names, and `Token::AtSign` does not.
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
        // The door may sign what it sends. A key's bytes, or a new key at boot, count there as anywhere.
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

/// What a function sits in, past the modules around it.
enum Holder {
    Free,
    /// The words of the `impl`'s header, from past `impl` on.
    Impl(Vec<String>),
    /// The words of the `trait`'s header, from past `trait` on.
    Trait(Vec<String>),
}

/// Does a function of this name, defined here, run at boot? `main` also reaches what serves requests, so only what
/// it calls itself counts (`Walks::of`), and a `start` off the seam can be any type's. The seam's `start` runs before
/// its holder serves anything.
fn starts_at_boot(name: &str, within: &[String]) -> bool {
    let by_itself = match name {
        "main" => false,
        "start" => follows(within, "actor", "machine"),
        name => BOOT_BY_ITSELF.contains(&name),
    };
    by_itself || is_named_for_boot(name, within)
}

/// Does its name or where it is defined say it runs at boot?
fn is_named_for_boot(name: &str, within: &[String]) -> bool {
    let name = words(name);
    any_of(&name, &AT_BOOT)
        || any_of(within, &AT_BOOT)
        || AT_BOOT_PAIRS
            .iter()
            .any(|(first, then)| follows(&name, first, then) || follows(within, first, then))
}

/// A function, with what its name leaves to the rest of its signature and to where it is defined.
struct Function {
    name: String,
    /// The names in its return type, with `Self` as the words of the `impl` around it.
    returns: Vec<String>,
    /// Those it answers with, past what it only refuses with: the error half of a `Result`.
    answers: Vec<String>,
    /// The words of the file's path in its crate, and of the modules, `impl` blocks and traits around it.
    within: Vec<String>,
    /// The names in its body.
    body: Vec<String>,
    /// Those of them that can make something: an action's name is no key. See `body_names`.
    body_past_labels: Vec<String>,
    /// Its body's tokens, which a declaration does not have.
    tokens: Vec<String>,
    /// The file it is in, as `CodeFile` shows it, and the `impl` or `trait` around it.
    file: String,
    holder: Holder,
}

impl Function {
    /// Does its name or where it is defined say it runs at boot?
    fn is_named_for_boot(&self) -> bool {
        is_named_for_boot(&self.name, &self.within)
    }

    /// Does it record the platform issuer, in its name or where it is defined, a first start's one write
    /// (S-CLUSTER-02)? `verify_against_platform_issuer` only reads what the kernel verifies against.
    fn records_the_platform_issuer(&self) -> bool {
        let said = [words(&self.name), self.within.clone()].concat();
        any_of(&said, &["platform"]) && any_of(&said, &ISSUER_WORDS) && !self.only_reads()
    }

    /// Does this run at boot, by its name or where it is defined?
    fn starts_at_boot(&self) -> bool {
        starts_at_boot(&self.name, &self.within)
    }

    /// Its name's words, then those of what it hands back and of where it is defined.
    fn said_around(&self) -> Vec<String> {
        let returned = self.returns.iter().flat_map(|returned| words(returned));
        let name_and_returned = words(&self.name).into_iter().chain(returned);
        name_and_returned.chain(self.within.iter().cloned()).collect()
    }

    /// Does its name say it only reads what it is given, or only turn one value into another?
    fn only_reads(&self) -> bool {
        CONVERSIONS.contains(&self.name.as_str()) || words(&self.name).iter().any(|word| reads(word))
    }

    /// Do these words say a token, where this function sits? Inside a lexer or a parser a bare token is
    /// what it reads: `impl Lexer { fn start() }`.
    fn says_a_token(&self, said: &[String]) -> bool {
        any_of(said, &TOKENS) && !any_of(said, &OTHER_TOKENS) && !any_of(&self.within, &OTHER_TOKENS)
    }

    /// Does it hold a key's or a credential's bytes in a literal, draw at random what a caller presents,
    /// or, at boot, name a credential or make a new key, or, recording the platform issuer, make a new key?
    /// The door's signing excuses none of them.
    fn holds_or_makes_a_key(&self, called_at_boot: bool, called_recording: bool) -> Option<&'static str> {
        let name = words(&self.name);
        // `fn default_secret() -> &'static str { "changeme" }` and `let secret = "changeme"`.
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
        // `fn register_agent() { let api_key = random_bytes(32) }` and `Enrolled { api_token: hex(&nonce.0) }`,
        // on any path: what the kernel draws under such a name, it issues. `let link_value = random_bytes(32)`
        // is the one it may (S-POLICY-11). An issuer's key can be what it verifies against, so that name alone
        // says nothing, and drawn at random it is no key the kernel was told of.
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
        // `new_key` says it is new, where `StoreKey::new` is a store's.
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
        // `fn on_boot() { let credential = .. }` and `fn generate_key_at_boot()`: nothing at boot has a
        // reason to name one, or a new key.
        let at_boot = called_at_boot || self.is_named_for_boot() || BOOT_BY_ITSELF.contains(&self.name.as_str());
        let names_a_credential = |body_name: &String| {
            let said = words(body_name);
            let is_one = says_a_credential(&said) || self.says_a_token(&said);
            is_one && !said.iter().any(|word| reads(word))
        };
        // A name can say it only reads, and what it binds to randomness says otherwise. `KeyTable::make`
        // is one wherever the walk gets to it, on a value of any name, whether or not it seals.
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
        // What the compiler can't name, a crate's function that prints as bare `fill`, the source still does.
        if at_boot && (makes_a_new_key || names_at_boot || draws_randomness(&self.tokens)) {
            return Some("makes a credential or key at boot");
        }
        // Recording the platform issuer names one, and makes no credential and no key (S-CLUSTER-02).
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
        // A verifier answers with a typed principal or a bool, so a word that reads excuses no text or
        // credential in that answer: `authenticate() -> Result<String, _>` and `validate_login() ->
        // Result<Token, _>`, where `verify_token() -> Result<Principal, String>` only refuses with text.
        let handed_back = if only_reads { &self.answers } else { &self.returns };
        let says_a_token = |said: &[String]| self.says_a_token(said);
        // `fn bring_up() -> Credential`: a kernel that only verifies gets one by reading what it is given,
        // and the type of what it read says so: `VerifiedCredential`.
        if handed_back.iter().any(|returned| is_a_made_credential(returned)) && !is_a_conversion {
            return Some("makes a credential");
        }
        // `construct_jwt() -> String` and `to_jwt() -> Vec<u8>`: a credential is text or bytes, so a name
        // that says one hands one back, whatever its verb. Past `of` or `from` it says what is read.
        let said_of_what_is_back = name
            .split(|word| word == "of" || word == "from")
            .next()
            .unwrap_or_default();
        let hands_back_text = handed_back
            .iter()
            .any(|returned| OWNED_TEXT.contains(&returned.as_str()));
        // `create_session() -> String`, `operator_login() -> Result<String, _>` and `encode_claims() ->
        // String`: `login_name` says something else.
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
        // `fn login() -> Result<Token, String>` and `Token::new(sub)`: what a type is, is its last word, so
        // `TokenKind` is none, and only a type's name opens a body's name with a capital. `fn
        // create_session() -> Session` hands back what its caller presents next as well, and `fn
        // verify_token() -> VerifiedToken` says twice that it read one.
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
        // `fn session_value(..) { Hmac::new_from_slice(secret) }`: only a name that reads may make one, and
        // it answers with no text or bytes. The door's own signing says so, and never gets here (`signs_a_call`).
        let names_hmac = |body_name: &String| !is_literal(body_name) && says_hmac(&words(body_name));
        if !(only_reads && !hands_back_text) && (says_hmac(&name) || self.body.iter().any(names_hmac)) {
            return Some(
                "signs with an HMAC, and the kernel can only verify: a digest that is no credential, as a \
                 principal id is (S-AUTH-01), takes a keyed hash such as blake3::keyed_hash, and the one door \
                 says it signs what it sends",
            );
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
        // IssuerBinding }` or `impl IssuerBinding { fn encode() -> Vec<u8> }`. `new` and `fresh` make as
        // `create` does. The other loose words make only what they hand back as text, bytes or the type they
        // sit in, since `impl TokenSpan { fn start() -> Position }` says where a token starts.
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
        // `impl Credential { fn issue() }`, or `fn mint()` with nothing to say what it mints.
        let around = self.said_around();
        let is_only_the_verb = name.iter().all(|word| ISSUING.contains(&word.as_str()));
        // A link value (S-POLICY-11) and a value for one read both say what is minted.
        let is_of_a_link_or_a_read = is_about_a_link_value(&around) || around.iter().any(|word| reads(word));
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

fn functions(tokens: &[String], place: &str, file: &str) -> Vec<Function> {
    let mut found = Vec::new();
    let mut depth = 0;
    // What opened at each depth: its words, and the keyword that opened it.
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

/// Each name after `->`, from a function's parameters to its body, but for what it only borrows: a
/// function that hands back `&Credential` made nothing. Then those of them it answers with: past the
/// `,` that opens a `Result`'s error half, up to the `>` that closes it, is what it refuses with.
fn returned_names(tokens: &[String], start: usize, this_type: Option<&String>) -> (Vec<String>, Vec<String>) {
    let mut found = Vec::new();
    let mut answers = Vec::new();
    let mut brackets = 0;
    let mut past_arrow = false;
    // Each `<` still open past the arrow: whether it is a `Result`'s, and how deep in brackets it opened.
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

/// Each name in a function's body, and each pair that says something across two names: `PlatformKey::generate` and
/// `key = random_bytes(32)`. Then those of them that can make something, past what only labels a choice: a variant
/// that is neither called nor built, `PlatformAction::RotateKeys`, and a string on either side of a match's arrow,
/// `Self::RotateKeys => "rotate_keys"`. Those name what a key's rotation is called and make no key, where
/// `self.rotate_keys()`, `let new_key = ..` and `put("new_key", ..)` can. What a label says of a credential still
/// counts (`names_a_credential`), since nothing at boot has a reason to name one.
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
        // The pair `PlatformAction::RotateKeys` is the same label as its second half.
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
