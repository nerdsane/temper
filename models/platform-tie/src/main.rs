//! `platform-tie walk`: seeded walks of the platform model's steps, each asked of the production platform logs too: the
//! cluster's log and each tenant's, each on the one machine a host runs for it (`PlatformMachine`), over rows in memory at the
//! seam (`Txn`), asked as the authenticator asks them, and a node's first start as `NodeStarts` asks it. The model and the machine must
//! agree at each step on whether it wrote, which tenant holds the pair and which has it bound, whether an id is new, what a
//! vault's compare-and-set says, whether the platform issuer is recorded, and the position a read names. Then each rule it's
//! handed, as `checks/models-of-the-rest/walks.txt` names them, is taken out of the model in turn, and some walk must differ.
//! `README.md` says what this reaches and what it doesn't.
#[path = "../../kernel/stateright/platform-held/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/platform-held/src/props.rs"]
mod props;

use model::{Platform, State, Step};
use small::Small;
use stateright::Model;
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use temper_kernel::platform::{
    CLUSTER_LOG, CallerKind, Int, IssuerAudience, LogPosition, Name, OpaqueId, PlatformAction, PlatformMachine,
    PlatformRefusal, PlatformReply, PlatformRequest, Principal, TenantId, Value, app_in, field, tenant_in, tenant_value,
};
use temper_kernel::scope::mint_running;
use temper_kernel::start::{ConfiguredIssuer, NodeStarts, OperatorConfig};
use temper_kernel::{ActorMachine, MachineError, Row, Txn};

/// Long enough for both tenants to claim, bind, write their vaults and lose one of them, and short enough that there are many.
const WALKS: u64 = 300;
const LONGEST_WALK: usize = 60;
const SIZES: [&str; 6] = ["default", "claims", "rotation", "ids", "boots", "vault"];
/// The one pair the model's tenants claim.
const ISSUER: &str = "https://shared.example";
const AUDIENCE: &str = "records";
/// The platform's own issuer, which no tenant's pair shares.
const PLATFORM_ISSUER: &str = "https://platform.example";
/// The name a vault write writes, in the one app each tenant keeps for it.
const HANDLE: &str = "token";
/// P-256's base point, which is on its curve: a binding takes no other kind of key, and nothing here verifies a signature.
const X: &str = "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296";
const Y: &str = "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5";

/// The transaction, at the seam: the rows a holder has, at the epoch it holds. It's what the runtime gives a handler, in memory,
/// and it keeps whether the handler wrote.
#[derive(Clone, Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    epoch: u64,
    wrote: bool,
}

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        1_000
    }
    fn epoch(&self) -> u64 {
        self.epoch
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.wrote = true;
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.wrote = true;
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

fn name(word: &str) -> Result<Name, String> {
    Name::parse(word).map_err(|why| format!("{word} is no name: {why:?}"))
}

fn text(words: &str) -> Value {
    Value::Text(words.into())
}

fn number(position: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(position)))
}

/// A binding's keys: one, under this version's id.
fn keys(version: u8) -> Result<Value, String> {
    let parts = [("kid", text(&format!("k{version}"))), ("crv", text("P-256")), ("x", text(X)), ("y", text(Y))];
    let parts = parts.into_iter().map(|(word, value)| Ok((name(word)?, value))).collect::<Result<BTreeMap<_, _>, String>>()?;
    Ok(Value::List(vec![Value::Record(parts.into())]))
}

fn the_pair() -> IssuerAudience {
    IssuerAudience { issuer: ISSUER.to_owned(), audience: AUDIENCE.to_owned() }
}

fn pair_input(pair: &IssuerAudience) -> Vec<(String, Value)> {
    vec![(field::ISSUER.to_owned(), text(&pair.issuer)), (field::AUDIENCE.to_owned(), text(&pair.audience))]
}

/// The platform, as the authenticator verifies it: the one caller that claims, binds, rotates and deletes.
fn platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

