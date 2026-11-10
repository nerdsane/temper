//! covers = ["S-COMMIT-04", "S-LOG-02"]
//! route = "dst"
//!
//! Any id S-IR-05 calls valid reaches its own record. A record id is opaque: `a'b`, `café 日本語` and
//! `customer:one/two` stay valid, and so do an email, an id that starts with `-` and one of exactly `RECORD_ID`'s bytes.
//! A record is committed in the actor its id names (S-COMMIT-04), and decision 135 says how: an id of letters, digits,
//! `-` and `_` that doesn't start with `-` keeps `<Set>-<id>`, and any other is `<Set>--` and its bytes in lowercase
//! hex. So no two ids share an actor: `'` is `Note--27`, which `-27` would be if a leading `-` kept its name, and `27`
//! keeps `Note-27`, which `'` would be with one `-`. Through the production route on real nodes, each id here makes its
//! note, which a read finds as written, again once its holder is killed and another holds it (S-LOG-02), and which then
//! takes a second move. Under the seed's faults another set of such ids does the same. Before decision 135 every id here
//! with a byte outside `[A-Za-z0-9_-]` answered 404 `undeclared_route` (finding 78).
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, actors_in, goes, move_path, ran, said, sample_bundle,
    shown,
};
use crate::Ending;
use temper_api::{ApiAnswer, ApiRequest};
use temper_ir::limits::RECORD_ID;

const ANN: &str = "subject-ann-1350";
const NOTE: &str = "Note";

/// The ids asked first. `-27` starts with `-`, `'` is what `-27` would collide with if a leading `-` kept its name,
/// and `27` what `'` would collide with if its hex form took one `-`.
const FIRST: [&str; 9] = [
    "plain-one",
    "a'b",
    "café 日本語",
    "customer:one/two",
    "asha@shop.invalid",
    "-27",
    "-",
    "'",
    "27",
];
/// The ids asked under the seed's faults, of the same kinds.
const UNDER_FAULTS: [&str; 8] = [
    "plain-two",
    "b'c",
    "déjà vu",
    "order:7/8",
    "ravi@shop.invalid",
    "-28",
    "(",
    "28",
];

/// Whether this id keeps `<Set>-<id>` (decision 135).
fn is_plain(id: &str) -> bool {
    let kept = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    !id.is_empty() && !id.starts_with('-') && id.bytes().all(kept)
}

/// The actor decision 135 names for this id, under this app's actors.
fn actor_for(actors: &str, id: &str) -> String {
    if is_plain(id) {
        return format!("{actors}{NOTE}-{id}");
    }
    let hex: String = id.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("{actors}{NOTE}--{hex}")
}

