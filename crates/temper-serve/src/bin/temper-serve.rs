//! `temper-serve`: one production node on an S3 bucket and a local disk, answering the routes over plain HTTP.
//!
//! It starts as `temper-serve --node <number> --listen <address> --bucket-endpoint <url> --bucket <name>
//! --bucket-keys <file> --data <directory> --root-key <file> --platform-issuer <file> --messaging <address>
//! --node-authority <file> --node-certificate <file> --node-key <file>`, with `--stores <directory>`,
//! `--vault-store <url>`, `--vault-store-keys <file>`, `--egress-authorities <file>`, `--kernel-commit <hex>`, any number of `--api-name <host>` and
//! any number of `--app <app's key prefix> <bundle's hash> <verdicts directory>` if told.
//!
//! It decides nothing: [`temper_api`] says what a request asks, the node's actors say what comes of it, and a verdict
//! only admission wrote says what this node loads and holds it (C-15), as the IR's canonical bytes, so nothing here reads
//! a skin (S-EVOLVE-08). A node learns an app while it runs: admission writes to the app's own store, under `--stores` by
//! the app's key prefix (decision 82), a deploy names what is there, and this node takes up its app's pointer on a thread
//! of its own (S-VERIFY-02, S-EVOLVE-03, [`temper_host::pointers`]). `--app` starts it holding one bundle already.
//! What is thin here is in `docs/NOT-WIRED.md` and `docs/FIRST-RUN.md`. It says what it was built from (C-13) as it starts,
//! and `temper-serve --built-from` says only that.

use core::future::Future;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use temper_api::http::{Framing, frame, framed};
use temper_api::refusal::{Status, answer, unavailable};
use temper_api::shell::{self, AskEnded, ShellsNode};
use temper_api::{
    Admitting, Api, ApiAnswer, ApiRequest, FindsBundles, NodeHeard, StatusHeard, StatusMoved, newly_served,
};
use temper_egress::authorities::Authorities;
use temper_egress::client::Client;
use temper_egress::cluster_api::host_alone;
use temper_egress::sign::StoreKeys;
use temper_egress::vault::Vault;
use temper_host::door::{AtTheDoor, at_the_door};
use temper_host::grants::{GrantsAsk, NodeGrants, heard_within_the_window};
use temper_host::modules::{self, BesideABundle, FoundBundles, FoundIn, ModulesStore, NamedBytes};
use temper_host::pointers::{FactsOf, NodeWork, PointerTurns, waits_for_grants};
use temper_host::program::{ProgramSeam, node_program};
use temper_host::start::{StartSaid, StartWork, Starting};
use temper_host::status::{kernel_commit, node_report};
use temper_host::status::{placed, served_on_board, start_ended};
use temper_host::{BundleStore, Given, Hosted, VaultDraws};
use temper_io::listen::{Reading, Ready, listen_from_now};
use temper_io::{ExitCode, IoFailure, arguments, files_in, read_text, say};
use temper_ir::built_from;
use temper_ir::encoding::from_ir_bytes;
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::limits::{
    BUCKET_CONNECTIONS, Count, DepthLeft, Milliseconds, NODE_OWN_FILES, OUTSIDE_CONNECTIONS_AT_ONCE, RECURSION,
    REQUESTS_AT_ONCE, STATUS_WAIT_HELD, WAKE_SCAN_EVERY,
};
use temper_ir::values::{Name, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::caller::NodeClaims;
use temper_kernel::commit::MoveReply;
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::keys::{KeyTable, RootKey};
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::overdue::StatedOverdue;
use temper_kernel::platform::{CLUSTER_LOG, PlatformMachine};
use temper_kernel::scope::{
    ActorScope, AppScope, InputError, RunningScope, ScopeHandle, Scoped, ScopedMap, mint_running,
};
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce};
use temper_kernel::start::{ConfiguredIssuer, OperatorConfig, StartEnded, StartReport, StoreSaid, actor_report};
use temper_kernel::status::{ActorReport, AppServed, KernelCommit, NodeReport, Placed};
use temper_wasm::{DeadlineClock, ModuleHost, NamedArtefact};
use temperd_runtime::node::{
    Asked, Confirmed, FailedAs, Latest, Node, NodeMessaging, NodeSettings, StartHeard, file_under, on_a_thread,
    run_here,
};
use temperd_s3::PlainSettings;

use crate::outside::AppHeld;
use crate::startup::{NamedApp, StartedWith, VerdictsAt};

/// Whether this node's start has ended: until it has, the listener answers a probe of `/readyz` with 503 at once.
static STARTED: AtomicBool = AtomicBool::new(false);
/// A region's name, which a bucket that is not a cloud's takes as given.
const REGION: &str = "us-east-1";
/// The curve an issuer's key is on.
const CURVE: &str = "P-256";

