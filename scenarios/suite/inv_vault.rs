//! Each app made has its data key in the cluster's key table on the operator's store, off every node, and that key opens
//! there under the cluster's root key: an observer's reading of S-DOOR-03's "sealed ... under an encryption key from the
//! cluster's key table (S-LOG-04), which a cluster root key from configuration ... wraps, and recoverable with the
//! backup", for the key a made app's values are sealed under. It is what a simulated node's own vault does when a person
//! makes an app: the platform log's move journals the key (`KeyMade`), and the node's shell carries it out on its vault
//! before the move is answered (`temper_api::shell::carried_out`), so a node that keeps no vault, or carries out nothing,
//! leaves a made app with no key, and nothing it would seal opens anywhere.
//!
//! An observer sees two things here: each app the platform's log answered made, as the shell heard that answer (a
//! `CreateApp` that the log `Applied`, read by the kernel's own decoders), and what the store holds, as someone with
//! access to the store reads it, with the cluster's name and root key the operator configured each node with, as a
//! restore of the store reads it. Production's own key table names each key's object and opens it (`KeyTable::object_of`,
//! `KeyTable::open`); nothing here names or opens one itself.
//!
//! It judges only at the run's end, after the quiet phase: a key is the store's once its make has been carried out, and
//! the shell does that before it answers, so while a fault keeps an app's make from its answer the key may be missing,
//! and the install path sends that make again under its key until it goes through. Once every request of the install path
//! has gone through, every app made has had its key carried out. The storm deletes no app, so no key is destroyed; a storm
//! that does will read the log's `KeyDestroyed` here. A vault value's own seal is `values_sealed_at_their_version`'s,
//! below.
//!
//! It names no SPEC promise in `covers` yet: an ID it names counts only on a plant of that ID filed against it, by
//! another hand, that it caught (AGENTS.md, "Suite invariants"), and the four plants under plants/S-DOOR-03 name
//! `values_sealed_at_their_version`, none this. It names S-DOOR-03 again once such a plant is caught by it.
//!
//! What it passes: a key on the store that no node then reads back right, which the keyed outside call judges (S-DOOR-10,
//! outside-authorizer's), and an app's key made under the right name and root but never used to seal anything.
//!
//! It says how many apps made it judged, for the seed's report (`judged`): none on a run that never reaches its end.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use temper_egress::vault::{object_named, opened};
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, What};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::scope::AppId;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::keys::{KeyId, KeyTable, RootKey, VaultKey};
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::OutsideChange;
use temper_kernel::platform::{PlatformAction, PlatformReply, PlatformRequest, app_in, changes_in_commit, field};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::seal::KeyMaterial;

use super::apps::{self, Loaded};
use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

#[derive(Debug, Default)]
pub struct MadeKeysInTheTable {
    /// The apps made whose data key it found on the store and opened, at the run's end.
    judged: Cell<u64>,
}

/// An app the platform's log answered made, as the shell heard it: the log, the position of the commit that made it,
/// the runtime name of the app's control actor, under the scope its answer named, and the app's id, if it named one.
struct Made {
    log: String,
    position: u64,
    control: String,
    app: Option<AppId>,
}

/// Each app the platform's log answered made, in the asks the one client heard end.
fn made(heard: &[Heard]) -> Vec<Made> {
    let mut made = vec![];
    for ask in heard {
        let is_a_make =
            PlatformRequest::from_bytes(&ask.body).is_ok_and(|asked| asked.action == PlatformAction::CreateApp);
        if !is_a_make {
            continue;
        }
        let Some((_, CallEnded::Replied(reply))) = ask.ended.as_ref().and_then(temper_sim::Event::call_ended) else {
            continue;
        };
        let Ok(PlatformReply::Applied {
            position, made: fields, ..
        }) = PlatformReply::from_bytes(reply)
        else {
            continue;
        };
        let actors = fields.iter().find_map(|(name, value)| match value {
            Value::Text(text) if name.as_str() == field::ACTORS => Some(text.as_str().to_owned()),
            _ => None,
        });
        let app = fields
            .iter()
            .find_map(|(name, value)| (name.as_str() == field::APP).then(|| app_in(value)).flatten());
        if let Some(actors) = actors {
            made.push(Made {
                log: ask.actor.clone(),
                position,
                control: format!("{actors}{CONTROL_ACTOR}"),
                app,
            });
        }
    }
    made
}

