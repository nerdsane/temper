//! The first path (S-AUTH-02, on the first routes): a credential from a tenant-bound issuer through the production
//! API to real platform logs and a real Quint app's actors, on real nodes, under the seed's faults.
use crate::Entry;

mod a_caller_no_statement_permits_reaches_nothing;
mod a_caller_the_policy_refuses_hears_only_that;
mod a_failed_commit_says_what_failed;
mod a_key_past_its_limit_is_refused_as_past_it;
mod a_path_names_the_record_it_moves;
mod a_quint_app_answers_its_own_tenant;
mod a_route_says_what_a_refusal_says;
mod a_token_acts_in_its_issuers_tenant_alone;
mod an_outage_is_no_verdict_on_a_credential;
mod history_route_walks_a_records_pages;
mod marks_say_who_makes_an_app;
mod read_route_answers_what_the_door_minted;
mod the_platform_logs_run_again_once_disks_have_room;
mod two_tenants_race_for_one_pair;
mod what_is_no_id_is_no_outage;
mod world;
pub use world::{Claims, Issuer, Marks, bind_body};
pub use world::{Expect, Stop, Work, World, code_of, goes, number, ran, said};

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_caller_the_policy_refuses_hears_only_that",
        run: a_caller_the_policy_refuses_hears_only_that::run,
    },
    Entry {
        name: "a_failed_commit_says_what_failed",
        run: a_failed_commit_says_what_failed::run,
    },
    Entry {
        name: "a_path_names_the_record_it_moves",
        run: a_path_names_the_record_it_moves::run,
    },
    Entry {
        name: "history_route_walks_a_records_pages",
        run: history_route_walks_a_records_pages::run,
    },
    Entry {
        name: "read_route_answers_what_the_door_minted",
        run: read_route_answers_what_the_door_minted::run,
    },
    Entry {
        name: "a_token_acts_in_its_issuers_tenant_alone",
        run: a_token_acts_in_its_issuers_tenant_alone::run,
    },
    Entry {
        name: "two_tenants_race_for_one_pair",
        run: two_tenants_race_for_one_pair::run,
    },
    Entry {
        name: "marks_say_who_makes_an_app",
        run: marks_say_who_makes_an_app::run,
    },
    Entry {
        name: "an_outage_is_no_verdict_on_a_credential",
        run: an_outage_is_no_verdict_on_a_credential::run,
    },
    Entry {
        name: "a_quint_app_answers_its_own_tenant",
        run: a_quint_app_answers_its_own_tenant::run,
    },
    Entry {
        name: "a_route_says_what_a_refusal_says",
        run: a_route_says_what_a_refusal_says::run,
    },
    Entry {
        name: "a_caller_no_statement_permits_reaches_nothing",
        run: a_caller_no_statement_permits_reaches_nothing::run,
    },
    Entry {
        name: "what_is_no_id_is_no_outage",
        run: what_is_no_id_is_no_outage::run,
    },
    Entry {
        name: "the_platform_logs_run_again_once_disks_have_room",
        run: the_platform_logs_run_again_once_disks_have_room::run,
    },
    Entry {
        name: "a_key_past_its_limit_is_refused_as_past_it",
        run: a_key_past_its_limit_is_refused_as_past_it::run,
    },
];
