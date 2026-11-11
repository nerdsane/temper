//! What decision 146, decision 174 and S-WORK-05 promise of a make, read off the receivers' logs and the senders'
//! journals.

use crate::model::*;
use stateright::{Model, Property};

/// No receiver's log holds a key twice: each make is decided once, however many copies came.
fn each_key_is_decided_once(_: &MadeRecords, s: &State) -> bool {
    s.receivers.iter().all(|(_, receiver)| {
        receiver.log.iter().enumerate().all(|(at, (key, _))| receiver.log[..at].iter().all(|(earlier, _)| earlier != key))
    })
}

/// A record is made by one make: one first move per record.
fn each_record_is_made_once(_: &MadeRecords, s: &State) -> bool {
    s.receivers.iter().all(|(_, receiver)| receiver.log.iter().filter(|(_, decision)| *decision == Decision::Made).count() <= 1)
}

/// The record an actor holds is the one its first make made, whatever came after.
fn a_record_is_as_its_first_make_made_it(_: &MadeRecords, s: &State) -> bool {
    s.receivers.iter().all(|(_, receiver)| {
        let first = receiver.log.iter().find(|(_, decision)| *decision == Decision::Made).map(|(key, _)| *key);
        receiver.made_by.map(|(_, key)| key) == first
    })
}

/// What a sender's log journals of a make, unless unknown, is what the receiver's log decided of it: the first receiver,
/// in the order the actors are named, whose log holds its key, which is the one its type and id name.
fn a_sender_hears_what_its_receiver_decided(_: &MadeRecords, s: &State) -> bool {
    s.heard.iter().enumerate().all(|(key, heard)| match heard {
        Some((Heard::Decided(decision), _)) => {
            let first = s.receivers.iter().find_map(|(_, receiver)| receiver.log.iter().find(|(held, _)| *held == key as u8));
            first.map(|(_, decided)| decided) == Some(decision)
        }
        _ => true,
    })
}

/// A make is turned back, refused or told its record is there, only by a record of its own type under its id.
fn a_make_is_turned_back_only_by_its_own_types_record(m: &MadeRecords, s: &State) -> bool {
    s.receivers.iter().all(|(_, receiver)| {
        receiver.log.iter().all(|(key, decision)| {
            *decision == Decision::Made
                || *key == CALLERS_KEY
                || receiver.made_by.is_some_and(|(kind, _)| kind == m.make(*key).kind)
        })
    })
}

/// No make makes two records, in one actor or in two: each first move it runs is the only one.
fn each_make_makes_at_most_one_record(m: &MadeRecords, s: &State) -> bool {
    (0..m.size.makes.len() as u8).all(|key| {
        let made = s.receivers.iter().filter(|(_, receiver)| receiver.log.contains(&(key, Decision::Made)));
        made.count() <= 1
    })
}

/// A make under an id the kernel mints is never refused or told its record is there: that id names no record until its
/// own make makes it, whoever else sends or asks.
fn a_minted_make_is_never_turned_back(m: &MadeRecords, s: &State) -> bool {
    s.receivers.iter().all(|(_, receiver)| {
        receiver.log.iter().all(|(key, decision)| !m.is_minted(*key) || *decision == Decision::Made)
    })
}

/// The record a make made is of the type its commit names, whatever bundle served its delivery.
fn a_record_is_of_the_type_its_commit_names(m: &MadeRecords, s: &State) -> bool {
    s.receivers.iter().all(|(_, receiver)| match receiver.made_by {
        Some((kind, key)) if key != CALLERS_KEY => kind == m.committed_kind(key),
        _ => true,
    })
}

/// Two makes of one commit, each made, stand in two actors.
fn two_makes_of_one_commit_make_two(m: &MadeRecords, s: &State) -> bool {
    let actor_of = |key: u8| {
        s.receivers.iter().position(|(_, receiver)| receiver.log.contains(&(key, Decision::Made)))
    };
    let keys = 0..m.size.makes.len() as u8;
    keys.clone().any(|one| {
        keys.clone().any(|other| {
            one < other
                && m.make(one).sender == m.make(other).sender
                && matches!((actor_of(one), actor_of(other)), (Some(a), Some(b)) if a != b)
        })
    })
}

