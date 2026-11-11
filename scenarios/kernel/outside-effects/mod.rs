//! Outside effects run after the commit, through the egress door, and those that may repeat say so
//! (S-WORK-07, S-DOOR-12), on the real machine through the simulator.
use crate::Entry;

mod a_nodes_ask_ends_at_its_limit;
mod a_query_that_does_not_settle_lets_the_resend_go;
mod a_stuck_call_delays_only_its_own_record;
mod an_answer_no_statement_permits_writes_nothing;
mod at_most_once_is_never_sent_twice;
mod each_answer_takes_its_own_path;
mod each_destination_holds_its_own_deadline;
mod effect_key_is_stored_and_kept_on_every_attempt;
mod effect_leaves_only_after_its_commit_is_confirmed;
mod every_asked_effect_reaches_the_door;
mod every_repeat_carries_its_label;
mod final_outcome_is_never_performed_again;
mod new_holder_journals_a_start_with_no_end_unknown;
mod one_effect_per_record_in_flight;
mod retries_end_inside_every_window;
mod retry_wakes_by_a_seam_timer_through_a_restart;
mod status_query_settles_an_unknown_before_any_resend;
// What only the scenario left out of this push reads, until its fix lands.
#[allow(dead_code)]
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "an_answer_no_statement_permits_writes_nothing",
        run: an_answer_no_statement_permits_writes_nothing::run,
    },
    Entry {
        name: "effect_leaves_only_after_its_commit_is_confirmed",
        run: effect_leaves_only_after_its_commit_is_confirmed::run,
    },
    Entry {
        name: "effect_key_is_stored_and_kept_on_every_attempt",
        run: effect_key_is_stored_and_kept_on_every_attempt::run,
    },
    Entry {
        name: "new_holder_journals_a_start_with_no_end_unknown",
        run: new_holder_journals_a_start_with_no_end_unknown::run,
    },
    Entry {
        name: "each_answer_takes_its_own_path",
        run: each_answer_takes_its_own_path::run,
    },
    Entry {
        name: "at_most_once_is_never_sent_twice",
        run: at_most_once_is_never_sent_twice::run,
    },
    Entry {
        name: "retries_end_inside_every_window",
        run: retries_end_inside_every_window::run,
    },
    Entry {
        name: "retry_wakes_by_a_seam_timer_through_a_restart",
        run: retry_wakes_by_a_seam_timer_through_a_restart::run,
    },
    Entry {
        name: "each_destination_holds_its_own_deadline",
        run: each_destination_holds_its_own_deadline::run,
    },
    Entry {
        name: "one_effect_per_record_in_flight",
        run: one_effect_per_record_in_flight::run,
    },
    Entry {
        name: "final_outcome_is_never_performed_again",
        run: final_outcome_is_never_performed_again::run,
    },
    Entry {
        name: "every_repeat_carries_its_label",
        run: every_repeat_carries_its_label::run,
    },
    Entry {
        name: "status_query_settles_an_unknown_before_any_resend",
        run: status_query_settles_an_unknown_before_any_resend::run,
    },
    Entry {
        name: "a_query_that_does_not_settle_lets_the_resend_go",
        run: a_query_that_does_not_settle_lets_the_resend_go::run,
    },
    Entry {
        name: "every_asked_effect_reaches_the_door",
        run: every_asked_effect_reaches_the_door::run,
    },
    Entry {
        name: "a_stuck_call_delays_only_its_own_record",
        run: a_stuck_call_delays_only_its_own_record::run,
    },
    Entry {
        name: "a_nodes_ask_ends_at_its_limit",
        run: a_nodes_ask_ends_at_its_limit::run,
    },
];
