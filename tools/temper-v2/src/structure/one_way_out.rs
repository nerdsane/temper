//! `checks/43-one-way-out` (S-DOOR-01): inside the kernel only the egress crate holds an HTTP client,
//! and every outbound connection the kernel makes goes through it.
//!
//! The script first runs the crate-graph check, which reads who links an HTTP client from the resolved
//! graph, walks stopping at the pinned runtime, whose own bucket client and node transport the entry
//! leaves out. A client written by hand links nothing, so this reads the rest from every file of every
//! kernel crate, as tokens and string literals, comments left out:
//!
//! - `checks/crates.txt` lets one crate hold an HTTP client, the egress crate, and its client and the
//!   network boundary it stands on are in the workspace;
//! - no kernel file but the boundary names a socket, and no kernel file but the boundary and the client
//!   names a `net` path or the real network, the pinned runtime's `net` included, so nothing else can
//!   open a connection, and no kernel file hands a connection to a program that opens one for it;
//! - the egress crate hands the boundary to no one, and hands the client on under no other path, so no
//!   other crate can get the one from there and the rule for modules can follow the other;
//! - the client has one parse, one connect check and one place that dials. A request needs a target,
//!   and a target's fields are private to its own file, so the compiler holds the rest of the kernel to
//!   that file, where only the parse builds one and nothing can change one. `connect` resolves, checks
//!   every address the name gave and stops at a refusal, dials what it checked, and compares what it
//!   reached with that and stops if they differ; it is what sending calls;
//! - the module host names none of the client, so modules can reach only the door's own function;
//! - no name or string in a kernel crate, its manifest included, says adapter or names a service, a
//!   host or a URL with a host in it, since an endpoint comes from a bundle or from the operator.
//!
//! A name can't say which `execute` a call reaches, and a node has to build a `Bucket` to start the
//! runtime, so two rules are the compiler's. Clippy resolves each call, whatever it is imported or
//! wrapped as, under the settings in `checks/one-way-out/`: a kernel crate that may link the runtime
//! never calls the runtime's bucket client, since the bytes it keeps in a bucket are door traffic, and
//! the module host never calls the client. This reads the bucket client's source too, so a new way to
//! call it can't go unnamed.
//!
//! What this can't see: a service missing from the list below, code for a service under a name that
//! says nothing of it, and a URL built from pieces. `connect`'s rules hold its shape and not its
//! behaviour, so whether it refuses the right addresses and whether its comparison is right wait for a
//! scenario of the door's, which needs a simulated network no scenario has yet. The rule on `net` paths
//! is about going out and still refuses a listener, the way in. HTTPS is not this check's: the real
//! network refuses every TLS connection until it has TLS, and never makes one plain. Rules about a crate
//! not built yet start to bite when it joins the workspace.
//!
//! The script builds this file alone, as a program (see `reading.rs`).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
mod reading;

use reading::json::Json;
use reading::source::{scan, std_uses};
use reading::{Crate, Result, finish, scans, string_literals, workspace};

