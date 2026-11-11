//! An actor's log as a hash chain (S-LOG-07), on the real machine under the real door, with the seed's faults on through
//! every recovery.
use crate::Entry;

mod a_head_in_an_answer_is_the_logs;
mod chained;
mod the_chain_stays_whole_across_restarts;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "the_chain_stays_whole_across_restarts",
        run: the_chain_stays_whole_across_restarts::run,
    },
    Entry {
        name: "a_head_in_an_answer_is_the_logs",
        run: a_head_in_an_answer_is_the_logs::run,
    },
];
