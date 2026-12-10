//! What S-POLICY-03, 04, 05, 09, 10 and 11 promise, read by walking the log entry by entry: each entry is judged on `fold` of what
//! came before it, so a property reads what was true where the entry stands, and nothing of the authorizer's order or its switches.
//! `fold` and `permitted` are shared with the authorizer, so a mistake in what an entry means, or in what a version's statements
//! say, is on both sides. Their branches are one line each, to be read against SPEC, and `read_back` says the same of the log
//! in other words, so a mistake in `fold` shows as the two apart.
//!
//! Since decision 191 (l) no property names an owner: a change is judged by the policy of the version served where it stands,
//! and the kernel's own rules (who deploys, the first bundle, a declared role, who approves) are judged whatever that policy
//! says. G-1, G-6, F1 and F2 below are the plant rounds' findings, as before.

use crate::model::*;
use stateright::{Model, Property};

fn each_entry(s: &State, judge: impl Fn(&Authority, Entry) -> bool) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| judge(&fold(&s.log[..i]), *entry))
}

/// The ask an answer at this position answers, if any.
fn asked_of(s: &State, decision: u8) -> Option<Asked> {
    match s.log.get(decision as usize) {
        Some(Entry::Ask(asked)) => Some(*asked),
        _ => None,
    }
}

/// S-POLICY-09, S-POLICY-03, S-POLICY-11: each change of an app that serves a bundle was one the version served at its position
/// permits its caller, under the built-in statements: a role given or taken, a link given or taken back, a deploy.
fn each_change_was_permitted_by_the_policy_it_was_decided_under(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| {
        let change = match entry {
            Entry::GiveRole { by, role, .. } => Some((by, Change::Give(role))),
            Entry::TakeRole { by, role, .. } => Some((by, Change::Take(role))),
            Entry::GiveLink { by } | Entry::TakeLink { by } => Some((by, Change::Link)),
            Entry::Deploy { by, .. } => Some((by, Change::Deploy)),
            _ => None,
        };
        held.content == 0 || change.is_none_or(|(by, change)| permitted(held, by, change, true))
    })
}

/// S-EVOLVE-01, kept in the kernel (decision 191 (k), #6): only a person, or an agent acting for one, deploys, whatever a
/// version's statements say, by a deploy or by an answer that serves a version.
fn only_a_person_or_their_agent_deployed(_: &Grants, s: &State) -> bool {
    let a_person_or_their_agent = |by: Who| by.is_a_person() || by == Who::AgentForMaker;
    s.log.iter().all(|entry| match *entry {
        Entry::Deploy { by, .. } => a_person_or_their_agent(by),
        Entry::Answer { by, decision, .. } => {
            !matches!(asked_of(s, decision), Some(Asked::Widening(_))) || a_person_or_their_agent(by)
        }
        _ => true,
    })
}

/// S-POLICY-09 (B1, decision 191 (p)): while no bundle is served, its maker, or an agent acting for them, deploys the first
/// one, and no approval of a version deploys it instead.
fn the_first_bundle_was_its_makers(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| {
        held.content != 0
            || match entry {
                Entry::Deploy { by, .. } => by.holds_the_grants_of() == Some(Who::Maker),
                Entry::Answer { decision, .. } | Entry::ByApprover { decision, .. } => {
                    !matches!(asked_of(s, decision), Some(Asked::Widening(_)))
                }
                _ => true,
            }
    })
}

/// S-POLICY-03 and S-POLICY-11: a grant names a role the bundle declares, so none is given, by a move or by an answer, and no
/// link is made, while no bundle is served.
fn no_grant_came_before_a_bundle_declared_it(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| {
        held.content != 0
            || match entry {
                Entry::GiveRole { .. } | Entry::GiveLink { .. } => false,
                Entry::Answer { decision, .. } | Entry::ByApprover { decision, .. } => {
                    !matches!(asked_of(s, decision), Some(Asked::Role(..)))
                }
                _ => true,
            }
    })
}

