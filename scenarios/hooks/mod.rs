//! Inbound webhooks (S-DOOR-05): deliveries to the waits app's three routes (apps/waits.qnt), one of each verifier,
//! through the fronts under the seed's faults, each judged on what the reads say once the faults have ended.

use crate::Entry;

mod deliveries;
mod middleware;
mod optional;
mod vault;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_delivery_moves_once_per_event",
        run: deliveries::a_delivery_moves_once_per_event,
    },
    Entry {
        name: "an_unverified_delivery_moves_nothing",
        run: deliveries::an_unverified_delivery_moves_nothing,
    },
    Entry {
        name: "a_delivery_no_move_takes_is_ignored",
        run: deliveries::a_delivery_no_move_takes_is_ignored,
    },
    Entry {
        name: "an_absent_optional_part_is_none",
        run: optional::an_absent_optional_part_is_none,
    },
    Entry {
        name: "an_apps_description_names_its_vault_handles",
        run: vault::an_apps_description_names_its_vault_handles,
    },
    Entry {
        name: "a_stripe_delivery_verifies_and_moves",
        run: middleware::a_stripe_delivery_verifies_and_moves,
    },
    Entry {
        name: "a_svix_delivery_verifies_across_key_rotation",
        run: middleware::a_svix_delivery_verifies_across_key_rotation,
    },
    Entry {
        name: "a_verifying_middleware_keeps_secrets_and_fails_closed",
        run: middleware::a_verifying_middleware_keeps_secrets_and_fails_closed,
    },
];
