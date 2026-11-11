//! The one read door (S-READ-01), on the real machine under its real door, through the simulator.
use crate::Entry;

mod a_node_asks_its_grants_again_by_its_own_clock;
mod a_node_asks_its_grants_on_each_commit_it_confirms;
mod a_read_is_decided_for_who_asks;
mod orders_under_a_door;
mod reads_and_guards_go_through_the_door;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_node_asks_its_grants_again_by_its_own_clock",
        run: a_node_asks_its_grants_again_by_its_own_clock::run,
    },
    Entry {
        name: "a_node_asks_its_grants_on_each_commit_it_confirms",
        run: a_node_asks_its_grants_on_each_commit_it_confirms::run,
    },
    Entry {
        name: "a_read_is_decided_for_who_asks",
        run: a_read_is_decided_for_who_asks::run,
    },
    Entry {
        name: "reads_and_guards_go_through_the_door",
        run: reads_and_guards_go_through_the_door::run,
    },
];
