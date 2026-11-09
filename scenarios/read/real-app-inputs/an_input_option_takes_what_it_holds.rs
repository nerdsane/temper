//! covers = ["S-IR-06"]
//! route = "dst"
//!
//! An input key of the library's optional type takes a bare value of what it holds, as `Some`, beside `{"Some":<value>}`,
//! `"None"` and leaving it out, since its type says which it is and UniKon's site sends options that way. The table's own
//! forms read first, but in an option of text a bare string is always that text, `"None"` included, so a person who types
//! None doesn't lose it, and its `None` comes only by leaving the key out. A bare value of another type is refused, an
//! option of an option takes only the stated form, what nests in a record or a list takes only the stated form, and `null`
//! is no form of anything. A repeat is compared by what its caller sent, so the two forms of one value under one key are
//! a conflict. On the way out a record says the table's form, whichever way it came in. All of that holds under the
//! seed's faults.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, code_of, goes, int, move_path, name, none,
    number, opaque, ran, refused, refused_on_key, said, sample_bundle, shown, some, text,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_api::ApiRequest;
use temper_ir::values::{Name, Value};

const ANN: &str = "subject-ann-1414";
const NOTE: &str = "Note";
/// How many first moves the seed's faults get.
const WORK: u64 = 8;

/// What every `write` must say, each key's form as a caller writes it. The options are left out.
const BASE: [(&str, &str); 14] = [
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
    ("due", "0"),
    ("wait", "0"),
    ("done", "false"),
    ("total", r#""0""#),
];

/// A `write`'s body: all of [`BASE`] but what this overrides, and what this adds.
fn body_with(key: &str, form: &str) -> String {
    let mut parts: Vec<String> = BASE
        .iter()
        .filter(|(held, _)| *held != key)
        .map(|(held, value)| format!(r#""{held}":{value}"#))
        .collect();
    parts.push(format!(r#""{key}":{form}"#));
    format!("{{{}}}", parts.join(","))
}

/// One key's form, and the value a commit must hold for it.
fn taken() -> Vec<(&'static str, &'static str, Value)> {
    let tag = |id: &str| Value::Id {
        record: name("Tag"),
        id: opaque(id),
    };
    vec![
        // What it holds, bare.
        ("aside", r#""a word""#, some(text("a word"))),
        ("aside", r#""Some""#, some(text("Some"))),
        ("count", "7", some(int(7))),
        ("count", "-7", some(int(-7))),
        ("also_tag", r#""t2""#, some(tag("t2"))),
        // A person who types None keeps it, and an option of any other type reads the table's form.
        ("aside", r#""None""#, some(text("None"))),
        ("also_tag", r#""None""#, none()),
        // The table's forms, which read first.
        ("aside", r#"{"Some":"a word"}"#, some(text("a word"))),
        ("count", r#"{"Some":7}"#, some(int(7))),
        ("count", r#""None""#, none()),
        // An option of an option, by its stated form alone.
        ("twice", r#""None""#, none()),
        ("twice", r#"{"Some":"None"}"#, some(none())),
        ("twice", r#"{"Some":{"Some":5}}"#, some(some(int(5)))),
    ]
}

/// One key's form that no type here reads, by what a bare value may not be.
const REFUSED: &[(&str, &str)] = &[
    ("aside", "5"),
    ("aside", "true"),
    ("aside", r#"["a word"]"#),
    ("count", r#""7""#),
    ("count", "true"),
    ("also_tag", "5"),
    ("twice", "5"),
    ("twice", r#"{"Some":5}"#),
    ("twice", r#""a word""#),
    // What nests takes only the stated form.
    ("maybe_sizes", "[1]"),
    ("place", r#"{"shelf":"top","slot":2}"#),
    // A key that holds no option takes no option's form.
    ("sizes", r#"{"Some":[1]}"#),
    ("says", r#"{"Some":"a word"}"#),
];

/// What the commit that first wrote this note holds.
fn held_by(world: &mut World<SampleNode>, actors: &str, id: &str) -> Result<BTreeMap<Name, Value>, Stop> {
    let log = world.log_of(&format!("{actors}{NOTE}-{id}"))?;
    let first = log.first().and_then(|commit| commit.written.first());
    let written = first.ok_or_else(|| format!("no commit holds the note {id}"))?;
    Ok(written.fields.clone().into_iter().collect())
}

fn read_of(app: &str, id: &str, credential: &str) -> ApiRequest {
    ApiRequest {
        method: "GET".to_owned(),
        path: format!("/apps/{app}/tdata/{NOTE}('{id}')"),
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        body: Vec::new(),
    }
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;

    // A bare value, first of all, and what it comes to.
    let path = move_path(&app, NOTE, "bare", "write");
    let first = world.post(&path, Some(&ann), &body_with("count", "7"));
    let answer = world.http_until_told(&first)?;
    goes(&answer, "an option given as what it holds")?;
    let actors = actors_in(&answer, "Note-bare")?;
    let position = number(&answer, "position").ok_or("a move's receipt names no position")?;
    let count = held_by(world, &actors, "bare")?.get(&name("count")).cloned();
    if count != Some(some(int(7))) {
        return Err(format!("count given as 7 holds {count:?}").into());
    }

    // Its repeat is its first receipt, and the other form of one value under its key is another write.
    let answer = world.http_until_told(&first)?;
    if number(&answer, "position") != Some(position) || said(&answer, "mark").as_deref() != Some("replayed") {
        return Err(format!("a repeat of a bare value got {}", shown(&answer)).into());
    }
    let stated = ApiRequest {
        body: body_with("count", r#"{"Some":7}"#).into_bytes(),
        ..first.clone()
    };
    refused(
        &world.http_until_told(&stated)?,
        "key_conflict",
        "the stated form under a bare value's key",
    )?;

    // Each form reads as the value of its key's type.
    for (at, (key, form, wanted)) in taken().into_iter().enumerate() {
        let id = format!("taken-{at}");
        let request = world.post(&move_path(&app, NOTE, &id, "write"), Some(&ann), &body_with(key, form));
        goes(&world.http_until_told(&request)?, &format!("{key} given as {form}"))?;
        let held = held_by(world, &actors, &id)?.get(&name(key)).cloned();
        if held.as_ref() != Some(&wanted) {
            return Err(format!("{key} given as {form} holds {held:?}, and should hold {wanted:?}").into());
        }
    }

    // A later move's option is the same, and leaving it out is still None.
    let amend = move_path(&app, NOTE, "bare", "amend");
    for (body, wanted) in [(r#"{"aside":"a word"}"#, some(text("a word"))), ("{}", none())] {
        let request = world.post(&amend, Some(&ann), body);
        goes(&world.http_until_told(&request)?, &format!("an amend of {body}"))?;
        let log = world.log_of(&format!("{actors}Note-bare"))?;
        let last = log.last().and_then(|commit| commit.written.first());
        let held = last.and_then(|written| written.fields.get(&name("aside")));
        if held != Some(&wanted) {
            return Err(format!("an amend of {body} left {held:?}, and should leave {wanted:?}").into());
        }
    }

    // What no type reads is refused by name, and leaves no log.
    let tried = format!("{actors}Note-tried");
    for (key, form) in REFUSED {
        let request = world.post(
            &move_path(&app, NOTE, "tried", "write"),
            Some(&ann),
            &body_with(key, form),
        );
        let what = format!("{key} given as {form}");
        refused_on_key(&world.http_until_told(&request)?, key, "WrongType", &what)?;
        let left = world.log_of(&tried)?.len();
        if left != 0 {
            return Err(format!("{what} left {left} commits").into());
        }
    }
    let null = world.post(
        &move_path(&app, NOTE, "tried", "write"),
        Some(&ann),
        &body_with("count", "null"),
    );
    refused(&world.http_until_told(&null)?, "malformed_body", "a null for an option")?;

    // A text option given the string "None" reads back as that text, and left out it reads back as none.
    let typed = world.post(
        &move_path(&app, NOTE, "typed", "write"),
        Some(&ann),
        &body_with("aside", r#""None""#),
    );
    goes(&world.http_until_told(&typed)?, "a text option given the string None")?;
    let read = world.http_until_told(&read_of(&app, "typed", &ann))?;
    goes(&read, "a person's read of what was typed")?;
    let body = String::from_utf8_lossy(&read.body).into_owned();
    if !body.contains(r#""aside":{"Some":"None"}"#) {
        return Err(
            format!("a text option given the string None should read back as that text, and says {body}").into(),
        );
    }

    // On the way out a record says the table's form, whichever way it came in.
    let amended = world.post(&amend, Some(&ann), r#"{"aside":"a word"}"#);
    goes(&world.http_until_told(&amended)?, "a bare value on a later move")?;
    let read = world.http_until_told(&read_of(&app, "bare", &ann))?;
    goes(&read, "a person's read of the note")?;
    let body = String::from_utf8_lossy(&read.body).into_owned();
    for form in [
        r#""count":{"Some":7}"#,
        r#""aside":{"Some":"a word"}"#,
        r#""twice":"None""#,
    ] {
        if !body.contains(form) {
            return Err(format!("a read should say {form}, and says {body}").into());
        }
    }
    if code_of(&read).is_some() {
        return Err(format!("a read that went through says {body}").into());
    }

    // The same, under the seed's faults, each bare value sent twice under one key, and what no type reads never goes.
    let mut work = Vec::new();
    let mut each = Vec::new();
    for at in 0..WORK {
        let request = world.post(
            &move_path(&app, NOTE, &format!("w{at}"), "write"),
            Some(&ann),
            &body_with("count", &at.to_string()),
        );
        work.push(Work::good(&request));
        work.push(Work::good(&request));
        each.push(request);
    }
    for (at, (key, form)) in REFUSED.iter().enumerate() {
        let request = world.post(
            &move_path(&app, NOTE, &format!("x{at}"), "write"),
            Some(&ann),
            &body_with(key, form),
        );
        work.push(Work::never(&request));
    }
    world.under_faults(work)?;
    for request in &each {
        goes(
            &world.http_until_told(request)?,
            "a bare value again, once the faults are over",
        )?;
    }
    for at in 0..WORK {
        let id = format!("w{at}");
        let log = world.log_of(&format!("{actors}{NOTE}-{id}"))?;
        let held = log.first().and_then(|commit| commit.written.first());
        let held = held.and_then(|written| written.fields.get(&name("count")));
        let wanted = some(int(i128::from(at)));
        if log.len() != 1 || held != Some(&wanted) {
            return Err(format!(
                "{id} under the seed's faults left {} commits holding {held:?}",
                log.len()
            )
            .into());
        }
    }
    for at in 0..REFUSED.len() {
        let left = world.log_of(&format!("{actors}{NOTE}-x{at}"))?.len();
        if left != 0 {
            return Err(format!("what no type reads, at {at}, left {left} commits under the seed's faults").into());
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
