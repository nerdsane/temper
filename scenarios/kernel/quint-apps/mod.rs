//! Real Quint apps on the real machine, through the one loader, under faults: a `.qnt` file's text goes through
//! `temper_check::loader::load`, what it returns goes to the node as a `HeldBundle`, and each actor's
//! `ServedMachine` runs it through the one step. Nothing here is written per app: the workload reads the app's own
//! action table, and the checks read its own rules and step.
use crate::Entry;

mod a_quint_app_does_what_its_text_says;
mod desks;
mod held_logs;
mod running;
#[allow(clippy::type_complexity)]
#[path = "../../suite/seeds/table_workload.rs"]
mod table_workload;
mod texts;
mod touring;
#[path = "../../suite/seeds/watching.rs"]
mod watching;

mod a_message_from_each_of_two_types_one_id_is_taken_twice;
mod a_personal_value_leaves_only_by_a_declared_door;
mod a_quint_apps_answers_survive_recovery;
mod a_quint_apps_rules_hold_on_every_commit;
mod a_quint_counter_runs_under_faults;
mod a_quint_follow_on_goes_by_the_status_its_move_left;
mod a_quint_fuse_past_any_deadline_gives_up;
mod a_quint_guard_finds_a_child_by_its_id;
mod a_quint_make_if_missing_on_a_record_there_changes_nothing;
mod a_quint_make_lands_once_under_retries_and_crashes;
mod a_quint_message_if_any_goes_to_the_desk_its_field_names;
mod a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id;
mod a_quint_message_reaches_another_actor;
mod a_quint_move_is_what_the_step_says;
mod a_quint_registry_runs_under_faults;
mod a_quint_repeat_gets_its_first_receipt;
mod a_quint_rule_compares_rows_by_their_fields;
mod a_quint_shop_runs_under_faults;
mod a_quint_timer_fires_on_its_own;
mod a_stopped_rule_refuses_every_move;
mod a_stored_bundle_runs_what_the_loader_made;
mod a_verifier_no_kernel_ships_is_refused;
mod an_admitting_verdict_holds_what_a_node_serves;
mod two_quint_types_sharing_an_id_stay_two_records;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_quint_message_if_any_goes_to_the_desk_its_field_names",
        run: a_quint_message_if_any_goes_to_the_desk_its_field_names::run,
    },
    Entry {
        name: "a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id",
        run: a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id::run,
    },
    Entry {
        name: "a_stopped_rule_refuses_every_move",
        run: a_stopped_rule_refuses_every_move::run,
    },
    Entry {
        name: "a_personal_value_leaves_only_by_a_declared_door",
        run: a_personal_value_leaves_only_by_a_declared_door::run,
    },
    Entry {
        name: "a_quint_app_does_what_its_text_says",
        run: a_quint_app_does_what_its_text_says::run,
    },
    Entry {
        name: "a_quint_move_is_what_the_step_says",
        run: a_quint_move_is_what_the_step_says::run,
    },
    Entry {
        name: "a_quint_apps_answers_survive_recovery",
        run: a_quint_apps_answers_survive_recovery::run,
    },
    Entry {
        name: "a_quint_apps_rules_hold_on_every_commit",
        run: a_quint_apps_rules_hold_on_every_commit::run,
    },
    Entry {
        name: "a_quint_repeat_gets_its_first_receipt",
        run: a_quint_repeat_gets_its_first_receipt::run,
    },
    Entry {
        name: "a_quint_timer_fires_on_its_own",
        run: a_quint_timer_fires_on_its_own::run,
    },
    Entry {
        name: "a_quint_fuse_past_any_deadline_gives_up",
        run: a_quint_fuse_past_any_deadline_gives_up::run,
    },
    Entry {
        name: "a_quint_counter_runs_under_faults",
        run: a_quint_counter_runs_under_faults::run,
    },
    Entry {
        name: "a_quint_registry_runs_under_faults",
        run: a_quint_registry_runs_under_faults::run,
    },
    Entry {
        name: "a_quint_guard_finds_a_child_by_its_id",
        run: a_quint_guard_finds_a_child_by_its_id::run,
    },
    Entry {
        name: "a_quint_message_reaches_another_actor",
        run: a_quint_message_reaches_another_actor::run,
    },
    Entry {
        name: "a_message_from_each_of_two_types_one_id_is_taken_twice",
        run: a_message_from_each_of_two_types_one_id_is_taken_twice::run,
    },
    Entry {
        name: "a_quint_rule_compares_rows_by_their_fields",
        run: a_quint_rule_compares_rows_by_their_fields::run,
    },
    Entry {
        name: "a_quint_shop_runs_under_faults",
        run: a_quint_shop_runs_under_faults::run,
    },
    Entry {
        name: "a_stored_bundle_runs_what_the_loader_made",
        run: a_stored_bundle_runs_what_the_loader_made::run,
    },
    Entry {
        name: "a_verifier_no_kernel_ships_is_refused",
        run: a_verifier_no_kernel_ships_is_refused::run,
    },
    Entry {
        name: "an_admitting_verdict_holds_what_a_node_serves",
        run: an_admitting_verdict_holds_what_a_node_serves::run,
    },
    Entry {
        name: "a_quint_make_lands_once_under_retries_and_crashes",
        run: a_quint_make_lands_once_under_retries_and_crashes::run,
    },
    Entry {
        name: "a_quint_make_if_missing_on_a_record_there_changes_nothing",
        run: a_quint_make_if_missing_on_a_record_there_changes_nothing::run,
    },
    Entry {
        name: "two_quint_types_sharing_an_id_stay_two_records",
        run: two_quint_types_sharing_an_id_stay_two_records::run,
    },
    Entry {
        name: "a_quint_follow_on_goes_by_the_status_its_move_left",
        run: a_quint_follow_on_goes_by_the_status_its_move_left::run,
    },
];