/// Why this program did not serve.
enum WillNotServe {
    Usage(&'static str),
    File(&'static str, IoFailure),
    Malformed(&'static str),
    /// The node did not start or run: what it was doing, and the kind of failure the system said.
    Node(IoFailure),
    ModuleHost,
    Listener(IoFailure),
}

impl WillNotServe {
    /// What it says of why. It holds nothing from a file it read.
    fn said(&self) -> String {
        match self {
            Self::Usage(what) => format!("usage: {what}"),
            Self::File(what, failure) => format!("{what}: {} ({})", failure.doing, failure.kind),
            Self::Malformed(what) => String::from(*what),
            Self::Node(failure) => format!("the node did not start: {} ({})", failure.doing, failure.kind),
            Self::ModuleHost => String::from("the module host did not start"),
            Self::Listener(failure) => format!("the listener: {} ({})", failure.doing, failure.kind),
        }
    }
}

/// Why the node did not start or run, while it was doing this: the kind of failure the system said, as it came, and
/// nothing else of it.
fn node_failed(doing: &'static str) -> impl Fn(std::io::Error) -> WillNotServe {
    move |failure| {
        WillNotServe::Node(IoFailure {
            doing,
            kind: failure.kind(),
        })
    }
}

/// What the operator states for one app's overdue timers, each number with its reason (B-10).
#[derive(Clone, Debug)]
struct StatedFires {
    prefix: String,
    a_second: String,
    why_that_rate: String,
    at_once: String,
    why_that_many: String,
}

impl StatedFires {
    /// These as the kernel holds them. A number of none or with no reason is none an operator can state.
    fn stated(&self) -> Result<StatedOverdue, WillNotServe> {
        let malformed = || WillNotServe::Malformed("--overdue-fires takes two numbers, each with its reason");
        let count = |text: &str| text.parse().map(Count).map_err(|_| malformed());
        let rate = (count(&self.a_second)?, self.why_that_rate.as_str());
        let many = (count(&self.at_once)?, self.why_that_many.as_str());
        StatedOverdue::new(rate, many).ok_or_else(malformed)
    }
}

/// What this program is told.
#[derive(Debug, Default)]
struct Settings {
    node: String,
    listen: String,
    bucket_endpoint: String,
    bucket: String,
    bucket_keys: String,
    data: String,
    root_key: String,
    platform_issuer: String,
    messaging: String,
    node_authority: String,
    node_certificate: String,
    node_key: String,
    /// Where admission keeps each app's store, by the app's key prefix.
    stores: Option<String>,
    /// The operator's store that holds the key table and the vault's sealed values. A node told of none keeps neither,
    /// and a write of a vault key reads as no answer.
    vault_store: Option<String>,
    /// The vault store's keys, the access key on one line and the secret on the next, when it wants each request signed,
    /// as an S3 store such as R2 does.
    vault_store_keys: Option<String>,
    /// The one file of authorities, as PEM, whose certificates this node takes from an https address it calls. A node
    /// told of none reaches no https address (decision 143, item 12).
    egress_authorities: Option<String>,
    /// The commit this node's kernel was built from, as its operator says it, for a program no release stamped: a
    /// status names each node's (S-CLUSTER-07), and a node that can say none answers no status.
    kernel_commit: Option<String>,
    /// The names this cluster's own API answers under, as the operator names them, each a host as the client's one parse
    /// reads it. The door refuses an app's call to any of them on every hop (S-DOOR-07): reading or changing another app
    /// is a message to it (S-WORK-06).
    api_names: Vec<String>,
    started_with: StartedWith,
    overdue_fires: Vec<StatedFires>,
}

/// One name this cluster's API answers under, as the door compares it: a host as the client's one parse reads it, and
/// nothing more, so a scheme, port or path given with it is refused here rather than never matching a call.
fn api_name_of(name: &str) -> Result<String, WillNotServe> {
    host_alone(name).ok_or(WillNotServe::Usage(
        "--api-name takes a host's name or address alone, with no scheme, port or path",
    ))
}

fn settings_of(args: &[String]) -> Result<Settings, WillNotServe> {
    let mut settings = Settings::default();
    let mut words = args.iter();
    while let Some(flag) = words.next() {
        let mut next = |what| words.next().cloned().ok_or(WillNotServe::Usage(what));
        match flag.as_str() {
            "--node" => settings.node = next("--node takes a number")?,
            "--listen" => settings.listen = next("--listen takes an address")?,
            "--bucket-endpoint" => settings.bucket_endpoint = next("--bucket-endpoint takes a URL")?,
            "--bucket" => settings.bucket = next("--bucket takes a name")?,
            "--bucket-keys" => settings.bucket_keys = next("--bucket-keys takes a file")?,
            "--data" => settings.data = next("--data takes a directory")?,
            "--root-key" => settings.root_key = next("--root-key takes a file")?,
            "--platform-issuer" => settings.platform_issuer = next("--platform-issuer takes a file")?,
            "--messaging" => settings.messaging = next("--messaging takes an address")?,
            "--node-authority" => settings.node_authority = next("--node-authority takes a file")?,
            "--node-certificate" => settings.node_certificate = next("--node-certificate takes a file")?,
            "--node-key" => settings.node_key = next("--node-key takes a file")?,
            "--stores" => settings.stores = Some(next("--stores takes a directory")?),
            "--vault-store" => settings.vault_store = Some(next("--vault-store takes a URL")?),
            "--vault-store-keys" => settings.vault_store_keys = Some(next("--vault-store-keys takes a file")?),
            "--egress-authorities" => settings.egress_authorities = Some(next("--egress-authorities takes a file")?),
            "--kernel-commit" => settings.kernel_commit = Some(next("--kernel-commit takes a commit in hex")?),
            "--api-name" => settings
                .api_names
                .push(api_name_of(&next("--api-name takes a host's name")?)?),
            "--app" => settings.started_with.name(NamedApp {
                prefix: next("--app takes the app's key prefix")?,
                bundle: next("--app takes a bundle's hash")?,
                verdicts: next("--app takes a directory of verdicts")?,
            }),
            "--overdue-fires" => settings.overdue_fires.push(StatedFires {
                prefix: next("--overdue-fires takes the app's key prefix")?,
                a_second: next("--overdue-fires takes how many start in a second")?,
                why_that_rate: next("--overdue-fires takes why that rate")?,
                at_once: next("--overdue-fires takes how many are out at once")?,
                why_that_many: next("--overdue-fires takes why that many")?,
            }),
            _ => return Err(WillNotServe::Usage("no such flag")),
        }
    }
    let told = [
        &settings.node,
        &settings.listen,
        &settings.bucket_endpoint,
        &settings.bucket,
        &settings.bucket_keys,
        &settings.data,
        &settings.root_key,
        &settings.platform_issuer,
        &settings.messaging,
        &settings.node_authority,
        &settings.node_certificate,
        &settings.node_key,
    ];
    if told.iter().any(|setting| setting.is_empty()) {
        return Err(WillNotServe::Usage(
            "every flag but --app, --stores, --vault-store, --vault-store-keys, --egress-authorities, --kernel-commit, --api-name and --overdue-fires is needed",
        ));
    }
    let names_an_app = |stated: &StatedFires| settings.started_with.names(&stated.prefix);
    if !settings.overdue_fires.iter().all(names_an_app) {
        return Err(WillNotServe::Usage("--overdue-fires names an app no --app names"));
    }
    Ok(settings)
}

/// The bucket's keys, as their file says them: the access key on one line and the secret on the next.
fn bucket_keys_of(text: &str) -> Result<PlainSettings, WillNotServe> {
    let mut lines = text.lines();
    match (lines.next(), lines.next()) {
        (Some(access_key), Some(secret_key)) => Ok(PlainSettings {
            region: REGION.to_owned(),
            access_key: access_key.trim().to_owned(),
            secret_key: secret_key.trim().to_owned(),
        }),
        _ => Err(WillNotServe::Malformed("the bucket's keys are no two lines")),
    }
}

/// The platform issuer the operator names, as its file says it: its name, its key's id, and its key's two coordinates
/// in hex, a line each.
fn configured_issuer_of(text: &str) -> Result<ConfiguredIssuer, WillNotServe> {
    let malformed = || WillNotServe::Malformed("the platform issuer is no four lines");
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let [issuer, kid, x, y] = lines.as_slice() else {
        return Err(malformed());
    };
    let of = |word: &str| Name::parse(word).map_err(|_| malformed());
    let shown = |text: &str| Value::Text(text.into());
    let key = BTreeMap::from([
        (of("kid")?, shown(kid)),
        (of("crv")?, shown(CURVE)),
        (of("x")?, shown(x)),
        (of("y")?, shown(y)),
    ]);
    Ok(ConfiguredIssuer {
        issuer: (*issuer).into(),
        keys: Value::List(vec![Value::Record(key.into())]),
    })
}

/// The verdicts a directory holds on this bundle. A directory that is not there holds none.
fn verdicts_on(bundle: &str, directory: &str) -> Result<Vec<VerdictRecord>, WillNotServe> {
    let paths = match files_in(directory) {
        Ok(paths) => paths,
        Err(failure) if failure.is_not_found() => Vec::new(),
        Err(failure) => return Err(WillNotServe::File("a directory of verdicts", failure)),
    };
    let mut files = Vec::new();
    for path in paths {
        let text = read_text(&path).map_err(|failure| WillNotServe::File("a verdict", failure))?;
        // Under the name its text says, or it is no verdict.
        if let Some(record) = VerdictRecord::read(&text) {
            let named = record.key.file_name();
            if path.ends_with(&named) {
                files.push((named, text));
            }
        }
    }
    Ok(verdicts_among(bundle, &files))
}

/// What a verdict names of a module, as the engine that loads it takes it.
fn as_loaded(named: NamedBytes) -> NamedArtefact {
    NamedArtefact {
        module: named.module,
        named: named.named.0,
        bytes: named.bytes,
    }
}

/// Where admission journals its verdicts on this bundle of this app, under the directory of the stores (decision 82).
fn verdicts_of(stores: &str, prefix: &str, bundle: &str) -> String {
    file_under(stores, &[prefix, bundle])
}

/// The verdict that lets this node load this bundle of this app and holds what it serves, if one does (C-15, S-EVOLVE-08).
fn verdict_in(stores: &str, prefix: &str, bundle: &str) -> Option<VerdictRecord> {
    let records = verdicts_on(bundle, &verdicts_of(stores, prefix, bundle)).ok()?;
    serving_verdict(bundle, &THIS_RELEASE, records)
}

/// What a node's bundle store reads, for a bundle this node was not started with.
fn stored_in(stores: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    verdict_in(stores, &app.app_key_prefix(), bundle)?.stored
}

/// The module lines of the verdict that lets this node load a bundle it was not started with.
fn modules_in(stores: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<String>> {
    Some(verdict_in(stores, &app.app_key_prefix(), bundle)?.modules)
}

/// A file admission wrote beside the verdicts on a bundle this node was not started with, by its name there.
fn artefact_in(stores: &str, app: &ScopeHandle<AppScope>, beside: &BesideABundle) -> Option<Vec<u8>> {
    let held = verdicts_of(stores, &app.app_key_prefix(), &beside.bundle);
    read_text(&file_under(&held, &[&beside.file]))
        .ok()
        .map(String::into_bytes)
}

/// Where the API finds the description of a bundle deployed since this program started.
struct AdmissionStores(String);

impl FindsBundles for AdmissionStores {
    fn found(&self, actors: &str, bundle: &str) -> Option<(App, Option<VerdictRecord>)> {
        let verdict = verdict_in(&self.0, actors, bundle)?;
        let app = from_ir_bytes(verdict.stored.as_ref()?, DepthLeft::of(RECURSION)).ok()?;
        Some((app, Some(verdict)))
    }
}

/// Asks a control actor what its log holds of its app's grants, and adopts the answer, its window counted from the ask.
fn adopt_grants(node: &Node<Hosted<PlatformMachine>>, grants: &NodeGrants, ask: &GrantsAsk) {
    let asked_ms = temper_host::mono_ms();
    let ended = node.ask(&ask.control, &ask.body);
    grants.heard(ask, ended_of(&ended).reply(), asked_ms);
}

/// What a machine left wanting of its app's grants, asked something with none adopted (DST-FINDINGS 161), looked at a
/// turn at a time on a loop of its own: an app this node found as it ran among them, looked for among the actors it
/// holds and the starts its board says wait for their grants, each by the runtime's own name. Each is asked once for
/// each time it was found so, never on a clock alone, and at most one ask a mark sends is out for an app at a time, the
/// door's own asks apart. Each ask goes on
/// a thread of its own, so an app whose control actor doesn't answer holds back no other app's ask, start or pointer
/// work (S-TENANT-05).
fn keep_asking_what_is_wanted(node: &Node<Hosted<PlatformMachine>>, grants: &NodeGrants) -> Result<(), WillNotServe> {
    let grants = grants.clone();
    node.keep_running(PointerTurns::every_ms(), move |node| {
        let held = || {
            let held = node.held_under("");
            held.iter().filter_map(|actor| mint_running(actor).ok()).collect()
        };
        let waiting = || {
            let rows = node.board_rows();
            waits_for_grants(&rows)
                .filter_map(|name| mint_running(name).ok())
                .collect()
        };
        for ask in grants.wanted(temper_host::mono_ms(), held, waiting) {
            let (asking, following) = (node.clone(), grants.clone());
            // Its first look starts its thread, and what is dropped then runs on to its end (`on_a_thread`).
            let mut on_its_own = Box::pin(on_a_thread(move || adopt_grants(&asking, &following, &ask)));
            let _started = on_its_own
                .as_mut()
                .poll(&mut core::task::Context::from_waker(core::task::Waker::noop()));
        }
    })
    .map_err(node_failed("asking its apps' grants"))
}

/// A node decides under what each app's control actor's log holds (S-POLICY-03, S-POLICY-04), so its program hears it
/// before it answers a request (`temper_host::program`), and this hears it again each time that log confirms a commit,
/// which on one node is every commit it has; an app this node finds as it runs has its place from its control actor's
/// first commit here. What a request finds still unread is the shell's to ask, as `Shell::answer` does. What to ask, and
/// when, is the one following the simulator runs too (`temper_host::grants::NodeGrants`).
fn hear_grants(node: &Node<Hosted<PlatformMachine>>, grants: NodeGrants) -> impl FnMut(&Confirmed) + Send + 'static {
    let on_this_node = node.clone();
    move |commit: &Confirmed| {
        let Ok(running) = mint_running(&commit.actor) else {
            return;
        };
        for ask in grants.on_commit(&running) {
            adopt_grants(&on_this_node, &grants, &ask);
        }
    }
}

/// Where this node's starts, unloads, commits and adoptions are told (`temper_api::StatusHeard`: the latest it heard,
/// and how many), and where a held status wait sleeps until one may have moved what it reads (S-WORK-04): nothing wakes
/// it while nothing does: each wait sleeps on the `Ready` beside what was heard when it looked, which the next tell opens.
#[derive(Default)]
struct StatusHearing {
    heard: Latest<(StatusHeard, Ready)>,
}

impl StatusHearing {
    fn tell(&self, moved: StatusMoved) {
        let woken = self.heard.with(|(heard, waiting)| {
            heard.tell(moved);
            core::mem::take(waiting)
        });
        woken.open();
    }

    /// Holds until something heard from now on may have moved this wait, or until the longest a wait is held.
    fn hold_until(&self, moved: &dyn Fn(&NodeHeard<'_>) -> bool) {
        let Milliseconds(longest) = STATUS_WAIT_HELD.value();
        let now_ms = Node::<Hosted<PlatformMachine>>::now_ms;
        let until = now_ms().saturating_add(longest);
        let mut looked = None;
        while let Some(waiting) = self.heard.with(|(heard, waiting)| {
            let since = *looked.get_or_insert_with(|| heard.count());
            looked = Some(heard.still_holds(since, moved)?);
            Some(waiting.clone())
        }) {
            let left = until.saturating_sub(now_ms());
            if left == 0 {
                return;
            }
            waiting.wait_within(Duration::from_millis(left));
        }
    }
}

/// What the kernel hears of a failure the runtime's node part names the kind of.
const fn said_by(kind: FailedAs) -> StoreSaid {
    match kind {
        FailedAs::FileUnreadable => StoreSaid::FileUnreadable,
        FailedAs::DiskRefused => StoreSaid::DiskRefused,
        FailedAs::Other => StoreSaid::Other,
    }
}

/// How the latest start of one actor ended on this node, kept under that actor's own scope (S-TENANT-01).
struct ActorEnded(StartEnded);

impl Scoped for ActorEnded {
    type Scope = ActorScope;
}

/// How the latest start of each actor here ended, each under its own scope.
type StartsHere = Latest<ScopedMap<ActorEnded>>;

/// The scope of an app's actor, by the name the runtime holds it under, if it is an app's.
fn actor_of(actor: &str) -> Option<ScopeHandle<ActorScope>> {
    match mint_running(actor) {
        Ok(RunningScope::Actor(handle)) => Some(handle),
        _ => None,
    }
}

/// The node, the API and what its answers are made with: everything a connection needs.
struct Shell {
    api: Api,
    node: Node<Hosted<PlatformMachine>>,
    /// What it says of itself in a status: its kernel's commit, what its starts have said, and what it has heard.
    kernel_commit: Option<KernelCommit>,
    starts: StartsHere,
    status: Arc<StatusHearing>,
    /// Where the operator said each app it named keeps its verdicts, under that app's scope.
    started_verdicts: ScopedMap<VerdictsAt>,
    /// Where admission keeps each app's store, by the app's key prefix.
    stores: Option<String>,
    vault: Option<Vault<RootKey, VaultDraws>>,
    /// What this life of the node follows of its apps' grants, which a machine may be waiting on.
    grants: NodeGrants,
    /// What makes each request's nonce its own (`temper_host::request_nonce`): the root key's file, this node, this life
    /// (drawn as it booted), and how many came before it.
    seed: KeyBytes,
    node_number: u64,
    boot: u64,
    requests: AtomicU64,
    /// What this life of the node keeps of what the cluster's log and its claimed tenants' logs answered (`NodeClaims`):
    /// this process's, so it goes when the process does.
    claims: Latest<NodeClaims>,
}

impl Shell {
    /// One ask of an actor, through this node's door: on an actor with no files, what leaves nothing gets its answer
    /// with no claim, and a listing that failed is no answer, so nothing is said to be absent (S-CLUSTER-02).
    fn ask(&self, actor: &str, body: &[u8]) -> Asked {
        let now_ms = Node::<Hosted<PlatformMachine>>::now_ms();
        // An actor of an app this node found as it ran: that app's grants first, if this life's following says to.
        if let Ok(running) = mint_running(actor)
            && let Some(ask) = self.grants.before_asking(&running, now_ms)
        {
            adopt_grants(&self.node, &self.grants, &ask);
        }
        let listed = self.node.has_files(actor);
        match at_the_door::<PlatformMachine>(
            self.node.given(),
            mint_running(actor),
            (listed, |key: &[u8]| self.node.board_get(key)),
            body,
            (now_ms, temper_host::mono_ms()),
        ) {
            AtTheDoor::ToTheActor => self.node.ask(actor, body),
            AtTheDoor::Answered(reply) => Asked::Replied(reply),
            AtTheDoor::ListingFailed => {
                say(&format!("serve: a listing of {actor} failed"));
                Asked::NeverRan
            }
            AtTheDoor::Unreadable(why) => {
                say(&format!(
                    "serve: the door of {actor} could not read what it was asked: {why:?}"
                ));
                Asked::HandlerFailed
            }
        }
    }

    /// What this request comes to, after any ask of a control actor a machine here has needed an answer to.
    fn answer(&self, request: &ApiRequest) -> ApiAnswer {
        let now_ms = Node::<Hosted<PlatformMachine>>::now_ms();
        for ask in self.grants.before_a_request(now_ms) {
            adopt_grants(&self.node, &self.grants, &ask);
        }
        // This node blocks where its shell waits (`ShellsNode for Shell`), so the shell's future is ready when it is
        // polled, on this connection's own thread, as it always ran here.
        temper_io::listen::on_this_thread(shell::answer(&self.api, self, request))
    }
}

/// Where a node's vault is, if its operator named a store for one: the store, the bucket and the root key's seed, which
/// its shell opens its own vault by, and its outside work a vault of its own for each key it reads (S-DOOR-10). A read
/// draws nothing, so the two share nothing. The store's keys come last, as their file says them, if it wants requests signed.
type VaultAt = (String, String, KeyBytes, Option<String>);

/// The vault this node keeps on the operator's store, if it was told of one: under the root key, in the bucket's name,
/// with [`VaultDraws`] for its randomness, of the root key's file, this node and this life of it.
fn vault_of(
    at: Option<&VaultAt>,
    (node, boot): (u64, u64),
    trusted: &Authorities,
) -> Result<Option<Vault<RootKey, VaultDraws>>, WillNotServe> {
    let Some((store, bucket, seed, keys)) = at else {
        return Ok(None);
    };
    let seed = *seed;
    let table = KeyTable::new(bucket, RootKey::from_configuration(KeyMaterial::from_bytes(seed)))
        .map_err(|_| WillNotServe::Malformed("--bucket is no one segment"))?;
    let draw = VaultDraws::new(seed, node, boot);
    let client = match keys {
        None => Client::on_this_host(trusted),
        Some(keys) => Client::on_this_host(trusted).signing_with(
            StoreKeys::of_file(keys, REGION)
                .ok_or(WillNotServe::Malformed("the vault store's keys are no two lines"))?,
        ),
    };
    let vault = Vault::new(client, store, table, draw)
        .map_err(|_| WillNotServe::Malformed("--vault-store is no URL the one parse takes"))?;
    Ok(Some(vault))
}

/// This node as its shell meets it while it answers a request, the one answer loop a simulated node's runs too
/// (`temper_api::shell`).
impl ShellsNode for Shell {
    fn now_ms(&self) -> u64 {
        Node::<Hosted<PlatformMachine>>::now_ms()
    }
    fn wait_ms(&self, ms: u64) -> impl Future<Output = ()> {
        Node::<Hosted<PlatformMachine>>::wait_ms(ms);
        core::future::ready(())
    }
    fn nonce(&self) -> Nonce {
        let count = self.requests.fetch_add(1, Ordering::Relaxed);
        temper_host::request_nonce(&self.seed, self.node_number, self.boot, count)
    }
    fn ask(&self, actor: &str, body: &[u8]) -> impl Future<Output = AskEnded> {
        core::future::ready(asked_ended(Self::ask(self, actor, body)))
    }
    fn ask_the_log(&self, log: &str, body: &[u8]) -> impl Future<Output = AskEnded> {
        core::future::ready(asked_ended(self.node.ask(log, body)))
    }
    fn keeps_a_vault(&self) -> bool {
        self.vault.is_some()
    }
    fn carry_out(&self, change: Journaled, value: &[u8]) -> impl Future<Output = bool> {
        // The vault goes out over this host's network, whose every future is ready on its first poll, so its change runs to
        // its end here, on this connection's thread, over the shell's own vault: nothing needs it beyond this call.
        let carried = self
            .vault
            .as_ref()
            .is_some_and(|vault| temper_io::listen::on_this_thread(vault.carry_out(&change, value)).is_ok());
        core::future::ready(carried)
    }
    /// What admission, a program of its own, wrote of this bundle in this app's store, under the verdicts directory the
    /// operator named for it or else under the stores'. None is somewhere this node can't read from.
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>> {
        let named = actor_of(&format!("{}{CONTROL_ACTOR}", asked.store))
            .and_then(|control| self.started_verdicts.get(&control.app()));
        let verdicts = match (named, &self.stores) {
            (Some(VerdictsAt(verdicts)), _) => verdicts.clone(),
            (None, Some(stores)) => verdicts_of(stores, &asked.store, hash),
            (None, None) => return None,
        };
        verdicts_on(hash, &verdicts).ok()
    }
    fn heard_no_verdict(&self, asked: &Admitting, hash: &str) {
        say(&format!(
            "serve: no verdict lets this node load {hash}, so it serves {} nothing",
            asked.store
        ));
    }
    fn reports(&self, apps: &[String]) -> Option<Vec<NodeReport>> {
        let commit = self.kernel_commit.clone()?;
        // The runtime gives a node's program no earliest timer of an actor, so none is said (docs/NOT-WIRED.md).
        // A node whose runtime did not say how it holds its actors can't say what it serves them under either.
        let placed: Vec<Placed> = self
            .node
            .actors_held()?
            .into_iter()
            .map(|held| placed(held.actor, held.epoch, (held.serving, held.in_its_hook), None))
            .collect();
        // Each actor this node has a place for, by how its latest start here ended, each read by its own scope. One the
        // runtime has no place for any more isn't listed, since nothing here walks every scope (docs/NOT-WIRED.md).
        let ended_of = |starts: &ScopedMap<ActorEnded>, actor| starts.get(&actor).map(|ActorEnded(ended)| *ended);
        let actors: Vec<ActorReport> = self.starts.with(|starts| {
            let report = |one: Placed| {
                let ended = actor_of(&one.actor).and_then(|actor| ended_of(starts, actor));
                actor_report(one, ended)
            };
            placed.into_iter().map(report).collect()
        });
        let board = self.node.board_rows();
        Some(vec![node_report(self.node_number, commit, actors, (apps, &board))])
    }
    fn hold_until(&self, moved: &dyn Fn(&NodeHeard<'_>) -> bool) -> impl Future<Output = ()> {
        self.status.hold_until(moved);
        core::future::ready(())
    }
    fn heard_a_move(&self, actor: &str, ended: CallEnded<'_>) {
        tell_a_moves_end(actor, ended);
    }
    /// A lock some other thread's panic poisoned keeps nothing: the ask is asked again. The clock is read once the lock
    /// is held, so a wait for the lock can't age the window's check.
    fn kept(&self, actor: &str, body: &[u8], claim: bool) -> Option<Vec<u8>> {
        let fresh = |heard_ms| heard_within_the_window(heard_ms, temper_host::mono_ms());
        self.claims
            .with_unbroken(|claims| claims.reply_to(actor, body, claim, fresh))
            .flatten()
    }
    fn heard_reply(&self, actor: &str, body: &[u8], reply: &[u8], (claim, asked_ms): (bool, u64)) {
        self.claims
            .with_unbroken(|claims| claims.heard(actor, body, reply, claim, asked_ms));
    }
    fn mono_ms(&self) -> u64 {
        temper_host::mono_ms()
    }
}

/// How an ask of an actor ended, as a node's shell hears it.
fn asked_ended(asked: Asked) -> AskEnded {
    match asked {
        Asked::Replied(reply) => AskEnded::Replied(reply),
        Asked::HandlerFailed => AskEnded::HandlerFailed,
        Asked::NeverRan => AskEnded::NeverRan,
        Asked::MayHaveRun => AskEnded::MayHaveRun,
    }
}

/// What a move came to, in the kernel's own terms, for whoever runs this node: only that, as its reply holds no
/// record's data.
fn tell_a_moves_end(actor: &str, ended: CallEnded<'_>) {
    if let Some(Ok(said)) = ended.reply().map(MoveReply::from_bytes) {
        say(&format!("serve: {actor} said {said:?}"));
    }
}

/// What a start said, in the words this program says it in.
fn start_said(said: &StartSaid) -> String {
    match said {
        StartSaid::ListingFailed => format!("a listing of {CLUSTER_LOG} failed"),
        StartSaid::AskUnread(why) => format!("the cluster's log could not read what a start asked: {why:?}"),
    }
}

/// What an actor's answer gives what reads no reply as nothing having come.
fn reply_of(asked: Asked) -> Option<Vec<u8>> {
    match asked {
        Asked::Replied(reply) => Some(reply),
        Asked::HandlerFailed | Asked::NeverRan | Asked::MayHaveRun => None,
    }
}

/// How an ask of an actor ended, in the terms the kernel reads, which is what its caller hears (S-COMMIT-02).
const fn ended_of(asked: &Asked) -> CallEnded<'_> {
    match asked {
        Asked::Replied(reply) => CallEnded::Replied(reply.as_slice()),
        Asked::HandlerFailed => CallEnded::HandlerFailed,
        Asked::NeverRan => CallEnded::NeverRan,
        Asked::MayHaveRun => CallEnded::MayHaveRun,
    }
}

/// This node's work for its apps' pointers: what a handler left on its board, a turn at a time, for as long as it runs, as
/// `temper_host::pointers::PointerTurns` takes them. A deploy reaches this node here, with no restart.
fn keep_the_pointers(node: &Node<Hosted<PlatformMachine>>, status: &Arc<StatusHearing>) -> Result<(), WillNotServe> {
    let mut turns = PointerTurns::default();
    let status = status.clone();
    // What each app was served under at the end of the last turn, so a turn that moves it is heard by a status's wait.
    let mut served: Vec<AppServed> = Vec::new();
    node.keep_running(PointerTurns::every_ms(), move |node| {
        if let Err(why) = turns.begin(&node.board_rows(), &FactsOf(node)) {
            say(&format!("serve: a turn at this node's pointers said {}", why.0));
            return;
        }
        let mut moved_a_row = false;
        while let Some(one) = turns.next_work() {
            match one {
                NodeWork::Put { key, value } => {
                    node.board_put(&key, &value);
                    moved_a_row = true;
                }
                NodeWork::Remove { key } => {
                    node.board_remove(&key);
                    moved_a_row = true;
                }
                NodeWork::Load { actor } => node.load(&actor),
                NodeWork::Ask { actor, body, .. } => turns.heard(reply_of(node.ask(&actor, &body))),
            }
        }
        if moved_a_row {
            let now = served_on_board(&node.board_rows());
            for moved in newly_served(&served, &now) {
                status.tell(moved);
            }
            served = now;
        }
    })
    .map_err(node_failed("keeping its pointers"))
}

/// What this node's outside work begins with, once its program's start has ended.
struct OutsideBegins {
    apps: Vec<AppHeld>,
    /// What this life finds in its store as it runs, and that store, for the work of an app it finds there.
    finding: Option<(FoundBundles, FoundIn)>,
    clock: DeadlineClock,
    jitter: KeyBytes,
    /// What its outside work reads of how its operator configured it: the authorities it trusts, this cluster's own API
    /// names, which the door refuses (S-DOOR-07), and where the node's vault is, which a call that asks for a key reads
    /// that key's value from (S-DOOR-03, S-DOOR-10).
    held: outside::Held,
    /// What it follows of each app's grants from then on: those it was started with, and those it finds as it runs.
    grants: NodeGrants,
}

/// What one of this host's calls came to, handed to the node's program as done, since each call holds its thread until
/// it is: a future that is ready at its first look.
struct Done<T>(Option<T>);

impl<T: Unpin> core::future::Future for Done<T> {
    type Output = T;

    fn poll(mut self: core::pin::Pin<&mut Self>, _: &mut core::task::Context<'_>) -> core::task::Poll<T> {
        self.0.take().map_or(core::task::Poll::Pending, core::task::Poll::Ready)
    }
}

/// What this node's program meets of its node as it starts (`temper_host::program`): this host's I/O, each call holding
/// its thread as the node's own calls do, and its long-running parts begun on threads of their own.
struct ServeSeam(Node<Hosted<PlatformMachine>>, NodeGrants, Arc<StatusHearing>);

impl ProgramSeam for ServeSeam {
    type Parts = OutsideBegins;
    type Failed = WillNotServe;
    // Each of this host's calls holds its thread until it is done, so what is under way is already done.
    type Listing<'a> = Done<Option<bool>>;
    type Asking<'a> = Done<Option<Vec<u8>>>;
    type Waiting<'a> = Done<()>;
    type Starting<'a> = Done<Vec<StartReport>>;
    fn now_ms(&self) -> u64 {
        Node::<Hosted<PlatformMachine>>::now_ms()
    }
    fn mono_ms(&self) -> u64 {
        temper_host::mono_ms()
    }
    fn cluster_log(&self) -> Result<RunningScope, InputError> {
        mint_running(CLUSTER_LOG)
    }
    fn wait(&self, ms: u64) -> Self::Waiting<'_> {
        Node::<Hosted<PlatformMachine>>::wait_ms(ms);
        Done(Some(()))
    }
    fn has_files<'a>(&'a self, actor: &'a str) -> Self::Listing<'a> {
        Done(Some(self.0.has_files(actor)))
    }
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Self::Asking<'a> {
        Done(Some(reply_of(self.0.ask(actor, &body))))
    }
    fn heard_at_start(&self, said: &StartSaid) {
        say(&format!("serve: {}", start_said(said)));
    }
    /// Its first start, on this thread to its end, as each of this host's calls holds its thread until done: what it
    /// asks the cluster's log when it boots, which records the issuer the operator named if none is recorded
    /// (S-CLUSTER-02), each ask through the log's door. Every decision is `temper_host::start::Starting`'s: this is only
    /// serve's driver of it, doing what it says on this node's calls, as the simulator's seam drives it through
    /// `temper_host::program::asks_of_the_cluster_log` (inventory A1-7), and concrete, so 43-no-issuer reads the first
    /// start by what this node calls.
    fn first_start<'a>(&'a self, config: &'a OperatorConfig) -> Self::Starting<'a> {
        let mut starting = Starting::booted_on(config);
        let now_ms = Node::<Hosted<PlatformMachine>>::now_ms;
        loop {
            match starting.next(now_ms()) {
                None | Some(StartWork::Done) => break,
                Some(StartWork::Wait(ms)) => Node::<Hosted<PlatformMachine>>::wait_ms(ms),
                Some(StartWork::List) => {
                    starting.listed(mint_running(CLUSTER_LOG), self.0.has_files(CLUSTER_LOG));
                }
                Some(StartWork::Ask(ask)) => {
                    let reply = reply_of(self.0.ask(CLUSTER_LOG, &ask));
                    starting.heard(reply.as_deref());
                }
            }
            for said in starting.said() {
                self.heard_at_start(&said);
            }
        }
        Done(Some(starting.starts().reports()))
    }
    fn keep_the_pointers(&self) -> Result<(), WillNotServe> {
        keep_asking_what_is_wanted(&self.0, &self.1)?;
        keep_the_pointers(&self.0, &self.2)
    }
    fn run_off_handlers(&self, begins: OutsideBegins) -> Result<(), WillNotServe> {
        let OutsideBegins {
            apps,
            finding,
            clock,
            jitter,
            held,
            grants,
        } = begins;
        let mut hear_grants = hear_grants(&self.0, grants);
        let status = self.2.clone();
        let hear_commit = move |commit: &Confirmed| {
            status.tell(StatusMoved::Commit(commit.actor.clone()));
            hear_grants(commit);
        };
        outside::start(&self.0, (apps, finding), clock, (jitter, &held), hear_commit)
    }
}

fn run(settings: Settings) -> Result<(), WillNotServe> {
    say(&format!("serve: {}", built_from::said()));
    let read = |what, path: &str| read_text(path).map_err(|failure| WillNotServe::File(what, failure));
    let seed: KeyBytes = sha256(read("the root key", &settings.root_key)?.as_bytes()).0;
    let node_number: u64 = settings
        .node
        .parse()
        .map_err(|_| WillNotServe::Usage("--node takes a number"))?;
    let bucket_keys = bucket_keys_of(&read("the bucket's keys", &settings.bucket_keys)?)?;
    let issuer = configured_issuer_of(&read("the platform issuer", &settings.platform_issuer)?)?;
    let messaging = NodeMessaging {
        listen: settings.messaging.clone(),
        authority: read("the node's authority", &settings.node_authority)?.into_bytes(),
        certificate: read("the node's certificate", &settings.node_certificate)?.into_bytes(),
        key: read("the node's key", &settings.node_key)?.into_bytes(),
    };
    let mut api = Api::new(KeyMaterial::from_bytes(seed));
    let host = ModuleHost::new().map_err(|_| WillNotServe::ModuleHost)?;
    let mut grants = if settings.stores.is_some() {
        NodeGrants::finding_others()
    } else {
        NodeGrants::new()
    };
    let (bundles, outside_work) =
        settings
            .started_with
            .bundles(&settings.overdue_fires, &mut api, (&host, &mut grants))?;
    let mut given = Given::from(bundles).following_grants_by(grants.follower());
    let mut finding = None;
    if let Some(stores) = &settings.stores {
        let store = BundleStore {
            at: stores.clone(),
            read: stored_in,
        };
        let modules = ModulesStore {
            read_modules: modules_in,
            read_artefact: artefact_in,
        };
        let found = FoundBundles::default();
        given = given
            .finding_others_in(store.clone())
            .keeping_what_it_finds_in(found.clone());
        finding = Some((found, FoundIn { store, modules }));
        api.find_others_in(Box::new(AdmissionStores(stores.clone())));
    }
    // How each start here ends and each unload, for a status (S-CLUSTER-07): told from the node's first start on.
    let starts = StartsHere::default();
    let status = Arc::new(StatusHearing::default());
    let (heard_starts, told) = (starts.clone(), status.clone());
    let hear = move |heard: StartHeard| {
        let actor = match &heard {
            StartHeard::Ended { actor, .. }
            | StartHeard::StoreFailed { actor, .. }
            | StartHeard::Unloaded { actor, .. } => actor.clone(),
        };
        // A platform log's start is no app's, and a status names apps alone.
        let ended = match &heard {
            StartHeard::Ended { epoch, ended, .. } => Some(start_ended(
                *epoch,
                ended
                    .as_deref()
                    .map_err(|failure| (said_by(failure.kind), failure.said.as_str())),
            )),
            StartHeard::StoreFailed { epoch, reason, .. } => {
                Some(StartEnded::store_failed(*epoch, said_by(reason.kind)))
            }
            StartHeard::Unloaded { .. } => None,
        };
        if let (Some(scope), Some(ended)) = (actor_of(&actor), ended) {
            heard_starts.with(|starts| starts.insert(&scope, ActorEnded(ended)));
        }
        told.tell(StatusMoved::Start(actor));
    };
    let node = Node::start_hearing(
        NodeSettings {
            node: node_number,
            root: settings.data.clone(),
            bucket_endpoint: settings.bucket_endpoint.clone(),
            bucket_name: settings.bucket.clone(),
            bucket_keys,
            scan_ms: WAKE_SCAN_EVERY.value().0,
            messaging,
            // The node's file table, shared out (`temper_ir::limits`, by `NODE_OWN_FILES`): a connection for each request
            // its listener and its bucket client have out at once and each outside call it holds open, its own files, and
            // what is left for its actors' stores.
            files_beside_actors: [REQUESTS_AT_ONCE, OUTSIDE_CONNECTIONS_AT_ONCE, NODE_OWN_FILES]
                .iter()
                .fold(0, |files, part| files.saturating_add(part.value().0)),
            bucket_requests_at_once: BUCKET_CONNECTIONS.value().0,
        },
        given,
        Some(Box::new(hear)),
    )
    .map_err(node_failed("starting the node"))?;
    // This life of the node, which its vault's draws, its nonces and its jitter are keyed on (`temper_host::VaultDraws`,
    // `request_nonce`, `Jitter`): a number drawn from this host's randomness, as its TLS draws its own, so no clock put
    // back, disk lost or count of boots restarted gives two lives one, as a boot's wall ms did (DST-FINDINGS 233).
    let boot = temper_egress::vault::drawn_on_this_host().ok_or(WillNotServe::Malformed("no random number"))?;
    let kernel_commit = kernel_commit(settings.kernel_commit.as_deref())
        .map_err(|_| WillNotServe::Usage("--kernel-commit takes a commit in lower-case hex"))?;
    // The authorities every https call of this node trusts, read once (decision 143, item 12).
    let trusted = match &settings.egress_authorities {
        Some(file) => Authorities::from_pem(&read("the egress authorities", file)?).map_err(|_| {
            WillNotServe::Malformed("--egress-authorities holds a block that is no authority's certificate")
        })?,
        None => Authorities::none(),
    };
    let vault_keys = match &settings.vault_store_keys {
        Some(file) => Some(read("the vault store's keys", file)?),
        None => None,
    };
    let vault_at = (settings.vault_store.clone()).map(|store| (store, settings.bucket.clone(), seed, vault_keys));
    let vault = vault_of(vault_at.as_ref(), (node_number, boot), &trusted)?;
    let shell = Shell {
        api,
        node,
        kernel_commit,
        starts,
        status: status.clone(),
        started_verdicts: settings.started_with.verdicts_by_app()?,
        stores: settings.stores,
        vault,
        grants: grants.clone(),
        seed,
        node_number,
        boot,
        requests: AtomicU64::new(0),
        claims: Latest::<NodeClaims>::default(),
    };
    // What the program below reads of the node and of each app's following, its own handles on the same, so the shell
    // goes to the listener now.
    let node = shell.node.clone();
    let following = grants.started();
    // The node takes connections from now, and answers each request once its program below has ended its start
    // (S-CLUSTER-03): one that comes before then waits for its answer, held under the listener's cap, and is told it
    // never ran if that start has not ended by the time a whole request is given (DST-FINDINGS 169).
    // A probe is answered here and reaches no actor: `/healthz` while this process is up, `/readyz` as 503 until the
    // node's start has ended and, after it, by whether the bucket answers a listing.
    let reading = |held: &[u8]| match frame(held) {
        Framing::More => Reading::More,
        Framing::Whole(request) if request.path == "/healthz" => Reading::Answer(framed(&answer(Status::Done, &[]))),
        Framing::Whole(request) if request.path == "/readyz" && !STARTED.load(Ordering::Acquire) => {
            Reading::Answer(framed(&unavailable()))
        }
        Framing::Whole(request) => Reading::Whole(request),
        Framing::Refused(answer) => Reading::Answer(framed(&answer)),
    };
    let answering = move |request: ApiRequest| {
        if request.path == "/readyz" {
            // A name no actor has, so the node keeps no answer of it and each probe asks the bucket.
            let listed = shell.node.has_files("readyz-probe");
            return framed(&listed.map_or_else(unavailable, |_| answer(Status::Done, &[])));
        }
        let answer = shell.answer(&request);
        say(&format!("serve: {} {} {}", request.method, request.path, answer.status));
        framed(&answer)
    };
    let ready = Ready::not_yet();
    let said = (temper_api::http::busy(), framed(&temper_api::http::not_ready()));
    let listening =
        listen_from_now(&settings.listen, said, reading, answering, ready.clone()).map_err(WillNotServe::Listener)?;
    say(&format!("serve: listening on {}", settings.listen));
    // What each effect's jitter draws from: this node and this life, under what only this operator's root key says.
    let jitter = temper_host::Jitter::of_a_life(&seed, node_number, boot);
    let seam = ServeSeam(node, grants.clone(), status);
    let parts = OutsideBegins {
        apps: outside_work,
        finding,
        clock: host.deadline_clock(),
        jitter,
        held: outside::Held {
            trusted,
            api_names: settings.api_names,
            vault: vault_at,
        },
        grants,
    };
    let config = OperatorConfig {
        platform_issuer: Some(issuer),
    };
    // The node's program as it starts, the one the simulator runs on each of its nodes: its pointers, its first start,
    // its apps' grants, then its outside work and its hearing of commits.
    let program = node_program(seam, config, following, parts);
    let (reports, began) = run_here(Box::pin(program));
    for report in reports {
        match report {
            StartReport::PlatformIssuerDiffers { stored, configured } => say(&format!(
                "serve: the log's platform issuer is {}, and it stands over the configured {}",
                stored.issuer, configured.issuer
            )),
        }
    }
    began?;
    ready.open();
    STARTED.store(true, Ordering::Release);
    listening.until_it_stops().map_err(WillNotServe::Listener)
}

fn main() -> ExitCode {
    let args = arguments();
    if matches!(args.as_slice(), [only] if only == "--built-from") {
        say(&format!("serve: {}", built_from::said()));
        return ExitCode::SUCCESS;
    }
    let went = settings_of(&args).and_then(run);
    match went {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say(&format!("serve: will not serve: {}", why.said()));
            ExitCode::FAILURE
        }
    }
}

/// A node's outside work on this host (S-WORK-07): the production [`temper_host::node_task::NodeWork`] over the door
/// and the module host, each app's own. A wait of any kind gets a thread of its own, since this host's network and a
/// node's ask both hold theirs, so one slow destination delays only its own effect, a destination's deadline can end a
/// wait for it, and a module call runs beside what handlers do, under its limits (S-MODULE-09).
///
/// What it starts from is each commit this node confirms, and what it does then is ask that actor what comes next. What
/// a restart lost is in the logs, and the actor's wake-up behind pending work brings it back here (S-WORK-01).
mod outside {
    use core::future::Future;
    use core::pin::Pin;
    use std::sync::Arc;
    use std::task::Context;

