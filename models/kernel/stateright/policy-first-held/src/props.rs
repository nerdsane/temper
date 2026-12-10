//! What a caller may hear, read off the state by a reading of the policy and the record of its own. Nothing here reads the
//! order `authorizer` goes in, or what its rules switch.
//!
//! The four properties after `a_refused_read_tells_nothing` are policy-first-held's (PF-1): each reads the log, replayed row by
//! row from nothing by this file's own reading of what a step does, not `authorizer` and not a ghost a commit sets.

use crate::model::*;
use stateright::Property;

/// What the policy says of this request on this state: `Some(permit)`, or `None` if it runs out. This is the bundle's table
/// of statements, read directly.
pub fn policy_says(s: &State, r: &Request) -> Option<bool> {
    if r.input == Input::Deep {
        return None;
    }
    let member = r.caller == Caller::Member && s.member_holds;
    Some(match r.act {
        Act::Open => member || (r.caller == Caller::Owner && r.input == Input::ForOwner),
        Act::Close => member || s.record.is_some_and(|record| record.owner == r.caller),
        Act::Reopen => member,
        Act::Undeclared => false,
    })
}

fn input_is_good(r: &Request) -> bool {
    match r.act {
        Act::Open => matches!(r.input, Input::ForMember | Input::ForOwner | Input::Deep),
        Act::Close | Act::Reopen => matches!(r.input, Input::Plain | Input::Deep),
        Act::Undeclared => true,
    }
}

fn may_read(s: &State, caller: Caller) -> bool {
    caller == Caller::Member && s.member_holds || s.record.is_some_and(|record| record.owner == caller)
}

/// The commit this request repeats, if it does: its key, its action, its input and its caller.
fn repeats(s: &State, r: &Request) -> Option<usize> {
    let first = s.log.iter().position(|row| Some(row.key) == r.key)?;
    let row = &s.log[first];
    (row.caller == r.caller && row.act == r.act && row.input == r.input).then_some(first)
}

/// A caller the policy does not let make this move hears only that, or what its request alone says: never where the log has
/// come to, never that the record is there or how it stands, and never that its key is taken. Its own repeat is the one
/// exception, since S-COMMIT-03 answers that first.
fn a_refused_caller_hears_only_the_refusal(m: &PolicyFirst, s: &State) -> bool {
    requests().iter().filter(|r| r.key.is_some() && policy_says(s, r) != Some(true) && repeats(s, r).is_none()).all(|r| {
        !m.authorizer(s, r).says_of_the_log()
    })
}

/// The same with two states side by side: a refused caller's answer on this state is its answer on a blank one, as long as
/// the policy refuses it there too.
fn a_refused_caller_hears_the_same_on_every_record(m: &PolicyFirst, s: &State) -> bool {
    let blank = State { record: None, log: vec![], member_holds: s.member_holds, grant_changes: 0, asked: vec![], pending: vec![] };
    requests()
        .iter()
        .filter(|r| policy_says(s, r) != Some(true) && policy_says(&blank, r) != Some(true) && repeats(s, r).is_none())
        .all(|r| m.authorizer(s, r) == m.authorizer(&blank, r))
}

/// A key someone else used says nothing to a caller the policy refuses.
fn a_used_key_tells_a_stranger_nothing(m: &PolicyFirst, s: &State) -> bool {
    requests()
        .iter()
        .filter(|r| {
            policy_says(s, r) != Some(true)
                && input_is_good(r)
                && r.act != Act::Undeclared
                && s.log.iter().any(|row| Some(row.key) == r.key)
                && repeats(s, r).is_none()
        })
        .all(|r| !matches!(m.authorizer(s, r), Answer::KeyConflict { .. }))
}

/// Every commit in the log gets its first receipt when its own caller repeats it, whatever the grant and the record have
/// come to since, and a stale pin changes nothing.
fn a_repeat_gets_its_first_receipt(m: &PolicyFirst, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, row)| {
        [None, Some(0)].into_iter().all(|if_match| {
            let r = Request { caller: row.caller, act: row.act, input: row.input, key: Some(row.key), if_match };
            let first = s.log.iter().position(|one| one.key == row.key) == Some(i);
            !first || matches!(m.authorizer(s, &r), Answer::FirstReceipt { position, .. } if usize::from(position) == i)
        })
    })
}

/// A receipt holds a record's body only for a caller who may read it now.
fn a_receipt_shows_only_what_may_be_read_now(m: &PolicyFirst, s: &State) -> bool {
    s.log.iter().all(|row| {
        let r = Request { caller: row.caller, act: row.act, input: row.input, key: Some(row.key), if_match: None };
        match m.authorizer(s, &r) {
            Answer::FirstReceipt { body, .. } => !body || may_read(s, row.caller),
            _ => true,
        }
    })
}

