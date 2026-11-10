//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A first move whose path names no id makes a record under a digest of its caller and its idempotency key, so a repeat
//! reaches the same actor and gets its first receipt, whoever else sends that key gets another record, and what a
//! receipt says is the id a later request names. Only a first move takes no id: any other is refused as not found, and
//! a value of a unique key is claimed as it is for any id. Under the seed's faults a key still makes one record.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, move_path, number, ran, refused,
    said, sample_bundle, shown,
};
use crate::Ending;
use temper_api::{ApiAnswer, ApiRequest};
use temper_ir::values::OpaqueId;
use temper_kernel::claims::created_id;

const ANN: &str = "subject-ann-3131";
const BEA: &str = "subject-bea-3131";
const NOTE: &str = "Note";
const ACCOUNT: &str = "Account";
/// How many first moves the seed's faults get.
const WORK: u64 = 6;
const WRITE: &str = r#"{"says":"a note","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{"shelf":"top","slot":"None"},"due":0,"wait":0,"done":false,"total":"0"}"#;

/// A first move whose path names no id.
fn no_id_path(app: &str, set: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{set}/App.{action}")
}

/// The id a receipt says it made, once it says that of the actor it names.
fn id_in(answer: &ApiAnswer, what: &str) -> Result<String, Stop> {
    goes(answer, what)?;
    let id = said(answer, "id").ok_or_else(|| format!("{what} names no id: {}", shown(answer)))?;
    let actor = said(answer, "actor").ok_or_else(|| format!("{what} names no actor: {}", shown(answer)))?;
    if !actor.ends_with(&format!("-{id}")) {
        return Err(format!("{what} made {id} in {actor}").into());
    }
    Ok(id)
}

fn key_of(request: &ApiRequest) -> Result<String, Stop> {
    let held = request.headers.iter().find(|(name, _)| name == "Idempotency-Key");
    held.map(|(_, key)| key.clone())
        .ok_or_else(|| Stop::from("a post with no key"))
}

/// This request under that one's key.
fn with_key(mut request: ApiRequest, of: &ApiRequest) -> Result<ApiRequest, Stop> {
    let key = key_of(of)?;
    for (name, held) in &mut request.headers {
        if name == "Idempotency-Key" {
            held.clone_from(&key);
        }
    }
    Ok(request)
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    let bea = site.signed(&Claims::of("records", BEA, now));
    world
        .shell
        .never_kept
        .extend([ann.clone(), bea.clone(), ANN.to_owned(), BEA.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;
    let write = no_id_path(&app, NOTE, "write");

    // A first move with no id commits, and its receipt says the id it made.
    let first = world.post(&write, Some(&ann), WRITE);
    let answer = world.http(&first)?;
    let id = id_in(&answer, "a first move that names no id")?;
    let position = number(&answer, "position").ok_or("a first move's receipt names no position")?;
    let own = format!("{NOTE}-{id}");
    let actors = actors_in(&answer, &own)?;

    // That id is a record like any other: the next move names it, and it is a child of no one.
    if id.contains('.') {
        return Err(format!("a root's id with a dot names no actor: {id}").into());
    }
    let amend = world.post(&move_path(&app, NOTE, &id, "amend"), Some(&ann), "{}");
    goes(&world.http(&amend)?, "a move that names what a first move made")?;

    // A repeat reaches the same actor and gets its first receipt.
    let again = world.http(&first)?;
    if id_in(&again, "a repeat")? != id
        || number(&again, "position") != Some(position)
        || said(&again, "mark").as_deref() != Some("replayed")
    {
        return Err(format!("a repeat should have its first receipt, and got {}", shown(&again)).into());
    }

    // Another body under that key is the conflict any repeat hears, on the same actor.
    let other_body = WRITE.replace("a note", "another note");
    let conflict = with_key(world.post(&write, Some(&ann), &other_body), &first)?;
    refused(&world.http(&conflict)?, "key_conflict", "another body under one key")?;

    // Another key is another record, and so is another person's use of the same key.
    let another = world.post(&write, Some(&ann), WRITE);
    let next = id_in(&world.http(&another)?, "another key")?;
    if next == id {
        return Err(format!("two keys made one id, {id}").into());
    }
    let hers = with_key(world.post(&write, Some(&bea), WRITE), &first)?;
    let her_id = id_in(&world.http(&hers)?, "another person's first move under one key")?;
    if her_id == id {
        return Err(format!("two people's one key made one id, {id}").into());
    }

    // Who a digest is of is the kernel's one rule, and nothing else names an id.
    let principal = world
        .log_of(&format!("{actors}{own}"))?
        .first()
        .map(|commit| commit.principal.clone())
        .ok_or("the record has no first commit")?;
    let digest = created_id(None, None, &principal, &key_of(&first)?);
    if digest != OpaqueId::new(id.clone()) {
        return Err(format!("{id} is not the digest of its caller and key, {digest:?}").into());
    }

    // Only a first move takes no id.
    let amend = world.post(&no_id_path(&app, NOTE, "amend"), Some(&ann), "{}");
    refused(&world.http(&amend)?, "no_such_record", "a later move that names no id")?;
    let elsewhere = world.post(&no_id_path(&app, "Elsewhere", "write"), Some(&ann), WRITE);
    refused(&world.http(&elsewhere)?, "undeclared_action", "a set no record has")?;

    // A value of a unique key is claimed as it is for an id the caller named, and held as it is.
    let sign_up = no_id_path(&app, ACCOUNT, "sign_up");
    let one = world.post(&sign_up, Some(&ann), r#"{"email":"one@example.com"}"#);
    id_in(&world.http_until_told(&one)?, "a sign-up that names no id")?;
    let taken = world.post(&sign_up, Some(&ann), r#"{"email":"one@example.com"}"#);
    refused(
        &world.http_until_told(&taken)?,
        "key_held",
        "a value another account holds",
    )?;

    // Under the seed's faults, each key twice, and each key makes one record.
    let mut work = Vec::new();
    let mut each = Vec::new();
    for _ in 0..WORK {
        let request = world.post(&write, Some(&ann), WRITE);
        work.push(Work::good(&request));
        work.push(Work::good(&request));
        each.push(request);
    }
    world.under_faults(work)?;
    for request in &each {
        let answer = world.http_until_told(request)?;
        let id = id_in(&answer, "a first move again, once the faults are over")?;
        let log = world.log_of(&format!("{actors}{NOTE}-{id}"))?;
        if log.len() != 1 {
            return Err(format!("one key left {} commits on {id}", log.len()).into());
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