    use temper_egress::authorities::Authorities;
    use temper_egress::client::Client;
    use temper_egress::door::{EgressDoor, Outcome};
    use temper_egress::effects::{DoorCall, DoorCalling};
    use temper_host::modules::{FoundApp, FoundBundles, FoundIn};
    use temper_host::node_task::{
        AskFailed, Asking, Keying, Listing, NodeSeam, OutsideWork, Running, Waiting, asks_outside, files_for_the_index,
    };
    use temper_host::status::served_on_board;
    use temper_host::{Hosted, Jitter};
    use temper_ir::kinds::door::Door;
    use temper_ir::limits::{Count, MODULE_DEADLINE_TICK, Milliseconds};
    use temper_ir::values::{Name, Value};
    use temper_kernel::keys::VaultKey;
    use temper_kernel::module_call::{ModuleEnded, RunStopped};
    use temper_kernel::platform::PlatformMachine;
    use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, ScopedMap, mint_running};
    use temper_kernel::seal::KeyBytes;
    use temper_wasm::{AppModules, DeadlineClock, ModuleDoor, ModuleHost, run_in_its_app};
    use temperd_runtime::node::{Asked, Confirmed, Node, on_a_thread, run_here};

    use super::{VaultAt, WillNotServe, as_loaded, node_failed, say, vault_of};

