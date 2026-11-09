//! covers = ["S-READ-01"]
//! route = "dst"
//!
//! The thinnest real line from a Quint app's record to an answer: a person's move through the action route, then the
//! read route, through the production API, real platform logs, the real control actor and the record's real actor. Its
//! owner hears the record's fields at the position they were read at, and the same bundle the move ran under. An id
//! with no record says so, and no credential, another tenant's person and the platform reach nothing of it. Then the
//! same reads run under the seed's faults, recovery included: the owner's is never told its credential is bad, no one
//! else's goes through, and once the faults end the owner still reads the record as the move left it.
use super::world::{
    Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, goes, notes_bundle, number, ran, refused,
    refused_with_a_reason, said,
};
use crate::Ending;
use temper_api::ApiRequest;
use temper_ir::hash::bundle_hash;

const ANN: &str = "subject-ann-4444";
const BEA: &str = "subject-bea-5555";
/// What the record says, which a read must give back.
const SAYS: &str = "note-text-a-read-gives-back";
/// How many times each reader asks under the seed's faults.
const READS_UNDER_FAULTS: usize = 3;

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
    let bundle = notes_bundle();
    let hash = bundle_hash(bundle.as_bytes());
    let the_note = format!("/apps/{app}/tdata/{NOTE_SET}('n1')");
    let early = get(&the_note, Some(&ann));
    refused_with_a_reason(&world.http(&early)?, "a read before any bundle")?;
    let proposal = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &bundle);
    goes(&world.http(&proposal)?, "the owner's proposal")?;
    let absent = get(&the_note, Some(&ann));
    refused(
        &world.http(&absent)?,
        "no_such_record",
        "a read of a record no move made",
    )?;
    let write = world.post(
        &format!("{the_note}/App.write"),
        Some(&ann),
        &format!(r#"{{"says":"{SAYS}"}}"#),
    );
    let wrote = world.http(&write)?;
    goes(&wrote, "the move that makes the record")?;

    let owners_read = |world: &mut World, when: &str| -> Result<(), Stop> {
        let found = world.http(&get(&the_note, Some(&ann)))?;
        goes(&found, &format!("the owner's read {when}"))?;
        let body = String::from_utf8_lossy(&found.body).into_owned();
        if !body.contains(SAYS) {
            return Err(format!("the owner's read {when} does not say what the record says: {body}").into());
        }
        if said(&found, "bundle").as_deref() != Some(hash.as_str()) {
            return Err(format!("the read {when} should name the bundle {hash}: {body}").into());
        }
        if number(&found, "position") != number(&wrote, "position") {
            return Err(format!("the read {when} should reflect the move's position: {body}").into());
        }
        Ok(())
    };
    owners_read(world, "after the move")?;
    for (credential, who) in [
        (None, "no credential"),
        (Some(&bea), "another tenant's person"),
        (Some(&platform), "the platform"),
    ] {
        let answer = world.http(&get(&the_note, credential.map(String::as_str)))?;
        refused_with_a_reason(&answer, &format!("a read from {who}"))?;
        if String::from_utf8_lossy(&answer.body).contains(SAYS) {
            return Err(format!("a read from {who} heard what the record says").into());
        }
    }
    let with_a_body = ApiRequest {
        body: b"{}".to_vec(),
        ..get(&the_note, Some(&ann))
    };
    refused_with_a_reason(&world.http(&with_a_body)?, "a read with a body")?;
    let with_an_option = get(&format!("{the_note}?$select=says"), Some(&ann));
    refused_with_a_reason(&world.http(&with_an_option)?, "a read with an option no route takes")?;

    let mut work = Vec::new();
    for _ in 0..READS_UNDER_FAULTS {
        work.push(Work {
            request: get(&the_note, Some(&ann)),
            expect: Expect::GoodCredential,
        });
        for credential in [None, Some(&bea), Some(&platform)] {
            work.push(Work {
                request: get(&the_note, credential.map(String::as_str)),
                expect: Expect::NeverGoes,
            });
        }
    }
    world.under_faults(work)?;
    owners_read(world, "once the faults have ended")
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
