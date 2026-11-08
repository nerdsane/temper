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
//! - that client is the only one: nothing the door links is in the file's `http-client` group, at any
//!   depth, whatever a `uses` line lets it have, and no kernel file names one of them;
//! - no kernel file but the boundary names a socket, and no kernel file but the boundary and the client
//!   names a `net` path or the real network, the pinned runtime's `net` included, so nothing else can
//!   open a connection, and no kernel file hands a connection to a program that opens one for it;
//! - the way in is one file of the I/O crate, since the crate graph keeps `std::net` there and this entry
//!   speaks only of connections out. It may say `std::net` and `TcpStream`, what a listener hands over,
//!   and no other socket; a crate that serves calls it, and needs no `net` path to;
//! - the real network does what it is asked: `open` hands on the protection it was given, the first thing
//!   `open_socket` does is act on TLS, word for word, and its one dial comes after that. The simulator
//!   swaps in its own network, so no scenario can ever see these lines;
//! - the egress crate hands the boundary to no one, and hands the client on under no other path, so no
//!   other crate can get the one from there and the rule for modules can follow the other;
//! - the client has one parse, one connect check and one place that dials. A request needs a target,
//!   and a target's fields are private to its own module, so the compiler holds the rest of the kernel
//!   to that module, where only the parse builds one and nothing can change one. `connect` resolves, checks
//!   every address the name gave and stops at a refusal, dials what it checked, and compares what it
//!   reached with that and stops if they differ; it is what sending calls;
//! - the client offers `on_this_host`, `over` and `send` and nothing else, so no caller gets a connection
//!   to write its own HTTP on;
//! - the module host names none of the client and none of what gives a guest the network, and no crate it
//!   links but the door and what lies below the door names the client, so no wrapper hides it there;
//! - no name or string in a kernel crate, its manifest included, says adapter or names a service, a
//!   host or a URL with a host in it, since an endpoint comes from a bundle or from the operator.
//!
//! A name can't say which `execute` a call reaches, so three rules are the compiler's. Clippy resolves each
//! call, whatever it is imported as, under the settings in `checks/one-way-out/`: no kernel crate calls
//! the runtime's bucket client, since the bytes it keeps in a bucket are door traffic; no kernel file but
//! the boundary dials a `TcpStream`, however the way in hands that on, and finding the boundary's own dial
//! shows the rule still resolves to something; and the module host never calls the client. This reads the
//! bucket client's source too, so a new way to call it can't go unnamed. A node's start must build a
//! `Bucket`, and `Bucket::new` takes the SDK's own config, whose name no kernel crate may say and whose
//! crate no kernel crate may link, so no real start can do that yet: settling that is not this file's to do.
//!
//! What this can't see: a service missing from the list below, code for a service under a name that
//! says nothing of it, and a URL built from pieces. The rules on the client hold its shape, word for
//! word where it says so, and not its behaviour: a refusal still written but no longer reached, as
//! `check_address` returning early would be, or a parse that no longer calls `checked_host`, wait for a
//! scenario of the door's, which needs a simulated network no scenario has yet. Rules about a crate not
//! built yet start to bite when it joins the workspace.
//!
//! The script builds this file alone, as a program (see `reading.rs`).

