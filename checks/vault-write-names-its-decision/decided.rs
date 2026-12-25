//! `checks/49-vault-write-names-its-decision` (S-DOOR-03, S-LOG-11): a tenant's platform log refuses the platform's two
//! asks that would put a vault key's version in it naming no position of the app's control actor's log (`decided_at`).
//!
//! - On v2's platform machine, the cluster's log makes a tenant and claims a pair for it, the tenant's log binds that
//!   pair to sign people in, and a person signed in under it makes an app. Each is a move its log commits.
//! - The platform then asks the tenant's log, once for a key of the app and once for a key of one user of it, each ask on
//!   the log as that setup left it:
//!   - WriteVaultKey with the app, the handle and the version it expects, and no `decided_at`;
//!   - RecordVaultEntry with the app and the handle, which takes no `decided_at` at all.
//!
//!   Each must be refused, and the log's rows must be as they were, byte for byte, with nothing put or deleted.
//! - WriteVaultKey with a `decided_at`, on the same log, must commit one row, so the app, handle and user the asks name
//!   are ones the log takes a write of, and what refused the WriteVaultKey with none is the missing position.
//!
//! It holds that a position is named, not that the control actor's log holds a decision there: a tenant's log reads only
//! its own actor (S-LOG-01), and `DECIDED_AT` here is a position the platform says it carries.
//!
//! The script builds this file as a program. Exit 1 is a broken promise, and exit 2 a check that could not run.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{
    CLUSTER_LOG, CallerKind, Int, IssuerAudience, Name, OpaqueId, PlatformAction, PlatformMachine, PlatformReply,
    PlatformRequest, Principal, Value, app_in, app_value, field, tenant_in, tenant_value,
};
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};

const CHECK: &str = "vault-write-names-its-decision";
const NOW: u64 = 1_800_000_000_000;
/// The vault key's handle, a declared name.
const HANDLE: &str = "api_token";
/// The user of the app whose own key the second write names.
const USER: &str = "ann";
/// A position of the app's control actor's log, which the platform carries as the one that decided the write.
const DECIDED_AT: u64 = 3;

// ---- what a shell does ----

/// One actor's rows behind the transaction, and how many times a move put or deleted one.
#[derive(Clone, Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    writes: u64,
}

impl Rows {
    fn commits(&self) -> usize {
        self.rows.keys().filter(|key| key.starts_with(LOG_PREFIX)).count()
    }
}

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        NOW
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.writes += 1;
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.writes += 1;
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let from = if start > prefix { start } else { prefix };
        let under = self.rows.range(from.to_vec()..).take_while(|(key, _)| key.starts_with(prefix));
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

// ---- asking ----

fn text(said: &str) -> Value {
    Value::Text(said.into())
}

fn number(position: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(position)))
}

fn input<const N: usize>(fields: [(&str, Value); N]) -> Vec<(String, Value)> {
    fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}

/// Who asks, as the authorizer verified it.
struct Caller {
    principal: Principal,
    under: Option<IssuerAudience>,
}

fn the_platform() -> Caller {
    Caller {
        principal: Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None),
        under: None,
    }
}

fn person(id: &str, under: &IssuerAudience) -> Caller {
    Caller {
        principal: Principal::verified(CallerKind::Person, OpaqueId::new(id.to_owned()), None),
        under: Some(under.clone()),
    }
}

/// One delivery of one ask to the kernel machine of the log it names, on that log's rows.
fn ask(
    rows: &mut Rows,
    log: &str,
    key: u64,
    action: PlatformAction,
    input: Vec<(String, Value)>,
    who: &Caller,
) -> Result<PlatformReply, String> {
    let mut machine = PlatformMachine::default();
    machine.runs_in(mint_running(log)).map_err(|why| why.0)?;
    let request = PlatformRequest {
        key,
        action,
        input,
        principal: who.principal.clone(),
        verified_under: who.under.clone(),
    };
    let reply = machine
        .handle(&request.to_bytes().map_err(|why| why.0)?, rows)
        .map_err(|why| why.0)?;
    PlatformReply::from_bytes(&reply).map_err(|why| why.0)
}