/// A person, as the authenticator verifies one under a tenant's binding that signs people in: who makes an app.
fn a_person() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("person-1".to_owned()), None)
}

/// One ask of a platform log, under a key of its own.
fn asked(key: &mut u64, action: PlatformAction, input: Vec<(String, Value)>, principal: Principal, under: Option<&IssuerAudience>) -> PlatformRequest {
    *key += 1;
    PlatformRequest { key: *key, action, input, principal, verified_under: under.cloned() }
}

/// What every reply says it read.
fn read_of(reply: &PlatformReply) -> &[LogPosition] {
    match reply {
        PlatformReply::Applied { read, .. } | PlatformReply::Found { read, .. } | PlatformReply::Refused { read, .. } => read,
    }
}

/// One platform log: the production machine a host runs for it, on what its holder has landed. Each commit here lands
/// as it's made, as each lands in one step of the model.
struct Log {
    name: String,
    machine: PlatformMachine,
    rows: Rows,
    commits: u64,
}

impl Log {
    /// A holder's machine, as a host makes one and starts it, on a log with nothing in it yet.
    fn started(name: &str) -> Result<Self, String> {
        let mut machine = PlatformMachine::default();
        machine.runs_in(mint_running(name)).map_err(|why| format!("{why:?}"))?;
        let mut rows = Rows { rows: BTreeMap::new(), epoch: 1, wrote: false };
        let running = mint_running(name).ok();
        machine.recovered(running.as_ref(), &mut rows).map_err(|why| format!("{name} did not start: {why:?}"))?;
        Ok(Self { name: name.to_owned(), machine, rows, commits: 0 })
    }

    /// Asks as a handler would, and says whether it wrote.
    fn ask_bytes(&mut self, body: &[u8]) -> Result<(Vec<u8>, bool), MachineError> {
        self.rows.wrote = false;
        let reply = self.machine.handle(body, &mut self.rows)?;
        let wrote = self.rows.wrote;
        self.commits += u64::from(wrote);
        Ok((reply, wrote))
    }

    fn ask(&mut self, request: &PlatformRequest) -> Result<(PlatformReply, bool), MachineError> {
        let (reply, wrote) = self.ask_bytes(&request.to_bytes()?)?;
        Ok((PlatformReply::from_bytes(&reply)?, wrote))
    }

    /// A read, and whether it wrote, which ends the walk: a read that wrote is a disagreement.
    fn read(&mut self, request: &PlatformRequest) -> Result<(PlatformReply, bool), MachineError> {
        self.ask(request)
    }

    /// Where its last commit is, which is what a decision on it read.
    fn last(&self) -> Option<LogPosition> {
        self.commits.checked_sub(1).map(|position| LogPosition { log: self.name.clone(), position })
    }
}

/// A tenant the cluster's log made, with its own log.
struct Tenant {
    id: TenantId,
    log: Log,
    /// Its people's pair, bound as signing people in: what its apps' maker and its vault's writer verify under.
    site: IssuerAudience,
    /// The app whose vault key the model's writes write.
    vault_app: Value,
    /// The version each of the model's vault versions is in this log: 0 before any write.
    versions: Vec<u64>,
    /// How many writes the vault app's control actor has decided. That actor isn't part of this tie, so each write it carries
    /// names the next position of that actor's log as the one it was decided at (C1, S-DOOR-03).
    decided: u64,
    deleted: bool,
}

/// The production platform logs, and what the model's steps have done with them.
struct Real {
    cluster: Log,
    /// The model's tenants, by its numbers, and one more where its apps go once those are deleted.
    tenants: Vec<Tenant>,
    /// Where in the cluster's log each tenant's claim on the pair is, as the authenticator heard.
    claims: BTreeMap<u8, u64>,
    /// Every id the machine gave, a tenant's or an app's.
    given: BTreeSet<String>,
    /// The id the machine gave for each of the model's.
    apps: BTreeMap<u8, String>,
    key: u64,
    made: u64,
}

