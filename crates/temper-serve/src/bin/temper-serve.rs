//! `temper-serve`: one real node on a real bucket and real disk, answering the routes over plain HTTP.
//!
//! It starts as `temper-serve --node <number> --listen <address> --bucket-endpoint <url> --bucket <name>
//! --bucket-keys <file> --data <directory> --root-key <file> --platform-issuer <file> --messaging <address>
//! --node-authority <file> --node-certificate <file> --node-key <file>`, with `--stores <directory>`,
//! `--vault-store <url>`, `--egress-authorities <file>` and any number of `--app <app's key prefix> <bundle's hash>
//! <verdicts directory>` if told.
//!
//! It decides nothing: [`temper_api`] says what a request asks, the node's actors say what comes of it, and a verdict
//! only admission wrote says what this node loads and holds it (C-15), as the IR's canonical bytes, so nothing here reads
//! a skin (S-EVOLVE-08). A node learns an app while it runs: admission writes to the app's own store, under `--stores` by
//! the app's key prefix (decision 82), a deploy names what is there, and this node takes up its app's pointer on a thread
//! of its own (S-VERIFY-02, S-EVOLVE-03, [`temper_host::pointers`]). `--app` starts it holding one bundle already.
//! What is thin here is in `docs/NOT-WIRED.md` and `docs/FIRST-RUN.md`. It says what it was built from (C-13) as it starts,
//! and `temper-serve --built-from` says only that.

use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::Arc;

use temper_api::http::{Framing, frame, framed};
use temper_api::{Admitting, Api, ApiAnswer, ApiRequest, FindsBundles, Turn};
use temper_egress::authorities::Authorities;
use temper_egress::client::Client;
use temper_egress::vault::{Draws, Vault};
use temper_host::door::{AtTheDoor, at_the_door};
use temper_host::pointers::{Asked as AskedOfActor, NodeFacts, NodeWork, OpenWork, Pointers, Standing};
use temper_host::{BundleStore, FollowsGrants, Given, Hosted};
use temper_io::listen::{Reading, take_requests};
use temper_io::{ExitCode, IoFailure, arguments, files_in, read_text, say};
use temper_ir::built_from;
use temper_ir::encoding::from_ir_bytes;
use temper_ir::hash::{Hash, bundle_hash, bytes_of_hex, sha256};
use temper_ir::kinds::App;
use temper_ir::limits::{BOOT_ASK_AGAIN, Count, DepthLeft, POINTER_TURN_EVERY, RECURSION, WAKE_SCAN_EVERY};
use temper_ir::values::{Name, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{Load, decide_load, verdicts_among};
use temper_kernel::commit::{MoveReply, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlRequest};
use temper_kernel::grants::{AdoptedGrants, FollowedGrants, HeldGrants};
use temper_kernel::keys::{KeyTable, RootKey};
use temper_kernel::outcome::{CallEnded, ReadRequest};
use temper_kernel::overdue::StatedOverdue;
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, a_start_told_on_nothing,
    changes_in_commit, commit_ask,
};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce, NonceBytes};
use temper_kernel::served::{HeldBundle, NodeBundles};
use temper_kernel::start::{ConfiguredIssuer, NodeStarts, OperatorConfig, StartReport};
use temper_wasm::{AppModules, ModuleHost, NamedArtefact};
use temperd_runtime::node::{
    Asked, Confirmed, Latest, Node, NodeMessaging, NodeSettings, Standing as NodeStanding, file_under, run_here,
};
use temperd_s3::PlainSettings;

use crate::outside::AppHeld;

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

/// One app this node is told to serve.
#[derive(Clone, Debug)]
struct NamedApp {
    /// What its handle says every name of it starts with.
    prefix: String,
    /// The hash of the bundle it serves, which every verdict on that bundle names.
    bundle: String,
    /// Where admission journaled its verdicts on this bundle.
    verdicts: String,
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
    /// The one file of authorities, as PEM, whose certificates this node takes from an https address it calls. A node
    /// told of none reaches no https address (decision 143, item 12).
    egress_authorities: Option<String>,
    apps: Vec<NamedApp>,
    overdue_fires: Vec<StatedFires>,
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
            "--egress-authorities" => settings.egress_authorities = Some(next("--egress-authorities takes a file")?),
            "--app" => settings.apps.push(NamedApp {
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
            "every flag but --app, --stores, --vault-store, --egress-authorities and --overdue-fires is needed",
        ));
    }
    let names_an_app = |stated: &StatedFires| settings.apps.iter().any(|app| app.prefix == stated.prefix);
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

