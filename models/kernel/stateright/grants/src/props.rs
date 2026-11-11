//! What S-POLICY-03, 04, 05, 09, 10 and 11 promise, read by walking the log entry by entry: each entry is judged on `fold` of what
//! came before it, so a property reads what was true where the entry stands, and nothing of the door's order or its switches.
//! `fold` is shared with the door, so a mistake in what an entry means is on both sides. Its branches are one line each, to be read
//! against SPEC.

use crate::model::*;
use stateright::Property;

fn each_entry(s: &State, judge: impl Fn(&Authority, Entry) -> bool) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| judge(&fold(&s.log[..i]), *entry))
}

/// Who owned, and could act as an owner, at that point. A person, and an owner grant, and never erased.
fn was_an_owner(held: &Authority, who: Who) -> bool {
    who.is_a_person() && held.owners.contains(&who) && !held.erased.contains(&who)
}

/// A current owner's move, made by them or by the agent acting for them, which holds their grants at the door (decision 134)
/// and may do everything they may (Sesh, decision 164 (d): "Everything an owner can"). An approval stays a person's own.
fn by_an_owner(held: &Authority, by: Who) -> bool {
    by.holds_the_grants_of().is_some_and(|person| was_an_owner(held, person))
}

/// S-POLICY-09: a move that changes the owners is a current owner's, their own or their agent's, or the platform's while there
/// is no owner to ask. An answer that gives ownership counts as such a change, and an approval is a person's own (S-POLICY-05).
fn each_change_of_owners_was_a_current_owners(_: &Grants, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| {
        let held = fold(&s.log[..i]);
        match *entry {
            Entry::GiveOwner { by: Who::Platform, .. } => held.live_owners() == 0,
            Entry::GiveOwner { by, .. } | Entry::TakeOwner { by, .. } => by_an_owner(&held, by),
            Entry::Answer { by, decision, .. } => match s.log.get(decision as usize) {
                Some(Entry::Ask(Asked::Ownership(_))) => was_an_owner(&held, by),
                _ => true,
            },
            Entry::ByApprover { decision, .. } => !matches!(s.log.get(decision as usize), Some(Entry::Ask(Asked::Ownership(_)))),
            _ => true,
        }
    })
}

/// A live app always has an owner, but for the time after its last owner's erasure.
fn a_live_app_has_an_owner_unless_its_last_was_erased(_: &Grants, s: &State) -> bool {
    (0..=s.log.len()).all(|end| {
        let held = fold(&s.log[..end]);
        !held.owners.is_empty() && (held.live_owners() > 0 || s.log[..end].iter().any(|entry| matches!(entry, Entry::Erased(_))))
    })
}

/// S-POLICY-03: each giving of the role was by someone policy lets give it: an owner here, or their agent, or the approver's or
/// an owner's answer.
fn no_one_gave_what_they_may_not_give(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::GiveRole { by, .. } => by_an_owner(held, by),
        _ => true,
    })
}

/// S-POLICY-05: an approval is a person's move or the approver's answer, never an agent's, a follow-on's, or one that a link's
/// role alone let through, and the approver answers no ask of its own.
fn each_approval_was_a_persons_or_the_approvers(_: &Grants, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| {
        let held = fold(&s.log[..i]);
        match *entry {
            Entry::Answer { by, .. } => by.is_a_person() && by != Who::Guest && (was_an_owner(&held, by) || held.roles.contains(&by)),
            Entry::ByApprover { decision, .. } => !matches!(s.log.get(decision as usize), Some(Entry::Ask(Asked::Role(Who::Approver)))),
            _ => true,
        }
    })
}

/// S-POLICY-05: among people, only a current owner accepts a permission diff.
fn each_approval_of_a_widening_was_an_owners_or_the_approvers(_: &Grants, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| {
        let held = fold(&s.log[..i]);
        match *entry {
            Entry::Answer { by, decision, .. } => match s.log.get(decision as usize) {
                Some(Entry::Ask(Asked::Widening(_))) => was_an_owner(&held, by),
                _ => true,
            },
            _ => true,
        }
    })
}

/// An approval commits only if what it was shown is still what would take effect.
fn each_approval_took_effect_on_what_it_was_shown(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::Answer { shown, .. } | Entry::ByApprover { shown, .. } => shown == held.content,
        _ => true,
    })
}

