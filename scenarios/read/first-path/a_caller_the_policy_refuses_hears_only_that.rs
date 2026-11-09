//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! Sesh, decision 99: policy decides first, so a refused caller hears only what the policy says. Through the production
//! API, real platform logs and the record's real actor, an agent no statement of a public sample lets do anything hears
//! one answer of a note, status and body, at every stage of its life: not there yet, open, written over and over, and
//! closed. A read, a first move, a move, and `POST /api/authorize` asked of each say no more than that it may not,
//! never `no_such_record`, `record_exists` or `wrong_status`, and never where a log has got to. A person, whom a statement
//! lets, hears each of those. It holds after the seed's faults too.
use std::collections::BTreeMap;

use super::world::{Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, goes, notes_bundle, ran, refused};
use crate::Ending;
use temper_api::{ApiAnswer, ApiRequest};
use temper_sim::Schedule;

const ANN: &str = "subject-ann-6666";
/// What a note says, which no answer does.
const SAYS: &str = "note-text-a-refused-caller-never-hears";
const THE_NOTE: &str = "n1";
const ASKS_UNDER_FAULTS: usize = 12;

fn get(path: &str, credential: &str) -> ApiRequest {
    ApiRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        body: Vec::new(),
    }
}

fn says() -> String {
    format!(r#"{{"says":"{SAYS}"}}"#)
}

/// One who may do nothing, what it asks, and what it first heard of each.
struct Refused {
    credential: String,
    app: String,
    heard: BTreeMap<String, (u16, Vec<u8>)>,
}

impl Refused {
    fn requests(&self, world: &mut World) -> Vec<(String, ApiRequest)> {
        let app = &self.app;
        let credential = self.credential.as_str();
        let note = format!("/apps/{app}/tdata/{NOTE_SET}('{THE_NOTE}')");
        let mut asked = vec![("a read".to_owned(), get(&note, credential))];
        for (action, body) in [("write", says()), ("amend", says()), ("close", "{}".to_owned())] {
            let request = world.post(&format!("{note}/App.{action}"), Some(credential), &body);
            asked.push((format!("{action} as a write"), request));
            let body = format!(
                r#"{{"app":"{app}","moves":[{{"set":"{NOTE_SET}","id":"{THE_NOTE}","action":"{action}","input":{body}}}]}}"#
            );
            let mut request = world.post("/api/authorize", Some(credential), &body);
            request
                .headers
                .retain(|(name, _)| !name.eq_ignore_ascii_case("idempotency-key"));
            asked.push((format!("{action} as a question"), request));
        }
        asked
    }

    /// Each is refused, and is what it was the first time.
    fn asks_everything(&mut self, world: &mut World, stage: &str) -> Result<(), Stop> {
        for (what, request) in self.requests(world) {
            let answer = world.http(&request)?;
            let heard = (answer.status, answer.body.clone());
            let first = self.heard.entry(what.clone()).or_insert_with(|| heard.clone());
            if *first != heard {
                return Err(format!(
                    "with no permit, {what} of a note {stage} answered {} {}, and before it answered {} {}",
                    heard.0,
                    String::from_utf8_lossy(&heard.1),
                    first.0,
                    String::from_utf8_lossy(&first.1)
                )
                .into());
            }
            not_a_word_of_the_record(&answer, &what)?;
        }
        Ok(())
    }
}

fn not_a_word_of_the_record(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    let body = String::from_utf8_lossy(&answer.body);
    for word in ["no_such_record", "record_exists", "wrong_status", SAYS] {
        if body.contains(word) {
            return Err(format!("with no permit, {what} answered {word}: {body}").into());
        }
    }
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://a.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    let agent = site.signed(&Claims::of("records", ANN, now).by_program("upload-token"));
    world.shell.never_answered.push(SAYS.to_owned());
    let app = world.app_by(&ann, "notes")?;
    let proposal = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &notes_bundle());
    goes(&world.http(&proposal)?, "the owner's proposal")?;

    let note = format!("/apps/{app}/tdata/{NOTE_SET}('{THE_NOTE}')");
    let mut refused_one = Refused {
        credential: agent,
        app: app.clone(),
        heard: BTreeMap::new(),
    };
    refused_one.asks_everything(world, "not there yet")?;
    let absent = world.post(&format!("{note}/App.amend"), Some(&ann), &says());
    refused(&world.http(&absent)?, "no_such_record", "a person's move on no note")?;
    let of_nothing = get(&note, &ann);
    refused(
        &world.http(&of_nothing)?,
        "no_such_record",
        "a person's read of no note",
    )?;

    let write = world.post(&format!("{note}/App.write"), Some(&ann), &says());
    goes(&world.http(&write)?, "a first move")?;
    refused_one.asks_everything(world, "just written")?;
    let again = world.post(&format!("{note}/App.write"), Some(&ann), &says());
    refused(&world.http(&again)?, "record_exists", "a person's first move on a note")?;

    let mut rng = Schedule::stream(seed, "a_caller_the_policy_refuses_hears_only_that");
    for _ in 0..=rng.choose(4) {
        let amend = world.post(&format!("{note}/App.amend"), Some(&ann), &says());
        goes(&world.http(&amend)?, "a move")?;
    }
    refused_one.asks_everything(world, "written over")?;

    let close = world.post(&format!("{note}/App.close"), Some(&ann), "{}");
    goes(&world.http(&close)?, "closing a note")?;
    refused_one.asks_everything(world, "closed")?;
    let amend = world.post(&format!("{note}/App.amend"), Some(&ann), &says());
    refused(&world.http(&amend)?, "wrong_status", "a person's move on a closed note")?;

    let mut work = Vec::new();
    for _ in 0..ASKS_UNDER_FAULTS {
        for (_, request) in refused_one.requests(world) {
            work.push(Work {
                request,
                expect: Expect::GoodCredential,
            });
        }
    }
    world.under_faults(work)?;
    refused_one.asks_everything(world, "after the seed's faults")
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