const DOOR: &str = "temper-egress";
const IO: &str = "temper-io";
const MODULE_HOST: &str = "temper-wasm";
const DOOR_ROOT: &str = "crates/temper-egress/src/lib.rs";
const IO_ROOT: &str = "crates/temper-io/src/lib.rs";
/// The kernel's one HTTP client.
const CLIENT: &str = "crates/temper-egress/src/client.rs";
/// Where a target is made. Its fields are private to this file.
const TARGET: &str = "crates/temper-egress/src/client/target.rs";
/// The kernel's one opening onto the network.
const BOUNDARY: &str = "crates/temper-io/src/net.rs";
/// What opens a connection, whichever library it comes from.
const SOCKETS: [&str; 9] = [
    "TcpSocket",
    "TcpStream",
    "ToSocketAddrs",
    "UdpSocket",
    "UnixDatagram",
    "UnixStream",
    "mio",
    "socket2",
    "to_socket_addrs",
];
/// What the boundary keeps to itself and the client: the real network.
const REAL_NETWORK: &str = "OsNetwork";
/// What is the client under any path, which the module host may not name.
const CLIENT_ITSELF: [&str; 2] = ["Client", "on_this_host"];
/// The boundary's own names, which the egress crate may not hand on.
const BOUNDARY_NAMES: [&str; 7] = [
    "NetError",
    "Network",
    "OsNetwork",
    "Pending",
    "Protection",
    "Stream",
    "temper_io",
];
/// The pinned runtime's bucket client.
const BUCKET_CLIENT: &str = "vendor/temperd/crates/s3/src/lib.rs";
/// Its public functions: one builds it, which a node's start needs, and one calls it, which the settings
/// below refuse. Another would be a way to call it that they don't name.
const BUCKET_FUNCTIONS: [&str; 2] = ["new", "execute"];
/// Clippy's settings for what may link the pinned runtime, and for the module host.
const BUCKET_SETTINGS: &str = "checks/one-way-out/bucket";
const MODULE_SETTINGS: &str = "checks/one-way-out/modules";
/// The one lint those settings turn on. It names a call as the compiler resolved it.
const REFUSED_CALL: &str = "clippy::disallowed_methods";
/// Programs that open a connection for whoever runs them.
const NETWORK_PROGRAMS: [&str; 9] = ["curl", "ftp", "nc", "ncat", "scp", "socat", "ssh", "telnet", "wget"];
/// What a target may not have: `mut`, so nothing in its file can change one; a module, which could read
/// its private fields; and a default, which would be a target no parse made.
const NOT_IN_A_TARGET: [&str; 3] = ["mut", "mod", "Default"];
/// `connect`, in its parts. Each is what it says it is only as a whole, so each is held word for word.
const CONNECT_STEPS: [(&str, &str); 6] = [
    (
        "let addresses = self . network . resolve (",
        "what it checks must be what the name gave",
    ),
    (
        "for address in & addresses { check_address ( address . ip ( ) ) ? ; }",
        "every address the name gave must pass, and a refusal must end the call, before any is dialled",
    ),
    ("for address in addresses {", "it must dial only what it checked"),
    (". open ( address ,", "it must dial the address it checked"),
    ("let reached = stream . peer ( )", "it must ask what the connection reached"),
    (
        "if ! is_same_place ( reached , address ) { let checked = address ; return Err (",
        "it must compare what it reached with what it checked, and stop if they differ",
    ),
];
/// A request's fields. A path of its own would reach the wire past the parse.
const REQUEST_FIELDS: [&str; 4] = ["method", "target", "headers", "body"];
/// A word that says what the kernel has none of.
const ADAPTERS: [&str; 2] = ["adapter", "adapters"];
/// Services the kernel has no code for. Words differ and services are many, so this can only catch the
/// ones it lists. A name in two words, such as `GitHub`, is read both ways.
const SERVICES: [&str; 30] = [
    "anthropic",
    "atlassian",
    "auth0",
    "aws",
    "azure",
    "bitbucket",
    "confluence",
    "datadog",
    "discord",
    "gcp",
    "github",
    "gitlab",
    "gmail",
    "google",
    "hubspot",
    "jev",
    "jira",
    "mailgun",
    "okta",
    "openai",
    "pagerduty",
    "paypal",
    "salesforce",
    "sendgrid",
    "shopify",
    "slack",
    "stripe",
    "telegram",
    "twilio",
    "zendesk",
];
/// How a host a string names ends.
const TOP_LEVEL_DOMAINS: [&str; 9] = ["ai", "app", "cloud", "co", "com", "dev", "io", "net", "org"];

fn main() -> ExitCode {
    finish("one-way-out", check())
}

