//! An actor's log as a hash chain (S-LOG-07), on the real machine under the real door, with the seed's faults on through
//! every recovery.
use crate::Entry;

mod a_head_in_an_answer_is_the_logs;
mod a_head_in_an_answer_is_the_logs_on_every_view_under_every_fault;
mod chained;
mod chained_as_restored;
mod the_chain_stays_whole_across_restarts;
mod the_chain_stays_whole_on_every_view_under_every_fault;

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

/// This folder's known-failing facts (`crate::known`): strict checks restored from main's history that fail on today's
/// code, kept out of `--list` until what each waits on is settled.
pub const KNOWN_FAILING: &[crate::known::KnownFailing] = &[
    crate::known::KnownFailing {
        scenario: "the_chain_stays_whole_on_every_view_under_every_fault",
        run: the_chain_stays_whole_on_every_view_under_every_fault::run,
        fact: "every node's view of a log, a former holder's too, holds every head a caller was told, in one 2,400-step run under every fault kind",
        seed: 3,
        every_seed: false,
        fails_with: &["came to HeadDiffersAt", "came to Shorter"],
        description: "held: with no plant in at 3bc3ab1b4 it failed seeds 3 and 19 of 0-19 on a view that came up Shorter and 5 and 7 on one whose head differed from one a caller was told (history rows 38 e1ffdf71d, 40 56a3ae8f6 and 87 d831c113b restored together)",
    },
    crate::known::KnownFailing {
        scenario: "a_head_in_an_answer_is_the_logs_on_every_view_under_every_fault",
        run: a_head_in_an_answer_is_the_logs_on_every_view_under_every_fault::run,
        fact: "a head an answer names is the log's on every node's view, a former holder's too, with eight receipts in one 2,400-step run under every fault kind",
        seed: 3,
        every_seed: false,
        fails_with: &["came to HeadDiffersAt", "came to Shorter", "too little was answered"],
        description: "held: with no plant in at 3bc3ab1b4 it failed seeds 3, 5, 7 and 19 of 0-19 as the chain's view did, and 4, 15, 16 and 18 with 3 to 7 receipts against its floor of 8 (history rows 38 e1ffdf71d, 40 56a3ae8f6 and 87 d831c113b restored together)",
    },
];
