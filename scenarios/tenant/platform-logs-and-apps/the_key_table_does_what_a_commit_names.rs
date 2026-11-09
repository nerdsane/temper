//! covers = ["S-LOG-04"]
//! route = "dst"
//!
//! The key table moves by what real platform commits journal, and by nothing else. Each key a real create names gets
//! one object, under the cluster's prefix, which opens only for that key, and a commit that names one change gets no
//! other: a make takes no destroy, and a destroy no make. Destroying a key lists its id and then deletes its object,
//! so a crash between the two is finished from the list, and the other order could leave a key gone from here and on
//! no list, which a restore would bring back. What a change's row holds has one form: a key's text that says more than
//! its id, a scope no handle wrote, a field beside what it names or a hash that is not its blob's is no change at all.
//! A scope's name has one form too.
use super::load::{LOOK_STEPS, Shown};
use super::script::{Script, Stop, input, person, scripted_then_under_faults, text, the_platform, user};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::record::{OUTSIDE_BLOB_FIELD, OUTSIDE_CHANGE_FIELD, OUTSIDE_CHANGE_RECORD};
use temper_ir::limits::Bytes;
use temper_ir::values::Blob;
use temper_kernel::commit::{CommitRecord, WrittenRecord};
use temper_kernel::keys::{KeyId, KeyTable, KeyTableError, ObjectStep, RootKey};
use temper_kernel::outside::{Journaled, OutsideChange};
use temper_kernel::platform::{CLUSTER_LOG, Name, OpaqueId, PlatformAction, Value, app_value, field};
use temper_kernel::scope::mint_running;
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_sim::Options;

const ROOT: [u8; 32] = [0x11; 32];
const PLAIN: [u8; 32] = [0x5a; 32];
const NONCE: Nonce = Nonce([0x07; 12]);
const CLUSTER: &str = "cluster-one";

fn table() -> Result<KeyTable<RootKey>, Stop> {
    KeyTable::new(CLUSTER, RootKey::from_configuration(KeyMaterial::from_bytes(ROOT)))
        .map_err(|why| Stop::Said(format!("a cluster's name is one segment: {why:?}")))
}

fn word_of(name: &str) -> Name {
    super::script::name(name)
}

/// A commit like this one, holding this one written record of a change's type.
fn holding(commit: &CommitRecord, id: &str, fields: BTreeMap<Name, Value>) -> CommitRecord {
    let mut forged = commit.clone();
    forged.written = vec![WrittenRecord {
        record: word_of(OUTSIDE_CHANGE_RECORD),
        id: OpaqueId::new(id.to_owned()),
        fields,
    }];
    forged
}

fn named(word: &str) -> BTreeMap<Name, Value> {
    BTreeMap::from([(word_of(OUTSIDE_CHANGE_FIELD), text(word))])
}

/// What a store does with each step, as a shell would.
#[derive(Debug, Default)]
struct Store(BTreeMap<String, Vec<u8>>);
impl Store {
    fn run(&mut self, step: &ObjectStep) {
        match step {
            ObjectStep::Write { object, bytes } => {
                self.0.insert(object.clone(), bytes.clone());
            }
            ObjectStep::Delete { object } => {
                self.0.remove(object);
            }
        }
    }
}

fn holds(holds: bool, said: impl FnOnce() -> String) -> Result<(), Stop> {
    if holds { Ok(()) } else { Err(Stop::Said(said())) }
}

/// A real make: one object for its key, which opens as what was put in, only for that key, and takes no destroy.
fn made(table: &KeyTable<RootKey>, store: &mut Store, journaled: &Journaled, others: &[KeyId]) -> Result<(), Stop> {
    let OutsideChange::KeyMade { key } = journaled.change() else {
        return Ok(());
    };
    let plain = KeyMaterial::from_bytes(PLAIN);
    let step = table
        .make(journaled, &plain, &NONCE)
        .map_err(|why| Stop::Said(format!("a make that a commit names was refused: {why:?}")))?;
    let ObjectStep::Write { object, bytes } = &step else {
        return Err(Stop::Said(format!("a make took {step:?}")));
    };
    holds(*object == table.object_of(key), || {
        format!("a key's object is {object}")
    })?;
    holds(object.starts_with(&format!("{CLUSTER}/")), || {
        format!("a key's object is outside its cluster: {object}")
    })?;
    holds(!bytes.windows(PLAIN.len()).any(|run| run == PLAIN), || {
        "a key's object holds the key in the clear".to_owned()
    })?;
    let opened = table
        .open(key, bytes)
        .map_err(|why| Stop::Said(format!("a key's object does not open for it: {why:?}")))?;
    holds(table.make(journaled, &opened, &NONCE).as_ref() == Ok(&step), || {
        "a key's object opens as something other than what went in".to_owned()
    })?;
    for other in others.iter().filter(|other| *other != key) {
        holds(
            table.open(other, bytes).err() == Some(KeyTableError::DoesNotOpen),
            || format!("the object of {} opens as {}", key.text(), other.text()),
        )?;
    }
    holds(
        table.destroy(journaled).err() == Some(KeyTableError::NotWhatWasJournaled),
        || "a commit that makes a key destroyed one".to_owned(),
    )?;
    store.run(&step);
    Ok(())
}

