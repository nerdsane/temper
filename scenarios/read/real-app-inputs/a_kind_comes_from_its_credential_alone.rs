//! covers = ["S-AUTH-08"]
//! route = "dst"
//!
//! A caller's kind comes from its verified credential and its binding's list, and from nothing else it wrote: not a
//! header, not a key of its body, not a path, not a program's id or a subject that spells a kind, not a claim its own
//! binding doesn't list however near, not a claim in a credential its issuer didn't sign, and not a claim a second time
//! over. A person has no kind, whatever their credential says.
use super::world::{
    AGENT_KIND_CLAIM, AGENT_KINDS, Claims, HELPER, Issuer, REVIEWER, SIGNS_PEOPLE, SampleNode, Stop, Work, World,
    actors_in, base64url_of, goes, move_path, name, ran, refused, refused_on_key, sample_bundle, text, with_header,
};
use crate::Ending;
use temper_api::ApiRequest;
use temper_ir::kinds::principal::CallerKind;

const ANN: &str = "subject-ann-1212";
const NOTE: &str = "Note";
const AUDIENCE: &str = "records";
const NOTE_ID: &str = "n1";

const WRITE: &str = r#"{"says":"a note","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{"shelf":"s","slot":"None"},"due":0,"wait":0,"done":false,"total":"0"}"#;

/// Spelled near what the list holds, and none of them it.
const NEAR: [&str; 4] = ["Reviewer", "REVIEWER", " reviewer", "reviewer "];
/// Headers a caller could write a kind in.
const HEADERS: [&str; 4] = ["X-Agent-Kind", "Agent-Kind", "X-Temper-Agent-Kind", "agent_kind"];

