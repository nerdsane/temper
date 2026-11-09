//! A module runs on a node (S-MODULE-04, S-MODULE-05, S-MODULE-09), each call journaling how it ended (S-WORK-09,
//! S-COMMIT-05), on the real machine through the simulator, with the real host running what admission compiled.
use crate::Entry;

mod a_call_cut_off_runs_again_and_ends_once;
mod a_refused_artefact_stops_its_app_alone;
mod an_answer_is_stored_and_no_restart_runs_it_again;
mod an_input_with_no_value_starts_no_call;
mod each_way_a_call_fails_takes_its_path;
mod every_call_is_a_fresh_instance_on_any_node;
mod modules;
mod under_faults_each_call_ends_once;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "under_faults_each_call_ends_once",
        run: under_faults_each_call_ends_once::run,
    },
    Entry {
        name: "each_way_a_call_fails_takes_its_path",
        run: each_way_a_call_fails_takes_its_path::run,
    },
    Entry {
        name: "an_input_with_no_value_starts_no_call",
        run: an_input_with_no_value_starts_no_call::run,
    },
    Entry {
        name: "every_call_is_a_fresh_instance_on_any_node",
        run: every_call_is_a_fresh_instance_on_any_node::run,
    },
    Entry {
        name: "an_answer_is_stored_and_no_restart_runs_it_again",
        run: an_answer_is_stored_and_no_restart_runs_it_again::run,
    },
    Entry {
        name: "a_call_cut_off_runs_again_and_ends_once",
        run: a_call_cut_off_runs_again_and_ends_once::run,
    },
    Entry {
        name: "a_refused_artefact_stops_its_app_alone",
        run: a_refused_artefact_stops_its_app_alone::run,
    },
];
