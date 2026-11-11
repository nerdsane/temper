//! Retries return the first receipt (S-COMMIT-03), on the real machine through the simulator.
use crate::Entry;

mod a_caller_cannot_take_a_kernel_key;
mod a_kernel_move_keeps_a_digest_of_its_cause;
mod a_key_and_a_trace_stop_at_their_types;
mod a_key_belongs_to_the_actor_it_reaches;
mod a_platform_key_from_another_caller_is_a_conflict;
mod a_platform_key_with_another_body_is_a_conflict;
mod a_repeat_comes_before_if_match_and_a_pin;
mod a_repeat_crosses_an_answered_deploy;
mod a_repeat_gets_its_first_receipt;
mod a_write_without_a_key_is_refused;
mod accounts;
mod follow_ons_keep_keys_of_their_own;
mod keys_stay_out_of_record_state;
mod past_the_window_a_repeat_is_new;
mod platform_keys;
mod same_key_another_write_is_a_typed_conflict;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_key_and_a_trace_stop_at_their_types",
        run: a_key_and_a_trace_stop_at_their_types::run,
    },
    Entry {
        name: "a_repeat_gets_its_first_receipt",
        run: a_repeat_gets_its_first_receipt::run,
    },
    Entry {
        name: "same_key_another_write_is_a_typed_conflict",
        run: same_key_another_write_is_a_typed_conflict::run,
    },
    Entry {
        name: "a_write_without_a_key_is_refused",
        run: a_write_without_a_key_is_refused::run,
    },
    Entry {
        name: "keys_stay_out_of_record_state",
        run: keys_stay_out_of_record_state::run,
    },
    Entry {
        name: "a_repeat_comes_before_if_match_and_a_pin",
        run: a_repeat_comes_before_if_match_and_a_pin::run,
    },
    Entry {
        name: "a_key_belongs_to_the_actor_it_reaches",
        run: a_key_belongs_to_the_actor_it_reaches::run,
    },
    Entry {
        name: "follow_ons_keep_keys_of_their_own",
        run: follow_ons_keep_keys_of_their_own::run,
    },
    Entry {
        name: "a_caller_cannot_take_a_kernel_key",
        run: a_caller_cannot_take_a_kernel_key::run,
    },
    Entry {
        name: "a_kernel_move_keeps_a_digest_of_its_cause",
        run: a_kernel_move_keeps_a_digest_of_its_cause::run,
    },
    Entry {
        name: "past_the_window_a_repeat_is_new",
        run: past_the_window_a_repeat_is_new::run,
    },
    Entry {
        name: "a_platform_key_with_another_body_is_a_conflict",
        run: a_platform_key_with_another_body_is_a_conflict::run,
    },
    Entry {
        name: "a_platform_key_from_another_caller_is_a_conflict",
        run: a_platform_key_from_another_caller_is_a_conflict::run,
    },
];

/// This folder's known-failing facts (`crate::known`): strict checks restored from main's history that fail on today's
/// code, kept out of `--list` until what each waits on is settled.
pub const KNOWN_FAILING: &[crate::known::KnownFailing] = &[crate::known::KnownFailing {
    scenario: "a_repeat_crosses_an_answered_deploy",
    run: a_repeat_crosses_an_answered_deploy::run,
    fact: "a deploy is answered once each node serving the app has adopted it or lost its lease (S-EVOLVE-03)",
    seed: 0,
    every_seed: false,
    fails_with: &["the deploy of the version after was never answered"],
    description: "DST-FINDINGS 166: on a cluster of three the deploy commits and AnswerOf says Waiting for good on seeds 0, 5, 6, 9, 10, 11, 16, 17 and 19 of 0-19, since beyond one node the barrier waits on cluster-and-barrier (docs/NOT-WIRED.md); a_repeat_comes_before_if_match_and_a_pin with the deploy's answer waited for again (history row 89, dd406550b)",
}];
