//! The door's checks of what it connects to (S-DOOR-08), each through the real door over the simulator's
//! outside world.
use crate::Entry;

mod a_cut_handshake_is_no_connection;
mod door_a_redirect_asks_what_its_status_says;
mod door_checks_every_redirect_hop;
mod door_checks_the_address_it_reached;
mod door_drops_a_supplied_host_header;
mod door_parses_a_destination_once;
mod door_reads_a_path_as_its_far_side_would;
mod door_refusal_goes_to_the_next_move;
mod door_refuses_a_certificate_it_cannot_trust;
mod door_refuses_every_address_a_name_gives;
mod door_refuses_private_addresses_in_any_form;
mod door_says_failed_only_when_nothing_left;
mod door_says_why_the_one_parse_refused;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "door_says_why_the_one_parse_refused",
        run: door_says_why_the_one_parse_refused::run,
    },
    Entry {
        name: "door_refuses_every_address_a_name_gives",
        run: door_refuses_every_address_a_name_gives::run,
    },
    Entry {
        name: "door_says_failed_only_when_nothing_left",
        run: door_says_failed_only_when_nothing_left::run,
    },
    Entry {
        name: "door_refuses_a_certificate_it_cannot_trust",
        run: door_refuses_a_certificate_it_cannot_trust::run,
    },
    Entry {
        name: "a_cut_handshake_is_no_connection",
        run: a_cut_handshake_is_no_connection::run,
    },
    Entry {
        name: "door_reads_a_path_as_its_far_side_would",
        run: door_reads_a_path_as_its_far_side_would::run,
    },
    Entry {
        name: "door_a_redirect_asks_what_its_status_says",
        run: door_a_redirect_asks_what_its_status_says::run,
    },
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
