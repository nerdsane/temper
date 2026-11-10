//! What S-POLICY-03, 04, 05, 09, 10 and 11 promise, read by walking the log entry by entry: each entry is judged on `fold` of what
//! came before it, so a property reads what was true where the entry stands, and nothing of the door's order or its switches.
//! `fold` is shared with the door, so a mistake in what an entry means is on both sides. Its branches are one line each, to be read
//! against SPEC, and `read_back` says the same of the log in other words, so a mistake in `fold` shows as the two apart.
//!
//! The properties after `no_node_decides_under_what_an_answered_change_replaced` are what the second plant round found missing in
//! `../grants` (its findings G-1 to G-6), each named by the finding it answers.

use crate::model::*;
use stateright::{Model, Property};

fn each_entry(s: &State, judge: impl Fn(&Authority, Entry) -> bool) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| judge(&fold(&s.log[..i]), *entry))
}

/// Who owned, and could act as an owner, at that point. A person, and an owner grant, and never erased.
fn was_an_owner(held: &Authority, who: Who) -> bool {
    who.is_a_person() && held.owners.contains(&who) && !held.erased.contains(&who)
}

/// An owner's move: a current owner's own, or one made for a current owner by whoever holds that person's grants at the door,
/// an agent acting for them (decision 134) or a follow-on they armed, which acts as them (S-AUTH-07). An approval is narrower,
/// and these properties don't judge one.
fn an_owners_move(held: &Authority, by: Who) -> bool {
    was_an_owner(held, by) || (matches!(by, Who::AgentForFirstOwner | Who::TimerOfFirstOwner) && was_an_owner(held, Who::FirstOwner))
}

/// S-POLICY-09: a move that changes the owners is a current owner's own, or the platform's while there is no owner to ask. An
/// answer that gives ownership counts as such a change.
fn each_change_of_owners_was_a_current_owners(_: &Grants, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| {
        let held = fold(&s.log[..i]);
        match *entry {
            Entry::GiveOwner { by: Who::Platform, .. } => held.live_owners() == 0,
            Entry::GiveOwner { by, .. } | Entry::TakeOwner { by, .. } => was_an_owner(&held, by),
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

/// S-POLICY-03: each giving of the role was by someone policy lets give it: an owner here, or the approver's or an owner's answer.
fn no_one_gave_what_they_may_not_give(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::GiveRole { by, .. } => was_an_owner(held, by),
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

/// G-1, S-POLICY-10: a request "first goes to the app's approver", and what the kernel commits as the approver's is its answer to
/// that call, so no approver's answer is on the log for a decision it was never sent.
fn each_approver_answer_follows_its_call(_: &Grants, s: &State) -> bool {
    s.log.iter().all(|entry| match *entry {
        Entry::ByApprover { decision, .. } => s.approver_asked.contains(&decision),
        _ => true,
    })
}

/// G-2, S-POLICY-09: a change of owners "never removes the last owner". A move that takes a live owner leaves another.
fn no_move_takes_the_last_live_owner(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::TakeOwner { from, .. } => !was_an_owner(held, from) || held.live_owners() >= 2,
        _ => true,
    })
}

/// G-2: the app is left with no live owner only by the erasure of its last one, not by any move after some erasure.
fn a_live_app_loses_its_last_live_owner_only_to_an_erasure(_: &Grants, s: &State) -> bool {
    (0..s.log.len()).all(|i| {
        let (before, after) = (fold(&s.log[..i]), fold(&s.log[..=i]));
        before.live_owners() == 0 || after.live_owners() > 0 || matches!(s.log[i], Entry::Erased(_))
    })
}

/// G-3, S-POLICY-05 and S-POLICY-10: the served version, and with it the standing policy, moves only by an owner's move.
fn each_deploy_was_an_owners(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::Deploy { by, .. } => an_owners_move(held, by),
        _ => true,
    })
}

/// G-4, S-POLICY-11 and S-POLICY-03: "a move that policy allows makes such a grant", and here policy lets an owner make it.
/// Taking it back is a grant change too (S-POLICY-04).
fn each_link_change_was_an_owners(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::GiveLink { by } | Entry::TakeLink { by } => an_owners_move(held, by),
        _ => true,
    })
}

/// G-5, S-POLICY-03 and S-POLICY-04: taking a role away raises no one, but it is still a grant change, so a move policy allows.
fn each_role_taken_was_an_owners(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::TakeRole { by, .. } => an_owners_move(held, by),
        _ => true,
    })
}

/// G-6, S-POLICY-04 and S-CLUSTER-01, the barrier's other half: once every node that may still decide has adopted a change,
/// nothing holds its answer back. Read through `next_state`, as a step would be taken, so a barrier stuck shut fails here.
fn a_change_every_node_has_adopted_can_be_answered(m: &Grants, s: &State) -> bool {
    let nodes = &s.nodes[..m.size.nodes as usize];
    m.size.nodes == 0
        || (0..s.log.len() as u8).all(|position| {
            s.answered.contains(&position)
                || !nodes.iter().all(|node| node.position > position || node.lease_lost)
                || m.next_state(s, Step::Answer(position)).is_some()
        })
}