    type ThisNode = Node<Hosted<PlatformMachine>>;

    /// The node part of what one app's outside work needs. Each pass and each call has a clone of its own, and no two share
    /// a door.
    struct OnThisHost {
        node: ThisNode,
        doors: Vec<Door>,
        door: EgressDoor,
        modules: ModulesHere,
        /// What its jitter draws from: the root key's file, this node and this life, or the seam it was copied from.
        jitter: Jitter,
        /// What the node holds that its outside work reads, as its operator configured it.
        held: Held,
    }

    /// What a node holds that its outside work reads, as its operator configured it.
    #[derive(Clone)]
    pub struct Held {
        /// The authorities this node's https calls trust, as its operator named them.
        pub trusted: Authorities,
        /// The names this cluster's own API answers under, as its operator named them, which the door refuses on every
        /// hop (S-DOOR-07).
        pub api_names: Vec<String>,
        /// Where the node's vault is, if it keeps one.
        pub vault: Option<VaultAt>,
    }

    impl OnThisHost {
        /// It takes its authorities whole and copies nothing, so `clone` calls this and this never calls back: a copy is the
        /// caller's to make.
        fn of(node: ThisNode, doors: &[Door], modules: ModulesHere, (jitter, held): (Jitter, Held)) -> Self {
            let refused: Vec<&str> = held.api_names.iter().map(String::as_str).collect();
            Self {
                node,
                door: EgressDoor::new(Client::on_this_host(&held.trusted), doors, &refused),
                doors: doors.to_vec(),
                modules,
                jitter,
                held,
            }
        }