impl MadeKeysInTheTable {
    fn broken(what: String) -> Broken {
        Broken {
            invariant: "made_keys_in_the_table",
            what,
        }
    }
}

impl Invariant for MadeKeysInTheTable {
    fn name(&self) -> &'static str {
        "made_keys_in_the_table"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    /// Nothing while the run goes on: an app's key is the store's only once its make has been answered.
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        // A run whose nodes were told of no vault keeps no key table.
        let Some((cluster, root)) = seen.vault_configured() else {
            return Ok(());
        };
        let table = KeyTable::new(&cluster, RootKey::from_configuration(KeyMaterial::from_bytes(root)))
            .map_err(|_| Self::broken(format!("the run's cluster name {cluster:?} is no one segment")))?;
        let stored: BTreeMap<String, Vec<u8>> = seen.store_objects();
        for app in made(seen.heard()) {
            let Ok(RunningScope::Actor(control)) = mint_running(&app.control) else {
                return Err(Self::broken(format!(
                    "{} answered an app made at {} whose actors are under no app's scope: {}",
                    app.log, app.position, app.control
                )));
            };
            let key = KeyId::of_app(&control.app());
            let object = format!("/{}", table.object_of(&key));
            let Some((_, bytes)) = stored.iter().find(|(target, _)| target.ends_with(&object)) else {
                return Err(Self::broken(format!(
                    "the app {} made at {} of {} has no data key on the store: nothing holds {object}, so nothing \
                     sealed under it opens anywhere",
                    app.control, app.position, app.log
                )));
            };
            if table.open(&key, bytes).is_err() {
                return Err(Self::broken(format!(
                    "the data key of the app {} made at {} of {} is on the store at {object} but does not open under \
                     the cluster's root key",
                    app.control, app.position, app.log
                )));
            }
            self.judged.set(self.judged.get().saturating_add(1));
        }
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("apps made whose data key it opened on the store", self.judged.get())]
    }
}

// check = "a_storm_holds_every_invariant"
// invariant = "values_sealed_at_their_version"
// covers = ["S-DOOR-03"] owner = "sim-vault"
// route = "dst"