/// This id as a path holds it: every byte but a letter or a digit percent-encoded, so `/` and `'` stay inside the
/// record's segment.
fn in_path(id: &str) -> String {
    id.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// An id of exactly `RECORD_ID`'s bytes, letters and digits only, starting with this mark.
fn longest(mark: &str) -> Result<String, Stop> {
    let most = usize::try_from(RECORD_ID.value().0).map_err(|_| "a record id's limit is no size")?;
    let mut id = mark.to_owned();
    id.extend(
        "abcdefghijklmnopqrstuvwxyz0123456789"
            .chars()
            .cycle()
            .take(most.saturating_sub(mark.len())),
    );
    Ok(id)
}

/// What a note under this id says, so a read of it can be told from a read of any other.
fn says_of(at: usize) -> String {
    format!("note {at}")
}

fn write_body(says: &str) -> String {
    format!(
        r#"{{"says":"{says}","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{{"shelf":"s","slot":"None"}},"due":0,"wait":0,"done":false,"total":"0"}}"#
    )
}

fn amend_body(says: &str) -> String {
    format!(r#"{{"aside":"amended {says}"}}"#)
}

fn shown_id(id: &str) -> String {
    if id.len() > 40 {
        format!("of {} bytes", id.len())
    } else {
        format!("{id:?}")
    }
}

/// One record this run asks for: its id, what it says, and the actor its id names.
struct Asked {
    id: String,
    says: String,
    actor: String,
}

/// A read of this note, through the route.
fn read(world: &mut World<SampleNode>, app: &str, ann: &str, id: &str) -> Result<ApiAnswer, Stop> {
    let request = ApiRequest {
        method: "GET".to_owned(),
        path: format!("/apps/{app}/tdata/{NOTE}('{}')", in_path(id)),
        headers: vec![("Authorization".to_owned(), format!("Bearer {ann}"))],
        body: Vec::new(),
    };
    world.http_until_told(&request)
}

/// That a read of this note finds it, and what it holds says this.
fn reads_as(
    world: &mut World<SampleNode>,
    app: &str,
    ann: &str,
    asked: &Asked,
    holds: &str,
    when: &str,
) -> Result<(), Stop> {
    let answer = read(world, app, ann, &asked.id)?;
    let body = String::from_utf8_lossy(&answer.body).into_owned();
    if answer.status != 200 || !body.contains(&format!("\"{holds}\"")) {
        return Err(format!(
            "a read of the note under the id {} {when} should have found {holds:?}, and got {}",
            shown_id(&asked.id),
            shown(&answer)
        )
        .into());
    }
    Ok(())
}

/// That this write made its note in the actor its id names.
fn made(answer: &ApiAnswer, asked: &Asked) -> Result<(), Stop> {
    goes(answer, &format!("a note under the id {}", shown_id(&asked.id)))?;
    let named = said(answer, "actor");
    if named.as_deref() != Some(asked.actor.as_str()) {
        return Err(format!(
            "a note under the id {} should be in {}, and its receipt named {named:?}",
            shown_id(&asked.id),
            asked.actor
        )
        .into());
    }
    Ok(())
}

/// That each actor here holds exactly the commits it was asked for: two moves of its own note, and nothing of another's.
fn each_holds_two(world: &mut World<SampleNode>, asked: &[Asked]) -> Result<(), Stop> {
    for one in asked {
        let held = world.log_of(&one.actor)?.len();
        if held != 2 {
            return Err(format!(
                "the note under the id {} holds {held} commits, not 2",
                shown_id(&one.id)
            )
            .into());
        }
    }
    Ok(())
}

fn asked_of(actors: &str, ids: Vec<String>, from: usize) -> Vec<Asked> {
    ids.into_iter()
        .enumerate()
        .map(|(at, id)| Asked {
            says: says_of(at.saturating_add(from)),
            actor: actor_for(actors, &id),
            id,
        })
        .collect()
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;

    // A plain id names the app's actors.
    let first = world.post(
        &move_path(&app, NOTE, "names", "write"),
        Some(&ann),
        &write_body("names"),
    );
    let answer = world.http(&first)?;
    goes(&answer, "a note under a plain id")?;
    let actors = actors_in(&answer, &format!("{NOTE}-names"))?;

    let mut ids: Vec<String> = FIRST.iter().map(|id| (*id).to_owned()).collect();
    ids.push(longest("x")?);
    let asked = asked_of(&actors, ids, 0);
    let mut actors_named: Vec<&str> = asked.iter().map(|one| one.actor.as_str()).collect();
    actors_named.sort_unstable();
    actors_named.dedup();
    if actors_named.len() != asked.len() {
        return Err("two ids here name one actor".into());
    }

    // Each makes its note, which is read back, again once its holder is killed, and takes a second move.
    for one in &asked {
        let path = move_path(&app, NOTE, &in_path(&one.id), "write");
        let write = world.post(&path, Some(&ann), &write_body(&one.says));
        made(&world.http_until_told(&write)?, one)?;
        reads_as(world, &app, &ann, one, &one.says, "once it was written")?;
        world.holder_dies(&one.actor)?;
        reads_as(world, &app, &ann, one, &one.says, "once its holder was killed")?;
        let path = move_path(&app, NOTE, &in_path(&one.id), "amend");
        let amend = world.post(&path, Some(&ann), &amend_body(&one.says));
        goes(
            &world.http_until_told(&amend)?,
            &format!("an amend of the note under the id {}", shown_id(&one.id)),
        )?;
        reads_as(
            world,
            &app,
            &ann,
            one,
            &format!("amended {}", one.says),
            "once it was amended",
        )?;
    }
    each_holds_two(world, &asked)?;

    // Under the seed's faults, more such ids make their notes, and then amend them.
    let mut ids: Vec<String> = UNDER_FAULTS.iter().map(|id| (*id).to_owned()).collect();
    ids.push(longest("y")?);
    let later = asked_of(&actors, ids, asked.len());
    let writes: Vec<ApiRequest> = later
        .iter()
        .map(|one| {
            world.post(
                &move_path(&app, NOTE, &in_path(&one.id), "write"),
                Some(&ann),
                &write_body(&one.says),
            )
        })
        .collect();
    world.under_faults(writes.iter().map(Work::good).collect())?;
    for (one, write) in later.iter().zip(&writes) {
        made(&world.http_until_told(write)?, one)?;
    }
    let amends: Vec<ApiRequest> = later
        .iter()
        .map(|one| {
            world.post(
                &move_path(&app, NOTE, &in_path(&one.id), "amend"),
                Some(&ann),
                &amend_body(&one.says),
            )
        })
        .collect();
    world.under_faults(amends.iter().map(Work::good).collect())?;
    for (one, amend) in later.iter().zip(&amends) {
        goes(
            &world.http_until_told(amend)?,
            &format!(
                "an amend of the note under the id {} once the faults are over",
                shown_id(&one.id)
            ),
        )?;
        world.holder_dies(&one.actor)?;
        reads_as(
            world,
            &app,
            &ann,
            one,
            &format!("amended {}", one.says),
            "after the seed's faults",
        )?;
    }
    each_holds_two(world, &later)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
