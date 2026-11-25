//! Inbound webhooks (S-DOOR-05): deliveries to the waits app's three routes (apps/waits.qnt), one of each verifier,
//! through the fronts under the seed's faults, each judged on what the reads say once the faults have ended.

use crate::Entry;

mod deliveries;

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
];
