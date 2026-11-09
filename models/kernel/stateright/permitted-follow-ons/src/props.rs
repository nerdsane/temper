//! What S-AUTH-06 promises of a bundle it admits, by running that bundle: nothing here reads `admits`.

use crate::model::*;
use stateright::Property;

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

pub fn all() -> Vec<Property<M>> {
    vec![
        Property::always("what_is_admitted_runs_its_follow_on_for_each_armer", what_is_admitted_runs_its_follow_on_for_each_armer),
        Property::always("a_refused_follow_on_leaves_no_record_stuck", a_refused_follow_on_leaves_no_record_stuck),
        Property::always("no_follow_on_goes_through_with_no_permit", no_follow_on_goes_through_with_no_permit),
        Property::always("a_refused_path_is_journaled", a_refused_path_is_journaled),
        Property::sometimes("a_member_arms_what_it_may_pass", |_: &M, s: &State| {
            s.status == Status::Passed && s.bundle.arm != Allows::Owners
        }),
        Property::sometimes("a_revoked_member_takes_the_declared_path", |_: &M, s: &State| {
            s.status == Status::RefusedPath && !s.member_holds_its_role
        }),
        Property::sometimes("some_bundle_is_admitted", |_: &M, s: &State| s.status == Status::Idle),
    ]
}
