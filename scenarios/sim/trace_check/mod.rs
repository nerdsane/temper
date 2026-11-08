//! The trace check: every run of the simulator is replayed through a copy of the protocol, so a step
//! the design does not allow fails the run (C-11). The check itself sits under every scenario, in
//! `temper-sim`. These two show it is not asleep: planted steps are caught, and real runs reach
//! every step it judges.
use crate::Entry;

mod every_protocol_step_is_judged;
mod planted_step_fails_the_run;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "planted_step_fails_the_run",
        run: planted_step_fails_the_run::run,
    },
    Entry {
        name: "every_protocol_step_is_judged",
        run: every_protocol_step_is_judged::run,
    },
];
