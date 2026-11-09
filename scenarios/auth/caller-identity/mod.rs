//! Who is calling (S-AUTH-01, S-AUTH-02, S-AUTH-03, S-AUTH-08): each scenario a real credential, signed by an
//! issuer outside v2, through the production door to real platform logs and real actors on real nodes.
use crate::Entry;

mod a_binding_keeps_what_it_was_bound_with;
mod a_credential_acts_only_in_its_tenant;
mod a_credential_is_read_one_way;
mod a_follow_on_acts_as_its_cause_stored;
mod a_pair_is_bound_in_one_tenant;
mod an_erased_person_comes_back_new;
mod key_sets_are_checked_where_they_enter;
mod kinds_come_from_the_binding_alone;
mod marks_say_what_a_binding_yields;
mod only_a_managing_binding_lets_an_agent_touch_an_app;
mod platform_names_stay_out_of_tenant_reach;
mod policy_sees_the_kind;
mod principal_ids_are_opaque;
mod the_door_holds_under_faults;
mod two_principals_forge_nothing;
mod verification_answers_three_ways;
mod world;

pub use world::{
    Claims, Issuer, Marks, Stop, Tenant, World, asked_move, door_of, ended, in_a_world, input, name, note_touch,
    pair_of, presenting, text, with_faults, with_header,
};

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_binding_keeps_what_it_was_bound_with",
        run: a_binding_keeps_what_it_was_bound_with::run,
    },
    Entry {
        name: "a_credential_is_read_one_way",
        run: a_credential_is_read_one_way::run,
    },
    Entry {
        name: "two_principals_forge_nothing",
        run: two_principals_forge_nothing::run,
    },
    Entry {
        name: "a_follow_on_acts_as_its_cause_stored",
        run: a_follow_on_acts_as_its_cause_stored::run,
    },
    Entry {
        name: "principal_ids_are_opaque",
        run: principal_ids_are_opaque::run,
    },
    Entry {
        name: "an_erased_person_comes_back_new",
        run: an_erased_person_comes_back_new::run,
    },
    Entry {
        name: "a_credential_acts_only_in_its_tenant",
        run: a_credential_acts_only_in_its_tenant::run,
    },
    Entry {
        name: "verification_answers_three_ways",
        run: verification_answers_three_ways::run,
    },
    Entry {
        name: "marks_say_what_a_binding_yields",
        run: marks_say_what_a_binding_yields::run,
    },
    Entry {
        name: "only_a_managing_binding_lets_an_agent_touch_an_app",
        run: only_a_managing_binding_lets_an_agent_touch_an_app::run,
    },
    Entry {
        name: "key_sets_are_checked_where_they_enter",
        run: key_sets_are_checked_where_they_enter::run,
    },
    Entry {
        name: "a_pair_is_bound_in_one_tenant",
        run: a_pair_is_bound_in_one_tenant::run,
    },
    Entry {
        name: "platform_names_stay_out_of_tenant_reach",
        run: platform_names_stay_out_of_tenant_reach::run,
    },
    Entry {
        name: "kinds_come_from_the_binding_alone",
        run: kinds_come_from_the_binding_alone::run,
    },
    Entry {
        name: "policy_sees_the_kind",
        run: policy_sees_the_kind::run,
    },
    Entry {
        name: "the_door_holds_under_faults",
        run: the_door_holds_under_faults::run,
    },
];