/// Each vault write is decided by the app's policy and sealed at its version, under its own key alone: an observer's
/// reading of S-DOOR-03's "written only by a person the app's policy permits to write that key (S-POLICY-09) ..., the
/// write being decided by a move of the app's control actor and carried to the tenant's platform log by the platform with
/// the position it rests on, or by the operator's control plane acting as the platform principal, ... sealed with tenant,
/// app, scope and name as associated data", of S-POLICY-09's "every change to an app (... its vault keys) is a journaled
/// move that the app's served policy, under the library's built-in statements, permits to its caller at the position
/// the move records", and of finding 183 (a person writing a key the app's policy does not let them write).
///
/// What it holds, by what the one client heard and what the store holds:
/// - (a) After every step: each write of a vault key that an app's control actor answered committed is one its policy
///   permits its caller, so a person's write the policy refuses is caught as its decision is heard, before its answer.
///   The library's built-ins decide where no statement names a vault write (S-POLICY-09): the platform writes any of the
///   app's keys, a person a per-user key whose user is themselves, and no one any other (S-DOOR-03: never an agent, an
///   app or a module). A fixture bundle with a statement that names one has a table here ([`WRITERS`]), read off its text
///   as inv_policy.rs's are, of the kinds of caller that statement lets write any of the app's keys, beside the
///   built-ins: keyed's, whose person writes the app's own key its calls go out with (S-DOOR-10). An app whose bundle has
///   such a statement and no table here breaks this when a write is decided for it. An app that serves no bundle has no
///   policy, so no write is permitted there, the platform's included.
///
/// And at the run's end, after the quiet phase:
/// - (b) Each vault write a tenant's platform log answered applied seals exactly the key it named, the app's, scoped to
///   the user it named or to the app, at the position that answer named: that commit's changes, as the shell read them to
///   carry them out (`changes_in_commit`), seal that key and no other. Each names the position it rests on, a person's
///   and the platform's alike, and rests on a decision for that same user that the same app's control actor answered
///   committed at that position: a write that names none was never decided, and breaks this.
/// - (c) Each value a commit the shell read seals is on the store at its version, opens there under its own key by
///   production's `temper_egress::vault::opened`, the half of `Vault::read` with no I/O, and the same bytes open as no
///   other key of the run: none of any made app's, under any name the run's writes named, scoped to the app or to any
///   user the run named.
/// - (d) The store holds what the commits the shell read put there and nothing else: each object is a key one of them
///   made or a value one of them sealed, as production's namers name them (`KeyTable::object_of`, `object_named`), and
///   each value sealed is of a write the client heard applied, so (b) holds it to its decision. Or it is a file an upload
///   put there before the move that names it (S-READ-08), under an app the run made, holding the bytes the hash its name
///   ends with is of. The storm destroys no key; one that does will read the log's `KeyDestroyed` here.
///
/// So a person's write the policy refuses is refused and seals nothing, since nothing sealed rests on a decision that
/// was not permitted, and one it permits is sealed at its version.
///
/// What it passes:
/// - A refusal of a write the policy permits. The install path sends the write again until it goes through, so a run in
///   which it never does fails the quiet phase.
/// - A value that opens to bytes other than those sent: a `Secret` keeps its bytes from the suite (S-DOOR-09).
/// - A request the authorizer refuses before any log hears it, such as one naming an app of another tenant.
#[derive(Default)]
pub struct ValuesSealedAtTheirVersion {
    /// How many of the client's finished asks (a) has read.
    looked: RefCell<usize>,
    /// Each table of [`WRITERS`], by its place there, with its bundle's app as the storm loads it, once loaded.
    writers: RefCell<Option<Vec<(usize, App)>>>,
    /// For the seed's report (`judged`): the vault writes' decisions (a) held to the policy as the asks finished, and at
    /// the run's end the applied writes (b) held to what their commits sealed and the sealed values (c) found on the
    /// store.
    judged: Cell<(u64, u64, u64)>,
}

/// A fixture bundle with a statement that names a vault write, and whom that statement lets write the app's keys: data
/// its author read off the bundle's text, as inv_policy.rs's tables are. No statement is evaluated here.
struct Writers {
    name: &'static str,
    /// How the storm loads it.
    loaded: fn() -> Result<Loaded, String>,
    /// The kinds of caller its statement lets write any of the app's keys, the app's own or any user's, whatever their
    /// roles, beside what the built-ins let.
    permits: &'static [CallerKind],
    /// The statement it is read off.
    because: &'static str,
}

/// The keyed app (`scenarios/suite/apps/keyed.qnt`), whose third statement names a vault write.
const KEYED_WRITERS: Writers = Writers {
    name: "keyed",
    loaded: apps::keyed,
    permits: &[CallerKind::Person],
    because: "keyed.qnt's third statement: { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppWriteVaultKey), when: Always }",
};

/// Every fixture bundle whose statements name a vault write, each with its table.
const WRITERS: [&Writers; 1] = [&KEYED_WRITERS];

/// A decision on a vault write an app's control actor answered committed: of which actor, at what position, for whom
/// and for which user's key, if one.
struct Decided {
    control: String,
    position: u64,
    principal: Principal,
    user: Option<OpaqueId>,
}

/// A vault write a tenant's platform log answered applied, as the shell asked it: the log, the version it was sealed at,
/// the app, the user and the handle it named, and the position of the decision it rests on, if it names one.
struct Written {
    log: String,
    version: u64,
    app: Option<AppId>,
    user: Option<OpaqueId>,
    handle: Option<Name>,
    decided_at: Option<u64>,
}

