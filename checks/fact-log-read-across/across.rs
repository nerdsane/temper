//! `checks/49-fact-log-read-across` (S-LOG-10, S-LOG-11, S-COMMIT-03): a fact log one release wrote, read by another.
//! A release that keeps checkpoints of platform and control logs stores a checkpoint, puts each commit's receipt in a
//! dedup bucket and takes out the commits before the checkpoint. A release a node can roll back to, or run beside it,
//! must read that log as the release that wrote it does: the same receipt for a key asked again, the same fact for a
//! read, the same commit for a node that carries a commit out (`temper_api::shell::carried_out`), and the same answer
//! to its next write. And a log a release before wrote, with no checkpoint, must read the same at the release after.
//! The other way too: whatever a release stores, the release live before it must read the same, so a node can roll
//! back to it.
//!
//! The program writes a log with the release it is built at and keeps what that release answered, then reads the kept
//! log with the release it is built at, each on the kernel's own machines over an in-memory store: `PlatformMachine` on
//! its node for a tenant's log, and `ServedMachine` on its node, with its policy's own authorizer, for an app's control actor,
//! both under production's profile, the one every production node runs: a release that divides its dedup buckets
//! by profile keeps 1,024 under it, as many as a release that has no profile keeps, so each reads the other's
//! buckets. Under the small-cap profile a release that divides them keeps 16, and a release with none, reading those,
//! looks each key up in a bucket it was never put in and makes its move again; no production actor's database is
//! written under one profile and read under the other.
//!
//! The tenant's log: the cluster's log makes a tenant and claims a pair for it, the tenant's log binds the pair, a
//! person makes an app and the platform writes one vault key of it, then 600 writes set the binding's agent kinds, one
//! every five minutes. Asked after: each of those keys again (the setup's, the first, a middle and the last fill
//! write), the binding, the app, the apps and the vault entry, the commit of the bind, the vault write and the first and
//! last fill writes read by position and key and by position alone, and three new writes: the agent kinds again, the
//! vault key again and a second app. Before those asks the platform writes a second vault key and, where the release
//! has a removal of one (`delete_vault_key` among `PlatformAction::ALL`), removes it; a read of it is asked too.
//!
//! The control log: the platform records the app's maker, who proposes, admits and deploys its first bundle, and a
//! person asks a decision of the app; then 600 writes, one every five minutes: the maker gives a role and takes it again,
//! one person after another, holds the app, releases it and holds it again early on, and proposes again every 100
//! writes; then the maker deletes the app. A release that stores deletes commits it and its pointer stands retired
//! there, and a release that holds them back refuses it. 93c13de47 and da97cd1b4 commit it as a decision that retires
//! nothing, and every release reads their log as they do: the app stays served and takes changes. Asked after: the
//! pointer, the grants, the first proposal's admission, the deploy's answer, the maker's last two proposals under their
//! keys, the pending decision, the last proposal and the last grant given asked again, and a new grant.
//!
//! A record actor, as a node hosts it (`PlatformMachine` serving the app's bundle and following its node's pointer): a
//! ticket's `Hold` arms a timer, `Again` moves follow until a checkpoint takes the hold's commit out, the app is held,
//! and the timer comes due and is delivered while it is held. Asked after, each once the app is served again and every
//! timer due is delivered: the hold, the first and the last `Again` again, and an `Again` under a new key.
//!
//! The app's index actor, on its node as well: fed the ticket's rows after the hold and after the moves, as a node's task
//! feeds it. Asked after: the tickets with their count, and the first by id downward.
//!
//! Each log is put in an actor's database through temperd's storage, as a handler's calls put it, and its first file and
//! a snapshot of every row and timer are kept as that storage puts them in the bucket. A reading release restores each
//! log from those files with its own storage (`image_of`: the plan, and the database they rebuild) and asks what it
//! restored; a log restored to other rows or timers than its writer stored is broken.
//!
//! Every file read lists what its logs hold, read with the reading release's own code: the rows under each prefix, each
//! checkpoint's form, each commit's move and what it changed outside every actor. A commit the reading release cannot
//! read, or a platform move it does not know, is broken. Writing lists this release's platform actions the tenant's log
//! holds no commit of, so what the check does not write is said.
//!
//! Each ask runs on a machine started fresh over its own copy of the log, as a node starts one after an upgrade or a
//! rollback, at the time it was first asked. A read of a commit by its position and key that the writing release
//! refused as an input it does not take (a release before keys) is what `carried_out` asks again by position alone: the
//! reading release's answer to the keyed read must carry out what the writer's answer by position alone does.
//!
//! - `across write <file>`: writes the four logs and what this release answered into `<file>`.
//! - `across read <file>...`: reads each file's logs with this release and compares; exit 1 if any answer differs.
//! - `across check <dir>`: writes in memory and reads back with this release, then reads every `.rows` file in `<dir>`.
//!
//! A file is text, one item a line, every byte string in hex: `log <name>`, `row <log> <key> <value>`,
//! `board <log> <row> <value>`, `timer <log> <name> <due ms> <payload>`, `snapshot <log> <key> <bytes>` and
//! `ask <log> <time> <what> <request> <reply>`, where `<log>` is `platform`, `control`, `record` or `index`; `#` starts a
//! comment.
//!
//! Exit 1 is a broken promise, and exit 2 a check that could not run.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{
    ActionRef, AppChange, Decision, Grantable, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{Caps, HELD_LOOK_AGAIN, POLICY_WORK};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::Type;
use temper_ir::verdict_record::{Basis, ModuleReviews, PinnedTool, THIS_RELEASE, VerdictKey, VerdictRecord};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::index::{INDEX_ACTOR, ListAsked, ListReply, feed_of, rows_ask};
use temper_kernel::commit::{CommitRecord, KernelCause, KernelMove, MoveReply, MoveRequest, Serving};
use temper_kernel::control::{ControlReply, ControlRequest, GrantAsked};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::platform::{
    CLUSTER_LOG, CallerKind, Int, IssuerAudience, Name, OpaqueId, PlatformAction, PlatformMachine, PlatformRefusal,
    PlatformReply, PlatformRequest, Principal, Value, app_in, app_value, changes_in_commit, field, tenant_in,
    tenant_value,
};
use temper_kernel::policy::AuthorizerFactory;
use temper_kernel::read_models::CHECKPOINT_PREFIX;
use temper_kernel::refusal::Asked;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::served::{FindsTables, HeldBundle, LoadedBundle, NodeBundles, ServedMachine};
use temper_kernel::start::BundleUnreadable;
use temper_kernel::{ActorMachine, DueTimer, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::{CedarAuthorizer, CedarAuthorizers};
use temper_step::TransitionTable;
use temperd_ownership::{Activation, Process};
use temperd_storage::Config as StorageConfig;
use temperd_storage::db::{LocalDisk, image_kv, image_timers, open_image};
use temperd_storage::local::LocalActors;
use temperd_storage::names::{Name as StoredName, image_of, object_key};

const NOW: u64 = 1_800_000_000_000;
/// How far apart the writes are: five minutes, so 600 of them span about two days, well inside the 30-day window.
const STEP: u64 = 5 * 60 * 1000;
/// The writes of each fill: past the first checkpoint and two after it, which a release that keeps them stores every
/// 256 commits while a log's checkpoint is small (`CHECKPOINT_AFTER_COMMITS`).
const FILL: u64 = 600;
/// The keys of the setup's writes on the tenant's log; the fill's keys follow.
const BIND: u64 = 1;
const APP: u64 = 2;
const VAULT: u64 = 3;
const FIRST_FILL: u64 = 4;
/// The input a read of a commit names its key under, at a release that takes one (`field::KEY`).
const KEY_FIELD: &str = "key";
/// The app's control actor, by the name the runtime holds it under.
const CONTROL: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-control";
const BUNDLE_1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const BUNDLE_2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
/// The maker proposes again every this many fill writes.
const PROPOSE_EVERY: u64 = 100;
/// The fill writes that hold the app, release it and hold it again, each with whether it releases.
const HOLDS: [(u64, bool); 3] = [(10, false), (20, true), (30, false)];
/// Every row of a node's board, by the name a file keeps it under.
const BOARD: [NodeRow; 9] = [
    NodeRow::Pointer,
    NodeRow::Barrier,
    NodeRow::Wants,
    NodeRow::Counts,
    NodeRow::Pass,
    NodeRow::Settle,
    NodeRow::Settled,
    NodeRow::Waiting,
    NodeRow::WaitsForGrants,
];

// ---- the store ----

/// One actor's rows, the time its transactions run at, and for an app's control actor the scope its node minted for
/// it and the rows of its node's board.
#[derive(Clone, Default)]
struct Store {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now: u64,
    running: Option<RunningScope>,
    board: Vec<(NodeRow, Vec<u8>)>,
    /// The timer rows the host holds, by name: when each is due and what it delivers.
    timers: BTreeMap<String, (u64, Vec<u8>)>,
}

impl Txn for Store {
    fn in_files(&self) -> Result<temper_kernel::InFiles, MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }
    fn now(&self) -> u64 {
        self.now
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let from = if start > prefix { start } else { prefix };
        Ok(self
            .rows
            .range(from.to_vec()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _: &str, _: u64, _: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], _: u32) -> Result<(), MachineError> {
        self.timers.insert(name.to_owned(), (deadline_ms, payload.to_vec()));
        Ok(())
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.timers.remove(name);
        Ok(())
    }
}

impl OnNode for Store {
    fn running(&self) -> Option<&RunningScope> {
        self.running.as_ref()
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        self.board
            .iter()
            .find(|(at, _)| *at == row)
            .map(|(_, value)| value.clone())
    }
    fn tell_node(&mut self, row: NodeRow, value: &[u8]) {
        self.board.retain(|(at, _)| *at != row);
        self.board.push((row, value.to_vec()));
    }
}

/// The authorizers a node makes of a bundle's policy.
struct Authorizers;

impl AuthorizerFactory for Authorizers {
    type Authorizer = CedarAuthorizer;
    fn authorizer_for(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> Self::Authorizer {
        CedarAuthorizer::serving(app, POLICY_WORK.value(), serving_in)
    }
}

/// A node here: the bundles it was started with, under production's profile, as every production node runs. A stored
/// log never switches caps: an actor's database is written and read under one profile, and production's is the one a
/// log written by one release and read by another meets.
struct OnProductionCaps<'a>(&'a NodeBundles);

impl FindsTables for OnProductionCaps<'_> {
    fn held(&self, app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        self.0.held(app)
    }
    fn follows(&self, app: &ScopeHandle<AppScope>) -> bool {
        self.0.follows(app)
    }
    fn table_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<TransitionTable, BundleUnreadable>> {
        self.0.table_of(app, bundle)
    }
    fn loaded_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<LoadedBundle, BundleUnreadable>> {
        self.0.loaded_of(app, bundle)
    }
    fn caps(&self) -> Caps {
        Caps::Production
    }
}