/// What this verdict names of each of an app's modules: its hash, and what is held under that name beside the verdicts, as
/// hex, since this program reads text. A file that is not there is no artefact, and what names it is what refuses.
fn artefacts_named(app: &NamedApp, verdict: &VerdictRecord) -> Result<Vec<NamedArtefact>, WillNotServe> {
    let mut artefacts = Vec::new();
    for line in &verdict.modules {
        let named = line.split_once(' ').and_then(|(module, hash)| {
            let module = Name::parse(module).ok()?;
            let named = Hash::of_hex(hash)?.0;
            Some((module, named, hash))
        });
        let (module, named, hash) = named.ok_or(WillNotServe::Malformed("a verdict's module line says no module"))?;
        let held = read_text(&file_under(&app.verdicts, &[&format!("{hash}.artefact")]));
        let bytes = held.ok().and_then(|text| bytes_of_hex(text.trim())).unwrap_or_default();
        artefacts.push(NamedArtefact { module, named, bytes });
    }
    Ok(artefacts)
}

/// Where admission journals its verdicts on this bundle of this app, under the directory of the stores (decision 82).
fn verdicts_of(stores: &str, prefix: &str, bundle: &str) -> String {
    file_under(stores, &[prefix, bundle])
}

/// The verdict that lets this node load this bundle of this app and holds what it serves, if one does (C-15, S-EVOLVE-08).
fn verdict_in(stores: &str, prefix: &str, bundle: &str) -> Option<VerdictRecord> {
    let records = verdicts_on(bundle, &verdicts_of(stores, prefix, bundle)).ok()?;
    let Load::Serve { under, .. } = decide_load(bundle, &THIS_RELEASE, &records) else {
        return None;
    };
    records
        .into_iter()
        .find(|record| record.key == under && record.stored.is_some())
}