/// The reply an ask heard, if one came.
fn reply_of(ask: &Heard) -> Option<&[u8]> {
    match ask.ended.as_ref().and_then(temper_sim::Event::call_ended)? {
        (_, CallEnded::Replied(reply)) => Some(reply),
        _ => None,
    }
}

/// Each vault write's decision an app's control actor answered committed, among these asks.
fn decisions(heard: &[Heard]) -> Vec<Decided> {
    let mut decided = vec![];
    for ask in heard {
        let Ok(ControlRequest::Change {
            change: AppChange::WriteVaultKey,
            principal,
            user,
            ..
        }) = ControlRequest::from_bytes(&ask.body)
        else {
            continue;
        };
        let Some(Ok(ControlReply::Committed { position })) = reply_of(ask).map(ControlReply::from_bytes) else {
            continue;
        };
        decided.push(Decided {
            control: ask.actor.clone(),
            position,
            principal,
            user,
        });
    }
    decided
}

/// A position a request's input holds.
fn position_in(value: &Value) -> Option<u64> {
    match value {
        Value::Int(int) => int.to_decimal().parse().ok(),
        _ => None,
    }
}

/// Each vault write a tenant's platform log answered applied.
fn writes(heard: &[Heard]) -> Vec<Written> {
    let mut written = vec![];
    for ask in heard {
        let Ok(asked) = PlatformRequest::from_bytes(&ask.body) else {
            continue;
        };
        if asked.action != PlatformAction::WriteVaultKey {
            continue;
        }
        let Some(Ok(PlatformReply::Applied { position, .. })) = reply_of(ask).map(PlatformReply::from_bytes) else {
            continue;
        };
        let input = |named: &str| {
            asked
                .input
                .iter()
                .find(|(name, _)| name == named)
                .map(|(_, value)| value)
        };
        written.push(Written {
            log: ask.actor.clone(),
            version: position,
            app: input(field::APP).and_then(app_in),
            user: match input(field::USER) {
                Some(Value::User(user)) => Some(user.clone()),
                _ => None,
            },
            handle: match input(field::HANDLE) {
                Some(Value::Text(text)) => Name::parse(text.as_str()).ok(),
                _ => None,
            },
            decided_at: input(field::DECIDED_AT).and_then(position_in),
        });
    }
    written
}

/// Each change a commit made outside every actor, as the shell read it to carry it out: by the log it read and the
/// commit's position, once each.
fn changes(heard: &[Heard]) -> BTreeMap<(String, u64), Vec<OutsideChange>> {
    let mut changed = BTreeMap::new();
    for ask in heard {
        let is_a_commit_read =
            PlatformRequest::from_bytes(&ask.body).is_ok_and(|asked| asked.action == PlatformAction::ReadCommit);
        if !is_a_commit_read {
            continue;
        }
        for journaled in reply_of(ask).and_then(changes_in_commit).unwrap_or_default() {
            let at = (ask.actor.clone(), journaled.position());
            let read: &mut Vec<OutsideChange> = changed.entry(at).or_default();
            if !read.contains(journaled.change()) {
                read.push(journaled.change().clone());
            }
        }
    }
    changed
}

/// What the store holds under this object's name, as someone with access to the store reads it.
fn on_the_store<'a>(stored: &'a BTreeMap<String, Vec<u8>>, object: &str) -> Option<&'a [u8]> {
    let object = format!("/{object}");
    stored
        .iter()
        .find(|(target, _)| target.ends_with(&object))
        .map(|(_, bytes)| bytes.as_slice())
}

/// Each table of [`WRITERS`], by its place there, with its bundle's app as the storm loads it.
fn loaded_writers() -> Result<Vec<(usize, App)>, String> {
    let mut loaded = vec![];
    for (at, table) in WRITERS.iter().enumerate() {
        let app = (table.loaded)().map_err(|why| format!("the {} fixture did not load: {why}", table.name))?;
        loaded.push((at, app.app));
    }
    Ok(loaded)
}