/// A caller the policy lets through hears the true reason, with where the log has come to.
fn who_may_move_hears_why(m: &PolicyFirst, s: &State) -> bool {
    let at = s.log.len() as u8;
    requests().iter().filter(|r| r.key.is_some() && policy_says(s, r) == Some(true) && input_is_good(r) && repeats(s, r).is_none()).all(|r| {
        let used = s.log.iter().any(|row| Some(row.key) == r.key);
        // Its record's last commit is past the pin: a record no commit wrote has moved past nothing (S-READ-03).
        let pinned_stale = r.if_match.is_some_and(|pinned| at.checked_sub(1).is_some_and(|last| last > pinned));
        let wanted = if used {
            Answer::KeyConflict { at }
        } else if pinned_stale {
            Answer::IfMatch { at }
        } else {
            match (r.act, s.record) {
                (Act::Open, Some(_)) => Answer::Exists { at },
                (Act::Open, None) => Answer::Committed { position: at },
                (_, None) => Answer::NotFound { at },
                (Act::Close, Some(Record { status: Status::Closed, .. })) => Answer::Guard { at, status: Status::Closed },
                (Act::Reopen, Some(Record { status: Status::Open, .. })) => Answer::Guard { at, status: Status::Open },
                _ => Answer::Committed { position: at },
            }
        };
        m.authorizer(s, r) == wanted
    })
}

/// A move commits only where the policy let it through at the position it fills, a task's first ask or not.
fn each_commit_had_a_permit_at_its_position(_: &PolicyFirst, s: &State) -> bool {
    s.log.iter().all(|row| row.permitted_then)
}

/// Whatever the authorizer refuses leaves the log as it was.
fn a_refused_request_writes_nothing(m: &PolicyFirst, s: &State) -> bool {
    use stateright::Model;
    requests().iter().all(|r| {
        matches!(m.authorizer(s, r), Answer::Committed { .. })
            || m.next_state(s, Step::Try(*r)).is_none_or(|next| next.log.len() == s.log.len())
    })
}

/// At most one decision waits per caller, action and record.
fn at_most_one_decision_waits(_: &PolicyFirst, s: &State) -> bool {
    s.pending.iter().enumerate().all(|(i, one)| !s.pending[..i].contains(one))
}

/// A policy that ran out is an engine error, never a permit and never a refusal.
fn an_engine_error_is_never_a_permit(m: &PolicyFirst, s: &State) -> bool {
    requests()
        .iter()
        .filter(|r| r.key.is_some() && r.input == Input::Deep && r.act != Act::Undeclared && repeats(s, r).is_none())
        .all(|r| m.authorizer(s, r) == Answer::EngineError)
}

/// A read the policy refuses hears one answer, on a record that is there and on one that is not.
fn a_refused_read_tells_nothing(m: &PolicyFirst, s: &State) -> bool {
    CALLERS.iter().filter(|caller| !may_read(s, **caller)).all(|caller| m.authorized_read(s, *caller) == ReadAnswer::Refused { at: None })
}

/// Whether a row's step applies on the record the rows before it made: a first move only on nothing, a close on an open record, a
/// reopen on a closed one, and an undeclared action never. This file's own reading, as `policy_says` is.
fn step_applies(record: Option<Record>, row: &Row) -> bool {
    matches!(
        (row.act, record),
        (Act::Open, None)
            | (Act::Close, Some(Record { status: Status::Open, .. }))
            | (Act::Reopen, Some(Record { status: Status::Closed, .. }))
    )
}

/// What a row's step makes of the record the rows before it made.
fn after_row(record: Option<Record>, row: &Row) -> Option<Record> {
    match (row.act, record) {
        (Act::Open, _) => Some(Record { status: Status::Open, owner: if row.input == Input::ForOwner { Caller::Owner } else { Caller::Member } }),
        (Act::Close, Some(record)) => Some(Record { status: Status::Closed, ..record }),
        (Act::Reopen, Some(record)) => Some(Record { status: Status::Open, ..record }),
        (_, record) => record,
    }
}

/// PF-1. No two commits share a key: a key returns its first receipt or is a typed conflict, never a second commit (S-COMMIT-03),
/// whatever happened between a task's ask and its commit (section 0: every move "is checked against its actor's state at the exact
/// log position it fills").
fn each_key_commits_once(_: &PolicyFirst, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, row)| !s.log[..i].iter().any(|one| one.key == row.key))
}

/// PF-1. A first move commits only where the rows before it made no record (S-COMMIT-04: a record exists once its initial action
/// commits, "authorized through the one authorizer as that action on an absent record").
fn a_first_move_commits_only_on_nothing(_: &PolicyFirst, s: &State) -> bool {
    let mut record = None;
    s.log.iter().all(|row| {
        let fine = row.act != Act::Open || record.is_none();
        record = after_row(record, row);
        fine
    })
}

/// PF-1, the step's half of each commit as `each_commit_had_a_permit_at_its_position` is the policy's: each row's step applied on
/// the record the rows before it made (section 0, S-LOG-01: every move is checked against its actor's state at the exact log
/// position it fills).
fn each_commit_applied_its_step_at_its_position(_: &PolicyFirst, s: &State) -> bool {
    let mut record = None;
    s.log.iter().all(|row| {
        let fine = step_applies(record, row);
        record = after_row(record, row);
        fine
    })
}

