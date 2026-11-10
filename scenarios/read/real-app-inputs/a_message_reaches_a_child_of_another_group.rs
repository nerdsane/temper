//! covers = ["S-WORK-05"]
//! route = "dst"
//!
//! A message names its receiver by the record's id, and a send reads that id as the door does: a shipment's move packs a line
//! of an order in another actor, whose one log decides it once. An actor named for a line's own id is never made. Its id is the
//! one the wire gives a child, written by the step and by the caller alike, and it is what the shipment's input holds.
use super::groups::{
    GroupsWorld, get, its_actor, moved, order_with_a_line, ran, record_path, served, status_said,
    under_the_seeds_faults,
};
use super::world::{Stop, goes, shown};
use crate::Ending;

const ANN: &str = "subject-ann-5151";
const WORK: u64 = 2;
/// How long a shipment's message is given to land, in the leases a world passes at once.
const MOST_WAITS: usize = 12;

fn script(world: &mut GroupsWorld, seed: u64) -> Result<(), Stop> {
    let (ann, app, _) = served(world, seed, ANN)?;
    let added = order_with_a_line(world, &app, &ann, "o3", ("l1", "red"))?;
    let order_actor = its_actor(&added)?;
    let made = moved(world, &app, ("Shipment", "s1", "load_up"), &ann, "{}")?;
    goes(&made, "a shipment's first move")?;

    let sent = moved(world, &app, ("Shipment", "s1", "send_off"), &ann, r#"{"line":"o3.l1"}"#)?;
    goes(&sent, "a shipment's move that sends to a line")?;

    let line = record_path(&app, "Line", "o3.l1");
    let mut read = world.http_until_told(&get(&line, &ann))?;
    for _ in 0..MOST_WAITS {
        if status_said(&read).as_deref() == Some("Packed") {
            break;
        }
        world.time_passes()?;
        read = world.http_until_told(&get(&line, &ann))?;
    }
    if status_said(&read).as_deref() != Some("Packed") {
        return Err(format!("a message to a line never landed: {}", shown(&read)).into());
    }

    // It landed once, in the order's one log.
    let log = world.log_of(&order_actor)?;
    let packed = log.iter().filter(|commit| commit.action.as_str() == "pack").count();
    if packed != 1 {
        return Err(format!("the order's log holds {packed} moves of that line").into());
    }

    under_the_seeds_faults(world, &app, &ann, WORK)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