fn check() -> Result<Vec<String>> {
    let workspace = workspace()?;
    let root = &workspace.root;
    let kernel: Vec<&Crate> = workspace.crates.iter().filter(|member| member.is_kernel()).collect();
    if kernel.is_empty() {
        return Err("no kernel crate is in the workspace, so there is nothing to read".to_string());
    }
    let listed = fs::read_to_string(root.join("checks/crates.txt")).map_err(|e| format!("checks/crates.txt: {e}"))?;
    let mut broken = one_holder(&listed);
    for name in [DOOR, IO] {
        if !kernel.iter().any(|member| member.name == name) {
            broken.push(format!(
                "{name} is not in the workspace, so the one way out is not there"
            ));
        }
    }
    for member in &kernel {
        broken.extend(every_file_of(root, member));
    }
    broken.extend(the_client(root));
    broken.extend(the_bucket_client(root));
    let names_of = |wanted: &dyn Fn(&Crate) -> bool| -> Vec<String> {
        let chosen = kernel.iter().filter(|member| wanted(member));
        chosen.map(|member| member.name.clone()).collect()
    };
    let lints = [
        (names_of(&|member| member.may("runtime")), BUCKET_SETTINGS),
        (names_of(&|member| member.name == MODULE_HOST), MODULE_SETTINGS),
    ];
    for (crates, settings) in lints {
        match refused_calls(root, &crates, settings) {
            Ok(found) => broken.extend(found),
            // What is already broken may be why it did not build, and that is what to say.
            Err(error) if broken.is_empty() => return Err(error),
            Err(_) => {}
        }
    }
    Ok(broken)
}

/// One crate may hold an HTTP client, and it is the egress crate.
fn one_holder(listed: &str) -> Vec<String> {
    let lines = listed.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    let holders: Vec<String> = lines
        .filter(|words| words.first() == Some(&"crate") && words.iter().skip(3).any(|may| *may == "http"))
        .filter_map(|words| words.get(1).map(|name| name.to_string()))
        .collect();
    if holders == [DOOR] {
        return Vec::new();
    }
    vec![format!(
        "checks/crates.txt lets {holders:?} hold an HTTP client; only {DOOR} may"
    )]
}

/// The rules that read each kernel file, and each kernel manifest.
fn every_file_of(root: &Path, member: &Crate) -> Vec<String> {
    let mut broken = Vec::new();
    let manifest = member.dir.join("Cargo.toml");
    let manifest_text = fs::read_to_string(&manifest).unwrap_or_default();
    let manifest_shown = manifest.strip_prefix(root).unwrap_or(&manifest).display().to_string();
    for line in no_service(&scan(&manifest_text).tokens, &manifest_text) {
        broken.push(format!("{manifest_shown}: {line}"));
    }
    for (file, scanned) in scans(root, &member.dir) {
        let tokens = &scanned.tokens;
        let bytes = fs::read(root.join(&file)).unwrap_or_default();
        let source = String::from_utf8_lossy(&bytes);
        let mut found = no_service(tokens, &source);
        found.extend(no_network_program(&source));
        found.extend(no_way_to_a_socket(&file, tokens));
        found.extend(no_way_to_the_boundary(member, tokens));
        if member.name == DOOR {
            found.extend(hands_on_nothing(tokens));
            found.extend(one_target_type(&file, tokens));
        }
        if member.name == MODULE_HOST {
            found.extend(no_client_for_modules(tokens));
        }
        broken.extend(found.into_iter().map(|line| format!("{file}: {line}")));
    }
    broken
}

// ---- sockets and the boundary ----

fn no_way_to_a_socket(file: &str, tokens: &[String]) -> Vec<String> {
    let mut found = BTreeSet::new();
    if file != BOUNDARY {
        for token in tokens.iter().filter(|token| SOCKETS.contains(&token.as_str())) {
            found.insert(format!("{token} opens a connection; only {BOUNDARY} may"));
        }
        if file != CLIENT {
            if tokens.iter().any(|token| token == REAL_NETWORK) {
                found.insert(format!("{REAL_NETWORK} is the real network; only {CLIENT} may use it"));
            }
            found.extend(net_paths(tokens));
        }
    }
    found.into_iter().collect()
}