/// A make goes on by its applied path exactly when what it asked for stands: made, or for a make if missing, there.
fn a_sender_goes_on_by_what_its_record_came_to(m: &MadeRecords, s: &State) -> bool {
    s.heard.iter().enumerate().all(|(key, heard)| match heard {
        Some((Heard::Decided(decision), path)) => {
            let stands = *decision == Decision::Made || (*decision == Decision::There && m.make(key as u8).if_missing);
            (*path == Path::Applied) == stands
        }
        _ => true,
    })
}

/// With nothing left to do, every make sent is journaled in its sender's log.
fn at_rest_every_make_has_ended(m: &MadeRecords, s: &State) -> bool {
    !m.at_rest(s) || s.heard.iter().all(Option::is_some)
}

pub fn all() -> Vec<Property<MadeRecords>> {
    vec![
        Property::always("each_key_is_decided_once", each_key_is_decided_once),
        Property::always("each_record_is_made_once", each_record_is_made_once),
        Property::always("a_record_is_as_its_first_make_made_it", a_record_is_as_its_first_make_made_it),
        Property::always("a_sender_hears_what_its_receiver_decided", a_sender_hears_what_its_receiver_decided),
        Property::always("a_make_is_turned_back_only_by_its_own_types_record", a_make_is_turned_back_only_by_its_own_types_record),
        Property::always("a_sender_goes_on_by_what_its_record_came_to", a_sender_goes_on_by_what_its_record_came_to),
        Property::always("at_rest_every_make_has_ended", at_rest_every_make_has_ended),
        Property::always("each_make_makes_at_most_one_record", each_make_makes_at_most_one_record),
        Property::always("a_minted_make_is_never_turned_back", a_minted_make_is_never_turned_back),
        Property::always("a_record_is_of_the_type_its_commit_names", a_record_is_of_the_type_its_commit_names),
        Property::sometimes("a_copy_comes_after_its_make_was_decided", |_: &MadeRecords, s: &State| s.answered_again),
        Property::sometimes("a_make_if_missing_finds_its_record_there", |_: &MadeRecords, s: &State| {
            s.receivers.iter().any(|(_, receiver)| receiver.log.iter().any(|(_, decision)| *decision == Decision::There))
        }),
        Property::sometimes("a_plain_make_is_refused_for_an_id_its_type_holds", |_: &MadeRecords, s: &State| {
            s.receivers.iter().any(|(_, receiver)| receiver.log.iter().any(|(_, decision)| *decision == Decision::Refused))
        }),
        Property::sometimes("two_types_hold_one_id", |_: &MadeRecords, s: &State| {
            let made = |kind| s.receivers.iter().any(|(_, receiver)| receiver.made_by.is_some_and(|(made, _)| made == kind));
            made(Kind::Ticket) && made(Kind::Pass) && made(Kind::Venue)
        }),
        Property::sometimes("a_make_ends_unknown", |_: &MadeRecords, s: &State| {
            s.heard.iter().any(|heard| matches!(heard, Some((Heard::Unknown, _))))
        }),
        Property::sometimes("a_make_is_decided_after_its_senders_holder_died", |_: &MadeRecords, s: &State| {
            s.crashes > 0 && s.heard.iter().all(|heard| matches!(heard, Some((Heard::Decided(_), _))))
        }),
        Property::sometimes("two_makes_of_one_commit_make_two", two_makes_of_one_commit_make_two),
        Property::sometimes("a_minted_make_lands_after_a_deploy", |m: &MadeRecords, s: &State| {
            s.deployed && s.receivers.iter().any(|(_, receiver)| receiver.made_by.is_some_and(|(_, key)| m.is_minted(key)))
        }),
        Property::sometimes("a_caller_is_refused_the_minted_form", |_: &MadeRecords, s: &State| s.caller_asked == Some(false)),
    ]
}