impl Real {
    fn new(tenants: u8) -> Result<Self, String> {
        let mut real = Self {
            cluster: Log::started(CLUSTER_LOG)?,
            tenants: vec![],
            claims: BTreeMap::new(),
            given: BTreeSet::new(),
            apps: BTreeMap::new(),
            key: 0,
            made: 0,
        };
        for index in 0..=tenants {
            let tenant = real.made_tenant(index)?;
            real.tenants.push(tenant);
        }
        Ok(real)
    }

    fn fresh(&mut self, id: String, what: &str) -> Result<(), String> {
        if self.given.insert(id.clone()) { Ok(()) } else { Err(format!("{what} got {id}, an id given before")) }
    }

    /// A tenant as the platform makes one: its id drawn in the cluster's log, then its people's pair claimed there and bound
    /// in its own log naming that claim, as the authenticator binds a pair, then one app for its vault.
    fn made_tenant(&mut self, index: u8) -> Result<Tenant, String> {
        let failed = |why: MachineError| format!("{why:?}");
        let request = asked(&mut self.key, PlatformAction::CreateTenant, vec![], platform(), None);
        let made = match self.cluster.ask(&request).map_err(failed)? {
            (PlatformReply::Applied { made, .. }, true) => made,
            other => return Err(format!("a new tenant got {other:?}")),
        };
        let id = made.get(&name(field::TENANT)?).and_then(tenant_in).ok_or("a new tenant's reply names no tenant")?;
        let Some(Value::Text(log)) = made.get(&name(field::LOG)?) else {
            return Err("a new tenant's reply names no log".to_owned());
        };
        self.fresh(id.as_value_text(), "a new tenant")?;
        let mut tenant_log = Log::started(log.as_str())?;
        let site = IssuerAudience { issuer: format!("https://site-{index}.example"), audience: "people".to_owned() };
        let mut claim = pair_input(&site);
        claim.push((field::TENANT.to_owned(), tenant_value(id)));
        let request = asked(&mut self.key, PlatformAction::ClaimPair, claim, platform(), None);
        let position = match self.cluster.ask(&request).map_err(failed)? {
            (PlatformReply::Applied { position, .. }, true) => position,
            other => return Err(format!("a claim of a tenant's own pair got {other:?}")),
        };
        let mut bind = pair_input(&site);
        bind.push((field::KEYS.to_owned(), keys(0)?));
        bind.push((field::CLAIM_POSITION.to_owned(), number(position)));
        bind.push((field::SIGNS_PEOPLE_IN.to_owned(), Value::Bool(true)));
        let request = asked(&mut self.key, PlatformAction::BindIssuer, bind, platform(), None);
        match tenant_log.ask(&request).map_err(failed)? {
            (PlatformReply::Applied { .. }, true) => {}
            other => return Err(format!("a binding of a tenant's own pair got {other:?}")),
        }
        let (app, vault_app) = new_app(&mut self.key, &mut self.made, &mut tenant_log, &site)?;
        self.fresh(app, "the app a vault is written in")?;
        Ok(Tenant { id, log: tenant_log, site, vault_app, versions: vec![0], decided: 0, deleted: false })
    }
}

/// An app a person makes in this log, and its id.
fn new_app(key: &mut u64, made: &mut u64, log: &mut Log, site: &IssuerAudience) -> Result<(String, Value), String> {
    *made += 1;
    let readable = vec![(field::READABLE_NAME.to_owned(), text(&format!("app-{made}")))];
    let request = asked(key, PlatformAction::CreateApp, readable, a_person(), Some(site));
    match log.ask(&request).map_err(|why| format!("{why:?}"))? {
        (PlatformReply::Applied { made, .. }, true) => {
            let app = made.get(&name(field::APP)?).cloned().ok_or("a new app's reply names no app")?;
            let id = app_in(&app).ok_or("a new app's reply names no app's id")?;
            Ok((id.as_value_text(), app))
        }
        other => Err(format!("a new app got {other:?}")),
    }
}

