//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! `timer_is_delivered_while_set` on one node, whose wake and owner record always agree, so that a wake
//! never leaves it. A set timer runs under faults with its actor unloaded, and a cancelled one does not.
use super::timer_is_delivered_while_set::on_nodes;
use crate::Ending;

pub fn run(seed: u64) -> Ending {
    on_nodes(seed, vec![1])
}