/// What a node's bundle store reads, for a bundle this node was not started with.
fn stored_in(stores: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    verdict_in(stores, &app.app_key_prefix(), bundle)?.stored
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

/// What this life of the node has adopted of one app's grants, which its machines read (S-POLICY-04).
#[derive(Clone, Debug, Default)]
struct GrantsHere {
    adopted: Latest<AdoptedGrants>,
    needed: Latest<bool>,
}

impl HeldGrants for GrantsHere {
    fn again(&self) -> Box<dyn HeldGrants> {
        Box::new(self.clone())
    }
    fn adopted(&self) -> Option<AdoptedGrants> {
        self.adopted.read()
    }
    fn adopt(&self, grants: AdoptedGrants) {
        self.adopted.write(grants);
    }
    fn need(&self) {
        self.needed.write(true);
    }
    fn needed(&self) -> bool {
        self.needed.read().unwrap_or(false)
    }
}

/// What this life of the node follows of the grants of each app it finds as it runs, by its control actor's name: an
/// app's control actor that has committed anything has a place here, which a machine of that app decides under.
#[derive(Clone, Debug, Default)]
struct LearnedGrants(Latest<Vec<(String, GrantsHere)>>);

impl LearnedGrants {
    /// What this life keeps of the grants of the app of this control actor, from now on if it kept nothing yet.
    fn of_control(&self, control: &str) -> GrantsHere {
        self.0.change(|all| {
            let all = all.get_or_insert_with(Vec::new);
            if let Some((_, here)) = all.iter().find(|(name, _)| name == control) {
                return here.clone();
            }
            let here = GrantsHere::default();
            all.push((control.to_owned(), here.clone()));
            here
        })
    }

    /// Each app this follows, as a following of its control actor.
    fn followed(&self) -> Vec<FollowedGrants> {
        let all = self.0.read().unwrap_or_default();
        all.into_iter()
            .map(|(control, here)| FollowedGrants::of(control, Box::new(here)))
            .collect()
    }

    /// Those whose control actor this life has not yet heard from.
    fn unheard(&self) -> Vec<FollowedGrants> {
        let all = self.0.read().unwrap_or_default();
        let unheard = all.into_iter().filter(|(_, here)| here.adopted().is_none());
        unheard
            .map(|(control, here)| FollowedGrants::of(control, Box::new(here)))
            .collect()
    }
}

impl FollowsGrants for LearnedGrants {
    fn of_app(&self, app: &ScopeHandle<AppScope>) -> Option<Box<dyn HeldGrants>> {
        let control = format!("{}{CONTROL_ACTOR}", app.app_key_prefix());
        Some(Box::new(self.of_control(&control)))
    }
}

/// The bundles this node starts with. An app is named by the operator's command line, and no request or record picks
/// its scope: what the runtime would call its control actor is what the one door mints from.
fn bundles_of(
    apps: &[NamedApp],
    overdue_fires: &[StatedFires],
    api: &mut Api,
    host: &ModuleHost,
) -> Result<(NodeBundles, Vec<FollowedGrants>, Vec<AppHeld>), WillNotServe> {
    let mut bundles = NodeBundles::default();
    let mut followed = Vec::new();
    let mut outside_work = Vec::new();
    for app in apps {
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
        let mut held = HeldBundle::of_stored(&stored, serving.clone());
        if held.reads_grants() {
            let here = GrantsHere::default();
            followed.push(FollowedGrants::of(
                format!("{}{CONTROL_ACTOR}", app.prefix),
                here.again(),
            ));
            held = held.deciding_under(Box::new(here));
        }
        bundles.hold(&control.app(), held);
        // Its generated API comes from the same bytes through the same decoder. Bytes that don't read fail the app's
        // actors alone, by the line above, and describe nothing.
        if let Ok(decoded) = from_ir_bytes::<App>(&stored, DepthLeft::of(RECURSION)) {
            match AppModules::load(host, &decoded, &artefacts_named(app, &verdict)?) {
                Ok(modules) => outside_work.push(AppHeld {
                    prefix: app.prefix.clone(),
                    app: control.app(),
                    doors: decoded.doors.clone(),
                    modules,
                }),
                // What it found of a module is not what the verdict named, so this app's actors fail alone, typed (C-15).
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
    Ok((bundles, followed, outside_work))
}

/// The app an actor's name is of, as the one door reads a name, so a module call reaches only its own app's modules.
fn app_of(actor: &str) -> Option<ScopeHandle<AppScope>> {
    match mint_running(actor) {
        Ok(RunningScope::Actor(held)) => Some(held.app()),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => None,
    }
}

/// Asks a control actor what its log holds of its app's grants, and adopts the answer.
fn adopt_grants(node: &Node<Hosted<PlatformMachine>>, one: &FollowedGrants, body: &[u8]) {
    one.heard(ended_of(&node.ask(one.control(), body)).reply());
}

/// A node decides under what each app's control actor's log holds (S-POLICY-03, S-POLICY-04), so it hears it before it
/// takes a request, and again each time that log confirms a commit, which on one node is every commit it has. What a
/// request finds still unread is the shell's to ask, as `Shell::answer` does.
fn follow_grants(
    node: &Node<Hosted<PlatformMachine>>,
    followed: &[FollowedGrants],
    (told, learned): (Vec<FollowedGrants>, Option<LearnedGrants>),
) -> impl FnMut(&Confirmed) + Send + 'static {
    for one in followed {
        if let Some(body) = one.ask() {
            adopt_grants(node, one, &body);
        }
    }
    let on_this_node = node.clone();
    move |commit: &Confirmed| {
        for one in told.iter().filter(|one| one.control() == commit.actor) {
            if let Some(body) = one.ask() {
                adopt_grants(&on_this_node, one, &body);
            }
        }
        // An app this node finds as it runs: what its control actor commits is what it decides under, from the first.
        let started_with = told.iter().any(|one| one.control() == commit.actor);
        if let Some(learned) = learned
            .as_ref()
            .filter(|_| !started_with && is_a_control_actor(&commit.actor))
        {
            learned.of_control(&commit.actor);
            for one in learned.followed().iter().filter(|one| one.control() == commit.actor) {
                if let Some(body) = one.ask() {
                    adopt_grants(&on_this_node, one, &body);
                }
            }
        }
    }
}

/// Is this the name of an app's control actor?
fn is_a_control_actor(actor: &str) -> bool {
    matches!(mint_running(actor), Ok(RunningScope::Actor(held)) if held.scope().actor().as_str() == CONTROL_ACTOR)
}

/// The node, the API and what its answers are made with: everything a connection needs.
struct Shell {
    api: Api,
    node: Node<Hosted<PlatformMachine>>,
    apps: Vec<NamedApp>,
    /// Where admission keeps each app's store, by the app's key prefix.
    stores: Option<String>,
    vault: Option<Arc<Vault<RootKey, ShellDraws>>>,
    /// What this node holds of each app's grants that a machine may be waiting on.
    followed: Vec<FollowedGrants>,
    /// What it follows of the grants of each app it found as it ran.
    learned: Option<LearnedGrants>,
    /// What makes each request's nonce its own: a digest of the root key's file, this node, this boot, and how many came
    /// before it. Every node of a cluster seals under the same root key, so a nonce that left out which node made it would
    /// repeat on two nodes that booted in the same millisecond.
    seed: KeyBytes,
    node_number: u64,
    boot: u64,
    requests: AtomicU64,
}

impl Shell {
    fn nonce(&self) -> Nonce {
        let count = self.requests.fetch_add(1, Ordering::Relaxed);
        let mut framed = b"nonce".to_vec();
        framed.extend_from_slice(&self.seed);
        framed.extend_from_slice(&self.node_number.to_be_bytes());
        framed.extend_from_slice(&self.boot.to_be_bytes());
        framed.extend_from_slice(&count.to_be_bytes());
        let mut bytes = NonceBytes::default();
        for (to, from) in bytes.iter_mut().zip(sha256(&framed).0) {
            *to = from;
        }
        Nonce(bytes)
    }

    /// One ask of an actor, through this node's door: on an actor with no files, what leaves nothing gets its answer
    /// with no claim, and a listing that failed is no answer, so nothing is said to be absent (S-CLUSTER-02).
    /// One ask of a start, of the cluster's log. On a log with no files, its read is told what it finds with no claim,
    /// as a caller's is at the door, and nothing of the log's moves is on its way (S-CLUSTER-02). Its record writes, so
    /// it goes to the log, as the door would send it, and so does an ask of a log with files. A listing that failed is
    /// no answer.
    fn ask_at_start(&self, body: &[u8], now_ms: u64) -> Option<Vec<u8>> {
        match self.node.has_files(CLUSTER_LOG) {
            None => {
                say(&format!("serve: a listing of {CLUSTER_LOG} failed"));
                None
            }
            Some(true) => reply_of(self.node.ask(CLUSTER_LOG, body)),
            Some(false) => match a_start_told_on_nothing(mint_running(CLUSTER_LOG), body, now_ms) {
                Ok(Some(reply)) => Some(reply),
                Ok(None) => reply_of(self.node.ask(CLUSTER_LOG, body)),
                Err(why) => {
                    say(&format!(
                        "serve: the cluster's log could not read what a start asked: {why:?}"
                    ));
                    None
                }
            },
        }
    }

    fn ask(&self, actor: &str, body: &[u8]) -> Asked {
        let now_ms = Node::<Hosted<PlatformMachine>>::now_ms();
        let listed = self.node.has_files(actor);
        match at_the_door::<PlatformMachine>(
            self.node.given(),
            mint_running(actor),
            (listed, |key: &[u8]| self.node.board_get(key)),
            body,
            now_ms,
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
        for one in &self.followed {
            if let Some(body) = one.next_ask(Node::<Hosted<PlatformMachine>>::now_ms()) {
                adopt_grants(&self.node, one, &body);
            }
        }
        for one in self.learned.iter().flat_map(LearnedGrants::unheard) {
            if let Some(body) = one.ask() {
                adopt_grants(&self.node, &one, &body);
            }
        }
        let mut turn = self
            .api
            .begin(request, Node::<Hosted<PlatformMachine>>::now_ms(), &self.nonce());
        loop {
            match turn {
                Turn::Done(answer) => return answer,
                Turn::Ask(asking) => {
                    if asking.wait_ms > 0 {
                        Node::<Hosted<PlatformMachine>>::wait_ms(asking.wait_ms);
                    }
                    let asked = self.ask(&asking.actor, &asking.body);
                    let ended = ended_of(&asked);
                    if is_of_a_move(&asking.body) {
                        tell_a_moves_end(&asking.actor, ended);
                    }
                    let carried = ended
                        .reply()
                        .is_none_or(|reply| self.carried_out(&asking.actor, &asking.body, reply, &request.body));
                    let ended = if carried { ended } else { CallEnded::MayHaveRun };
                    turn = self.api.heard(asking, ended, Node::<Hosted<PlatformMachine>>::now_ms());
                }
                Turn::Admit(asked) => {
                    let verdict = self.verdict_for(&asked);
                    turn = self
                        .api
                        .admitted(asked, verdict.as_ref(), Node::<Hosted<PlatformMachine>>::now_ms());
                }
            }
        }
    }

    /// What a platform move just committed changed outside every actor, carried out before it is answered: the key
    /// table's keys, and the value its request holds if it wrote a vault key (S-DOOR-03, S-LOG-04). What goes wrong
    /// reads as no answer, and the same request again finds the same commit and carries it out again.
    fn carried_out(&self, log: &str, asked: &[u8], reply: &[u8], value: &[u8]) -> bool {
        if PlatformRequest::from_bytes(asked).is_err() {
            return true;
        }
        let Ok(PlatformReply::Applied { position, .. }) = PlatformReply::from_bytes(reply) else {
            return true;
        };
        let Some(vault) = &self.vault else {
            return !may_seal(asked);
        };
        let Ok(ask) = commit_ask(position) else {
            return false;
        };
        let Some(changes) = ended_of(&self.node.ask(log, &ask)).reply().and_then(changes_in_commit) else {
            return false;
        };
        changes.into_iter().all(|change| {
            let (vault, value) = (Arc::clone(vault), value.to_vec());
            run_here(Box::pin(async move { vault.carry_out(&change, &value).await })).is_ok()
        })
    }

    /// What admission, a program of its own, wrote of this bundle in this app's store: the verdict that lets it load if
    /// there is one, and else the last. This writes none, so no record means none has run.
    fn verdict_for(&self, asked: &Admitting) -> Option<VerdictRecord> {
        let hash = bundle_hash(&asked.bundle);
        let named = self.apps.iter().find(|app| app.prefix == asked.store);
        let verdicts = match (named, &self.stores) {
            (Some(app), _) => app.verdicts.clone(),
            (None, Some(stores)) => verdicts_of(stores, &asked.store, &hash),
            (None, None) => return None,
        };
        let records = verdicts_on(&hash, &verdicts).ok()?;
        if records.is_empty() {
            say(&format!(
                "serve: no verdict lets this node load {hash}, so it serves {} nothing",
                asked.store
            ));
        }
        match decide_load(&hash, &THIS_RELEASE, &records) {
            Load::Serve { under, .. } => records.into_iter().find(|record| record.key == under),
            Load::Refused => records.into_iter().last(),
        }
    }
}

/// Whether this ask writes a vault key, whose value a node with no store has nowhere to put.
fn may_seal(asked: &[u8]) -> bool {
    PlatformRequest::from_bytes(asked).is_ok_and(|request| request.action == PlatformAction::WriteVaultKey)
}

/// The vault's randomness on this node: a digest of the root key's file, this node, this boot and how many came before
/// it, since a program of ours reads no other source, and only who holds the root can work it out.
struct ShellDraws {
    seed: KeyBytes,
    node: u64,
    boot: u64,
    count: AtomicU64,
}

impl Draws for ShellDraws {
    fn draw(&self) -> u64 {
        let count = self.count.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        let mut framed = b"vault".to_vec();
        framed.extend_from_slice(&self.seed);
        framed.extend_from_slice(&self.node.to_be_bytes());
        framed.extend_from_slice(&self.boot.to_be_bytes());
        framed.extend_from_slice(&count.to_be_bytes());
        let mut drawn = [0; size_of::<u64>()];
        for (to, from) in drawn.iter_mut().zip(sha256(&framed).0) {
            *to = from;
        }
        u64::from_be_bytes(drawn)
    }
}

/// The vault this node keeps on the operator's store, if it was told of one: under the root key, in the bucket's name,
/// with [`ShellDraws`] for its randomness.
fn vault_of(
    settings: &Settings,
    seed: KeyBytes,
    (node, boot): (u64, u64),
    trusted: &Authorities,
) -> Result<Option<Arc<Vault<RootKey, ShellDraws>>>, WillNotServe> {
    let Some(store) = &settings.vault_store else {
        return Ok(None);
    };
    let table = KeyTable::new(
        &settings.bucket,
        RootKey::from_configuration(KeyMaterial::from_bytes(seed)),
    )
    .map_err(|_| WillNotServe::Malformed("--bucket is no one segment"))?;
    let draw = ShellDraws {
        seed,
        node,
        boot,
        count: AtomicU64::new(0),
    };
    let client = Client::on_this_host(trusted);
    let vault = Vault::new(client, store, table, draw)
        .map_err(|_| WillNotServe::Malformed("--vault-store is no URL the one parse takes"))?;
    Ok(Some(Arc::new(vault)))
}

/// Whether this ask is of a move's: none of what else an actor is asked, by the forms those are in.
fn is_of_a_move(body: &[u8]) -> bool {
    PlatformRequest::from_bytes(body).is_err()
        && ControlRequest::from_bytes(body).is_err()
        && ReadRequest::from_bytes(body).is_err()
}

/// What a move came to, in the kernel's own terms, for whoever runs this node: only that, as its reply holds no
/// record's data.
fn tell_a_moves_end(actor: &str, ended: CallEnded<'_>) {
    if let Some(Ok(said)) = ended.reply().map(MoveReply::from_bytes) {
        say(&format!("serve: {actor} said {said:?}"));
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

/// What a node's turn at its apps' pointers reads of this node and its bucket.
struct OnThisNode<'a>(&'a Node<Hosted<PlatformMachine>>);

impl NodeFacts for OnThisNode<'_> {
    fn now_ms(&self) -> u64 {
        Node::<Hosted<PlatformMachine>>::now_ms()
    }
    fn open_work(&self, actor: &str) -> OpenWork {
        let open = self.0.open_work(actor);
        OpenWork {
            messages: open.messages.into_iter().collect(),
            no_caller: open.no_caller,
        }
    }
    fn held_under(&self, prefix: &str) -> Vec<String> {
        self.0.held_under(prefix)
    }
    fn stored_under(&self, prefix: &str) -> Vec<String> {
        self.0.stored_under(prefix)
    }
    fn standing(&self, actor: &str) -> Standing {
        match self.0.standing(actor) {
            NodeStanding::Clean => Standing::Clean,
            NodeStanding::Stored => Standing::Stored,
            NodeStanding::Claimed => Standing::Claimed,
            NodeStanding::Older => Standing::Older,
        }
    }
}

/// This node's work for its apps' pointers: what a handler left on its board, a turn at a time, for as long as it runs. A
/// deploy reaches this node here, with no restart.
fn keep_the_pointers(node: &Node<Hosted<PlatformMachine>>) -> Result<(), WillNotServe> {
    let mut pointers = Pointers::default();
    let mut replies: Vec<(AskedOfActor, Option<Vec<u8>>)> = Vec::new();
    node.keep_running(POINTER_TURN_EVERY.value().0, move |node| {
        let board = node.board_rows();
        if board.is_empty() && replies.is_empty() {
            return;
        }
        let heard = core::mem::take(&mut replies);
        let work = match pointers.turn(&board, heard, &OnThisNode(node)) {
            Ok(work) => work,
            Err(why) => {
                say(&format!("serve: a turn at this node's pointers said {}", why.0));
                return;
            }
        };
        for one in work {
            match one {
                NodeWork::Put { key, value } => node.board_put(&key, &value),
                NodeWork::Remove { key } => node.board_remove(&key),
                NodeWork::Load { actor } => node.load(&actor),
                NodeWork::Ask { asked, actor, body } => {
                    replies.push((asked, reply_of(node.ask(&actor, &body))));
                }
            }
        }
    })
    .map_err(node_failed("keeping its pointers"))
}

/// A cluster's first start: what the node asks its log when it boots, which records the issuer the operator named if
/// none is recorded (S-CLUSTER-02).
fn first_start(shell: &Shell, config: &OperatorConfig) {
    let mut starts = NodeStarts::booted_on(config);
    // Nothing to ask now may be an ask's wait to go again, and nothing to ask past that wait is the end of it.
    let mut waited = false;
    loop {
        let now_ms = Node::<Hosted<PlatformMachine>>::now_ms();
        if let Some(ask) = starts.next_ask(now_ms) {
            waited = false;
            let reply = shell.ask_at_start(&ask, now_ms);
            starts.heard(reply.as_deref(), Node::<Hosted<PlatformMachine>>::now_ms());
        } else if waited {
            break;
        } else {
            waited = true;
            Node::<Hosted<PlatformMachine>>::wait_ms(BOOT_ASK_AGAIN.value().0);
        }
    }
    for report in starts.reports() {
        match report {
            StartReport::PlatformIssuerDiffers { stored, configured } => say(&format!(
                "serve: the log's platform issuer is {}, and it stands over the configured {}",
                stored.issuer, configured.issuer
            )),
        }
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
    let (bundles, followed, outside_work) = bundles_of(&settings.apps, &settings.overdue_fires, &mut api, &host)?;
    let mut given = Given::from(bundles);
    let mut learned = None;
    if let Some(stores) = &settings.stores {
        let following = LearnedGrants::default();
        given = given
            .finding_others_in(BundleStore {
                at: stores.clone(),
                read: stored_in,
            })
            .following_grants_by(Box::new(following.clone()));
        learned = Some(following);
        api.find_others_in(Box::new(AdmissionStores(stores.clone())));
    }
    let node = Node::start(
        NodeSettings {
            node: node_number,
            root: settings.data.clone(),
            bucket_endpoint: settings.bucket_endpoint.clone(),
            bucket_name: settings.bucket.clone(),
            bucket_keys,
            scan_ms: WAKE_SCAN_EVERY.value().0,
            messaging,
        },
        given,
    )
    .map_err(node_failed("starting the node"))?;
    keep_the_pointers(&node)?;
    let boot = Node::<Hosted<PlatformMachine>>::now_ms();
    // The authorities every https call of this node trusts, read once (decision 143, item 12).
    let trusted = match &settings.egress_authorities {
        Some(file) => Authorities::from_pem(&read("the egress authorities", file)?).map_err(|_| {
            WillNotServe::Malformed("--egress-authorities holds a block that is no authority's certificate")
        })?,
        None => Authorities::none(),
    };
    let vault = vault_of(&settings, seed, (node_number, boot), &trusted)?;
    let shell = Shell {
        api,
        node,
        apps: settings.apps,
        stores: settings.stores,
        vault,
        followed,
        learned: learned.clone(),
        seed,
        node_number,
        boot,
        requests: AtomicU64::new(0),
    };
    first_start(
        &shell,
        &OperatorConfig {
            platform_issuer: Some(issuer),
        },
    );
    let told = shell.followed.iter().map(FollowedGrants::again).collect();
    let hear_grants = follow_grants(&shell.node, &shell.followed, (told, learned));
    // What each effect's jitter draws from: this boot, under what only this operator's root key says.
    let jitter = sha256(&[seed.as_slice(), boot.to_be_bytes().as_slice()].concat()).0;
    outside::start(
        &shell.node,
        outside_work,
        app_of,
        host.deadline_clock(),
        (jitter, &trusted),
        hear_grants,
    )?;
    say(&format!("serve: listening on {}", settings.listen));
    let reading = |held: &[u8]| match frame(held) {
        Framing::More => Reading::More,
        Framing::Whole(request) => Reading::Whole(request),
        Framing::Refused(answer) => Reading::Answer(framed(&answer)),
    };
    let answering = move |request: ApiRequest| {
        let answer = shell.answer(&request);
        say(&format!("serve: {} {} {}", request.method, request.path, answer.status));
        framed(&answer)
    };
    take_requests(&settings.listen, temper_api::http::busy(), reading, answering).map_err(WillNotServe::Listener)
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

/// A node's outside work on this host (S-WORK-07): the real [`temper_host::node_task::NodeWork`] over the real door and
/// the real module host, each app's own. A wait of any kind gets a thread of its own, since this host's network and a
/// node's ask both hold theirs, so one slow destination delays only its own effect, a destination's deadline can end a
/// wait for it, and a module call runs beside what handlers do, under its limits (S-MODULE-09).
///
/// What it starts from is each commit this node confirms, and what it does then is ask that actor what comes next. What
/// a restart lost is in the logs, and the actor's wake-up behind pending work brings it back here (S-WORK-01).
mod outside {
    use core::future::Future;
    use core::pin::Pin;
    use core::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::task::Context;

    use temper_egress::authorities::Authorities;
    use temper_egress::client::Client;
    use temper_egress::door::{EgressDoor, Outcome};
    use temper_egress::effects::{DoorCall, DoorCalling};
    use temper_host::Hosted;
    use temper_host::node_task::{AskFailed, Asking, NodeSeam, NodeWork, Running, Waiting};
    use temper_ir::hash::sha256;
    use temper_ir::kinds::door::Door;
    use temper_ir::limits::{Count, MODULE_DEADLINE_TICK, Milliseconds};
    use temper_ir::values::{Name, Value};
    use temper_kernel::control::CONTROL_ACTOR;
    use temper_kernel::module_call::{FailedCall, ModuleDoor, ModuleEnded, RunStopped};
    use temper_kernel::platform::PlatformMachine;
    use temper_kernel::scope::{AppScope, ScopeHandle, ScopedMap};
    use temper_kernel::seal::KeyBytes;
    use temper_wasm::{AppModules, DeadlineClock};
    use temperd_runtime::node::{Asked, Confirmed, Node, on_a_thread, run_here};

    use super::{WillNotServe, node_failed};

    type ThisNode = Node<Hosted<PlatformMachine>>;

    /// The node part of what one app's outside work needs. Each pass and each call has a clone of its own, and no two share
    /// a door.
    struct OnThisHost {
        node: ThisNode,
        doors: Vec<Door>,
        door: EgressDoor,
        /// The authorities this node's https calls trust, as its operator named them.
        trusted: Authorities,
        modules: ModulesHere,
        /// What makes each draw of jitter its own: a digest of the root key's file and this boot.
        seed: KeyBytes,
        draws: AtomicU64,
    }

    impl OnThisHost {
        /// It takes its authorities whole and copies nothing, so `clone` calls this and this never calls back: a copy is the
        /// caller's to make.
        fn of(node: ThisNode, doors: &[Door], modules: ModulesHere, (seed, trusted): (KeyBytes, Authorities)) -> Self {
            Self {
                node,
                door: EgressDoor::new(Client::on_this_host(&trusted), doors, &[]),
                trusted,
                doors: doors.to_vec(),
                modules,
                seed,
                draws: AtomicU64::new(0),
            }
        }

        fn drawn(&self) -> KeyBytes {
            let mut fed = self.seed.to_vec();
            fed.extend_from_slice(&self.draws.fetch_add(1, Ordering::Relaxed).to_be_bytes());
            sha256(&fed).0
        }
    }

    impl Clone for OnThisHost {
        fn clone(&self) -> Self {
            Self::of(
                self.node.clone(),
                &self.doors,
                self.modules.clone(),
                (self.drawn(), self.trusted.clone()),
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

        fn random(&self) -> u64 {
            let mut bytes = 0_u64.to_be_bytes();
            for (to, from) in bytes.iter_mut().zip(self.drawn()) {
                *to = from;
            }
            u64::from_be_bytes(bytes)
        }

        fn send(&self, call: DoorCall) -> DoorCalling<'_> {
            let seam = self.clone();
            Box::pin(on_a_thread(move || {
                let going: Pin<Box<dyn Future<Output = Outcome> + Send>> =
                    Box::pin(async move { call.through(&seam.door).await });
                run_here(going)
            }))
        }

        /// This node has no way yet to keep an actor loaded, so the wake-up behind what is pending brings it back.
        fn keep_loaded(&self, _actor: &str, _keep: bool) {}

        /// A call reaches the modules of its actor's own app, or none, and fails as one that could not be made. A calling
        /// module's run goes on its thread to the end, waiting there on each door call.
        fn run_module<'a>(
            &'a self,
            actor: &'a str,
            module: &'a Name,
            input: &'a Value,
            door: Box<dyn ModuleDoor>,
        ) -> Running<'a> {
            let going = self.modules.run(actor, module, input, door);
            Box::pin(on_a_thread(move || run_here(going)))
        }
    }

    /// Every app's modules on this node, each reached only through its app's handle, and what says which app an actor's
    /// name is of, from the one door that reads a name.
    #[derive(Clone)]
    struct ModulesHere {
        held: Arc<ScopedMap<AppModules>>,
        app_of: fn(&str) -> Option<ScopeHandle<AppScope>>,
    }

    impl ModulesHere {
        /// A call of a module of this actor's own app, or of none, which fails as a call that could not be made.
        fn run(&self, actor: &str, module: &Name, input: &Value, door: Box<dyn ModuleDoor>) -> Ran {
            let (held, app) = (Arc::clone(&self.held), (self.app_of)(actor));
            let (module, input) = (module.clone(), input.clone());
            Box::pin(async move {
                match app.as_ref().and_then(|app| held.get(app)) {
                    Some(modules) => modules.run(&module, &input, door).await,
                    None => Ok((ModuleEnded::Failed(FailedCall::CouldNotCall), Count(0))),
                }
            })
        }
    }

    /// A module call or a calling module's run under way, which owns all it reads.
    type Ran = Pin<Box<dyn Future<Output = Result<(ModuleEnded, Count), RunStopped>> + Send>>;

    /// One app's outside work: every name of it starts with its prefix.
    struct AppsWork {
        prefix: String,
        control: String,
        work: NodeWork<OnThisHost>,
    }

    /// What this node's outside work holds of one app: its key prefix and handle, its doors and its modules.
    pub struct AppHeld {
        pub prefix: String,
        pub app: ScopeHandle<AppScope>,
        pub doors: Vec<Door>,
        pub modules: AppModules,
    }

    /// Starts this node's outside work: each app here, what says which app an actor is of, the clock its module calls'
    /// deadlines count, a seed of jitter with the authorities its https calls trust, and what else hears of each commit,
    /// since a node tells one reader. An app that
    /// declares no destination and no module can ask nothing, so its commits cost nothing here.
    pub fn start(
        node: &ThisNode,
        apps: Vec<AppHeld>,
        app_of: fn(&str) -> Option<ScopeHandle<AppScope>>,
        clock: DeadlineClock,
        (seed, trusted): (KeyBytes, &Authorities),
        mut hear_commit: impl FnMut(&Confirmed) + Send + 'static,
    ) -> Result<(), WillNotServe> {
        // What each app's bundle declares of its doors is copied whole, and nothing here writes one (S-EVOLVE-08).
        let asking: Vec<(String, Vec<Door>)> = apps
            .iter()
            .filter(|app| !app.modules.is_empty() || app.doors.iter().any(|door| matches!(door, Door::Destination(..))))
            .map(|app| (app.prefix.clone(), app.doors.clone()))
            .collect();
        let mut held = ScopedMap::new();
        for app in apps {
            held.insert(&app.app, app.modules);
        }
        let modules = ModulesHere {
            held: Arc::new(held),
            app_of,
        };
        let mut works: Vec<AppsWork> = asking
            .into_iter()
            .map(|(prefix, doors)| AppsWork {
                control: format!("{prefix}{CONTROL_ACTOR}"),
                work: NodeWork::new(OnThisHost::of(
                    node.clone(),
                    &doors,
                    modules.clone(),
                    (seed, trusted.clone()),
                )),
                prefix,
            })
            .collect();
        // A module call stops at its deadline only if this goes on (S-MODULE-09). It never ends, and dies with the process.
        let mut ticking: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(on_a_thread(move || {
            loop {
                ThisNode::wait_ms(MODULE_DEADLINE_TICK.value().0);
                clock.tick();
            }
        }));
        node.run_off_handlers(move |commit: Option<Confirmed>, turn: &mut Context<'_>| {
            let _started = ticking.as_mut().poll(turn).is_ready();
            if let Some(commit) = commit {
                hear_commit(&commit);
                let Confirmed { actor, epoch, .. } = commit;
                let its_app = works.iter_mut().find(|app| actor.starts_with(&app.prefix));
                if let Some(app) = its_app.filter(|app| actor != app.control) {
                    app.work.heard(&actor, epoch);
                }
            }
            for app in &mut works {
                app.work.turn(turn);
            }
        })
        .map_err(node_failed("running off its handlers"))
    }
}