impl Store {
    fn at(now: u64) -> Self {
        Self { now, ..Self::default() }
    }

    /// Runs one handler in one transaction, as the runtime does: kept if it answers, nothing kept if it fails.
    fn transact(&mut self, run: impl FnOnce(&mut Self) -> Result<Vec<u8>, MachineError>) -> Result<Vec<u8>, String> {
        let mut open = self.clone();
        let reply = run(&mut open).map_err(|why| why.0)?;
        *self = open;
        Ok(reply)
    }

    /// A tenant's log's machine, started over this store as a node starts it.
    fn started(&mut self, log: &str) -> Result<PlatformMachine, String> {
        let running = mint_running(log).map_err(|why| format!("{why:?}"))?;
        let mut machine = PlatformMachine::default();
        machine.runs_in(Ok(running.clone())).map_err(|why| why.0)?;
        let mut open = self.clone();
        machine.start(&mut open).map_err(|why| why.0)?;
        machine
            .recovered(Some(&running), &mut open)
            .map_err(|why| why.word().to_owned())?;
        *self = open;
        Ok(machine)
    }

    /// What a tenant's log's machine answers this request, as its node asks it: on its node first, which hands the
    /// machine its node's profile, then as the log's own.
    fn handle(&mut self, machine: &mut PlatformMachine, request: &[u8]) -> Result<Vec<u8>, String> {
        self.transact(|store| {
            match machine.handle_on_node(request, &OnProductionCaps(&NodeBundles::default()), &Authorizers, store) {
                Some(replied) => replied,
                None => machine.handle(request, store),
            }
        })
    }

    /// The app's control actor's machine, started over this store as its node starts it.
    fn control_started(&mut self, bundles: &NodeBundles) -> Result<ServedMachine, String> {
        let running = mint_running(CONTROL).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(actor) = &running else {
            return Err(format!("{CONTROL} names no actor"));
        };
        let mut machine = ServedMachine::default();
        machine.serves(&OnProductionCaps(bundles), actor);
        self.running = Some(running.clone());
        let mut open = self.clone();
        machine
            .recovered(Some(&running), &mut open)
            .map_err(|why| why.word().to_owned())?;
        *self = open;
        Ok(machine)
    }

    /// What the control actor's machine answers this request on its node.
    fn ask_control(
        &mut self,
        machine: &mut ServedMachine,
        bundles: &NodeBundles,
        body: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.transact(|store| {
            machine
                .handle_on_node(body, &OnProductionCaps(bundles), &Authorizers, store)
                .unwrap_or_else(|| {
                    Err(MachineError(
                        "the control actor's machine took no request on its node".to_owned(),
                    ))
                })
        })
    }
}

// ---- what a file keeps ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Log {
    Platform,
    Control,
    Record,
    Index,
}

impl Log {
    const ALL: [Self; 4] = [Self::Platform, Self::Control, Self::Record, Self::Index];

    const fn word(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::Control => "control",
            Self::Record => "record",
            Self::Index => "index",
        }
    }

    fn of(word: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|log| log.word() == word)
            .ok_or_else(|| format!("{word} is no log"))
    }
}

/// Requests to ask of a written log, each by what it asks.
type Requests = Vec<(String, Vec<u8>)>;

/// One request asked of a written log, and what the release that wrote it answered.
#[derive(Clone)]
struct Ask {
    log: Log,
    now: u64,
    what: String,
    request: Vec<u8>,
    reply: Vec<u8>,
}

/// Both logs as a release wrote them, and what it answered asked after.
#[derive(Clone, Default)]
struct Written {
    tenant_log: String,
    platform: Store,
    control: Store,
    record: Store,
    index: Store,
    /// The snapshot files the writer's storage put in the bucket for each log, each under its key there.
    snapshots: Vec<(Log, String, Vec<u8>)>,
    asks: Vec<Ask>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!("{text} is no hex"));
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).map_err(|why| format!("{text} is no hex: {why}")))
        .collect()
}

fn board_name(row: NodeRow) -> String {
    format!("{row:?}")
}

impl Written {
    const fn store(&self, log: Log) -> &Store {
        match log {
            Log::Platform => &self.platform,
            Log::Control => &self.control,
            Log::Record => &self.record,
            Log::Index => &self.index,
        }
    }

    const fn store_mut(&mut self, log: Log) -> &mut Store {
        match log {
            Log::Platform => &mut self.platform,
            Log::Control => &mut self.control,
            Log::Record => &mut self.record,
            Log::Index => &mut self.index,
        }
    }

    fn text(&self) -> String {
        let mut out =
            String::from("# fact logs as one release wrote them and what it answered (checks/fact-log-read-across)\n");
        let _ = writeln!(out, "log {}", hex(self.tenant_log.as_bytes()));
        for log in Log::ALL {
            let store = self.store(log);
            for (key, value) in &store.rows {
                let _ = writeln!(out, "row {} {} {}", log.word(), hex(key), hex(value));
            }
            for (row, value) in &store.board {
                let _ = writeln!(out, "board {} {} {}", log.word(), board_name(*row), hex(value));
            }
            for (name, (due_ms, payload)) in &store.timers {
                let _ = writeln!(
                    out,
                    "timer {} {} {due_ms} {}",
                    log.word(),
                    hex(name.as_bytes()),
                    hex(payload)
                );
            }
        }
        for (log, key, bytes) in &self.snapshots {
            let _ = writeln!(out, "snapshot {} {} {}", log.word(), hex(key.as_bytes()), hex(bytes));
        }
        for ask in &self.asks {
            let _ = writeln!(
                out,
                "ask {} {} {} {} {}",
                ask.log.word(),
                ask.now,
                hex(ask.what.as_bytes()),
                hex(&ask.request),
                hex(&ask.reply)
            );
        }
        out
    }

    fn parse(text: &str) -> Result<Self, String> {
        let mut written = Self::default();
        for line in text
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        {
            let parts: Vec<&str> = line.split(' ').collect();
            match parts.as_slice() {
                ["log", name] => {
                    written.tenant_log = String::from_utf8(unhex(name)?).map_err(|why| why.to_string())?;
                }
                ["row", log, key, value] => {
                    written.store_mut(Log::of(log)?).rows.insert(unhex(key)?, unhex(value)?);
                }
                ["board", log, row, value] => {
                    let row = BOARD
                        .into_iter()
                        .find(|known| board_name(*known) == *row)
                        .ok_or_else(|| format!("{row} is no row of a node's board"))?;
                    written.store_mut(Log::of(log)?).board.push((row, unhex(value)?));
                }
                ["timer", log, name, due_ms, payload] => {
                    let name = String::from_utf8(unhex(name)?).map_err(|why| why.to_string())?;
                    let due_ms = due_ms.parse().map_err(|why| format!("{due_ms} is no time: {why}"))?;
                    written
                        .store_mut(Log::of(log)?)
                        .timers
                        .insert(name, (due_ms, unhex(payload)?));
                }
                ["snapshot", log, key, bytes] => {
                    let key = String::from_utf8(unhex(key)?).map_err(|why| why.to_string())?;
                    written.snapshots.push((Log::of(log)?, key, unhex(bytes)?));
                }
                ["ask", log, now, what, request, reply] => written.asks.push(Ask {
                    log: Log::of(log)?,
                    now: now.parse().map_err(|why| format!("{now} is no time: {why}"))?,
                    what: String::from_utf8(unhex(what)?).map_err(|why| why.to_string())?,
                    request: unhex(request)?,
                    reply: unhex(reply)?,
                }),
                _ => return Err(format!("a line that reads as nothing: {line}")),
            }
        }
        if written.tenant_log.is_empty() || written.asks.is_empty() {
            return Err("a file that names no tenant's log or asks nothing".to_owned());
        }
        Ok(written)
    }
}

