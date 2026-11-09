//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! A program's id that is no text makes no person. Under a binding that signs people in, a credential its issuer signed
//! whose `client_id` is a number, null, true, a list or an object is no credential: it is refused as malformed, and it
//! never moves as the person whose subject it names, under the seed's faults either. The same credential with its id as
//! text is a program, which the policy stops where only a person may go, and with no `client_id` at all it is that
//! person, who still may.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, move_path, ran, refused,
    sample_bundle,
};
use crate::Ending;

const ANN: &str = "subject-ann-5656";
const NOTE: &str = "Note";
const AUDIENCE: &str = "records";
const NOTE_ID: &str = "n1";

const WRITE: &str = r#"{"says":"a note","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{"shelf":"s","slot":"None"},"due":0,"wait":0,"done":false,"total":"0"}"#;
/// A move of the note that only a person may make.
const AMEND: &str = r#"{"aside":"amended"}"#;

/// A `client_id` as JSON, each no text.
const NO_TEXT: [&str; 5] = ["7", "null", "true", r#"["a-program"]"#, r#"{"id":"a-program"}"#];

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, AUDIENCE, &[SIGNS_PEOPLE])?;

    let now = world.now_ms();
    let ann = site.signed(&Claims::of(AUDIENCE, ANN, now));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;
    let write = world.post(&move_path(&app, NOTE, NOTE_ID, "write"), Some(&ann), WRITE);
    let answer = world.http(&write)?;
    goes(&answer, "a person's first move")?;
    let note = format!("{}Note-{NOTE_ID}", actors_in(&answer, &format!("Note-{NOTE_ID}"))?);
    let amend_path = move_path(&app, NOTE, NOTE_ID, "amend");

    // A program by an id that is text is stopped by the policy, where only a person may go.
    let program = site.signed(&Claims::of(AUDIENCE, ANN, now).by_program("a-program"));
    let request = world.post(&amend_path, Some(&program), AMEND);
    refused(&world.http(&request)?, "not_allowed", "a program's amend")?;

    // An id that is no text is no credential, whoever's subject it names.
    let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, site.kid);
    let exp = now / 1_000 + 3_600;
    let mut work = vec![];
    for id in NO_TEXT {
        let payload = format!(
            r#"{{"iss":"{}","aud":"{AUDIENCE}","sub":"{ANN}","exp":{exp},"client_id":{id}}}"#,
            site.name
        );
        let credential = site.signed_as_given(&header, &payload);
        let request = world.post(&amend_path, Some(&credential), AMEND);
        refused(
            &world.http(&request)?,
            "malformed",
            &format!("an amend under a client_id of {id}"),
        )?;
        work.push(Work::never(&request));
    }

    // Under the seed's faults, none of them amends the note.
    world.under_faults(work)?;
    let amends = world
        .log_of(&note)?
        .iter()
        .filter(|commit| commit.action.as_str() == "amend")
        .count();
    if amends != 0 {
        return Err(format!("credentials that were none amended the note {amends} times").into());
    }

    // Ann in person still may, so what stopped the rest is what they presented.
    let by_ann = world.post(&amend_path, Some(&ann), AMEND);
    goes(&world.http(&by_ann)?, "ann's own amend")?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