        /// The seam an app this node finds in its store as it runs is loaded from: no doors, and no modules yet.
        fn finding(node: ThisNode, modules: ModulesHere, made: (Jitter, Held)) -> Self {
            Self::of(node, &[], modules, made)
        }
    }

    impl Clone for OnThisHost {
        fn clone(&self) -> Self {
            Self::of(
                self.node.clone(),
                &self.doors,
                self.modules.clone(),
                (self.jitter.clone(), self.held.clone()),
            )
        }
    }

    impl NodeSeam for OnThisHost {
        fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a> {
            let (node, actor) = (self.node.clone(), actor.to_owned());
            Box::pin(on_a_thread(move || match node.ask(&actor, &body) {
                Asked::Replied(reply) => Ok(reply),
                Asked::HandlerFailed | Asked::NeverRan | Asked::MayHaveRun => Err(AskFailed),
            }))
        }

        fn after(&self, wait: Milliseconds) -> Waiting<'_> {
            Box::pin(on_a_thread(move || ThisNode::wait_ms(wait.0)))
        }

        fn mono_ms(&self) -> u64 {
            temper_host::mono_ms()
        }

        fn now_ms(&self) -> u64 {
            ThisNode::now_ms()
        }

        fn random(&self) -> u64 {
            self.jitter.random()
        }