// ---- the tenant's log ----

fn text(said: &str) -> Value {
    Value::Text(said.into())
}

fn number(position: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(position)))
}

fn input<const N: usize>(fields: [(&str, Value); N]) -> Vec<(String, Value)> {
    fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}

fn platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

fn person(id: &str) -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new(id.to_owned()), None)
}

fn asked(
    key: u64,
    action: PlatformAction,
    input: Vec<(String, Value)>,
    principal: Principal,
    under: Option<&IssuerAudience>,
) -> Result<Vec<u8>, String> {
    let request = PlatformRequest {
        key,
        action,
        input,
        principal,
        verified_under: under.cloned(),
    };
    request.to_bytes().map_err(|why| why.0)
}

fn applied_at(reply: &[u8]) -> Option<u64> {
    match PlatformReply::from_bytes(reply) {
        Ok(PlatformReply::Applied { position, .. }) => Some(position),
        _ => None,
    }
}

fn name(word: &str) -> Result<Name, String> {
    Name::parse(word).map_err(|why| format!("{word} is no name: {why:?}"))
}

fn made_field<'a>(made: &'a BTreeMap<Name, Value>, wanted: &str) -> Result<&'a Value, String> {
    made.get(&name(wanted)?)
        .ok_or_else(|| format!("no {wanted} in {made:?}"))
}

/// A key set of one key on P-256.
fn keys() -> Result<Value, String> {
    let key = BTreeMap::from([
        (name("kid")?, text("k1")),
        (name("crv")?, text("P-256")),
        (
            name("x")?,
            text("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296"),
        ),
        (
            name("y")?,
            text("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"),
        ),
    ]);
    Ok(Value::List(vec![Value::Record(key.into())]))
}

/// The cluster's log makes a tenant and claims the pair for it: the tenant's log's name and the claim's position.
fn a_tenant(pair: &IssuerAudience) -> Result<(String, u64), String> {
    let mut cluster = Store::at(NOW);
    let mut machine = PlatformMachine::default();
    machine.runs_in(mint_running(CLUSTER_LOG)).map_err(|why| why.0)?;
    let made = machine
        .handle(
            &asked(1, PlatformAction::CreateTenant, Vec::new(), platform(), None)?,
            &mut cluster,
        )
        .map_err(|why| why.0)?;
    let Ok(PlatformReply::Applied { made, .. }) = PlatformReply::from_bytes(&made) else {
        return Err(format!("the cluster's log made no tenant: {made:?}"));
    };
    let tenant = tenant_in(made_field(&made, field::TENANT)?).ok_or("a new tenant's reply names no tenant id")?;
    let Value::Text(log) = made_field(&made, field::LOG)? else {
        return Err("a new tenant's reply names no log".to_owned());
    };
    let claim = input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::TENANT, tenant_value(tenant)),
    ]);
    let claimed = machine
        .handle(
            &asked(2, PlatformAction::ClaimPair, claim, platform(), None)?,
            &mut cluster,
        )
        .map_err(|why| why.0)?;
    let claimed = applied_at(&claimed).ok_or("the cluster's log claimed no pair")?;
    Ok((log.to_string(), claimed))
}

/// The fill's write under this key: the binding's agent kinds set, whole, to one of two lists.
fn fill_write(pair: &IssuerAudience, key: u64) -> Result<Vec<u8>, String> {
    let kinds = if key.is_multiple_of(2) {
        vec![text("reviewer"), text("builder")]
    } else {
        vec![text("builder")]
    };
    let set = input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::AGENT_KINDS, Value::List(kinds)),
    ]);
    asked(key, PlatformAction::SetAgentKinds, set, platform(), None)
}

/// A read of the commit at this position, by its key too where there is one, as a node reads it (`commit_ask`).
fn read_commit(position: u64, key: Option<u64>) -> Result<Vec<u8>, String> {
    let mut read = input([(field::POSITION, number(position))]);
    read.extend(key.map(|key| (KEY_FIELD.to_owned(), number(key))));
    asked(0, PlatformAction::ReadCommit, read, platform(), None)
}

/// The tenant's log as this release writes it, and the requests asked of it after, by what each asks.
fn write_platform() -> Result<(String, Store, Requests), String> {
    let pair = IssuerAudience {
        issuer: "https://tenant.example/people".to_owned(),
        audience: "records".to_owned(),
    };
    let (log, claimed) = a_tenant(&pair)?;
    let mut store = Store::at(NOW);
    let mut machine = store.started(&log)?;
    let bind = input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::KEYS, keys()?),
        (field::SIGNS_PEOPLE_IN, Value::Bool(true)),
        (field::CLAIM_POSITION, number(claimed)),
    ]);
    let bind = asked(BIND, PlatformAction::BindIssuer, bind, platform(), None)?;
    let bind_at = applied_at(&store.handle(&mut machine, &bind)?).ok_or("the bind did not commit")?;
    let create = input([(field::READABLE_NAME, text("tracker"))]);
    let create = asked(APP, PlatformAction::CreateApp, create, person("ann"), Some(&pair))?;
    let made = store.handle(&mut machine, &create)?;
    let Ok(PlatformReply::Applied { made, .. }) = PlatformReply::from_bytes(&made) else {
        return Err(format!("the tenant's log made no app: {made:?}"));
    };
    let app = app_in(made_field(&made, field::APP)?).ok_or("a new app's reply names no app id")?;
    let vault_asked = |action: PlatformAction, key: u64, handle: &str, expected: u64| {
        let write = input([
            (field::APP, app_value(app)),
            (field::HANDLE, text(handle)),
            (field::EXPECTED, number(expected)),
            (field::DECIDED_AT, number(3)),
        ]);
        asked(key, action, write, platform(), None)
    };
    let vault_write = |key: u64, expected: u64| vault_asked(PlatformAction::WriteVaultKey, key, "api_token", expected);
    let vault = vault_write(VAULT, 0)?;
    let vault_at = applied_at(&store.handle(&mut machine, &vault)?).ok_or("the vault write did not commit")?;
    let mut fill_at = Vec::new();
    for key in FIRST_FILL..FIRST_FILL + FILL {
        store.now = NOW + (key - FIRST_FILL) * STEP;
        let reply = store.handle(&mut machine, &fill_write(&pair, key)?)?;
        let at = applied_at(&reply).ok_or_else(|| {
            format!(
                "the fill's write under {key} came to {:?}",
                PlatformReply::from_bytes(&reply)
            )
        })?;
        fill_at.push(at);
    }
    let middle = FIRST_FILL + FILL / 2;
    let last = FIRST_FILL + FILL - 1;
    // A second key of the vault, written and then removed by a build that has a removal: whatever that build answers,
    // it stores the removal or refuses it.
    store.now += STEP;
    let old = vault_asked(PlatformAction::WriteVaultKey, last + 4, "old_token", 0)?;
    let old_at = applied_at(&store.handle(&mut machine, &old)?).ok_or("the second vault write did not commit")?;
    let removes = PlatformAction::ALL
        .into_iter()
        .find(|action| action.word() == "delete_vault_key");
    if let Some(remove) = removes {
        store.now += STEP;
        store.handle(&mut machine, &vault_asked(remove, last + 5, "old_token", old_at)?)?;
    }
    store.now += STEP;
    let (Some(first_at), Some(last_at)) = (fill_at.first().copied(), fill_at.last().copied()) else {
        return Err("the fill committed no write".to_owned());
    };
    let old_entry = input([(field::APP, app_value(app)), (field::HANDLE, text("old_token"))]);
    let binding = input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
    ]);
    let vault_entry = input([(field::APP, app_value(app)), (field::HANDLE, text("api_token"))]);
    let mut asks = vec![
        (format!("the bind asked again (key {BIND})"), bind),
        (format!("the app made asked again (key {APP})"), create),
        (format!("the vault write asked again (key {VAULT})"), vault),
        (
            format!("the first fill write asked again (key {FIRST_FILL})"),
            fill_write(&pair, FIRST_FILL)?,
        ),
        (
            format!("a middle fill write asked again (key {middle})"),
            fill_write(&pair, middle)?,
        ),
        (
            format!("the last fill write asked again (key {last})"),
            fill_write(&pair, last)?,
        ),
        (
            "a read of the binding".to_owned(),
            asked(0, PlatformAction::ReadBinding, binding, platform(), None)?,
        ),
        (
            "a read of the app".to_owned(),
            asked(
                0,
                PlatformAction::ReadApp,
                input([(field::APP, app_value(app))]),
                platform(),
                None,
            )?,
        ),
        (
            "a read of the apps".to_owned(),
            asked(0, PlatformAction::ReadApps, Vec::new(), platform(), None)?,
        ),
        (
            "a read of the vault entry".to_owned(),
            asked(0, PlatformAction::ReadVaultEntry, vault_entry, platform(), None)?,
        ),
        (
            "a read of the second vault entry, which a build that removes keys removed".to_owned(),
            asked(0, PlatformAction::ReadVaultEntry, old_entry, platform(), None)?,
        ),
    ];
    for (called, at, key) in [
        ("the bind's", bind_at, BIND),
        ("the vault write's", vault_at, VAULT),
        ("the first fill write's", first_at, FIRST_FILL),
        ("the last fill write's", last_at, last),
    ] {
        asks.push((
            format!("a read of {called} commit at {at} by its key {key}"),
            read_commit(at, Some(key))?,
        ));
        asks.push((
            format!("a read of {called} commit at {at} by its position alone"),
            read_commit(at, None)?,
        ));
    }
    asks.push((
        format!("the next write (key {})", last + 1),
        fill_write(&pair, last + 1)?,
    ));
    asks.push((
        format!("the vault key written again (key {})", last + 2),
        vault_write(last + 2, 1)?,
    ));
    let second = input([(field::READABLE_NAME, text("second"))]);
    asks.push((
        format!("a second app made (key {})", last + 3),
        asked(last + 3, PlatformAction::CreateApp, second, person("ann"), Some(&pair))?,
    ));
    Ok((log, store, asks))
}

