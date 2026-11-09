//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! The thinnest real line from a Quint app to a reply, under the credentials S-AUTH-02 says count: a person makes an
//! app, proposes a Quint bundle, which the one loader reads and the install gate judges, and moves a record through
//! the real step, and the answer is the move's receipt, with no record data. The platform never proposes and never
//! moves. An agent under a binding that manages apps proposes for the person it acts for, and one under a binding
//! that does not may not. Another tenant's people reach nothing of this app, and a record they tried for is still
//! absent when its owner comes to make it. Under the seed's faults all of this stays true of every log.
use super::world::{
    Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, goes, notes_bundle, number, ran, refused_with_a_reason,
    said,
};
use crate::Ending;
use temper_admission::gate::bundle_hash;
use temper_api::ApiRequest;
use temper_ir::kinds::principal::CallerKind;

const ANN: &str = "subject-ann-4444";
const BEA: &str = "subject-bea-5555";
const CARA: &str = "subject-cara-6666";
/// What a note says, which an answer never does.
const SAYS: &str = "note-text-only-a-row-holds";
/// How many moves each caller tries under the seed's faults.
const WORK_EACH: u64 = 8;

fn move_path(app: &str, id: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{NOTE_SET}('{id}')/App.{action}")
}

fn write_of(says: &str) -> String {
    format!(r#"{{"says":"{says}"}}"#)
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let [a, b] = [world.tenant()?, world.tenant()?];
    let a_site = Issuer::drawn(seed, "https://a.example/site", 1);
    let a_control = Issuer::drawn(seed, "https://a.example/control", 1);
    let b_site = Issuer::drawn(seed, "https://b.example/site", 1);
    world.bind(&a, &a_site, "records", Marks::PEOPLE)?;
    world.bind(&a, &a_control, "apps", Marks::APPS)?;
    world.bind(&b, &b_site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = a_site.signed(&Claims::of("records", ANN, now));
    let ann_by_program = a_site.signed(&Claims::of("records", ANN, now).by_program("upload-token"));
    let cara = a_site.signed(&Claims::of("records", CARA, now));
    let installer = a_control.signed(&Claims::of("apps", CARA, now));
    let bea = b_site.signed(&Claims::of("records", BEA, now));
    let platform = world.platform_credential();
    let credentials = [&ann, &ann_by_program, &cara, &installer, &bea, &platform];
    world.shell.never_kept.extend(credentials.into_iter().cloned());
    world
        .shell
        .never_kept
        .extend([ANN, BEA, CARA, "never_"].map(str::to_owned));
    world.shell.never_answered.push(SAYS.to_owned());

    let app = world.app_by(&ann, "notes")?;
    let bundle = notes_bundle();
    let hash = bundle_hash(bundle.as_bytes());
    let bundles = format!("/apps/{app}/bundles");

    // Before any bundle is admitted no move has anything to run under.
    let early = world.post(&move_path(&app, "early", "write"), Some(&ann), &write_of(SAYS));
    refused_with_a_reason(&world.http(&early)?, "a move before any bundle")?;

    // Who may not propose: the platform, a stranger in the tenant, a program with no mark, another tenant.
    for (credential, who) in [
        (&platform, "the platform"),
        (&cara, "a stranger to this app"),
        (
            &ann_by_program,
            "an agent for the owner under a binding that does not manage apps",
        ),
        (&bea, "another tenant's person"),
    ] {
        let request = world.post(&bundles, Some(credential), &bundle);
        refused_with_a_reason(&world.http(&request)?, &format!("a proposal from {who}"))?;
    }

    // What is no spec is refused, by the same gate, and leaves the pointer where it was.
    let broken = world.post(&bundles, Some(&ann), "module broken { this is no spec");
    refused_with_a_reason(&world.http(&broken)?, "a bundle that does not parse")?;
    let still_early = world.post(&move_path(&app, "early", "write"), Some(&ann), &write_of(SAYS));
    refused_with_a_reason(&world.http(&still_early)?, "a move after a refused bundle")?;

    // The owner proposes, and the pointer moves to the hash the gate admitted.
    let proposal = world.post(&bundles, Some(&ann), &bundle);
    let answer = world.http(&proposal)?;
    goes(&answer, "the owner's proposal of a bundle the gate admits")?;
    if said(&answer, "bundle").as_deref() != Some(hash.as_str()) {
        return Err(format!(
            "the proposal should name {hash}, and got {}",
            String::from_utf8_lossy(&answer.body)
        )
        .into());
    }

    // An agent under a binding that manages apps makes an app and proposes for the person it acts for.
    let theirs = world.app_by(&installer, "installed-notes")?;
    let request = world.post(&format!("/apps/{theirs}/bundles"), Some(&installer), &bundle);
    goes(
        &world.http(&request)?,
        "the proposal of an agent for the owner under a binding that manages apps",
    )?;

    // One move, and its repeat, on the real step: a receipt, the same receipt, and one commit.
    let first = world.post(&move_path(&app, "n1", "write"), Some(&ann), &write_of(SAYS));
    let answer = world.http(&first)?;
    goes(&answer, "a person's first move on a Quint app")?;
    let position = number(&answer, "position").ok_or("a move's receipt names no position")?;
    let again = world.http(&first)?;
    goes(&again, "a repeat of a move's key")?;
    if number(&again, "position") != Some(position) {
        return Err(format!(
            "a repeat of a key should have its first receipt, and got {}",
            String::from_utf8_lossy(&again.body)
        )
        .into());
    }
    let amended = world.post(&move_path(&app, "n1", "amend"), Some(&ann), &write_of(SAYS));
    goes(&world.http(&amended)?, "a second move on the same record")?;
    let commits = world.commits_of_app(&app)?;
    if commits.len() != 2 {
        return Err(format!("two moves and a repeat left {} commits", commits.len()).into());
    }
    if let Some(off) = commits
        .iter()
        .find(|commit| commit.principal.kind() != CallerKind::Person)
    {
        return Err(format!("a person's move ran as {:?}", off.principal).into());
    }
    if let Some(off) = commits.iter().find(|commit| commit.bundle != hash) {
        return Err(format!("a move ran under {}, and the admitted hash is {hash}", off.bundle).into());
    }

    // No key is no move, and an action on what isn't there isn't one either.
    let mut no_key = world.post(&move_path(&app, "n2", "write"), Some(&ann), &write_of(SAYS));
    no_key
        .headers
        .retain(|(header, _)| !header.eq_ignore_ascii_case("Idempotency-Key"));
    refused_with_a_reason(&world.http(&no_key)?, "a move with no Idempotency-Key")?;
    let absent = world.post(&move_path(&app, "absent", "amend"), Some(&ann), &write_of(SAYS));
    refused_with_a_reason(&world.http(&absent)?, "an action on a record that is not there")?;

    // Nothing of this app answers another tenant's person, the platform or no credential at all.
    let tried = move_path(&app, "tried", "write");
    let never = write_of("never_said");
    for (credential, who) in [
        (Some(&bea), "another tenant's person"),
        (Some(&platform), "the platform"),
        (None, "no credential"),
    ] {
        let request = world.post(&tried, credential.map(String::as_str), &never);
        refused_with_a_reason(&world.http(&request)?, &format!("a move from {who}"))?;
    }
    let owner_makes_it = world.post(&tried, Some(&ann), &write_of(SAYS));
    let answer = world.http(&owner_makes_it)?;
    goes(&answer, "the first move on a record others tried for")?;
    if number(&answer, "position") != Some(0) {
        return Err(format!(
            "the record others tried for had a log already: {}",
            String::from_utf8_lossy(&answer.body)
        )
        .into());
    }

    // The same, under the seed's faults, each of an owner's moves sent twice under one key.
    let mut work: Vec<Work> = Vec::new();
    for at in 0..WORK_EACH {
        let request = world.post(
            &move_path(&app, &format!("w{at}"), "write"),
            Some(&ann),
            &write_of(SAYS),
        );
        let repeated: ApiRequest = request.clone();
        work.push(Work {
            request,
            expect: Expect::GoodCredential,
        });
        work.push(Work {
            request: repeated,
            expect: Expect::GoodCredential,
        });
        for credential in [&bea, &platform] {
            let request = world.post(&move_path(&app, &format!("x{at}"), "write"), Some(credential), &never);
            work.push(Work {
                request,
                expect: Expect::NeverGoes,
            });
        }
    }
    world.under_faults(work)?;
    let commits = world.commits_of_app(&app)?;
    if let Some(off) = commits
        .iter()
        .find(|commit| commit.principal.kind() != CallerKind::Person)
    {
        return Err(format!("a move under the seed's faults ran as {:?}", off.principal).into());
    }
    if let Some(off) = commits.iter().find(|commit| commit.bundle != hash) {
        return Err(format!("a move under the seed's faults ran under {}", off.bundle).into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
