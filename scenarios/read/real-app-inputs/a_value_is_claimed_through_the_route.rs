//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A move that gives a value of a declared unique key commits only while holding its claim, and an HTTP request is how
//! a caller makes one: the route's task claims the value from its registry actor and asks the record's actor to commit
//! with the grant, and that actor reads the move's input by what its app declares both times. Two records under one
//! value are one record and a typed conflict, what its schema refuses claims nothing, and under the seed's faults no two
//! accounts ever hold one value. Once the faults are over, each sign-up asked again under its own key is told what it
//! came to: one account holds each value, and the other hears that it is held.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, move_path, name, none, number, ran,
    refused, refused_on_key, said, sample_bundle, shown, some, text,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_api::ApiRequest;

const ANN: &str = "subject-ann-1313";
const ACCOUNT: &str = "Account";
const WORK: u64 = 6;

fn sign_up(world: &mut World<SampleNode>, app: &str, id: &str, ann: &str, body: &str) -> ApiRequest {
    world.post(&move_path(app, ACCOUNT, id, "sign_up"), Some(ann), body)
}

/// What this account's log says of its email, if it made one.
fn held_by(world: &mut World<SampleNode>, actors: &str, id: &str) -> Result<Option<String>, Stop> {
    let log = world.log_of(&format!("{actors}{ACCOUNT}-{id}"))?;
    let written = log.iter().find_map(|commit| commit.written.first());
    match written.and_then(|written| written.fields.get(&name("email"))) {
        Some(temper_ir::values::Value::Text(email)) => Ok(Some(email.to_string())),
        Some(other) => Err(format!("{id} holds {other:?} for its email").into()),
        None => Ok(None),
    }
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;

    // A value no one holds: the task claims it and the actor commits with the grant, leaving its option out.
    let first = sign_up(world, &app, "a1", &ann, r#"{"email":"one@example.com"}"#);
    let answer = world.http_until_told(&first)?;
    goes(&answer, "the first account under a value")?;
    let actors = actors_in(&answer, "Account-a1")?;
    let position = number(&answer, "position").ok_or("a sign-up's receipt names no position")?;
    let log = world.log_of(&format!("{actors}Account-a1"))?;
    let written = log
        .iter()
        .find_map(|commit| commit.written.first())
        .ok_or("a1 holds no record")?;
    let held = BTreeMap::from([
        (name("email"), written.fields.get(&name("email")).cloned()),
        (name("nick"), written.fields.get(&name("nick")).cloned()),
    ]);
    let wanted = BTreeMap::from([
        (name("email"), Some(text("one@example.com"))),
        (name("nick"), Some(none())),
    ]);
    if held != wanted {
        return Err(format!("the first account holds {held:?}").into());
    }

    // Its repeat is its first receipt, under the claim it already carries.
    let again = world.http_until_told(&first)?;
    goes(&again, "a repeat of a move that claimed")?;
    if number(&again, "position") != Some(position) || said(&again, "mark").as_deref() != Some("replayed") {
        return Err(format!("a repeat of a move that claimed got {}", shown(&again)).into());
    }

    // Another value, with an option the table reads, both times the actor is asked.
    let second = sign_up(
        world,
        &app,
        "a2",
        &ann,
        r#"{"email":"two@example.com","nick":{"Some":"bee"}}"#,
    );
    goes(&world.http_until_told(&second)?, "an account that gives its option")?;
    let log = world.log_of(&format!("{actors}Account-a2"))?;
    let nick = log
        .iter()
        .find_map(|commit| commit.written.first())
        .and_then(|written| written.fields.get(&name("nick")))
        .cloned();
    if nick != Some(some(text("bee"))) {
        return Err(format!("the second account holds {nick:?}").into());
    }

    // A value another holds is the typed conflict, naming the key, and that account stays absent.
    let taken = sign_up(world, &app, "a3", &ann, r#"{"email":"one@example.com"}"#);
    refused(
        &world.http_until_told(&taken)?,
        "key_held",
        "a value another account holds",
    )?;
    if let Some(email) = held_by(world, &actors, "a3")? {
        return Err(format!("the refused account holds {email}").into());
    }

    // What its schema refuses claims nothing, so its value is free for whoever comes next.
    for (nick, what) in [
        (r#""bare""#, "a bare value for an option"),
        ("5", "a bare value of another type"),
    ] {
        let body = format!(r#"{{"email":"three@example.com","nick":{nick}}}"#);
        let wrong = sign_up(world, &app, "a4", &ann, &body);
        refused_on_key(&world.http_until_told(&wrong)?, "nick", "WrongType", what)?;
    }
    let elsewhere = world.post(
        &move_path(&app, "Elsewhere", "a4", "sign_up"),
        Some(&ann),
        r#"{"email":"three@example.com"}"#,
    );
    refused(
        &world.http(&elsewhere)?,
        "undeclared_action",
        "a sign-up under a set of no record",
    )?;
    let right = sign_up(world, &app, "a5", &ann, r#"{"email":"three@example.com"}"#);
    goes(
        &world.http_until_told(&right)?,
        "the first account a value could be claimed for",
    )?;

    // Under the seed's faults, two accounts ask for each value, each twice under its own key. At most one holds it.
    let mut work = Vec::new();
    let mut asked = Vec::new();
    for at in 0..WORK {
        let body = format!(r#"{{"email":"w{at}@example.com"}}"#);
        for who in ["left", "right"] {
            let id = format!("{who}{at}");
            let request = sign_up(world, &app, &id, &ann, &body);
            work.push(Work::good(&request));
            work.push(Work::good(&request));
            asked.push((at, id, request));
        }
    }
    world.under_faults(work)?;
    for at in 0..WORK {
        let left = held_by(world, &actors, &format!("left{at}"))?;
        let right = held_by(world, &actors, &format!("right{at}"))?;
        if left.is_some() && right.is_some() {
            return Err(format!("two accounts hold {left:?} and {right:?}").into());
        }
    }

    // Once they are over, each sign-up is asked again under its own key until it is told: exactly one account holds
    // each value, and the other was told it is held.
    let mut holders: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for (at, id, request) in &asked {
        let value = format!("w{at}@example.com");
        let answer = world.http_until_told(request)?;
        let went = (200..300).contains(&answer.status);
        if !went {
            refused(
                &answer,
                "key_held",
                &format!("{id}'s sign-up, asked again, under a value another asked for"),
            )?;
        }
        let held = held_by(world, &actors, id)?;
        if went != (held.as_deref() == Some(value.as_str())) {
            return Err(format!(
                "{id}'s sign-up was told {}, and its account holds {held:?}",
                shown(&answer)
            )
            .into());
        }
        let these = holders.entry(*at).or_default();
        if went {
            these.push(id.clone());
        }
    }
    for at in 0..WORK {
        let these = holders.get(&at).cloned().unwrap_or_default();
        if these.len() != 1 {
            return Err(format!(
                "two accounts asked for w{at}@example.com, and {these:?} hold it, where exactly one does"
            )
            .into());
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
