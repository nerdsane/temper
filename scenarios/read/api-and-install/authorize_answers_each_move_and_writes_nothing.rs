//! covers = ["S-READ-03"]
//! route = "dst"
//!
//! `POST /api/authorize` answers one per asked move, in order, each from the move's own check at a position it names or, for
//! an absent id, from the initial action's check. It is read-only, and a caller may ask only about itself, so what it hears
//! is what its own move would. Asked too much it says so, and another tenant reaches nothing of the app.
use super::world::{Cast, Stop, World, at, goes, json_of, ran, refused, shown, text_at, work_under_faults};
use crate::Ending;
use temper_ir::json::Json;

fn asked(app: &str, moves: &[(&str, &str, &str, &str)]) -> String {
    let rows: Vec<String> = moves
        .iter()
        .map(|(set, id, action, input)| format!(r#"{{"set":"{set}","id":"{id}","action":"{action}","input":{input}}}"#))
        .collect();
    format!(r#"{{"app":"{app}","moves":[{}]}}"#, rows.join(","))
}

fn answers(answer: &temper_api::ApiAnswer) -> Result<Vec<Json>, Stop> {
    let json = json_of(answer).ok_or_else(|| format!("no JSON in {}", shown(answer)))?;
    match at(&json, "answers") {
        Some(Json::Array(answers)) => Ok(answers.clone()),
        _ => Err(format!("no answers in {}", shown(answer)).into()),
    }
}

fn allowed(one: &Json) -> Option<bool> {
    match at(one, "allowed") {
        Some(Json::Bool(said)) => Some(*said),
        _ => None,
    }
}

fn script_asks(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let make = r#"{"label":"a","kind":"Box","weight":1}"#;
    let note = r#"{"note":"n"}"#;
    let path = cast.path("/tdata/Parcel('here')/App.make");
    let request = world.post(&path, Some(&cast.ann), make);
    goes(&world.http(&request)?, "a parcel to ask about")?;
    let before = world.commits_of_app(&cast.app);
    let body = asked(
        &cast.app,
        &[
            ("Parcel", "here", "send", note),
            ("Parcel", "here", "make", make),
            ("Parcel", "absent", "make", make),
            ("Parcel", "absent", "send", note),
            ("Parcel", "here", "nope", "{}"),
            ("Parcel", "here", "send", r#"{"bogus":1}"#),
        ],
    );
    let mut request = world.post("/api/authorize", Some(&cast.ann), &body);
    request
        .headers
        .retain(|(name, _)| !name.eq_ignore_ascii_case("idempotency-key"));
    let answer = world.http(&request)?;
    goes(&answer, "an ask about six moves")?;
    let told = answers(&answer)?;
    let expected = [true, false, true, false, false, false];
    if told.len() != expected.len() {
        return Err(format!("one answer per move, and got {}", shown(&answer)).into());
    }
    for (index, (one, want)) in told.iter().zip(expected).enumerate() {
        if allowed(one) != Some(want) {
            return Err(format!("move {index} should say allowed {want}, and said {one:?}").into());
        }
        // A position only where its log has one: "here" has, and "absent" has none.
        let on_here = index != 2 && index != 3;
        let position = at(one, "position");
        if on_here && !matches!(position, Some(Json::Number(_))) {
            return Err(format!("move {index} should name its position, and said {one:?}").into());
        }
        if !on_here && !matches!(position, Some(Json::Null)) {
            return Err(format!("an absent id has no position, and move {index} said {one:?}").into());
        }
    }
    let after = world.commits_of_app(&cast.app);
    if after != before {
        return Err(format!("an ask wrote something: {before} commits became {after}").into());
    }
    if text_at(&answer, "caller").is_none() {
        return Err(format!("an answer should name who it was about: {}", shown(&answer)).into());
    }
    // It asked about itself, whoever it names: the same ask as another person is that person's.
    let cara = world.post("/api/authorize", Some(&cast.cara), &body);
    let hers = world.http(&cara)?;
    goes(&hers, "another person's ask")?;
    if text_at(&hers, "caller") == text_at(&answer, "caller") {
        return Err("two people should be told apart".into());
    }
    let too_many = vec![("Parcel", "here", "send", note); 65];
    let body = asked(&cast.app, &too_many);
    let request = world.post("/api/authorize", Some(&cast.ann), &body);
    refused(&world.http(&request)?, "too_many_moves", "an ask about too many moves")?;
    let body = asked(&cast.app, &[("Parcel", "here", "send", note)]);
    let request = world.post("/api/authorize", Some(&cast.bea), &body);
    refused(&world.http(&request)?, "no_such", "another tenant's ask")?;
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    world.deploy(&cast)?;
    script_asks(world, &cast)?;
    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
