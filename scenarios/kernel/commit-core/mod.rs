//! One move, one commit (S-COMMIT-01), on the real machine through the simulator.
use crate::Entry;

mod a_commit_holds_each_follow_on_as_declared;
mod a_commit_stamps_each_record_it_writes_once;
mod a_failure_says_its_own_sentence;
mod a_fire_commits_its_writes_and_follow_ons;
mod a_fire_is_checked_at_the_position_it_fills;
mod a_fire_is_one_append_of_the_whole_move;
mod a_fire_takes_what_its_arming_stored;
mod a_fire_that_arms_itself_keeps_firing;
mod a_guard_means_what_it_says;
mod a_kernel_commit_holds_its_time_due_and_bundle;
mod a_long_log_is_read_whole;
mod a_move_is_refused_by_what_its_app_declares;
mod a_read_finds_only_the_record_it_names;
mod a_repeat_must_ask_what_its_first_asked;
mod a_row_reads_back_as_it_was_written;
mod a_row_stays_once_written;
mod a_rule_refuses_what_would_break_it;
mod a_time_off_the_calendar_is_no_effects_fault;
mod an_action_takes_only_its_closed_input;
mod an_actor_in_no_scope_serves_nothing;
mod answers_hold_under_heavy_load;
pub mod books;
mod commit_holds_the_whole_move;
mod commit_time_never_goes_back;
mod every_move_is_checked_at_the_position_it_fills;
mod fires;
mod kernel_commit_is_one_append_as_the_platform;
#[allow(clippy::type_complexity)]
pub mod orders;
mod spawned_children_land_in_their_parents_commit;
mod timer_lands_in_the_commit_that_arms_it;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_guard_means_what_it_says",
        run: a_guard_means_what_it_says::run,
    },
    Entry {
        name: "a_failure_says_its_own_sentence",
        run: a_failure_says_its_own_sentence::run,
    },
    Entry {
        name: "a_repeat_must_ask_what_its_first_asked",
        run: a_repeat_must_ask_what_its_first_asked::run,
    },
    Entry {
        name: "an_actor_in_no_scope_serves_nothing",
        run: an_actor_in_no_scope_serves_nothing::run,
    },
    Entry {
        name: "a_time_off_the_calendar_is_no_effects_fault",
        run: a_time_off_the_calendar_is_no_effects_fault::run,
    },
    Entry {
        name: "a_read_finds_only_the_record_it_names",
        run: a_read_finds_only_the_record_it_names::run,
    },
    Entry {
        name: "an_action_takes_only_its_closed_input",
        run: an_action_takes_only_its_closed_input::run,
    },
    Entry {
        name: "a_row_reads_back_as_it_was_written",
        run: a_row_reads_back_as_it_was_written::run,
    },
    Entry {
        name: "a_long_log_is_read_whole",
        run: a_long_log_is_read_whole::run,
    },
    Entry {
        name: "a_fire_that_arms_itself_keeps_firing",
        run: a_fire_that_arms_itself_keeps_firing::run,
    },
    Entry {
        name: "a_fire_takes_what_its_arming_stored",
        run: a_fire_takes_what_its_arming_stored::run,
    },
    Entry {
        name: "a_commit_stamps_each_record_it_writes_once",
        run: a_commit_stamps_each_record_it_writes_once::run,
    },
    Entry {
        name: "a_commit_holds_each_follow_on_as_declared",
        run: a_commit_holds_each_follow_on_as_declared::run,
    },
    Entry {
        name: "a_rule_refuses_what_would_break_it",
        run: a_rule_refuses_what_would_break_it::run,
    },
    Entry {
        name: "answers_hold_under_heavy_load",
        run: answers_hold_under_heavy_load::run,
    },
    Entry {
        name: "timer_lands_in_the_commit_that_arms_it",
        run: timer_lands_in_the_commit_that_arms_it::run,
    },
    Entry {
        name: "spawned_children_land_in_their_parents_commit",
        run: spawned_children_land_in_their_parents_commit::run,
    },
    Entry {
        name: "commit_time_never_goes_back",
        run: commit_time_never_goes_back::run,
    },
    Entry {
        name: "commit_holds_the_whole_move",
        run: commit_holds_the_whole_move::run,
    },
    Entry {
        name: "kernel_commit_is_one_append_as_the_platform",
        run: kernel_commit_is_one_append_as_the_platform::run,
    },
    Entry {
        name: "every_move_is_checked_at_the_position_it_fills",
        run: every_move_is_checked_at_the_position_it_fills::run,
    },
    Entry {
        name: "a_fire_is_one_append_of_the_whole_move",
        run: a_fire_is_one_append_of_the_whole_move::run,
    },
    Entry {
        name: "a_fire_commits_its_writes_and_follow_ons",
        run: a_fire_commits_its_writes_and_follow_ons::run,
    },
    Entry {
        name: "a_kernel_commit_holds_its_time_due_and_bundle",
        run: a_kernel_commit_holds_its_time_due_and_bundle::run,
    },
    Entry {
        name: "a_row_stays_once_written",
        run: a_row_stays_once_written::run,
    },
    Entry {
        name: "a_fire_is_checked_at_the_position_it_fills",
        run: a_fire_is_checked_at_the_position_it_fills::run,
    },
    Entry {
        name: "a_move_is_refused_by_what_its_app_declares",
        run: a_move_is_refused_by_what_its_app_declares::run,
    },
];