/// Every `net` a path goes through, or a `use` brings in.
fn net_paths(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let in_a_use = use_statements(tokens);
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token != "net" {
            continue;
        }
        let before = i.checked_sub(1).map_or("", word);
        if before != "::" && word(i + 1) != "::" && !in_a_use[i] {
            continue;
        }
        let root = if before == "::" {
            i.checked_sub(2).map_or("", word)
        } else {
            ""
        };
        // `core`'s `net` is only address types. The pinned runtime's is its transport, and what a node
        // needs to configure that, it has from the crate's root.
        if root != "core" {
            let how = if root.is_empty() {
                "a `use` of net".to_string()
            } else {
                format!("the path {root}::net")
            };
            found.push(format!(
                "{how} reaches the network; only {CLIENT} may, through {BOUNDARY}"
            ));
        }
    }
    found
}

/// Which tokens sit in a `use` statement.
fn use_statements(tokens: &[String]) -> Vec<bool> {
    let mut marked = vec![false; tokens.len()];
    let mut inside = false;
    for (i, token) in tokens.iter().enumerate() {
        inside = (inside && token != ";") || token == "use";
        marked[i] = inside;
    }
    marked
}

/// The paths under one crate's name, with `use` groups spread out. An empty one is that crate under
/// another name, or handed to a macro, and `*` is all of it, `net` included.
fn paths_under(tokens: &[String], crate_name: &str) -> Vec<String> {
    let as_std = |token: &String| {
        if token == crate_name {
            "std".to_string()
        } else if token == "std" {
            String::new()
        } else {
            token.clone()
        }
    };
    let renamed: Vec<String> = tokens.iter().map(as_std).collect();
    std_uses(&renamed)
}

/// What brings in all of the I/O crate or a name for it, which the `net` rule could then not follow.
fn no_way_to_the_boundary(member: &Crate, tokens: &[String]) -> Vec<String> {
    let mut found = BTreeSet::new();
    if member.name == IO {
        for path in std_uses(tokens) {
            if path.is_empty() || path == "*" || path == "os::*" || path == "os::unix::*" {
                found.insert(format!(
                    "std::{path} can bring in sockets; only {BOUNDARY} may name them"
                ));
            }
        }
        return found.into_iter().collect();
    }
    for path in paths_under(tokens, "temper_io") {
        if path.is_empty() || path == "*" {
            found.insert(format!(
                "temper_io::{path} can hide its net module; name what it uses, and only {CLIENT} may use that"
            ));
        }
    }
    found.into_iter().collect()
}

/// A `pub use` or `pub type` of the boundary would let any crate reach it through the egress crate, and
/// one of the client would put it at a path the rule for modules does not read.
fn hands_on_nothing(tokens: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if !matches!(token.as_str(), "use" | "type") || i == 0 || tokens[i - 1] != "pub" {
            continue;
        }
        let statement = tokens[i..].iter().take_while(|name| *name != ";");
        for name in statement {
            if BOUNDARY_NAMES.contains(&name.as_str()) {
                found.push(format!("pub {token} hands {name} on to every other crate"));
            }
            if name == "client" {
                found.push(format!(
                    "pub {token} hands the client on under another path; callers name temper_egress::client"
                ));
            }
        }
    }
    found
}

/// Modules reach the outside by an effect descriptor or the door's one call function, never the client.
fn no_client_for_modules(tokens: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for path in paths_under(tokens, "temper_egress") {
        if path.is_empty() || path == "*" || path == "client" || path.starts_with("client::") {
            found.push(format!(
                "temper_egress::{path} gives modules the client; they use the door's one call function"
            ));
        }
    }
    for name in CLIENT_ITSELF {
        if tokens.iter().any(|token| token == name) {
            found.push(format!(
                "{name} is the client, whatever path it came by; modules use the door's one call function"
            ));
        }
    }
    found
}

/// Every `Target` a request can hold is the one its file makes.
fn one_target_type(file: &str, tokens: &[String]) -> Vec<String> {
    let declares = |two: &[String]| matches!(two[0].as_str(), "struct" | "enum" | "type" | "union") && two[1] == "Target";
    if file != TARGET && tokens.windows(2).any(declares) {
        return vec![format!("a second Target, which no rule here reads; only {TARGET} declares one")];
    }
    Vec::new()
}

