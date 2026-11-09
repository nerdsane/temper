//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A move's path names its record's set, which picks its actor, and that set is held to the record its action moves. A
//! record is committed in the actor its id names (S-COMMIT-04), so a set the app does not declare, or another record's,
//! makes no record: a word changed in a path does not get past `record_exists` and leave a second note under one id. The
//! set the app declares for the action moves as ever.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, move_path, ran, refused,
    sample_bundle,
};
use crate::Ending;
use temper_api::ApiRequest;

const ANN: &str = "subject-ann-9999";
const NOTE: &str = "Note";
const TAG: &str = "Tag";
/// How many notes the seed's faults get, each beside what must not go through.
const WORK: u64 = 8;

const WRITE: &str = r#"{"says":"a note","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{"shelf":"s","slot":"None"},"due":0,"wait":0,"done":false,"total":"0"}"#;

/// How many commits each set's actor holds under this id.
fn logs_of(world: &mut World<SampleNode>, actors: &str, id: &str) -> Result<Vec<(String, usize)>, Stop> {
    let mut lengths = Vec::new();
    for set in [TAG, NOTE, "Elsewhere", "tag"] {
        let held = world.log_of(&format!("{actors}{set}-{id}"))?.len();
        lengths.push((set.to_owned(), held));
    }
    Ok(lengths)
}

/// What names a record's first move under a set that is not its record's.
fn wrong_paths(app: &str, id: &str) -> Vec<(String, &'static str)> {
    vec![
        (move_path(app, "Elsewhere", id, "make_tag"), "{}"),
        (move_path(app, NOTE, id, "make_tag"), "{}"),
        (move_path(app, "tag", id, "make_tag"), "{}"),
        (move_path(app, "Elsewhere", id, "write"), WRITE),
        (move_path(app, TAG, id, "write"), WRITE),
    ]
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;

    let tag = world.post(&move_path(&app, TAG, "one", "make_tag"), Some(&ann), "{}");
    let answer = world.http(&tag)?;
    goes(&answer, "the first tag under an id, in its own set")?;
    let actors = actors_in(&answer, "Tag-one")?;
    let before = logs_of(world, &actors, "one")?;

    // The same id in its own set is a record that exists, and no change to the path's set gets past that.
    let again = world.post(&move_path(&app, TAG, "one", "make_tag"), Some(&ann), "{}");
    refused(
        &world.http(&again)?,
        "record_exists",
        "a second first move in the tag's own set",
    )?;
    for (path, body) in wrong_paths(&app, "one") {
        let request = world.post(&path, Some(&ann), body);
        refused(
            &world.http(&request)?,
            "undeclared_action",
            &format!("a move at {path}"),
        )?;
    }
    let no_such = world.post(&move_path(&app, TAG, "one", "nothing_declares_this"), Some(&ann), "{}");
    refused(
        &world.http(&no_such)?,
        "undeclared_action",
        "an action no record declares",
    )?;
    let after = logs_of(world, &actors, "one")?;
    if after != before {
        return Err(format!("moves under the wrong set left {after:?} where {before:?} were").into());
    }

    // A note and a tag under one id are two records, each in its own set, as the app declares them.
    let note = world.post(&move_path(&app, NOTE, "one", "write"), Some(&ann), WRITE);
    goes(&world.http(&note)?, "a note under an id a tag has too")?;

    // Under the seed's faults, each wrong path never goes through, and what must go still goes.
    let mut work = Vec::new();
    let mut good: Vec<ApiRequest> = Vec::new();
    for at in 0..WORK {
        let id = format!("w{at}");
        for (path, body) in wrong_paths(&app, &id) {
            let request = world.post(&path, Some(&ann), body);
            work.push(Work::never(&request));
        }
        let request = world.post(&move_path(&app, NOTE, &id, "write"), Some(&ann), WRITE);
        work.push(Work::good(&request));
        good.push(request);
    }
    world.under_faults(work)?;
    for request in &good {
        goes(
            &world.http_until_told(request)?,
            "a note again, once the faults are over",
        )?;
    }
    for at in 0..WORK {
        let id = format!("w{at}");
        let wanted = vec![
            (TAG.to_owned(), 0),
            (NOTE.to_owned(), 1),
            ("Elsewhere".to_owned(), 0),
            ("tag".to_owned(), 0),
        ];
        let left = logs_of(world, &actors, &id)?;
        if left != wanted {
            return Err(format!("the seed's faults left {id} with {left:?}").into());
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
