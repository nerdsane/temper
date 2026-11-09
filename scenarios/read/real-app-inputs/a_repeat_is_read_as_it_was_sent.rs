//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A repeat of a committed move's key gets its first receipt before anything reads the move or the bundle serving it,
//! so a repeat is compared by what its caller sent and in no type (S-COMMIT-03). The same body in another order is the
//! same move, another value under one key is a typed conflict, and a repeat is answered even once the bundle has moved
//! on and calls that key another type, or has given its action to another record. A new move under the later bundle is
//! read by the later bundle's types and held to its records, which shows a move's types and its set are the bundle's its
//! machine runs under, and no copy of them anywhere else.
use super::world::{
    Claims, Issuer, LATER_SERVES, SIGNS_PEOPLE, Stop, VersionsNode, Work, World, actors_in, earlier_bundle, goes,
    move_path, number, ran_on_versions, refused, refused_on_key, said, shown, with_key,
};
use crate::Ending;
use std::sync::atomic::Ordering;
use temper_api::ApiRequest;

const ANN: &str = "subject-ann-1010";
const NOTE: &str = "Note";
const WORK: u64 = 8;

const SENT: &str = r#"{"says":"said once","place":{"shelf":"top","slot":{"Some":1}}}"#;
/// The same keys and values, with every object in another order.
const REORDERED: &str = r#"{ "place": {"slot":{"Some":1},"shelf":"top"}, "says": "said once" }"#;
const ANOTHER_VALUE: &str = r#"{"says":"said twice","place":{"shelf":"top","slot":{"Some":1}}}"#;
const ANOTHER_NESTED: &str = r#"{"says":"said once","place":{"shelf":"top","slot":{"Some":2}}}"#;

fn replayed_at(world: &mut World<VersionsNode>, request: &ApiRequest, position: u64, what: &str) -> Result<(), Stop> {
    let answer = world.http(request)?;
    goes(&answer, what)?;
    if number(&answer, "position") != Some(position) || said(&answer, "mark").as_deref() != Some("replayed") {
        return Err(format!(
            "{what} should have its first receipt, at {position}, and got {}",
            shown(&answer)
        )
        .into());
    }
    Ok(())
}

fn script(world: &mut World<VersionsNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, earlier_bundle())?;

    let path = move_path(&app, NOTE, "n1", "write");
    let first = world.post(&path, Some(&ann), SENT);
    let answer = world.http(&first)?;
    goes(&answer, "a move whose input a record reads")?;
    let position = number(&answer, "position").ok_or("a move's receipt names no position")?;
    let actors = actors_in(&answer, "Note-n1")?;
    let first_actor = format!("{actors}Note-n1");
    // A move of an action this version gives this record, and a later one gives another.
    let rewrite_path = move_path(&app, NOTE, "n1", "rewrite");
    let rewrote = world.post(&rewrite_path, Some(&ann), SENT);
    let answer = world.http(&rewrote)?;
    goes(&answer, "a move this version's record declares")?;
    let rewrote_at = number(&answer, "position").ok_or("a move's receipt names no position")?;
    let commits = world.log_of(&first_actor)?.len();

    // What it sent, in any order, is the same move.
    replayed_at(world, &first, position, "the same body again")?;
    replayed_at(
        world,
        &with_body(&first, REORDERED),
        position,
        "the same body in another order",
    )?;

    // Anything else under its key is a conflict, a deeper difference too.
    for (body, what) in [
        (ANOTHER_VALUE, "another value"),
        (ANOTHER_NESTED, "another nested value"),
    ] {
        refused(
            &world.http(&with_body(&first, body))?,
            "key_conflict",
            &format!("{what} under one key"),
        )?;
    }
    let rewrite = with_key(
        &world.post(&move_path(&app, NOTE, "n1", "rewrite"), Some(&ann), SENT),
        &first,
    );
    refused(&world.http(&rewrite)?, "key_conflict", "another action under one key")?;
    if world.log_of(&first_actor)?.len() != commits {
        return Err("a repeat or a conflict left a commit".into());
    }

    // Under the seed's faults, each move goes twice under one key, and each key leaves one commit.
    let mut work = Vec::new();
    let mut each = Vec::new();
    for at in 0..WORK {
        let request = world.post(&move_path(&app, NOTE, &format!("w{at}"), "write"), Some(&ann), SENT);
        work.push(Work::good(&request));
        work.push(Work::good(&with_body(&request, REORDERED)));
        each.push(request);
    }
    world.under_faults(work)?;
    for request in &each {
        goes(
            &world.http_until_told(request)?,
            "a move again, once the faults are over",
        )?;
    }
    for at in 0..WORK {
        let left = world.log_of(&format!("{actors}Note-w{at}"))?.len();
        if left != 1 {
            return Err(format!("a key the seed's faults repeated left {left} commits").into());
        }
    }

    // The bundle moves on: this key is a number now. The move it read as text is still answered, and a new one isn't
    // read as text any more, which is the machine's bundle reading it and nothing that holds an older copy.
    LATER_SERVES.store(true, Ordering::SeqCst);
    world.every_node_restarts()?;
    let answer = world.http_until_told(&first)?;
    goes(&answer, "a repeat of what the bundle before this one took")?;
    if number(&answer, "position") != Some(position) {
        return Err(format!("a repeat under a later bundle got {}", shown(&answer)).into());
    }
    let says_text = world.post(&move_path(&app, NOTE, "n2", "write"), Some(&ann), r#"{"says":"text"}"#);
    let answer = world.http_until_told(&says_text)?;
    refused_on_key(
        &answer,
        "says",
        "WrongType",
        "text where the later bundle says a number",
    )?;
    let says_number = world.post(&move_path(&app, NOTE, "n2", "write"), Some(&ann), r#"{"says":5}"#);
    goes(
        &world.http_until_told(&says_number)?,
        "a number, where the later bundle says one",
    )?;

    // It has given `rewrite` to another record. What this record's set committed is still answered, and a new one is not
    // made here, which is the machine's bundle holding the set and nothing that holds an older copy.
    let answer = world.http_until_told(&rewrote)?;
    goes(&answer, "a repeat of a move the later bundle gives another record")?;
    if number(&answer, "position") != Some(rewrote_at) || said(&answer, "mark").as_deref() != Some("replayed") {
        return Err(format!("a repeat of a move its record lost got {}", shown(&answer)).into());
    }
    let lost = world.post(&move_path(&app, NOTE, "n3", "rewrite"), Some(&ann), r#"{"says":5}"#);
    refused(
        &world.http_until_told(&lost)?,
        "undeclared_action",
        "a new move of an action its record lost",
    )?;
    let moved = world.post(&move_path(&app, "Entry", "e1", "rewrite"), Some(&ann), r#"{"says":5}"#);
    goes(
        &world.http_until_told(&moved)?,
        "a move of the record the later bundle gives it to",
    )?;
    Ok(())
}

fn with_body(request: &ApiRequest, body: &str) -> ApiRequest {
    ApiRequest {
        body: body.as_bytes().to_vec(),
        ..request.clone()
    }
}

pub fn run(seed: u64) -> Ending {
    ran_on_versions(seed, |world| script(world, seed))
}
