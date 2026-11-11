//! Known failing, so it declares no covers line: held for Sesh against decision 103, a lead's ruling.
//! fact = "a bare value for an option is refused, as S-IR-06's table has it"
//!
//! What a_wrong_value_moves_nothing held before 85240fa0f (history row 35), on today's code.
//!
//! A value that is not of its key's declared type is refused with a reason naming the key, and changes nothing. That
//! covers a bare value for an option, whose form says which variant it is, a bare value of another type than an option
//! holds, or nested where only the stated form reads, a variant its sum does not have or with a payload it does not
//! take, a null, a record's undeclared or missing field, a set or map with a repeat, a number for a field that keeps a
//! text form, and a key the kernel gives or the action does not declare. A record they tried for is still absent when a
//! good move comes to make it, under no fault and under the seed's.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, move_path, number, ran, refused,
    refused_on_key, sample_bundle, shown,
};
use crate::Ending;

const ANN: &str = "subject-ann-8888";
const NOTE: &str = "Note";
/// What a refused value says, which no answer and no row may ever hold.
const NEVER: &str = "never_a_value";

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

/// One key's wrong form, and why its action's schema refuses it.
const WRONG: &[(&str, &str, &str)] = &[
    ("says", "5", "WrongType"),
    ("says", "true", "WrongType"),
    ("says", r#"["never_a_value"]"#, "WrongType"),
    ("says", r#"{"never_a_value":1}"#, "WrongType"),
    // A bare value is no form of an option, and neither is either variant's name for what it can't hold.
    ("aside", r#""never_a_value""#, "WrongType"),
    ("aside", "5", "WrongType"),
    ("aside", "{}", "WrongType"),
    ("aside", r#""Some""#, "WrongType"),
    ("count", r#""Some""#, "WrongType"),
    ("aside", r#"{"None":"never_a_value"}"#, "WrongType"),
    ("aside", r#"{"Some":5}"#, "WrongType"),
    (
        "aside",
        r#"{"Some":"never_a_value","None":"never_a_value"}"#,
        "WrongType",
    ),
    ("count", "7", "WrongType"),
    ("count", r#""7""#, "WrongType"),
    ("count", r#"{"Some":"7"}"#, "WrongType"),
    // Ids are text, and nothing else names one.
    ("tag", "5", "WrongType"),
    ("tag", r#"{"Some":"t1"}"#, "WrongType"),
    ("also_tag", r#""t1""#, "WrongType"),
    ("also_tag", "5", "WrongType"),
    ("billed_to", "5", "WrongType"),
    ("seen_by", "5", "WrongType"),
    // A sum takes only its own variants, each as it is declared.
    ("urgency", r#""Within""#, "WrongType"),
    ("urgency", r#"{"Low":1}"#, "WrongType"),
    ("urgency", r#""High""#, "WrongType"),
    ("urgency", r#"{"Within":"5"}"#, "WrongType"),
    ("urgency", "5", "WrongType"),
    // A list is of its one type, and a set and a map hold nothing twice.
    ("sizes", "5", "WrongType"),
    ("sizes", r#"["never_a_value"]"#, "WrongType"),
    ("sizes", r#"[1,"never_a_value"]"#, "WrongType"),
    ("maybe_sizes", "[1]", "WrongType"),
    ("labels", r#"["a","a"]"#, "WrongType"),
    ("labels", r#""a""#, "WrongType"),
    ("weights", r#"{"a":1}"#, "WrongType"),
    ("weights", r#"[["a",1],["a",2]]"#, "WrongType"),
    ("weights", r#"[["a"]]"#, "WrongType"),
    ("weights", r#"[["a",1,2]]"#, "WrongType"),
    // A record has exactly its fields, an option among them, since only a move's own keys may be left out.
    ("place", r#"{"shelf":"top"}"#, "WrongType"),
    ("place", r#"{"shelf":"top","slot":2}"#, "WrongType"),
    (
        "place",
        r#"{"shelf":"top","slot":"None","never_a_value":1}"#,
        "WrongType",
    ),
    ("place", r#"{"shelf":5,"slot":"None"}"#, "WrongType"),
    ("place", r#""top""#, "WrongType"),
    ("due", r#""soon""#, "WrongType"),
    ("wait", "-1", "WrongType"),
    ("wait", r#""5""#, "WrongType"),
    ("done", r#""true""#, "WrongType"),
    ("done", "1", "WrongType"),
    // A field that keeps a text form is its digits, and only them.
    ("total", "5", "WrongType"),
    ("total", r#""never_a_value""#, "WrongType"),
    // What the kernel gives, and what the action does not declare, are no caller's to say.
    ("at", "5", "ServerDerived"),
    ("no_such_key", "5", "Undeclared"),
    ("phase", r#""Closed""#, "Undeclared"),
];

/// What no JSON this reads can mean, and what no type's form is, which go no further than the route.
const NOT_JSON: &[&str] = &[
    r#"{"says":null}"#,
    r#"{"aside":null}"#,
    r#"{"aside":{"Some":null}}"#,
    r#"{"says":"a","says":"b"}"#,
    r#"{"due":1.5}"#,
    "[1,2]",
    "5",
    "{",
];

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world
        .shell
        .never_kept
        .extend([ann.clone(), ANN.to_owned(), NEVER.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;

    // A good move, so what the wrong ones change has something to change.
    let good = world.post(
        &move_path(&app, NOTE, "good", "write"),
        Some(&ann),
        &body_with("says", r#""good""#),
    );
    let answer = world.http(&good)?;
    goes(&answer, "a write with every key of its type")?;
    let actors = actors_in(&answer, "Note-good")?;
    let tried = format!("{actors}Note-tried");

    for (key, form, reason) in WRONG {
        let path = move_path(&app, NOTE, "tried", "write");
        let request = world.post(&path, Some(&ann), &body_with(key, form));
        let what = format!("{key} given as {form}");
        refused_on_key(&world.http(&request)?, key, reason, &what)?;
        let left = world.log_of(&tried)?.len();
        if left != 0 {
            return Err(format!("{what} left {left} commits").into());
        }
    }
    for body in NOT_JSON {
        let request = world.post(&move_path(&app, NOTE, "tried", "write"), Some(&ann), body);
        refused(&world.http(&request)?, "malformed_body", &format!("a body of {body}"))?;
    }

    // What they tried for is still absent: its first move is the first thing in its log.
    let first = world.post(
        &move_path(&app, NOTE, "tried", "write"),
        Some(&ann),
        &body_with("says", r#""good""#),
    );
    let answer = world.http(&first)?;
    goes(&answer, "the first good move on what they tried for")?;
    if number(&answer, "position") != Some(0) {
        return Err(format!("what they tried for already had a log: {}", shown(&answer)).into());
    }

    // The same, under the seed's faults. A wrong one never goes through, and a row never holds what it said.
    let mut work = Vec::new();
    for (at, (key, form, _)) in WRONG.iter().enumerate() {
        let path = move_path(&app, NOTE, &format!("x{at}"), "write");
        let wrong = world.post(&path, Some(&ann), &body_with(key, form));
        work.push(Work::never(&wrong));
        if at % 8 == 0 {
            let path = move_path(&app, NOTE, &format!("w{at}"), "write");
            let right = world.post(&path, Some(&ann), &body_with("says", r#""good""#));
            work.push(Work::good(&right));
        }
    }
    world.under_faults(work)?;
    for (at, (key, form, _)) in WRONG.iter().enumerate() {
        let left = world.log_of(&format!("{actors}Note-x{at}"))?.len();
        if left != 0 {
            return Err(format!("{key} given as {form}, under the seed's faults, left {left} commits").into());
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
