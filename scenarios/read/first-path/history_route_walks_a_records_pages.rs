//! covers = ["S-READ-05"]
//! route = "dst"
//!
//! A record's history through the production API, from the route to its actor's log and back. Its owner walks its pages:
//! each names the actor and the position it was decided at, holds the moves oldest first as each left the record, says
//! where the next starts, and the first says how far back it reaches. A record no move made has no page. No credential,
//! another tenant's person and the platform reach nothing of it, and a query no route takes is refused. Once the window
//! has passed, the answer is still a page, with the edge's mark and no move in it. Under the seed's faults a good
//! credential is never told otherwise.
use super::world::{
    Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, goes, notes_bundle, number, ran, refused,
    refused_with_a_reason, said,
};
use crate::Ending;
use temper_api::{ApiAnswer, ApiRequest};
use temper_ir::limits::{HISTORY_PAGE, HISTORY_WINDOW};
use temper_sim::Step;

const ANN: &str = "subject-ann-6666";
const BEA: &str = "subject-bea-7777";
/// What each of the record's moves leaves in it, which only its own move's place on a page may say.
const SAYS: [&str; 3] = ["history-says-first", "history-says-second", "history-says-third"];
const DAY_MS: u64 = 86_400_000;

fn get(path: &str, credential: Option<&str>) -> ApiRequest {
    let headers = credential
        .map(|credential| ("Authorization".to_owned(), format!("Bearer {credential}")))
        .into_iter()
        .collect();
    ApiRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        headers,
        body: Vec::new(),
    }
}

fn text_of(answer: &ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// That this page holds these of the record's moves, in this order, and none of the others.
fn holds(answer: &ApiAnswer, wanted: &[&str], what: &str) -> Result<(), Stop> {
    let body = text_of(answer);
    let mut from = 0;
    for says in wanted {
        match body[from..].find(says) {
            Some(at) => from += at + says.len(),
            None => return Err(format!("{what} should hold {wanted:?} in that order: {body}").into()),
        }
    }
    if let Some(other) = SAYS.iter().find(|says| !wanted.contains(says) && body.contains(**says)) {
        return Err(format!("{what} holds {other}, and should hold only {wanted:?}: {body}").into());
    }
    Ok(())
}

fn says_it(answer: &ApiAnswer, form: &str, what: &str) -> Result<(), Stop> {
    let body = text_of(answer);
    if body.contains(form) {
        return Ok(());
    }
    Err(format!("{what} should say {form}: {body}").into())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let [a, b] = [world.tenant()?, world.tenant()?];
    let a_site = Issuer::drawn(seed, "https://a.example/site", 1);
    let b_site = Issuer::drawn(seed, "https://b.example/site", 1);
    world.bind(&a, &a_site, "records", Marks::PEOPLE)?;
    world.bind(&b, &b_site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = a_site.signed(&Claims::of("records", ANN, now));
    let bea = b_site.signed(&Claims::of("records", BEA, now));
    let platform = world.platform_credential();
    let app = world.app_by(&ann, "notes")?;
    let the_note = format!("/apps/{app}/tdata/{NOTE_SET}('n1')");
    let history = format!("{the_note}/$history");

    refused_with_a_reason(&world.http(&get(&history, Some(&ann)))?, "a history before any bundle")?;
    let proposal = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &notes_bundle());
    goes(&world.http(&proposal)?, "the owner's proposal")?;
    refused(
        &world.http(&get(&history, Some(&ann)))?,
        "no_such_record",
        "a history of a record no move made",
    )?;

    let mut positions = Vec::new();
    for (says, action) in SAYS.iter().zip(["write", "amend", "amend"]) {
        let path = format!("{the_note}/App.{action}");
        let moved = world.post(&path, Some(&ann), &format!(r#"{{"says":"{says}"}}"#));
        let moved = world.http(&moved)?;
        goes(&moved, "a move of the record")?;
        positions.push(number(&moved, "position"));
    }
    let [oldest, second, last] = positions.as_slice() else {
        return Err("three moves left no three positions".into());
    };

    let first = world.http(&get(&format!("{history}?$top=2"), Some(&ann)))?;
    goes(&first, "the owner's first page")?;
    holds(&first, &SAYS[..2], "the first page")?;
    if number(&first, "position") != *last {
        return Err(format!("the first page should be decided at {last:?}: {}", text_of(&first)).into());
    }
    if said(&first, "actor").is_none_or(|actor| !actor.ends_with("Note-n1")) {
        return Err(format!("the first page should name its actor: {}", text_of(&first)).into());
    }
    if number(&first, "next") != *second {
        return Err(format!("the first page should leave off at {second:?}: {}", text_of(&first)).into());
    }
    if number(&first, "oldest") != *oldest {
        return Err(format!("the first page should reach back to {oldest:?}: {}", text_of(&first)).into());
    }
    says_it(&first, r#""end_of_window":false"#, "a page away from the window's edge")?;

    let Some(next) = number(&first, "next") else {
        return Err("the first page leaves no cursor".into());
    };
    let rest = world.http(&get(&format!("{history}?$top=2&$skiptoken={next}"), Some(&ann)))?;
    goes(&rest, "the owner's next page")?;
    holds(&rest, &SAYS[2..], "the next page")?;
    says_it(&rest, r#""next":null"#, "a page that reached the last move")?;
    says_it(&rest, r#""reach":null"#, "a page that isn't the first")?;

    for (credential, who) in [
        (None, "no credential"),
        (Some(&bea), "another tenant's person"),
        (Some(&platform), "the platform"),
    ] {
        let answer = world.http(&get(&history, credential.map(String::as_str)))?;
        refused_with_a_reason(&answer, &format!("a history for {who}"))?;
        holds(&answer, &[], &format!("a history for {who}"))?;
    }
    let with_a_body = ApiRequest {
        body: b"{}".to_vec(),
        ..get(&history, Some(&ann))
    };
    refused_with_a_reason(&world.http(&with_a_body)?, "a history with a body")?;
    let past_the_limit = format!("$top={}", HISTORY_PAGE.value().0 + 1);
    for query in [
        "$select=says",
        "most=2",
        "$top=0",
        "$top=two",
        past_the_limit.as_str(),
        "$top=1&$top=2",
        "$skiptoken=two",
        "$skiptoken=1&$skiptoken=2",
        "$top",
    ] {
        let path = format!("{history}?{query}");
        refused_with_a_reason(
            &world.http(&get(&path, Some(&ann)))?,
            &format!("a history with {query}"),
        )?;
    }

    let later = Work {
        request: get(&history, Some(&ann)),
        expect: Expect::GoodCredential,
    };
    world.under_faults(vec![later.clone(), later.clone(), later])?;

    world
        .sim
        .apply(Step::Advance(HISTORY_WINDOW.value().0 + DAY_MS), &mut world.shell)?;
    world.sim.quiet(&mut world.shell)?;
    let ann = a_site.signed(&Claims::of("records", ANN, world.now_ms()));
    let gone = world.http(&get(&history, Some(&ann)))?;
    goes(&gone, "a history every move of which has gone past the window")?;
    holds(&gone, &[], "a page past the window")?;
    says_it(&gone, r#""moves":[]"#, "a page past the window")?;
    says_it(&gone, r#""end_of_window":true"#, "a page past the window")?;
    says_it(&gone, r#""oldest":null"#, "a page past the window")
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