use std::collections::{BTreeSet, HashMap};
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
/// The kernel's one opening onto the network.
const BOUNDARY: &str = "crates/temper-io/src/net.rs";
/// The one file that takes connections.
const WAY_IN: &str = "crates/temper-io/src/listen.rs";
/// What a listener hands over, the one socket the way in may name.
const ACCEPTED: &str = "TcpStream";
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
/// All the real network's `open` says: it hands on the protection it was given, so no `https` reaches the
/// socket as something else.
const REAL_OPEN: &str = "{ Box :: pin ( ready ( open_socket ( address , protection , within ) ) ) }";
/// What `open_socket` does first. No scenario runs the real network, so these words are all that stand
/// between `https` and the wire in clear. Whoever builds TLS replaces them with what the arm then does,
/// in the same change, and the arm stays held.
const TLS_ARM: &str = "if let Protection :: Tls { . . } = protection { return Err ( NetError :: NoTls ) ; }";
/// The names a `TcpStream` dials by. The boundary says one of them, once, and in `open_socket`.
const DIALS: [&str; 2] = ["connect", "connect_timeout"];
/// How the compiler names those, which it refuses everywhere but the boundary.
const DIAL_CALL: &str = "TcpStream::connect";
/// What is the client under any path, which the module host may not name.
const CLIENT_ITSELF: [&str; 2] = ["Client", "on_this_host"];
/// What gives a guest the network, around the door, by the words the module host would say it in.
const NETWORK_FOR_GUESTS: [&str; 3] = ["WasiCtxBuilder", "inherit_network", "wasmtime_wasi"];
/// The package those words come from.
const NETWORK_FOR_GUESTS_PACKAGE: &str = "wasmtime-wasi";
/// All the client offers, in this order once sorted. Anything else public could hand a caller what
/// `connect` keeps to itself, as `connect` being public would.
const CLIENT_FUNCTIONS: [&str; 3] = ["on_this_host", "over", "send"];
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
/// Clippy's settings for every kernel crate, and for the module host.
const KERNEL_SETTINGS: &str = "checks/one-way-out/kernel";
const MODULE_SETTINGS: &str = "checks/one-way-out/modules";
/// The one lint those settings turn on. It names a call as the compiler resolved it.
const REFUSED_CALL: &str = "clippy::disallowed_methods";
/// Programs that open a connection for whoever runs them.
const NETWORK_PROGRAMS: [&str; 9] = ["curl", "ftp", "nc", "ncat", "scp", "socat", "ssh", "telnet", "wget"];
/// What a target's module may not have: `mut`, so nothing in it can change one; a module, which could read
/// its private fields; and a default, which would be a target no parse made.
const NOT_IN_A_TARGET: [&str; 3] = ["mut", "mod", "Default"];
/// `connect`, in its parts. Each is what it says it is only as a whole, so each is held word for word.
const CONNECT_STEPS: [(&str, &str); 7] = [
    (
        "let addresses = self . network . resolve (",
        "what it checks must be what the name gave",
    ),
    (
        "for address in & addresses { check_address ( address . ip ( ) ) ? ; }",
        "every address the name gave must pass, and a refusal must end the call, before any is dialled",
    ),
    (
        "let protection = match target . scheme ( ) { Scheme :: Http = > Protection :: Plain , Scheme :: Https = > Protection :: Tls { server_name : target . host ( ) , } , } ;",
        "https must ask for TLS for the name it parsed, so nothing here sends it out in clear",
    ),
    ("for address in addresses {", "it must dial only what it checked"),
    (
        ". open ( address , protection ,",
        "it must dial the address it checked, under the protection its scheme asks for",
    ),
    (
        "let reached = stream . peer ( )",
        "it must ask what the connection reached",
    ),
    (
        "if ! is_same_place ( reached , address ) { let checked = address ; return Err (",
        "it must compare what it reached with what it checked, and stop if they differ",
    ),
];
/// What `connect` binds once: a second would stand in for what the steps above hold.
const CONNECT_BINDS_ONCE: [&str; 2] = ["addresses", "protection"];
/// All `is_same_place` says, since either half alone would let another place pass for the one checked.
const SAME_PLACE: &str =
    "{ one . ip ( ) . to_canonical ( ) = = other . ip ( ) . to_canonical ( ) & & one . port ( ) = = other . port ( ) }";
/// What `check_address` tests, each by the words it says it in. A test gone is an address that passes,
/// and one written without the first would let an IPv4 address through as IPv6. More may join them.
const ADDRESS_TESTS: [&str; 8] = [
    "address . to_canonical ( )",
    "v4 . is_unspecified ( )",
    "v4 . is_multicast ( )",
    "v4 . is_broadcast ( )",
    "v4 . is_link_local ( )",
    "v6 . is_unspecified ( )",
    "v6 . is_multicast ( )",
    "v6 . is_unicast_link_local ( )",
];
/// The parse's refusal of a user in the authority, where one parser's host is another's user.
const NO_USER_IN_A_TARGET: &str = "if authority . contains ( '@' ) { return Err ( ParseRefused :: Credentials ) ; }";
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
    let clients = http_clients(&listed);
    let mut broken = one_holder(&listed);
    if clients.is_empty() {
        broken.push("checks/crates.txt has no http-client group, so nothing says what a second client is".to_string());
    }
    for name in [DOOR, IO] {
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
            broken.extend(no_client_below_the_door(&graph, &clients));
            broken.extend(what_the_module_host_links(root, &kernel, &graph));
        }
        // What is already broken may be why it did not resolve, and that is what to say.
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

/// The outside crates that file calls an HTTP client.
fn http_clients(listed: &str) -> Vec<String> {
    let lines = listed.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    lines
        .filter(|words| words.starts_with(&["group", "http-client"]))
        .flat_map(|words| words.iter().skip(2).map(|name| name.to_string()).collect::<Vec<_>>())
        .collect()
}

