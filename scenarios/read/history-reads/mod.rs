//! A record's history, a page at a time (S-READ-05), on the real machine under its real door, through the simulator.
use crate::Entry;

mod a_page_at_the_windows_edge_says_so;
mod a_page_shows_what_the_door_lets_through;
mod a_page_stops_where_its_decision_was_made;
mod a_page_the_store_cannot_serve_is_retryable;
mod history_is_the_log_and_not_memory;
mod orders_with_history;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_page_stops_where_its_decision_was_made",
        run: a_page_stops_where_its_decision_was_made::run,
    },
    Entry {
        name: "history_is_the_log_and_not_memory",
        run: history_is_the_log_and_not_memory::run,
    },
    Entry {
        name: "a_page_shows_what_the_door_lets_through",
        run: a_page_shows_what_the_door_lets_through::run,
    },
    Entry {
        name: "a_page_the_store_cannot_serve_is_retryable",
        run: a_page_the_store_cannot_serve_is_retryable::run,
    },
    Entry {
        name: "a_page_at_the_windows_edge_says_so",
        run: a_page_at_the_windows_edge_says_so::run,
    },
];
