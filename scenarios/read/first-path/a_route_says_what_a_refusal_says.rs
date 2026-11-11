//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! What a refused caller reads reaches it through the production API: a refused move answers with its typed code, what
//! refused it, what would pass, how to ask and words made from those. Where asking helps, the route for it is there: an
//! ask names what it wants and its record, one decision waits on it however many times it asks, under its own keys, and
//! an ask is held to the same tenant and the same kinds of caller as any other request. Under the seed's faults an ask
//! keeps hearing its one decision.
use super::world::{
    Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, goes, notes_bundle, number, ran, refused, said,
};
use crate::Ending;
use temper_api::ApiAnswer;

const ANN: &str = "subject-ann-7777";
const BEA: &str = "subject-bea-8888";
/// What a note says, which no answer does.
const SAYS: &str = "note-text-a-refusal-never-holds";
const ASKS_UNDER_FAULTS: u64 = 12;

fn move_path(app: &str, id: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{NOTE_SET}('{id}')/App.{action}")
}

fn write_of(says: &str) -> String {
    format!(r#"{{"says":"{says}"}}"#)
}

fn body_of(answer: &ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// Holds this answer to its code, and to these words among what it says.
fn says(answer: &ApiAnswer, code: &str, wanted: &[&str], what: &str) -> Result<(), Stop> {
    refused(answer, code, what)?;
    let body = body_of(answer);
    for field in ["\"refused_by\":", "\"would_pass\":", "\"how_to_ask\":", "\"words\":"] {
        if !body.contains(field) {
            return Err(format!("{what} should say {field} and says {body}").into());
        }
    }
    match wanted.iter().find(|one| !body.contains(*one)) {
        Some(missing) => Err(format!("{what} should say {missing} and says {body}").into()),
        None => Ok(()),
    }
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
    world.shell.never_answered.push(SAYS.to_owned());

    let app = world.app_by(&ann, "notes")?;
    let proposal = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &notes_bundle());
    goes(&world.http(&proposal)?, "the owner's proposal")?;
    let write = world.post(&move_path(&app, "n1", "write"), Some(&ann), &write_of(SAYS));
    goes(&world.http(&write)?, "a first move")?;
    let close = world.post(&move_path(&app, "n1", "close"), Some(&ann), "{}");
    goes(&world.http(&close)?, "closing a note")?;

    // Each of these has a code, and fields saying what would pass.
    let amend = world.post(&move_path(&app, "n1", "amend"), Some(&ann), &write_of(SAYS));
    says(
        &world.http(&amend)?,
        "wrong_status",
        &["\"statuses\":[\"Open\"]", "\"no_decision_helps\""],
        "a move from a status its action does not start from",
    )?;
    let absent = world.post(&move_path(&app, "absent", "amend"), Some(&ann), &write_of(SAYS));
    says(
        &world.http(&absent)?,
        "no_such_record",
        &["\"a_record_that_exists\""],
        "a move on a record that is not there",
    )?;
    let again = world.post(&move_path(&app, "n1", "write"), Some(&ann), &write_of(SAYS));
    says(
        &world.http(&again)?,
        "record_exists",
        &["\"an_absent_record\""],
        "a first move on a record that is there",
    )?;
    let undeclared = world.post(&move_path(&app, "n1", "nothing"), Some(&ann), "{}");
    says(
        &world.http(&undeclared)?,
        "undeclared_action",
        &["\"nothing\""],
        "a move of an action the app does not declare",
    )?;
    let wrong = world.post(&move_path(&app, "n2", "write"), Some(&ann), r#"{"said":"x"}"#);
    says(
        &world.http(&wrong)?,
        "bad_input",
        &["\"input_its_schema_takes\"", "\"said\""],
        "a move whose input its schema does not take",
    )?;

    // An ask files one decision, whatever key it comes under.
    let asks = format!("/apps/{app}/decisions");
    let ask = r#"{"action":"amend","record":"n1"}"#;
    let first = world.post(&asks, Some(&ann), ask);
    let answer = world.http(&first)?;
    goes(&answer, "an ask")?;
    let decision = number(&answer, "decision").ok_or("an ask's answer names no decision")?;
    let second = world.post(&asks, Some(&ann), ask);
    let answer = world.http(&second)?;
    goes(&answer, "the same ask again")?;
    if number(&answer, "decision") != Some(decision) {
        return Err(format!("the same ask should hear {decision}, and heard {}", body_of(&answer)).into());
    }
    let of_a_read = world.post(&asks, Some(&ann), &format!(r#"{{"read":"{NOTE_SET}","record":"n1"}}"#));
    let answer = world.http(&of_a_read)?;
    goes(&answer, "an ask about a read")?;
    if number(&answer, "decision") == Some(decision) || number(&answer, "decision").is_none() {
        return Err(format!(
            "another ask should hear another decision, and heard {}",
            body_of(&answer)
        )
        .into());
    }

    // What is no ask, and who may not make one.
    for malformed in [
        r#"{"action":"amend"}"#,
        r#"{"record":"n1"}"#,
        r#"{"action":"amend","read":"Note","record":"n1"}"#,
        r#"{"action":"not a name","record":"n1"}"#,
        r#"{"action":"amend","record":"n1","extra":"x"}"#,
    ] {
        let request = world.post(&asks, Some(&ann), malformed);
        refused(&world.http(&request)?, "malformed_body", malformed)?;
    }
    for (credential, code, who) in [
        (&bea, "no_such", "another tenant's person"),
        (&platform, "not_allowed", "the platform"),
    ] {
        let request = world.post(&asks, Some(credential), ask);
        refused(&world.http(&request)?, code, &format!("an ask from {who}"))?;
    }
    if said(&world.http(&first)?, "decision").is_some() {
        return Err("a decision's id is a number".into());
    }

    let mut work = Vec::new();
    for _ in 0..ASKS_UNDER_FAULTS {
        let request = world.post(&asks, Some(&ann), ask);
        work.push(Work {
            request,
            expect: Expect::GoodCredential,
        });
    }
    world.under_faults(work)?;
    let last = world.post(&asks, Some(&ann), ask);
    let answer = world.http(&last)?;
    goes(&answer, "an ask after the seed's faults")?;
    if number(&answer, "decision") != Some(decision) {
        return Err(format!(
            "the same ask should still hear {decision}, and heard {}",
            body_of(&answer)
        )
        .into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