/// The steps whose code is on `main`. Nothing releases a claim, so there's no abandon, and nothing holds a rotation's answer
/// until every node has adopted it, so there's no adopt and no answer: `README.md` says so.
fn on_main(step: &Step) -> bool {
    !matches!(step, Step::Abandon(_) | Step::Adopt(..) | Step::Answer(_))
}

/// A step of a tenant the model deleted: the model leaves out a delete's walls, and the code refuses all of them.
fn of_the_deleted(s: &State, step: &Step) -> bool {
    let tenant = match *step {
        Step::AskClaim(tenant) | Step::Bind(tenant) | Step::Rotate(tenant) | Step::Verify(_, tenant) | Step::DeleteTenant(tenant) => tenant,
        Step::VaultWrite { tenant, .. } => tenant,
        _ => return false,
    };
    s.tenants[tenant as usize].deleted
}

/// What the model says this step did, and what the machine says it did.
fn step_both(m: &Platform, s: &State, step: Step, real: &mut Real, reached: &mut Reached) -> Result<Option<State>, String> {
    let next = m.next_state(s, step);
    let failed = |why: MachineError| format!("{step:?}: the machine could not run: {why:?}");
    let said = |why: String| format!("{step:?}: {why}");
    let sides = |model: bool, machine: bool| -> Result<(), String> {
        if model == machine {
            return Ok(());
        }
        let did = |wrote: bool| if wrote { "wrote" } else { "wrote nothing" };
        Err(format!("{step:?}: the model {} and the machine {}", did(model), did(machine)))
    };
    match step {
        Step::AskClaim(tenant) => {
            let wrote_model = next.as_ref().is_some_and(|n| n.claims.len() > s.claims.len());
            let mut input = pair_input(&the_pair());
            input.push((field::TENANT.to_owned(), tenant_value(real.tenants[tenant as usize].id)));
            let request = asked(&mut real.key, PlatformAction::ClaimPair, input, platform(), None);
            let (reply, wrote) = real.cluster.ask(&request).map_err(failed)?;
            sides(wrote_model, wrote)?;
            match reply {
                PlatformReply::Applied { position, .. } if wrote => {
                    real.claims.insert(tenant, position);
                    reached.claims += 1;
                }
                PlatformReply::Refused { reason: PlatformRefusal::PairClaimed, .. } => {
                    reached.claims_refused += usize::from(s.claims.iter().any(|claim| !claim.released && claim.tenant != tenant));
                }
                other => return Err(said(format!("the machine said {other:?}, which is neither a claim nor a claimed pair"))),
            }
        }
        // The authenticator binds only once it has heard its claim granted, naming where it is.
        Step::Bind(tenant) if s.tenants[tenant as usize].asked => {
            let wrote_model = next.as_ref().is_some_and(|n| n.tenants[tenant as usize].bound && !s.tenants[tenant as usize].bound);
            let claim = *real.claims.get(&tenant).ok_or_else(|| said("the model's tenant heard a claim the machine never granted".to_owned()))?;
            let mut input = pair_input(&the_pair());
            input.push((field::KEYS.to_owned(), keys(0)?));
            input.push((field::CLAIM_POSITION.to_owned(), number(claim)));
            let request = asked(&mut real.key, PlatformAction::BindIssuer, input, platform(), None);
            let (reply, wrote) = real.tenants[tenant as usize].log.ask(&request).map_err(failed)?;
            sides(wrote_model, wrote)?;
            match reply {
                PlatformReply::Applied { .. } if wrote => reached.binds += 1,
                PlatformReply::Refused { reason: PlatformRefusal::AlreadyRecorded, .. } => {}
                other => return Err(said(format!("the machine said {other:?}, which is neither a binding nor one already there"))),
            }
        }
        Step::Rotate(tenant) if next.is_some() => {
            let version = next.as_ref().map_or(0, |n| n.tenants[tenant as usize].key_version);
            let mut input = pair_input(&real.tenants[tenant as usize].site);
            input.push((field::KEYS.to_owned(), keys(version)?));
            let request = asked(&mut real.key, PlatformAction::RotateKeys, input, platform(), None);
            let (_, wrote) = real.tenants[tenant as usize].log.ask(&request).map_err(failed)?;
            sides(true, wrote)?;
            reached.rotations += 1;
        }
        // What the authenticator reads on the way to verifying a credential: whose the pair is, in the cluster's log, then its binding,
        // in that tenant's. Each is a decision, and must name the position of the log it read.
        Step::Verify(_, tenant) => {
            let named_model = !next.as_ref().unwrap_or(s).named_no_position;
            let site = real.tenants[tenant as usize].site.clone();
            let request = asked(&mut real.key, PlatformAction::ResolveIssuer, pair_input(&site), platform(), None);
            let (whose, wrote_whose) = real.cluster.read(&request).map_err(failed)?;
            let request = asked(&mut real.key, PlatformAction::ReadBinding, pair_input(&site), platform(), None);
            let log = &mut real.tenants[tenant as usize].log;
            let (binding, wrote_binding) = log.read(&request).map_err(failed)?;
            if wrote_whose || wrote_binding {
                return Err(said("a read wrote".to_owned()));
            }
            for reply in [&whose, &binding] {
                if !matches!(reply, PlatformReply::Found { .. }) {
                    return Err(said(format!("the authenticator's read of a bound pair said {reply:?}")));
                }
            }
            let named = |reply: &PlatformReply, log: &Log| log.last().is_some_and(|last| read_of(reply) == [last]);
            let named_real = named(&whose, &real.cluster) && named(&binding, &real.tenants[tenant as usize].log);
            if named_model != named_real {
                let says = |named: bool| if named { "named the position it read" } else { "named no position" };
                return Err(said(format!(
                    "the model's decision {} and the machine's {}: it said it read {:?} and {:?}",
                    says(named_model),
                    says(named_real),
                    read_of(&whose),
                    read_of(&binding)
                )));
            }
            reached.verifies += 1;
        }
        // An app's id, made by a person in a live tenant's log: the model's first live tenant, or the one more past them.
        Step::NewApp if next.is_some() => {
            let id = s.next_id;
            let at = (0..s.tenants.len()).find(|&index| !s.tenants[index].deleted).unwrap_or(s.tenants.len());
            let t = &mut real.tenants[at];
            let (app, _) = new_app(&mut real.key, &mut real.made, &mut t.log, &t.site).map_err(said)?;
            match real.apps.get(&id) {
                Some(earlier) if *earlier != app => {
                    return Err(said(format!("the model gave id {id} again, which the machine gave as {earlier}, and the machine gave {app}, a new one")));
                }
                None if real.given.contains(&app) => {
                    return Err(said(format!("the model gave a new id, {id}, and the machine gave {app} again")));
                }
                _ => {}
            }
            real.apps.insert(id, app.clone());
            real.given.insert(app);
            reached.apps += 1;
            reached.apps_after_a_delete += usize::from(s.deletes > 0);
        }
        Step::DeleteTenant(tenant) if next.is_some() => {
            let request = asked(&mut real.key, PlatformAction::DeleteTenant, vec![], platform(), None);
            let (_, wrote) = real.tenants[tenant as usize].log.ask(&request).map_err(failed)?;
            sides(true, wrote)?;
            real.tenants[tenant as usize].deleted = true;
            reached.deletes += 1;
        }
        // A node boots, and asks the cluster's log what its first start asks, until it has nothing more to ask.
        Step::Boot if next.is_some() => {
            let wrote_model = next.as_ref().is_some_and(|n| n.first_start_records > s.first_start_records);
            let configured = ConfiguredIssuer { issuer: PLATFORM_ISSUER.to_owned(), keys: keys(0)? };
            let mut node = NodeStarts::booted_on(&OperatorConfig { platform_issuer: Some(configured) });
            let mut wrote = false;
            let mut asks = 0;
            while let Some(ask) = node.next_ask() {
                asks += 1;
                if asks > 8 {
                    return Err(said("a node's first start asked on and on".to_owned()));
                }
                let (reply, wrote_one) = real.cluster.ask_bytes(&ask).map_err(failed)?;
                wrote |= wrote_one;
                node.heard(Some(&reply));
            }
            sides(wrote_model, wrote)?;
            if !node.reports().is_empty() {
                return Err(said(format!("a node booted on what the log holds says it differs: {:?}", node.reports())));
            }
            reached.first_records += usize::from(wrote);
            reached.later_boots += usize::from(s.first_start_records > 0);
        }
        // A person's write of the tenant's vault key against the version the model's write read. Its app's control actor
        // decides it, and the platform carries it here (C1, decision 191 (p)), so the tenant's log takes it from the platform.
        Step::VaultWrite { tenant, read }
            if read <= s.tenants[tenant as usize].vault_version && s.tenants[tenant as usize].vault_writes < m.size.vault_writes =>
        {
            let wrote_model = next.is_some();
            let t = &mut real.tenants[tenant as usize];
            t.decided += 1;
            let input = vec![
                (field::APP.to_owned(), t.vault_app.clone()),
                (field::HANDLE.to_owned(), text(HANDLE)),
                (field::EXPECTED.to_owned(), number(t.versions[read as usize])),
                // The position of the control actor's move that decided it, which the tenant's log takes it on.
                (field::DECIDED_AT.to_owned(), number(t.decided)),
            ];
            let request = asked(&mut real.key, PlatformAction::WriteVaultKey, input, platform(), None);
            let (reply, wrote) = t.log.ask(&request).map_err(failed)?;
            sides(wrote_model, wrote)?;
            let now_at = t.versions[s.tenants[tenant as usize].vault_version as usize];
            match reply {
                PlatformReply::Applied { position, made, .. } if wrote => {
                    if made.get(&name(field::VERSION)?) != Some(&number(position)) {
                        return Err(said(format!("a write at {position} said its version is {made:?}")));
                    }
                    t.versions.push(position);
                    reached.vault_writes += 1;
                }
                PlatformReply::Refused { reason: PlatformRefusal::StaleVersion { current }, .. } if current == now_at => {
                    reached.stale_writes += 1;
                }
                other => return Err(said(format!("the machine said {other:?}, with the key at {now_at}"))),
            }
        }
        _ => {}
    }
    Ok(next)
}