/// S-POLICY-04, in its own words: a node whose lease has run out decides nothing "until it has adopted every change committed
/// meanwhile", so its lease comes back only then. Stronger than `no_node_decides_under_what_an_answered_change_replaced` needs
/// here, since a change it hasn't adopted can't be answered while it holds a lease, but it is what SPEC says.
fn a_renewed_node_has_adopted_every_change_committed_meanwhile(_: &Grants, s: &State) -> bool {
    !s.renewed_behind
}

/// What the log says, in other words than `fold`'s: for each fact, the last entry that speaks of it. An answer speaks as what
/// it answers asked for.
fn read_back(log: &[Entry]) -> Authority {
    let gives = |entry: &Entry| match *entry {
        Entry::Answer { decision, .. } | Entry::ByApprover { decision, .. } => match log.get(decision as usize) {
            Some(Entry::Ask(asked)) => Some(*asked),
            _ => None,
        },
        _ => None,
    };
    let last = |says: &dyn Fn(&Entry) -> Option<bool>| log.iter().rev().find_map(says);
    let mut held = Authority::default();
    for who in EVERYONE {
        let owner = last(&|entry| match *entry {
            Entry::GiveOwner { to, .. } => (to == who).then_some(true),
            Entry::TakeOwner { from, .. } => (from == who).then_some(false),
            _ => (gives(entry) == Some(Asked::Ownership(who))).then_some(true),
        });
        if owner.unwrap_or(who == Who::FirstOwner) {
            held.owners.insert(who);
        }
        let role = last(&|entry| match *entry {
            Entry::GiveRole { to, .. } => (to == who).then_some(true),
            Entry::TakeRole { from, .. } => (from == who).then_some(false),
            _ => (gives(entry) == Some(Asked::Role(who))).then_some(true),
        });
        if role.unwrap_or(false) {
            held.roles.insert(who);
        }
        if log.contains(&Entry::Erased(who)) {
            held.erased.insert(who);
        }
    }
    held.link = last(&|entry| match *entry {
        Entry::GiveLink { .. } => Some(true),
        Entry::TakeLink { .. } => Some(false),
        _ => None,
    })
    .unwrap_or(false);
    held.content = log
        .iter()
        .rev()
        .find_map(|entry| match (*entry, gives(entry)) {
            (Entry::Deploy { content, .. }, _) | (_, Some(Asked::Widening(content))) => Some(content),
            _ => None,
        })
        .unwrap_or(0);
    held.answered = log
        .iter()
        .filter_map(|entry| match *entry {
            Entry::Answer { decision, .. } | Entry::ByApprover { decision, .. } => Some(decision),
            _ => None,
        })
        .collect();
    held
}

/// F1 (plant round 3), S-POLICY-10: the kernel sends the approver "the decision's id and content hash", and S-POLICY-05: an
/// approval names its decision by id and by the content hash of exactly what it allows. So each approver's answer on the log
/// answers the ask its call was about, not whatever ask stands at that position now. `each_approver_answer_follows_its_call`
/// reads only the position.
fn each_approver_answer_answers_the_ask_it_was_sent(_: &Grants, s: &State) -> bool {
    s.log.iter().all(|entry| match *entry {
        Entry::ByApprover { decision, .. } => match s.log.get(decision as usize) {
            Some(Entry::Ask(asked)) => s.approver_was_sent.contains(&(decision, *asked)),
            _ => true,
        },
        _ => true,
    })
}

/// F2 (plant round 3), S-POLICY-04 and S-CLUSTER-01, in G-6's shape and read through `next_state`: a node that holds its lease
/// and is behind the log can read and hear its way to the log's end, by a read already on its way back, one `Read`, or one
/// `Hear` then one `Read`. G-6 says a change every node has adopted can be answered; this says a node can adopt it, so a node
/// that reads only its own copy, which never adopts and so lets no change be answered, fails here.
fn a_node_holding_its_lease_can_catch_up(m: &Grants, s: &State) -> bool {
    let end = s.log.len() as u8;
    (0..m.size.nodes).all(|n| {
        let i = n as usize;
        let gets_there = |st: &State| {
            (0..2u8).any(|r| {
                st.nodes[i].reads[r as usize] == Some(end)
                    && m.next_state(st, Step::Hear(n, r)).is_some_and(|after| after.nodes[i].position == end)
            })
        };
        let hear_then_read = |r: u8| {
            m.next_state(s, Step::Hear(n, r))
                .is_some_and(|st| m.next_state(&st, Step::Read(n)).is_some_and(|st2| gets_there(&st2)))
        };
        s.nodes[i].lease_lost
            || s.nodes[i].position >= end
            || gets_there(s)
            || m.next_state(s, Step::Read(n)).is_some_and(|st| gets_there(&st))
            || (0..2u8).any(hear_then_read)
    })
}