/// What a machine started fresh over a copy of the tenant's log answers this request at this time.
fn platform_answer(log: &str, store: &Store, now: u64, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut copy = store.clone();
    copy.now = now;
    let mut machine = copy
        .started(log)
        .map_err(|why| format!("the log did not start: {why}"))?;
    copy.handle(&mut machine, request)
}

// ---- an app's control actor ----

/// The app's bundles' policy: a person may propose, deploy, give and take its one role and hold it.
fn control_app() -> Result<App, String> {
    let allow = |what| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what,
        condition: None,
    };
    let policy = Policy {
        roles: vec![name("clerk")?],
        groups: Vec::new(),
        statements: vec![
            allow(What::ChangesOfApp(AppChange::Propose)),
            allow(What::ChangesOfApp(AppChange::Deploy)),
            allow(What::ChangesOfApp(AppChange::GiveGrant)),
            allow(What::ChangesOfApp(AppChange::TakeGrant)),
            allow(What::ChangesOfApp(AppChange::Hold)),
            allow(What::ChangesOfApp(AppChange::Delete)),
        ],
    };
    Ok(App {
        records: Vec::new(),
        actions: Vec::new(),
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy,
        limits: Vec::new(),
    })
}

/// The deciding part of a verdict that admitted this bundle, as admission sends it back.
fn admitted_verdict(bundle: &str) -> Result<String, String> {
    let record = VerdictRecord {
        key: VerdictKey {
            bundle: bundle.to_owned(),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: Vec::new(),
        log_positions: Vec::new(),
        compared_with: None,
        basis: Basis {
            pinned_tools: vec![PinnedTool {
                name: "z3".to_owned(),
                version: "4.15.4".to_owned(),
                sha256: "bb".to_owned(),
            }],
            trusted_base: vec!["rustc".to_owned()],
            not_yet_proven: vec!["the step function".to_owned()],
            kernel_facts: vec!["a due timer fires".to_owned()],
            bounds: vec!["explored to depth 4".to_owned()],
            steps_not_run: Vec::new(),
        },
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: ModuleReviews::default(),
        modules: Vec::new(),
    };
    record.deciding().text().map_err(|why| format!("{why:?}"))
}

/// The bundles the control actor's node holds: the app's first bundle and two more of the same policy.
fn control_bundles() -> Result<NodeBundles, String> {
    let running = mint_running(CONTROL).map_err(|why| format!("{why:?}"))?;
    let RunningScope::Actor(actor) = &running else {
        return Err(format!("{CONTROL} names no actor"));
    };
    let app = control_app()?;
    let first = Serving {
        bundle: String::new(),
        control_position: 0,
    };
    let held = HeldBundle::of(app.clone(), first)
        .also_holds(BUNDLE_1, app.clone())
        .also_holds(BUNDLE_2, app);
    let mut bundles = NodeBundles::default();
    bundles.hold(&actor.app(), held);
    Ok(bundles)
}

fn propose(maker: &Principal, (bundle, parent): (&str, &str), key: &str) -> ControlRequest {
    ControlRequest::Propose {
        bundle: bundle.to_owned(),
        parent: parent.to_owned(),
        principal: maker.clone(),
        key: key.to_owned(),
        source: None,
    }
}

/// The maker's hold of the app at fill write `written`, or its release.
fn held_at(maker: &Principal, written: u64, release: bool) -> ControlRequest {
    ControlRequest::Change {
        change: AppChange::Hold,
        principal: maker.clone(),
        key: format!("hold-{written}"),
        user: None,
        release,
    }
}

/// The `n`th of a run of writes that give the role to one person and take it again, a person after another.
fn given_and_taken(maker: &Principal, n: u64) -> Result<ControlRequest, String> {
    let holder = OpaqueId::new(format!("u{}", n / 2));
    let grant = GrantAsked::of(holder, Grantable::Role(RoleRef(name("clerk")?)));
    let principal = maker.clone();
    Ok(if n.is_multiple_of(2) {
        ControlRequest::Give {
            grant,
            principal,
            key: format!("give-{}", n / 2),
        }
    } else {
        ControlRequest::Take {
            grant,
            principal,
            key: format!("take-{}", n / 2),
        }
    })
}

fn body(request: &ControlRequest) -> Result<Vec<u8>, String> {
    request.to_bytes().map_err(|why| why.0)
}

/// The control log as this release writes it, and the requests asked of it after, by what each asks.
fn write_control() -> Result<(Store, Requests), String> {
    let bundles = control_bundles()?;
    let mut store = Store::at(NOW);
    let mut machine = store.control_started(&bundles)?;
    let maker = person("maker");
    let mut ask = |store: &mut Store, request: &ControlRequest| {
        let reply = store.ask_control(&mut machine, &bundles, &body(request)?)?;
        ControlReply::from_bytes(&reply).map_err(|why| why.0)
    };
    let recorded = ask(
        &mut store,
        &ControlRequest::maker(0, OpaqueId::new("maker".to_owned())).map_err(|why| why.0)?,
    )?;
    if !matches!(recorded, ControlReply::Committed { .. }) {
        return Err(format!("the platform's record of the maker came to {recorded:?}"));
    }
    let ControlReply::Proposed { position: first_at } = ask(&mut store, &propose(&maker, (BUNDLE_1, ""), "first"))?
    else {
        return Err("the maker's first proposal did not commit".to_owned());
    };
    let admitted = ask(
        &mut store,
        &ControlRequest::EndAdmission {
            proposal: first_at,
            verdict: admitted_verdict(BUNDLE_1)?,
        },
    )?;
    if !matches!(admitted, ControlReply::Admission { .. }) {
        return Err(format!("the first proposal's admission came to {admitted:?}"));
    }
    let deploy = ControlRequest::Deploy {
        proposal: first_at,
        principal: maker.clone(),
        key: "deploy-first".to_owned(),
    };
    let ControlReply::Committed { position: deployed } = ask(&mut store, &deploy)? else {
        return Err("the maker's first deploy did not commit".to_owned());
    };
    store.tell_node(NodeRow::Barrier, &deployed.to_be_bytes());
    let decision = ControlRequest::AskDecision {
        asked: Asked::Move {
            action: name("approve")?,
        },
        record: OpaqueId::new("r1".to_owned()),
        principal: person("pat"),
    };
    let ControlReply::DecisionWaits { .. } = ask(&mut store, &decision)? else {
        return Err("a person's ask of a decision filed none".to_owned());
    };
    let mut grants = 0;
    let mut proposals = Vec::new();
    let mut last_given = None;
    for written in 0..FILL {
        store.now = NOW + written * STEP;
        let holds = HOLDS.iter().find(|(at, _)| *at == written);
        let proposes = written % PROPOSE_EVERY == PROPOSE_EVERY - 1;
        let request = if let Some((_, release)) = holds {
            held_at(&maker, written, *release)
        } else if proposes {
            propose(&maker, (BUNDLE_2, BUNDLE_1), &format!("again-{written}"))
        } else {
            given_and_taken(&maker, grants)?
        };
        let reply = ask(&mut store, &request)?;
        // A hold commits, and waits for its node to take it to every actor of the app, which no node here does.
        let committed = matches!(reply, ControlReply::Committed { .. } | ControlReply::Proposed { .. })
            || (holds.is_some() && matches!(reply, ControlReply::Waiting { .. }));
        if !committed {
            return Err(format!("the control fill's write {written} came to {reply:?}"));
        }
        if holds.is_none() && proposes {
            proposals.push(format!("again-{written}"));
        } else if holds.is_none() {
            if grants % 2 == 0 {
                last_given = Some(request);
            }
            grants += 1;
        }
    }
    // The maker deletes the app: a build that stores deletes commits it and retires the app there, and one that holds
    // them back refuses it. A build before either commits a decision that retires nothing, which a reader reads so too.
    store.now += STEP;
    let delete = ControlRequest::Change {
        change: AppChange::Delete,
        principal: maker.clone(),
        key: "delete".to_owned(),
        user: None,
        release: false,
    };
    ask(&mut store, &delete)?;
    store.now += STEP;
    let (Some(last_given), [.., one_before, last_proposal]) = (last_given, proposals.as_slice()) else {
        return Err(format!(
            "the control fill gave no grant, or made fewer than two proposals: {proposals:?}"
        ));
    };
    let asks = vec![
        ("the pointer".to_owned(), body(&ControlRequest::Pointer)?),
        ("the grants".to_owned(), body(&ControlRequest::Grants)?),
        (
            format!("the admission of the first proposal, at {first_at}"),
            body(&ControlRequest::AdmissionOf { proposal: first_at })?,
        ),
        (
            format!("the answer of the deploy at {deployed}"),
            body(&ControlRequest::AnswerOf { deploy: deployed })?,
        ),
        (
            format!("the maker's proposals under keys {one_before} and {last_proposal}"),
            body(&ControlRequest::ProposedUnder {
                principal: maker.clone(),
                keys: vec![one_before.clone(), last_proposal.clone()],
            })?,
        ),
        ("the pending decision asked again".to_owned(), body(&decision)?),
        (
            format!("the last proposal (key {last_proposal}) asked again"),
            body(&propose(&maker, (BUNDLE_2, BUNDLE_1), last_proposal))?,
        ),
        (
            "the fill's last grant given, given again".to_owned(),
            body(&last_given)?,
        ),
        (
            "a new grant given".to_owned(),
            body(&given_and_taken(&maker, grants + 2)?)?,
        ),
    ];
    Ok((store, asks))
}

/// What a control machine started fresh over a copy of the control log answers this request at this time.
fn control_answer(bundles: &NodeBundles, store: &Store, now: u64, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut copy = store.clone();
    copy.now = now;
    let mut machine = copy
        .control_started(bundles)
        .map_err(|why| format!("the control log did not start: {why}"))?;
    copy.ask_control(&mut machine, bundles, request)
}

// ---- a record actor, held ----

/// The tenant and app the ticket's actor is under, and the bundle its node serves and one a later deploy would name.
const RECORD_TENANT: &str = "00000000000000000000000000000001";
const RECORD_APP: &str = "00000000000000000000000000000003";
const TICKETS: &str = "bundle-of-tickets";
const TICKETS_LATER: &str = "bundle-of-tickets-later";
/// The most `Again` moves the ticket makes before the commit of its `Hold` is taken out behind a checkpoint.
const AGAIN_MOST: u64 = 300;

/// A held timer's look again: the ticket's expiry is due one after its hold.
fn look_ms() -> u64 {
    HELD_LOOK_AGAIN.value().0
}

/// How long after the held timer's wake the app is served and asked: two looks, so a timer that looks again is due.
fn served_after() -> u64 {
    look_ms().saturating_mul(2)
}

fn to_status(variant: &str) -> Result<Effect, String> {
    Ok(Effect::Set {
        on: Target::This,
        field: name("status")?,
        value: Expr::Variant {
            name: name(variant)?,
            payload: None,
        },
    })
}

fn ticket_action(
    called: &str,
    sources: Sources,
    effects: Vec<Effect>,
    follow_ons: Vec<FollowOn>,
) -> Result<Action, String> {
    Ok(Action {
        name: name(called)?,
        record: name("Ticket")?,
        sources,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects,
        follow_ons,
        published: false,
        sentence: None,
    })
}

/// The tickets app: `Hold` makes a ticket `Held` and arms its expiry, with what the fire is to take, `Again` moves it
/// and arms nothing, and the expiry fires `Expire`. Every kind of caller may make every move.
fn tickets() -> Result<App, String> {
    let held = || name("Held").map(|held| Sources::Statuses(vec![held]));
    let takes = BTreeMap::from([(name("reason")?, Expr::Literal(text("late")))]);
    let mut expire = ticket_action("Expire", held()?, vec![to_status("Released")?], Vec::new())?;
    expire.input = InputSchema {
        keys: vec![InputKey {
            name: name("reason")?,
            ty: Type::Text,
            source: InputSource::Caller,
        }],
    };
    let arm = FollowOn::ArmTimer {
        timer: name("expiry")?,
        input: takes.into(),
    };
    let actions = vec![
        ticket_action("Hold", Sources::Absent, vec![to_status("Held")?], vec![arm])?,
        ticket_action("Again", held()?, vec![to_status("Held")?], Vec::new())?,
        expire,
    ];
    let mut statements = Vec::new();
    for action in &actions {
        for caller in [CallerKind::Person, CallerKind::AgentForPerson, CallerKind::Platform] {
            statements.push(Statement {
                decision: Decision::Permit,
                who: Who::Caller(caller),
                what: What::Moves {
                    record: RecordRef(action.record.clone()),
                    actions: vec![ActionRef(action.name.clone())],
                },
                condition: None,
            });
        }
    }
    for caller in [CallerKind::Person, CallerKind::AgentForPerson, CallerKind::Platform] {
        statements.push(Statement {
            decision: Decision::Permit,
            who: Who::Caller(caller),
            what: What::Reads {
                record: RecordRef(name("Ticket")?),
                fields: ReadFields::All,
            },
            condition: None,
        });
    }
    Ok(App {
        records: vec![Record {
            name: name("Ticket")?,
            fields: vec![Field {
                name: name("status")?,
                ty: Type::Sum([(name("Held")?, None), (name("Released")?, None)].into()),
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status")?,
            superstates: Vec::new(),
            alternate_ids: Vec::new(),
            parent: None,
            status_sentences: BTreeMap::new().into(),
        }],
        actions,
        rules: Vec::new(),
        timers: vec![Timer {
            name: name("expiry")?,
            record: name("Ticket")?,
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(look_ms())))),
            },
            fires: name("Expire")?,
        }],
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy {
            groups: Vec::new(),
            roles: Vec::new(),
            statements,
        },
        limits: Vec::new(),
    })
}

