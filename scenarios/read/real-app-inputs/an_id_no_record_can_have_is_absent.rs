//! Known failing, so it declares no covers line: DST-FINDINGS 162.
//! fact = "an id no record can have is absent for a read, with its code, and a typed refusal for a first move"
//!
//! What any_id_names_one_actor held before 73fcdd21a (history row 41), on today's code: S-IR-05's default has a
//! read on an invalid id absent with its code before any store is asked.
//!
//! An id is opaque: `café 日本語`, `customer:one/two` and `a'b` stay valid, and so does one as long as an id may be, while an
//! actor's name stays one segment of every key it has and its keys stay ones a bucket holds. Each is a record of its own over the production API, moved and read
//! by what the caller wrote, and no two share an actor, one whose id reads like another's name least of all. What is no id is
//! `what_is_no_id_is_no_outage`'s.
use super::groups::{
    GroupsWorld, get, its_actor, moved, order_with_a_line, ran, record_path, served, under_the_seeds_faults,
};
use super::world::{Stop, goes, refused, shown};
use crate::Ending;
use std::collections::BTreeSet;

const ANN: &str = "subject-ann-3131";
const WORK: u64 = 3;
/// What is said under a first move of each of these, so a read shows it is the record that was made.
const THE_LONGEST: usize = 1024;

fn script(world: &mut GroupsWorld, seed: u64) -> Result<(), Stop> {
    let (ann, app, _) = served(world, seed, ANN)?;
    let at_most = "n".repeat(THE_LONGEST);
    let past_a_name = "m".repeat(200);
    let ids: [&str; 8] = [
        "plain",
        "café 日本語",
        "customer:one/two",
        "a'b",
        "dot.in.it",
        "_plain",
        past_a_name.as_str(),
        at_most.as_str(),
    ];
    let mut actors = BTreeSet::new();
    for (at, id) in ids.iter().enumerate() {
        let opened = moved(world, &app, ("Order", id, "open_order"), &ann, "{}")?;
        goes(&opened, &format!("a first move on an order with the id {id}"))?;
        let actor = its_actor(&opened)?;
        if actor.split('-').count() < 4
            || actor
                .bytes()
                .any(|byte| !byte.is_ascii_alphanumeric() && !b"-_".contains(&byte))
        {
            return Err(format!("{id}'s actor is {actor}, which is no one segment of a key").into());
        }
        if !actors.insert(actor.clone()) {
            return Err(format!("{id} shares the actor {actor} with another id").into());
        }
        let read = world.http_until_told(&get(&record_path(&app, "Order", id), &ann))?;
        goes(&read, &format!("a read of the order with the id {id}"))?;
        if its_actor(&read)? != actor {
            return Err(format!("{id} moves in {actor} and reads from {}", shown(&read)).into());
        }
        // A child of it is in the same actor, under the same id at its front.
        let line = format!("{id}.l");
        let body = format!(r#"{{"part":"l","sku":"sku-{at}"}}"#);
        let added = moved(world, &app, ("Order", id, "add_line"), &ann, &body)?;
        if line.len() > THE_LONGEST {
            refused(
                &added,
                "effect",
                &format!("a line whose id is past what an id may be, under {id}"),
            )?;
            continue;
        }
        goes(&added, &format!("a line under {id}"))?;
        let read = world.http_until_told(&get(&record_path(&app, "Line", &line), &ann))?;
        goes(&read, &format!("a read of a line under {id}"))?;
        if its_actor(&read)? != actor {
            return Err(format!("{line} reads from another actor: {}", shown(&read)).into());
        }
    }

    // An id with a control character, or empty, or past its bound, is no id: nothing is told it is there.
    let no_ids = ["bell\u{7}".to_owned(), "n".repeat(THE_LONGEST + 1), String::new()];
    for id in &no_ids {
        let read = world.http_until_told(&get(&record_path(&app, "Order", id), &ann))?;
        refused(&read, "no_such_record", "a read of what no record's id can be")?;
        let first = moved(world, &app, ("Order", id, "open_order"), &ann, "{}")?;
        refused(&first, "invalid_id", "a first move on what no record's id can be")?;
    }

    // Under the seed's faults, as ever.
    under_the_seeds_faults(world, &app, &ann, WORK)?;
    let opened = order_with_a_line(world, &app, &ann, "after.faults", ("l", "sku-after"))?;
    if actors.contains(&its_actor(&opened)?) {
        return Err(format!("a new id took another's actor: {}", shown(&opened)).into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
