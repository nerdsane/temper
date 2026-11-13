//! One meaning (S-VERIFY-05): the step over solver terms against the step over values on every move the
//! simulator drives, and the fixture's readings against a key written by hand.
use crate::Entry;

mod a_second_meaning_fails_the_run;
mod fixture;
#[path = "../../../checks/one-meaning/fixture_app.rs"]
mod fixture_app;
#[path = "../../../checks/one-meaning/fixture_key.rs"]
mod fixture_key;
mod fixture_readings_match_the_key;
mod terms_and_values_agree_on_every_move;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_second_meaning_fails_the_run",
        run: a_second_meaning_fails_the_run::run,
    },
    Entry {
        name: "fixture_readings_match_the_key",
        run: fixture_readings_match_the_key::run,
    },
    Entry {
        name: "terms_and_values_agree_on_every_move",
        run: terms_and_values_agree_on_every_move::run,
    },
];