        fn send(&self, call: DoorCall) -> DoorCalling<'_> {
            let seam = self.clone();
            Box::pin(on_a_thread(move || {
                let going: Pin<Box<dyn Future<Output = Outcome> + Send>> =
                    Box::pin(async move { call.through(&seam.door).await });
                run_here(going)
            }))
        }

        /// The node keeps the actor loaded while its outside work is pending (S-CLUSTER-06), by the engine's own pin.
        fn keep_loaded(&self, actor: &str, keep: bool) {
            self.node.keep_loaded(actor, keep);
        }

        /// A call reaches the modules of its actor's own app, or none, and fails as one that could not be made. A calling
        /// module's run goes on its thread to the end, waiting there on each door call.
        fn run_module<'a>(
            &'a self,
            actor: &'a str,
            module: &'a Name,
            input: &'a Value,
            door: ModuleDoor,
        ) -> Running<'a> {
            let going = self.modules.run(actor, module, input, door);
            Box::pin(on_a_thread(move || run_here(going)))
        }

        /// An app this node found in its store as it ran: a seam over its doors alone, with its modules as its verdict named
        /// them, loaded by this node's engine; or none, said, if what was found of a module is not what the verdict named.
        fn load_app(&self, found: &FoundApp) -> Option<Self> {
            let artefacts: Vec<_> = found.artefacts.iter().cloned().map(as_loaded).collect();
            let loaded = ModuleHost::ticking_by(&self.modules.clock)
                .map_err(|_| None)
                .and_then(|host| AppModules::load(&host, &found.ir, &artefacts).map_err(Some));
            match loaded {
                Ok(loaded) => {
                    let mut held = ScopedMap::new();
                    held.insert(&found.app, loaded);
                    let modules = ModulesHere {
                        held: Arc::new(held),
                        clock: self.modules.clock.clone(),
                        found: self.modules.found.clone(),
                    };
                    Some(Self::of(
                        self.node.clone(),
                        &found.ir.doors,
                        modules,
                        (self.jitter.clone(), self.held.clone()),
                    ))
                }
                Err(Some(refused)) => {
                    say(&format!(
                        "serve: {} holds no sound artefact of module {}, so {} has no outside work here",
                        found.bundle,
                        refused.module.as_str(),
                        found.prefix
                    ));
                    None
                }
                Err(None) => {
                    say(&format!(
                        "serve: no module engine for {}, so it has no outside work here",
                        found.prefix
                    ));
                    None
                }
            }
        }

        fn app_of(&self, actor: &str) -> Option<ScopeHandle<AppScope>> {
            match mint_running(actor) {
                Ok(RunningScope::Actor(running)) => Some(running.app()),
                Ok(RunningScope::PlatformLog(_)) | Err(_) => None,
            }
        }

        fn found_bundle(&self, app: &ScopeHandle<AppScope>) -> Option<String> {
            self.modules.found.as_ref()?.bundle_of(app)
        }

        /// The node's store listed on a thread of its own, as each of this host's asks holds its thread until done.
        fn files_for_the_index<'a>(&'a self, start: &'a str) -> Listing<'a> {
            let (node, start) = (self.node.clone(), start.to_owned());
            Box::pin(on_a_thread(move || files_for_the_index(&node, &start)))
        }

        /// A vault of the node's own store reads the value off it, on a thread of its own, as each of this host's calls
        /// holds its thread until done; a read draws nothing, so node and life name no draw. A node started with no
        /// `--vault-store` keeps no vault, and holds no value.
        fn read_key<'a>(&'a self, key: &'a VaultKey, version: u64, call: DoorCall) -> Keying<'a> {
            let (held, key) = (self.held.clone(), key.clone());
            Box::pin(on_a_thread(move || {
                let vault = vault_of(held.vault.as_ref(), (0, 0), &held.trusted).ok().flatten();
                let Some(vault) = vault else { return Some(call) };
                run_here(Box::pin(async move { vault.key(&key, version, call).await }))
            }))
        }
    }

    /// Every app's modules on this node, each reached only through its app's handle.
    #[derive(Clone)]
    struct ModulesHere {
        held: Arc<ScopedMap<AppModules>>,
        /// The clock the modules of an app found as the node runs stop at their deadlines by, as the started ones' do.
        clock: DeadlineClock,
        /// What this life of the node found in its store, by each app's handle, if it reads a store.
        found: Option<FoundBundles>,
    }

    impl ModulesHere {
        /// A call of a module of this actor's own app, or of none, which fails as a call that could not be made.
        fn run(&self, actor: &str, module: &Name, input: &Value, door: ModuleDoor) -> Ran {
            let (here, running) = (self.clone(), mint_running(actor));
            let (module, input) = (module.clone(), input.clone());
            Box::pin(async move { run_in_its_app(&here.held, running, &module, &input, door).await })
        }
    }

    /// A module call or a calling module's run under way, which owns all it reads.
    type Ran = Pin<Box<dyn Future<Output = Result<(ModuleEnded, Count), RunStopped>> + Send>>;

    /// What this node's outside work holds of one app: its key prefix and handle, its doors and its modules.
    pub struct AppHeld {
        pub prefix: String,
        pub app: ScopeHandle<AppScope>,
        pub doors: Vec<Door>,
        pub modules: AppModules,
    }

    /// Starts this node's outside work: each app here, the clock its module calls' deadlines count, a seed of jitter with
    /// the authorities its https calls trust and this cluster's own API names, and what else hears of each commit, since a
    /// node tells one reader. An app that declares no destination and no module can ask nothing, so its commits cost
    /// nothing here.
    pub fn start(
        node: &ThisNode,
        (apps, finding): (Vec<AppHeld>, Option<(FoundBundles, FoundIn)>),
        clock: DeadlineClock,
        (seed, keeps): (KeyBytes, &Held),
        mut hear_commit: impl FnMut(&Confirmed) + Send + 'static,
    ) -> Result<(), WillNotServe> {
        // What each app's bundle declares of its doors is copied whole, and nothing here writes one (S-EVOLVE-08).
        let asking: Vec<(String, Vec<Door>)> = apps
            .iter()
            .filter(|app| asks_outside(&app.doors, !app.modules.is_empty()))
            .map(|app| (app.prefix.clone(), app.doors.clone()))
            .collect();
        let mut held = ScopedMap::new();
        for app in apps {
            held.insert(&app.app, app.modules);
        }
        let (found, found_in) = finding.map_or((None, None), |(found, found_in)| (Some(found), Some(found_in)));
        // Each app's index is caught up from its records' logs by passes the node holding it makes, over every app this
        // node serves, doors or not, over a seam that loads no app's modules (temper_host::node_task::OutsideWork::serves
        // and ::heard, DST findings 238).
        let passing = OnThisHost::finding(
            node.clone(),
            ModulesHere {
                held: Arc::new(ScopedMap::new()),
                clock: clock.clone(),
                found: found.clone(),
            },
            (Jitter::from_seed(seed), keeps.clone()),
        );
        let modules = ModulesHere {
            held: Arc::new(held),
            clock: clock.clone(),
            found: found.clone(),
        };
        let mut works = OutsideWork::new(asking.into_iter().map(|(prefix, doors)| {
            let made = (Jitter::from_seed(seed), keeps.clone());
            (prefix, OnThisHost::of(node.clone(), &doors, modules.clone(), made))
        }))
        .passing_over(passing);
        // An app this node finds in its store as it runs has its outside work here too, by the node's program's rule
        // (temper_host::node_task::OutsideWork, DST findings 184), over a seam this one loads for it.
        if let Some(found_in) = found_in {
            let none = ModulesHere {
                held: Arc::new(ScopedMap::new()),
                clock: clock.clone(),
                found,
            };
            let seam = OnThisHost::finding(node.clone(), none, (Jitter::from_seed(seed), keeps.clone()));
            works = works.finding_others_by(found_in, seam);
        }
        // A module call stops at its deadline only if this goes on (S-MODULE-09). It never ends, and dies with the process.
        let mut ticking: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(on_a_thread(move || {
            loop {
                ThisNode::wait_ms(MODULE_DEADLINE_TICK.value().0);
                clock.tick();
            }
        }));
        let serving = node.clone();
        node.run_off_handlers(move |commit: Option<Confirmed>, turn: &mut Context<'_>| {
            let _started = ticking.as_mut().poll(turn).is_ready();
            works.serves(served_on_board(&serving.board_rows()).into_iter().map(|app| app.actors));
            if let Some(commit) = commit {
                hear_commit(&commit);
                works.heard(&commit.actor, commit.epoch);
            }
            works.turn(turn);
        })
        .map_err(node_failed("running off its handlers"))
    }
}

