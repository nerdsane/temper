//! What S-LOG-08 and S-TENANT-09 promise, read off the ghosts each reply and each restore sets as it goes.

use crate::model::*;
use stateright::Property;

fn no_reply_holds_the_value_after_the_answer(_: &Erasure, s: &State) -> bool {
    !s.value_after_the_answer
}

fn the_answer_comes_after_the_key_is_gone(_: &Erasure, s: &State) -> bool {
    !s.answered || s.object_deleted
}

fn no_restore_brings_a_value_back(_: &Erasure, s: &State) -> bool {
    !s.value_after_a_restore
}

/// With nothing left to do, a committed erasure is answered.
fn at_rest_a_committed_erasure_is_answered(m: &Erasure, s: &State) -> bool {
    !m.at_rest(s) || !s.committed || s.answered
}

pub fn all() -> Vec<Property<Erasure>> {
    vec![
        Property::always("no_reply_holds_the_value_after_the_answer", no_reply_holds_the_value_after_the_answer),
        Property::always("the_answer_comes_after_the_key_is_gone", the_answer_comes_after_the_key_is_gone),
        Property::always("no_restore_brings_a_value_back", no_restore_brings_a_value_back),
        Property::always("at_rest_a_committed_erasure_is_answered", at_rest_a_committed_erasure_is_answered),
        Property::sometimes("an_erasure_is_answered", |_: &Erasure, s: &State| s.answered),
        Property::sometimes("a_read_leaves_between_the_commit_and_the_answer", |_: &Erasure, s: &State| {
            s.committed && !s.answered && s.nodes.iter().any(|node| node.read_on_its_way)
        }),
        Property::sometimes("an_answer_comes_with_a_node_lost", |_: &Erasure, s: &State| {
            s.answered && s.nodes.iter().any(|node| node.lost && node.holds_the_key)
        }),
    ]
}