/// With the step taken, the two read the same: whose the pair is and where it's bound, each tenant's keys and vault, and
/// whether the platform issuer is recorded.
fn agree(s: &State, real: &mut Real) -> Result<(), String> {
    let failed = |why: MachineError| format!("the machine could not read: {why:?}");
    let left = |what: &str| format!("a read of {what} wrote");
    let holder = s.claims.iter().find(|claim| !claim.released).map(|claim| claim.tenant);
    let request = asked(&mut real.key, PlatformAction::ResolveIssuer, pair_input(&the_pair()), platform(), None);
    let held = match real.cluster.read(&request).map_err(failed)? {
        (_, true) => return Err(left("whose the pair is")),
        (PlatformReply::Found { fact, .. }, false) => {
            let id = fact.get(&name(field::TENANT)?).and_then(tenant_in);
            let index = real.tenants.iter().position(|tenant| Some(tenant.id) == id);
            Some(index.and_then(|index| u8::try_from(index).ok()).ok_or_else(|| format!("the pair is held by {id:?}, no tenant made here"))?)
        }
        (PlatformReply::Refused { reason: PlatformRefusal::NoSuch, .. }, false) => None,
        (other, false) => return Err(format!("a read of whose the pair is said {other:?}")),
    };
    if held != holder {
        return Err(format!("the model's pair is held by tenant {holder:?} and the machine's by {held:?}"));
    }
    for (index, tenant) in s.tenants.iter().enumerate() {
        if tenant.deleted {
            continue;
        }
        let t = &mut real.tenants[index];
        let request = asked(&mut real.key, PlatformAction::ReadBinding, pair_input(&the_pair()), platform(), None);
        let bound = match t.log.read(&request).map_err(failed)? {
            (_, true) => return Err(left("a binding")),
            (PlatformReply::Found { .. }, false) => true,
            (PlatformReply::Refused { reason: PlatformRefusal::NoSuch, .. }, false) => false,
            (other, false) => return Err(format!("tenant {index}: a read of the pair's binding said {other:?}")),
        };
        if bound != tenant.bound {
            return Err(format!("tenant {index}: the model's has the pair bound: {}, and the machine's: {bound}", tenant.bound));
        }
        let request = asked(&mut real.key, PlatformAction::ReadBinding, pair_input(&t.site), platform(), None);
        let (reply, wrote) = t.log.read(&request).map_err(failed)?;
        let kid = match (&reply, wrote) {
            (PlatformReply::Found { fact, .. }, false) => match fact.get(&name(field::KEYS)?) {
                Some(Value::List(keys)) => match keys.first() {
                    Some(Value::Record(parts)) => parts.get(&name("kid")?).cloned(),
                    _ => None,
                },
                _ => None,
            },
            _ => return Err(format!("tenant {index}: a read of its own pair's binding said {reply:?}, and wrote: {wrote}")),
        };
        if kid != Some(text(&format!("k{}", tenant.key_version))) {
            return Err(format!("tenant {index}: the model's keys are at version {} and the machine's binding holds {kid:?}", tenant.key_version));
        }
        let input = vec![(field::APP.to_owned(), t.vault_app.clone()), (field::HANDLE.to_owned(), text(HANDLE))];
        let request = asked(&mut real.key, PlatformAction::ReadVaultEntry, input, platform(), None);
        let version = match t.log.read(&request).map_err(failed)? {
            (_, true) => return Err(left("a vault key")),
            (PlatformReply::Found { fact, .. }, false) => fact.get(&name(field::VERSION)?).cloned(),
            (PlatformReply::Refused { reason: PlatformRefusal::NoSuch, .. }, false) => None,
            (other, false) => return Err(format!("tenant {index}: a read of its vault key said {other:?}")),
        };
        let wanted = (tenant.vault_version > 0).then(|| number(t.versions[tenant.vault_version as usize]));
        if version != wanted {
            return Err(format!("tenant {index}: the model's vault key is at version {} ({wanted:?} here), and the machine's at {version:?}", tenant.vault_version));
        }
    }
    let request = asked(&mut real.key, PlatformAction::ReadPlatformIssuer, vec![], platform(), None);
    let recorded = match real.cluster.read(&request).map_err(failed)? {
        (_, true) => return Err(left("the platform issuer")),
        (PlatformReply::Found { .. }, false) => true,
        (PlatformReply::Refused { reason: PlatformRefusal::NoSuch, .. }, false) => false,
        (other, false) => return Err(format!("a read of the platform issuer said {other:?}")),
    };
    if recorded != (s.first_start_records > 0) {
        return Err(format!("the model has recorded the platform issuer {} times, and the machine's log holds it: {recorded}", s.first_start_records));
    }
    Ok(())
}

