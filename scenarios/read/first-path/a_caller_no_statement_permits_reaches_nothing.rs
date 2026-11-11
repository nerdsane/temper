//! covers = ["S-READ-02", "S-READ-01"]
//! route = "dst"
//!
//! A real caller reaches a record only through what the door decides, on every route. The notes app permits a person's
//! moves and reads and names no agent, so an agent for its very owner, under the app's own tenant and binding, is a
//! caller no statement permits. Through the production API it moves nothing and reads nothing, its own ask about a move
//! hears what the move would, and what it hears is the same whatever state a note is in, on a route of the kernel's own
//! as much as on the record's. Its asks write nothing. Under the seed's faults nothing it asks goes through or hears what
//! a note says, and the owner still reads every note as the last of her moves left it.
use super::world::{
    Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, code_of, goes, notes_bundle, ran, refused,
};
use crate::Ending;
use temper_api::{ApiAnswer, ApiRequest};
use temper_ir::kinds::principal::CallerKind;

const ANN: &str = "subject-ann-3131";
/// What a note says, which nothing an agent asks may hear.
const SAYS: &str = "note-text-only-a-person-reads";
const LAST_SAYS: &str = "note-text-she-amended-it-to";
/// What each of these asks for under the seed's faults.
const ASKS_UNDER_FAULTS: usize = 12;

fn get(path: &str, credential: &str) -> ApiRequest {
    ApiRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        body: Vec::new(),
    }
}

fn body_of(answer: &ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// A note's path, and that of a move on it.
fn note(app: &str, id: &str) -> String {
    format!("/apps/{app}/tdata/{NOTE_SET}('{id}')")
}

fn says_it(text: &str) -> String {
    format!(r#"{{"says":"{text}"}}"#)
}

/// What a move of this action hears, and what an ask about it hears: the two are one move's own check.
fn move_and_ask(
    world: &mut World,
    (app, id, action, input): (&str, &str, &str, &str),
    credential: &str,
) -> Result<(String, String), Stop> {
    let made = world.post(&format!("{}/App.{action}", note(app, id)), Some(credential), input);
    let moved = world.http(&made)?;
    let asked = format!(
        r#"{{"app":"{app}","moves":[{{"set":"{NOTE_SET}","id":"{id}","action":"{action}","input":{input}}}]}}"#
    );
    let mut ask = world.post("/api/authorize", Some(credential), &asked);
    ask.headers
        .retain(|(name, _)| !name.eq_ignore_ascii_case("idempotency-key"));
    let told = world.http(&ask)?;
    goes(&told, "an ask about a move")?;
    if body_of(&told).contains(r#""allowed":true"#) {
        return Err(format!(
            "no statement permits {action} on {id}, and an ask said it may: {}",
            body_of(&told)
        )
        .into());
    }
    Ok((body_of(&moved), body_of(&told)))
}

/// A stranger's move and its ask each say it may not, and nothing else.
fn holds_no_more(
    world: &mut World,
    (app, id, action, input): (&str, &str, &str, &str),
    credential: &str,
) -> Result<(), Stop> {
    let (moved, told) = move_and_ask(world, (app, id, action, input), credential)?;
    let not_allowed = r#""code":"not_allowed""#;
    if !moved.contains(not_allowed) {
        return Err(format!("{action} on {id} from an agent no statement names heard {moved}").into());
    }
    if !told.contains(not_allowed) {
        return Err(format!("an ask about {action} on {id} from an agent no statement names heard {told}").into());
    }
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://a.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    let agent = site.signed(&Claims::of("records", ANN, now).by_program("a-program-of-hers"));
    world.shell.never_answered.push(SAYS.to_owned());
    let app = world.app_by(&ann, "notes")?;
    let proposal = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &notes_bundle());
    goes(&world.http(&proposal)?, "the owner's proposal")?;

    let write = says_it(SAYS);
    let made = world.post(&format!("{}/App.write", note(&app, "open-one")), Some(&ann), &write);
    goes(&world.http(&made)?, "her first note")?;
    let made = world.post(&format!("{}/App.write", note(&app, "closed-one")), Some(&ann), &write);
    goes(&world.http(&made)?, "her second note")?;
    let closed = world.post(&format!("{}/App.close", note(&app, "closed-one")), Some(&ann), "{}");
    goes(&world.http(&closed)?, "closing her second note")?;

    // Each of these a state would stop if a statement let the agent get that far, and it hears only that it may not.
    for (id, action, input) in [
        ("open-one", "amend", write.as_str()),
        ("closed-one", "amend", write.as_str()),
        ("open-one", "close", "{}"),
        ("closed-one", "close", "{}"),
    ] {
        holds_no_more(world, (&app, id, action, input), &agent)?;
    }
    // A first move no statement permits is the same at its actor and of its ask.
    holds_no_more(world, (&app, "never-made", "write", write.as_str()), &agent)?;
    let commits = world.commits_of_app(&app)?;
    if let Some(its_own) = commits
        .iter()
        .find(|one| one.principal.kind() == CallerKind::AgentForPerson)
    {
        return Err(format!(
            "a caller no statement permits left a commit of {} at position {}",
            its_own.action.as_str(),
            its_own.position
        )
        .into());
    }
    for path in [
        note(&app, "open-one"),
        note(&app, "closed-one"),
        format!("{}/$history", note(&app, "open-one")),
    ] {
        let read = world.http(&get(&path, &agent))?;
        if code_of(&read).as_deref() == Some("no_such_record") || body_of(&read).contains(SAYS) {
            return Err(format!("an agent no statement names read {path} and heard {}", body_of(&read)).into());
        }
        if (200..300).contains(&read.status) {
            return Err(format!("an agent no statement names read {path} and heard {}", body_of(&read)).into());
        }
    }

    let mut work = Vec::new();
    for at in 0..ASKS_UNDER_FAULTS {
        let id = if at % 2 == 0 { "open-one" } else { "closed-one" };
        let request = match at % 3 {
            0 => get(&note(&app, id), &agent),
            1 => world.post(&format!("{}/App.close", note(&app, id)), Some(&agent), "{}"),
            _ => world.post(&format!("{}/App.amend", note(&app, id)), Some(&agent), &write),
        };
        work.push(Work {
            request,
            expect: Expect::NeverGoes,
        });
    }
    world.under_faults(work)?;

    // What she alone may do still goes, and what she reads is what she left. No one who isn't her moved it.
    world.shell.never_answered.clear();
    let unchanged = world.http(&get(&note(&app, "closed-one"), &ann))?;
    goes(&unchanged, "her read of her closed note")?;
    if !body_of(&unchanged).contains(SAYS) {
        return Err(format!(
            "her closed note does not say what she left it saying: {}",
            body_of(&unchanged)
        )
        .into());
    }
    refused(
        &world.http(&get(&note(&app, "never-made"), &ann))?,
        "no_such_record",
        "a note no move made",
    )?;
    let amend = world.post(
        &format!("{}/App.amend", note(&app, "open-one")),
        Some(&ann),
        &says_it(LAST_SAYS),
    );
    goes(&world.http(&amend)?, "her amend after the seed's faults")?;
    let read = world.http(&get(&note(&app, "open-one"), &ann))?;
    goes(&read, "her read after the seed's faults")?;
    if !body_of(&read).contains(LAST_SAYS) {
        return Err(format!("her note does not say what she left it saying: {}", body_of(&read)).into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