fn header_of(signed_by: &Issuer) -> String {
    format!(r#"{{"alg":"ES256","kid":"{}"}}"#, signed_by.kid)
}

/// A review by this, which only a reviewer's verified credential may make, never goes.
fn review_stopped(world: &mut World<SampleNode>, request: &ApiRequest, what: &str) -> Result<(), Stop> {
    let answer = world.http(request)?;
    refused(&answer, "not_allowed", what)
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    let other_site = Issuer::drawn(seed, "https://t.example/other", 1);
    world.shell.kinds_listed = [REVIEWER, HELPER].map(str::to_owned).to_vec();
    let lists_reviewer = format!(r#"["{REVIEWER}"]"#);
    let lists_helper = format!(r#"["{HELPER}"]"#);
    world.bind(&tenant, &site, AUDIENCE, &[SIGNS_PEOPLE, (AGENT_KINDS, &lists_helper)])?;
    world.bind(
        &tenant,
        &other_site,
        AUDIENCE,
        &[SIGNS_PEOPLE, (AGENT_KINDS, &lists_reviewer)],
    )?;

    let now = world.now_ms();
    let ann = site.signed(&Claims::of(AUDIENCE, ANN, now));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;
    let write = world.post(&move_path(&app, NOTE, NOTE_ID, "write"), Some(&ann), WRITE);
    let answer = world.http(&write)?;
    goes(&answer, "a person's first move")?;
    let note = format!("{}Note-{NOTE_ID}", actors_in(&answer, &format!("Note-{NOTE_ID}"))?);
    let review_path = move_path(&app, NOTE, NOTE_ID, "review");

    // A program of no kind, whatever else it writes.
    let plain = site.signed(&Claims::of(AUDIENCE, ANN, now).by_program("a-program"));
    let plain_review = world.post(&review_path, Some(&plain), "{}");
    review_stopped(world, &plain_review, "a program of no kind")?;
    for header in HEADERS {
        let request = with_header(world.post(&review_path, Some(&plain), "{}"), header, REVIEWER);
        review_stopped(
            world,
            &request,
            &format!("a program of no kind, with {header}: {REVIEWER}"),
        )?;
    }
    let in_the_body = world.post(&review_path, Some(&plain), &format!(r#"{{"agent_kind":"{REVIEWER}"}}"#));
    refused_on_key(
        &world.http(&in_the_body)?,
        "agent_kind",
        "Undeclared",
        "a kind in the body of a move that takes no key",
    )?;

    // A key the action does declare, named like the kind, is what it says and no authority.
    let told = world.post(
        &move_path(&app, NOTE, NOTE_ID, "told"),
        Some(&plain),
        &format!(r#"{{"agent_kind":"{REVIEWER}"}}"#),
    );
    goes(&world.http(&told)?, "a program telling a note a kind")?;
    let commits = world.log_of(&note)?;
    let commit = commits
        .iter()
        .find(|commit| commit.action.as_str() == "told")
        .ok_or("what a program told a note left no commit")?;
    if commit.principal.agent_kind().is_some() {
        return Err(format!("a key of a move's input gave {:?} a kind", commit.principal).into());
    }
    let said = commit
        .written
        .first()
        .and_then(|written| written.fields.get(&name("said_kind")));
    if said != Some(&text(REVIEWER)) {
        return Err(format!("a key the action declares left {said:?}").into());
    }
    let plain_again = world.post(&review_path, Some(&plain), "{}");
    review_stopped(world, &plain_again, "a program, once it told a note")?;

    // A program or a subject spelled like the kind is neither.
    let id_like_it = site.signed(&Claims::of(AUDIENCE, ANN, now).by_program(REVIEWER));
    let by_id_like_it = world.post(&review_path, Some(&id_like_it), "{}");
    review_stopped(world, &by_id_like_it, "a program whose id spells the kind")?;
    let subject_like_it = site.signed(&Claims::of(AUDIENCE, REVIEWER, now).by_program("a-program"));
    let by_subject_like_it = world.post(&review_path, Some(&subject_like_it), "{}");
    review_stopped(world, &by_subject_like_it, "a program whose subject spells the kind")?;

    // A claim counts only on its own binding's list, however near, and whoever else lists it.
    let of_site = |kind: &str| {
        site.signed(
            &Claims::of(AUDIENCE, ANN, now)
                .by_program("a-program")
                .saying(AGENT_KIND_CLAIM, kind),
        )
    };
    let only_another_lists = of_site(REVIEWER);
    let request = world.post(&review_path, Some(&only_another_lists), "{}");
    review_stopped(world, &request, "a claim only another binding lists")?;
    for near in NEAR {
        let request = world.post(&review_path, Some(&of_site(near)), "{}");
        review_stopped(world, &request, &format!("a claim of {near:?}, near a listed kind"))?;
    }

    // The same claim under its own binding is a reviewer: all the rest stopped is what stops them, and not the door.
    let reviewer = other_site.signed(
        &Claims::of(AUDIENCE, ANN, now)
            .by_program("a-program")
            .saying(AGENT_KIND_CLAIM, REVIEWER),
    );
    let request = world.post(&review_path, Some(&reviewer), "{}");
    goes(&world.http(&request)?, "a reviewer, by a claim its own binding lists")?;

    // What its issuer didn't sign says nothing. Its signature is over what the claim is not in, or a stranger's. Each is
    // of an issuer that lists the kind, so only the signature can stop it.
    let header = header_of(&other_site);
    let exp = now / 1_000 + 3_600;
    let payload = format!(
        r#"{{"iss":"{}","aud":"{AUDIENCE}","sub":"{ANN}","exp":{exp},"client_id":"a-program","agent_kind":"{REVIEWER}"}}"#,
        other_site.name
    );
    let by_a_stranger = Issuer::drawn(seed, &other_site.name, 2).signed_as_given(&header, &payload);
    let request = world.post(&review_path, Some(&by_a_stranger), "{}");
    refused(
        &world.http(&request)?,
        "bad_signature",
        "a claim under a stranger's key",
    )?;
    let signed = other_site.signed(&Claims::of(AUDIENCE, ANN, now).by_program("a-program"));
    let pieces: Vec<&str> = signed.split('.').collect();
    let tampered = format!("{}.{}.{}", pieces[0], base64url_of(payload.as_bytes()), pieces[2]);
    let request = world.post(&review_path, Some(&tampered), "{}");
    refused(
        &world.http(&request)?,
        "bad_signature",
        "a claim written into a signed credential",
    )?;

    // A claim that is no text is no claim, and one said twice is no credential.
    let as_a_list = format!(
        r#"{{"iss":"{}","aud":"{AUDIENCE}","sub":"{ANN}","exp":{exp},"client_id":"a-program","agent_kind":["{REVIEWER}"]}}"#,
        other_site.name
    );
    let request = world.post(
        &review_path,
        Some(&other_site.signed_as_given(&header, &as_a_list)),
        "{}",
    );
    review_stopped(world, &request, "a claim that is no text")?;
    let twice = format!(
        r#"{{"iss":"{}","aud":"{AUDIENCE}","sub":"{ANN}","exp":{exp},"client_id":"a-program","agent_kind":"other","agent_kind":"{REVIEWER}"}}"#,
        other_site.name
    );
    let request = world.post(&review_path, Some(&other_site.signed_as_given(&header, &twice)), "{}");
    refused(&world.http(&request)?, "malformed", "a claim said twice")?;

    // A person has no kind, whatever their credential claims.
    let person_claiming = other_site.signed(&Claims::of(AUDIENCE, ANN, now).saying(AGENT_KIND_CLAIM, REVIEWER));
    let request = world.post(&review_path, Some(&person_claiming), "{}");
    review_stopped(world, &request, "a person claiming a kind")?;
    let told = world.post(
        &move_path(&app, NOTE, NOTE_ID, "told"),
        Some(&person_claiming),
        r#"{"agent_kind":"nothing"}"#,
    );
    goes(
        &world.http(&told)?,
        "a person claiming a kind, on a move a person may make",
    )?;
    let commits = world.log_of(&note)?;
    let told_by_person = commits
        .iter()
        .filter(|commit| commit.action.as_str() == "told")
        .any(|commit| commit.principal.kind() == CallerKind::Person && commit.principal.agent_kind().is_none());
    if !told_by_person {
        return Err("a person claiming a kind did not move as a person of no kind".into());
    }

    // Under the seed's faults, none of what it wrote ever reviews anything. One review by a reviewer is all there is.
    let mut work = vec![];
    for header in HEADERS {
        let request = with_header(world.post(&review_path, Some(&plain), "{}"), header, REVIEWER);
        work.push(Work::never(&request));
        let request = world.post(&review_path, Some(&only_another_lists), "{}");
        work.push(Work::never(&request));
        let request = world.post(&review_path, Some(&tampered), "{}");
        work.push(Work::never(&request));
    }
    world.under_faults(work)?;
    let reviews: Vec<String> = world
        .log_of(&note)?
        .iter()
        .filter(|commit| commit.action.as_str() == "review")
        .map(|commit| format!("{:?}", commit.principal))
        .collect();
    if reviews.len() != 1 || !reviews[0].contains(REVIEWER) {
        return Err(format!("the note's reviews ran as {reviews:?}").into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
