//! covers = ["S-IR-06"]
//! route = "dst"
//!
//! A move's input over HTTP is read by what the app declares for each key, by the one table of JSON forms: an option,
//! an id of a record, another app's id, a user, a sum with a payload and one without, a list, a set, a map, a record, a
//! time, a span, a field that keeps a text form, and each nested in another. What a commit holds is the value of that
//! type, and an option left out, or said to be `None`, is `None` and never `Some`. The real machine reads it, in the
//! real door's bundle, and every row under the seed's faults holds values of the types its record declares.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, holding, int, move_path, name, none,
    opaque, ran, sample_bundle, shown, some, text, time, variant,
};
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::values::{Int, Name, Value};

const ANN: &str = "subject-ann-7777";
const NOTE: &str = "Note";
/// Far past what a machine word holds, which only a value of any size keeps.
const BIG: &str = "123456789012345678901234567890";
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
fn cases() -> Vec<(&'static str, &'static str, Value)> {
    let tag = |id: &str| Value::Id {
        record: name("Tag"),
        id: opaque(id),
    };
    let big = Int::from_decimal(BIG).map_or(Value::Bool(false), Value::Int);
    let shelf =
        |slot: Value| Value::Record(BTreeMap::from([(name("shelf"), text("top")), (name("slot"), slot)]).into());
    vec![
        ("says", r#""a \"quoted\" word""#, text(r#"a "quoted" word"#)),
        // A person who types None keeps it, in an option of text. In any other option it is the table's `None`.
        ("aside", r#""None""#, some(text("None"))),
        ("also_tag", r#""None""#, none()),
        ("aside", r#"{"Some":"a word"}"#, some(text("a word"))),
        ("count", r#""None""#, none()),
        ("count", r#"{"Some":7}"#, some(int(7))),
        ("count", r#"{"Some":-7}"#, some(int(-7))),
        ("tag", r#""t1""#, tag("t1")),
        ("also_tag", r#""None""#, none()),
        ("also_tag", r#"{"Some":"t2"}"#, some(tag("t2"))),
        (
            "billed_to",
            r#""acct-1""#,
            Value::ForeignId {
                alias: name("billing"),
                id: opaque("acct-1"),
            },
        ),
        ("seen_by", r#""person-1""#, Value::User(opaque("person-1"))),
        ("urgency", r#""Low""#, variant("Low")),
        ("urgency", r#"{"Within":5}"#, holding("Within", int(5))),
        ("sizes", "[3,1,2]", Value::List(vec![int(3), int(1), int(2)])),
        (
            "maybe_sizes",
            r#"[{"Some":1},"None",{"Some":2}]"#,
            Value::List(vec![some(int(1)), none(), some(int(2))]),
        ),
        (
            "labels",
            r#"["b","a"]"#,
            Value::Set(BTreeSet::from([text("a"), text("b")]).into()),
        ),
        (
            "weights",
            r#"[["a",1],["b",2]]"#,
            Value::Map(BTreeMap::from([(text("a"), int(1)), (text("b"), int(2))]).into()),
        ),
        ("place", r#"{"shelf":"top","slot":{"Some":2}}"#, shelf(some(int(2)))),
        ("place", r#"{"slot":"None","shelf":"top"}"#, shelf(none())),
        ("due", "1700000000000", time(1_700_000_000_000)),
        ("wait", "5", Value::Milliseconds(Int::from_i128(5))),
        ("done", "true", Value::Bool(true)),
        ("total", r#""123456789012345678901234567890""#, big),
    ]
}

/// What the commit that first wrote this note holds.
fn held_by(world: &mut World<SampleNode>, actors: &str, id: &str) -> Result<BTreeMap<Name, Value>, Stop> {
    let log = world.log_of(&format!("{actors}{NOTE}-{id}"))?;
    let first = log.first().and_then(|commit| commit.written.first());
    let written = first.ok_or_else(|| format!("no commit holds the note {id}"))?;
    Ok(written.fields.clone())
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;

    // An option left out is None, and each other key is what the app declares it to be.
    let path = move_path(&app, NOTE, "left-out", "write");
    let body = body_with("says", r#""nothing said""#);
    let request = world.post(&path, Some(&ann), &body);
    let answer = world.http(&request)?;
    goes(&answer, "a write that leaves its options out")?;
    let actors = actors_in(&answer, "Note-left-out")?;
    let fields = held_by(world, &actors, "left-out")?;
    for key in ["aside", "count", "also_tag"] {
        if fields.get(&name(key)) != Some(&none()) {
            return Err(format!("{key}, left out, holds {:?}", fields.get(&name(key))).into());
        }
    }

    // Each form, as a first move of its own, reads as the value of its key's type.
    for (at, (key, form, wanted)) in cases().into_iter().enumerate() {
        let id = format!("case-{at}");
        let request = world.post(&move_path(&app, NOTE, &id, "write"), Some(&ann), &body_with(key, form));
        let answer = world.http(&request)?;
        goes(&answer, &format!("{key} given as {form}"))?;
        let fields = held_by(world, &actors, &id)?;
        if fields.get(&name(key)) != Some(&wanted) {
            return Err(format!(
                "{key} given as {form} holds {:?}, and should hold {wanted:?}: {}",
                fields.get(&name(key)),
                shown(&answer)
            )
            .into());
        }
    }

    // A later move's option is its own: said, then said to be None, then left out.
    let amend = move_path(&app, NOTE, "left-out", "amend");
    for (body, wanted) in [
        (r#"{"aside":{"Some":"a word"}}"#, some(text("a word"))),
        (r#"{"aside":"None"}"#, some(text("None"))),
        (r#"{"aside":{"Some":"another"}}"#, some(text("another"))),
        ("{}", none()),
    ] {
        let request = world.post(&amend, Some(&ann), body);
        goes(&world.http(&request)?, &format!("an amend of {body}"))?;
        let commits = world.log_of(&format!("{actors}Note-left-out"))?;
        let last = commits.last().ok_or("the amended note has no commits")?;
        let held = last
            .written
            .first()
            .and_then(|written| written.fields.get(&name("aside")));
        if held != Some(&wanted) {
            return Err(format!("an amend of {body} left {held:?}, and should leave {wanted:?}").into());
        }
    }

    // The same, under the seed's faults, each sent twice under one key. Every row is held to its types as it lands.
    let mut work = Vec::new();
    for at in 0..WORK {
        let form = format!(r#"{{"Some":{at}}}"#);
        let request = world.post(
            &move_path(&app, NOTE, &format!("w{at}"), "write"),
            Some(&ann),
            &body_with("count", &form),
        );
        work.push(Work::good(&request));
        work.push(Work::good(&request));
    }
    let requests: Vec<_> = work.iter().map(|one| one.request.clone()).collect();
    world.under_faults(work)?;
    for request in &requests {
        goes(
            &world.http_until_told(request)?,
            "a write again, once the faults are over",
        )?;
    }
    for at in 0..WORK {
        let id = format!("w{at}");
        let held = held_by(world, &actors, &id)?.get(&name("count")).cloned();
        let wanted = some(int(i128::from(at)));
        if held.as_ref() != Some(&wanted) {
            return Err(format!("{id} under the seed's faults holds {held:?}, and should hold {wanted:?}").into());
        }
    }
    if world.shell.commits_read == 0 {
        return Err("no commit of the run was held to its types".into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
