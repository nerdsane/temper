//! `checks/49-fact-log-key-held` (S-COMMIT-03, S-LOG-10, S-LOG-11): a platform or control log that holds no checkpoint
//! answers a repeat under a key with its first commit at any age, as the releases live before release A answer (they
//! keep no window on these logs); a log that holds a checkpoint, which only a release that keeps checkpoints writes,
//! holds a key to its first commit inside the window alone, as that release reads its own log.
//!
//! Why it matters: callers re-send a fixed key after weeks and take only its first answer. A repeated ClaimPair decided
//! again is refused PairClaimed, which breaks user-node recovery, re-binds and evolves (kernel a Forum post).
//!
//! - The cluster's platform log, no checkpoint: it makes a tenant and claims a pair for it. 31 days later the same claim
//!   under the same key must be told the first commit again (applied, same position, same log); the same claim under a
//!   new key, at the same time, must be refused PairClaimed, so the repeat is one the log would refuse if it decided it.
//! - The same log with a checkpoint at its first commit, as a release that keeps checkpoints stores one: a tenant made
//!   after it under one key is told that commit again 29 days later, and 31 days later the key makes a new commit.
//! - An app's control actor's log, no checkpoint: the maker records, a role is given under a key; 31 days later the same
//!   give under the same key is told the first commit again, by the machine that holds the log and by a fresh one.
//!
//! Exit 1 means a promise is broken, and exit 2 that this could not run.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_ir::encoding::write_u64;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, Decision, Grantable, Policy, RoleRef, Statement, What, Who};
use temper_ir::limits::POLICY_WORK;
use temper_ir::verdict_record::{Basis, ModuleReviews, PinnedTool, THIS_RELEASE, VerdictKey, VerdictRecord};
use temper_kernel::commit::Serving;
use temper_kernel::control::{AdmissionOutcome, ControlReply, ControlRequest, GrantAsked};
use temper_kernel::platform::{
    CLUSTER_LOG, CallerKind, IssuerAudience, Name, OpaqueId, PlatformAction, PlatformMachine, PlatformRefusal,
    PlatformReply, PlatformRequest, Principal, Value, field, tenant_in, tenant_value,
};
use temper_kernel::policy::AuthorizerFactory;
use temper_kernel::read_models::checkpoint_key;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles, ServedMachine};
use temper_kernel::{ActorMachine, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarAuthorizer;

const CHECK: &str = "fact-log-key-held";
/// The first asks' time, in ms.
const T0: u64 = 1_800_000_000_000;
const DAY_MS: u64 = 86_400_000;
const CONTROL: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-control";
const BUNDLE: &str = "1111111111111111111111111111111111111111111111111111111111111111";

// ---- one actor's rows, at a time the check sets ----

#[derive(Clone)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    board: Vec<(NodeRow, Vec<u8>)>,
    running: Option<RunningScope>,
    now_ms: u64,
}

impl Seam {
    fn new(running: Option<RunningScope>) -> Self {
        Self {
            rows: BTreeMap::new(),
            board: Vec::new(),
            running,
            now_ms: T0,
        }
    }
}

