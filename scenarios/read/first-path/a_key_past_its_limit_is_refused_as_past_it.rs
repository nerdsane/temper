//! covers = ["S-TENANT-04", "S-COMMIT-03"]
//! route = "dst"
//!
//! A move with an `Idempotency-Key` past its limit was answered `400 {"code":"no_idempotency_key"}`, the same as a
//! move with none, on a real `temper-serve` (DST-FINDINGS 80): a client that sent a key was told it sent none. A write
//! without a key is refused with a typed reason (S-COMMIT-03), and reaching any limit is a typed refusal that names the
//! limit and the reason written for it, given to the caller (S-TENANT-04). So through the production API a key one
//! byte past `IDEMPOTENCY_KEY`, counted in letters or in bytes alone, is refused as past that limit, naming it, how
//! much it allows and why, and it moves nothing; a key of exactly the limit is taken. Under the seed's faults such a
//! key still moves nothing.
use super::world::{
    Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, code_of, goes, notes_bundle, number, ran, said,
};
use crate::Ending;
use temper_api::{ApiAnswer, ApiRequest};
use temper_ir::limits::IDEMPOTENCY_KEY;

const ANN: &str = "subject-ann-8080";
/// The header a caller's key comes in.
const KEY_HEADER: &str = "Idempotency-Key";
/// A letter that takes two bytes, so that a key's length in letters can be within the limit where its bytes are not.
const TWO_BYTES: char = 'é';
const ROUNDS_UNDER_FAULTS: usize = 4;
/// How many times a read is asked again, with time between, before what it says counts.
const READS: usize = 4;
/// Time between two reads, past any lease a node holds.
const BETWEEN_READS_MS: u64 = 30_000;

fn note_path(app: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{NOTE_SET}('n1')/App.{action}")
}

/// The same request under this key alone.
fn under_key(mut request: ApiRequest, key: &str) -> ApiRequest {
    request
        .headers
        .retain(|(header, _)| !header.eq_ignore_ascii_case(KEY_HEADER));
    request.headers.push((KEY_HEADER.to_owned(), key.to_owned()));
    request
}

/// Where the note stands and what it says, read through the route, asked again with time between while nothing
/// answers it.
fn the_note(world: &mut World, app: &str, credential: &str) -> Result<(u64, String), Stop> {
    let read = ApiRequest {
        method: "GET".to_owned(),
        path: format!("/apps/{app}/tdata/{NOTE_SET}('n1')"),
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        body: Vec::new(),
    };
    let mut answer = world.http(&read)?;
    for _ in 1..READS {
        if (200..300).contains(&answer.status) {
            break;
        }
        world.time_passes(BETWEEN_READS_MS)?;
        answer = world.http(&read)?;
    }
    goes(&answer, "a read of the note")?;
    match (number(&answer, "position"), said(&answer, "says")) {
        (Some(position), Some(says)) => Ok((position, says)),
        _ => Err(format!("a read of the note named no position or text: {}", shown(&answer)).into()),
    }
}

fn shown(answer: &ApiAnswer) -> String {
    format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body))
}

/// Refused as past the key's limit, naming it, how much it allows and why, and not as no key at all.
fn past_the_limit(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    let most = IDEMPOTENCY_KEY.value().0;
    if !(400..500).contains(&answer.status) {
        return Err(format!("{what} should have been refused, and got {}", shown(answer)).into());
    }
    if code_of(answer).as_deref() == Some("no_idempotency_key") {
        return Err(format!(
            "{what} came with a key, and was refused as having none: {}",
            shown(answer)
        )
        .into());
    }
    let names_the_limit = said(answer, "kind").as_deref() == Some("limit")
        && said(answer, "resource").as_deref() == Some(IDEMPOTENCY_KEY.resource())
        && number(answer, "most") == Some(most);
    if !names_the_limit {
        return Err(format!(
            "{what} reached the limit on {} of {most} bytes, and its refusal does not name it: {}",
            IDEMPOTENCY_KEY.resource(),
            shown(answer)
        )
        .into());
    }
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://a.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    let app = world.app_by(&ann, "notes")?;
    let proposal = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &notes_bundle());
    goes(&world.http(&proposal)?, "the owner's proposal")?;
    let first = world.post(&note_path(&app, "write"), Some(&ann), r#"{"says":"a note"}"#);
    goes(&world.http(&first)?, "a first move on a note")?;

    let most = usize::try_from(IDEMPOTENCY_KEY.value().0).map_err(|_| "a key's limit is no size")?;
    let past = [
        ("a key one byte past its limit", "x".repeat(most.saturating_add(1))),
        (
            "a key past its limit in bytes alone",
            TWO_BYTES.to_string().repeat(most / 2 + 1),
        ),
    ];
    let mut work = Vec::new();
    for (what, key) in &past {
        let amend = world.post(&note_path(&app, "amend"), Some(&ann), r#"{"says":"amended"}"#);
        let amend = under_key(amend, key);
        past_the_limit(&world.http(&amend)?, what)?;
        let stands = the_note(world, &app, &ann)?;
        if stands != (0, "a note".to_owned()) {
            return Err(format!("{what} was refused, and the note stands at {stands:?}").into());
        }
        for _ in 0..ROUNDS_UNDER_FAULTS {
            work.push(Work {
                request: amend.clone(),
                expect: Expect::NeverGoes,
            });
        }
    }

    let at_the_limit = under_key(
        world.post(&note_path(&app, "amend"), Some(&ann), r#"{"says":"kept"}"#),
        &"y".repeat(most),
    );
    goes(&world.http(&at_the_limit)?, "a move under a key of exactly its limit")?;

    world.under_faults(work)?;
    let stands = the_note(world, &app, &ann)?;
    if stands != (1, "kept".to_owned()) {
        return Err(format!(
            "only keys past their limit were asked under the seed's faults, after one at its limit, and the note \
             stands at {stands:?}"
        )
        .into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