/// The one caller of the tickets: an agent for a person.
fn agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent".to_owned()),
        Some(OpaqueId::new("person".to_owned())),
    )
}

/// A caller's move of the ticket under this key.
fn ticket_move(called: &str, key: &str) -> Result<Vec<u8>, String> {
    let request = MoveRequest {
        set: name("Ticket")?,
        action: name(called)?,
        record: OpaqueId::new("t".to_owned()),
        input: Vec::new(),
        principal: agent(),
        key: key.to_owned(),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    };
    request.to_bytes().map_err(|why| why.0)
}

/// What a node's board says of the app's pointer: the bundle at this position of the control log, held or not.
fn tickets_pointer(held: bool, position: u64) -> Result<Vec<u8>, String> {
    let bundle = TICKETS.to_owned();
    let reply = if held {
        ControlReply::Held { bundle, position }
    } else {
        ControlReply::Pointer { bundle, position }
    };
    reply.to_bytes().map_err(|why| why.0)
}

fn move_applied(reply: &[u8]) -> Option<u64> {
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Applied { position }) => Some(position),
        _ => None,
    }
}

/// The name of the form a value's debug text starts with.
fn form_of(debug: &str) -> &str {
    debug.split([' ', '{', '(']).next().unwrap_or(debug)
}

/// What a move's answer says, in words both releases put the same.
fn move_said(reply: &[u8]) -> String {
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Applied { position }) => format!("applied at {position}"),
        Ok(MoveReply::Replayed { position }) => format!("replayed at {position}"),
        Ok(MoveReply::Refused { reason }) => format!("refused for {}", form_of(&format!("{reason:?}"))),
        Ok(MoveReply::BeforeItsKey { .. }) => "stopped before its key".to_owned(),
        Err(why) => format!("unreadable: {}", why.0),
    }
}

/// The ticket's actor as a node hosts it: the platform's machine over a node that holds the app's bundle and a later
/// one, so the actor follows the pointer its node's board holds, under production's profile.
struct TicketNode {
    machine: PlatformMachine,
    given: NodeBundles,
    running: RunningScope,
}

impl TicketNode {
    /// The ticket's node's machine over these rows, started as a node starts it.
    fn start_on(store: &mut Store) -> Result<Self, String> {
        Self::start_as(store, &ticket_actor()?)
    }

    /// A node's machine for this actor of the tickets app over these rows, started as a node starts it.
    fn start_as(store: &mut Store, actor: &str) -> Result<Self, String> {
        let running = mint_running(actor).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(scope) = &running else {
            return Err(format!("{actor} names no app's actor"));
        };
        let serving = Serving {
            bundle: TICKETS.to_owned(),
            control_position: 1,
        };
        let mut given = NodeBundles::default();
        given.hold(
            &scope.app(),
            HeldBundle::of(tickets()?, serving).also_holds(TICKETS_LATER, tickets()?),
        );
        let mut machine = PlatformMachine::default();
        machine.runs_in(Ok(running.clone())).map_err(|why| why.0)?;
        machine.serves(&OnProductionCaps(&given), scope);
        machine.answers_through(&CedarAuthorizers, &running);
        store.running = Some(running.clone());
        machine.start(store).map_err(|why| why.0)?;
        machine
            .recovered(Some(&running), store)
            .map_err(|why| why.word().to_owned())?;
        Ok(Self {
            machine,
            given,
            running,
        })
    }

