//! `temper-serve`: one production node on an S3 bucket and a local disk, answering the routes over plain HTTP.
//!
//! It starts as `temper-serve --node <number> --listen <address> --bucket-endpoint <url> --bucket <name>
//! --bucket-keys <file> --data <directory> --root-key <file> --platform-issuer <file> --messaging <address>
//! --node-authority <file> --node-certificate <file> --node-key <file>`, with `--stores <directory>`, `--stores-bucket <url>`,
//! `--stores-bucket-keys <file>`,
//! `--vault-store <url>`, `--vault-store-keys <file>`, `--egress-authorities <file>`, `--kernel-commit <hex>`, `--moves <file>`, any number of `--api-name <host>` and
//! any number of `--app <app's key prefix> <bundle's hash> <verdicts directory>` if told.
//!
//! It decides nothing: [`temper_api`] says what a request asks, the node's actors say what comes of it, and a verdict
//! only admission wrote says what this node loads and holds it (C-15), as the IR's canonical bytes, so nothing here reads
//! a skin (S-EVOLVE-08). A node learns an app while it runs: admission writes to the app's own store, under `--stores` by
//! the app's key prefix (decision 82), a deploy names what is there, and this node takes up its app's pointer on a thread
//! of its own (S-VERIFY-02, S-EVOLVE-03, [`temper_host::pointers`]). `--app` starts it holding one bundle already.
//! What is thin here is in `docs/NOT-WIRED.md` and `docs/FIRST-RUN.md`. It says what it was built from (C-13) as it starts,
//! and `temper-serve --built-from` says only that. `temper-serve prune-old-epochs` serves nothing: it sweeps the bucket's
//! old epochs once ([`prune_old_epochs`]).

use core::future::Future;
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use temper_api::http::{
    BodyFraming, CONTINUE_100, ChunkStep, ChunkedDecoder, HeadFraming, Probe, StreamHead, frame_head, framed,
    framed_for, probe_of,
};
use temper_api::refusal::{Status, answer, unavailable};
use temper_api::shell::{self, AskEnded, ShellsNode};
use temper_api::{
    Admitting, Api, ApiAnswer, ApiRequest, AskedFor, BrowserOrigin, FileOpened, HookCheck, NodeHeard, StatusHeard,
    StatusMoved, UploadRead, newly_served,
};
use temper_egress::authorities::Authorities;
use temper_egress::client::{Client, OutsideConnections};
use temper_egress::cluster_api::host_alone;
use temper_egress::effects::{EgressCall, TRACEPARENT_HEADER as TRACEPARENT};
use temper_egress::egress::{Egress, Outcome};
use temper_egress::secret::inbound::{self, Delivery};
use temper_egress::sign::StoreKeys;
use temper_egress::stores::{AdmittedStores, StoreUnread};
use temper_egress::telemetry::TelemetryWriter;
use temper_egress::vault::{FileOnStore, FileParts, Vault};
use temper_host::grants::{NodeGrants, heard_within_the_window};
use temper_host::intercept::{adopt_grants, handle_request};
use temper_host::modules::{
    self, ActiveModules, BesideABundle, BundleOutcome, FoundBundles, FoundIn, ModulesStore, NamedBytes, StoreBundles,
};
use temper_host::node_io::{Going, InterceptIo, NodeIo, OutsideIo};
use temper_host::node_task::{TakenUp, apps_served_here, files_for_named_index, files_for_the_index, index_of};
use temper_host::outside::{self, OutsideBegins, outside_work};
use temper_host::pointers::{
    FactsOf, NodeWork, PointerTurns, StoreRead, StoreReadAnswer, board_key, waits_for_grants, wanted_by_a_wait,
};
use temper_host::program::{ProgramSeam, node_program};
use temper_host::start::{StartSaid, StartWork, Starting};
use temper_host::status::{kernel_commit, node_report};
use temper_host::status::{placed, served_on_board, start_ended};
use temper_host::told::{ToldStep, WakeTimes};
use temper_host::{BundleStore, Given, Hosted, VaultDraws};
use temper_io::listen::{BodyConn, IncomingRequest, Ready, StreamReading, Tail, listen_streaming_from_now};
use temper_io::spool::{UPLOAD_SPOOL_DIR, UploadSpool, clean_upload_spool};
use temper_io::{ExitCode, IoFailure, Lines, SimulationProgram, arguments, cpus_here, files_in, read_text, say};
use temper_ir::built_from;
use temper_ir::bundle::SOURCE_BUNDLE_FILE;
use temper_ir::hash::{Hash, Sha256, sha256};
use temper_ir::kinds::App;
use temper_ir::kinds::integration::Integration;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::limits::{
    ACTOR_DATABASE, BUCKET_CONNECTIONS, Bytes, Caps, Count, GRANTS_ASK_AHEAD, Milliseconds, NODE_OWN_FILES,
    OUTSIDE_CONNECTIONS_AT_ONCE, REQUEST_READ_WITHIN, REQUESTS_AT_ONCE, SIMULATION_RUNS_WITHIN, SIZE_TOLD_IN_PARTS,
    STATEMENT_FILE_SIZE, STATUS_WAIT_HELD, UPLOAD_LEAST_PROGRESS, WAKE_SCAN_EVERY,
};
use temper_ir::values::{Blob, Name, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VERDICT_FILE_ENDING, VerdictRecord};
use temper_ir::views::{Shown, View, ViewWriter};
use temper_kernel::NodeRow;
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::caller::NodeClaims;
use temper_kernel::commit::MoveReply;
use temper_kernel::commit::index::StoredAt;
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::keys::{KeyId, KeyTable, RootKey, VaultKey};
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::overdue::StatedOverdue;
use temper_kernel::platform::{CLUSTER_LOG, PlatformMachine};
use temper_kernel::scope::{
    ActorScope, AppScope, InputError, RunningScope, ScopeHandle, Scoped, ScopedMap, mint_running,
};
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce};
use temper_kernel::served::{share_app, share_bundle, table_of_stored};
use temper_kernel::start::{
    BundleUnreadable, ConfiguredIssuer, OperatorConfig, StartEnded, StartReport, StoreSaid, actor_report,
};
use temper_kernel::status::{ActorReport, AppServed, KernelCommit, MissesHeard, NodeReport, OlderLife, Placed};
use temper_load::loader::{VerifiedSourceError, load_verified_source};
use temper_wasm::{ModuleHost, NamedArtefact};
use temperd_runtime::node::{
    Asked, Confirmed, FailedAs, Latest, Node, NodeMessaging, NodeSettings, Pages, StartHeard, file_under, on_a_thread,
    run_here,
};
use temperd_runtime::old_epochs::{Sweeping, sweep};
use temperd_runtime::{PeerTransport, RuntimeFeatures, Vacuum, store_choice::StoreChoice};
use temperd_s3::{Bucket, PlainSettings};

use crate::startup::{NamedApp, StartedWith, VerdictsAt};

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
    /// Another process of this node holds its data directory's lock, so it may still sign.
    AnotherProcess,
    /// The sweep of old epochs stopped, with what it had done and where to start again.
    Sweep(String),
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
            Self::AnotherProcess => String::from("another process of this node holds its data directory's lock"),
            Self::Sweep(why) => format!("the sweep stopped: {why}"),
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
    store: Option<String>,
    postgres_url_file: Option<String>,
    features: RuntimeFeatures,
    data: String,
    root_key: String,
    platform_issuer: String,
    messaging: String,
    node_authority: String,
    node_certificate: String,
    node_key: String,
    /// Where admission keeps each app's store, by the app's key prefix.
    stores: Option<String>,
    /// The bucket that holds each app's store as `--stores` does, path-style (`https://<host>/<bucket>`), read for a
    /// bundle this disk holds no directory of (C-15).
    stores_bucket: Option<String>,
    /// The stores bucket's keys, the access key on one line and the secret on the next. Keys that only read do.
    stores_bucket_keys: Option<String>,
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
    /// The file each move this node's actors commit is added to, one OTLP JSON line each, for the operator's collector to
    /// read and send on (S-OBSERVE-03). A node told of none tells no one.
    moves: Option<String>,
    /// The names this cluster's own API answers under, as the operator names them, each a host as the client's one parse
    /// reads it. The egress adapter refuses an app's call to any of them on every hop (S-DOOR-07): reading or changing another app
    /// is a message to it (S-WORK-06).
    api_names: Vec<String>,
    /// Browser origins statically allowed to issue CORS preflight and `PUT /$value` uploads on this node (S-DOOR-06).
    allow_origins: Vec<BrowserOrigin>,
    started_with: StartedWith,
    overdue_fires: Vec<StatedFires>,
}

/// One browser origin statically allowed for upload CORS (`--allow-origin <scheme>://<host>[:<port>]`, S-DOOR-06).
fn allow_origin_of(raw: &str) -> Result<BrowserOrigin, WillNotServe> {
    BrowserOrigin::parse(raw).ok_or(WillNotServe::Usage(
        "--allow-origin takes a strict http(s)://host[:port] origin with no wildcard, null, userinfo, path, query, or fragment",
    ))
}

/// One name this cluster's API answers under, as the ingress compares it: a host as the client's one parse reads it, and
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
            "--store" => settings.store = Some(next("--store takes s3 or postgres")?),
            "--postgres-url-file" => settings.postgres_url_file = Some(next("--postgres-url-file takes a file")?),
            "--peer-plaintext" => settings.features.peer_transport = PeerTransport::Plaintext,
            "--incremental-vacuum" => settings.features.vacuum = Vacuum::Incremental,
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
            "--stores-bucket" => settings.stores_bucket = Some(next("--stores-bucket takes a URL")?),
            "--stores-bucket-keys" => settings.stores_bucket_keys = Some(next("--stores-bucket-keys takes a file")?),
            "--vault-store" => settings.vault_store = Some(next("--vault-store takes a URL")?),
            "--vault-store-keys" => settings.vault_store_keys = Some(next("--vault-store-keys takes a file")?),
            "--egress-authorities" => settings.egress_authorities = Some(next("--egress-authorities takes a file")?),
            "--kernel-commit" => settings.kernel_commit = Some(next("--kernel-commit takes a commit in hex")?),
            "--moves" => settings.moves = Some(next("--moves takes a file")?),
            "--api-name" => settings
                .api_names
                .push(api_name_of(&next("--api-name takes a host's name")?)?),
            "--allow-origin" => settings
                .allow_origins
                .push(allow_origin_of(&next("--allow-origin takes a browser origin")?)?),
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
        &settings.bucket,
        &settings.data,
        &settings.root_key,
        &settings.platform_issuer,
        &settings.messaging,
    ];
    if told.iter().any(|setting| setting.is_empty()) {
        return Err(WillNotServe::Usage(
            "--node, --listen, --bucket, --data, --root-key, --platform-issuer and --messaging are required",
        ));
    }
    if settings.stores_bucket.is_some() && settings.stores.is_none() {
        return Err(WillNotServe::Usage(
            "--stores-bucket holds stores beside --stores, which it needs",
        ));
    }
    match settings.store.as_deref() {
        None | Some("s3")
            if settings.postgres_url_file.is_none()
                && !settings.bucket_endpoint.is_empty()
                && !settings.bucket_keys.is_empty() => {}
        Some("postgres")
            if settings.postgres_url_file.as_ref().is_some_and(|p| !p.is_empty())
                && settings.bucket_endpoint.is_empty()
                && settings.bucket_keys.is_empty() => {}
        _ => {
            return Err(WillNotServe::Usage(
                "supply --bucket-endpoint and --bucket-keys for S3, or --store postgres and --postgres-url-file",
            ));
        }
    }
    let tls = [&settings.node_authority, &settings.node_certificate, &settings.node_key];
    match settings.features.peer_transport {
        PeerTransport::MutualTls if tls.iter().any(|path| path.is_empty()) => {
            return Err(WillNotServe::Usage(
                "mutual TLS requires --node-authority, --node-certificate and --node-key",
            ));
        }
        PeerTransport::Plaintext if tls.iter().any(|path| !path.is_empty()) => {
            return Err(WillNotServe::Usage("--peer-plaintext conflicts with node TLS files"));
        }
        PeerTransport::MutualTls | PeerTransport::Plaintext => {}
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
    match files_in(directory) {
        Ok(paths) => verdicts_at(bundle, paths),
        Err(failure) if failure.is_not_found() => Ok(Vec::new()),
        Err(failure) => Err(WillNotServe::File("a directory of verdicts", failure)),
    }
}

