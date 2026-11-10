//! covers = ["S-COMMIT-04", "S-READ-01"]
//! route = "dst"
//!
//! A child's id on the wire is its parent's, a dot and its own part, and a request reaches the group's actor from that id alone.
//! So the line an order's move made is read, moved and paged by its id over the production API, in its order's one log, under
//! the read door, and a root's id may hold a dot. What no commit wrote is absent, whichever part of the id is missing. Under
//! the seed's faults, what a read says of a line is what its order's log holds.
use super::groups::{
    GroupsWorld, get, its_actor, line_in_the_log, moved, moves_in_the_log, order_with_a_line, ran, record_path, served,
    status_said, under_the_seeds_faults,
};
use super::world::{Claims, Stop, goes, refused, shown, variant};
use crate::Ending;

const ANN: &str = "subject-ann-2121";
const WORK: u64 = 4;

fn script(world: &mut GroupsWorld, seed: u64) -> Result<(), Stop> {
    let (ann, app, site) = served(world, seed, ANN)?;
    let added = order_with_a_line(world, &app, &ann, "o1", ("l1", "red"))?;
    let actor = its_actor(&added)?;
    if !actor.ends_with("Order-o1") {
        return Err(format!("an order's move ran in {actor}").into());
    }

    // The line its move made, read by the id the wire gives it: its order's actor answers, and it says what it holds.
    let line = record_path(&app, "Line", "o1.l1");
    let read = world.http_until_told(&get(&line, &ann))?;
    goes(&read, "a read of a line by its id")?;
    if its_actor(&read)? != actor {
        return Err(format!("a line is read from another actor: {}", shown(&read)).into());
    }
    if status_said(&read).as_deref() != Some("Placed") || !String::from_utf8_lossy(&read.body).contains("red") {
        return Err(format!("a line's read does not say what it holds: {}", shown(&read)).into());
    }

    // A page of its history, and a move by its id alone, which lands in the same one log.
    let page = world.http_until_told(&get(&format!("{line}/$history"), &ann))?;
    goes(&page, "a page of a line's history")?;
    let packed = moved(world, &app, ("Line", "o1.l1", "pack"), &ann, "{}")?;
    goes(&packed, "a line's move by its id")?;
    if its_actor(&packed)? != actor {
        return Err(format!("a line's move ran in another actor: {}", shown(&packed)).into());
    }
    let read = world.http_until_told(&get(&line, &ann))?;
    if status_said(&read).as_deref() != Some("Packed") {
        return Err(format!("a line's move does not show in its read: {}", shown(&read)).into());
    }
    let moves = moves_in_the_log(world, &actor)?;
    if moves != ["open_order", "add_line", "pack"] {
        return Err(format!("the order's one log holds {moves:?}").into());
    }

    // What no commit wrote is absent, whichever part of its id is missing, and writes nothing.
    for id in ["o1.none", "none.l1", "o1.l1.none"] {
        let absent = world.http_until_told(&get(&record_path(&app, "Line", id), &ann))?;
        refused(&absent, "no_such_record", &format!("a read of the line {id}"))?;
        let nothing = moved(world, &app, ("Line", id, "pack"), &ann, "{}")?;
        refused(&nothing, "no_such_record", &format!("a move of the line {id}"))?;
    }
    if moves_in_the_log(world, &actor)? != moves {
        return Err("what found nothing wrote to the order's log".into());
    }

    // A part with a dot in it, or none, makes no child, so what an id's parts say can be read back: nothing is written.
    for part in ["x.y", ""] {
        let body = format!(r#"{{"part":"{part}","sku":"no-sku"}}"#);
        let made = moved(world, &app, ("Order", "o1", "add_line"), &ann, &body)?;
        refused(&made, "effect", &format!("a line under the part {part:?}"))?;
    }
    if moves_in_the_log(world, &actor)? != moves {
        return Err("a part that makes no child wrote to the order's log".into());
    }

    // A root's id may hold a dot, and its line is its own: another order's id is no prefix of it.
    let dotted = order_with_a_line(world, &app, &ann, "o1.b", ("l1", "blue"))?;
    if its_actor(&dotted)? == actor {
        return Err("an order whose id holds a dot shares its actor with another".into());
    }
    let read = world.http_until_told(&get(&record_path(&app, "Line", "o1.b.l1"), &ann))?;
    goes(&read, "a read of a line of an order whose id holds a dot")?;
    if !String::from_utf8_lossy(&read.body).contains("blue") {
        return Err(format!("that line reads as another: {}", shown(&read)).into());
    }

    // The door decides a line on its own statements: an agent no read statement lets in hears so.
    let agent = site.signed(&Claims::of("records", ANN, world.now_ms()).by_program("a-program"));
    let barred = world.http_until_told(&get(&line, &agent))?;
    refused(&barred, "not_allowed", "a line's read by one no statement lets read it")?;

    // Under the seed's faults, what a read says of a line is what its order's log holds.
    under_the_seeds_faults(world, &app, &ann, WORK)?;
    let actors = actor
        .strip_suffix("Order-o1")
        .ok_or("the order's actor changed its name")?
        .to_owned();
    for at in 0..WORK {
        let (order, id) = (format!("w{at}"), format!("w{at}.l"));
        let in_the_log = line_in_the_log(world, &format!("{actors}Order-{order}"), &id)?;
        let read = world.http_until_told(&get(&record_path(&app, "Line", &id), &ann))?;
        match in_the_log {
            None => refused(&read, "no_such_record", &format!("the line {id} no commit wrote"))?,
            Some(status) => {
                goes(&read, &format!("the line {id} a commit wrote"))?;
                let wanted = if status == variant("Packed") {
                    "Packed"
                } else {
                    "Placed"
                };
                if status_said(&read).as_deref() != Some(wanted) {
                    return Err(format!("{id}'s log says {status:?} and its read {}", shown(&read)).into());
                }
            }
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