/// What the walks reached, so that walks that never got there can't pass for ones that agreed.
#[derive(Default)]
struct Reached {
    steps: usize,
    claims: usize,
    /// A claim refused while another tenant held the pair.
    claims_refused: usize,
    binds: usize,
    rotations: usize,
    verifies: usize,
    apps: usize,
    apps_after_a_delete: usize,
    deletes: usize,
    first_records: usize,
    /// A boot after the platform issuer was recorded.
    later_boots: usize,
    vault_writes: usize,
    /// A vault write against a version the key had moved past.
    stale_writes: usize,
}

fn walk(size: &str, seed: u64, without: Option<&'static str>, reached: &mut Reached) -> Result<(), String> {
    let m = Platform::at(size, &[], without).ok_or("no such size")?;
    let mut s = m.init_states().remove(0);
    let mut real = Real::new(m.size.tenants).map_err(|why| format!("{size} seed {seed}: the platform logs did not set up: {why}"))?;
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut taken = vec![];
    let mut draw = |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range as u64) as usize
    };
    for _ in 0..LONGEST_WALK {
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        steps.retain(|step| on_main(step) && !of_the_deleted(&s, step));
        // Mostly what can go on, so a walk gets somewhere, and sometimes anything, so a refusal is asked for too.
        let can_go: Vec<Step> = steps.iter().copied().filter(|step| m.next_state(&s, *step).is_some_and(|t| t != s)).collect();
        let among = if can_go.is_empty() || draw(4) == 0 { &steps } else { &can_go };
        let step = among[draw(among.len())];
        taken.push(step);
        let next = step_both(&m, &s, step, &mut real, reached).map_err(|why| format!("{size} seed {seed}: {why}\n  after {taken:?}"))?;
        if let Some(next) = next {
            s = next;
        }
        reached.steps += 1;
        agree(&s, &mut real).map_err(|why| format!("{size} seed {seed}: {why}\n  after {taken:?}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("walk") {
        eprintln!("usage: platform-tie walk [rule ...]");
        return ExitCode::from(2);
    }
    // The rules this is handed are each one of the model's, as `checks/models-of-the-rest/walks.txt` names them.
    let mut named = vec![];
    for word in &args[1..] {
        let Some(rule) = model::RULES.iter().find(|rule| rule.name == word.as_str()) else {
            println!("platform-tie: {word} is no rule of the model");
            return ExitCode::from(1);
        };
        named.push(rule.name);
    }
    let mut reached = Reached::default();
    for size in SIZES {
        for seed in 1..=WALKS {
            if let Err(why) = walk(size, seed, None, &mut reached) {
                println!("platform-tie: {why}");
                return ExitCode::from(1);
            }
        }
    }
    let Reached { steps, claims, claims_refused, binds, rotations, verifies, apps, apps_after_a_delete, deletes, first_records, later_boots, vault_writes, stale_writes } = reached;
    // Walks that never got there would agree with anything.
    if claims_refused < 200 || binds < 100 || verifies < 1000 || apps_after_a_delete < 200 || later_boots < 200 || stale_writes < 10 {
        println!(
            "platform-tie: {claims_refused} claims refused while another held the pair, {binds} bindings, {verifies} reads by the authenticator, {apps_after_a_delete} apps after a delete, {later_boots} boots after the first and {stale_writes} stale vault writes in {steps} steps say too little"
        );
        return ExitCode::from(1);
    }
    // Each rule taken out of the model must make some walk differ, or this doesn't hold the code to it.
    for &rule in &named {
        let differs = SIZES.iter().find_map(|size| (1..=WALKS).find_map(|seed| walk(size, seed, Some(rule), &mut Reached::default()).err()));
        match differs {
            Some(why) => println!("platform-tie: without {rule}: {}", why.lines().next().unwrap_or_default()),
            None => {
                println!("platform-tie: with {rule} taken out of the model, every walk agrees with the machine, so this doesn't walk it");
                return ExitCode::from(1);
            }
        }
    }
    println!(
        "platform-tie: {WALKS} walks at each of {SIZES:?}, {steps} steps, {claims} claims and {claims_refused} refused while another held the pair, {binds} bindings, {rotations} rotations, {verifies} reads by the authenticator, {apps} apps ({apps_after_a_delete} after a delete), {deletes} tenants deleted, {first_records} first starts recorded and {later_boots} boots after, {vault_writes} vault writes and {stale_writes} stale, the model and the machine at one on each, and each of {named:?} taken out of the model makes a walk differ"
    );
    ExitCode::SUCCESS
}