/// A decision has one answer.
fn each_decision_is_answered_once(_: &Grants, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| match *entry {
        Entry::Answer { decision, .. } | Entry::ByApprover { decision, .. } => !s.log[..i].iter().any(|earlier| {
            matches!(*earlier, Entry::Answer { decision: d, .. } | Entry::ByApprover { decision: d, .. } if d == decision)
        }),
        _ => true,
    })
}

/// Replay never asks the approver what it has answered.
fn the_approver_is_asked_nothing_it_has_answered(_: &Grants, s: &State) -> bool {
    !s.approver_asked_again
}

/// S-POLICY-04: what a node decides under is a prefix of what the log holds, so a lost commit decided nothing.
fn what_a_node_decides_under_is_in_the_log(_: &Grants, s: &State) -> bool {
    s.nodes.iter().all(|node| node.position as usize <= s.log.len())
}

/// What a node decides under only moves forward along the log.
fn a_nodes_position_never_goes_back(_: &Grants, s: &State) -> bool {
    !s.went_back
}

/// S-POLICY-04 and S-CLUSTER-01: once a change is answered, every node that may still decide has adopted it.
fn no_node_decides_under_what_an_answered_change_replaced(m: &Grants, s: &State) -> bool {
    let nodes = &s.nodes[..m.size.nodes as usize];
    s.answered.iter().all(|position| nodes.iter().all(|node| node.position > *position || !m.decides(node)))
}

pub fn all() -> Vec<Property<Grants>> {
    vec![
        Property::always("each_change_of_owners_was_a_current_owners", each_change_of_owners_was_a_current_owners),
        Property::always("a_live_app_has_an_owner_unless_its_last_was_erased", a_live_app_has_an_owner_unless_its_last_was_erased),
        Property::always("no_one_gave_what_they_may_not_give", no_one_gave_what_they_may_not_give),
        Property::always("each_approval_was_a_persons_or_the_approvers", each_approval_was_a_persons_or_the_approvers),
        Property::always("each_approval_of_a_widening_was_an_owners_or_the_approvers", each_approval_of_a_widening_was_an_owners_or_the_approvers),
        Property::always("each_approval_took_effect_on_what_it_was_shown", each_approval_took_effect_on_what_it_was_shown),
        Property::always("each_decision_is_answered_once", each_decision_is_answered_once),
        Property::always("the_approver_is_asked_nothing_it_has_answered", the_approver_is_asked_nothing_it_has_answered),
        Property::always("what_a_node_decides_under_is_in_the_log", what_a_node_decides_under_is_in_the_log),
        Property::always("a_nodes_position_never_goes_back", a_nodes_position_never_goes_back),
        Property::always("no_node_decides_under_what_an_answered_change_replaced", no_node_decides_under_what_an_answered_change_replaced),
        Property::sometimes("an_owner_gives_ownership_to_another", |_: &Grants, s: &State| fold(&s.log).live_owners() >= 2),
        Property::sometimes("the_last_owner_is_erased", |_: &Grants, s: &State| {
            let held = fold(&s.log);
            held.live_owners() == 0 && !held.owners.is_empty()
        }),
        Property::sometimes("the_platform_records_a_new_owner", |_: &Grants, s: &State| {
            s.log.iter().any(|entry| matches!(entry, Entry::GiveOwner { by: Who::Platform, .. }))
        }),
        Property::sometimes("the_approver_gives_a_role", |_: &Grants, s: &State| {
            fold(&s.log).roles.contains(&Who::Member) && s.log.iter().any(|entry| matches!(entry, Entry::ByApprover { .. }))
        }),
        Property::sometimes("an_owner_answers_a_widening", |_: &Grants, s: &State| {
            s.log.iter().any(|entry| matches!(entry, Entry::Answer { by: Who::FirstOwner, .. })) && fold(&s.log).content > 0
        }),
        Property::sometimes("a_node_decides_under_a_grant_it_has_adopted", |_: &Grants, s: &State| {
            s.nodes.iter().any(|node| fold(&s.log[..(node.position as usize).min(s.log.len())]).roles.contains(&Who::Member))
        }),
        Property::sometimes("a_change_is_answered_with_a_node_behind_it_lost", |_: &Grants, s: &State| {
            !s.answered.is_empty() && s.nodes.iter().any(|node| node.lease_lost)
        }),
    ]
}
