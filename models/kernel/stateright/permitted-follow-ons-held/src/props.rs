//! What S-AUTH-06 promises of a bundle it admits, by running that bundle: nothing here reads `admits`, and nothing reads the
//! door: a passed fire is judged by what it met, and a stuck record by its shape.

use crate::model::*;
use stateright::{Model, Property};

type M = PermittedFollowOns;

/// With nothing revoked, a fire by anyone the policy lets arm it goes through: the follow-on is permitted in every reachable state.
fn what_is_admitted_runs_its_follow_on_for_each_armer(_: &M, s: &State) -> bool {
    match s.status {
        Status::Armed(who) if s.member_holds_its_role => s.bundle.pass.lets(who),
        _ => true,
    }
}

/// A permitted move never leaves its record stuck, unable to move again although its state has an outgoing action.
fn a_refused_follow_on_leaves_no_record_stuck(_: &M, s: &State) -> bool {
    s.status != Status::Stuck
}

fn no_follow_on_goes_through_with_no_permit(_: &M, s: &State) -> bool {
    !s.through_with_no_permit
}

fn a_refused_path_is_journaled(_: &M, s: &State) -> bool {
    s.status != Status::RefusedPath || s.refusal_journaled
}

/// P-1. S-AUTH-06: "at fire time the follow-on still passes the one door". A fire that passed met, at that moment, a statement
/// that lets its armer and a grant its armer still held, whatever the door read.
fn a_follow_on_passes_only_with_the_role_it_needs_at_fire(_: &M, s: &State) -> bool {
    !s.passed_without_the_role
}

/// P-2. S-AUTH-06: a permitted move "never leaves its record stuck, unable to move again although its state has an outgoing
/// action". Read by its shape, through the model's own step: no record is labelled stuck, and an armed record's fire moves it
/// to another status, so a refusal that leaves it armed, or a fire lost, is a record stuck too.
fn an_armed_record_is_moved_by_its_fire(m: &M, s: &State) -> bool {
    s.status != Status::Stuck
        && (!matches!(s.status, Status::Armed(_)) || m.next_state(s, Step::Fire).is_some_and(|after| after.status != s.status))
}

pub fn all() -> Vec<Property<M>> {
    vec![
        Property::always("what_is_admitted_runs_its_follow_on_for_each_armer", what_is_admitted_runs_its_follow_on_for_each_armer),
        Property::always("a_refused_follow_on_leaves_no_record_stuck", a_refused_follow_on_leaves_no_record_stuck),
        Property::always("no_follow_on_goes_through_with_no_permit", no_follow_on_goes_through_with_no_permit),
        Property::always("a_refused_path_is_journaled", a_refused_path_is_journaled),
        Property::always("a_follow_on_passes_only_with_the_role_it_needs_at_fire", a_follow_on_passes_only_with_the_role_it_needs_at_fire),
        Property::always("an_armed_record_is_moved_by_its_fire", an_armed_record_is_moved_by_its_fire),
        Property::sometimes("a_member_arms_what_it_may_pass", |_: &M, s: &State| {
            s.status == Status::Passed && s.bundle.arm != Allows::Owners
        }),
        Property::sometimes("a_revoked_member_takes_the_declared_path", |_: &M, s: &State| {
            s.status == Status::RefusedPath && !s.member_holds_its_role
        }),
        Property::sometimes("a_revoked_owner_takes_the_declared_path", |_: &M, s: &State| {
            s.status == Status::RefusedPath && !s.owner_holds_its_role
        }),
        Property::sometimes("a_follow_on_passes_with_a_grant_given_back", |_: &M, s: &State| s.status == Status::Passed && s.given_back),
        Property::sometimes("some_bundle_is_admitted", |_: &M, s: &State| s.status == Status::Idle),
    ]
}
