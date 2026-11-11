//! What S-OBSERVE-07 promises, read off the log and off ghosts the steps only write.
//!
//! The last two properties are refusal-counts-held's (RC-1, RC-2). `at_most_one_commit_a_period` is ../refusal-counts's, kept: it
//! reads the holder's own flag, so `one_log_entry_a_period` is what reads the log.

use crate::model::*;
use stateright::Property;
use std::collections::BTreeMap;

/// However often a key is sent, the log holds it once.
fn each_key_is_committed_once(_: &RefusalCounts, s: &State) -> bool {
    let mut seen = BTreeMap::new();
    s.log.iter().flat_map(|commit| commit.keys()).all(|key| seen.insert(*key, ()).is_none())
}

/// "once per stated period and in one commit".
fn at_most_one_commit_a_period(_: &RefusalCounts, s: &State) -> bool {
    !s.twice_in_a_period
}

/// A key's count in the log is what that node refused in that period, no more and no less, unless the node crashed in that
/// period and lost what it held then, when it is what the node has counted since.
fn a_count_committed_is_the_count_refused(_: &RefusalCounts, s: &State) -> bool {
    s.log.iter().flatten().all(|(key, count)| {
        let refused = s.truly_refused.get(key).copied().unwrap_or(0);
        *count == refused || (*count < refused && s.lost_by_a_crash.contains(key))
    })
}

/// A node lets go only of what a commit holds, or by crashing.
fn a_node_lets_go_only_of_what_a_commit_holds(_: &RefusalCounts, s: &State) -> bool {
    !s.let_go_uncommitted
}

/// At rest, every period anyone was refused in is in the log, or the node that held it crashed.
fn only_a_nodes_crash_loses_a_count(m: &RefusalCounts, s: &State) -> bool {
    !m.at_rest(s)
        || s.truly_refused.keys().filter(|key| key.1 < s.now).all(|key| RefusalCounts::in_the_log(s, *key) || s.lost_by_a_crash.contains(key))
}

/// A period no one was refused in has no key, and no commit is empty.
fn nothing_is_committed_for_a_period_with_none(_: &RefusalCounts, s: &State) -> bool {
    s.log.iter().all(|commit| !commit.is_empty()) && s.log.iter().flatten().all(|(key, count)| *count > 0 && s.truly_refused.contains_key(key))
}

/// RC-1. "once per period and in one commit" (S-OBSERVE-07), read off the log: since the period began, the log has grown by at most
/// one entry, whatever the holder remembers of it and however many steps made them.
fn one_log_entry_a_period(_: &RefusalCounts, s: &State) -> bool {
    s.log.len() <= s.log_at_the_period_start as usize + 1
}

/// RC-2. A crash loses, unsent, only "its period in progress" or the one just ended, whose send was not yet due (S-OBSERVE-07: only a
/// node's crash can lose counts, "at most those it holds that are not yet committed: its period in progress, and earlier periods
/// only while the control actor's log could not take them"). An earlier period it holds was sent and is waiting on the log.
fn a_crash_loses_unsent_only_the_newest_periods(_: &RefusalCounts, s: &State) -> bool {
    !s.lost_unsent_old
}

pub fn all() -> Vec<Property<RefusalCounts>> {
    vec![
        Property::always("each_key_is_committed_once", each_key_is_committed_once),
        Property::always("at_most_one_commit_a_period", at_most_one_commit_a_period),
        Property::always("a_count_committed_is_the_count_refused", a_count_committed_is_the_count_refused),
        Property::always("a_node_lets_go_only_of_what_a_commit_holds", a_node_lets_go_only_of_what_a_commit_holds),
        Property::always("only_a_nodes_crash_loses_a_count", only_a_nodes_crash_loses_a_count),
        Property::always("nothing_is_committed_for_a_period_with_none", nothing_is_committed_for_a_period_with_none),
        Property::always("one_log_entry_a_period", one_log_entry_a_period),
        Property::always("a_crash_loses_unsent_only_the_newest_periods", a_crash_loses_unsent_only_the_newest_periods),
        Property::sometimes("one_commit_holds_two_nodes", |_: &RefusalCounts, s: &State| {
            s.log.iter().any(|commit| commit.len() >= 2)
        }),
        Property::sometimes("a_straggler_goes_in_a_later_commit", |_: &RefusalCounts, s: &State| s.log.len() >= 2),
        Property::sometimes("a_resend_arrives_after_its_key_is_committed", |_: &RefusalCounts, s: &State| {
            s.wire.iter().any(|(key, _)| RefusalCounts::in_the_log(s, *key))
        }),
        Property::sometimes("a_replaced_holder_loses_what_reached_it", |_: &RefusalCounts, s: &State| {
            s.holder_crashes > 0 && s.held.iter().any(|held| !held.is_empty())
        }),
        Property::sometimes("a_crash_loses_a_period", |_: &RefusalCounts, s: &State| !s.lost_by_a_crash.is_empty()),
    ]
}