// ---- no adapters, no service ----

/// A name's words, in lower case, from `snake_case`, `kebab-case` and `CamelCase`.
fn words_of(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut previous_was_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            previous_was_lower = false;
            words.push(String::new());
            continue;
        }
        if c.is_uppercase() && previous_was_lower {
            words.push(String::new());
        }
        previous_was_lower = c.is_lowercase() || c.is_ascii_digit();
        match words.last_mut() {
            Some(word) => word.extend(c.to_lowercase()),
            None => words.push(c.to_lowercase().collect()),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// What a name says that the kernel has none of. Two words in a row are read as one as well.
fn says_a_service(name: &str) -> Option<String> {
    let words = words_of(name);
    let pairs = words.windows(2).map(|pair| pair.concat());
    let mut said = words.iter().cloned().chain(pairs);
    said.find(|word| ADAPTERS.contains(&word.as_str()) || SERVICES.contains(&word.as_str()))
}

fn no_service(tokens: &[String], source: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    for token in tokens {
        if let Some(said) = says_a_service(token) {
            found.insert(format!(
                "{token} says {said}; the kernel has no native adapters and no code for one service"
            ));
        }
    }
    for literal in string_literals(source) {
        if let Some(said) = says_a_service(&literal.text) {
            found.insert(format!(
                "a string says {said}; the kernel has no native adapters and no code for one service"
            ));
        }
        for host in hosts_in(&literal.text) {
            found.insert(format!(
                "a string names the host {host}; an endpoint comes from a bundle or from the operator"
            ));
        }
    }
    found.into_iter().collect()
}

/// The hosts a string names: what follows `://`, or a dotted word that ends like a host. A scheme with
/// nothing after it, or a placeholder there, names none.
fn hosts_in(text: &str) -> Vec<String> {
    let is_host_char = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    let mut hosts = Vec::new();
    if let Some((_, after)) = text.split_once("://") {
        let host: String = after.chars().take_while(|c| is_host_char(*c)).collect();
        if !host.is_empty() {
            hosts.push(host);
        }
    }
    for piece in text.split(|c: char| !is_host_char(c)) {
        let lower = piece.trim_matches(['.', '-']).to_ascii_lowercase();
        let Some((name, top)) = lower.rsplit_once('.') else {
            continue;
        };
        if !name.is_empty() && TOP_LEVEL_DOMAINS.contains(&top) && !hosts.contains(&lower) {
            hosts.push(lower);
        }
    }
    hosts
}

fn no_network_program(source: &str) -> Vec<String> {
    let literals = string_literals(source);
    let named = literals
        .iter()
        .filter(|literal| NETWORK_PROGRAMS.contains(&literal.text.trim()));
    named
        .map(|literal| {
            format!(
                "{:?} is a program that opens a connection, around the client",
                literal.text
            )
        })
        .collect()
}

// ---- the one client ----

/// The tokens of a file that must exist.
fn tokens_of(root: &Path, file: &str, broken: &mut Vec<String>) -> Vec<String> {
    match fs::read(root.join(file)) {
        Ok(bytes) => scan(&String::from_utf8_lossy(&bytes)).tokens,
        Err(error) => {
            broken.push(format!("{file} is missing, so the one way out is not there: {error}"));
            Vec::new()
        }
    }
}

fn the_client(root: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    let client = tokens_of(root, CLIENT, &mut broken);
    let target = tokens_of(root, TARGET, &mut broken);
    let boundary = tokens_of(root, BOUNDARY, &mut broken);
    let door_root = tokens_of(root, DOOR_ROOT, &mut broken);
    let io_root = tokens_of(root, IO_ROOT, &mut broken);
    if !declares_module(&door_root, "client") {
        broken.push(format!("{DOOR_ROOT} does not build {CLIENT}"));
    }
    if !declares_module(&io_root, "net") {
        broken.push(format!("{IO_ROOT} does not build {BOUNDARY}"));
    }
    if !declares_module(&client, "target") {
        broken.push(format!("{CLIENT} does not build {TARGET}"));
    }
    if !boundary.iter().any(|token| token == "TcpStream") {
        broken.push(format!(
            "{BOUNDARY} opens no socket, so what opens one is somewhere else"
        ));
    }
    if !paths_under(&client, "temper_io")
        .iter()
        .any(|path| path.starts_with("net::"))
    {
        broken.push(format!("{CLIENT} does not stand on {BOUNDARY}"));
    }
    broken.extend(
        one_door_in_the_client(&client)
            .into_iter()
            .map(|line| format!("{CLIENT}: {line}")),
    );
    broken.extend(
        one_way_to_a_target(&target)
            .into_iter()
            .map(|line| format!("{TARGET}: {line}")),
    );
    broken
}

fn declares_module(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(3)
        .any(|three| three[0] == "mod" && three[1] == name && three[2] == ";")
}

/// Each function of this name: where its `fn` is, its header up to its body, and its body.
fn function<'a>(tokens: &'a [String], name: &str) -> Vec<(usize, &'a [String], &'a [String])> {
    let mut found = Vec::new();
    for i in 0..tokens.len() {
        if tokens[i] != "fn" || tokens.get(i + 1).is_none_or(|next| next != name) {
            continue;
        }
        let Some(open) = (i..tokens.len()).find(|&j| tokens[j] == "{") else {
            continue;
        };
        if let Some(close) = closing_brace(tokens, open) {
            found.push((i, &tokens[i..open], &tokens[open..=close]));
        }
    }
    found
}