/// The verdicts on this bundle among these files on this disk.
fn verdicts_at(bundle: &str, paths: Vec<String>) -> Result<Vec<VerdictRecord>, WillNotServe> {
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

/// The bucket this node reads an app's store from for a bundle its disk holds no directory of (C-15, S-DOOR-01), if its
/// operator named one. It is set once as the node starts, before any store is read.
static STORES_BUCKET: OnceLock<AdmittedStores> = OnceLock::new();

/// Where this node reads one bundle's store: its directory under `--stores` when this disk holds it, or else the same
/// path in the stores bucket, or nowhere. One bundle's files are read from one place.
enum HeldIn {
    Disk(String),
    Bucket(&'static AdmittedStores, String),
    Nowhere,
}

fn held_in(stores: &str, prefix: &str, bundle: &str) -> Result<HeldIn, IoFailure> {
    let directory = verdicts_of(stores, prefix, bundle);
    match (files_in(&directory), STORES_BUCKET.get()) {
        (Ok(_), _) => Ok(HeldIn::Disk(directory)),
        (Err(failure), Some(bucket)) if failure.is_not_found() => {
            Ok(HeldIn::Bucket(bucket, format!("{prefix}/{bundle}")))
        }
        (Err(failure), None) if failure.is_not_found() => Ok(HeldIn::Nowhere),
        (Err(failure), _) => Err(failure),
    }
}

/// Says that the stores bucket did not answer a read, which reads as nothing there yet.
fn bucket_unread(object: &str, why: StoreUnread) {
    say(&format!(
        "serve: the stores bucket did not answer a read of {object}: {why:?}"
    ));
}

/// The verdicts one bundle's store holds on it, wherever this node reads that store; none if it can't be read.
fn verdicts_in_store(stores: &str, prefix: &str, bundle: &str) -> Option<Vec<VerdictRecord>> {
    match held_in(stores, prefix, bundle).ok()? {
        HeldIn::Disk(directory) => verdicts_on(bundle, &directory).ok(),
        HeldIn::Nowhere => Some(Vec::new()),
        HeldIn::Bucket(bucket, directory) => {
            let names = temper_io::listen::on_this_thread(bucket.names_in(&directory));
            let names = names.map_err(|why| bucket_unread(&directory, why)).ok()?;
            let mut files = Vec::new();
            for name in names.into_iter().filter(|name| name.ends_with(VERDICT_FILE_ENDING)) {
                let object = format!("{directory}/{name}");
                let read = temper_io::listen::on_this_thread(bucket.file(&object));
                // A verdict listed and then not read whole as text fails the read, as one on disk does, so a
                // refusal that can't be read never leaves an older admitting verdict to be served.
                let text = read.and_then(|bytes| bytes.ok_or(StoreUnread::Misread));
                let text = text.and_then(|bytes| String::from_utf8(bytes).map_err(|_| StoreUnread::Misread));
                files.push((name, text.map_err(|why| bucket_unread(&object, why)).ok()?));
            }
            Some(verdicts_among(bundle, &files))
        }
    }
}

/// A file one bundle's store can't give: there, but unreadable or no text.
struct Unreadable;

/// A file one bundle's store holds, by its name there, wherever this node reads that store: none when the store holds
/// no such file.
fn store_file(stores: &str, prefix: &str, bundle: &str, file: &str) -> Result<Option<String>, Unreadable> {
    match held_in(stores, prefix, bundle).map_err(|_| Unreadable)? {
        HeldIn::Disk(directory) => match read_text(&file_under(&directory, &[file])) {
            Ok(text) => Ok(Some(text)),
            Err(failure) if failure.kind == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(Unreadable),
        },
        HeldIn::Nowhere => Ok(None),
        HeldIn::Bucket(bucket, directory) => {
            let object = format!("{directory}/{file}");
            match temper_io::listen::on_this_thread(bucket.file(&object)) {
                Ok(Some(bytes)) => String::from_utf8(bytes).map(Some).map_err(|_| Unreadable),
                Ok(None) => Ok(None),
                Err(why) => {
                    bucket_unread(&object, why);
                    Err(Unreadable)
                }
            }
        }
    }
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
    let records = verdicts_in_store(stores, prefix, bundle)?;
    serving_verdict(bundle, &THIS_RELEASE, records)
}

/// What a node's bundle store reads, for a bundle this node was not started with.
fn stored_in(stores: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    verdict_in(stores, &app.app_key_prefix(), bundle)?.stored
}

/// Loads an admitted bundle's `App` from `dir`: prefers verified `source.bundle` through `temper-load` (failing closed
/// if present and invalid/mismatched), falling back to legacy `verdict.stored` only when `source.bundle` is absent
/// during the Wave 1 transition (S-IR-01, S-EVOLVE-08). Returns the verified `source.bundle` text alongside `App` so
/// callers reuse the single read instead of re-reading from disk.
fn load_app_from_dir(
    bundle: &str,
    verdict: &VerdictRecord,
    dir: &str,
) -> Result<(App, Option<String>), BundleUnreadable> {
    let source_path = file_under(dir, &[SOURCE_BUNDLE_FILE]);
    match read_text(&source_path) {
        Ok(source_text) => {
            let app = load_verified_source(bundle, source_text.as_bytes()).map_err(|why| did_not_load(bundle, &why))?;
            Ok((app, Some(source_text)))
        }
        Err(failure) if failure.kind == std::io::ErrorKind::NotFound => {
            let stored = verdict.stored.as_deref().ok_or(BundleUnreadable::Malformed)?;
            table_of_stored(stored).map(|table| (table.app().clone(), None))
        }
        Err(_) => Err(BundleUnreadable::Malformed),
    }
}

/// Says why an admitted bundle's source did not load, which a node would otherwise report only as malformed.
fn did_not_load(bundle: &str, why: &VerifiedSourceError) -> BundleUnreadable {
    say(&format!("serve: bundle {bundle} did not load: {why:?}"));
    BundleUnreadable::Malformed
}

/// Loads one bundle and its serving verdict from `--stores` once so its table and verdict are cached together:
/// prefers verified `source.bundle` via `temper-load`, falling back to legacy `verdict.stored` when absent.
fn load_from_stores(store: &BundleStore, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<BundleOutcome> {
    let prefix = app.app_key_prefix();
    let verdict = verdict_in(&store.at, &prefix, bundle)?;
    match store_file(&store.at, &prefix, bundle, SOURCE_BUNDLE_FILE) {
        Ok(Some(source_text)) => Some(
            load_verified_source(bundle, source_text.as_bytes())
                .map_err(|why| did_not_load(bundle, &why))
                .map(|loaded| share_app(loaded, Some(verdict))),
        ),
        Ok(None) => {
            let stored = verdict.stored.as_ref()?;
            Some(table_of_stored(stored).map(|table| share_bundle(table, Some(verdict))))
        }
        Err(Unreadable) => Some(Err(BundleUnreadable::Malformed)),
    }
}

/// The app scope handle for an app's actor key prefix, via its control actor's runtime name.
fn app_of_actors(actors: &str) -> Option<ScopeHandle<AppScope>> {
    actor_of(&format!("{actors}{CONTROL_ACTOR}")).map(|actor| actor.app())
}

/// The module lines of the verdict that lets this node load a bundle it was not started with.
fn modules_in(stores: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<String>> {
    Some(verdict_in(stores, &app.app_key_prefix(), bundle)?.modules)
}

/// A file admission wrote beside the verdicts on a bundle this node was not started with, by its name there.
/// Returns `None` only when the file does not exist (`NotFound`); any non-UTF-8 or I/O error returns an invalid-UTF-8
/// sentinel (`vec![0xff]`) so callers fail closed instead of mistaking a corrupt file for absent.
fn artefact_in(stores: &str, app: &ScopeHandle<AppScope>, beside: &BesideABundle) -> Option<Vec<u8>> {
    match store_file(stores, &app.app_key_prefix(), &beside.bundle, &beside.file) {
        Ok(Some(text)) => Some(text.into_bytes()),
        Ok(None) => None,
        Err(Unreadable) => Some(vec![0xff]),
    }
}

/// What a machine left wanting of its app's grants, asked something with none adopted (DST-FINDINGS 161), looked at a
/// turn at a time on a loop of its own: an app this node found as it ran among them, looked for among the actors it
/// holds and the starts its board says wait for their grants, each by the runtime's own name. Each is asked once for
/// each time it was found so, never on a clock alone, and at most one ask a mark sends is out for an app at a time, the
/// egress's own asks apart. Each ask goes on
/// a thread of its own, so an app whose control actor doesn't answer holds back no other app's ask, start or pointer
/// work (S-TENANT-05).
fn keep_asking_what_is_wanted(io: &ServeIo, grants: &NodeGrants) -> Result<(), WillNotServe> {
    let (grants, io) = (grants.clone(), io.clone());
    io.node
        .clone()
        .keep_running(PointerTurns::every_ms(), move |node| {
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
                let (asking, following) = (io.clone(), grants.clone());
                // Its first look starts its thread, and what is dropped then runs on to its end (`on_a_thread`).
                let mut on_its_own = Box::pin(on_a_thread(move || {
                    temper_io::listen::on_this_thread(adopt_grants(&asking, &following, &ask, false));
                }));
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
fn hear_grants(io: &ServeIo, grants: NodeGrants) -> impl FnMut(&Confirmed) + Send + 'static {
    let on_this_node = io.clone();
    move |commit: &Confirmed| {
        let Ok(running) = mint_running(&commit.actor) else {
            return;
        };
        for ask in grants.on_commit(&running) {
            let (asking, following) = (on_this_node.clone(), grants.clone());
            // Run on its own thread (as `keep_asking_what_is_wanted` does) so a slow control actor never stalls
            // `node-work`'s commit hearing, status wakeups, or outside work.
            let mut on_its_own = Box::pin(on_a_thread(move || {
                temper_io::listen::on_this_thread(adopt_grants(&asking, &following, &ask, false));
            }));
            let _started = on_its_own
                .as_mut()
                .poll(&mut core::task::Context::from_waker(core::task::Waker::noop()));
        }
    }
}

/// How the pointer turns look at an older life for one app, kept under that app's scope.
#[derive(Clone, Copy)]
struct AppOlderLife(OlderLife);

impl Scoped for AppOlderLife {
    type Scope = AppScope;
}

/// Where this node's starts, unloads, commits and adoptions are told (`temper_api::StatusHeard`: recent moves,
/// and how many), and where a held status wait sleeps until one may have moved what it reads (S-WORK-04): nothing wakes
/// it while nothing does: each wait sleeps on the `Ready` beside what was heard when it looked, which the next tell opens.
#[derive(Default)]
struct StatusHearing {
    heard: Latest<(StatusHeard, Ready)>,
    /// How the pointer turns look at an older life for each app, as the latest turn left it, for a status to say.
    older_lives: Latest<ScopedMap<AppOlderLife>>,
}

impl StatusHearing {
    fn tell(&self, moved: StatusMoved) {
        let woken = self.heard.with(|(heard, waiting)| {
            heard.tell(moved);
            core::mem::take(waiting)
        });
        woken.open();
    }

    fn count(&self) -> u64 {
        self.heard.with(|(heard, _)| heard.count())
    }

    /// Holds until something heard since `since` (or from now on if none) may have moved this wait, or until the
    /// longest a wait is held. What `begun` does comes once the wait has counted what was heard before it, so whatever
    /// it moves is heard after.
    fn hold_until(&self, since: Option<u64>, moved: &dyn Fn(&NodeHeard<'_>) -> bool, begun: impl FnOnce()) {
        let Milliseconds(longest) = STATUS_WAIT_HELD.value();
        let now_ms = Node::<Hosted<PlatformMachine>>::now_ms;
        let until = now_ms().saturating_add(longest);
        let mut looked = since.unwrap_or_else(|| self.count());
        begun();
        while let Some(waiting) = self.heard.with(|(heard, waiting)| {
            looked = heard.still_holds(looked, moved)?;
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
        FailedAs::DiskRefused | FailedAs::AtItsCap => StoreSaid::DiskRefused,
        FailedAs::Other => StoreSaid::Other,
    }
}

/// How the latest start of one actor ended on this node, and what its commits have missed over all its starts here, a new
/// start keeping it, kept under that actor's own scope (S-TENANT-01, S-CLUSTER-07).
struct ActorEnded(StartEnded, MissesHeard);

impl Scoped for ActorEnded {
    type Scope = ActorScope;
}

/// How the latest start of each actor here ended, each under its own scope.
type StartsHere = Latest<ScopedMap<ActorEnded>>;

/// What a commit this node confirmed missed: a line of its log for each, and its actor's count and latest for its status
/// (S-CLUSTER-07). A platform log's commit keeps no checkpoint, so misses none, and a status names apps alone.
fn hear_misses(starts: &StartsHere, trims: &mut temper_host::told::TrimsHeard, commit: &Confirmed) {
    let Some(actor) = actor_of(&commit.actor) else {
        return;
    };
    starts.with(|kept| {
        let mut unstarted = MissesHeard::default();
        let heard = kept.get_mut(&actor).map_or(&mut unstarted, |ended| &mut ended.1);
        *heard =
            temper_host::told::hear_misses(&commit.actor, &commit.notes, *heard, trims, temper_host::mono_ms(), say);
    });
}

/// How many parts of its cap (`SIZE_TOLD_IN_PARTS`) each actor's database held at the last line told of it since its latest
/// start here, by the name the runtime holds it under: a platform log's included. A start, a store that failed or an
/// unload forgets it, so the next commit is its first since a start.
type SizesTold = Latest<BTreeMap<String, u64>>;

/// A line of this commit's actor's size, `actor.size <actor> <pages> <cap_pages>`, at its first commit since its start
/// here if it holds a part of its cap already, and then each time its pages first pass the next part
/// (t-v2-storage-size-warning). A commit whose store said no size tells none.
fn hear_size(sizes: &SizesTold, commit: &Confirmed) {
    let Some(Pages { held, cap }) = commit.pages else {
        return;
    };
    let Count(parts) = SIZE_TOLD_IN_PARTS.value();
    let Some(part) = held.saturating_mul(parts).checked_div(cap) else {
        return;
    };
    let crossed = sizes.with(|told| {
        let before = told.get(&commit.actor).copied().unwrap_or_default();
        let crossed = part > before;
        if crossed || !told.contains_key(&commit.actor) {
            told.insert(commit.actor.clone(), part.max(before));
        }
        crossed
    });
    if crossed {
        say(&format!("actor.size {} {held} {cap}", commit.actor));
    }
}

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
    io: ServeIo,
    /// What it says of itself in a status: its kernel's commit, what its starts have said, and what it has heard.
    kernel_commit: Option<KernelCommit>,
    starts: StartsHere,
    status: Arc<StatusHearing>,
    /// Where the operator said each app it named keeps its verdicts, under that app's scope.
    started_verdicts: ScopedMap<VerdictsAt>,
    /// Where admission keeps each app's store, by the app's key prefix.
    stores: Option<String>,
    vault: Option<Vault<RootKey, VaultDraws>>,
    /// One active bundle's loaded verifying modules per app on this node, ticking on the node's deadline clock.
    verifiers: ActiveModules,
    /// What this life of the node follows of its apps' grants, which a machine may be waiting on.
    grants: NodeGrants,
    /// What makes each request's nonce its own (`temper_host::request_nonce`): the root key's file, this node, this life
    /// (drawn as it booted), and how many came before it.
    seed: KeyBytes,
    node_number: u64,
    boot: u64,
    requests: AtomicU64,
    /// How many requests came to this edge (`Shell::edge`), which makes each one's span its own.
    traces: AtomicU64,
    /// What this life of the node keeps of what the cluster's log and its claimed tenants' logs answered (`NodeClaims`):
    /// this process's, so it goes when the process does.
    claims: Latest<NodeClaims>,
    /// The simulation program (S-READ-10), found beside this one as it booted, and how many of its runs may be under
    /// way at once, with how many are.
    simulations: Simulations,
    /// Directory under `--data` where ephemeral per-request upload spools live while streaming `PUT /$value` (S-READ-08).
    upload_spool_dir: String,
    /// The threads it starts beside its connections' own, each for one ask through the ingress.
    ask_threads: AskThreads,
}

/// The threads a node's shell starts beside its connections' own, each for one ask through the ingress: a page's reads at
/// once (`ask_all`) and a kept fact's ask ahead (`ask_ahead`). At most `REQUESTS_AT_ONCE` are out at once, the bound
/// its listener holds its connections' threads to, for the same reason: a thread each, which a node's memory holds this
/// many of. Before, each request could start `HYDRATION_READS_AT_ONCE` of its own, sixteen times that bound across a
/// full listener, and each ask ahead one more. Past it, a page's read is asked on its connection's own thread and an
/// ask ahead does not go, as each did when the OS gave no thread.
#[derive(Clone, Default)]
struct AskThreads(Arc<AtomicU64>);

/// One of a node's ask threads, given back when it ends.
struct AskThread(Arc<AtomicU64>);

impl AskThreads {
    fn take(&self) -> Option<AskThread> {
        let taken = self.0.fetch_add(1, Ordering::AcqRel);
        if taken < REQUESTS_AT_ONCE.value().0 {
            return Some(AskThread(Arc::clone(&self.0)));
        }
        self.0.fetch_sub(1, Ordering::AcqRel);
        None
    }
}

impl Drop for AskThread {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Where a node runs its simulations: `temper-sim-app simulate`, a program apart from this one (C-15), one run a child
/// process holding one CPU, so at most as many at once as the host has CPUs, where more would only wait in the OS's
/// queue past their time.
struct Simulations {
    program: Option<SimulationProgram>,
    slots: u64,
    running: AtomicU64,
}

impl Simulations {
    fn found() -> Self {
        Self {
            program: SimulationProgram::beside_this_one(),
            slots: cpus_here(),
            running: AtomicU64::new(0),
        }
    }

    /// What the program answered this request, or the answer `busy` when every slot is taken; none if it did not end.
    fn run(&self, request: &[u8]) -> Option<Vec<u8>> {
        let program = self.program.as_ref()?;
        let taken = self.running.fetch_add(1, Ordering::AcqRel);
        let answered = if taken < self.slots {
            let Milliseconds(within) = SIMULATION_RUNS_WITHIN.value();
            program.run(request.to_vec(), Duration::from_millis(within))
        } else {
            Some(br#"{"status":503,"body":{"code":"busy"}}"#.to_vec())
        };
        self.running.fetch_sub(1, Ordering::AcqRel);
        answered
    }
}

impl Shell {
    /// This request's step at this edge, its span's parent the one its one traceparent that Trace Context reads names,
    /// or else the root of a trace it starts here, as one sent straight to the node, not through its proxy, does. The
    /// request then carries the traceparent of its own span, so all it causes is inside it (S-OBSERVE-04).
    fn edge(&self, request: &mut ApiRequest) -> ToldStep {
        let count = self.traces.fetch_add(1, Ordering::Relaxed);
        let drawn = temper_host::request_trace(&self.seed, self.node_number, self.boot, count);
        let step = ToldStep::of_a_request(&temper_api::trace_of(&request.headers), drawn);
        request
            .headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case(TRACEPARENT));
        request.headers.push((TRACEPARENT.to_owned(), step.traceparent()));
        step
    }

    /// What this request comes to. Its app's grants are asked at the ingress, before each ask of one of its actors
    /// (`ShellsNode::ask`), and no other app's. This node blocks where its shell waits
    /// (`ShellsNode for OneRequest`), so the shell's future is ready when it is polled, on this connection's own thread,
    /// as it always ran here.
    /// The answer, whether it waited, and the rest of its body when that is a file the node sends off the store a part
    /// at a time after the answer's head (`ShellsNode::open_file`).
    fn answer(&self, request: &ApiRequest, step: &ToldStep) -> (ApiAnswer, bool, Option<Tail>) {
        let one = OneRequest(
            self,
            step,
            core::cell::Cell::new(false),
            core::cell::RefCell::new(None),
            core::cell::Cell::new(true),
            core::cell::RefCell::new(None),
        );
        let answer = temper_io::listen::on_this_thread(shell::answer(&self.api, &one, request));
        let tail = one.5.borrow_mut().take().map(tail_of);
        (answer, one.2.get(), tail)
    }

    fn answer_stream(&self, head: &StreamHead, step: &ToldStep, mut conn: BodyConn<'_>) -> (ApiAnswer, bool, bool) {
        let upload = StreamUpload::Incoming {
            conn: &mut conn,
            framing: head.framing,
            expects_continue: head.expects_continue,
        };
        let one = OneRequest(
            self,
            step,
            core::cell::Cell::new(false),
            core::cell::RefCell::new(Some(upload)),
            core::cell::Cell::new(false),
            core::cell::RefCell::new(None),
        );
        let answer = temper_io::listen::on_this_thread(shell::answer(&self.api, &one, &head.request));
        (answer, one.2.get(), !one.4.get())
    }
}

/// A file's bytes, opened on the store, as the rest of an answer's body: each part read off the store as the listener
/// asks for it and handed straight on, on the connection's own thread. A store that fails, or bytes that hash to
/// another file, end it early, and the caller is left short of the length the answer's head said.
fn tail_of(mut parts: FileParts) -> Tail {
    Box::new(move || temper_io::listen::on_this_thread(parts.part()).ok().flatten())
}

/// Borrowed connection source for streaming an upload body without unifying [`BodyConn`]'s invariant lifetime with
/// [`OneRequest`]'s stack lifetime.
trait StreamBody {
    fn take_leftover(&mut self) -> Vec<u8>;
    fn receive(&mut self, within: Milliseconds) -> Option<Vec<u8>>;
    fn send_interim(&mut self, bytes: &[u8]) -> bool;
    fn now_ms(&self) -> u64;
}

impl StreamBody for BodyConn<'_> {
    fn take_leftover(&mut self) -> Vec<u8> {
        BodyConn::take_leftover(self)
    }
    fn receive(&mut self, within: Milliseconds) -> Option<Vec<u8>> {
        BodyConn::receive(self, within).ok()
    }
    fn send_interim(&mut self, bytes: &[u8]) -> bool {
        BodyConn::send_interim(self, bytes).is_ok()
    }
    fn now_ms(&self) -> u64 {
        BodyConn::now_ms(self)
    }
}

/// Per-request streaming upload state held inside [`OneRequest`] while answering `PUT /$value` (S-READ-08).
enum StreamUpload<'a> {
    Incoming {
        conn: &'a mut (dyn StreamBody + 'a),
        framing: BodyFraming,
        expects_continue: bool,
    },
    Spooled {
        spool: UploadSpool,
        hash: Hash,
        size: u64,
    },
}

/// The node's shell as one request's asks meet it, in that request's step, with whether it parked in `hold_until`,
/// its optional streaming upload state, and whether the upload body was read cleanly to EOF.
struct OneRequest<'a>(
    &'a Shell,
    &'a ToldStep,
    core::cell::Cell<bool>,
    core::cell::RefCell<Option<StreamUpload<'a>>>,
    core::cell::Cell<bool>,
    /// A file read's bytes, opened on the store, which the answer's body is sent from after its head (S-READ-08).
    core::cell::RefCell<Option<FileParts>>,
);

impl core::ops::Deref for OneRequest<'_> {
    type Target = Shell;
    fn deref(&self) -> &Shell {
        self.0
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
    (trusted, open): (&Authorities, &OutsideConnections),
) -> Result<Option<Vault<RootKey, VaultDraws>>, WillNotServe> {
    let Some((store, bucket, seed, keys)) = at else {
        return Ok(None);
    };
    let seed = *seed;
    let table = KeyTable::new(bucket, RootKey::from_configuration(KeyMaterial::from_bytes(seed)))
        .map_err(|_| WillNotServe::Malformed("--bucket is no one segment"))?;
    let draw = VaultDraws::new(seed, node, boot);
    let client = match keys {
        None => Client::on_this_host(trusted, open),
        Some(keys) => Client::on_this_host(trusted, open).signing_with(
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
impl ShellsNode for OneRequest<'_> {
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
    /// Whatever the ask is for, it goes through the handler the same way.
    fn ask(&self, actor: &str, body: &[u8], _asked_for: AskedFor) -> impl Future<Output = AskEnded> {
        let running = (actor, mint_running(actor));
        let given = (self.io.node.given(), &self.grants);
        handle_request::<PlatformMachine, _>(&self.io, given, running, (body, Some(self.1)))
    }
    /// A page's reads at once, each through the ingress as `ask` asks it, on a thread of its own, since the node blocks where
    /// it asks, each of the node's ask threads ([`AskThreads`]); one no thread could be had for is asked here, after the
    /// rest are out.
    fn ask_all(&self, asks: &[(String, Vec<u8>)]) -> impl Future<Output = Vec<AskEnded>> {
        let (shell, step) = (self.0, self.1);
        let ask = move |actor: &str, body: &[u8]| {
            let given = (shell.io.node.given(), &shell.grants);
            temper_io::listen::on_this_thread(handle_request::<PlatformMachine, _>(
                &shell.io,
                given,
                (actor, mint_running(actor)),
                (body, Some(step)),
            ))
        };
        let ended = std::thread::scope(|scope| {
            let out: Vec<_> = asks
                .iter()
                .map(|(actor, body)| {
                    let thread = shell.ask_threads.take().ok_or((actor, body))?;
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || {
                            let _thread = thread;
                            ask(actor, body)
                        })
                        .map_err(|_| (actor, body))
                })
                .collect();
            out.into_iter()
                .map(|out| match out {
                    Ok(thread) => thread.join().unwrap_or(AskEnded::MayHaveRun),
                    Err((actor, body)) => ask(actor, body),
                })
                .collect()
        });
        core::future::ready(ended)
    }
    fn ask_the_log(&self, log: &str, body: &[u8]) -> impl Future<Output = AskEnded> {
        core::future::ready(asked_ended(self.io.node.ask_for_a_request(log, body)))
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
    /// Streams a `PUT /$value` body straight from the TCP connection into an RAII `UploadSpool` while hashing SHA-256
    /// incrementally and enforcing `limit` and upload deadlines (S-READ-08).
    fn read_upload(&self, limit: Bytes, _body: &[u8]) -> impl Future<Output = UploadRead> {
        let incoming = self.3.borrow_mut().take();
        let Some(StreamUpload::Incoming {
            conn,
            framing,
            expects_continue,
        }) = incoming
        else {
            return core::future::ready(UploadRead::Failed);
        };
        let result = stream_upload_to_spool(&self.upload_spool_dir, conn, framing, expects_continue, limit);
        match result {
            Ok((spool, hash, size)) => {
                self.4.set(true);
                *self.3.borrow_mut() = Some(StreamUpload::Spooled { spool, hash, size });
                core::future::ready(UploadRead::Ready(Blob {
                    hash: hash.0.to_vec(),
                    size: Bytes(size),
                }))
            }
            Err(read) => core::future::ready(read),
        }
    }
    /// As its vault's changes run, to their end on this connection's thread: a node told of no store stores nothing.
    /// When a streaming upload spooled its body to disk, streams straight from that spool in `UPLOAD_STREAM_CHUNK` chunks
    /// via `Vault::put_file_stream` and deletes the spool on drop (S-READ-08).
    fn store_file(&self, object: &str, bytes: &[u8]) -> impl Future<Output = bool> {
        let spooled = self.3.borrow_mut().take();
        let stored = match (self.vault.as_ref(), spooled) {
            (Some(vault), Some(StreamUpload::Spooled { mut spool, hash, size })) => {
                temper_io::listen::on_this_thread(vault.put_file_stream(object, size, &hash, &mut spool)).is_ok()
            }
            (Some(vault), _) => temper_io::listen::on_this_thread(vault.put_file(object, bytes)).is_ok(),
            (None, _) => false,
        };
        core::future::ready(stored)
    }
    fn file(&self, object: &str, size: u64) -> impl Future<Output = Option<Option<Vec<u8>>>> {
        let read = self
            .vault
            .as_ref()
            .and_then(|vault| temper_io::listen::on_this_thread(vault.file(object, size)).ok());
        core::future::ready(read)
    }
    /// A node sends every file read's body off the store a part at a time, so none holds a whole file (S-READ-08).
    fn streams_files(&self) -> bool {
        true
    }
    /// The store's reply is opened here, on this connection's thread, and held for the answer's body
    /// ([`Shell::answer`]'s tail).
    fn open_file(
        &self,
        object: &str,
        range: Option<(u64, u64)>,
        (size, hash): (u64, &[u8]),
    ) -> impl Future<Output = FileOpened> {
        let opened = match self.vault.as_ref() {
            None => FileOpened::Unread,
            Some(vault) => {
                match temper_io::listen::on_this_thread(vault.open_file(object, range, (size, Some(hash)))) {
                    Err(_) => FileOpened::Unread,
                    Ok(FileOnStore::Missing) => FileOpened::Missing,
                    Ok(FileOnStore::Differs) => FileOpened::Differs,
                    Ok(FileOnStore::Parts(parts)) => {
                        *self.5.borrow_mut() = Some(*parts);
                        FileOpened::Held
                    }
                }
            }
        };
        core::future::ready(opened)
    }
    /// As its vault's changes run, to its end on this connection's thread, in a child process of its own.
    fn simulate(&self, request: &[u8]) -> impl Future<Output = Option<Vec<u8>>> {
        core::future::ready(self.simulations.run(request))
    }
    /// What admission, a program of its own, wrote of this bundle in this app's store, under the verdicts directory the
    /// operator named for it or else under the stores'. None is somewhere this node can't read from.
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>> {
        let named = actor_of(&format!("{}{CONTROL_ACTOR}", asked.store))
            .and_then(|control| self.started_verdicts.get(&control.app()));
        match (named, &self.stores) {
            (Some(VerdictsAt(verdicts)), _) => verdicts_on(hash, verdicts).ok(),
            (None, Some(stores)) => verdicts_in_store(stores, &asked.store, hash),
            (None, None) => None,
        }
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
            .io
            .node
            .actors_held()?
            .into_iter()
            .map(|held| placed(held.actor, held.epoch, (held.serving, held.in_its_hook), None))
            .collect();
        // Each actor this node has a place for, by how its latest start here ended, each read by its own scope. One the
        // runtime has no place for any more isn't listed, since nothing here walks every scope (docs/NOT-WIRED.md).
        let ended_of =
            |starts: &ScopedMap<ActorEnded>, actor| starts.get(&actor).map(|&ActorEnded(ended, heard)| (ended, heard));
        let actors: Vec<ActorReport> = self.starts.with(|starts| {
            let report = |one: Placed| {
                let ended = actor_of(&one.actor).and_then(|actor| ended_of(starts, actor));
                let mut report = actor_report(one, ended.map(|(ended, _)| ended));
                report.missed = ended.map(|(_, heard)| heard).unwrap_or_default();
                report
            };
            placed.into_iter().map(report).collect()
        });
        let board = self.io.node.board_rows();
        let mut report = node_report(self.node_number, commit, actors, (apps, &board));
        self.status.older_lives.with(|looks| {
            for app in &mut report.apps {
                if let Ok(RunningScope::Actor(control)) = mint_running(&format!("{}{CONTROL_ACTOR}", app.actors)) {
                    app.older_life = looks.get(&control.app()).map(|AppOlderLife(look)| *look);
                }
            }
        });
        Some(vec![report])
    }
    fn heard_count(&self) -> u64 {
        self.status.count()
    }
    /// Each app the wait asks of (`Asking::status_waits_on`) is marked on this node's board for its pointer turn, once
    /// the wait has counted what it heard before (decision 221).
    fn hold_until(
        &self,
        apps: &[String],
        since: Option<u64>,
        moved: &dyn Fn(&NodeHeard<'_>) -> bool,
    ) -> impl Future<Output = ()> {
        self.2.set(true);
        self.status.hold_until(since, moved, || {
            for (key, value) in apps.iter().map(|app| wanted_by_a_wait(app)) {
                self.io.node.board_put(&key, &value);
            }
        });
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
    /// Once a kept fact's ask is `GRANTS_ASK_AHEAD` old, half its window, it is asked again on a thread of its own, its
    /// send time read before it goes (decision 210), and its answer heard as any other, so the request that found it
    /// kept is not held and none after waits for it. `NodeClaims::ask_ahead` lets one such ask go for each answer
    /// heard. The thread is one of the node's ask threads ([`AskThreads`]) and ends with its ask, which the ingress bounds.
    /// With no thread to be had none goes, and a request past the window asks it, as before.
    fn ask_ahead(&self, actor: &str, body: &[u8]) {
        let due = |heard_ms: u64| temper_host::mono_ms().saturating_sub(heard_ms) >= GRANTS_ASK_AHEAD.value().0;
        let claims = self.claims.clone();
        let Some(thread) = self.ask_threads.take() else {
            return;
        };
        if claims.with_unbroken(|kept| kept.ask_ahead(actor, body, due)) != Some(true) {
            return;
        }
        let (io, grants) = (self.io.clone(), self.grants.clone());
        let (actor, body) = (actor.to_owned(), body.to_vec());
        drop(std::thread::Builder::new().spawn(move || {
            let _thread = thread;
            let asked_ms = temper_host::mono_ms();
            let given = (io.node.given(), &grants);
            let running = (actor.as_str(), mint_running(&actor));
            let asked = handle_request::<PlatformMachine, _>(&io, given, running, (&body, None));
            if let AskEnded::Replied(reply) = temper_io::listen::on_this_thread(asked) {
                claims.with_unbroken(|claims| claims.heard(&actor, &body, &reply, false, asked_ms));
            }
        }));
    }
    fn adopted_pointer(&self, control: &str) -> Option<Vec<u8>> {
        let key = board_key(&mint_running(control).ok()?, NodeRow::Pointer)?;
        self.io.node.board_get(&key)
    }
    fn heard_reply(&self, actor: &str, body: &[u8], reply: &[u8], (claim, asked_ms): (bool, u64)) {
        self.claims
            .with_unbroken(|claims| claims.heard(actor, body, reply, claim, asked_ms));
    }
    fn mono_ms(&self) -> u64 {
        temper_host::mono_ms()
    }
    fn verifies(&self, control: &str, check: &HookCheck) -> impl Future<Output = Option<bool>> {
        // As `carry_out`'s, the vault's read runs to its end here, on this connection's thread.
        let said = (|| {
            let app_scope = actor_of(control)?.app();
            let verifier = self
                .verifiers
                .verifier_of(&self.api, &app_scope, &check.bundle, &check.middleware)?;
            let delivery = Delivery {
                method: &check.method,
                path: &check.path,
                headers: &check.headers,
                body: &check.body,
                params: &check.params,
                now_ms: check.now_ms,
            };
            let keys = check.keys(&KeyId::of_app(&app_scope))?;
            if keys.is_empty() {
                return Some(inbound::verifies(&verifier, &[], &delivery));
            }
            let vault = self.vault.as_ref()?;
            temper_io::listen::on_this_thread(vault.verifies(&verifier, &keys, &delivery))
        })();
        core::future::ready(said)
    }
}

/// How far a streamed upload has come in its current read window (`REQUEST_READ_WITHIN`), which must bring at least
/// `UPLOAD_LEAST_PROGRESS` (S-DOOR-06, S-READ-08).
struct Pace {
    began_ms: u64,
    heard: u64,
}

impl Pace {
    /// Counts what came at `now_ms`; once a window has passed, refuses an upload that brought less than its least.
    fn heard(&mut self, bytes: usize, now_ms: u64) -> Result<(), UploadRead> {
        self.heard = self.heard.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
        if now_ms.saturating_sub(self.began_ms) < REQUEST_READ_WITHIN.value().0 {
            return Ok(());
        }
        if self.heard < UPLOAD_LEAST_PROGRESS.value().0 {
            return Err(UploadRead::Malformed);
        }
        *self = Self {
            began_ms: now_ms,
            heard: 0,
        };
        Ok(())
    }
}

/// Streams an incoming HTTP upload body (`Content-Length` or `Transfer-Encoding: chunked`) into an RAII [`UploadSpool`]
/// while computing its SHA-256 incrementally and enforcing `limit`, a wait of at most `REQUEST_READ_WITHIN` on each
/// read, and at least `UPLOAD_LEAST_PROGRESS` in each such window ([`Pace`]), with no deadline on the whole (S-READ-08).
fn stream_upload_to_spool(
    spool_dir: &str,
    conn: &mut dyn StreamBody,
    framing: BodyFraming,
    expects_continue: bool,
    limit: Bytes,
) -> Result<(UploadSpool, Hash, u64), UploadRead> {
    if let BodyFraming::Length(expected) = framing
        && expected > limit.0
    {
        return Err(UploadRead::TooLarge);
    }
    let mut spool = UploadSpool::in_directory(spool_dir).map_err(|_| UploadRead::Failed)?;
    if expects_continue && !conn.send_interim(CONTINUE_100) {
        return Err(UploadRead::Malformed);
    }
    let per_read = REQUEST_READ_WITHIN.value();
    let mut pace = Pace {
        began_ms: conn.now_ms(),
        heard: 0,
    };
    let mut hasher = Sha256::new();
    let received = match framing {
        BodyFraming::Length(expected) => {
            let mut got = 0_u64;
            let mut take_chunk = |got: &mut u64, bytes: &[u8]| -> Result<(), UploadRead> {
                let left = expected.saturating_sub(*got);
                let take = usize::try_from(left).unwrap_or(usize::MAX).min(bytes.len());
                let slice = bytes.get(..take).unwrap_or_default();
                hasher.update(slice);
                spool.write_chunk(slice).map_err(|_| UploadRead::Failed)?;
                *got = got.saturating_add(u64::try_from(slice.len()).unwrap_or(u64::MAX));
                Ok(())
            };
            let leftover = conn.take_leftover();
            if !leftover.is_empty() {
                take_chunk(&mut got, &leftover)?;
            }
            while got < expected {
                let wire = conn.receive(per_read).ok_or(UploadRead::Malformed)?;
                if wire.is_empty() {
                    return Err(UploadRead::Malformed);
                }
                pace.heard(wire.len(), conn.now_ms())?;
                take_chunk(&mut got, &wire)?;
            }
            got
        }
        BodyFraming::Chunked => {
            let mut decoder = ChunkedDecoder::new();
            let mut got = 0_u64;
            let mut wire = conn.take_leftover();
            loop {
                if !wire.is_empty() {
                    let mut brought = 0_usize;
                    let step = decoder
                        .feed(&wire, limit, &mut |data| {
                            brought = brought.saturating_add(data.len());
                            hasher.update(data);
                            got = got.saturating_add(u64::try_from(data.len()).unwrap_or(u64::MAX));
                            spool.write_chunk(data)
                        })
                        .map_err(|_| UploadRead::Failed)?;
                    match step {
                        ChunkStep::Done => break,
                        ChunkStep::TooLarge => return Err(UploadRead::TooLarge),
                        ChunkStep::Malformed => return Err(UploadRead::Malformed),
                        // The file's own bytes alone are progress, not the framing around them.
                        ChunkStep::More => pace.heard(brought, conn.now_ms())?,
                    }
                }
                wire = conn.receive(per_read).ok_or(UploadRead::Malformed)?;
                if wire.is_empty() {
                    return Err(UploadRead::Malformed);
                }
            }
            got
        }
    };
    spool.finish_writing().map_err(|_| UploadRead::Failed)?;
    Ok((spool, hasher.finish(), received))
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

/// This node's work for its apps' pointers: what a handler left on its board, a turn at a time, for as long as it runs, as
/// `temper_host::pointers::PointerTurns` takes them. A deploy reaches this node here, with no restart.
fn keep_the_pointers(
    node: &Node<Hosted<PlatformMachine>>,
    status: &Arc<StatusHearing>,
    taken_up: &TakenUp,
) -> Result<(), WillNotServe> {
    let mut turns = PointerTurns::default();
    let (status, taken_up) = (status.clone(), taken_up.clone());
    // The reads of the store a turn asks for its apps' older lives and passes are made on a thread of their own, in
    // order, and handed back for a later turn: no ask, reply or swap waits on the store or on a look
    // (t-v2-deploy-accepted-never-served: on a production node a turn made them itself, behind the node's loads, one
    // turn took 152 s, and a deploy was answered and not served).
    let (ask_a_read, to_read) = std::sync::mpsc::channel::<StoreRead>();
    let (tell_what_was_read, read) = std::sync::mpsc::channel::<StoreReadAnswer>();
    node.keep_running(PointerTurns::every_ms(), move |node| {
        for one in to_read.try_iter() {
            let (app, asked_ms) = (one.app().to_owned(), temper_host::mono_ms());
            let answer = one.made(&FactsOf(node));
            let ms = temper_host::mono_ms().saturating_sub(asked_ms);
            say(&format!("serve: pointer-read for {app} {ms}ms"));
            if tell_what_was_read.send(answer).is_err() {
                pointers_gone("the thread that keeps its pointers");
            }
        }
    })
    .map_err(node_failed("reading its store for its pointers"))?;
    // What each app was served under at the end of the last turn, so a turn that moves it is heard by a status's wait.
    let mut served: Vec<AppServed> = Vec::new();
    node.keep_running(PointerTurns::every_ms(), move |node| {
        // A turn that hears an ask's reply begins at once, not a turn's wait later, so a pointer's reply is adopted as it
        // comes (`PointerTurns::has_heard`).
        loop {
            // Each turn that does work says so, with its time and each ask's, so a start that waited on this one thread
            // can be placed beside it in serve.log, between the timed `node:` lines said around it (t-v2-cold-listing).
            // A turn with nothing to do, every 50 ms, says nothing.
            let (began_ms, mut works) = (temper_host::mono_ms(), 0_u32);
            for answer in read.try_iter() {
                turns.store_read(answer);
            }
            if let Err(why) = turns.begin(&node.board_rows(), &FactsOf(node)) {
                say(&format!("serve: a turn at this node's pointers said {}", why.0));
                return;
            }
            // The turn's reads go to the reader as it begins, before any of its asks holds this thread.
            for one in turns.store_reads() {
                if ask_a_read.send(one).is_err() {
                    pointers_gone("its pointers' reader");
                }
            }
            let mut moved_a_row = false;
            while let Some(one) = turns.next_work() {
                works = works.saturating_add(1);
                match one {
                    NodeWork::Put { key, value } => {
                        node.board_put(&key, &value);
                        // Woken as the pointer lands, not at the turn's end: an ask later in this turn may hold this
                        // thread on another app (review rv-82d53b9dc7).
                        let indexes: Vec<_> = served_on_board(&node.board_rows())
                            .iter()
                            .filter_map(|app| actor_of(&index_of(&app.actors)))
                            .collect();
                        taken_up.now_served(&indexes);
                        moved_a_row = true;
                    }
                    NodeWork::Remove { key } => {
                        node.board_remove(&key);
                        moved_a_row = true;
                    }
                    NodeWork::Ask { actor, body, .. } => {
                        let asked_ms = temper_host::mono_ms();
                        let reply = reply_of(node.ask(&actor, &body));
                        let ms = temper_host::mono_ms().saturating_sub(asked_ms);
                        say(&format!("serve: pointer-turn ask of {actor} {ms}ms"));
                        turns.heard(reply);
                    }
                }
            }
            if works > 0 {
                let ms = temper_host::mono_ms().saturating_sub(began_ms);
                say(&format!(
                    "serve: pointer-turn {ms}ms, {works} pieces of work, asks included"
                ));
            }
            for line in turns.said() {
                say(&line);
            }
            let mut older_lives = ScopedMap::new();
            for (prefix, look) in turns.older_lives() {
                if let Ok(RunningScope::Actor(control)) = mint_running(&format!("{prefix}{CONTROL_ACTOR}")) {
                    older_lives.insert(&control.app(), AppOlderLife(look));
                }
            }
            status.older_lives.with(|slot| *slot = older_lives);
            if moved_a_row {
                let now = served_on_board(&node.board_rows());
                for moved in newly_served(&served, &now) {
                    status.tell(moved);
                }
                served = now;
            }
            if !turns.has_heard() {
                return;
            }
        }
    })
    .map_err(node_failed("keeping its pointers"))
}

/// A node whose pointer turns or whose reader for them is gone would answer deploys and never serve them, so it stops,
/// as a node whose runtime stopped does (`temperd_runtime::node`: `Event::Stopped`), and its supervisor starts it again.
fn pointers_gone(what: &str) -> ! {
    say(&format!("serve: {what} is gone, so this node stops"));
    std::process::exit(1)
}

/// What this node's outside work begins with, once its program's start has ended, and this host's I/O it runs on.
struct ServeBegins {
    io: ServeIo,
    outside: OutsideBegins,
    /// `(record, root_type)` specs for apps started statically with `--app`, enabling per-record-type indexes even
    /// when `--stores` is absent.
    started_records: Vec<(String, Vec<(Name, Name)>)>,
    /// What it follows of each app's grants from then on: those it was started with, and those it finds as it runs.
    grants: NodeGrants,
    /// What its starts take up from then on.
    taken_up: TakenUp,
    /// How each actor's start here ended, beside which it keeps what its commits miss, which its status says.
    starts: StartsHere,
    /// How much of its cap each actor's database held when its size was last told.
    sizes: SizesTold,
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
struct ServeSeam(ServeIo, NodeGrants, Arc<StatusHearing>, TakenUp);

impl ProgramSeam for ServeSeam {
    type Parts = ServeBegins;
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
        Done(Some(self.0.node.has_files(actor)))
    }
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Self::Asking<'a> {
        Done(Some(reply_of(self.0.node.ask(actor, &body))))
    }
    fn heard_at_start(&self, said: &StartSaid) {
        say(&format!("serve: {}", start_said(said)));
    }
    /// Its first start, on this thread to its end, as each of this host's calls holds its thread until done: what it
    /// asks the cluster's log when it boots, which records the issuer the operator named if none is recorded
    /// (S-CLUSTER-02), each ask through the log's egress. Every decision is `temper_host::start::Starting`'s: this is only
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
                    starting.listed(mint_running(CLUSTER_LOG), self.0.node.has_files(CLUSTER_LOG));
                }
                Some(StartWork::Ask(ask)) => {
                    let reply = reply_of(self.0.node.ask(CLUSTER_LOG, &ask));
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
        keep_the_pointers(&self.0.node, &self.2, &self.3)
    }
    fn run_off_handlers(&self, begins: ServeBegins) -> Result<(), WillNotServe> {
        let ServeBegins {
            io,
            outside,
            started_records,
            grants,
            taken_up,
            starts,
            sizes,
        } = begins;
        let mut hear_grants = hear_grants(&io, grants);
        let mut trims = temper_host::told::TrimsHeard::default();
        let status = self.2.clone();
        // The apps it was started with that it holds, which it serves whether or not a pointer on its board names them.
        let started_with: Vec<String> = outside.apps.iter().map(|app| app.prefix.clone()).collect();
        let (mut works, mut ticking) = outside_work(&io, outside);
        for (prefix, specs) in &started_records {
            works.serves_records(prefix, specs);
        }
        self.0
            .node
            .run_off_handlers(move |commits: Vec<Confirmed>, turn: &mut core::task::Context<'_>| {
                let _started = ticking.as_mut().poll(turn).is_ready();
                let board = io.node.board_rows();
                works.pointed(&board);
                let served = apps_served_here(&board, &started_with);
                works.serves(served.iter().cloned());
                let indexes: Vec<_> = served.iter().filter_map(|prefix| actor_of(&index_of(prefix))).collect();
                for (actor, epoch) in taken_up.heard(turn, &indexes) {
                    works.took_up(&actor, epoch);
                }
                // Every commit told since the last call, then one sweep: the board is read once for all of them.
                for commit in commits {
                    tell_the_collector(&io, &commit);
                    hear_misses(&starts, &mut trims, &commit);
                    hear_size(&sizes, &commit);
                    status.tell(StatusMoved::Commit(commit.actor.clone()));
                    hear_grants(&commit);
                    works.heard(&commit.actor, commit.epoch);
                }
                works.turn(turn);
            })
            .map_err(node_failed("running off its handlers"))
    }
}

/// The file in a node's data directory whose lock its one process holds.
const ONE_PROCESS: &str = "node.lock";

/// This process's hold on its node, taken before it signs anything and held until it ends, as the kernel lets a lock go
/// only when the file is closed, which this process does only by ending. Each upload a process signs can land until its
/// signature expires, and a life's first answer waits that out from its own start (`temper_host::pointers`, its header's
/// "The older life"). That wait counts only if no older process of the node signs after this one starts: one that is
/// stalled or stopped and not dead still holds the lock, so this one does not start at all (the model
/// board-fence-held's `zombie` size, where a dead life's process signs once more and the fence fails). It holds on one
/// host only: the lock is a file on this machine's disk, and a node runs on one machine with its data there.
/// Two machines started under one node's number at once would each take a
/// lock of their own, and nothing here stops that; the node's lease stops an older process only at its next renewal.
fn the_one_process_of(data: &str) -> Result<temper_io::ProcessLock, WillNotServe> {
    temper_io::ProcessLock::lock_one_process(data, ONE_PROCESS)
        .map_err(WillNotServe::Node)?
        .ok_or(WillNotServe::AnotherProcess)
}

fn run(settings: Settings) -> Result<(), WillNotServe> {
    say(&format!("serve: {}", built_from::said()));
    let _one_process = the_one_process_of(&settings.data)?;
    let upload_spool_dir = file_under(&settings.data, &[UPLOAD_SPOOL_DIR]);
    clean_upload_spool(&upload_spool_dir);
    let read = |what, path: &str| read_text(path).map_err(|failure| WillNotServe::File(what, failure));
    let seed: KeyBytes = sha256(read("the root key", &settings.root_key)?.as_bytes()).0;
    let node_number: u64 = settings
        .node
        .parse()
        .map_err(|_| WillNotServe::Usage("--node takes a number"))?;
    let (store, bucket_keys) = match &settings.postgres_url_file {
        Some(file) => {
            let url = read("the Postgres URL", file)?;
            let store = StoreChoice::from_flags(settings.store.as_deref(), Some(url.trim()), None)
                .map_err(|_| WillNotServe::Malformed("invalid Postgres store configuration"))?;
            let unused = PlainSettings {
                region: String::new(),
                access_key: String::new(),
                secret_key: String::new(),
            };
            (store, unused)
        }
        None => (
            StoreChoice::S3,
            bucket_keys_of(&read("the bucket's keys", &settings.bucket_keys)?)?,
        ),
    };
    let issuer = configured_issuer_of(&read("the platform issuer", &settings.platform_issuer)?)?;
    let peer_file = |what, path: &str| match settings.features.peer_transport {
        PeerTransport::MutualTls => read(what, path).map(String::into_bytes),
        PeerTransport::Plaintext => Ok(Vec::new()),
    };
    let messaging = NodeMessaging {
        listen: settings.messaging.clone(),
        authority: peer_file("the node's authority", &settings.node_authority)?,
        certificate: peer_file("the node's certificate", &settings.node_certificate)?,
        key: peer_file("the node's key", &settings.node_key)?,
    };
    let mut api = Api::new(KeyMaterial::from_bytes(seed)).with_allowed_origins(settings.allow_origins);
    let host = ModuleHost::new().map_err(|_| WillNotServe::ModuleHost)?;
    let trusted = match &settings.egress_authorities {
        Some(file) => Authorities::from_pem(&read("the egress authorities", file)?).map_err(|_| {
            WillNotServe::Malformed("--egress-authorities holds a block that is no authority's certificate")
        })?,
        None => Authorities::none(),
    };
    // The one count of this node's outside connections, which each client it makes counts in.
    let open = OutsideConnections::default();
    if let Some(bucket) = &settings.stores_bucket {
        let client = Client::on_this_host(&trusted, &open);
        let client = match &settings.stores_bucket_keys {
            None => client,
            Some(file) => client.signing_with(
                StoreKeys::of_file(&read("the stores bucket's keys", file)?, REGION)
                    .ok_or(WillNotServe::Malformed("the stores bucket's keys are no two lines"))?,
            ),
        };
        let stores = AdmittedStores::new(client, bucket)
            .map_err(|_| WillNotServe::Malformed("--stores-bucket is no URL the one parse takes"))?;
        STORES_BUCKET
            .set(stores)
            .map_err(|_| WillNotServe::Usage("a node reads one stores bucket"))?;
    }
    let mut grants = if settings.stores.is_some() {
        NodeGrants::finding_others()
    } else {
        NodeGrants::new()
    };
    let (bundles, outside_work_of_apps, started_records) =
        settings
            .started_with
            .bundles(&settings.overdue_fires, &mut api, (&host, &mut grants))?;
    let moves = match &settings.moves {
        Some(file) => Some(Lines::open(file).map_err(|failed| WillNotServe::File("the file of its moves", failed))?),
        None => None,
    };
    let mut given = Given::from(bundles).following_grants_by(grants.follower());
    if let Some(sink) = moves.clone() {
        given = given.telling_to(Arc::new(move |view: &View<'_>| {
            let Ok(()) = TelemetryWriter::to(|line: Vec<u8>| sink.add(&line)).write(view);
        }));
    }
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
        let found = FoundBundles::loading_with(load_from_stores);
        given = given
            .finding_others_in(store.clone())
            .keeping_what_it_finds_in(found.clone());
        api.find_others_in(Box::new(StoreBundles::new(
            found.clone(),
            store.clone(),
            artefact_in,
            app_of_actors,
        )));
        finding = Some((found, FoundIn { store, modules }));
    }
    // How each start here ends and each unload, for a status (S-CLUSTER-07): told from the node's first start on.
    let starts = StartsHere::default();
    let status = Arc::new(StatusHearing::default());
    let (heard_starts, told) = (starts.clone(), status.clone());
    let sizes = SizesTold::default();
    let forgotten = sizes.clone();
    let taken_up = TakenUp::default();
    let taking_up = taken_up.clone();
    let hear = move |heard: StartHeard| {
        if let StartHeard::Ended {
            actor,
            epoch,
            ended: Ok(_),
        } = &heard
            && let Some(actor) = actor_of(actor)
        {
            taking_up.told(&actor, *epoch);
        }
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
        // Its next commit is its first since a start, whose size is told if it holds a part of its cap.
        forgotten.with(|told| told.remove(&actor));
        if let (Some(scope), Some(ended)) = (actor_of(&actor), ended) {
            heard_starts.with(|starts| {
                let heard = starts.get(&scope).map(|kept| kept.1).unwrap_or_default();
                starts.insert(&scope, ActorEnded(ended, heard))
            });
        }
        told.tell(StatusMoved::Start(actor));
    };
    let node = Node::start_configured(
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
            actor_database_bytes: ACTOR_DATABASE.value().0,
            sqlite_database_bytes: STATEMENT_FILE_SIZE.value().0,
        },
        given,
        Some(Box::new(hear)),
        &store,
        settings.features,
    )
    .map_err(node_failed("starting the node"))?;
    // This life of the node, which its vault's draws, its nonces and its jitter are keyed on (`temper_host::VaultDraws`,
    // `request_nonce`, `Jitter`): a number drawn from this host's randomness, as its TLS draws its own, so no clock put
    // back, disk lost or count of boots restarted gives two lives one, as a boot's wall ms did (DST-FINDINGS 233).
    let boot = temper_egress::vault::drawn_on_this_host().ok_or(WillNotServe::Malformed("no random number"))?;
    let kernel_commit = kernel_commit(settings.kernel_commit.as_deref())
        .map_err(|_| WillNotServe::Usage("--kernel-commit takes a commit in lower-case hex"))?;
    // The authorities every https call of this node trusts, read once (decision 143, item 12).
    let vault_keys = match &settings.vault_store_keys {
        Some(file) => Some(read("the vault store's keys", file)?),
        None => None,
    };
    let vault_at = (settings.vault_store.clone()).map(|store| (store, settings.bucket.clone(), seed, vault_keys));
    let vault = vault_of(vault_at.as_ref(), (node_number, boot), (&trusted, &open))?;
    let deadline_clock = host.deadline_clock();
    let shell = Shell {
        api,
        io: ServeIo {
            node,
            trusted,
            open,
            vault_at,
            moves,
        },
        kernel_commit,
        starts: starts.clone(),
        status: status.clone(),
        started_verdicts: settings.started_with.verdicts_by_app()?,
        stores: settings.stores,
        vault,
        verifiers: ActiveModules::ticking_by(deadline_clock),
        grants: grants.clone(),
        seed,
        node_number,
        boot,
        requests: AtomicU64::new(0),
        traces: AtomicU64::new(0),
        claims: Latest::<NodeClaims>::default(),
        simulations: Simulations::found(),
        upload_spool_dir,
        ask_threads: AskThreads::default(),
    };
    // What the program below reads of the node and of each app's following, its own handles on the same, so the shell
    // goes to the listener now.
    let io = shell.io.clone();
    let following = grants.started();
    // The node takes connections from now, and answers each request once its program below has ended its start
    // (S-CLUSTER-03): one that comes before then waits for its answer, held under the listener's cap, and is told it
    // never ran if that start has not ended by the time a whole request is given (DST-FINDINGS 169).
    // A probe is answered here and reaches no actor (`temper_api::http::Probe`): alive while this process is up, ready
    // as 503 until the node's start has ended, as the listener tells it by its `Ready`, and after it by whether the bucket
    // answers a listing.
    let reading = |held: &[u8], started: bool| match frame_head(held) {
        HeadFraming::More => StreamReading::More,
        HeadFraming::Whole(request) => match probe_of(&request.path) {
            Some(Probe::Alive) => StreamReading::Answer(framed_for(&request.method, &answer(Status::Done, &[]))),
            Some(Probe::Ready) if !started => StreamReading::Answer(framed_for(&request.method, &unavailable())),
            _ => StreamReading::Whole(request),
        },
        HeadFraming::Stream(head) => {
            let body_at = head.body_at;
            StreamReading::Stream((head, body_at))
        }
        HeadFraming::Refused(answer) => {
            let method = if held.starts_with(b"HEAD ") { "HEAD" } else { "" };
            StreamReading::Answer(framed_for(method, &answer))
        }
    };
    let answering = move |incoming: IncomingRequest<'_, ApiRequest, StreamHead>| match incoming {
        IncomingRequest::Whole(mut request) => {
            if probe_of(&request.path) == Some(Probe::Ready) {
                // A name no actor has, so the node keeps no answer of it and each probe asks the bucket.
                let listed = shell.io.node.has_files("readyz-probe");
                return (
                    framed_for(
                        &request.method,
                        &listed.map_or_else(unavailable, |_| answer(Status::Done, &[])),
                    ),
                    false,
                    None,
                );
            }
            let started = Node::<Hosted<PlatformMachine>>::now_ms();
            let step = shell.edge(&mut request);
            let (answer, waited, tail) = shell.answer(&request, &step);
            // The address alone: a query string carries what an app was asked and can carry a token or an open link, and this
            // line goes to the log the node's collector ships to the operator's OTLP collector.
            let path = request.path.split('?').next().unwrap_or_default();
            say(&format!("serve: {} {path} {}", request.method, answer.status));
            let at = (started, Node::<Hosted<PlatformMachine>>::now_ms());
            if waited {
                step.tell_a_wait(at, (&request.method, answer.status), |view| shell.io.tell(view));
            } else {
                step.tell_a_request(at, (&request.method, answer.status), |view| shell.io.tell(view));
            }
            // A HEAD answer has no body, so no file's bytes follow it.
            let tail = tail.filter(|_| request.method != "HEAD");
            (framed_for(&request.method, &answer), false, tail)
        }
        IncomingRequest::Stream(mut head, conn) => {
            let started = Node::<Hosted<PlatformMachine>>::now_ms();
            let step = shell.edge(&mut head.request);
            let (answer, waited, drain_after) = shell.answer_stream(&head, &step, conn);
            let path = head.request.path.split('?').next().unwrap_or_default();
            say(&format!("serve: {} {path} {}", head.request.method, answer.status));
            let at = (started, Node::<Hosted<PlatformMachine>>::now_ms());
            if waited {
                step.tell_a_wait(at, (&head.request.method, answer.status), |view| shell.io.tell(view));
            } else {
                step.tell_a_request(at, (&head.request.method, answer.status), |view| shell.io.tell(view));
            }
            (framed(&answer), drain_after, None)
        }
    };
    let ready = Ready::not_yet();
    let said = (temper_api::http::busy(), framed(&temper_api::http::not_ready()));
    let listening = listen_streaming_from_now(&settings.listen, said, reading, answering, ready.clone())
        .map_err(WillNotServe::Listener)?;
    say(&format!("serve: listening on {}", settings.listen));
    // What each effect's jitter draws from: this node and this life, under what only this operator's root key says.
    let jitter = temper_host::Jitter::of_a_life(&seed, node_number, boot);
    let seam = ServeSeam(io.clone(), grants.clone(), status, taken_up.clone());
    let parts = ServeBegins {
        io,
        outside: OutsideBegins {
            apps: outside_work_of_apps,
            finding,
            bundles: None,
            clock: host.deadline_clock(),
            jitter,
            held: outside::Held {
                api_names: settings.api_names,
                grants: grants.clone(),
                caps: Caps::Production,
            },
        },
        started_records,
        grants,
        taken_up,
        starts,
        sizes,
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
    listening.until_it_stops().map_err(WillNotServe::Listener)
}

fn main() -> ExitCode {
    let args = arguments();
    if matches!(args.as_slice(), [only] if only == "--built-from") {
        say(&format!("serve: {}", built_from::said()));
        return ExitCode::SUCCESS;
    }
    let (failed, went) = match args.split_first() {
        Some((first, rest)) if first == "prune-old-epochs" => {
            ("prune-old-epochs: did not finish", prune_old_epochs(rest))
        }
        _ => ("serve: will not serve", settings_of(&args).and_then(run)),
    };
    match went {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say(&format!("{failed}: {}", why.said()));
            ExitCode::FAILURE
        }
    }
}

/// `temper-serve prune-old-epochs --bucket-endpoint <url> --bucket <name> --bucket-keys <file>`, with
/// `--prefix <start of actors' names>`, `--start-after <key>`, `--max-actors <number>` and `--delete <name>` if told: the
/// one sweep of the old epochs in a node's bucket (v2's own patch, t-v2-old-epoch-pruning, `temperd_runtime::old_epochs`),
/// run on the node with the flags it serves with. It deletes only when `--delete` names the bucket again, so flags of
/// another environment delete nothing; without it, it says what it would delete.
fn prune_old_epochs(args: &[String]) -> Result<(), WillNotServe> {
    let mut sweeping = Sweeping::default();
    let (mut endpoint, mut bucket, mut keys, mut named_again) = (String::new(), String::new(), String::new(), None);
    let mut words = args.iter();
    while let Some(flag) = words.next() {
        let mut next = |what| words.next().cloned().ok_or(WillNotServe::Usage(what));
        match flag.as_str() {
            "--bucket-endpoint" => endpoint = next("--bucket-endpoint takes a URL")?,
            "--bucket" => bucket = next("--bucket takes a name")?,
            "--bucket-keys" => keys = next("--bucket-keys takes a file")?,
            "--prefix" => sweeping.actors_starting = next("--prefix takes the start of actors' names")?,
            "--start-after" => sweeping.start_after = Some(next("--start-after takes a key")?),
            "--max-actors" => {
                let most = next("--max-actors takes a number")?;
                sweeping.max_actors = Some(
                    most.parse()
                        .map_err(|_| WillNotServe::Usage("--max-actors takes a number"))?,
                );
            }
            "--delete" => named_again = Some(next("--delete takes the bucket's name again")?),
            _ => return Err(WillNotServe::Usage("no such flag")),
        }
    }
    if [&endpoint, &bucket, &keys].iter().any(|setting| setting.is_empty()) {
        return Err(WillNotServe::Usage(
            "prune-old-epochs needs --bucket-endpoint, --bucket and --bucket-keys",
        ));
    }
    if named_again.as_ref().is_some_and(|named| *named != bucket) {
        return Err(WillNotServe::Usage("--delete names a bucket --bucket does not"));
    }
    sweeping.delete = named_again.is_some();
    let keys = bucket_keys_of(&read_text(&keys).map_err(|failure| WillNotServe::File("the bucket's keys", failure))?)?;
    // The endpoint's host alone, so nothing a URL could hold beside it is said.
    let host = endpoint.split_once("://").map_or(endpoint.as_str(), |(_, rest)| rest);
    let host = host
        .split('/')
        .next()
        .and_then(|at| at.rsplit('@').next())
        .unwrap_or_default();
    say(&format!("prune-old-epochs: bucket {bucket} at {host}"));
    let mut said = |line: &str| say(&format!("prune-old-epochs: {line}"));
    sweep(Bucket::new(keys, bucket, Some(&endpoint)), &sweeping, &mut said).map_err(WillNotServe::Sweep)?;
    Ok(())
}

/// This host's I/O, as a node's shell, program and outside work meet it (`temper_host::node_io`): each call holds its
/// thread until it is done, as the node's own calls do, so work that waits goes on a thread of its own.
#[derive(Clone)]
struct ServeIo {
    node: Node<Hosted<PlatformMachine>>,
    /// The authorities every https call of this node trusts, as its operator named them (decision 143, item 12).
    trusted: Authorities,
    /// The node's one count of its outside connections, which every client it makes counts in.
    open: OutsideConnections,
    /// Where its vault is, if its operator named a store for one.
    vault_at: Option<VaultAt>,
    /// The file the operator's collector reads this node's moves from, if its operator named one.
    moves: Option<Lines>,
}

/// Adds, to the file the node's collector reads, each move this confirmed commit noted, written as a typed view
/// (S-DOOR-09) in one OTLP JSON line, so no field's value or secret can be in it. The collector sends it on, so one that
/// is slow or gone delays no move and fails none (S-OBSERVE-03).
fn tell_the_collector(io: &ServeIo, commit: &Confirmed) {
    let Some(moves) = &io.moves else {
        return;
    };
    let mut writer = TelemetryWriter::to(|line: Vec<u8>| moves.add(&line));
    let now_ms = Node::<Hosted<PlatformMachine>>::now_ms();
    temper_host::told::tell_moves(&commit.actor, &commit.notes, (commit.times, now_ms), |view| {
        let Ok(()) = writer.write(view);
    });
}

/// A gate that opens as it is dropped, which ends a wait on it (`ServeIo::after`).
struct OpensWhenDropped(Ready);

impl Drop for OpensWhenDropped {
    fn drop(&mut self) {
        self.0.open();
    }
}

impl NodeIo for ServeIo {
    fn now_ms(&self) -> u64 {
        Node::<Hosted<PlatformMachine>>::now_ms()
    }
    fn mono_ms(&self) -> u64 {
        temper_host::mono_ms()
    }
    fn sleep(&self, ms: u64) -> Going<()> {
        Box::pin(async move { Node::<Hosted<PlatformMachine>>::wait_ms(ms) })
    }
    fn ask(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded> {
        let (node, actor) = (self.node.clone(), actor.to_owned());
        Box::pin(async move { asked_ended(node.ask(&actor, &body)) })
    }
    fn ask_for_a_request(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded> {
        let (node, actor) = (self.node.clone(), actor.to_owned());
        Box::pin(async move { asked_ended(node.ask_for_a_request(&actor, &body)) })
    }
    fn beside<T: Send + 'static>(&self, work: Going<T>) -> Going<T> {
        Box::pin(on_a_thread(move || run_here(work)))
    }
    /// A typed view of the node's own work, said in its own text, `what label=value…`, the one form a view takes in
    /// serve's log (S-OBSERVE-01, S-DOOR-09). Serve names no I/O beyond its declared inputs, so it says it. A view in a
    /// request's trace is a span of that trace (S-OBSERVE-04), which goes to the collector's file with the moves and is
    /// said nowhere else, so each step is in its trace once.
    fn tell(&self, view: &View<'_>) {
        let traced = view
            .fields
            .iter()
            .any(|(label, shown)| *label == "trace_id" && matches!(shown, Shown::Trace(_)));
        match &self.moves {
            Some(moves) if traced => {
                let Ok(()) = TelemetryWriter::to(|line: Vec<u8>| moves.add(&line)).write(view);
            }
            _ => say(&view.to_string()),
        }
    }
}

impl OutsideIo for ServeIo {
    /// On a thread of its own, which a gate ends early: dropped, the wait opens its gate, so the thread ends at once
    /// rather than sleeping on to the wait's end (`on_a_thread` runs what is dropped on to its end). With no thread to be
    /// had, `on_a_thread` runs the wait where it is first polled, to its end, as it runs every call beside.
    fn after(&self, ms: u64) -> Going<()> {
        let dropped = OpensWhenDropped(Ready::not_yet());
        let gate = dropped.0.clone();
        let slept = on_a_thread(move || gate.wait_within(Duration::from_millis(ms)));
        Box::pin(async move {
            let _dropped = dropped;
            slept.await;
        })
    }
    fn keep_loaded(&self, actor: &str, keep: bool) {
        self.node.keep_loaded(actor, keep);
    }
    fn running(&self, actor: &str) -> Result<RunningScope, InputError> {
        mint_running(actor)
    }
    /// Over this host's network, trusting what its operator named, on the work's own thread (`beside`).
    fn send(&self, bundle: (&[Integration], &[ModuleContract]), refused: &[&str], call: EgressCall) -> Going<Outcome> {
        let egress = Egress::new(Client::on_this_host(&self.trusted, &self.open), bundle, refused);
        Box::pin(async move { call.through(&egress).await })
    }
    /// A vault of the node's own store, made for this read: a read draws nothing, so node and life name no draw. A node
    /// started with no `--vault-store` keeps no vault, and holds no value.
    fn read_key(&self, key: &VaultKey, version: u64, call: EgressCall) -> Going<Option<EgressCall>> {
        let vault = vault_of(self.vault_at.as_ref(), (0, 0), (&self.trusted, &self.open))
            .ok()
            .flatten();
        let key = key.clone();
        Box::pin(async move {
            match vault {
                Some(vault) => vault.key(&key, version, call).await,
                None => Some(call),
            }
        })
    }
    fn files_for_the_index(&self, prefix: &str) -> Going<Option<Vec<(String, StoredAt)>>> {
        let (node, prefix) = (self.node.clone(), prefix.to_owned());
        Box::pin(async move { files_for_the_index(&node, &prefix) })
    }
    fn files_for_named_index(
        &self,
        _app_prefix: &str,
        index: &str,
        under: &str,
    ) -> Going<Option<Vec<(String, StoredAt)>>> {
        let (node, index, under) = (self.node.clone(), index.to_owned(), under.to_owned());
        Box::pin(async move { files_for_named_index(&node, &index, &under) })
    }
}

impl InterceptIo for ServeIo {
    fn has_files(&self, actor: &str) -> Going<Option<bool>> {
        let (node, actor) = (self.node.clone(), actor.to_owned());
        Box::pin(async move { node.has_files(&actor) })
    }
    fn knows_files(&self, actor: &str) -> bool {
        self.node.knows_files(actor)
    }
    fn board_get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.node.board_get(key)
    }
    /// A caller's ask goes to its actor through `Node::ask_for_a_request`, ahead of the node's own.
    fn hand_on(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded> {
        self.ask_for_a_request(actor, body)
    }
    fn woke(&self, actor: &str, within: (u64, u64)) -> Option<WakeTimes> {
        self.node.woke(actor, within)
    }
    fn tell_the_pointers(&self, (key, value): (Vec<u8>, Vec<u8>)) {
        self.node.board_put(&key, &value);
    }
}

/// Everything `--app` does, here alone, so that removing it is deleting this module and its flag (decision 193 (c)): a
/// boot-time load of the bundle a verdict names, which writes nothing to the log, and no app source, since what it names
/// is a verdict, not a bundle's bytes for the install checks (decision 190).
mod startup {
    use std::collections::BTreeMap;

    use temper_api::Api;
    use temper_host::grants::NodeGrants;
    use temper_io::{read_text, say};
    use temper_ir::bundle::SOURCE_BUNDLE_FILE;
    use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
    use temper_kernel::admitted::{Load, decide_load};
    use temper_kernel::commit::Serving;
    use temper_kernel::control::CONTROL_ACTOR;
    use temper_kernel::scope::{AppScope, RunningScope, Scoped, ScopedMap, mint_running};
    use temper_kernel::served::{HeldBundle, NodeBundles};
    use temper_wasm::{AppModules, ModuleHost, NamedArtefact};
    use temperd_runtime::node::file_under;

    use super::{StatedFires, WillNotServe, as_loaded, load_app_from_dir, modules, verdicts_on};
    use temper_host::node_task::record_specs_of;
    use temper_host::outside::AppHeld;
    use temper_ir::values::Name;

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

    /// One started app's key prefix paired with its `(record, root_record)` index definitions.
    pub type AppRecords = (String, Vec<(Name, Name)>);

    /// Bundles, outside-work handles, and per-record index definitions loaded from `--app`.
    pub type LoadedApps = (NodeBundles, Vec<AppHeld>, Vec<AppRecords>);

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
        /// its control actor is what the scope parser mints from, as for its bundle.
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
        /// picks its scope: what the runtime would call its control actor is what the scope parser mints from.
        pub fn bundles(
            &self,
            overdue_fires: &[StatedFires],
            api: &mut Api,
            (host, grants): (&ModuleHost, &mut NodeGrants),
        ) -> Result<LoadedApps, WillNotServe> {
            let mut bundles = NodeBundles::default();
            let mut outside_work = Vec::new();
            let mut started_records = Vec::new();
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
                let serving = Serving {
                    bundle: app.bundle.clone(),
                    control_position: 0,
                };
                // Loads once from verified `source.bundle` via `temper-load` (or legacy `verdict.stored` when absent).
                // Bytes that don't read fail the app's actors alone, typed, and describe nothing.
                let (decoded, source) = match load_app_from_dir(&app.bundle, &verdict, &app.verdicts) {
                    Ok((decoded, source)) => {
                        let held = grants.hold(&control.app(), HeldBundle::of(decoded.clone(), serving.clone()));
                        bundles.hold(&control.app(), held);
                        (decoded, source)
                    }
                    Err(why) => {
                        let held = grants.hold(&control.app(), HeldBundle::unreadable(serving, why));
                        bundles.hold(&control.app(), held);
                        say(&format!(
                            "serve: {} does not read, so it serves {} nothing: {why:?}",
                            app.bundle, app.prefix
                        ));
                        continue;
                    }
                };
                match AppModules::load(host, &decoded, &artefacts_named(app, &verdict)?) {
                    Ok(modules) => outside_work.push(AppHeld {
                        prefix: app.prefix.clone(),
                        app: control.app(),
                        bundle: Some(app.bundle.clone()),
                        integrations: decoded.integrations.clone(),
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
                let specs = record_specs_of(&decoded);
                if !specs.is_empty() {
                    started_records.push((app.prefix.clone(), specs));
                }
                let beside = artefact_files(app, &verdict, source);
                api.hold(&app.bundle, decoded, Some(verdict), beside);
                say(&format!(
                    "serve: {} serves {}, as a verdict holds it",
                    app.prefix, app.bundle
                ));
            }
            Ok((bundles, outside_work, started_records))
        }
    }

    /// The verdict that lets this node load an app, if one does (C-15, S-EVOLVE-08).
    fn verdict_to_serve(app: &NamedApp) -> Result<Option<VerdictRecord>, WillNotServe> {
        let records = verdicts_on(&app.bundle, &app.verdicts)?;
        let Load::Serve { under, .. } = decide_load(&app.bundle, &THIS_RELEASE, &records) else {
            say(&format!(
                "serve: no verdict lets this node load {}, so it serves {} nothing",
                app.bundle, app.prefix
            ));
            return Ok(None);
        };
        let verdict = records.into_iter().find(|record| record.key == under);
        if verdict.is_none() {
            say(&format!(
                "serve: the verdict that lets this node load {} holds nothing to serve, so it serves {} nothing",
                app.bundle, app.prefix
            ));
        }
        Ok(verdict)
    }

    /// The files this verdict's module lines name beside it, each by its name there and as it is held (hex), plus
    /// the already-verified `source.bundle` when loaded from source, for the API to hand a simulation of the app what
    /// serving loads from.
    fn artefact_files(app: &NamedApp, verdict: &VerdictRecord, source: Option<String>) -> BTreeMap<String, Vec<u8>> {
        let mut files: BTreeMap<String, Vec<u8>> = verdict
            .modules
            .iter()
            .filter_map(|line| {
                let file = format!("{}.artefact", line.split_once(' ')?.1);
                let held = read_text(&file_under(&app.verdicts, &[&file])).ok()?;
                Some((file, held.into_bytes()))
            })
            .collect();
        if let Some(source) = source {
            files.insert(SOURCE_BUNDLE_FILE.to_owned(), source.into_bytes());
        }
        files
    }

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
