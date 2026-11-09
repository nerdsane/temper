//! covers = ["S-COMMIT-04", "S-LOG-02"]
//! route = "dst"
//!
//! A record id is valid up to its stated bound (S-IR-05's default), and a record is committed in the actor its id names
//! (S-COMMIT-04), whose commit survives the loss of the node that holds it (S-LOG-02), however long the id is. A node
//! keeps an actor's files on its own disk under a directory named for the actor, and a real disk refuses a name past
//! 255 bytes. On a real node an id past about 183 bytes was never stored: the store gave up on it hundreds of times for
//! one request and its caller heard nothing (DST findings 59), and no seed could show it while the simulated disk took a
//! name of any length (DST findings 61).
//!
//! Here each id, from the longest whose actor's name fits one part of a path to well past it, makes a tag through the
//! production route. The same first move then finds the tag made, on the node that holds it and again once that node
//! has died and another holds it, and its log holds the one commit. Under the seed's faults more long ids go through the
//! same way. Every id here stays inside what S3 holds of a key, 1,024 bytes, in every key the bucket keeps of its actor.
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, move_path, ran, refused, said,
    sample_bundle,
};
use crate::Ending;
use temper_api::ApiRequest;

const ANN: &str = "subject-ann-5150";
const TAG: &str = "Tag";
/// The longest name a real disk gives one part of a path, in bytes.
const NAME_MAX: usize = 255;
/// The longest id here, in bytes. Its actor's longest key in the bucket, a stored file's, is about a hundred bytes
/// longer, which stays inside S3's 1,024.
const LONGEST: usize = 800;
/// How many long ids the seed's faults get.
const WORK: usize = 6;
/// What every id here is made of, one byte each in any name made of it.
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz0123456789";

/// An id of exactly this many bytes, starting with this mark, so no two ids here share a name.
fn id_of(mark: &str, length: usize) -> String {
    let rest = length.saturating_sub(mark.len());
    let mut id = mark.to_owned();
    id.extend(LETTERS.chars().cycle().take(rest));
    id
}

/// That this tag's first move is made, and named the actor its id names.
fn made(world: &mut World<SampleNode>, app: &str, ann: &str, actors: &str, id: &str) -> Result<(), Stop> {
    let request = world.post(&move_path(app, TAG, id, "make_tag"), Some(ann), "{}");
    let answer = world.http_until_told(&request)?;
    goes(&answer, &format!("a tag under an id of {} bytes", id.len()))?;
    let wanted = format!("{actors}{TAG}-{id}");
    if said(&answer, "actor").as_deref() != Some(wanted.as_str()) {
        return Err(format!(
            "a tag under an id of {} bytes named {:?}",
            id.len(),
            said(&answer, "actor")
        )
        .into());
    }
    Ok(())
}

/// That this tag is made, as the step finds it and as its log holds it.
fn kept(world: &mut World<SampleNode>, app: &str, ann: &str, actors: &str, id: &str, when: &str) -> Result<(), Stop> {
    let again = world.post(&move_path(app, TAG, id, "make_tag"), Some(ann), "{}");
    refused(
        &world.http_until_told(&again)?,
        "record_exists",
        &format!("a second first move on a tag of {} bytes, {when}", id.len()),
    )?;
    let held = world.log_of(&format!("{actors}{TAG}-{id}"))?.len();
    if held != 1 {
        return Err(format!("the log of a tag of {} bytes holds {held} commits {when}", id.len()).into());
    }
    Ok(())
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;

    // A short id names the app's actors, and so how long an id fits one part of a path.
    let first = world.post(&move_path(&app, TAG, "short", "make_tag"), Some(&ann), "{}");
    let answer = world.http(&first)?;
    goes(&answer, "a tag under a short id")?;
    let actors = actors_in(&answer, &format!("{TAG}-short"))?;
    let named = actors.len().saturating_add(TAG.len()).saturating_add(1);
    let fits = NAME_MAX
        .checked_sub(named)
        .ok_or_else(|| format!("an actor's name here is {named} bytes before its id"))?;
    let lengths = [
        fits,
        fits.saturating_add(1),
        NAME_MAX,
        NAME_MAX.saturating_mul(2),
        LONGEST,
    ];

    for (at, length) in lengths.into_iter().enumerate() {
        let id = id_of(&format!("x{at}"), length);
        made(world, &app, &ann, &actors, &id)?;
        kept(world, &app, &ann, &actors, &id, "on the node that made it")?;
        world.holder_dies(&format!("{actors}{TAG}-{id}"))?;
        kept(world, &app, &ann, &actors, &id, "once its holder has died")?;
    }

    // Under the seed's faults, more long ids go through, each once.
    let mut work = Vec::new();
    let mut asked: Vec<(String, ApiRequest)> = Vec::new();
    for at in 0..WORK {
        let id = id_of(&format!("w{at}"), LONGEST.saturating_sub(at));
        let request = world.post(&move_path(&app, TAG, &id, "make_tag"), Some(&ann), "{}");
        work.push(Work::good(&request));
        asked.push((id, request));
    }
    world.under_faults(work)?;
    for (id, request) in &asked {
        goes(
            &world.http_until_told(request)?,
            &format!(
                "a tag of {} bytes again under its key, once the faults are over",
                id.len()
            ),
        )?;
        kept(world, &app, &ann, &actors, id, "after the seed's faults")?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