/// An ask that must commit, with where and what it made.
fn applied(
    rows: &mut Rows,
    log: &str,
    key: u64,
    action: PlatformAction,
    input: Vec<(String, Value)>,
    who: &Caller,
) -> Result<(u64, BTreeMap<Name, Value>), String> {
    match ask(rows, log, key, action, input, who)? {
        PlatformReply::Applied { position, made, .. } => Ok((position, made)),
        other => Err(format!("{} on {log} did not commit: {other:?}", action.word())),
    }
}

fn made_field<'a>(made: &'a BTreeMap<Name, Value>, wanted: &str) -> Result<&'a Value, String> {
    let name = Name::parse(wanted).map_err(|why| format!("{wanted} is no name: {why:?}"))?;
    made.get(&name).ok_or_else(|| format!("no {wanted} in {made:?}"))
}

/// A key set of one key on P-256.
fn keys() -> Result<Value, String> {
    let name = |word: &str| Name::parse(word).map_err(|why| format!("{word} is no name: {why:?}"));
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

/// A tenant's log with one live app in it, made by the logs' own moves: the tenant's log's name, its rows, and the
/// app's id as an input names it.
fn a_tenant_with_an_app() -> Result<(String, Rows, Value), String> {
    let platform = the_platform();
    let mut cluster = Rows::default();
    let (_, made) = applied(&mut cluster, CLUSTER_LOG, 1, PlatformAction::CreateTenant, Vec::new(), &platform)?;
    let tenant = tenant_in(made_field(&made, field::TENANT)?).ok_or("a new tenant's reply names no tenant id")?;
    let Value::Text(log) = made_field(&made, field::LOG)? else {
        return Err("a new tenant's reply names no log".to_owned());
    };
    let log = log.to_string();
    let pair = IssuerAudience {
        issuer: "https://tenant.example/people".to_owned(),
        audience: "records".to_owned(),
    };
    let claim = input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::TENANT, tenant_value(tenant)),
    ]);
    let (claimed, _) = applied(&mut cluster, CLUSTER_LOG, 2, PlatformAction::ClaimPair, claim, &platform)?;
    let mut rows = Rows::default();
    let bind = input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::KEYS, keys()?),
        (field::SIGNS_PEOPLE_IN, Value::Bool(true)),
        (field::CLAIM_POSITION, number(claimed)),
    ]);
    applied(&mut rows, &log, 1, PlatformAction::BindIssuer, bind, &platform)?;
    let create = input([(field::READABLE_NAME, text("tracker"))]);
    let (_, made) = applied(&mut rows, &log, 2, PlatformAction::CreateApp, create, &person(USER, &pair))?;
    let app = app_in(made_field(&made, field::APP)?).ok_or("a new app's reply names no app id")?;
    Ok((log, rows, app_value(app)))
}

/// A write of the handle's key, of the app or of one user of it, as the first write of it, naming the control actor's
/// position that decided it or not.
fn the_write(app: &Value, user: Option<&str>, decided_at: Option<u64>) -> Vec<(String, Value)> {
    let mut asked = input([
        (field::APP, app.clone()),
        (field::HANDLE, text(HANDLE)),
        (field::EXPECTED, number(0)),
    ]);
    if let Some(user) = user {
        asked.push((field::USER.to_owned(), Value::User(OpaqueId::new(user.to_owned()))));
    }
    if let Some(at) = decided_at {
        asked.push((field::DECIDED_AT.to_owned(), number(at)));
    }
    asked
}

