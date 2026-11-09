//! Outcomes that never claim more than the kernel knows (S-COMMIT-02), replay that folds what was stored
//! (S-COMMIT-05) and confirmed moves that survive the loss of a node and its disk (S-LOG-02), on the real
//! machine through the simulator.
use crate::Entry;

mod a_copied_frame_changes_no_answer;
mod a_copy_outlasts_the_boots_a_node_remembers;
mod a_copy_read_while_its_first_runs;
mod answers_name_their_actor_and_position;
mod armed_work_takes_what_its_commit_stored;
mod blocked_reply_is_unknown_never_failed;
mod confirmed_moves_survive_losing_any_node_and_its_disk;
mod each_attempt_answers_for_itself;
mod effect_that_cannot_apply_is_refused_by_name;
mod every_call_ends_once_the_faults_end;
mod failed_read_is_never_absent_or_a_create;
mod failures_hold_a_code_and_a_fixed_sentence;
mod missing_value_reads_one_way_under_a_newer_bundle;
mod outcomes_tell_the_truth_under_faults;
mod receipts_and_reads_wait_for_the_bucket;
mod replay_folds_under_the_seeds_faults;
mod replay_folds_what_was_stored_under_a_newer_bundle;
mod shipping;
mod truth;
mod unreadable_commit_row_fails_the_request;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "each_attempt_answers_for_itself",
        run: each_attempt_answers_for_itself::run,
    },
    Entry {
        name: "a_copied_frame_changes_no_answer",
        run: a_copied_frame_changes_no_answer::run,
    },
    Entry {
        name: "a_copy_outlasts_the_boots_a_node_remembers",
        run: a_copy_outlasts_the_boots_a_node_remembers::run,
    },
    Entry {
        name: "a_copy_read_while_its_first_runs",
        run: a_copy_read_while_its_first_runs::run,
    },
    Entry {
        name: "every_call_ends_once_the_faults_end",
        run: every_call_ends_once_the_faults_end::run,
    },
    Entry {
        name: "failed_read_is_never_absent_or_a_create",
        run: failed_read_is_never_absent_or_a_create::run,
    },
    Entry {
        name: "blocked_reply_is_unknown_never_failed",
        run: blocked_reply_is_unknown_never_failed::run,
    },
    Entry {
        name: "outcomes_tell_the_truth_under_faults",
        run: outcomes_tell_the_truth_under_faults::run,
    },
    Entry {
        name: "effect_that_cannot_apply_is_refused_by_name",
        run: effect_that_cannot_apply_is_refused_by_name::run,
    },
    Entry {
        name: "failures_hold_a_code_and_a_fixed_sentence",
        run: failures_hold_a_code_and_a_fixed_sentence::run,
    },
    Entry {
        name: "answers_name_their_actor_and_position",
        run: answers_name_their_actor_and_position::run,
    },
    Entry {
        name: "unreadable_commit_row_fails_the_request",
        run: unreadable_commit_row_fails_the_request::run,
    },
    Entry {
        name: "replay_folds_what_was_stored_under_a_newer_bundle",
        run: replay_folds_what_was_stored_under_a_newer_bundle::run,
    },
    Entry {
        name: "replay_folds_under_the_seeds_faults",
        run: replay_folds_under_the_seeds_faults::run,
    },
    Entry {
        name: "missing_value_reads_one_way_under_a_newer_bundle",
        run: missing_value_reads_one_way_under_a_newer_bundle::run,
    },
    Entry {
        name: "armed_work_takes_what_its_commit_stored",
        run: armed_work_takes_what_its_commit_stored::run,
    },
    Entry {
        name: "receipts_and_reads_wait_for_the_bucket",
        run: receipts_and_reads_wait_for_the_bucket::run,
    },
    Entry {
        name: "confirmed_moves_survive_losing_any_node_and_its_disk",
        run: confirmed_moves_survive_losing_any_node_and_its_disk::run,
    },
];
