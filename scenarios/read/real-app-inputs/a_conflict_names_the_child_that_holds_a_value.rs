//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A move that would give a value another record holds is a typed conflict, which names that record when its caller may read
//! it (S-READ-01). The holder here is a child, in an actor named for its parent, so nothing in that actor's name says which
//! record it is: the conflict asks that actor, whose door decides on the record that holds the value. A caller its door
//! stops hears only that the value is held, and so does one it lets read the line but not the key's fields, since naming
//! the line would tell it the line holds that value. Under the seed's faults two orders ask for each sku, and once they
//! are over, each asked again under its own key is told what it came to: one line holds each sku, and the other order
//! hears that it is held.
use super::groups::{GroupsWorld, get, moved, order_with_a_line, ran, record_path, served, status_said};
use super::world::{AGENT_KIND_CLAIM, Claims, REVIEWER, Stop, Work, goes, move_path, refused, said, shown};
use crate::Ending;

const ANN: &str = "subject-ann-4141";
const WORK: u64 = 3;

fn script(world: &mut GroupsWorld, seed: u64) -> Result<(), Stop> {
    let (ann, app, site) = served(world, seed, ANN)?;
    order_with_a_line(world, &app, &ann, "o1", ("l1", "red"))?;
    order_with_a_line(world, &app, &ann, "o1b", ("l2", "green"))?;
    let second = moved(world, &app, ("Order", "o2", "open_order"), &ann, "{}")?;
    goes(&second, "a second order")?;

    // Its caller may read the line that holds it, so it hears which.
    let body = r#"{"part":"l1","sku":"red"}"#;
    let taken = moved(world, &app, ("Order", "o2", "add_line"), &ann, body)?;
    refused(&taken, "key_held", "a line whose sku another line holds")?;
    if said(&taken, "by").as_deref() != Some("o1.l1") {
        return Err(format!(
            "a conflict should name the line that holds it, and said {}",
            shown(&taken)
        )
        .into());
    }

    // A program no read statement lets in moves the order, and hears only that it is held.
    let agent = site.signed(&Claims::of("records", ANN, world.now_ms()).by_program("a-program"));
    let barred = moved(
        world,
        &app,
        ("Order", "o2", "add_line"),
        &agent,
        r#"{"part":"l3","sku":"red"}"#,
    )?;
    refused(
        &barred,
        "key_held",
        "a line whose sku another holds, by one who can't read that line",
    )?;
    if String::from_utf8_lossy(&barred.body).contains("o1.l1") {
        return Err(format!("a conflict named a record to one who can't read it: {}", shown(&barred)).into());
    }

    // A reviewer may read the line's status and not its sku, and hears only that the sku is held.
    let reviewer = site.signed(
        &Claims::of("records", ANN, world.now_ms())
            .by_program("a-program")
            .saying(AGENT_KIND_CLAIM, REVIEWER),
    );
    let seen = world.http_until_told(&get(&record_path(&app, "Line", "o1.l1"), &reviewer))?;
    goes(&seen, "a reviewer's read of a line")?;
    if status_said(&seen).as_deref() != Some("Placed") || said(&seen, "sku").is_some() {
        return Err(format!(
            "a reviewer should read a line's status and not its sku, and read {}",
            shown(&seen)
        )
        .into());
    }
    let unseen = moved(
        world,
        &app,
        ("Order", "o2", "add_line"),
        &reviewer,
        r#"{"part":"l4","sku":"red"}"#,
    )?;
    refused(
        &unseen,
        "key_held",
        "a line whose sku another holds, by one who may read that line and not its sku",
    )?;
    if String::from_utf8_lossy(&unseen.body).contains("o1.l1") {
        return Err(format!(
            "a conflict named the line that holds a sku to one who may not read its sku: {}",
            shown(&unseen)
        )
        .into());
    }

    // A free sku goes through for the same order: the conflict left nothing.
    let free = moved(
        world,
        &app,
        ("Order", "o2", "add_line"),
        &ann,
        r#"{"part":"l1","sku":"blue"}"#,
    )?;
    goes(&free, "a line under a value no one holds")?;

    // Under the seed's faults, two orders ask for each sku, each asked twice under its own key, and one line is packed.
    let mut work = Vec::new();
    let mut asked = Vec::new();
    for at in 0..WORK {
        let sku = format!("sku-{at}");
        let mut each = Vec::new();
        for order in [format!("w{at}"), format!("v{at}")] {
            let line = format!("{order}.l");
            let open = world.post(&move_path(&app, "Order", &order, "open_order"), Some(&ann), "{}");
            let body = format!(r#"{{"part":"l","sku":"{sku}"}}"#);
            let add = world.post(&move_path(&app, "Order", &order, "add_line"), Some(&ann), &body);
            for request in [&open, &add, &open, &add] {
                work.push(Work::good(request));
            }
            each.push((line, open, add));
        }
        let pack = world.post(&move_path(&app, "Line", &format!("w{at}.l"), "pack"), Some(&ann), "{}");
        work.push(Work::good(&pack));
        work.push(Work::good(&pack));
        work.push(Work::good(&get(&record_path(&app, "Line", &format!("w{at}.l")), &ann)));
        asked.push((sku, each));
    }
    world.under_faults(work)?;

    // Once they are over, each is asked again under its own key until it is told: exactly one line holds each sku, and
    // the other order was told the sku is held.
    for (sku, each) in &asked {
        let mut holders = Vec::new();
        for (line, open, add) in each {
            goes(
                &world.http_until_told(open)?,
                &format!("the order of {line}, asked again"),
            )?;
            let added = world.http_until_told(add)?;
            if (200..300).contains(&added.status) {
                holders.push(line.clone());
            } else {
                refused(
                    &added,
                    "key_held",
                    &format!("{line}, asked again for {sku}, which another order asked for"),
                )?;
            }
            let read = world.http_until_told(&get(&record_path(&app, "Line", line), &ann))?;
            let holds = (200..300).contains(&read.status) && said(&read, "sku").as_deref() == Some(sku.as_str());
            if holds != holders.contains(line) {
                return Err(format!(
                    "{line} was told {} for {sku}, and a read of it says {}",
                    shown(&added),
                    shown(&read)
                )
                .into());
            }
        }
        if holders.len() != 1 {
            return Err(format!(
                "two orders asked for {sku}, and {holders:?} hold it, where exactly one line does"
            )
            .into());
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