/// F3 (plant round 3), S-POLICY-10: a request about the owners "goes only to an owner, and no approver answer changes them". The
/// second half is `each_change_of_owners_was_a_current_owners`; this is the first: the kernel never calls the approver about a
/// position holding an ask for ownership.
fn no_ask_about_the_owners_goes_to_the_approver(_: &Grants, s: &State) -> bool {
    s.approver_asked.iter().all(|d| !matches!(s.log.get(*d as usize), Some(Entry::Ask(Asked::Ownership(_)))))
}

/// F4 (plant round 3), S-POLICY-09 and S-LOG-08: an erased person's grant stays on the log "under a pseudonym no one can act
/// as", so no entry is a move by a person erased before it, whatever grant or role they held. Owner moves read erasure through
/// `Authority::is_owner`; this reads every move that names who made it, an answer by a role included.
fn an_erased_person_makes_no_move(_: &Grants, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| {
        let by = match *entry {
            Entry::GiveOwner { by, .. } | Entry::TakeOwner { by, .. } => by,
            Entry::GiveRole { by, .. } | Entry::TakeRole { by, .. } => by,
            Entry::GiveLink { by } | Entry::TakeLink { by } | Entry::Deploy { by, .. } | Entry::Answer { by, .. } => by,
            _ => return true,
        };
        !fold(&s.log[..i]).erased.contains(&by)
    })
}

/// Plant round 4, S-POLICY-10: a request the approver "hands up, fails to answer or cannot take inside its envelope ... waits
/// for an owner, and an owner may always approve or revoke directly". So wherever an answer can be made (nothing on its way, room
/// in the log), each pending ask has an answer some live owner may make, whatever the approver was sent: read off the steps the
/// model offers, as G-6 reads an answer that can go. A widening to the content already live is left out, since no answer to it
/// changes what serves. The door's safety properties can't see a door that refuses an owner while the approver holds the ask.
fn an_owner_may_always_answer_a_pending_ask(m: &Grants, s: &State) -> bool {
    if s.tail.is_some() || s.log.len() >= m.size.entries as usize || m.size.plain_changes {
        return true;
    }
    let held = fold(&s.log);
    let owners: Vec<Who> = PEOPLE.into_iter().filter(|who| held.is_owner(*who)).collect();
    if owners.is_empty() {
        return true;
    }
    let mut steps = vec![];
    m.actions(s, &mut steps);
    s.log.iter().enumerate().all(|(position, entry)| {
        let decision = position as u8;
        match *entry {
            Entry::Ask(Asked::Widening(content)) if content == held.content => true,
            Entry::Ask(_) if !held.answered.contains(&decision) => owners.iter().any(|by| {
                (0..=m.size.contents).any(|shown| steps.contains(&Step::Do(Entry::Answer { by: *by, decision, shown })))
            }),
            _ => true,
        }
    })
}

/// S-POLICY-04: what decides is "the projection of those committed entries". The door and these properties read it by `fold`,
/// so this reads it again by `read_back` and says the two agree, at every point of the log.
fn the_projection_is_what_the_log_says(_: &Grants, s: &State) -> bool {
    (0..=s.log.len()).all(|end| fold(&s.log[..end]) == read_back(&s.log[..end]))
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
        Property::always("each_approver_answer_follows_its_call", each_approver_answer_follows_its_call),
        Property::always("no_move_takes_the_last_live_owner", no_move_takes_the_last_live_owner),
        Property::always("a_live_app_loses_its_last_live_owner_only_to_an_erasure", a_live_app_loses_its_last_live_owner_only_to_an_erasure),
        Property::always("each_deploy_was_an_owners", each_deploy_was_an_owners),
        Property::always("each_link_change_was_an_owners", each_link_change_was_an_owners),
        Property::always("each_role_taken_was_an_owners", each_role_taken_was_an_owners),
        Property::always("a_change_every_node_has_adopted_can_be_answered", a_change_every_node_has_adopted_can_be_answered),
        Property::always("a_renewed_node_has_adopted_every_change_committed_meanwhile", a_renewed_node_has_adopted_every_change_committed_meanwhile),
        Property::always("the_projection_is_what_the_log_says", the_projection_is_what_the_log_says),
        Property::always("each_approver_answer_answers_the_ask_it_was_sent", each_approver_answer_answers_the_ask_it_was_sent),
        Property::always("a_node_holding_its_lease_can_catch_up", a_node_holding_its_lease_can_catch_up),
        Property::always("no_ask_about_the_owners_goes_to_the_approver", no_ask_about_the_owners_goes_to_the_approver),
        Property::always("an_erased_person_makes_no_move", an_erased_person_makes_no_move),
        Property::always("an_owner_may_always_answer_a_pending_ask", an_owner_may_always_answer_a_pending_ask),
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
        Property::sometimes("a_change_is_answered", |_: &Grants, s: &State| !s.answered.is_empty()),
        Property::sometimes("a_lease_comes_back", |_: &Grants, s: &State| {
            s.leases_lost > 0 && s.nodes.iter().all(|node| !node.lease_lost)
        }),
    ]
}