/// Everything `--app` does, here alone, so that removing it is deleting this module and its flag (decision 193 (c)): a
/// boot-time load of the bundle a verdict names, which writes nothing to the log, and no app source, since what it names
/// is a verdict, not a bundle's bytes for the install checks (decision 190).
mod startup {
    use temper_api::Api;
    use temper_host::grants::NodeGrants;
    use temper_io::{read_text, say};
    use temper_ir::encoding::from_ir_bytes;
    use temper_ir::kinds::App;
    use temper_ir::limits::{DepthLeft, RECURSION};
    use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
    use temper_kernel::admitted::{Load, decide_load};
    use temper_kernel::commit::Serving;
    use temper_kernel::control::CONTROL_ACTOR;
    use temper_kernel::scope::{AppScope, RunningScope, Scoped, ScopedMap, mint_running};
    use temper_kernel::served::{HeldBundle, NodeBundles};
    use temper_wasm::{AppModules, ModuleHost, NamedArtefact};
    use temperd_runtime::node::file_under;

    use super::outside::AppHeld;
    use super::{StatedFires, WillNotServe, as_loaded, modules, verdicts_on};

    /// One app this node is told to serve.
    #[derive(Clone, Debug)]
    pub struct NamedApp {
        /// What its handle says every name of it starts with.
        pub prefix: String,
        /// The hash of the bundle it serves, which every verdict on that bundle names.
        pub bundle: String,
        /// Where admission journaled its verdicts on this bundle.
        pub verdicts: String,
    }