fn closing_brace(tokens: &[String], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        match token.as_str() {
            "{" => depth += 1,
            "}" => {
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

/// The body of a `struct` or the like, by its name.
fn body_of<'a>(tokens: &'a [String], keyword: &str, name: &str) -> Option<&'a [String]> {
    let at = tokens.windows(2).position(|two| two[0] == keyword && two[1] == name)?;
    let open = (at..tokens.len()).find(|&j| tokens[j] == "{")?;
    Some(&tokens[open..=closing_brace(tokens, open)?])
}

/// Do these tokens hold these words, spaced apart, in a row?
fn holds(tokens: &[String], words: &str) -> bool {
    let words: Vec<&str> = words.split_whitespace().collect();
    tokens
        .windows(words.len())
        .any(|run| run.iter().zip(&words).all(|(token, word)| token == word))
}

/// Where the first call of `name` is in these tokens.
fn first_call(tokens: &[String], name: &str) -> Option<usize> {
    tokens.windows(2).position(|two| two[0] == name && two[1] == "(")
}

/// How many method calls of `name` these tokens hold, by either spelling.
fn calls(tokens: &[String], name: &str) -> usize {
    let is_call = |three: &&[String]| matches!(three[0].as_str(), "." | "::") && three[1] == name && three[2] == "(";
    tokens.windows(3).filter(is_call).count()
}

fn one_door_in_the_client(tokens: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    for dial in ["open", "resolve"] {
        let count = calls(tokens, dial);
        if count != 1 {
            broken.push(format!("{count} calls of {dial}; the client dials from one place"));
        }
    }

    match body_of(tokens, "struct", "Client") {
        Some(body) if !body.iter().any(|token| token == "pub") => {}
        Some(_) => broken.push("a public field of Client lets a caller at the network".to_string()),
        None => broken.push("no struct Client".to_string()),
    }

    broken.extend(what_a_request_holds(tokens));

    let checks = function(tokens, "check_address");
    match checks.as_slice() {
        [(_, _, body)] if body.iter().any(|token| token == "Err") => {}
        [_] => broken.push("check_address refuses nothing, so it is no check".to_string()),
        _ => broken.push(format!("{} check_address functions; the client has one", checks.len())),
    }

    let comparisons = function(tokens, "is_same_place");
    match comparisons.as_slice() {
        [(_, _, body)] if holds(body, "= =") && holds(body, "ip") && holds(body, "port") => {}
        [_] => broken.push("is_same_place compares no address and port, so it is no check".to_string()),
        _ => broken.push(format!(
            "{} is_same_place functions; the client has one",
            comparisons.len()
        )),
    }

    let connects = function(tokens, "connect");
    match connects.as_slice() {
        [(at, header, body)] => broken.extend(connect_rules(tokens, *at, header, body)),
        _ => broken.push(format!("{} connect functions; the client has one", connects.len())),
    }

    let sends = function(tokens, "send");
    match sends.as_slice() {
        [(_, _, body)] if calls(body, "connect") == 1 => {}
        [_] => broken.push("send does not go through connect".to_string()),
        _ => broken.push(format!("{} send functions; the client has one", sends.len())),
    }
    broken
}

/// `connect` is private, takes a parsed target, and resolves, checks, dials and looks at what it
/// reached, in that order.
fn connect_rules(tokens: &[String], at: usize, header: &[String], body: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    let from = at.saturating_sub(2);
    if tokens[from..at].iter().any(|token| token == "pub") {
        broken.push("connect is public, which hands a raw connection to any caller".to_string());
    }
    if !header.iter().any(|token| token == "Target") {
        broken.push("connect takes no Target, so it can skip the one parse".to_string());
    }
    let order = ["resolve", "check_address", "open", "peer", "is_same_place"];
    let places: Vec<Option<usize>> = order.iter().map(|name| first_call(body, name)).collect();
    for (name, place) in order.iter().zip(&places) {
        if place.is_none() {
            broken.push(format!("connect does not call {name}"));
        }
    }
    let known: Vec<usize> = places.into_iter().flatten().collect();
    if known.windows(2).any(|two| two[0] >= two[1]) {
        broken.push(format!("connect must call {order:?} in that order"));
    }
    for (words, why) in CONNECT_STEPS {
        if !holds(body, words) {
            broken.push(format!("connect does not say `{words}`: {why}"));
        }
    }
    let bound = body.windows(2).filter(|two| two[0] == "let" && two[1] == "addresses");
    if bound.count() != 1 {
        broken.push("connect names addresses twice, so what it dials may not be what it checked".to_string());
    }
    broken
}

/// A request goes where a parsed target says, and carries no other place. Which `Target` that is, the
/// compiler says, since the client's file declares none: see `one_target_type`.
fn what_a_request_holds(tokens: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    let Some(body) = body_of(tokens, "struct", "Request") else {
        return vec!["no struct Request".to_string()];
    };
    let fields: Vec<&str> = body
        .windows(3)
        .filter(|three| three[0] == "pub" && three[2] == ":")
        .map(|three| three[1].as_str())
        .collect();
    let colons = body.iter().filter(|token| *token == ":").count();
    if fields != REQUEST_FIELDS || colons != REQUEST_FIELDS.len() {
        broken.push(format!(
            "Request holds {fields:?} and {colons} fields in all; it holds {REQUEST_FIELDS:?}, so nothing but a target says where it goes"
        ));
    }
    if !holds(body, "pub target : & 'a Target") {
        broken.push("Request.target is not a Target, so a request can skip the one parse".to_string());
    }
    let heads = function(tokens, "head_of");
    match heads.as_slice() {
        [(_, _, body)] if holds(body, "request . target . path_and_query ( )") => {}
        [_] => broken.push("head_of does not write the path the target holds".to_string()),
        _ => broken.push(format!("{} head_of functions; the client has one", heads.len())),
    }
    broken
}

/// A target is built inside the one parse, and nothing changes one once it is built. The compiler keeps
/// everything outside its file from its fields, and these keep the file itself.
fn one_way_to_a_target(tokens: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    match body_of(tokens, "struct", "Target") {
        Some(body) if !body.iter().any(|token| token == "pub") => {}
        Some(_) => broken.push("a public field of Target lets a caller past the one parse".to_string()),
        None => broken.push("no struct Target".to_string()),
    }
    for word in NOT_IN_A_TARGET {
        if tokens.iter().any(|token| token == word) {
            broken.push(format!(
                "{word} is here, and nothing but the one parse may make or change a target"
            ));
        }
    }
    let parses = function(tokens, "parse");
    let [(at, header, body)] = parses.as_slice() else {
        broken.push(format!("{} parse functions; the client has one", parses.len()));
        return broken;
    };
    if !body.iter().any(|token| token == "Err") {
        broken.push("parse refuses nothing, so it is no check".to_string());
    }
    let parse_ends = at + header.len() + body.len();
    for i in (0..*at).chain(parse_ends..tokens.len()) {
        let is_its_name = matches!(tokens[i].as_str(), "Target" | "Self");
        let opens = tokens.get(i + 1).is_some_and(|next| matches!(next.as_str(), "{" | "("));
        let names_the_type = i > 0 && matches!(tokens[i - 1].as_str(), "struct" | "impl" | "for");
        if is_its_name && opens && !names_the_type {
            broken.push(format!(
                "{} is built outside parse, where nothing has checked what it holds",
                tokens[i]
            ));
        }
    }
    broken
}

// ---- what the compiler resolves ----

/// The bucket client's source: its public functions are the ones the settings know, and its own client
/// stays inside it.
fn the_bucket_client(root: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    let tokens = tokens_of(root, BUCKET_CLIENT, &mut broken);
    let mut public = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let after_async = i >= 2 && tokens[i - 2] == "pub" && tokens[i - 1] == "async";
        let is_public = after_async || (i >= 1 && tokens[i - 1] == "pub");
        if token == "fn" && is_public {
            public.extend(tokens.get(i + 1).map(String::as_str));
        }
    }
    if !tokens.is_empty() && public != BUCKET_FUNCTIONS {
        broken.push(format!(
            "{BUCKET_CLIENT} offers {public:?}; {BUCKET_SETTINGS} knows {BUCKET_FUNCTIONS:?}, and must refuse any new way to call it"
        ));
    }
    if body_of(&tokens, "struct", "Bucket").is_some_and(|body| body.iter().any(|token| token == "pub")) {
        broken.push(format!("{BUCKET_CLIENT}: a public field hands out the client under the bucket"));
    }
    broken
}

