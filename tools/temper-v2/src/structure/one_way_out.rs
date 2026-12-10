use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
mod reading;

use reading::json::Json;
use reading::source::{scan, std_uses};
use reading::{Crate, Result, finish, scans, string_literals, workspace};

const EGRESS: &str = "temper-egress";
const IO: &str = "temper-io";
const MODULE_HOST: &str = "temper-wasm";
const EGRESS_ROOT: &str = "crates/temper-egress/src/lib.rs";
const IO_ROOT: &str = "crates/temper-io/src/lib.rs";
const CLIENT: &str = "crates/temper-egress/src/client.rs";
const BOUNDARY: &str = "crates/temper-io/src/net.rs";
const WAY_IN: &str = "crates/temper-io/src/listen.rs";
const ACCEPTED: &str = "TcpStream";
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
const REAL_NETWORK: &str = "OsNetwork";
const REAL_OPEN: &str = "{ Box :: pin ( ready ( open_socket ( address , within ) ) ) }";
const UNCHECKED: &str = "dangerous";
const TLS_STREAM: &str = "Guarded";
const TLS_SEND: &str = "{ Box :: pin ( self . sealed ( bytes , within ) ) }";
const DIALS: [&str; 2] = ["connect", "connect_timeout"];
const DIAL_CALL: &str = "TcpStream::connect";
const CLIENT_ITSELF: [&str; 2] = ["Client", "on_this_host"];
const NETWORK_FOR_GUESTS: [&str; 3] = ["WasiCtxBuilder", "inherit_network", "wasmtime_wasi"];
const NETWORK_FOR_GUESTS_PACKAGE: &str = "wasmtime-wasi";
/// What the client offers. `signing_with` gives back the same client, which signs each request with the operator's
/// store keys before `send` writes it (the vault's store, S-DOOR-03): it adds headers and hands out no connection.
const CLIENT_FUNCTIONS: [&str; 4] = ["on_this_host", "over", "send", "signing_with"];
const BOUNDARY_NAMES: [&str; 7] = [
    "CertificateRefused",
    "NetError",
    "Network",
    "OsNetwork",
    "Pending",
    "Stream",
    "temper_io",
];
const BUCKET_CLIENT: &str = "vendor/temperd/crates/s3/src/lib.rs";
const BUCKET_FUNCTIONS: [&str; 2] = ["new", "execute"];
const KERNEL_SETTINGS: &str = "checks/one-way-out/kernel";
const MODULE_SETTINGS: &str = "checks/one-way-out/modules";
const REFUSED_CALL: &str = "clippy::disallowed_methods";
const NETWORK_PROGRAMS: [&str; 9] = ["curl", "ftp", "nc", "ncat", "scp", "socat", "ssh", "telnet", "wget"];
const HELD: &str = "checks/one-way-out/held.rs";
const HELD_MODULE: &str = "target";
const HELD_FUNCTIONS: [&str; 5] = ["connect", "check_address", "is_same_place", "guarded", "guard_of"];
const REQUEST_FIELDS: [&str; 4] = ["method", "target", "headers", "body"];
const ADAPTERS: [&str; 2] = ["adapter", "adapters"];
const SERVICES: [&str; 43] = [
    "anthropic",
    "atlassian",
    "auth0",
    "aws",
    "azure",
    "bitbucket",
    "composio",
    "confluence",
    "datadog",
    "discord",
    "executorapi",
    "executorapp",
    "executorapps",
    "executorclient",
    "executorconnection",
    "executorconnections",
    "executorplugin",
    "executorservice",
    "executortool",
    "executortools",
    "executorworkflow",
    "executorworkflows",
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
const SERVICE_MODULES: [&str; 1] = ["executor"];
const TOP_LEVEL_DOMAINS: [&str; 9] = ["ai", "app", "cloud", "co", "com", "dev", "io", "net", "org"];
const ODATA_FILE: &str = "crates/temper-api/src/described.rs";
const ODATA_NAMES: [&str; 2] = [
    "xmlns:edmx=\"http://docs.oasis-open.org/odata/ns/edmx\"",
    "xmlns=\"http://docs.oasis-open.org/odata/ns/edm\"",
];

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
    let clients = http_clients(&listed);
    let mut broken = one_holder(&listed);
    if clients.is_empty() {
        broken.push("checks/crates.txt has no http-client group, so nothing says what a second client is".to_string());
    }
    for name in [EGRESS, IO] {
        if !kernel.iter().any(|member| member.name == name) {
            broken.push(format!(
                "{name} is not in the workspace, so the one way out is not there"
            ));
        }
    }
    for member in &kernel {
        broken.extend(every_file_of(root, member, &clients));
    }
    broken.extend(the_client(root));
    broken.extend(the_bucket_client(root));
    match resolved_graph(root) {
        Ok(graph) => {
            broken.extend(no_client_in_egress_dependencies(&graph, &clients));
            broken.extend(what_the_module_host_links(root, &kernel, &graph));
        }
        Err(error) if broken.is_empty() => return Err(error),
        Err(_) => {}
    }
    let names_of = |wanted: &dyn Fn(&Crate) -> bool| -> Vec<String> {
        let chosen = kernel.iter().filter(|member| wanted(member));
        chosen.map(|member| member.name.clone()).collect()
    };
    let lints: [(Vec<String>, &str, fn(Vec<String>) -> Vec<String>); 2] = [
        (names_of(&|_| true), KERNEL_SETTINGS, but_the_boundarys_dial),
        (
            names_of(&|member| member.name == MODULE_HOST),
            MODULE_SETTINGS,
            |found| found,
        ),
    ];
    for (crates, settings, kept) in lints {
        match refused_calls(root, &crates, settings) {
            Ok(found) => broken.extend(kept(found)),
            Err(error) if broken.is_empty() => return Err(error),
            Err(_) => {}
        }
    }
    Ok(broken)
}