    /// What the host does before each run: the machine follows the pointer its node's board holds.
    fn follow(&mut self, store: &Store) -> Result<(), String> {
        let pointer = store.on_node(NodeRow::Pointer);
        self.machine
            .follow_the_pointer(
                pointer.as_deref(),
                &OnProductionCaps(&self.given),
                &CedarAuthorizers,
                Some(&self.running),
            )
            .map_err(|why| why.0)
    }

    fn act(&mut self, store: &mut Store, asked: &[u8]) -> Result<Vec<u8>, String> {
        self.follow(store)?;
        self.machine.handle(asked, store).map_err(|why| why.0)
    }

    /// The kernel's `Hold` move at this position of the control log, after the node's board says the app is held there
    /// or served: a hold, or the serve.
    fn pass(&mut self, store: &mut Store, held: bool, at: u64) -> Result<Vec<u8>, String> {
        store.tell_node(NodeRow::Pointer, &tickets_pointer(held, at)?);
        let moved = KernelMove {
            cause: KernelCause::Hold { at },
        };
        self.act(store, &moved.to_bytes())
    }

    /// A due timer as a host delivers it: the machine says whether its app is held, which has it wait, and otherwise
    /// runs it.
    fn deliver(&mut self, store: &mut Store, timer: &DueTimer) -> Result<&'static str, String> {
        self.follow(store)?;
        if self.machine.waits_while_held(timer, store).map_err(|why| why.0)? {
            return Ok("waited");
        }
        self.machine.on_timer(timer, store).map_err(|why| why.0)?;
        Ok("ran")
    }
}

impl Store {
    /// Every timer row that is due now, taken off the table, soonest first, as the host delivers them.
    fn take_due(&mut self) -> Vec<DueTimer> {
        let now = self.now;
        let due: Vec<String> = self
            .timers
            .iter()
            .filter(|(_, (due_ms, _))| *due_ms <= now)
            .map(|(row, _)| row.clone())
            .collect();
        let mut taken: Vec<DueTimer> = due
            .into_iter()
            .filter_map(|row| {
                let (deadline_ms, payload) = self.timers.remove(&row)?;
                Some(DueTimer {
                    name: row,
                    deadline_ms,
                    attempt: 0,
                    payload,
                })
            })
            .collect();
        taken.sort_by_key(|timer| timer.deadline_ms);
        taken
    }
}

/// The ticket's actor as this release writes it: a hold that arms the expiry, `Again` moves until the hold's commit is
/// taken out behind a checkpoint, then the app held, and the expiry delivered while it is held. Asked after, once the
/// app is served again: the hold and the first and last `Again` again, and an `Again` under a new key.
fn write_record() -> Result<(Store, Requests, Vec<Vec<u8>>), String> {
    let mut store = Store::at(look_ms());
    store.tell_node(NodeRow::Pointer, &tickets_pointer(false, 1)?);
    let mut node = TicketNode::start_on(&mut store)?;
    let held = node.act(&mut store, &ticket_move("Hold", "hold")?)?;
    let hold_at = move_applied(&held).ok_or_else(|| format!("Hold came to {}", move_said(&held)))?;
    let due: Vec<u64> = store.timers.values().map(|(due_ms, _)| *due_ms).collect();
    let [due_ms] = due.as_slice() else {
        return Err(format!("Hold left the host's timers as {:?}", store.timers.keys()));
    };
    let due_ms = *due_ms;
    // What the ticket's actor answers a node's task that feeds its app's index, after the hold and after the moves.
    let mut fed = vec![node.act(&mut store, &rows_ask())?];
    store.now = look_ms().saturating_add(1);
    let mut again = 0;
    while store.rows.contains_key(&log_key(hold_at)) {
        if again == AGAIN_MOST {
            return Err(format!(
                "{AGAIN_MOST} moves after the hold wrote no checkpoint that took it out"
            ));
        }
        let moved = node.act(&mut store, &ticket_move("Again", &format!("again-{again}"))?)?;
        if move_applied(&moved).is_none() {
            return Err(format!("Again {again} came to {}", move_said(&moved)));
        }
        again += 1;
    }
    fed.push(node.act(&mut store, &rows_ask())?);
    // The app is held a moment later, as the kernel's pass over the actor commits it, and a new machine takes it up.
    store.now = look_ms().saturating_add(2);
    let mut node = TicketNode::start_on(&mut store)?;
    let held = node.pass(&mut store, true, 2)?;
    if move_applied(&held).is_none() {
        return Err(format!("the hold of the app came to {}", move_said(&held)));
    }
    // The expiry comes due while the app is held, and the host delivers it.
    store.now = due_ms.saturating_add(1);
    for timer in store.take_due() {
        node.deliver(&mut store, &timer)?;
    }
    let asks = vec![
        ("the ticket's hold asked again".to_owned(), ticket_move("Hold", "hold")?),
        (
            "the first Again asked again".to_owned(),
            ticket_move("Again", "again-0")?,
        ),
        (
            format!("the last Again asked again (again-{})", again.saturating_sub(1)),
            ticket_move("Again", &format!("again-{}", again.saturating_sub(1)))?,
        ),
        (
            "an Again under a new key".to_owned(),
            ticket_move("Again", "again-new")?,
        ),
    ];
    Ok((store, asks, fed))
}

/// What a node started fresh over a copy of the ticket's log answers at this time: the app served again, each timer due
/// delivered, then this request, in words.
fn record_answer(store: &Store, now: u64, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut copy = store.clone();
    copy.now = now;
    let mut node = TicketNode::start_on(&mut copy).map_err(|why| format!("the ticket's actor did not start: {why}"))?;
    let mut said = vec![format!("the serve {}", move_said(&node.pass(&mut copy, false, 3)?))];
    for timer in copy.take_due() {
        let delivered = node.deliver(&mut copy, &timer)?;
        said.push(format!("{} due at {} {delivered}", timer.name, timer.deadline_ms));
    }
    said.push(format!("the ask {}", move_said(&node.act(&mut copy, request)?)));
    Ok(said.join("; ").into_bytes())
}

// ---- what a build stores, read with this release ----

/// What a log's rows are, read with this release's own readers: how many rows under each prefix, the form of each
/// checkpoint, and each commit's move and what it changed outside every actor. A commit this release cannot read, or a
/// platform move it does not know, is broken.
fn inventory(log: Log, store: &Store, broken: &mut Vec<String>) -> String {
    let known: Vec<&str> = PlatformAction::ALL.into_iter().map(PlatformAction::word).collect();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut count = |kind: String| *kinds.entry(kind).or_default() += 1;
    for (key, row) in &store.rows {
        let prefix = key
            .iter()
            .position(|byte| *byte == b'/')
            .map_or(key.as_slice(), |at| &key[..=at]);
        count(format!("rows {}", String::from_utf8_lossy(prefix)));
        if key.starts_with(CHECKPOINT_PREFIX) {
            count(format!("checkpoint form {}", row.first().copied().unwrap_or_default()));
        }
        if !key.starts_with(LOG_PREFIX) {
            continue;
        }
        let commit = match CommitRecord::from_row(row) {
            Ok(commit) => commit,
            Err(why) => {
                broken.push(format!(
                    "the {} log: this release reads no commit {}: {}",
                    log.word(),
                    hex(key),
                    why.0
                ));
                continue;
            }
        };
        count(format!("move {}", commit.action.as_str()));
        if log == Log::Platform && !known.contains(&commit.action.as_str()) {
            broken.push(format!(
                "the platform log: this release knows no move {} (at {})",
                commit.action.as_str(),
                commit.position
            ));
        }
        match commit.outside_changes() {
            Ok(changes) => {
                for change in changes {
                    count(format!("outside {}", form_of(&format!("{:?}", change.change()))));
                }
            }
            Err(why) => broken.push(format!(
                "the {} log: this release reads no outside change of the commit at {}: {}",
                log.word(),
                commit.position,
                why.0
            )),
        }
    }
    let kinds: Vec<String> = kinds
        .into_iter()
        .map(|(kind, many)| format!("{kind} x{many}"))
        .collect();
    format!(
        "the {} log holds {} rows, {} board rows and {} timers: {}",
        log.word(),
        store.rows.len(),
        store.board.len(),
        store.timers.len(),
        kinds.join(", ")
    )
}

/// The platform moves this release makes that the tenant's log here holds none of, so a reader knows what it did not
/// read.
fn unwritten_moves(written: &Written) -> String {
    let moved: Vec<String> = written
        .platform
        .rows
        .iter()
        .filter(|(key, _)| key.starts_with(LOG_PREFIX))
        .filter_map(|(_, row)| CommitRecord::from_row(row).ok())
        .map(|commit| commit.action.as_str().to_owned())
        .collect();
    let unwritten: Vec<&str> = PlatformAction::ALL
        .into_iter()
        .map(PlatformAction::word)
        .filter(|word| !moved.iter().any(|done| done == word))
        .collect();
    format!(
        "this release's platform actions the tenant's log here holds no commit of (reads among them): {}",
        unwritten.join(", ")
    )
}

