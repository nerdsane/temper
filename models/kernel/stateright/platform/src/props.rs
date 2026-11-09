//! What S-LOG-11, S-AUTH-02, S-TENANT-09, S-DOOR-03 and S-CLUSTER-02 promise, read off the logs and the ghosts each step sets.

use crate::model::*;
use stateright::Property;

fn a_pair_is_bound_in_one_tenant(_: &Platform, s: &State) -> bool {
    s.tenants.iter().filter(|tenant| tenant.bound).count() <= 1
}

fn no_binding_commits_with_no_claim_it_holds(_: &Platform, s: &State) -> bool {
    !s.bound_with_no_claim
}

fn no_node_verifies_by_a_key_an_answered_rotation_replaced(_: &Platform, s: &State) -> bool {
    !s.verified_by_an_old_key
}

fn each_decision_names_the_position_it_read(_: &Platform, s: &State) -> bool {
    !s.named_no_position
}

fn no_id_is_given_twice(_: &Platform, s: &State) -> bool {
    s.ids.iter().enumerate().all(|(i, id)| !s.ids[..i].contains(id))
}

fn the_first_start_is_recorded_once(_: &Platform, s: &State) -> bool {
    s.first_start_records <= 1
}

fn no_vault_write_loses_another(_: &Platform, s: &State) -> bool {
    !s.lost_a_vault_write
}

pub fn all() -> Vec<Property<Platform>> {
    vec![
        Property::always("a_pair_is_bound_in_one_tenant", a_pair_is_bound_in_one_tenant),
        Property::always("no_binding_commits_with_no_claim_it_holds", no_binding_commits_with_no_claim_it_holds),
        Property::always("no_node_verifies_by_a_key_an_answered_rotation_replaced", no_node_verifies_by_a_key_an_answered_rotation_replaced),
        Property::always("each_decision_names_the_position_it_read", each_decision_names_the_position_it_read),
        Property::always("no_id_is_given_twice", no_id_is_given_twice),
        Property::always("the_first_start_is_recorded_once", the_first_start_is_recorded_once),
        Property::always("no_vault_write_loses_another", no_vault_write_loses_another),
        Property::sometimes("one_tenant_binds_after_another_gave_up", |_: &Platform, s: &State| {
            s.tenants.iter().any(|tenant| tenant.bound) && s.tenants.iter().any(|tenant| tenant.abandoned)
        }),
        Property::sometimes("a_rotation_is_answered", |_: &Platform, s: &State| s.tenants.iter().any(|tenant| tenant.rotation_answered.is_some())),
        Property::sometimes("a_node_is_behind_a_rotation_not_yet_answered", |_: &Platform, s: &State| {
            s.tenants.iter().enumerate().any(|(i, tenant)| tenant.key_version > 0 && tenant.rotation_answered.is_none() && s.adopted.iter().any(|node| node[i] == 0))
        }),
    ]
}