/// S-LOG-08: an erased person is a pseudonym no one acts as, so no entry after their erasure is theirs, made by them, by an
/// agent acting for them or by a follow-on they armed, whatever a statement permits.
fn no_erased_person_moved(_: &Grants, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| {
        mover(*entry).and_then(Who::person_behind).is_none_or(|p| !s.log[..i].contains(&Entry::Erased(p)))
    })
}

/// S-POLICY-10, G-1: the approver's answers are the ones its calls journal (`ByApprover`), never a move its principal makes
/// as a caller, which would go around `each_approver_answer_follows_its_call`.
fn the_approver_answered_only_through_its_call(_: &Grants, s: &State) -> bool {
    s.log.iter().all(|entry| !matches!(*entry, Entry::Answer { by: Who::Approver, .. }))
}

/// S-POLICY-05 and S-POLICY-11: a person who holds only a link answers nothing, whatever a statement says.
fn no_link_answered(_: &Grants, s: &State) -> bool {
    s.log.iter().all(|entry| !matches!(*entry, Entry::Answer { by: Who::Guest, .. }))
}

/// S-POLICY-05: the approver answers no ask its own principal made.
fn the_approver_answered_no_ask_of_its_own(_: &Grants, s: &State) -> bool {
    s.log.iter().all(|entry| match *entry {
        Entry::ByApprover { decision, .. } => !matches!(asked_of(s, decision), Some(Asked::Role(Who::Approver, _))),
        _ => true,
    })
}

/// S-POLICY-05, the one approval rule the kernel keeps of who approves (decision 191 (q)): no answer is its own asker's,
/// nor by an agent or a follow-on for the asker's person.
fn no_one_answered_their_own_ask(_: &Grants, s: &State) -> bool {
    s.log.iter().all(|entry| match *entry {
            Entry::Answer { by, decision, .. } => asked_of(s, decision).is_none_or(|asked| by.person_behind() != Some(asked.asker())),
            _ => true,
        })
}

/// S-POLICY-05: a caller's answer is one the policy lets it make, the change the answer makes (a role given, a version
/// deployed) being one the version served there permits it, a follow-on standing for who armed it, and the caller one the
/// policy lets answer at all: a person by the built-ins, anyone where a version says so.
fn each_callers_approval_was_one_the_policy_permits(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::Answer { by, decision, .. } => asked_of(s, decision).is_none_or(|asked| {
            let stands_for = if by == Who::TimerOfMaker { Who::Maker } else { by };
            let may_answer = by.is_a_person() || anyone_may_answer(held.content);
            may_answer && permitted(held, stands_for, asked.change(), true)
        }),
        _ => true,
    })
}

/// S-POLICY-10: no answer of the approver's gives a role whose holders the version's statements let change what the
/// approver may do, or serves a version that changes it, so an approver persuaded once can't widen every later decision.
fn no_approver_answer_reached_the_approver(_: &Grants, s: &State) -> bool {
    each_entry(s, |held, entry| match entry {
        Entry::ByApprover { decision, .. } => match asked_of(s, decision) {
            Some(Asked::Role(_, role)) => !reaches_the_approver(held, role),
            Some(Asked::Widening(content)) => !changes_what_reaches_the_approver(held.content, content),
            None => true,
        },
        _ => true,
    })
}

/// What the sheet says of this caller and change, read from `SHEET` and the log by `read_back`, apart from `permitted` and
/// `fold`: a forbid naming the caller wins, then any permit naming it. An erased person holds nothing, read from the log.
fn from_the_sheet(log: &[Entry], who: Who, change: Change) -> bool {
    let held = read_back(log);
    if held.content == 0 {
        return false;
    }
    let person = who.holds_the_grants_of().filter(|p| !log.contains(&Entry::Erased(*p)));
    let names = |n: Names| match n {
        Names::Holder(role) => person.is_some_and(|p| held.roles.contains(&(role, p))),
        Names::Anyone => true,
        Names::ThePlatform => who == Who::Platform,
    };
    let says = |permit: bool| {
        SHEET.iter().any(|&(content, p, n, changes)| {
            (content == 0 || content == held.content) && p == permit && names(n) && changes.contains(&change)
        })
    };
    !says(false) && says(true)
}