impl Txn for Seam {
    fn in_files(&self) -> Result<temper_kernel::InFiles, MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }
    fn now(&self) -> u64 {
        self.now_ms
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
        let under = self
            .rows
            .range(from.to_vec()..)
            .take_while(|(key, _)| key.starts_with(prefix));
        Ok(under
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

impl OnNode for Seam {
    fn running(&self) -> Option<&RunningScope> {
        self.running.as_ref()
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        self.board.iter().find(|(k, _)| *k == row).map(|(_, v)| v.clone())
    }
    fn tell_node(&mut self, row: NodeRow, value: &[u8]) {
        if let Some((_, existing)) = self.board.iter_mut().find(|(k, _)| *k == row) {
            *existing = value.to_vec();
        } else {
            self.board.push((row, value.to_vec()));
        }
    }
}

// ---- the platform log ----

fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

/// One delivery of one ask, on a machine started fresh over the log's rows, as a node starts one.
fn ask(
    rows: &mut Seam,
    key: u64,
    action: PlatformAction,
    input: Vec<(String, Value)>,
) -> Result<PlatformReply, String> {
    let mut machine = PlatformMachine::default();
    machine.runs_in(mint_running(CLUSTER_LOG)).map_err(|why| why.0)?;
    let request = PlatformRequest {
        key,
        action,
        input,
        principal: the_platform(),
        verified_under: None,
    };
    let reply = machine
        .handle(&request.to_bytes().map_err(|why| why.0)?, rows)
        .map_err(|why| why.0)?;
    PlatformReply::from_bytes(&reply).map_err(|why| why.0)
}

fn applied(reply: &PlatformReply) -> Option<(u64, String)> {
    match reply {
        PlatformReply::Applied { position, made, .. } => Some((*position, format!("{made:?}"))),
        _ => None,
    }
}

fn the_claim(tenant: &Value) -> Vec<(String, Value)> {
    let pair = IssuerAudience {
        issuer: "https://tenant.example/people".to_owned(),
        audience: "records".to_owned(),
    };
    vec![
        (field::ISSUER.to_owned(), Value::Text(pair.issuer.as_str().into())),
        (field::AUDIENCE.to_owned(), Value::Text(pair.audience.as_str().into())),
        (field::TENANT.to_owned(), tenant.clone()),
    ]
}

/// The cluster's log with no checkpoint: a claim asked again 31 days later under its key is told its first commit.
fn a_claim_repeated_after_a_month(broken: &mut Vec<String>) -> Result<(), String> {
    let mut rows = Seam::new(None);
    let made = ask(&mut rows, 1, PlatformAction::CreateTenant, Vec::new())?;
    let PlatformReply::Applied { made, .. } = made else {
        return Err(format!("the cluster's log made no tenant: {made:?}"));
    };
    let tenant = made
        .get(&Name::parse(field::TENANT).map_err(|why| format!("{why:?}"))?)
        .and_then(tenant_in)
        .ok_or("a new tenant's reply names no tenant id")?;
    let tenant = tenant_value(tenant);
    let first = ask(&mut rows, 2, PlatformAction::ClaimPair, the_claim(&tenant))?;
    let Some(first) = applied(&first) else {
        return Err(format!("the cluster's log did not take the first claim: {first:?}"));
    };
    rows.now_ms = T0 + 31 * DAY_MS;
    let again = ask(&mut rows, 2, PlatformAction::ClaimPair, the_claim(&tenant))?;
    if applied(&again).as_ref() != Some(&first) {
        broken.push(format!(
            "the cluster's log, which holds no checkpoint, answered a claim asked again under its key 31 days later \
             with {again:?}, not its first commit at {} ({}): a caller that re-sends its key is refused",
            first.0, first.1
        ));
    }
    let anew = ask(&mut rows, 3, PlatformAction::ClaimPair, the_claim(&tenant))?;
    if !matches!(
        anew,
        PlatformReply::Refused {
            reason: PlatformRefusal::PairClaimed,
            ..
        }
    ) {
        return Err(format!(
            "the same claim under a new key was answered {anew:?}, not refused PairClaimed, so the repeat above shows \
             nothing"
        ));
    }
    Ok(())
}

/// A platform log's checkpoint row as a release that keeps checkpoints writes it, of a log whose one commit is at 0:
/// form 1, the position after it, no last time, not gone, and no facts, vault keys or app keys.
fn a_checkpoint_after_the_first_commit() -> Vec<u8> {
    let mut row = vec![1_u8];
    write_u64(1, &mut row);
    row.push(0);
    row.push(0);
    for _ in 0..3 {
        write_u64(0, &mut row);
    }
    row
}

/// The cluster's log with a checkpoint: a key is held to its first commit inside the window, and makes a new one past it.
fn a_checkpointed_log_keeps_the_window(broken: &mut Vec<String>) -> Result<(), String> {
    let mut rows = Seam::new(None);
    let made = ask(&mut rows, 1, PlatformAction::CreateTenant, Vec::new())?;
    if applied(&made).map(|(at, _)| at) != Some(0) {
        return Err(format!("the cluster's first tenant was not its commit 0: {made:?}"));
    }
    rows.rows
        .insert(checkpoint_key(0), a_checkpoint_after_the_first_commit());
    let first = ask(&mut rows, 2, PlatformAction::CreateTenant, Vec::new())?;
    let Some(first) = applied(&first) else {
        return Err(format!(
            "the checkpointed log made no tenant after its checkpoint: {first:?}"
        ));
    };
    if first.0 != 1 {
        return Err(format!("the checkpointed log's next tenant was at {}, not 1", first.0));
    }
    let mut inside = rows.clone();
    inside.now_ms = T0 + 29 * DAY_MS;
    let again = ask(&mut inside, 2, PlatformAction::CreateTenant, Vec::new())?;
    if applied(&again).as_ref() != Some(&first) {
        broken.push(format!(
            "a checkpointed platform log answered a key asked again 29 days later with {again:?}, not its first \
             commit at 1: inside the window a key is held to it (S-COMMIT-03)"
        ));
    }
    rows.now_ms = T0 + 31 * DAY_MS;
    let past = ask(&mut rows, 2, PlatformAction::CreateTenant, Vec::new())?;
    match applied(&past) {
        Some((2, _)) => {}
        _ => broken.push(format!(
            "a checkpointed platform log answered a key asked again 31 days later with {past:?}, not a new commit at \
             2: past the window a key makes a new write, as the release that keeps checkpoints reads its log"
        )),
    }
    Ok(())
}

// ---- the control log ----

struct Authorizers;

impl AuthorizerFactory for Authorizers {
    type Authorizer = CedarAuthorizer;
    fn authorizer_for(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> Self::Authorizer {
        CedarAuthorizer::serving(app, POLICY_WORK.value(), serving_in)
    }
}

fn name(s: &str) -> Result<Name, String> {
    Name::parse(s).map_err(|why| format!("{s} is no name: {why:?}"))
}

fn id(s: &str) -> Result<OpaqueId, String> {
    OpaqueId::parse(s).map_err(|why| format!("{s} is no id: {why:?}"))
}

/// An app whose policy lets a person propose and deploy it and give a role, and nothing else.
fn an_app() -> Result<App, String> {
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

/// The verdict admission ends a proposal of this bundle with: admitted.
fn admitted(bundle: &str) -> Result<String, String> {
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

fn fresh(running: &RunningScope, bundles: &NodeBundles, seam: &mut Seam) -> Result<ServedMachine, String> {
    let RunningScope::Actor(actor) = running else {
        return Err("the control actor's scope is no actor's".to_owned());
    };
    let mut machine = ServedMachine::default();
    machine.serves(bundles, actor);
    machine
        .recovered(Some(running), seam)
        .map_err(|why| format!("the control actor did not start: {why:?}"))?;
    Ok(machine)
}

fn control(
    machine: &mut ServedMachine,
    bundles: &NodeBundles,
    seam: &mut Seam,
    asked: &ControlRequest,
) -> Result<ControlReply, String> {
    let body = asked.to_bytes().map_err(|why| format!("{why:?}"))?;
    let raw = machine
        .handle_on_node(&body, bundles, &Authorizers, seam)
        .ok_or("the control actor took no request")?
        .map_err(|why| format!("the control actor failed: {why:?}"))?;
    ControlReply::from_bytes(&raw).map_err(|why| format!("{why:?}"))
}

/// An app's control log with no checkpoint: a give asked again 31 days later under its key is told its first commit.
fn a_give_repeated_after_a_month(broken: &mut Vec<String>) -> Result<(), String> {
    let running = mint_running(CONTROL).map_err(|why| format!("{why:?}"))?;
    let RunningScope::Actor(actor) = &running else {
        return Err("the control actor's scope is no actor's".to_owned());
    };
    let held = HeldBundle::of(
        an_app()?,
        Serving {
            bundle: String::new(),
            control_position: 0,
        },
    )
    .also_holds(BUNDLE, an_app()?);
    let mut bundles = NodeBundles::default();
    bundles.hold(&actor.app(), held);
    let mut seam = Seam::new(Some(running.clone()));
    let mut machine = fresh(&running, &bundles, &mut seam)?;
    let maker = ControlRequest::maker(0, id("maker1")?).map_err(|why| format!("{why:?}"))?;
    let recorded = control(&mut machine, &bundles, &mut seam, &maker)?;
    if !matches!(recorded, ControlReply::Committed { .. }) {
        return Err(format!("the control log did not record its maker: {recorded:?}"));
    }
    let maker1 = Principal::verified(CallerKind::Person, id("maker1")?, None);
    seam.now_ms += 10;
    let proposed = ControlRequest::Propose {
        bundle: BUNDLE.to_owned(),
        parent: String::new(),
        principal: maker1.clone(),
        key: "prop-1".to_owned(),
        source: None,
    };
    let ControlReply::Proposed { position: proposal } = control(&mut machine, &bundles, &mut seam, &proposed)? else {
        return Err("the control log did not take the proposal".to_owned());
    };
    seam.now_ms += 10;
    let ended = ControlRequest::EndAdmission {
        proposal,
        verdict: admitted(BUNDLE)?,
    };
    let ended = control(&mut machine, &bundles, &mut seam, &ended)?;
    if !matches!(
        ended,
        ControlReply::Admission {
            outcome: AdmissionOutcome::Admitted,
            ..
        }
    ) {
        return Err(format!("the proposal was not admitted: {ended:?}"));
    }
    seam.now_ms += 10;
    let deploy = ControlRequest::Deploy {
        proposal,
        principal: maker1.clone(),
        key: "deploy-1".to_owned(),
    };
    let ControlReply::Committed { position: deployed } = control(&mut machine, &bundles, &mut seam, &deploy)? else {
        return Err("the control log did not deploy the bundle".to_owned());
    };
    seam.tell_node(NodeRow::Barrier, &deployed.to_be_bytes());
    let give = ControlRequest::Give {
        grant: GrantAsked {
            holder: id("u0")?,
            gives: Grantable::Role(RoleRef(name("clerk")?)),
            scope: None,
            expiry: None,
            budget: None,
        },
        principal: maker1,
        key: "give-0".to_owned(),
    };
    seam.now_ms += 10;
    let first = control(&mut machine, &bundles, &mut seam, &give)?;
    if !matches!(first, ControlReply::Committed { .. }) {
        return Err(format!("the control log did not take the first give: {first:?}"));
    }
    seam.now_ms = T0 + 31 * DAY_MS;
    let mut cold_seam = seam.clone();
    let warm = control(&mut machine, &bundles, &mut seam, &give)?;
    let mut cold_machine = fresh(&running, &bundles, &mut cold_seam)?;
    let cold = control(&mut cold_machine, &bundles, &mut cold_seam, &give)?;
    for (who, again) in [("the machine that holds it", warm), ("a fresh machine", cold)] {
        if again != first {
            broken.push(format!(
                "an app's control log, which holds no checkpoint, answered a give asked again under its key 31 days \
                 later on {who} with {again:?}, not its first commit {first:?}"
            ));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    let parts: [(&str, fn(&mut Vec<String>) -> Result<(), String>); 3] = [
        ("a claim asked again after a month", a_claim_repeated_after_a_month),
        ("a checkpointed platform log", a_checkpointed_log_keeps_the_window),
        ("a give asked again after a month", a_give_repeated_after_a_month),
    ];
    for (what, part) in parts {
        if let Err(why) = part(&mut broken) {
            for line in &broken {
                println!("{CHECK}: {line}");
            }
            println!("{CHECK}: could not run {what}: {why}");
            return ExitCode::from(2);
        }
    }
    for line in &broken {
        println!("{CHECK}: {line}");
    }
    if broken.is_empty() {
        println!("{CHECK}: ok");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