fn one_holder(listed: &str) -> Vec<String> {
    let lines = listed.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    let holders: Vec<String> = lines
        .filter(|words| words.first() == Some(&"crate") && words.iter().skip(3).any(|may| *may == "http"))
        .filter_map(|words| words.get(1).map(|name| name.to_string()))
        .collect();
    if holders == [EGRESS] {
        return Vec::new();
    }
    vec![format!(
        "checks/crates.txt lets {holders:?} hold an HTTP client; only {EGRESS} may"
    )]
}

fn http_clients(listed: &str) -> Vec<String> {
    let lines = listed.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    lines
        .filter(|words| words.starts_with(&["group", "http-client"]))
        .flat_map(|words| words.iter().skip(2).map(|name| name.to_string()).collect::<Vec<_>>())
        .collect()
}

fn every_file_of(root: &Path, member: &Crate, clients: &[String]) -> Vec<String> {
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
        let mut found = no_service(tokens, &without_odata_names(&file, &source));
        found.extend(no_network_program(&source));
        found.extend(names_no_other_client(tokens, clients));
        found.extend(no_way_to_a_socket(&file, tokens));
        found.extend(no_way_to_the_boundary(member, tokens));
        found.extend(no_unchecked_tls(tokens));
        if member.name == EGRESS {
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

fn no_unchecked_tls(tokens: &[String]) -> Vec<String> {
    let says = tokens
        .iter()
        .any(|token| token.to_ascii_lowercase().contains(UNCHECKED));
    if says {
        vec![format!(
            "it says `{UNCHECKED}`, rustls's way to replace its check of a certificate"
        )]
    } else {
        Vec::new()
    }
}

fn names_no_other_client(tokens: &[String], clients: &[String]) -> Vec<String> {
    let named = clients
        .iter()
        .filter(|client| tokens.contains(&client.replace('-', "_")));
    named
        .map(|client| format!("{client} is an HTTP client; {CLIENT} over {BOUNDARY} is the kernel's only one"))
        .collect()
}

fn resolved_graph(root: &Path) -> Result<Json> {
    let out = Command::new("cargo")
        .args(["metadata", "--locked", "--format-version", "1"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

fn linked_by(graph: &Json, name: &str) -> BTreeSet<String> {
    let names: HashMap<&str, &str> = graph
        .get("packages")
        .arr()
        .iter()
        .filter_map(|package| Some((package.get("id").str()?, package.get("name").str()?)))
        .collect();
    let links = |dep: &&Json| {
        dep.get("dep_kinds")
            .arr()
            .iter()
            .any(|k| k.get("kind").str() != Some("dev"))
    };
    let edges: HashMap<&str, Vec<&str>> = graph
        .get("resolve")
        .get("nodes")
        .arr()
        .iter()
        .filter_map(|node| {
            let deps = node.get("deps").arr().iter().filter(links);
            Some((
                node.get("id").str()?,
                deps.filter_map(|dep| dep.get("pkg").str()).collect(),
            ))
        })
        .collect();
    let members = graph.get("workspace_members").arr().iter().filter_map(Json::str);
    let mut pending: Vec<&str> = members.filter(|id| names.get(id) == Some(&name)).collect();
    let mut seen = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if seen.insert(id) {
            pending.extend(edges.get(id).into_iter().flatten());
        }
    }
    seen.iter()
        .filter_map(|id| names.get(id))
        .map(|name| name.to_string())
        .collect()
}

fn no_client_in_egress_dependencies(graph: &Json, clients: &[String]) -> Vec<String> {
    let linked = linked_by(graph, EGRESS);
    let found = clients.iter().filter(|client| linked.contains(*client));
    found
        .map(|client| {
            format!("{EGRESS} links the HTTP client {client}; {CLIENT} over {BOUNDARY} is the kernel's only one")
        })
        .collect()
}

fn no_way_to_a_socket(file: &str, tokens: &[String]) -> Vec<String> {
    let mut found = BTreeSet::new();
    if file != BOUNDARY {
        let is_way_in = file == WAY_IN;
        let sockets = tokens.iter().filter(|token| SOCKETS.contains(&token.as_str()));
        for token in sockets.filter(|token| !is_way_in || *token != ACCEPTED) {
            found.insert(format!("{token} opens a connection; only {BOUNDARY} may"));
        }
        if file != CLIENT {
            if tokens.iter().any(|token| token == REAL_NETWORK) {
                found.insert(format!("{REAL_NETWORK} is the OS network; only {CLIENT} may use it"));
            }
            found.extend(net_paths(tokens, is_way_in));
        }
    }
    found.into_iter().collect()
}

fn net_paths(tokens: &[String], is_way_in: bool) -> Vec<String> {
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
        if root != "core" && !(is_way_in && root == "std") {
            let how = if root.is_empty() {
                "a `use` of net".to_string()
            } else {
                format!("the path {root}::net")
            };
            found.push(format!(
                "{how} reaches the network; only {CLIENT} may, through {BOUNDARY}, and what takes a connection goes in {WAY_IN}"
            ));
        }
    }
    found
}

fn use_statements(tokens: &[String]) -> Vec<bool> {
    let mut marked = vec![false; tokens.len()];
    let mut inside = false;
    for (i, token) in tokens.iter().enumerate() {
        inside = (inside && token != ";") || token == "use";
        marked[i] = inside;
    }
    marked
}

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

fn paths_to_the_client(tokens: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for path in paths_under(tokens, "temper_egress") {
        if path.is_empty() || path == "*" || path == "client" || path.starts_with("client::") {
            found.push(format!(
                "temper_egress::{path} gives modules the client; they use the egress adapter's one call function"
            ));
        }
    }
    found
}

fn no_client_for_modules(tokens: &[String]) -> Vec<String> {
    let mut found = paths_to_the_client(tokens);
    for name in NETWORK_FOR_GUESTS {
        if tokens.iter().any(|token| token == name) {
            found.push(format!(
                "{name} gives a guest the network; modules use the egress adapter's one call function"
            ));
        }
    }
    for name in CLIENT_ITSELF {
        if tokens.iter().any(|token| token == name) {
            found.push(format!(
                "{name} is the client, whatever path it came by; modules use the egress adapter's one call function"
            ));
        }
    }
    found
}

fn what_the_module_host_links(root: &Path, kernel: &[&Crate], graph: &Json) -> Vec<String> {
    let mut found = Vec::new();
    let linked = linked_by(graph, MODULE_HOST);
    if linked.contains(NETWORK_FOR_GUESTS_PACKAGE) {
        found.push(format!(
            "{MODULE_HOST} links {NETWORK_FOR_GUESTS_PACKAGE}, which gives a guest the network; modules use the egress adapter's one call function"
        ));
    }
    let egress_dependencies = linked_by(graph, EGRESS);
    for member in kernel {
        let is_a_wrapper = linked.contains(&member.name) && member.name != MODULE_HOST;
        if !is_a_wrapper || egress_dependencies.contains(&member.name) {
            continue;
        }
        for (file, scanned) in scans(root, &member.dir) {
            for line in paths_to_the_client(&scanned.tokens) {
                found.push(format!("{file}: {MODULE_HOST} links this: {line}"));
            }
        }
    }
    found
}

fn one_target_type(file: &str, tokens: &[String]) -> Vec<String> {
    let declares =
        |two: &&[String]| matches!(two[0].as_str(), "struct" | "enum" | "type" | "union") && two[1] == "Target";
    let declared = tokens.windows(2).filter(declares).count();
    if declared > usize::from(file == CLIENT) {
        return vec![format!(
            "a second Target, which no rule here reads; only the target module of {CLIENT} declares one"
        )];
    }
    Vec::new()
}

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

fn says_a_service(name: &str) -> Option<String> {
    let words = words_of(name);
    let pairs = words.windows(2).map(|pair| pair.concat());
    let mut said = words.iter().cloned().chain(pairs);
    said.find(|word| ADAPTERS.contains(&word.as_str()) || SERVICES.contains(&word.as_str()))
}

fn without_odata_names(file: &str, source: &str) -> String {
    if file != ODATA_FILE {
        return source.to_string();
    }
    ODATA_NAMES
        .iter()
        .fold(source.to_string(), |text, name| text.replace(name, ""))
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
    for pair in tokens.windows(2).filter(|pair| pair[0] == "mod") {
        if SERVICE_MODULES.contains(&pair[1].as_str()) {
            found.insert(format!(
                "a module named {} is that service's code; the kernel has none, and what runs code needs another name",
                pair[1]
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
    let names_a_program = |word: &str| NETWORK_PROGRAMS.contains(&word.rsplit('/').next().unwrap_or_default());
    let named = literals
        .iter()
        .filter(|literal| literal.text.split_whitespace().any(names_a_program));
    named
        .map(|literal| {
            format!(
                "{:?} names a program that opens a connection, around the client",
                literal.text
            )
        })
        .collect()
}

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
    let boundary = tokens_of(root, BOUNDARY, &mut broken);
    let egress_root = tokens_of(root, EGRESS_ROOT, &mut broken);
    let io_root = tokens_of(root, IO_ROOT, &mut broken);
    if !declares_module(&egress_root, "client") {
        broken.push(format!("{EGRESS_ROOT} does not build {CLIENT}"));
    }
    if !declares_module(&io_root, "net") {
        broken.push(format!("{IO_ROOT} does not build {BOUNDARY}"));
    }
    if !boundary.iter().any(|token| token == "TcpStream") {
        broken.push(format!(
            "{BOUNDARY} opens no socket, so what opens one is somewhere else"
        ));
    }
    broken.extend(
        the_real_network(&boundary)
            .into_iter()
            .map(|line| format!("{BOUNDARY}: {line}")),
    );
    if !paths_under(&client, "temper_io")
        .iter()
        .any(|path| path.starts_with("net::"))
    {
        broken.push(format!("{CLIENT} does not stand on {BOUNDARY}"));
    }
    broken.extend(
        one_send_in_the_client(&client)
            .into_iter()
            .map(|line| format!("{CLIENT}: {line}")),
    );
    broken.extend(one_way_to_send_refuses());
    let held = tokens_of(root, HELD, &mut broken);
    broken.extend(
        held_word_for_word(&client, &held)
            .into_iter()
            .map(|line| format!("{CLIENT}: {line}")),
    );
    broken
}

fn declares_module(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(3)
        .any(|three| three[0] == "mod" && three[1] == name && three[2] == ";")
}

fn the_real_network(tokens: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    let real = body_of(tokens, "for", REAL_NETWORK).unwrap_or_default();
    match function(real, "open").as_slice() {
        [(_, _, body)] if says(body, REAL_OPEN) => {}
        _ => broken.push(format!(
            "{REAL_NETWORK}'s open does not say `{REAL_OPEN}`, so it may dial what the client did not check"
        )),
    }
    if tokens.iter().filter(|token| *token == "open_socket").count() != 2 {
        broken.push("open_socket is reached from somewhere but open, which can tell it another address".to_string());
    }
    let sockets = function(tokens, "open_socket");
    let [(_, _, body)] = sockets.as_slice() else {
        broken.push(format!("{} open_socket functions; the boundary has one", sockets.len()));
        return broken;
    };
    let dials = |tokens: &[String]| {
        let named = tokens.iter().filter(|token| DIALS.contains(&token.as_str()));
        named.count()
    };
    if dials(tokens) != 1 || dials(body) != 1 {
        broken.push("the boundary dials from one place, in open_socket".to_string());
    }
    broken
}

fn one_way_to_send(tokens: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    let client = body_of(tokens, "impl", "Client").unwrap_or_default();
    let sends = function(client, "send");
    match sends.as_slice() {
        [(_, _, body)] if calls(body, "connect") == 1 => {}
        [_] => broken.push("send does not go through connect".to_string()),
        _ => broken.push(format!("{} send functions on Client; the client has one", sends.len())),
    }
    let stream = body_of(tokens, "for", TLS_STREAM).unwrap_or_default();
    let sealed = matches!(function(stream, "send").as_slice(), [(_, _, body)] if says(body, TLS_SEND));
    let all = function(tokens, "send").len();
    if all != 2 || !sealed {
        broken.push(format!(
            "{all} send functions in all: the client's, and {TLS_STREAM}'s, which says `{TLS_SEND}`, and no other"
        ));
    }
    broken
}

fn one_way_to_send_refuses() -> Vec<String> {
    let client = "impl Client { pub async fn send(&self) { self.connect().await; } }";
    let stream = |body: &str| {
        format!(
            "impl Stream for {TLS_STREAM} {{ fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Pending<'a, ()> {body} }}"
        )
    };
    let held = stream(TLS_SEND);
    let cases = [
        ("the client's own shape", format!("{client} {held}"), true),
        ("a third send", format!("{client} {held} fn send() {{}}"), false),
        (
            "a TLS stream's send that skips sealing",
            format!("{client} {}", stream("{ self.stream.send(bytes, within) }")),
            false,
        ),
        ("no TLS stream's send", client.to_string(), false),
    ];
    let mut broken = Vec::new();
    for (what, text, passes) in cases {
        let refused = !one_way_to_send(&scan(&text).tokens).is_empty();
        if refused == passes {
            broken.push(format!(
                "one_way_to_send says {} of {what}",
                if refused { "no" } else { "yes" }
            ));
        }
    }
    broken
}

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

fn body_of<'a>(tokens: &'a [String], keyword: &str, name: &str) -> Option<&'a [String]> {
    let at = tokens.windows(2).position(|two| two[0] == keyword && two[1] == name)?;
    let open = (at..tokens.len()).find(|&j| tokens[j] == "{")?;
    Some(&tokens[open..=closing_brace(tokens, open)?])
}

fn holds(tokens: &[String], words: &str) -> bool {
    let words: Vec<&str> = words.split_whitespace().collect();
    tokens
        .windows(words.len())
        .any(|run| run.iter().zip(&words).all(|(token, word)| token == word))
}

fn says(tokens: &[String], words: &str) -> bool {
    tokens.iter().map(String::as_str).eq(words.split_whitespace())
}

fn calls(tokens: &[String], name: &str) -> usize {
    let is_call = |three: &&[String]| matches!(three[0].as_str(), "." | "::") && three[1] == name && three[2] == "(";
    tokens.windows(3).filter(is_call).count()
}

fn one_send_in_the_client(tokens: &[String]) -> Vec<String> {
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

    broken.extend(what_the_client_offers(tokens));

    broken.extend(one_way_to_send(tokens));
    broken
}

fn public_functions(tokens: &[String]) -> Vec<&str> {
    let mut public = Vec::new();
    for at in (0..tokens.len()).filter(|&i| tokens[i] == "fn") {
        let mut before = at;
        while before > 0
            && (matches!(tokens[before - 1].as_str(), "async" | "const" | "unsafe" | "extern")
                || tokens[before - 1].starts_with('"'))
        {
            before -= 1;
        }
        if before > 0 && tokens[before - 1] == ")" {
            before = tokens[..before]
                .iter()
                .rposition(|token| token == "(")
                .unwrap_or(before);
        }
        if before > 0 && tokens[before - 1] == "pub" {
            public.extend(tokens.get(at + 1).map(String::as_str));
        }
    }
    public
}

fn outside_the_target(tokens: &[String]) -> Vec<String> {
    let Some(at) = tokens.windows(2).position(|two| two[0] == "mod" && two[1] == "target") else {
        return tokens.to_vec();
    };
    let open = (at..tokens.len()).find(|&j| tokens[j] == "{");
    let close = open.and_then(|open| closing_brace(tokens, open)).unwrap_or(at);
    [&tokens[..at], &tokens[close + 1..]].concat()
}

fn what_the_client_offers(tokens: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    let outside = outside_the_target(tokens);
    let mut offered = public_functions(&outside);
    offered.sort_unstable();
    if offered != CLIENT_FUNCTIONS {
        broken.push(format!(
            "the client offers {offered:?}; it offers {CLIENT_FUNCTIONS:?} and nothing else, so no caller gets a raw connection"
        ));
    }
    if tokens.iter().filter(|token| *token == "mod").count() != 1 {
        broken.push("a module beside target can see connect, and hand it out".to_string());
    }
    if body_of(tokens, "mod", "target").is_some_and(|body| body.iter().any(|token| token == "Client")) {
        broken.push("the target module names Client, and can see connect and hand it out".to_string());
    }
    for at in (0..tokens.len()).filter(|&i| tokens[i] == "impl") {
        let header: Vec<&String> = tokens[at..].iter().take_while(|token| *token != "{").collect();
        let names = |word: &str| header.iter().any(|token| *token == word);
        if names("for") && names("Client") {
            broken.push("a trait on Client offers it past on_this_host, over, send and signing_with".to_string());
        }
    }
    let sends = function(tokens, "send");
    let replies = body_of(tokens, "struct", "Reply").unwrap_or_default();
    let hands_a_stream = sends
        .iter()
        .any(|(_, header, _)| header.iter().any(|token| token == "Stream"))
        || replies.iter().any(|token| token == "Stream");
    if hands_a_stream {
        broken.push("send or its Reply hands out a Stream, a raw connection to any caller".to_string());
    }
    broken
}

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

fn held_word_for_word(client: &[String], held: &[String]) -> Vec<String> {
    let whole = |tokens: &[String], name: &str| -> Option<Vec<String>> {
        match function(tokens, name).as_slice() {
            [(_, header, body)] => Some([*header, *body].concat()),
            _ => None,
        }
    };
    let module = |tokens: &[String]| body_of(tokens, "mod", HELD_MODULE).map(<[String]>::to_vec);
    let mut pairs = vec![(format!("mod {HELD_MODULE}"), module(client), module(held))];
    for name in HELD_FUNCTIONS {
        pairs.push((format!("fn {name}"), whole(client, name), whole(held, name)));
    }
    let mut broken = Vec::new();
    for (name, real, kept) in pairs {
        match (real, kept) {
            (Some(real), Some(kept)) if real == kept => {}
            (Some(real), Some(kept)) => {
                let same = real.iter().zip(&kept).take_while(|(one, other)| one == other).count();
                let from_there =
                    |tokens: &[String]| tokens[same..].iter().take(8).cloned().collect::<Vec<_>>().join(" ");
                broken.push(format!(
                    "{name} is not what {HELD} holds: it says `{}` where that says `{}`. A refusal may be added to both; narrowing one or letting a caller skip one needs Sesh's words",
                    from_there(&real),
                    from_there(&kept)
                ));
            }
            (None, _) => broken.push(format!(
                "there is not one {name}, so the one parse and connect check are not there"
            )),
            (_, None) => broken.push(format!("{HELD} does not hold one {name}")),
        }
    }
    broken
}

fn the_bucket_client(root: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    let tokens = tokens_of(root, BUCKET_CLIENT, &mut broken);
    let public = public_functions(&tokens);
    if !tokens.is_empty() && public != BUCKET_FUNCTIONS {
        broken.push(format!(
            "{BUCKET_CLIENT} offers {public:?}; {KERNEL_SETTINGS} knows {BUCKET_FUNCTIONS:?}, and must refuse any new way to call it"
        ));
    }
    if body_of(&tokens, "struct", "Bucket").is_some_and(|body| body.iter().any(|token| token == "pub")) {
        broken.push(format!(
            "{BUCKET_CLIENT}: a public field hands out the client under the bucket"
        ));
    }
    broken
}

fn but_the_boundarys_dial(found: Vec<String>) -> Vec<String> {
    let is_the_dial = |line: &String| line.starts_with(BOUNDARY) && line.contains(DIAL_CALL);
    let (own, mut others): (Vec<String>, Vec<String>) = found.into_iter().partition(is_the_dial);
    if own.is_empty() {
        others.push(format!(
            "the compiler found no {DIAL_CALL} in {BOUNDARY}, so it would find none anywhere"
        ));
    }
    others
}

fn refused_calls(root: &Path, crates: &[String], settings: &str) -> Result<Vec<String>> {
    if crates.is_empty() {
        return Ok(Vec::new());
    }
    let settings = root.join(settings);
    if !settings.join("clippy.toml").is_file() {
        return Err(format!("{} is missing, so no call was read", settings.display()));
    }
    let mut lint = Command::new("cargo");
    let only_these = "--no-deps";
    lint.args([
        "clippy",
        "--quiet",
        "--locked",
        "--all-targets",
        "--message-format=json",
        only_these,
    ]);
    for name in crates {
        lint.args(["-p", name]);
    }
    let out = lint
        .args([
            "--",
            "--cap-lints=warn",
            "-Aclippy::all",
            &format!("--force-warn={REFUSED_CALL}"),
        ])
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
