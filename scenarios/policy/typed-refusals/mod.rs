//! What a refused caller reads, and how it asks (S-POLICY-06), on the real machine under its real door, through the
//! simulator. The entry's own route is QA: these hold the machine's half of it.
use crate::Entry;

mod a_forbid_names_its_statement;
mod a_refusal_says_nothing_its_caller_may_not_read;
mod a_state_and_a_guard_say_what_would_pass;
mod an_ask_files_one_decision;
mod an_ask_hears_what_its_move_would;
mod desk;
mod no_statement_says_who_would_pass;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_forbid_names_its_statement",
        run: a_forbid_names_its_statement::run,
    },
    Entry {
        name: "no_statement_says_who_would_pass",
        run: no_statement_says_who_would_pass::run,
    },
    Entry {
        name: "a_state_and_a_guard_say_what_would_pass",
        run: a_state_and_a_guard_say_what_would_pass::run,
    },
    Entry {
        name: "a_refusal_says_nothing_its_caller_may_not_read",
        run: a_refusal_says_nothing_its_caller_may_not_read::run,
    },
    Entry {
        name: "an_ask_files_one_decision",
        run: an_ask_files_one_decision::run,
    },
    Entry {
        name: "an_ask_hears_what_its_move_would",
        run: an_ask_hears_what_its_move_would::run,
    },
];