/// Every call clippy refuses in these crates under these settings. The settings' paths are the only ones
/// it reads, and a crate that does not link what they name has nothing to find. A forced level stays
/// whatever a crate says. Exit 1 is a finding, and a crate that does not build is not one.
fn refused_calls(root: &Path, crates: &[String], settings: &str) -> Result<Vec<String>> {
    if crates.is_empty() {
        return Ok(Vec::new());
    }
    let settings = root.join(settings);
    if !settings.join("clippy.toml").is_file() {
        return Err(format!("{} is missing, so no call was read", settings.display()));
    }
    let mut lint = Command::new("cargo");
    // Only these crates: the door's own calls of the client are the door's business.
    let only_these = "--no-deps";
    lint.args(["clippy", "--quiet", "--locked", "--all-targets", "--message-format=json", only_these]);
    for name in crates {
        lint.args(["-p", name]);
    }
    let out = lint
        .args(["--", "-Aclippy::all", &format!("--force-warn={REFUSED_CALL}")])
        .env("CLIPPY_CONF_DIR", &settings)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo clippy: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "clippy did not read {crates:?}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut found = BTreeSet::new();
    for line in stdout.lines().filter_map(|line| Json::parse(line).ok()) {
        let message = line.get("message");
        if message.get("code").get("code").str() != Some(REFUSED_CALL) {
            continue;
        }
        let rendered = message.get("rendered").str().unwrap_or_default();
        let place = rendered.lines().find_map(|l| l.trim_start().strip_prefix("--> "));
        let call = message.get("message").str().unwrap_or_default();
        let why = message.get("children").arr().first().map(|child| child.get("message"));
        let why = why.and_then(Json::str).unwrap_or_default();
        found.insert(format!("{}: {call}: {why}", place.unwrap_or_default()));
    }
    Ok(found.into_iter().collect())
}
