//! Every follow-on ends in a journaled outcome (S-WORK-09), and runs from the log and never from the request
//! (S-WORK-15), on the real machine through the simulator.
use crate::Entry;

mod a_message_reaches_the_name_the_door_gives_its_receiver;
mod a_message_to_an_id_two_types_share_reaches_its_own_type;
mod an_intent_that_cannot_run_yet_is_not_lost;
mod every_follow_on_ends_once_under_faults;
mod failed_receiver_is_never_a_refusal;
mod fan_out_is_not_cut_at_an_invented_limit;
mod message_no_receiver_answers_ends_unknown;
mod messages_land_in_their_senders_log_order;
mod parcels;
mod refusal_behind_a_success_is_journaled;
mod refused_intent_and_fire_are_journaled_with_their_cause;
mod retried_request_repeats_no_follow_on;
mod stalled_reader_delays_no_follow_on;
mod work_outlives_the_caller_who_hung_up;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_message_reaches_the_name_the_door_gives_its_receiver",
        run: a_message_reaches_the_name_the_door_gives_its_receiver::run,
    },
    Entry {
        name: "a_message_to_an_id_two_types_share_reaches_its_own_type",
        run: a_message_to_an_id_two_types_share_reaches_its_own_type::run,
    },
    Entry {
        name: "refusal_behind_a_success_is_journaled",
        run: refusal_behind_a_success_is_journaled::run,
    },
    Entry {
        name: "refused_intent_and_fire_are_journaled_with_their_cause",
        run: refused_intent_and_fire_are_journaled_with_their_cause::run,
    },
    Entry {
        name: "failed_receiver_is_never_a_refusal",
        run: failed_receiver_is_never_a_refusal::run,
    },
    Entry {
        name: "message_no_receiver_answers_ends_unknown",
        run: message_no_receiver_answers_ends_unknown::run,
    },
    Entry {
        name: "fan_out_is_not_cut_at_an_invented_limit",
        run: fan_out_is_not_cut_at_an_invented_limit::run,
    },
    Entry {
        name: "work_outlives_the_caller_who_hung_up",
        run: work_outlives_the_caller_who_hung_up::run,
    },
    Entry {
        name: "retried_request_repeats_no_follow_on",
        run: retried_request_repeats_no_follow_on::run,
    },
    Entry {
        name: "stalled_reader_delays_no_follow_on",
        run: stalled_reader_delays_no_follow_on::run,
    },
    Entry {
        name: "every_follow_on_ends_once_under_faults",
        run: every_follow_on_ends_once_under_faults::run,
    },
    Entry {
        name: "an_intent_that_cannot_run_yet_is_not_lost",
        run: an_intent_that_cannot_run_yet_is_not_lost::run,
    },
    Entry {
        name: "messages_land_in_their_senders_log_order",
        run: messages_land_in_their_senders_log_order::run,
    },
];