/// Whether the library's built-ins let this caller write a key scoped to this user, or to the app with none
/// (S-POLICY-09, S-DOOR-03).
fn built_ins_permit(principal: &Principal, user: Option<&OpaqueId>) -> bool {
    match principal.kind() {
        CallerKind::Platform => true,
        CallerKind::Person => user == Some(principal.id()),
        CallerKind::AgentForPerson | CallerKind::App | CallerKind::Anonymous | CallerKind::Hook => false,
    }
}

/// How many, as the report counts.
fn len_of(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

impl ValuesSealedAtTheirVersion {
    fn broken(what: String) -> Broken {
        Broken {
            invariant: "values_sealed_at_their_version",
            what,
        }
    }

    /// (a): each committed decision is the built-ins', or, on an app whose bundle has a statement that names a vault
    /// write, its table's or the built-ins'.
    fn decided_as_permitted(&self, seen: &impl Sees, decided: &[Decided]) -> Result<(), Broken> {
        for decision in decided {
            let served = seen.app_served(&decision.control);
            let Some(app) = served else {
                return Err(Self::broken(format!(
                    "{} committed at {} a write of a vault key for {:?} while its app serves no bundle, so no policy \
                     permits it",
                    decision.control, decision.position, decision.principal
                )));
            };
            let names_a_vault_write = app
                .policy
                .statements
                .iter()
                .any(|statement| statement.what == What::ChangesOfApp(AppChange::WriteVaultKey));
            if names_a_vault_write {
                let mut writers = self
                    .writers
                    .try_borrow_mut()
                    .map_err(|_| Self::broken("this check's state is already in use by another look".to_owned()))?;
                if writers.is_none() {
                    *writers = Some(loaded_writers().map_err(Self::broken)?);
                }
                let table = served
                    .and_then(|app| writers.iter().flatten().find(|(_, loaded)| loaded == app))
                    .and_then(|(at, _)| WRITERS.get(*at));
                let Some(table) = table else {
                    return Err(Self::broken(format!(
                        "{} decided a vault write at {}, and its app's bundle has a statement that names a vault \
                         write, which no table here holds",
                        decision.control, decision.position
                    )));
                };
                let kind = decision.principal.kind();
                if !table.permits.contains(&kind) && !built_ins_permit(&decision.principal, decision.user.as_ref()) {
                    return Err(Self::broken(format!(
                        "{} committed at {} a write of a vault key scoped to {:?} for {:?}, which the {} table does \
                         not permit ({}), and nor do the built-ins",
                        decision.control,
                        decision.position,
                        decision.user,
                        decision.principal,
                        table.name,
                        table.because
                    )));
                }
                continue;
            }
            if !built_ins_permit(&decision.principal, decision.user.as_ref()) {
                return Err(Self::broken(format!(
                    "{} committed at {} a write of a vault key scoped to {:?} for {:?}, which its app's policy does not \
                     permit: no statement of it names a vault write, and the built-ins let a person write only a \
                     per-user key whose user is themselves",
                    decision.control, decision.position, decision.user, decision.principal
                )));
            }
        }
        Ok(())
    }
}

impl Invariant for ValuesSealedAtTheirVersion {
    fn name(&self) -> &'static str {
        "values_sealed_at_their_version"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-DOOR-03"]
    }
    /// (a), on the asks finished since the last look: a value is the store's only once its write has been answered.
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let mut looked = self
            .looked
            .try_borrow_mut()
            .map_err(|_| Self::broken("this check's state is already in use by another look".to_owned()))?;
        let heard = seen.heard();
        let decided = decisions(heard.get(*looked..).unwrap_or_default());
        self.decided_as_permitted(seen, &decided)?;
        let (a, b, c) = self.judged.get();
        self.judged.set((a.saturating_add(len_of(decided.len())), b, c));
        *looked = heard.len();
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let (decisions, writes, values) = self.judged.get();
        vec![
            ("vault writes' decisions held to the policy", decisions),
            ("applied writes held to what they sealed", writes),
            ("sealed values found on the store", values),
        ]
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        let Some((cluster, root)) = seen.vault_configured() else {
            return Ok(());
        };
        let table = KeyTable::new(&cluster, RootKey::from_configuration(KeyMaterial::from_bytes(root)))
            .map_err(|_| Self::broken(format!("the run's cluster name {cluster:?} is no one segment")))?;
        let heard = seen.heard();
        let decided = decisions(heard);
        self.decided_as_permitted(seen, &decided)?;
        let mut apps: BTreeMap<AppId, (String, KeyId)> = BTreeMap::new();
        for app in made(heard) {
            let (Some(id), Ok(RunningScope::Actor(control))) = (app.app, mint_running(&app.control)) else {
                continue;
            };
            apps.insert(id, (app.control.clone(), KeyId::of_app(&control.app())));
        }
        let written = writes(heard);
        let changed = changes(heard);
        // (b): each applied write seals the key it named, at its version, on the decision it rests on.
        for write in &written {
            let (Some(app), Some(handle)) = (write.app, write.handle.as_ref()) else {
                return Err(Self::broken(format!(
                    "{} applied at {} a vault write that names no app or no handle",
                    write.log, write.version
                )));
            };
            let Some((control, app_key)) = apps.get(&app) else {
                return Err(Self::broken(format!(
                    "{} applied at {} a vault write in an app no make the client heard named",
                    write.log, write.version
                )));
            };
            let named = match &write.user {
                Some(user) => VaultKey::of_user(app_key, user.clone(), handle.clone()),
                None => VaultKey::of_app(app_key, handle.clone()),
            };
            let Some(named) = named else {
                return Err(Self::broken(format!(
                    "{control}'s app has a data key no vault key can be in"
                )));
            };
            let sealed = changed.get(&(write.log.clone(), write.version));
            let only_it = sealed.is_some_and(|sealed| {
                sealed
                    .iter()
                    .all(|change| matches!(change, OutsideChange::VaultSealed { key } if *key == named))
                    && !sealed.is_empty()
            });
            if !only_it {
                return Err(Self::broken(format!(
                    "{} applied at {} a write of {}, and the shell read that commit as sealing {sealed:?}",
                    write.log,
                    write.version,
                    named.text()
                )));
            }
            let Some(at) = write.decided_at else {
                return Err(Self::broken(format!(
                    "{} applied at {} a write of {} that names no decision of {control}'s it rests on",
                    write.log,
                    write.version,
                    named.text()
                )));
            };
            let rests_on = decided
                .iter()
                .any(|decision| decision.control == *control && decision.position == at && decision.user == write.user);
            if !rests_on {
                return Err(Self::broken(format!(
                    "{} applied at {} a write of {} that rests on {control}'s decision at {at}, which committed no \
                     write of that key's user",
                    write.log,
                    write.version,
                    named.text()
                )));
            }
        }
        let (a, _, c) = self.judged.get();
        self.judged.set((a, len_of(written.len()), c));
        // (c): each value sealed is on the store at its version and opens there as its own key and as no other.
        let names: BTreeSet<Name> = written.iter().filter_map(|write| write.handle.clone()).collect();
        let mut users: BTreeSet<Option<OpaqueId>> = BTreeSet::from([None]);
        users.extend(written.iter().map(|write| write.user.clone()));
        users.extend(decided.iter().map(|decision| decision.user.clone()));
        users.extend(decided.iter().map(|decision| Some(decision.principal.id().clone())));
        let mut keys = vec![];
        for (_, app_key) in apps.values() {
            for name in &names {
                for user in &users {
                    let key = match user {
                        Some(user) => VaultKey::of_user(app_key, user.clone(), name.clone()),
                        None => VaultKey::of_app(app_key, name.clone()),
                    };
                    keys.extend(key);
                }
            }
        }
        let stored = seen.store_objects();
        let mut judged = BTreeSet::new();
        for ((log, version), sealed) in &changed {
            for change in sealed {
                let OutsideChange::VaultSealed { key } = change else {
                    continue;
                };
                if !judged.insert((key.text(), *version)) {
                    continue;
                }
                let Some(value) = on_the_store(&stored, &object_named(key, *version)) else {
                    return Err(Self::broken(format!(
                        "{log}'s commit at {version} sealed {}, and the store holds no value of it at that version",
                        key.text()
                    )));
                };
                let opens_as = |other: &VaultKey| {
                    on_the_store(&stored, &table.object_of_sealing(other))
                        .is_some_and(|key_object| opened(&table, other, *version, key_object, value).is_ok())
                };
                if !opens_as(key) {
                    return Err(Self::broken(format!(
                        "{log}'s commit at {version} sealed {}, and what the store holds of it there does not open \
                         under that key",
                        key.text()
                    )));
                }
                if let Some(other) = keys.iter().find(|other| *other != key && opens_as(other)) {
                    return Err(Self::broken(format!(
                        "{log}'s commit at {version} sealed {}, and what the store holds of it there opens as {} too",
                        key.text(),
                        other.text()
                    )));
                }
            }
        }
        let (a, b, _) = self.judged.get();
        self.judged.set((a, b, len_of(judged.len())));
        // (d): the store holds only what the commits the shell read made or sealed, each value of a write heard applied.
        let applied: BTreeSet<(&str, u64)> = written
            .iter()
            .map(|write| (write.log.as_str(), write.version))
            .collect();
        let mut accounted = vec![];
        for ((log, version), sealed) in &changed {
            for change in sealed {
                match change {
                    OutsideChange::KeyMade { key } => accounted.push(format!("/{}", table.object_of(key))),
                    OutsideChange::VaultSealed { key } => {
                        if !applied.contains(&(log.as_str(), *version)) {
                            return Err(Self::broken(format!(
                                "{log}'s commit at {version} sealed {}, and no write the client heard applied is at \
                                 that position, so no decision it rests on was held to it",
                                key.text()
                            )));
                        }
                        accounted.push(format!("/{}", object_named(key, *version)));
                    }
                    OutsideChange::KeyDestroyed { .. }
                    | OutsideChange::VaultRemoved { .. }
                    | OutsideChange::BlobStored { .. }
                    | OutsideChange::BlobRemoved { .. } => {}
                }
            }
        }
        // (d), for files: an upload puts a file's bytes on the store before the move that names them, under a name that
        // ends with their hash (S-READ-08), so no commit names them. Each is under an app this run made and holds the
        // bytes its name's hash is of.
        let prefixes: Vec<&str> = apps
            .values()
            .filter_map(|(control, _)| control.strip_suffix(CONTROL_ACTOR))
            .collect();
        for (target, bytes) in &stored {
            let Some((_, file)) = target.split_once("/files/") else {
                continue;
            };
            let mut parts = file.split('/');
            let named = (parts.next(), parts.next(), parts.next(), parts.next(), parts.next());
            let (Some(prefix), Some("up" | "named"), Some(_), Some(hash), None) = named else {
                return Err(Self::broken(format!(
                    "the store holds {target}, under no name an upload gives a file"
                )));
            };
            if !prefixes.contains(&prefix) {
                return Err(Self::broken(format!(
                    "the store holds the file {target}, under the prefix of no app this run made"
                )));
            }
            if sha256(bytes).hex() != hash {
                return Err(Self::broken(format!(
                    "the store holds the file {target}, whose bytes are not the ones its name's hash is of"
                )));
            }
            accounted.push(format!("/files/{file}"));
        }
        if let Some(target) = stored
            .keys()
            .find(|target| !accounted.iter().any(|object| target.ends_with(object.as_str())))
        {
            return Err(Self::broken(format!(
                "the store holds {target}, which no commit the shell read made or sealed"
            )));
        }
        Ok(())
    }
}