/// The rules that read each kernel file, and each kernel manifest.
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
        let mut found = no_service(tokens, &source);
        found.extend(no_network_program(&source));
        found.extend(names_no_other_client(tokens, clients));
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

// ---- no second client ----

/// `http` lets the door hold the kernel's one client, and that is the one in its own file. A crate from
/// outside would skip the one parse and the one connect check, whichever file called it.
fn names_no_other_client(tokens: &[String], clients: &[String]) -> Vec<String> {
    let named = clients
        .iter()
        .filter(|client| tokens.contains(&client.replace('-', "_")));
    named
        .map(|client| format!("{client} is an HTTP client; {CLIENT} over {BOUNDARY} is the kernel's only one"))
        .collect()
}

/// The whole graph as cargo resolved it.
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

/// A workspace crate and every package it links, at any depth. A dev dependency links only into tests,
/// which do not land. A crate not in the workspace links nothing.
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

/// What the door links, for the same reason: a `uses` line may let it, and crate-graph stops at `http`.
fn no_client_below_the_door(graph: &Json, clients: &[String]) -> Vec<String> {
    let linked = linked_by(graph, DOOR);
    let found = clients.iter().filter(|client| linked.contains(*client));
    found
        .map(|client| {
            format!("{DOOR} links the HTTP client {client}; {CLIENT} over {BOUNDARY} is the kernel's only one")
        })
        .collect()
}

// ---- sockets and the boundary ----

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
                found.insert(format!("{REAL_NETWORK} is the real network; only {CLIENT} may use it"));
            }
            found.extend(net_paths(tokens, is_way_in));
        }
    }
    found.into_iter().collect()
}

/// Every `net` a path goes through, or a `use` brings in. The way in may also say the standard library's.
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
        // `core`'s `net` is only address types. The pinned runtime's is its transport, and what a node
        // needs to configure that, it has from the crate's root.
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

/// Every path to the client under the door's name, or that could hide one.
fn paths_to_the_client(tokens: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for path in paths_under(tokens, "temper_egress") {
        if path.is_empty() || path == "*" || path == "client" || path.starts_with("client::") {
            found.push(format!(
                "temper_egress::{path} gives modules the client; they use the door's one call function"
            ));
        }
    }
    found
}