    /// Where the operator said an app it named keeps its verdicts, under that app's scope.
    pub struct VerdictsAt(pub String);

    impl Scoped for VerdictsAt {
        type Scope = AppScope;
    }

    /// The apps the operator's command line names, which this node holds from its start.
    #[derive(Clone, Debug, Default)]
    pub struct StartedWith {
        apps: Vec<NamedApp>,
    }

    impl StartedWith {
        pub fn name(&mut self, app: NamedApp) {
            self.apps.push(app);
        }

        /// Whether the command line names this app, by its key prefix.
        pub fn names(&self, prefix: &str) -> bool {
            self.apps.iter().any(|app| app.prefix == prefix)
        }

        /// Where the operator said each app it named keeps its verdicts, under that app's scope: what the runtime would call
        /// its control actor is what the one door mints from, as for its bundle.
        pub fn verdicts_by_app(&self) -> Result<ScopedMap<VerdictsAt>, WillNotServe> {
            let mut by_app = ScopedMap::new();
            for app in &self.apps {
                let RunningScope::Actor(control) = mint_running(&format!("{}{CONTROL_ACTOR}", app.prefix))
                    .map_err(|_| WillNotServe::Malformed("--app names no app's key prefix"))?
                else {
                    return Err(WillNotServe::Malformed("--app names a platform log"));
                };
                by_app.insert(&control.app(), VerdictsAt(app.verdicts.clone()));
            }
            Ok(by_app)
        }

        /// The bundles this node starts with. An app is named by the operator's command line, and no request or record
        /// picks its scope: what the runtime would call its control actor is what the one door mints from.
        pub fn bundles(
            &self,
            overdue_fires: &[StatedFires],
            api: &mut Api,
            (host, grants): (&ModuleHost, &mut NodeGrants),
        ) -> Result<(NodeBundles, Vec<AppHeld>), WillNotServe> {
            let mut bundles = NodeBundles::default();
            let mut outside_work = Vec::new();
            for app in &self.apps {
                let RunningScope::Actor(control) = mint_running(&format!("{}{CONTROL_ACTOR}", app.prefix))
                    .map_err(|_| WillNotServe::Malformed("--app names no app's key prefix"))?
                else {
                    return Err(WillNotServe::Malformed("--app names a platform log"));
                };
                for stated in overdue_fires.iter().filter(|stated| stated.prefix == app.prefix) {
                    bundles.state_overdue(&control.app(), stated.stated()?);
                }
                let Some(verdict) = verdict_to_serve(app)? else {
                    continue;
                };
                let stored = verdict.stored.clone().unwrap_or_default();
                let serving = Serving {
                    bundle: app.bundle.clone(),
                    control_position: 0,
                };
                let held = grants.hold(&control.app(), HeldBundle::of_stored(&stored, serving.clone()));
                bundles.hold(&control.app(), held);
                // Its generated API comes from the same bytes through the same decoder. Bytes that don't read fail the
                // app's actors alone, by the line above, and describe nothing.
                if let Ok(decoded) = from_ir_bytes::<App>(&stored, DepthLeft::of(RECURSION)) {
                    match AppModules::load(host, &decoded, &artefacts_named(app, &verdict)?) {
                        Ok(modules) => outside_work.push(AppHeld {
                            prefix: app.prefix.clone(),
                            app: control.app(),
                            doors: decoded.doors.clone(),
                            modules,
                        }),
                        // What it found of a module is not what the verdict named, so this app's actors fail alone,
                        // typed (C-15).
                        Err(refused) => {
                            say(&format!(
                                "serve: {} holds no sound artefact of module {}, so it serves {} nothing",
                                app.bundle,
                                refused.module.as_str(),
                                app.prefix
                            ));
                            bundles.hold(&control.app(), HeldBundle::modules_refused(serving));
                        }
                    }
                    api.hold(&app.bundle, decoded, Some(verdict));
                }
                say(&format!(
                    "serve: {} serves {}, as a verdict holds it",
                    app.prefix, app.bundle
                ));
            }
            Ok((bundles, outside_work))
        }
    }

    /// The verdict that lets this node load an app and holds what it serves, if one does (C-15, S-EVOLVE-08).
    fn verdict_to_serve(app: &NamedApp) -> Result<Option<VerdictRecord>, WillNotServe> {
        let records = verdicts_on(&app.bundle, &app.verdicts)?;
        let Load::Serve { under, .. } = decide_load(&app.bundle, &THIS_RELEASE, &records) else {
            say(&format!(
                "serve: no verdict lets this node load {}, so it serves {} nothing",
                app.bundle, app.prefix
            ));
            return Ok(None);
        };
        let verdict = records
            .into_iter()
            .find(|record| record.key == under && record.stored.is_some());
        if verdict.is_none() {
            say(&format!(
                "serve: the verdict that lets this node load {} holds nothing to serve, so it serves {} nothing",
                app.bundle, app.prefix
            ));
        }
        Ok(verdict)
    }

    /// What this verdict names of each of an app's modules: its hash, and what is held under that name beside the
    /// verdicts, as hex, since this program reads text. A file that is not there is no artefact, and what names it is
    /// what refuses.
    fn artefacts_named(app: &NamedApp, verdict: &VerdictRecord) -> Result<Vec<NamedArtefact>, WillNotServe> {
        let read_file = |file: &str| {
            read_text(&file_under(&app.verdicts, &[file]))
                .ok()
                .map(String::into_bytes)
        };
        let named = modules::artefacts_named(&verdict.modules, read_file)
            .map_err(|_| WillNotServe::Malformed("a verdict's module line says no module"))?;
        Ok(named.into_iter().map(as_loaded).collect())
    }
}
