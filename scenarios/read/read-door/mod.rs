//! The one read door (S-READ-01), on the real machine under its real door, through the simulator.
use crate::Entry;

mod orders_under_a_door;
mod reads_and_guards_go_through_the_door;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "reads_and_guards_go_through_the_door",
    run: reads_and_guards_go_through_the_door::run,
}];
