//! The door's checks of what it connects to (S-DOOR-08), each through the real door over the simulator's
//! outside world.
use crate::Entry;

mod door_checks_every_redirect_hop;
mod door_checks_the_address_it_reached;
mod door_drops_a_supplied_host_header;
mod door_parses_a_destination_once;
mod door_refusal_goes_to_the_next_move;
mod door_refuses_private_addresses_in_any_form;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "door_refuses_private_addresses_in_any_form",
        run: door_refuses_private_addresses_in_any_form::run,
    },
    Entry {
        name: "door_checks_the_address_it_reached",
        run: door_checks_the_address_it_reached::run,
    },
    Entry {
        name: "door_checks_every_redirect_hop",
        run: door_checks_every_redirect_hop::run,
    },
    Entry {
        name: "door_parses_a_destination_once",
        run: door_parses_a_destination_once::run,
    },
    Entry {
        name: "door_drops_a_supplied_host_header",
        run: door_drops_a_supplied_host_header::run,
    },
    Entry {
        name: "door_refusal_goes_to_the_next_move",
        run: door_refusal_goes_to_the_next_move::run,
    },
];
