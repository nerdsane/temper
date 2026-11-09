//! covers = ["S-IR-06"]
//! route = "dst"
//!
//! A field that keeps a text form reads as that text, in a read of its record and on a page of its history, under the
//! IR its program holds, as `temper-serve` holds it. A value past what a number can carry comes back whole, and what a
//! read gave can be sent back as it is. A field with no such mark keeps the table's form, and what the API says of itself
//! says the same of each. Under the seed's faults every read that answers holds a kept field as text.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, goes, move_path, ran, sample_bundle, shown,
};
use crate::Ending;
use temper_api::ApiAnswer;
use temper_ir::json::{Json, json_from_text};
use temper_ir::limits::{DepthLeft, RECURSION};

const ANN: &str = "subject-ann-4242";
const NOTE: &str = "Note";
/// Far past what a machine word holds, which a number in a client's JSON would round.
const BIG: &str = "123456789012345678901234567890";
/// How many records the seed's faults get.
const WORK: u64 = 6;
/// What every `write` must say. `total` is the one field the app says keeps a text form.
const BASE: [(&str, &str); 13] = [
    ("says", r#""a note""#),
    ("tag", r#""t0""#),
    ("billed_to", r#""acct-0""#),
    ("seen_by", r#""person-0""#),
    ("urgency", r#""Low""#),
    ("sizes", "[]"),
    ("maybe_sizes", "[]"),
    ("labels", "[]"),
    ("weights", "[]"),
    ("place", r#"{"shelf":"top","slot":"None"}"#),
    ("due", "1700000000000"),
    ("wait", "5"),
    ("done", "false"),
];

/// A `write`'s body, with this as its `total`'s form.
fn body_with(total: &str) -> String {
    let mut parts: Vec<String> = BASE.iter().map(|(key, form)| format!(r#""{key}":{form}"#)).collect();
    parts.push(format!(r#""total":{total}"#));
    format!("{{{}}}", parts.join(","))
}

fn json_of(answer: &ApiAnswer) -> Result<Json, Stop> {
    json_from_text(&answer.body, DepthLeft::of(RECURSION))
        .map_err(|why| Stop::from(format!("{} is no JSON: {why:?}", shown(answer))))
}

/// What this object holds under this key.
fn under<'a>(json: &'a Json, key: &str) -> Option<&'a Json> {
    match json {
        Json::Object(parts) => parts.iter().find(|(name, _)| name == key).map(|(_, held)| held),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
    }
}

/// What a walk down these keys finds.
fn down<'a>(json: &'a Json, keys: &[&str]) -> Option<&'a Json> {
    keys.iter().try_fold(json, |held, key| under(held, key))
}

/// That a read's `total` is this text, and that its `due`, which keeps no text form, is a number.
fn reads_as(answer: &ApiAnswer, digits: &str, what: &str) -> Result<(), Stop> {
    goes(answer, what)?;
    let json = json_of(answer)?;
    let wanted = Json::Text(digits.to_owned());
    match down(&json, &["fields", "total"]) {
        Some(held) if *held == wanted => {}
        held => return Err(format!("{what}: total reads as {held:?}, and should read as {digits:?}").into()),
    }
    match down(&json, &["fields", "due"]) {
        Some(Json::Number(_)) => Ok(()),
        held => Err(format!("{what}: due keeps no text form, and reads as {held:?}").into()),
    }
}

/// That what the API says of a move's input and a read's row is what they take and give.
fn described(world: &mut World<SampleNode>, app: &str, ann: &str) -> Result<(), Stop> {
    let document = world.http(&world.get(&format!("/apps/{app}/openapi.json"), Some(ann)))?;
    goes(&document, "the app's OpenAPI document")?;
    let json = json_of(&document)?;
    let json_body = ["content", "application/json", "schema", "properties"];
    let write = format!("/tdata/{NOTE}('{{id}}')/App.write");
    let read = format!("/tdata/{NOTE}('{{id}}')");
    let mut input = vec!["paths", write.as_str(), "post", "requestBody"];
    input.extend(json_body);
    let mut row = vec!["paths", read.as_str(), "get", "responses", "200"];
    row.extend(json_body);
    for (path, what) in [(input, "a move's input"), (row, "a read's row")] {
        let at = down(&json, &path).ok_or_else(|| format!("{what} is not described: {path:?}"))?;
        let kind = |key: &str| down(at, &[key, "type"]);
        if kind("total") != Some(&Json::Text("string".to_owned())) {
            return Err(format!("{what} says total is {:?}, and it keeps a text form", kind("total")).into());
        }
        if kind("due") != Some(&Json::Text("integer".to_owned())) {
            return Err(format!("{what} says due is {:?}, and it keeps none", kind("due")).into());
        }
    }
    Ok(())
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;
    world.api_holds(sample_bundle());

    // A value past a machine word goes in as digits, and comes back as those digits.
    let first = world.post(
        &move_path(&app, NOTE, "first", "write"),
        Some(&ann),
        &body_with(&format!(r#""{BIG}""#)),
    );
    goes(&world.http(&first)?, "a write of a big total")?;
    let record = format!("/apps/{app}/tdata/{NOTE}('first')");
    let read = world.http(&world.get(&record, Some(&ann)))?;
    reads_as(&read, BIG, "a read of it")?;

    // A selected field is the same form.
    let selected = format!("{record}?$select=total");
    let answer = world.http(&world.get(&selected, Some(&ann)))?;
    goes(&answer, "a read that selects total")?;
    let wanted = Json::Text(BIG.to_owned());
    let json = json_of(&answer)?;
    if down(&json, &["fields", "total"]) != Some(&wanted) {
        return Err(format!("a read that selects total got {}", shown(&answer)).into());
    }

    // What a read gave can be sent back as it is: it is the form a move takes.
    let json = json_of(&read)?;
    let Some(Json::Text(given)) = down(&json, &["fields", "total"]) else {
        return Err(format!("a read holds no text to send back: {}", shown(&read)).into());
    };
    let again = world.post(
        &move_path(&app, NOTE, "copy", "write"),
        Some(&ann),
        &body_with(&format!(r#""{given}""#)),
    );
    goes(&world.http(&again)?, "a write of what a read gave")?;
    let copy = format!("/apps/{app}/tdata/{NOTE}('copy')");
    reads_as(&world.http(&world.get(&copy, Some(&ann)))?, BIG, "a read of the copy")?;

    // A page of history says what a read says.
    let page = world.http(&world.get(&format!("{record}/$history"), Some(&ann)))?;
    goes(&page, "a page of its history")?;
    let json = json_of(&page)?;
    let Some(Json::Array(moves)) = under(&json, "moves") else {
        return Err(format!("a page holds no moves: {}", shown(&page)).into());
    };
    let total = moves.first().and_then(|one| down(one, &["fields", "total"]));
    if total != Some(&wanted) {
        return Err(format!("a page of history holds total as {total:?}: {}", shown(&page)).into());
    }

    described(world, &app, &ann)?;

    // Under the seed's faults: each record's write twice under one key, and a read of it alongside.
    let mut work = Vec::new();
    let mut records = Vec::new();
    for at in 0..WORK {
        let id = format!("w{at}");
        let digits = format!("{}{BIG}", at + 1);
        let write = world.post(
            &move_path(&app, NOTE, &id, "write"),
            Some(&ann),
            &body_with(&format!(r#""{digits}""#)),
        );
        let path = format!("/apps/{app}/tdata/{NOTE}('{id}')");
        let read = world.get(&path, Some(&ann));
        work.push(Work::good(&write));
        work.push(Work::good(&write));
        work.push(Work::good(&read));
        records.push((write, read, digits));
    }
    world.under_faults(work)?;
    for (write, read, digits) in &records {
        goes(
            &world.http_until_told(write)?,
            "a write again, once the faults are over",
        )?;
        reads_as(&world.http_until_told(read)?, digits, "a read once the faults are over")?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
