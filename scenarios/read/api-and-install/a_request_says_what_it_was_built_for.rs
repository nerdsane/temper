//! covers = ["S-READ-03", "S-COMMIT-03"]
//! route = "dst"
//!
//! A move's input is read by its key's type, so a status given as its JSON form reaches the move as that status. A request
//! may say the position it saw and the bundle it was built for. Past that position a write is a typed conflict, and a pinned
//! write the served version breaks is refused with a typed reason naming what changed, while one it still takes goes
//! through, as any additive version must let it. A repeat of a committed move gets its first receipt before either is read.
//! Every answer names the bundle it was served under, and under the seed's faults all of that stays true.
use super::world::{
    Cast, Stop, World, another_version, goes, header, names_bundle, ran, refused, shown, text_at, work_under_faults,
};
use crate::Ending;
use temper_api::ApiRequest;
use temper_check::gate::bundle_hash;

fn with_header(mut request: ApiRequest, name: &str, value: &str) -> ApiRequest {
    request.headers.push((name.to_owned(), value.to_owned()));
    request
}

fn position_of(answer: &temper_api::ApiAnswer) -> Result<String, Stop> {
    let json = super::world::json_of(answer).ok_or_else(|| format!("no JSON in {}", shown(answer)))?;
    match super::world::at(&json, "position") {
        Some(temper_ir::json::Json::Number(number)) => Ok(number.to_decimal()),
        _ => Err(format!("no position in {}", shown(answer)).into()),
    }
}

fn typed_input(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    // Its namespace is the app's id, which `App` is the alias of.
    let make = cast.path(&format!("/tdata/Parcel('typed')/{}.make", cast.app));
    let request = world.post(&make, Some(&cast.ann), r#"{"label":"a","kind":"Crate","weight":7}"#);
    let answer = world.http(&request)?;
    goes(&answer, "a move whose status comes as its JSON form")?;
    names_bundle(&answer, &cast.hash, "a move's receipt")?;
    let wrong = cast.path("/tdata/Parcel('typed-2')/App.make");
    let request = world.post(&wrong, Some(&cast.ann), r#"{"label":"a","kind":"Barrel","weight":7}"#);
    let answer = world.http(&request)?;
    refused(&answer, "bad_input", "a move whose status is none of its kinds")?;
    if !text_at(&answer, "why").is_some_and(|why| why.contains("kind")) {
        return Err(format!("the refusal should name the key: {}", shown(&answer)).into());
    }
    Ok(())
}

fn if_match(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let make = cast.path("/tdata/Parcel('m')/App.make");
    let request = world.post(&make, Some(&cast.ann), r#"{"label":"m","kind":"Box","weight":1}"#);
    let made = world.http(&request)?;
    goes(&made, "a first move")?;
    let seen = position_of(&made)?;
    let send = cast.path("/tdata/Parcel('m')/App.send");
    // A write that saw where the record is goes through.
    let first = with_header(
        world.post(&send, Some(&cast.ann), r#"{"note":"out"}"#),
        "If-Match",
        &format!("\"{seen}\""),
    );
    let answer = world.http(&first)?;
    goes(&answer, "a write under a true If-Match")?;
    // Its repeat is answered, though it has made its own If-Match stale.
    let again = world.http(&first)?;
    goes(&again, "a repeat under the If-Match its first attempt made stale")?;
    if text_at(&again, "mark").as_deref() != Some("replayed") {
        return Err(format!("that should be its first receipt: {}", shown(&again)).into());
    }
    // A write under the same If-Match that repeats nothing is a typed conflict.
    let stale = with_header(
        world.post(&send, Some(&cast.ann), r#"{"note":"out"}"#),
        "If-Match",
        &seen,
    );
    let answer = world.http(&stale)?;
    if answer.status != 412 || text_at(&answer, "code").as_deref() != Some("record_moved") {
        return Err(format!("a stale If-Match should be a conflict, and got {}", shown(&answer)).into());
    }
    names_bundle(&answer, &cast.hash, "a conflict")
}

fn pinned(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let earlier = bundle_hash(another_version().as_bytes());
    // Pinned to what serves, a bad input is what it always is.
    let make = cast.path("/tdata/Parcel('pin')/App.make");
    let body = r#"{"label":"p","kind":"Box","weight":1}"#;
    let request = with_header(
        world.post(&make, Some(&cast.ann), r#"{"gone_input":1}"#),
        "x-temper-pinned-version",
        &cast.hash,
    );
    refused(&world.http(&request)?, "bad_input", "a bad input pinned to what serves")?;
    // Pinned to another version, what this one no longer takes is named.
    let request = with_header(
        world.post(
            &make,
            Some(&cast.ann),
            r#"{"label":"p","kind":"Box","weight":1,"gone_input":1}"#,
        ),
        "x-temper-pinned-version",
        &earlier,
    );
    let answer = world.http(&request)?;
    refused(
        &answer,
        "pinned_version_broken",
        "a pinned write the served version breaks",
    )?;
    let names = |key: &str, part: &str| text_at(&answer, key).is_some_and(|said| said.contains(part));
    if !names("what_changed", "gone_input") || !names("pinned", &earlier) || !names("served", &cast.hash) {
        return Err(format!("the refusal should say what changed: {}", shown(&answer)).into());
    }
    names_bundle(&answer, &cast.hash, "a pinned refusal")?;
    let gone = cast.path("/tdata/Parcel('pin')/App.ship");
    let request = with_header(
        world.post(&gone, Some(&cast.ann), "{}"),
        "x-temper-pinned-version",
        &earlier,
    );
    let answer = world.http(&request)?;
    refused(
        &answer,
        "pinned_version_broken",
        "a pinned write of an action no longer served",
    )?;
    if !text_at(&answer, "what_changed").is_some_and(|said| said.contains("ship")) {
        return Err(format!("the refusal should name the action: {}", shown(&answer)).into());
    }
    // A request the served version still takes goes through, whichever version it was built for.
    let request = with_header(
        world.post(&make, Some(&cast.ann), body),
        "x-temper-pinned-version",
        &earlier,
    );
    let answer = world.http(&request)?;
    goes(&answer, "a pinned write the served version still takes")?;
    // A repeat of a committed move gets its first receipt, whatever it pinned.
    let again = world.http(&request)?;
    goes(&again, "a pinned repeat")?;
    if position_of(&answer)? != position_of(&again)? || text_at(&again, "mark").as_deref() != Some("replayed") {
        return Err(format!("a repeat should have its first receipt: {}", shown(&again)).into());
    }
    // A read of what this version does not declare, pinned to another, hears the same.
    let path = cast.path("/tdata/Parcel?$select=gone_field");
    let request = with_header(world.get(&path, Some(&cast.ann)), "x-temper-pinned-version", &earlier);
    let answer = world.http(&request)?;
    refused(
        &answer,
        "pinned_version_broken",
        "a pinned read the served version breaks",
    )?;
    if header(&answer, "x-temper-bundle") != Some(cast.hash.as_str()) {
        return Err(format!("that answer should name its bundle: {:?}", answer.headers).into());
    }
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    world.deploy(&cast)?;
    typed_input(world, &cast)?;
    if_match(world, &cast)?;
    pinned(world, &cast)?;
    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