/// The record is what its log makes it, replayed from nothing (S-LOG-01: the log is the truth a record is read from).
fn the_record_is_what_its_log_says(_: &PolicyFirst, s: &State) -> bool {
    s.log.iter().fold(None, after_row) == s.record
}

fn request(caller: Caller, act: Act, input: Input) -> Request {
    Request { caller, act, input, key: Some(2), if_match: None }
}

pub fn all() -> Vec<Property<PolicyFirst>> {
    vec![
        Property::always("a_refused_caller_hears_only_the_refusal", a_refused_caller_hears_only_the_refusal),
        Property::always("a_refused_caller_hears_the_same_on_every_record", a_refused_caller_hears_the_same_on_every_record),
        Property::always("a_used_key_tells_a_stranger_nothing", a_used_key_tells_a_stranger_nothing),
        Property::always("a_repeat_gets_its_first_receipt", a_repeat_gets_its_first_receipt),
        Property::always("a_receipt_shows_only_what_may_be_read_now", a_receipt_shows_only_what_may_be_read_now),
        Property::always("who_may_move_hears_why", who_may_move_hears_why),
        Property::always("each_commit_had_a_permit_at_its_position", each_commit_had_a_permit_at_its_position),
        Property::always("a_refused_request_writes_nothing", a_refused_request_writes_nothing),
        Property::always("at_most_one_decision_waits", at_most_one_decision_waits),
        Property::always("an_engine_error_is_never_a_permit", an_engine_error_is_never_a_permit),
        Property::always("a_refused_read_tells_nothing", a_refused_read_tells_nothing),
        Property::always("each_key_commits_once", each_key_commits_once),
        Property::always("a_first_move_commits_only_on_nothing", a_first_move_commits_only_on_nothing),
        Property::always("each_commit_applied_its_step_at_its_position", each_commit_applied_its_step_at_its_position),
        Property::always("the_record_is_what_its_log_says", the_record_is_what_its_log_says),
        Property::sometimes("a_stranger_is_refused_where_the_record_is_there", |m: &PolicyFirst, s: &State| {
            s.record.is_some() && m.authorizer(s, &request(Caller::Stranger, Act::Close, Input::Plain)) == Answer::PolicyRefused { at: None }
        }),
        Property::sometimes("a_member_is_told_the_record_is_not_there", |m: &PolicyFirst, s: &State| {
            matches!(m.authorizer(s, &request(Caller::Member, Act::Close, Input::Plain)), Answer::NotFound { .. })
        }),
        Property::sometimes("a_member_is_told_the_guard", |m: &PolicyFirst, s: &State| {
            matches!(m.authorizer(s, &request(Caller::Member, Act::Reopen, Input::Plain)), Answer::Guard { .. })
        }),
        Property::sometimes("a_member_hears_the_key_is_taken", |m: &PolicyFirst, s: &State| {
            s.log.iter().any(|row| row.key == 2 && row.act != Act::Close)
                && matches!(m.authorizer(s, &request(Caller::Member, Act::Close, Input::Plain)), Answer::KeyConflict { .. })
        }),
        Property::sometimes("a_member_is_told_its_pin_is_stale", |m: &PolicyFirst, s: &State| {
            !s.log.iter().any(|row| row.key == 3)
                && matches!(
                    m.authorizer(s, &Request { caller: Caller::Member, act: Act::Close, input: Input::Plain, key: Some(3), if_match: Some(0) }),
                    Answer::IfMatch { .. }
                )
        }),
        Property::sometimes("a_repeat_is_answered_after_its_callers_grant_went", |m: &PolicyFirst, s: &State| {
            !s.member_holds
                && s.log.iter().any(|row| row.caller == Caller::Member && row.act != Act::Close && row.key == 2)
                && s.log.iter().any(|row| {
                    let r = Request { caller: row.caller, act: row.act, input: row.input, key: Some(row.key), if_match: None };
                    row.caller == Caller::Member && matches!(m.authorizer(s, &r), Answer::FirstReceipt { body: false, .. })
                })
        }),
        Property::sometimes("a_repeat_is_answered_after_its_record_moved_on", |m: &PolicyFirst, s: &State| {
            s.log.len() >= 2
                && matches!(
                    m.authorizer(s, &Request { caller: s.log[0].caller, act: s.log[0].act, input: s.log[0].input, key: Some(s.log[0].key), if_match: Some(0) }),
                    Answer::FirstReceipt { position: 0, .. }
                )
        }),
        Property::sometimes("an_ask_that_went_through_meets_a_revoked_grant", |_: &PolicyFirst, s: &State| {
            !s.member_holds && s.asked.iter().any(|r| r.caller == Caller::Member)
        }),
        Property::sometimes("a_decision_waits", |_: &PolicyFirst, s: &State| !s.pending.is_empty()),
    ]
}