/// Modules reach the outside by an effect descriptor or the door's one call function, never the client
/// and never a network of their own.
fn no_client_for_modules(tokens: &[String]) -> Vec<String> {
    let mut found = paths_to_the_client(tokens);
    for name in NETWORK_FOR_GUESTS {
        if tokens.iter().any(|token| token == name) {
            found.push(format!(
                "{name} gives a guest the network; modules use the door's one call function"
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

/// Clippy reads a call where it is written, so a function in another crate would hide the client from it.
/// Only the module host's own links can do that, so none of them names the client but the door and what
/// lies below it.
fn what_the_module_host_links(root: &Path, kernel: &[&Crate], graph: &Json) -> Vec<String> {
    let mut found = Vec::new();
    let linked = linked_by(graph, MODULE_HOST);
    if linked.contains(NETWORK_FOR_GUESTS_PACKAGE) {
        found.push(format!(
            "{MODULE_HOST} links {NETWORK_FOR_GUESTS_PACKAGE}, which gives a guest the network; modules use the door's one call function"
        ));
    }
    let below_the_door = linked_by(graph, DOOR);
    for member in kernel {
        let is_a_wrapper = linked.contains(&member.name) && member.name != MODULE_HOST;
        if !is_a_wrapper || below_the_door.contains(&member.name) {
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

/// Every `Target` a request can hold is the one the client's target module makes.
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
    let boundary = tokens_of(root, BOUNDARY, &mut broken);
    let door_root = tokens_of(root, DOOR_ROOT, &mut broken);
    let io_root = tokens_of(root, IO_ROOT, &mut broken);
    if !declares_module(&door_root, "client") {
        broken.push(format!("{DOOR_ROOT} does not build {CLIENT}"));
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
        one_door_in_the_client(&client)
            .into_iter()
            .map(|line| format!("{CLIENT}: {line}")),
    );
    broken.extend(
        one_way_to_a_target(body_of(&client, "mod", "target").unwrap_or_default())
            .into_iter()
            .map(|line| format!("{CLIENT}: the target module: {line}")),
    );
    broken
}

fn declares_module(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(3)
        .any(|three| three[0] == "mod" && three[1] == name && three[2] == ";")
}

/// `connect` asks for TLS on every `https` target. This holds the other side of that: what it asked for
/// reaches the socket, and the socket acts on it before it dials.
fn the_real_network(tokens: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    let real = body_of(tokens, "for", REAL_NETWORK).unwrap_or_default();
    match function(real, "open").as_slice() {
        [(_, _, body)] if says(body, REAL_OPEN) => {}
        _ => broken.push(format!(
            "{REAL_NETWORK}'s open does not say `{REAL_OPEN}`, so https may not reach the socket as https"
        )),
    }
    if tokens.iter().filter(|token| *token == "open_socket").count() != 2 {
        broken.push("open_socket is reached from somewhere but open, which can tell it another protection".to_string());
    }
    let sockets = function(tokens, "open_socket");
    let [(_, _, body)] = sockets.as_slice() else {
        broken.push(format!("{} open_socket functions; the boundary has one", sockets.len()));
        return broken;
    };
    // Past the opening brace.
    let first = body.get(1..=TLS_ARM.split_whitespace().count()).unwrap_or_default();
    if !says(first, TLS_ARM) {
        broken.push(format!(
            "open_socket does not start with `{TLS_ARM}`, so https can go out in clear"
        ));
    }
    let dials = |tokens: &[String]| {
        let named = tokens.iter().filter(|token| DIALS.contains(&token.as_str()));
        named.count()
    };
    if dials(tokens) != 1 || dials(body) != 1 {
        broken.push("the boundary dials from one place, in open_socket, after it acts on TLS".to_string());
    }
    broken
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

/// Are these tokens these words, spaced apart, and nothing else?
fn says(tokens: &[String], words: &str) -> bool {
    tokens.iter().map(String::as_str).eq(words.split_whitespace())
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

    broken.extend(what_the_client_offers(tokens));

    let checks = function(tokens, "check_address");
    match checks.as_slice() {
        [(_, _, body)] => {
            if !body.iter().any(|token| token == "Err") {
                broken.push("check_address refuses nothing, so it is no check".to_string());
            }
            let gone = ADDRESS_TESTS.iter().filter(|test| !holds(body, test));
            broken
                .extend(gone.map(|test| format!("check_address does not say `{test}`, so what that refuses can pass")));
        }
        _ => broken.push(format!("{} check_address functions; the client has one", checks.len())),
    }

    let comparisons = function(tokens, "is_same_place");
    match comparisons.as_slice() {
        [(_, _, body)] if says(body, SAME_PLACE) => {}
        [_] => broken.push(format!(
            "is_same_place does not say `{SAME_PLACE}`, so another place can pass for the one checked"
        )),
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

/// The names of the functions in these tokens that are public to anyone beyond their own module.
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

/// The client's file without its target module, whose functions are the target's own.
fn outside_the_target(tokens: &[String]) -> Vec<String> {
    let Some(at) = tokens.windows(2).position(|two| two[0] == "mod" && two[1] == "target") else {
        return tokens.to_vec();
    };
    let open = (at..tokens.len()).find(|&j| tokens[j] == "{");
    let close = open.and_then(|open| closing_brace(tokens, open)).unwrap_or(at);
    [&tokens[..at], &tokens[close + 1..]].concat()
}

/// All a caller gets of the client, so `connect` and the network stay behind it. The compiler keeps
/// private what is private, and only this file and what it holds can see that, so these read this file.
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
            broken.push("a trait on Client offers it past on_this_host, over and send".to_string());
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
    for name in CONNECT_BINDS_ONCE {
        let bound = body.windows(2).filter(|two| two[0] == "let" && two[1] == name);
        if bound.count() != 1 {
            broken.push(format!(
                "connect names {name} twice, so what it does may not be what it checked"
            ));
        }
    }
    broken
}

/// A request goes where a parsed target says, and carries no other place. Which `Target` that is,
/// `one_target_type` says.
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
/// everything outside its module from its fields, and these keep the module itself.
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
    if !holds(body, NO_USER_IN_A_TARGET) {
        broken.push(format!(
            "parse does not say `{NO_USER_IN_A_TARGET}`, so a host can hide behind a user"
        ));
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

/// What clippy refused in every kernel crate, but for the boundary's own dial, which `the_real_network` holds.
/// That it found that one shows it read the rule, so a rule that resolves to nothing can't pass.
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

/// Every call clippy refuses in these crates under these settings. The settings' paths are the only ones
/// it reads, and a crate that does not link what they name has nothing to find. A forced level stays
/// whatever a crate says, and every other lint is capped below an error, since what they find is
/// `checks/20-lint`'s. Exit 1 is a finding, and a crate that does not build is not one.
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