/// A record of the handle's key, of the app or of one user of it, as RecordVaultEntry takes it: no version it expects and
/// no position that decided it.
fn the_record(app: &Value, user: Option<&str>) -> Vec<(String, Value)> {
    let mut asked = input([(field::APP, app.clone()), (field::HANDLE, text(HANDLE))]);
    if let Some(user) = user {
        asked.push((field::USER.to_owned(), Value::User(OpaqueId::new(user.to_owned()))));
    }
    asked
}

/// The platform's ask, on the log as it was, is refused and puts or deletes nothing.
fn refused_writing_nothing(
    log: &str,
    before: &Rows,
    key: u64,
    action: PlatformAction,
    input: Vec<(String, Value)>,
    what: &str,
    broken: &mut Vec<String>,
) -> Result<(), String> {
    let mut asked = Rows {
        writes: 0,
        ..before.clone()
    };
    match ask(&mut asked, log, key, action, input, &the_platform())? {
        PlatformReply::Refused { reason, .. } => {
            if asked.rows != before.rows || asked.writes != 0 {
                broken.push(format!(
                    "the tenant's log refused the platform's {what} ({reason:?}), and still wrote: {} puts or deletes, {} \
                     commit rows where there were {}",
                    asked.writes,
                    asked.commits(),
                    before.commits()
                ));
            }
        }
        PlatformReply::Applied { position, .. } => broken.push(format!(
            "the tenant's log took the platform's {what} and committed it at position {position}: a vault key's version \
             no control actor's move is named as deciding went in (S-DOOR-03, S-LOG-11)"
        )),
        PlatformReply::Found { .. } => broken.push(format!(
            "the tenant's log answered the platform's {what} as a read, and refused nothing"
        )),
    }
    Ok(())
}

/// The platform's WriteVaultKey of one key with no decided_at and its RecordVaultEntry of it are each refused and write
/// nothing, and the WriteVaultKey with a decided_at, on the log as it was, commits one row.
fn a_version_names_its_decision(
    log: &str,
    before: &Rows,
    app: &Value,
    user: Option<&str>,
    key: u64,
    broken: &mut Vec<String>,
) -> Result<(), String> {
    let which = match user {
        Some(user) => format!("{user}'s key {HANDLE} of the app"),
        None => format!("the app's key {HANDLE}"),
    };
    let unnamed = the_write(app, user, None);
    let what = format!("write of {which} with no decided_at");
    refused_writing_nothing(log, before, key, PlatformAction::WriteVaultKey, unnamed, &what, broken)?;
    let recorded = the_record(app, user);
    let what = format!("RecordVaultEntry of {which}, which names no decided_at");
    refused_writing_nothing(log, before, key + 2, PlatformAction::RecordVaultEntry, recorded, &what, broken)?;
    let mut control = Rows {
        writes: 0,
        ..before.clone()
    };
    let decided = the_write(app, user, Some(DECIDED_AT));
    let reply = ask(&mut control, log, key + 1, PlatformAction::WriteVaultKey, decided, &the_platform())?;
    match reply {
        PlatformReply::Applied { .. } if control.commits() == before.commits() + 1 => {}
        other => broken.push(format!(
            "the tenant's log did not take the platform's write of {which} naming decided_at {DECIDED_AT}, on the same \
             log, as one commit: {other:?}, {} commit rows where there were {}",
            control.commits(),
            before.commits()
        )),
    }
    Ok(())
}

fn main() -> ExitCode {
    let could_not = |why: String| {
        println!("{CHECK}: could not run: {why}");
        ExitCode::from(2)
    };
    let (log, rows, app) = match a_tenant_with_an_app() {
        Ok(made) => made,
        Err(why) => return could_not(format!("the production logs could not make a tenant with an app: {why}")),
    };
    let mut broken = Vec::new();
    for (user, key) in [(None, 10), (Some(USER), 20)] {
        if let Err(why) = a_version_names_its_decision(&log, &rows, &app, user, key, &mut broken) {
            return could_not(format!("the tenant's log's machine failed on a vault write: {why}"));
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
