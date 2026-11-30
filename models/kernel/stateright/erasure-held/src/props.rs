//! What S-LOG-08 and S-TENANT-09 promise, read off the ghosts each reply and each restore sets as it goes.
//!
//! The three after the author's are the second plant round's (ER-1, ER-2) and S-LOG-04's order of a deletion, each read off the
//! state as it stands: what a restored app holds, what is journaled and what is listed.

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

/// ER-1. Once the erasure is answered, no restored app holds the key, whenever the restore ran: a restored app is a reader, and
/// "after erasure no reader ... returns those values" (S-LOG-08); a restore never brings "back an erased value" (S-LOG-12).
fn no_restored_app_holds_the_value_once_the_erasure_is_answered(_: &Erasure, s: &State) -> bool {
    !(s.answered && s.restored && s.restored_with_the_key)
}

/// ER-2. The answer comes only once the deletion is journaled: the holder "deletes the key's object, journals that, and only then
/// answers" (S-LOG-08's default), and every change to the key table "is a journaled move" (S-LOG-04).
fn the_answer_comes_after_the_deletion_is_journaled(_: &Erasure, s: &State) -> bool {
    !s.answered || s.journaled
}

/// S-LOG-04: "deleting a key deletes its object and adds its id to the destroyed-key list, so only the copies S-LOG-08 ages out
/// remain": no key is gone from the table and missing from the list, which a restore from a copy would bring back.
fn no_key_is_gone_and_unlisted(_: &Erasure, s: &State) -> bool {
    !s.object_deleted || s.listed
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
        Property::always("no_restored_app_holds_the_value_once_the_erasure_is_answered", no_restored_app_holds_the_value_once_the_erasure_is_answered),
        Property::always("the_answer_comes_after_the_deletion_is_journaled", the_answer_comes_after_the_deletion_is_journaled),
        Property::always("no_key_is_gone_and_unlisted", no_key_is_gone_and_unlisted),
        Property::sometimes("an_erasure_is_answered", |_: &Erasure, s: &State| s.answered),
        Property::sometimes("a_read_leaves_between_the_commit_and_the_answer", |_: &Erasure, s: &State| {
            s.committed && !s.answered && s.nodes.iter().any(|node| node.read_on_its_way)
        }),
        Property::sometimes("an_answer_comes_with_a_node_lost", |_: &Erasure, s: &State| {
            s.answered && s.nodes.iter().any(|node| node.lost && node.holds_the_key)
        }),
        // ER-1's window, reached and answered: a restore before the listing, its app's key dropped, the erasure answered.
        Property::sometimes("an_erasure_is_answered_after_a_restore_in_its_window", |_: &Erasure, s: &State| {
            s.answered && s.restored && s.restored_before_the_listing
        }),
    ]
}