// ---- the app's index actor ----

/// The ticket's actor, by the name the runtime holds it under.
fn ticket_actor() -> Result<String, String> {
    Ok(format!(
        "t{RECORD_TENANT}-a{RECORD_APP}-{}",
        actor_name(&name("Ticket")?, "t")
    ))
}

/// The tickets app's index actor, by the name the runtime holds it under.
fn index_actor_name() -> String {
    format!("t{RECORD_TENANT}-a{RECORD_APP}-{INDEX_ACTOR}")
}

/// A list of the tickets, as a caller's read asks the index.
fn tickets_listed(top: u64, order: Vec<(String, bool)>, count: bool) -> Result<Vec<u8>, String> {
    let asked = ListAsked {
        principal: agent(),
        record: name("Ticket")?,
        filter: None,
        order,
        top,
        after: None,
        count,
        least: Vec::new(),
    };
    asked.to_bytes().map_err(|why| format!("{why:?}"))
}

/// The app's index as this release writes it, fed each answer the ticket's actor gave to a rows ask, one feed at a time,
/// as a node's task off its handlers feeds it. Asked after: the tickets with their count, and the first by id downward.
fn write_index(fed: &[Vec<u8>]) -> Result<(Store, Requests), String> {
    let mut store = Store::at(look_ms().saturating_add(1));
    store.tell_node(NodeRow::Pointer, &tickets_pointer(false, 1)?);
    let mut node = TicketNode::start_as(&mut store, &index_actor_name())?;
    for rows in fed {
        let feed = feed_of(std::slice::from_ref(rows)).ok_or("a rows answer of the ticket's that feeds nothing")?;
        store.now = store.now.saturating_add(1);
        node.act(&mut store, &feed)?;
    }
    if !store.rows.keys().any(|key| key.starts_with(LOG_PREFIX)) {
        return Err("the index's feeds committed nothing".to_owned());
    }
    let asks = vec![
        (
            "the tickets listed, with their count".to_owned(),
            tickets_listed(10, Vec::new(), true)?,
        ),
        (
            "the first ticket by id, downward".to_owned(),
            tickets_listed(1, vec![("id".to_owned(), true)], false)?,
        ),
    ];
    Ok((store, asks))
}

/// What a node started fresh over a copy of the index's log answers this request at this time.
fn index_answer(store: &Store, now: u64, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut copy = store.clone();
    copy.now = now;
    let mut node = TicketNode::start_as(&mut copy, &index_actor_name())
        .map_err(|why| format!("the index's actor did not start: {why}"))?;
    node.act(&mut copy, request)
}

/// Whether two answers of an index say the same, read with this release: the same list, or the same bytes.
fn index_same(writer: &[u8], reader: &[u8]) -> bool {
    match (ListReply::from_bytes(writer), ListReply::from_bytes(reader)) {
        (Ok(writer), Ok(reader)) => writer == reader,
        _ => writer == reader,
    }
}

// ---- the snapshot files of the bucket ----

/// The time a snapshot file names as its own.
const SNAPSHOT_AT: u64 = 1_800_000_000_000;

/// The snapshot files this release's storage puts in the bucket for an actor whose database holds these rows and
/// timers: the first file of a new actor's first epoch, as its holder stores it at its install, and a snapshot of every
/// row and timer, as its capture stores one, each under the key the store names it by. The rows and timers go in as a
/// handler's calls put them (`Slot::call`), in one transaction.
fn snapshot_files(actor: &str, store: &Store) -> Result<Vec<(String, Vec<u8>)>, String> {
    let root = std::env::temp_dir().join(format!(
        "fact-log-read-across-{}-{}",
        std::process::id(),
        hex(actor.as_bytes())
    ));
    let root = root.to_str().ok_or("a temporary directory with no name")?.to_owned();
    let made = (|| {
        let actors = LocalActors::new(LocalDisk::real(), root.clone(), StorageConfig::default());
        let activation = Activation {
            actor: actor.into(),
            holder: Process { node: 1, boot: 1 },
            epoch: 1,
        };
        let first = actors
            .install(&activation, None, &[], SNAPSHOT_AT)
            .map_err(|why| why.to_string())?;
        let slot = actors.slot(actor).map_err(|why| why.to_string())?;
        slot.begin().map_err(|why| why.to_string())?;
        slot.call(false, |txn| {
            for (key, value) in &store.rows {
                txn.put(key, value)?;
            }
            for (name, (due_ms, payload)) in &store.timers {
                txn.set_timer(name, *due_ms, payload, 0)?;
            }
            Ok(())
        })
        .map_err(|why| why.to_string())?;
        slot.commit().map_err(|why| why.to_string())?;
        slot.release().map_err(|why| why.to_string())?;
        slot.acquire().map_err(|why| why.to_string())?;
        let all = slot
            .pass(first.txid.saturating_add(1), true, SNAPSHOT_AT)
            .map_err(|why| why.to_string())?
            .ok_or("a snapshot pass that made no file")?;
        actors.close(actor);
        let named = |txid, snapshot| {
            object_key(
                actor,
                StoredName {
                    epoch: activation.epoch,
                    txid,
                    snapshot,
                },
            )
        };
        Ok::<_, String>(vec![
            (named(first.txid, first.snapshot), first.bytes),
            (named(all.txid, all.snapshot), all.bytes),
        ])
    })();
    let _ = fs::remove_dir_all(&root);
    made
}

/// The rows and timers this release's storage restores an actor's database to from these files of the bucket, as a
/// holder restores it: the plan of the files to read (`plan_restore`), the database they rebuild, and its rows and
/// timers read back.
type Restored = (BTreeMap<Vec<u8>, Vec<u8>>, BTreeMap<String, (u64, Vec<u8>)>);

fn restored(actor: &str, files: &[(String, Vec<u8>)]) -> Result<Restored, String> {
    let image = image_of(actor, files.iter().map(|(key, bytes)| (key.as_str(), bytes.as_slice())))?
        .ok_or("files that plan no restore")?;
    let database = open_image(image).map_err(|why| why.to_string())?;
    let rows = image_kv(&database, b"").map_err(|why| why.to_string())?;
    let (timers, _) = image_timers(&database).map_err(|why| why.to_string())?;
    Ok((
        rows.into_iter().collect(),
        timers
            .into_iter()
            .map(|timer| (timer.name, (timer.deadline_ms, timer.payload)))
            .collect(),
    ))
}

impl Written {
    /// The actor each log is, by the name the runtime holds it under.
    fn actor(&self, log: Log) -> Result<String, String> {
        Ok(match log {
            Log::Platform => self.tenant_log.clone(),
            Log::Control => CONTROL.to_owned(),
            Log::Record => ticket_actor()?,
            Log::Index => index_actor_name(),
        })
    }

    /// Each log's snapshot files, made by this release's storage.
    fn with_snapshots(mut self) -> Result<Self, String> {
        for log in Log::ALL {
            let files = snapshot_files(&self.actor(log)?, self.store(log))?;
            self.snapshots
                .extend(files.into_iter().map(|(key, bytes)| (log, key, bytes)));
        }
        Ok(self)
    }

    /// This file's logs as this release restores each from its snapshot files, where the file holds them: a log
    /// restored to other rows or timers than its writer stored is broken, and the asks read what was restored.
    fn restored_here(&self, said: &mut Vec<String>, broken: &mut Vec<String>) -> Result<Self, String> {
        let mut out = self.clone();
        for log in Log::ALL {
            let files: Vec<(String, Vec<u8>)> = self
                .snapshots
                .iter()
                .filter(|(of, _, _)| *of == log)
                .map(|(_, key, bytes)| (key.clone(), bytes.clone()))
                .collect();
            if files.is_empty() {
                said.push(format!("the {} log came with no snapshot file to restore", log.word()));
                continue;
            }
            let (rows, timers) = match restored(&self.actor(log)?, &files) {
                Ok(restored) => restored,
                Err(why) => {
                    broken.push(format!(
                        "the {} log's snapshot files restore nothing: {why}",
                        log.word()
                    ));
                    continue;
                }
            };
            let store = self.store(log);
            if rows != store.rows || timers != store.timers {
                broken.push(format!(
                    "the {} log's snapshot files restore {} rows and {} timers, not its writer's {} and {}",
                    log.word(),
                    rows.len(),
                    timers.len(),
                    store.rows.len(),
                    store.timers.len()
                ));
            }
            said.push(format!(
                "the {} log restored from {} snapshot files of {} bytes",
                log.word(),
                files.len(),
                files.iter().map(|(_, bytes)| bytes.len()).sum::<usize>()
            ));
            let restored = out.store_mut(log);
            restored.rows = rows;
            restored.timers = timers;
        }
        Ok(out)
    }
}

// ---- writing and reading ----