/// S-POLICY-09: the authorizer reads the version's statements as the sheet writes them, at every point of the log, for every
/// caller and change. `permitted` and the properties above share one reading; this holds it to `SHEET`'s.
fn the_authorizer_reads_the_sheet_as_written(_: &Grants, s: &State) -> bool {
    (0..=s.log.len()).all(|end| {
        let held = fold(&s.log[..end]);
        held.content == 0
            || EVERYONE.iter().all(|&who| {
                CHANGES.iter().all(|&change| permitted(&held, who, change, true) == from_the_sheet(&s.log[..end], who, change))
            })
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
        for role in ROLES {
            let holds = last(&|entry| match *entry {
                Entry::GiveRole { to, role: r, .. } if r == role => (to == who).then_some(true),
                Entry::TakeRole { from, role: r, .. } if r == role => (from == who).then_some(false),
                _ => (gives(entry) == Some(Asked::Role(who, role))).then_some(true),
            });
            if holds.unwrap_or(false) {
                held.roles.insert((role, who));
            }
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

/// S-POLICY-04: what decides is "the projection of those committed entries". The authorizer and these properties read it by `fold`,
/// so this reads it again by `read_back` and says the two agree, at every point of the log.
fn the_projection_is_what_the_log_says(_: &Grants, s: &State) -> bool {
    (0..=s.log.len()).all(|end| fold(&s.log[..end]) == read_back(&s.log[..end]))
}

/// Whether the log, past its start, holds an entry like this.
fn after_the_start(m: &Grants, s: &State, like: impl Fn(&Entry) -> bool) -> bool {
    s.log.iter().skip(m.start() as usize).any(like)
}

pub fn all() -> Vec<Property<Grants>> {
    vec![
        Property::always("each_change_was_permitted_by_the_policy_it_was_decided_under", each_change_was_permitted_by_the_policy_it_was_decided_under),
        Property::always("only_a_person_or_their_agent_deployed", only_a_person_or_their_agent_deployed),
        Property::always("the_first_bundle_was_its_makers", the_first_bundle_was_its_makers),
        Property::always("no_grant_came_before_a_bundle_declared_it", no_grant_came_before_a_bundle_declared_it),
        Property::always("no_erased_person_moved", no_erased_person_moved),
        Property::always("the_approver_answered_only_through_its_call", the_approver_answered_only_through_its_call),
        Property::always("no_link_answered", no_link_answered),
        Property::always("the_approver_answered_no_ask_of_its_own", the_approver_answered_no_ask_of_its_own),
        Property::always("no_one_answered_their_own_ask", no_one_answered_their_own_ask),
        Property::always("each_callers_approval_was_one_the_policy_permits", each_callers_approval_was_one_the_policy_permits),
        Property::always("no_approver_answer_reached_the_approver", no_approver_answer_reached_the_approver),
        Property::always("the_authorizer_reads_the_sheet_as_written", the_authorizer_reads_the_sheet_as_written),
        Property::always("each_approval_took_effect_on_what_it_was_shown", each_approval_took_effect_on_what_it_was_shown),
        Property::always("each_decision_is_answered_once", each_decision_is_answered_once),
        Property::always("the_approver_is_asked_nothing_it_has_answered", the_approver_is_asked_nothing_it_has_answered),
        Property::always("what_a_node_decides_under_is_in_the_log", what_a_node_decides_under_is_in_the_log),
        Property::always("a_nodes_position_never_goes_back", a_nodes_position_never_goes_back),
        Property::always("no_node_decides_under_what_an_answered_change_replaced", no_node_decides_under_what_an_answered_change_replaced),
        Property::always("each_approver_answer_follows_its_call", each_approver_answer_follows_its_call),
        Property::always("a_change_every_node_has_adopted_can_be_answered", a_change_every_node_has_adopted_can_be_answered),
        Property::always("a_renewed_node_has_adopted_every_change_committed_meanwhile", a_renewed_node_has_adopted_every_change_committed_meanwhile),
        Property::always("the_projection_is_what_the_log_says", the_projection_is_what_the_log_says),
        Property::always("each_approver_answer_answers_the_ask_it_was_sent", each_approver_answer_answers_the_ask_it_was_sent),
        Property::always("a_node_holding_its_lease_can_catch_up", a_node_holding_its_lease_can_catch_up),
        Property::sometimes("the_maker_deploys_the_first_bundle", |m: &Grants, s: &State| {
            !m.size.installed && s.log.iter().any(|entry| matches!(entry, Entry::Deploy { by: Who::Maker, .. }))
        }),
        Property::sometimes("the_role_the_app_calls_owner_passes_to_another", |m: &Grants, s: &State| {
            after_the_start(m, s, |entry| matches!(entry, Entry::GiveRole { by: Who::Maker, to: Who::SecondPerson, role: Role::Owner }))
        }),
        Property::sometimes("a_role_holder_is_erased", |_: &Grants, s: &State| {
            let held = fold(&s.log);
            held.erased.iter().any(|who| held.roles.iter().any(|(_, holder)| holder == who))
        }),
        Property::sometimes("the_platform_gives_a_role", |m: &Grants, s: &State| {
            after_the_start(m, s, |entry| matches!(entry, Entry::GiveRole { by: Who::Platform, .. }))
        }),
        Property::sometimes("the_role_owner_does_nothing_where_the_version_gives_it_nothing", |_: &Grants, s: &State| {
            let held = fold(&s.log);
            held.content == 2 && held.holds(Who::Maker, Role::Owner) && !permitted(&held, Who::Maker, Change::Give(Role::Editor), true)
        }),
        Property::sometimes("a_member_deploys_where_the_policy_lets_anyone", |_: &Grants, s: &State| {
            s.log.iter().any(|entry| matches!(entry, Entry::Deploy { by: Who::Member, .. }))
        }),
        Property::sometimes("the_approver_gives_a_role", |_: &Grants, s: &State| {
            fold(&s.log).roles.contains(&(Role::Editor, Who::Member)) && s.log.iter().any(|entry| matches!(entry, Entry::ByApprover { .. }))
        }),
        Property::sometimes("a_caller_the_policy_permits_answers_a_widening", |_: &Grants, s: &State| {
            s.log.iter().any(|entry| match *entry {
                Entry::Answer { decision, .. } => matches!(asked_of(s, decision), Some(Asked::Widening(_))),
                _ => false,
            })
        }),
        Property::sometimes("an_agent_answers_where_the_policy_lets_it", |_: &Grants, s: &State| {
            s.log.iter().any(|entry| matches!(entry, Entry::Answer { by: Who::AgentForMaker, .. }))
        }),
        Property::sometimes("the_platform_gives_owner_again_once_no_one_holds_it", |m: &Grants, s: &State| {
            s.log.iter().enumerate().skip(m.start() as usize).any(|(i, entry)| {
                let held = fold(&s.log[..i]);
                matches!(entry, Entry::GiveRole { by: Who::Platform, role: Role::Owner, .. })
                    && !PEOPLE.iter().any(|p| held.holds(*p, Role::Owner))
            })
        }),
        Property::sometimes("a_node_decides_under_a_grant_it_has_adopted", |_: &Grants, s: &State| {
            s.nodes.iter().any(|node| {
                fold(&s.log[..(node.position as usize).min(s.log.len())]).roles.contains(&(Role::Editor, Who::Member))
            })
        }),
        Property::sometimes("a_change_is_answered_with_a_node_behind_it_lost", |m: &Grants, s: &State| {
            s.answered.len() > m.start() as usize && s.nodes.iter().any(|node| node.lease_lost)
        }),
        Property::sometimes("a_change_is_answered", |m: &Grants, s: &State| s.answered.len() > m.start() as usize),
        Property::sometimes("a_lease_comes_back", |_: &Grants, s: &State| {
            s.leases_lost > 0 && s.nodes.iter().all(|node| !node.lease_lost)
        }),
    ]
}