/// A real destroy: its id on the list, and then its object gone, with a crash between them finished from the list.
fn destroyed(table: &KeyTable<RootKey>, store: &mut Store, journaled: &Journaled) -> Result<(), Stop> {
    let OutsideChange::KeyDestroyed { key } = journaled.change() else {
        return Ok(());
    };
    holds(
        table.make(journaled, &KeyMaterial::from_bytes(PLAIN), &NONCE).err()
            == Some(KeyTableError::NotWhatWasJournaled),
        || "a commit that destroys a key made one".to_owned(),
    )?;
    let steps = table
        .destroy(journaled)
        .map_err(|why| Stop::Said(format!("a destroy that a commit names was refused: {why:?}")))?;
    let [
        ObjectStep::Write { object: entry, bytes },
        ObjectStep::Delete { object },
    ] = steps.as_slice()
    else {
        return Err(Stop::Said(format!("destroying {} takes {steps:?}", key.text())));
    };
    holds(entry.starts_with(&table.destroyed_prefix()) && bytes.is_empty(), || {
        format!("destroying {} first writes {entry}", key.text())
    })?;
    holds(*object == table.object_of(key), || {
        format!("destroying {} deletes {object}", key.text())
    })?;
    // The crash: the list has it, the object is still there. A restore finishes it from the list alone.
    store.run(&steps[0]);
    let listed = table
        .destroy_listed(entry)
        .map_err(|why| Stop::Said(format!("{entry} on the list does not read: {why:?}")))?;
    holds(listed == steps[1], || {
        format!("{entry} on the list destroys {listed:?}")
    })?;
    store.run(&listed);
    holds(!store.0.contains_key(object), || format!("{object} is still there"))
}

/// What a change's row may not hold, on a real commit's frame.
fn no_other_form(commit: &CommitRecord, key: &KeyId) -> Result<(), Stop> {
    let as_written = key.text();
    let (scope, tail) = as_written.split_once('/').unwrap_or((&as_written, ""));
    let more_fields = {
        let mut fields = named("key_made");
        fields.insert(word_of("smuggled"), text("a value"));
        fields
    };
    let wrong_blob = BTreeMap::from([
        (word_of(OUTSIDE_CHANGE_FIELD), text("blob_stored")),
        (
            word_of(OUTSIDE_BLOB_FIELD),
            Value::Blob(Blob {
                hash: vec![1; 32],
                size: Bytes(1),
            }),
        ),
    ]);
    let forged: [(&str, CommitRecord); 5] = [
        (
            "more than its id says",
            holding(commit, &format!("{as_written}/more"), named("key_made")),
        ),
        (
            "a scope no handle wrote",
            holding(commit, &format!("not-a-scope/{tail}"), named("key_made")),
        ),
        (
            "a scope in another case",
            holding(commit, &format!("{}/{tail}", scope.to_uppercase()), named("key_made")),
        ),
        (
            "a field beside what it names",
            holding(commit, &as_written, more_fields),
        ),
        (
            "a hash that is not its blob's",
            holding(commit, &"ab".repeat(32), wrong_blob),
        ),
    ];
    for (said, commit) in &forged {
        holds(commit.outside_changes().is_err(), || {
            format!("a change's row holding {said} read as a change")
        })?;
    }
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let table = table()?;
    let tenant = script.tenant("acme")?;
    let log = tenant.log.clone();
    let bob = person("bob", &tenant.people);
    let (app, _) = script.app(&tenant, &bob, "theirs")?;
    script.applied(
        &log,
        &the_platform(),
        PlatformAction::RecordIdentity,
        input([(field::USER, user("ann")), (field::ISSUER, text(&tenant.people.issuer))]),
    )?;
    script.applied(
        &log,
        &the_platform(),
        PlatformAction::EraseUser,
        input([(field::USER, user("ann"))]),
    )?;
    script.applied(
        &log,
        &bob,
        PlatformAction::DeleteApp,
        input([(field::APP, app_value(app))]),
    )?;
    script.applied(&log, &the_platform(), PlatformAction::DeleteTenant, vec![])?;

    let mut journaled = vec![];
    let mut frames = vec![];
    for log in [CLUSTER_LOG, log.as_str()] {
        for commit in script.commits(log)? {
            let changes = commit.outside_changes()?;
            if !changes.is_empty() {
                frames.push(commit);
            }
            journaled.extend(changes);
        }
    }
    let keys: Vec<KeyId> = journaled
        .iter()
        .filter_map(|one| match one.change() {
            OutsideChange::KeyMade { key } | OutsideChange::KeyDestroyed { key } => Some(key.clone()),
            _ => None,
        })
        .collect();
    let mut store = Store::default();
    for one in &journaled {
        made(&table, &mut store, one, &keys)?;
    }
    let makes = journaled
        .iter()
        .filter(|one| matches!(one.change(), OutsideChange::KeyMade { .. }))
        .count();
    let destroys = journaled
        .iter()
        .filter(|one| matches!(one.change(), OutsideChange::KeyDestroyed { .. }))
        .count();
    holds(makes >= 3 && destroys >= 3, || {
        format!("real moves made {makes} keys and destroyed {destroys}: nothing tested")
    })?;
    for one in &journaled {
        destroyed(&table, &mut store, one)?;
    }
    for (commit, key) in frames.iter().zip(&keys) {
        no_other_form(commit, key)?;
    }
    // One scope, one name.
    let upper = log
        .to_uppercase()
        .replacen('T', "t", 1)
        .replace("-PLATFORM", "-platform");
    holds(upper == log || mint_running(&upper).is_err(), || {
        format!("{upper}, in another case, named the scope of {log}")
    })
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.bound == 0 {
        Err("no binding was answered".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