/// Both logs as this release writes them, and what it answers asked after.
fn write_both() -> Result<Written, String> {
    let (tenant_log, platform, platform_asks) = write_platform()?;
    let (control, control_asks) = write_control()?;
    let (record, record_asks, fed) = write_record()?;
    let (index, index_asks) = write_index(&fed)?;
    let bundles = control_bundles()?;
    let mut asks = Vec::new();
    for (what, request) in platform_asks {
        let reply = platform_answer(&tenant_log, &platform, platform.now, &request)?;
        asks.push(Ask {
            log: Log::Platform,
            now: platform.now,
            what,
            request,
            reply,
        });
    }
    for (what, request) in control_asks {
        let reply = control_answer(&bundles, &control, control.now, &request)?;
        asks.push(Ask {
            log: Log::Control,
            now: control.now,
            what,
            request,
            reply,
        });
    }
    let served_at = record.now.saturating_add(served_after());
    for (what, request) in record_asks {
        let reply = record_answer(&record, served_at, &request)?;
        asks.push(Ask {
            log: Log::Record,
            now: served_at,
            what,
            request,
            reply,
        });
    }
    for (what, request) in index_asks {
        let reply = index_answer(&index, index.now, &request)?;
        asks.push(Ask {
            log: Log::Index,
            now: index.now,
            what,
            request,
            reply,
        });
    }
    Written {
        tenant_log,
        platform,
        control,
        record,
        index,
        snapshots: Vec::new(),
        asks,
    }
    .with_snapshots()
}

/// What a platform answer says that must not change: a receipt whole, its head among it, and of a read the fact it
/// found, less the positions it names the log stood at.
fn platform_kept(reply: &[u8]) -> Result<PlatformReply, Vec<u8>> {
    match PlatformReply::from_bytes(reply) {
        Ok(PlatformReply::Found { fact, .. }) => Ok(PlatformReply::Found { read: Vec::new(), fact }),
        _ => Err(reply.to_vec()),
    }
}

/// What a control answer says that must not change: everything, less the position the grants were read at.
fn control_kept(reply: &[u8]) -> Result<ControlReply, Vec<u8>> {
    match ControlReply::from_bytes(reply) {
        Ok(ControlReply::Grants { grants, .. }) => Ok(ControlReply::Grants { position: 0, grants }),
        Ok(admission @ ControlReply::Admission { .. }) => Ok(admission),
        _ => Err(reply.to_vec()),
    }
}

/// Whether this answers a read of a commit by its key by refusing the key as an input it does not take, as a release
/// before keys does.
fn refuses_the_key(request: &[u8], reply: &[u8]) -> bool {
    let keyed = PlatformRequest::from_bytes(request).is_ok_and(|request| {
        matches!(request.action, PlatformAction::ReadCommit) && request.input.iter().any(|(word, _)| word == KEY_FIELD)
    });
    keyed
        && matches!(
            PlatformReply::from_bytes(reply),
            Ok(PlatformReply::Refused {
                reason: PlatformRefusal::BadInput { .. },
                ..
            })
        )
}

/// Reads a written file's logs with this release: each answer that differs from the writer's.
fn read_back(written: &Written) -> Result<(Vec<String>, Vec<String>), String> {
    let mut said = Vec::new();
    let mut broken = Vec::new();
    let written = &written.restored_here(&mut said, &mut broken)?;
    let bundles = control_bundles()?;
    let replies: Vec<Result<Vec<u8>, String>> = written
        .asks
        .iter()
        .map(|ask| match ask.log {
            Log::Platform => platform_answer(&written.tenant_log, &written.platform, ask.now, &ask.request),
            Log::Control => control_answer(&bundles, &written.control, ask.now, &ask.request),
            Log::Record => record_answer(&written.record, ask.now, &ask.request),
            Log::Index => index_answer(&written.index, ask.now, &ask.request),
        })
        .collect();
    for (index, (ask, answered)) in written.asks.iter().zip(&replies).enumerate() {
        let reply = match answered {
            Ok(reply) => reply,
            Err(why) => {
                broken.push(format!("{} came to an error: {why}", ask.what));
                continue;
            }
        };
        // One of the two releases takes no key: a node that asks it so is refused and asks it again by position
        // alone, the next ask (`carried_out`), and carries out what that answer names, which the other release asked
        // by position and key must name too.
        let writer_refused = ask.log == Log::Platform && refuses_the_key(&ask.request, &ask.reply);
        let reader_refused = ask.log == Log::Platform && refuses_the_key(&ask.request, reply);
        if writer_refused != reader_refused {
            let writer_alone = written
                .asks
                .get(index + 1)
                .and_then(|next| changes_in_commit(&next.reply));
            let reader_alone = replies
                .get(index + 1)
                .and_then(|next| next.as_ref().ok())
                .and_then(|next| changes_in_commit(next));
            let (writer, reader) = if writer_refused {
                (writer_alone, changes_in_commit(reply))
            } else {
                (changes_in_commit(&ask.reply), reader_alone)
            };
            said.push(format!(
                "{}: {} refused the key, and asked again by position alone carries out what the other does by its \
                 key: {}",
                ask.what,
                if writer_refused { "the writer" } else { "this release" },
                writer.is_some() && writer == reader
            ));
            if writer.is_none() || writer != reader {
                broken.push(format!(
                    "{}: the writer carries out {writer:?}, this release {reader:?}",
                    ask.what
                ));
            }
            continue;
        }
        let same = match ask.log {
            Log::Platform => platform_kept(&ask.reply) == platform_kept(reply),
            Log::Control => control_kept(&ask.reply) == control_kept(reply),
            Log::Record => ask.reply == *reply,
            Log::Index => index_same(&ask.reply, reply),
        };
        if !same {
            let (was, is) = match ask.log {
                Log::Platform => (
                    format!("{:?}", PlatformReply::from_bytes(&ask.reply)),
                    format!("{:?}", PlatformReply::from_bytes(reply)),
                ),
                Log::Control => (
                    format!("{:?}", ControlReply::from_bytes(&ask.reply)),
                    format!("{:?}", ControlReply::from_bytes(reply)),
                ),
                Log::Record => (
                    String::from_utf8_lossy(&ask.reply).into_owned(),
                    String::from_utf8_lossy(reply).into_owned(),
                ),
                Log::Index => (
                    format!("{:?}", ListReply::from_bytes(&ask.reply)),
                    format!("{:?}", ListReply::from_bytes(reply)),
                ),
            };
            broken.push(format!("{}: the writer answered {was}, this release {is}", ask.what));
        }
    }
    for log in Log::ALL {
        said.push(inventory(log, written.store(log), &mut broken));
    }
    said.push(format!(
        "{} asks; {} answered otherwise or did not read",
        written.asks.len(),
        broken.len()
    ));
    Ok((said, broken))
}

fn read_file(path: &str, said: &mut Vec<String>, broken: &mut Vec<String>) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|why| format!("{path}: {why}"))?;
    let written = Written::parse(&text).map_err(|why| format!("{path}: {why}"))?;
    let (heard, wrong) = read_back(&written)?;
    said.extend(heard.into_iter().map(|line| format!("{path}: {line}")));
    broken.extend(wrong.into_iter().map(|line| format!("{path}: {line}")));
    Ok(())
}

fn run(args: &[String], said: &mut Vec<String>, broken: &mut Vec<String>) -> Result<(), String> {
    match args {
        [mode, file] if mode == "write" => {
            let written = write_both()?;
            fs::write(file, written.text()).map_err(|why| format!("{file}: {why}"))?;
            said.push(format!("wrote four logs and {} answers to {file}", written.asks.len()));
            said.push(unwritten_moves(&written));
            Ok(())
        }
        [mode, files @ ..] if mode == "read" && !files.is_empty() => {
            files.iter().try_for_each(|file| read_file(file, said, broken))
        }
        [mode, dir] if mode == "check" => {
            let written = Written::parse(&write_both()?.text())?;
            said.push(unwritten_moves(&written));
            let (heard, wrong) = read_back(&written)?;
            said.extend(
                heard
                    .into_iter()
                    .map(|line| format!("as this release wrote it: {line}")),
            );
            broken.extend(
                wrong
                    .into_iter()
                    .map(|line| format!("as this release wrote it: {line}")),
            );
            let mut frozen: Vec<String> = fs::read_dir(dir)
                .map_err(|why| format!("{dir}: {why}"))?
                .filter_map(|entry| entry.ok().map(|entry| entry.path().display().to_string()))
                .filter(|path| path.ends_with(".rows"))
                .collect();
            frozen.sort();
            if frozen.is_empty() {
                said.push(format!("{dir} holds no log another release wrote"));
            }
            frozen.iter().try_for_each(|file| read_file(file, said, broken))
        }
        _ => Err("asked as `write <file>`, `read <file>...` or `check <dir>`".to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut said = Vec::new();
    let mut broken = Vec::new();
    let ran = run(&args, &mut said, &mut broken);
    for line in &said {
        println!("fact-log-read-across: {line}");
    }
    if let Err(why) = ran {
        eprintln!("fact-log-read-across: could not run: {why}");
        return ExitCode::from(2);
    }
    if broken.is_empty() {
        println!("fact-log-read-across: every answer read the same as its writer's");
        return ExitCode::SUCCESS;
    }
    for one in &broken {
        eprintln!("fact-log-read-across: broken: {one}");
    }
    ExitCode::from(1)
}
