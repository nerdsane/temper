//! An app's API description says which of its fields and inputs name a person (S-READ-03: the description is generated
//! from the admitted IR; S-AUTH-01's default: an input typed as a principal may be given as the subject). The importer
//! outside the kernel reads only `openapi.json`, and sends a person by subject (`{"subject": "<s>"}`) only into an input
//! the description says is a `User`; one that reads every string alike can't tell a person from a note, and would send a
//! person's id into text (focus-temper-v2, a Forum post).
//!
//! The run installs people.rs's cards with the seed's faults held, which then begin: a card keeps who last moved it in
//! V1 (`last_by: User`, which the import move `bring_in` takes) and who finished it here (`finished_by: Opt[User]`),
//! beside its `note: str`. A person of the tenant reads the cards' `openapi.json`, under the faults until a node answers
//! it, and once they stop if none did (`answered`). It holds the run to:
//! - `bring_in`'s request body describes `last_by` as `{"type": "string", "format": "user"}`;
//! - a card, as a read answers it, describes `last_by` and `finished_by` the same way, an optional field as what it holds;
//! - `note`, text, is described as a string with no format.
//!
//! check = "a_person_field_is_described_as_a_user"
//! covers = ["S-READ-03"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_api::json::parse;
use temper_ir::json::Json;
use temper_sim::Failure;

use crate::Ending;
use crate::client::To;
use crate::lists::failure_of;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

use super::answered;
use super::people::peopled;

/// The format a description gives a field or input typed `User`.
const USER: &str = "user";

pub fn a_person_field_is_described_as_a_user(seed: u64) -> Ending {
    let cards = match peopled() {
        Ok(cards) => cards,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("peopled", cards)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = described(&mut run).err();
    run.ended(failure)
}

fn described(run: &mut Run) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failure_of(run, "nothing tested: the run made no tenant".to_owned()));
    };
    // The cards are the app installed last, beside the storm's own (people.rs).
    let Some((_, app)) = made.apps.iter().max_by_key(|(at, _)| *at).cloned() else {
        return Err(failure_of(run, "nothing tested: the tenant made no app".to_owned()));
    };
    let path = format!("/apps/{app}/openapi.json");
    let issuer = made.issuer.clone();
    let subject = person_of(1, &made.tenant);
    let answer = answered(run, |run| {
        let (path, issuer, subject) = (path.clone(), issuer.clone(), subject.clone());
        let request = Box::new(move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
            front::get(&path, Some(&credential))
        });
        run.at_a_front(To::Any, None, request)
    })?;
    judged(run, answer.as_ref())
}

/// The description answered 200, and its person fields and inputs say `format: user` where its text says none.
fn judged(run: &Run, answer: Option<&ApiAnswer>) -> Result<(), Failure> {
    let body = answer
        .map(|answer| String::from_utf8_lossy(&answer.body).into_owned())
        .unwrap_or_default();
    let unread = |why: &str| failure_of(run, format!("the cards' description {why}: {body}"));
    let wrong = |why: String| failure_of(run, format!("the cards' description {why}"));
    let Some(answer) = answer.filter(|answer| front::done(answer)) else {
        return Err(unread("was not answered 200, under the faults or once they stopped"));
    };
    let Some(Json::Object(top)) = parse(&answer.body) else {
        return Err(unread("is no JSON object"));
    };
    let Some(Json::Object(paths)) = field(&top, "paths") else {
        return Err(wrong("holds no paths".to_owned()));
    };
    let card = paths
        .iter()
        .find(|(name, _)| name == "/tdata/Card('{id}')")
        .map(|(_, at)| at);
    let bring_in = paths
        .iter()
        .find(|(name, _)| name.starts_with("/tdata/Card('{id}')/") && name.ends_with(".bring_in"))
        .map(|(_, at)| at);
    let row = card.and_then(|at| {
        schema_properties(
            at,
            &["get", "responses", "200", "content", "application/json", "schema"],
        )
    });
    let input = bring_in
        .and_then(|at| schema_properties(at, &["post", "requestBody", "content", "application/json", "schema"]));
    let (Some(row), Some(input)) = (row, input) else {
        return Err(wrong(
            "describes no card read or no bring_in body with properties".to_owned(),
        ));
    };
    for (what, properties, name, format) in [
        ("bring_in's input", input, "last_by", Some(USER)),
        ("a card's field", row, "last_by", Some(USER)),
        ("a card's field", row, "finished_by", Some(USER)),
        ("a card's field", row, "note", None),
    ] {
        let Some(Json::Object(schema)) = field(properties, name) else {
            return Err(wrong(format!("describes no {name} in {what}")));
        };
        let typed = field(schema, "type");
        let said = match field(schema, "format") {
            Some(Json::Text(text)) => Some(text.as_str()),
            _ => None,
        };
        if typed != Some(&Json::Text("string".to_owned())) || said != format {
            return Err(wrong(format!(
                "describes {what} {name} as {schema:?}, where it should be a string with format {}",
                format.unwrap_or("none")
            )));
        }
    }
    Ok(())
}

/// The value an object holds under this name.
fn field<'a>(object: &'a [(String, Json)], name: &str) -> Option<&'a Json> {
    object.iter().find(|(key, _)| key == name).map(|(_, value)| value)
}

/// The properties of the schema at this path of objects below a path item.
fn schema_properties<'a>(item: &'a Json, below: &[&str]) -> Option<&'a [(String, Json)]> {
    let mut at = item;
    for name in below {
        let Json::Object(object) = at else { return None };
        at = field(object, name)?;
    }
    let Json::Object(schema) = at else { return None };
    match field(schema, "properties")? {
        Json::Object(properties) => Some(properties),
        _ => None,
    }
}
