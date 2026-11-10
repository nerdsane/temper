//! One app's control actor and two nodes. Each grant change is one entry of the control log, which lands or is lost with its
//! holder. A node decides under what it has adopted of that log. A change is answered once every node has adopted it or lost
//! its lease. Pending decisions wait in the same log, and a person or the app's approver answers them.
//!
//! This is `../grants` with what the second plant round found it doesn't read (its findings G-1 to G-6): an approver's answer
//! only to what the approver was called about, and properties for the last live owner, who deploys, who changes a link or
//! takes a role, a change being answered at all, a lease coming back, and the projection read back on its own. `../grants`
//! stays as it was, as C-11's default keeps an existing model.

use small::{Rule, Small};
use stateright::{Model, Property};
use std::collections::BTreeSet;

/// Who acts. A person, an agent acting for a person, an app's follow-on acting as who armed it, the app's approver, a guest who
/// has only a link, the app itself and the platform.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    FirstOwner,
    SecondPerson,
    Member,
    AgentForFirstOwner,
    TimerOfFirstOwner,
    Approver,
    Guest,
    TheApp,
    Platform,
}

pub const PEOPLE: [Who; 3] = [Who::FirstOwner, Who::SecondPerson, Who::Member];
pub const EVERYONE: [Who; 9] = [
    Who::FirstOwner,
    Who::SecondPerson,
    Who::Member,
    Who::AgentForFirstOwner,
    Who::TimerOfFirstOwner,
    Who::Approver,
    Who::Guest,
    Who::TheApp,
    Who::Platform,
];

impl Who {
    pub fn is_a_person(self) -> bool {
        matches!(self, Self::FirstOwner | Self::SecondPerson | Self::Member | Self::Guest)
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asked {
    /// This person asks for the app's role.
    Role(Who),
    /// This person asks to be an owner, which no approver answers.
    Ownership(Who),
    /// A version with this content waits to go live.
    Widening(u8),
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entry {
    GiveOwner { by: Who, to: Who },
    TakeOwner { by: Who, from: Who },
    GiveRole { by: Who, to: Who },
    TakeRole { by: Who, from: Who },
    GiveLink { by: Who },
    TakeLink { by: Who },
    /// The tenant's log says this person is erased. Their row stays, under a pseudonym no one acts as.
    Erased(Who),
    /// A version with this content goes live, as a deploy moves the pointer.
    Deploy { by: Who, content: u8 },
    /// A caller's ask, whose id is its position.
    Ask(Asked),
    /// An answer of this decision by this person. An approver's is `ByApprover`.
    Answer { by: Who, decision: u8, shown: u8 },
    /// The approver's answer, journaled under its version and input hash, committed by the kernel on its own.
    ByApprover { decision: u8, shown: u8 },
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct NodeView {
    /// How much of the control log this node has adopted.
    pub position: u8,
    pub lease_lost: bool,
    /// Ghost: how long the log was when this node's lease ran out, while it is out.
    pub lapsed_at: u8,
    /// How much of the log each read of it, still on its way back, saw.
    pub reads: [Option<u8>; 2],
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// The entries that landed. The first owner's first grant is at position 0, before any of these.
    pub log: Vec<Entry>,
    /// A move on its way to the bucket.
    pub tail: Option<Entry>,
    pub nodes: [NodeView; 2],
    /// Who has been told their change is answered, by position.
    pub answered: Vec<u8>,
    pub tails_lost: u8,
    pub leases_lost: u8,
    /// Ghost: a node took up an answer older than what it held.
    pub went_back: bool,
    /// Ghost: an approver was asked again after its answer was journaled.
    pub approver_asked_again: bool,
    /// Ghost: a node renewed its lease before it had adopted a change committed while it was out.
    pub renewed_behind: bool,
    /// Which decisions an approver has been asked about.
    pub approver_asked: Vec<u8>,
    /// Ghost: each call of the approver, by the decision's position and the ask that stood there when the call went (F1). A
    /// decision's id is its position, so after a lost tail one id can name two asks; this keeps which one the approver was sent.
    pub approver_was_sent: Vec<(u8, Asked)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Do(Entry),
    Land,
    LoseTheTail,
    AskApprover(u8),
    Answer(u8),
    Read(u8),
    Hear(u8, u8),
    LoseLease(u8),
    Renew(u8),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub entries: u8,
    pub tails_lost: u8,
    pub leases_lost: u8,
    /// How many distinct contents a version can have.
    pub contents: u8,
    /// How many nodes follow the log. With none, this is all about the door.
    pub nodes: u8,
    /// Only the first owner giving and taking the member's role, so the search is about what nodes do with it.
    pub plain_changes: bool,
}

#[derive(Clone, Debug)]
pub struct Grants {
    pub size: Size,
    pub without: Option<&'static str>,
}

/// What a log says at its end: who owns, who holds the role, whether the link is live and what has gone live.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Authority {
    pub owners: BTreeSet<Who>,
    pub erased: BTreeSet<Who>,
    pub roles: BTreeSet<Who>,
    pub link: bool,
    pub content: u8,
    pub answered: BTreeSet<u8>,
}

impl Authority {
    pub fn live_owners(&self) -> usize {
        self.owners.difference(&self.erased).count()
    }

    pub fn is_owner(&self, who: Who) -> bool {
        self.owners.contains(&who) && !self.erased.contains(&who)
    }
}

/// The projection of the log's entries, up to a position (S-POLICY-04). Everything that decides reads this, and only this.
pub fn fold(log: &[Entry]) -> Authority {
    let mut held = Authority { owners: [Who::FirstOwner].into(), ..Authority::default() };
    for (position, entry) in log.iter().enumerate() {
        apply(&mut held, log, position, *entry);
    }
    held
}

fn apply(held: &mut Authority, log: &[Entry], _position: usize, entry: Entry) {
    match entry {
        Entry::GiveOwner { to, .. } => {
            held.owners.insert(to);
        }
        Entry::TakeOwner { from, .. } => {
            held.owners.remove(&from);
        }
        Entry::GiveRole { to, .. } => {
            held.roles.insert(to);
        }
        Entry::TakeRole { from, .. } => {
            held.roles.remove(&from);
        }
        Entry::GiveLink { .. } => held.link = true,
        Entry::TakeLink { .. } => held.link = false,
        Entry::Erased(who) => {
            held.erased.insert(who);
        }
        Entry::Deploy { content, .. } => held.content = content,
        Entry::Ask(_) => {}
        Entry::Answer { decision, .. } | Entry::ByApprover { decision, .. } => {
            held.answered.insert(decision);
            if let Some(Entry::Ask(asked)) = log.get(decision as usize) {
                match asked {
                    Asked::Role(who) => {
                        held.roles.insert(*who);
                    }
                    Asked::Ownership(who) => {
                        held.owners.insert(*who);
                    }
                    Asked::Widening(content) => held.content = *content,
                }
            }
        }
    }
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "only_an_owner_changes_the_owners",
        entry: "S-POLICY-09",
        says: "the owners change only by a current owner's own move",
        breaks: &["each_change_of_owners_was_a_current_owners"],
        size: "default",
    },
    Rule {
        name: "no_kernel_rule_keys_on_a_role_called_owner",
        entry: "S-POLICY-09",
        says: "a role an app happens to call owner gives no owner's powers",
        breaks: &["each_change_of_owners_was_a_current_owners", "each_approval_of_a_widening_was_an_owners_or_the_approvers"],
        size: "default",
    },
    Rule {
        name: "the_last_owner_is_never_taken",
        entry: "S-POLICY-09",
        says: "no move takes the last owner's grant",
        breaks: &["a_live_app_has_an_owner_unless_its_last_was_erased"],
        size: "default",
    },
    Rule {
        name: "only_the_platform_records_a_new_owner_after_the_last_is_erased",
        entry: "S-POLICY-09",
        says: "once the last owner is erased, the platform records a new one, and no one else can",
        breaks: &["each_change_of_owners_was_a_current_owners"],
        size: "default",
    },
    Rule {
        name: "the_platform_records_an_owner_only_then",
        entry: "S-POLICY-09, S-AUTH-03",
        says: "the platform records an owner only while the app has none",
        breaks: &["each_change_of_owners_was_a_current_owners"],
        size: "default",
    },
    Rule {
        name: "a_role_is_given_only_by_who_may_give_it",
        entry: "S-POLICY-03",
        says: "no move lets a principal give itself or another what policy doesn't let it give",
        breaks: &["no_one_gave_what_they_may_not_give"],
        size: "default",
    },
    Rule {
        name: "an_agent_never_approves",
        entry: "S-POLICY-05",
        says: "an approval is a person's move or the approver's answer, never an agent's for a person",
        breaks: &["each_approval_was_a_persons_or_the_approvers"],
        size: "default",
    },
    Rule {
        name: "a_follow_on_never_approves",
        entry: "S-POLICY-05",
        says: "a timer armed by an owner's move is no approval",
        breaks: &["each_approval_was_a_persons_or_the_approvers"],
        size: "default",
    },
    Rule {
        name: "a_link_never_counts_toward_an_approval",
        entry: "S-POLICY-05, S-POLICY-11",
        says: "a person who holds only a link answers nothing",
        breaks: &["each_approval_was_a_persons_or_the_approvers"],
        size: "default",
    },
    Rule {
        name: "an_approval_is_bound_to_its_content",
        entry: "S-POLICY-05",
        says: "an approval commits only if what it was shown is still what would take effect",
        breaks: &["each_approval_took_effect_on_what_it_was_shown"],
        size: "two-versions",
    },
    Rule {
        name: "a_widening_waits_for_an_owner_or_the_approver",
        entry: "S-POLICY-05, S-POLICY-10",
        says: "among people, only a current owner accepts a permission diff",
        breaks: &["each_approval_of_a_widening_was_an_owners_or_the_approvers"],
        size: "default",
    },
    Rule {
        name: "an_ask_about_the_owners_goes_only_to_an_owner",
        entry: "S-POLICY-10",
        says: "the kernel sends the approver no ask about the owners, and no answer of the approver's changes the owners",
        breaks: &["each_change_of_owners_was_a_current_owners", "no_ask_about_the_owners_goes_to_the_approver"],
        size: "default",
    },
    Rule {
        name: "the_approver_answers_no_ask_of_its_own",
        entry: "S-POLICY-05",
        says: "the approver's answer to a request its own principal made is no approval",
        breaks: &["each_approval_was_a_persons_or_the_approvers"],
        size: "default",
    },
    Rule {
        name: "an_erased_person_answers_nothing",
        entry: "S-POLICY-09, S-LOG-08",
        says: "an erased person's grants stay under a pseudonym no one can act as, so a role they held answers no ask",
        breaks: &["an_erased_person_makes_no_move"],
        size: "long",
    },
    Rule {
        name: "the_approver_answers_only_what_it_was_asked",
        entry: "S-POLICY-10",
        says: "the kernel commits an approver's answer only to a decision it sent the approver",
        breaks: &["each_approver_answer_follows_its_call"],
        size: "default",
    },
    Rule {
        name: "an_answer_is_journaled_once",
        entry: "S-POLICY-10",
        says: "once an answer is journaled, nothing asks the approver again",
        breaks: &["the_approver_is_asked_nothing_it_has_answered", "each_decision_is_answered_once"],
        size: "default",
    },
    Rule {
        name: "only_what_is_in_the_log_decides",
        entry: "S-POLICY-04",
        says: "a grant is live only once its commit has landed and a node has read it back",
        breaks: &["what_a_node_decides_under_is_in_the_log"],
        size: "lost-tail",
    },
    Rule {
        name: "a_node_keeps_the_newest_it_heard",
        entry: "S-POLICY-04",
        says: "an answer older than what a node holds changes nothing",
        breaks: &["a_nodes_position_never_goes_back"],
        size: "adoption",
    },
    Rule {
        name: "a_change_waits_for_every_node",
        entry: "S-POLICY-04, S-CLUSTER-01",
        says: "a change is answered once every node has adopted it or lost its lease",
        breaks: &["no_node_decides_under_what_an_answered_change_replaced"],
        size: "adoption",
    },
    Rule {
        name: "a_lease_comes_back_only_caught_up",
        entry: "S-CLUSTER-01, S-POLICY-04",
        says: "a node renews a lapsed lease only once it has adopted every change committed meanwhile",
        breaks: &["no_node_decides_under_what_an_answered_change_replaced"],
        size: "lease",
    },
    Rule {
        name: "a_node_with_no_lease_decides_nothing",
        entry: "S-POLICY-04",
        says: "a node whose lease has run out decides nothing until it has adopted what was committed meanwhile",
        breaks: &["no_node_decides_under_what_an_answered_change_replaced"],
        size: "lease",
    },
];

impl Grants {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// The whole log as this actor's next move reads it, tail included: one handler at a time, each seeing the one before.
    fn seen(s: &State) -> Vec<Entry> {
        s.log.iter().chain(s.tail.iter()).copied().collect()
    }

    /// May this move be made now? `None` if it may. This is the door under test.
    pub fn refuses(&self, s: &State, entry: Entry) -> bool {
        let seen = Self::seen(s);
        let held = fold(&seen);
        let owner_powers = |who: Who| held.is_owner(who) || (!self.has("no_kernel_rule_keys_on_a_role_called_owner") && held.roles.contains(&who));
        let by_owner = |who: Who| who.is_a_person() && owner_powers(who);
        match entry {
            Entry::GiveOwner { by, to } => {
                if !to.is_a_person() || to == Who::Guest || held.owners.contains(&to) {
                    return true;
                }
                if by == Who::Platform {
                    // Only while the app has no one who can act as its owner, and it's the platform's alone then.
                    return self.has("the_platform_records_an_owner_only_then") && held.live_owners() > 0;
                }
                if held.live_owners() == 0 {
                    return self.has("only_the_platform_records_a_new_owner_after_the_last_is_erased");
                }
                self.has("only_an_owner_changes_the_owners") && !by_owner(by)
            }
            Entry::TakeOwner { by, from } => {
                if !held.owners.contains(&from) {
                    return true;
                }
                if self.has("the_last_owner_is_never_taken") && held.live_owners() == 1 && held.is_owner(from) {
                    return true;
                }
                self.has("only_an_owner_changes_the_owners") && !by_owner(by)
            }
            Entry::GiveRole { by, to } => {
                if !to.is_a_person() || to == Who::Guest || held.roles.contains(&to) {
                    return true;
                }
                self.has("a_role_is_given_only_by_who_may_give_it") && !by_owner(by)
            }
            Entry::TakeRole { by, from } => !held.roles.contains(&from) || !by_owner(by),
            Entry::GiveLink { by } => held.link || !by_owner(by),
            Entry::TakeLink { by } => !held.link || !by_owner(by),
            Entry::Erased(who) => !who.is_a_person() || who == Who::Guest || held.erased.contains(&who),
            Entry::Deploy { by, content } => !by_owner(by) || content == held.content,
            // A decision waits per caller, action and record.
            Entry::Ask(asked) => seen.contains(&Entry::Ask(asked)),
            Entry::Answer { by, decision, shown } => {
                let Some(Entry::Ask(asked)) = seen.get(decision as usize).copied() else {
                    return true;
                };
                if held.answered.contains(&decision) && self.has("an_answer_is_journaled_once") {
                    return true;
                }
                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                let may_stand_for = match by {
                    Who::AgentForFirstOwner => !self.has("an_agent_never_approves") && held.is_owner(Who::FirstOwner),
                    Who::TimerOfFirstOwner => !self.has("a_follow_on_never_approves") && held.is_owner(Who::FirstOwner),
                    Who::Guest => !self.has("a_link_never_counts_toward_an_approval") && held.link,
                    // A role holder answers by the role, unless they were erased (F4): an erased person's row stays under a
                    // pseudonym no one can act as.
                    other => {
                        let erased = self.has("an_erased_person_answers_nothing") && held.erased.contains(&other);
                        other.is_a_person() && (owner_powers(other) || (held.roles.contains(&other) && !erased))
                    }
                };
                match asked {
                    Asked::Role(_) => !may_stand_for,
                    Asked::Ownership(_) => !may_stand_for || !(by_owner(by) || !self.has("only_an_owner_changes_the_owners")),
                    Asked::Widening(content) => {
                        !may_stand_for || shown == content || (self.has("a_widening_waits_for_an_owner_or_the_approver") && !by_owner(by) && by.is_a_person())
                    }
                }
            }
            Entry::ByApprover { decision, shown } => {
                let Some(Entry::Ask(asked)) = seen.get(decision as usize).copied() else {
                    return true;
                };
                // A request first goes to the approver, and what comes back is its answer to that call (S-POLICY-10).
                if self.has("the_approver_answers_only_what_it_was_asked") && !s.approver_asked.contains(&decision) {
                    return true;
                }
                if held.answered.contains(&decision) && self.has("an_answer_is_journaled_once") {
                    return true;
                }
                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                match asked {
                    Asked::Role(who) => who == Who::Approver && self.has("the_approver_answers_no_ask_of_its_own"),
                    Asked::Ownership(_) => self.has("an_ask_about_the_owners_goes_only_to_an_owner"),
                    Asked::Widening(content) => content == held.content,
                }
            }
        }
    }

    /// Whether every landed entry a change names has been adopted by each node that can still decide.
    pub fn may_answer(&self, s: &State, position: u8) -> bool {
        let nodes = &s.nodes[..self.size.nodes as usize];
        !self.has("a_change_waits_for_every_node") || nodes.iter().all(|node| node.position > position || node.lease_lost)
    }

    pub fn decides(&self, node: &NodeView) -> bool {
        !node.lease_lost || !self.has("a_node_with_no_lease_decides_nothing")
    }
}

/// Every move anyone could try, as the steps and the properties both name them.
pub fn entries(size: &Size, s: &State) -> Vec<Entry> {
    let mut all = vec![];
    for by in EVERYONE {
        for to in PEOPLE {
            all.push(Entry::GiveOwner { by, to });
            all.push(Entry::TakeOwner { by, from: to });
            all.push(Entry::GiveRole { by, to });
            all.push(Entry::TakeRole { by, from: to });
        }
        all.push(Entry::GiveRole { by, to: Who::Guest });
        all.push(Entry::GiveLink { by });
        all.push(Entry::TakeLink { by });
        for content in 1..=size.contents {
            all.push(Entry::Deploy { by, content });
        }
        for decision in 0..s.log.len() as u8 + 1 {
            for shown in 0..=size.contents {
                all.push(Entry::Answer { by, decision, shown });
            }
        }
    }
    for who in PEOPLE {
        all.push(Entry::Erased(who));
        all.push(Entry::Ask(Asked::Role(who)));
        all.push(Entry::Ask(Asked::Ownership(who)));
    }
    all.push(Entry::Ask(Asked::Role(Who::Approver)));
    for content in 1..=size.contents {
        all.push(Entry::Ask(Asked::Widening(content)));
    }
    for decision in 0..s.log.len() as u8 + 1 {
        for shown in 0..=size.contents {
            all.push(Entry::ByApprover { decision, shown });
        }
    }
    all
}

impl Model for Grants {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            log: vec![],
            tail: None,
            nodes: [NodeView::default(); 2],
            answered: vec![],
            tails_lost: 0,
            leases_lost: 0,
            went_back: false,
            approver_asked_again: false,
            renewed_behind: false,
            approver_asked: vec![],
            approver_was_sent: vec![],
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        if s.tail.is_none() && s.log.len() < self.size.entries as usize {
            if self.size.plain_changes {
                for entry in [Entry::GiveRole { by: Who::FirstOwner, to: Who::Member }, Entry::TakeRole { by: Who::FirstOwner, from: Who::Member }] {
                    if !self.refuses(s, entry) {
                        steps.push(Step::Do(entry));
                    }
                }
            } else {
                for entry in entries(&self.size, s) {
                    if !self.refuses(s, entry) {
                        steps.push(Step::Do(entry));
                    }
                }
            }
        }
        if s.tail.is_some() {
            steps.push(Step::Land);
            if s.tails_lost < self.size.tails_lost {
                steps.push(Step::LoseTheTail);
            }
        }
        for (position, entry) in s.log.iter().enumerate() {
            if matches!(entry, Entry::Ask(_)) {
                steps.push(Step::AskApprover(position as u8));
            }
            if self.size.nodes > 0 && !s.answered.contains(&(position as u8)) {
                steps.push(Step::Answer(position as u8));
            }
        }
        for node in 0..self.size.nodes {
            steps.push(Step::Read(node));
            for read in 0..2 {
                if s.nodes[node as usize].reads[read as usize].is_some() {
                    steps.push(Step::Hear(node, read));
                }
            }
            if s.leases_lost < self.size.leases_lost && !s.nodes[node as usize].lease_lost {
                steps.push(Step::LoseLease(node));
            }
            if s.nodes[node as usize].lease_lost {
                steps.push(Step::Renew(node));
            }
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Do(entry) => next.tail = Some(entry),
            Step::Land => {
                next.log.push(s.tail?);
                next.tail = None;
            }
            Step::LoseTheTail => {
                next.tail = None;
                next.tails_lost += 1;
            }
            // One call of the approver's endpoint. Before its answer is journaled it can happen again after a crash.
            Step::AskApprover(decision) => {
                // A request about the owners goes only to an owner (S-POLICY-10), so the approver is never sent one (F3).
                let about_the_owners = matches!(s.log.get(decision as usize), Some(Entry::Ask(Asked::Ownership(_))));
                if about_the_owners && self.has("an_ask_about_the_owners_goes_only_to_an_owner") {
                    return None;
                }
                let answered = fold(&s.log).answered.contains(&decision);
                if let Some(Entry::Ask(asked)) = s.log.get(decision as usize).copied().or(s.tail) {
                    if !next.approver_was_sent.contains(&(decision, asked)) {
                        next.approver_was_sent.push((decision, asked));
                        next.approver_was_sent.sort();
                    }
                }
                if answered {
                    if self.has("an_answer_is_journaled_once") {
                        return None;
                    }
                    next.approver_asked_again = true;
                }
                if !next.approver_asked.contains(&decision) {
                    next.approver_asked.push(decision);
                    next.approver_asked.sort();
                } else if !answered {
                    return None;
                }
            }
            Step::Answer(position) => {
                if !self.may_answer(s, position) {
                    return None;
                }
                next.answered.push(position);
                next.answered.sort();
            }
            // An ordinary request of the control actor. Its reply leaves once what it read has landed, and shows what has.
            Step::Read(node) => {
                let i = s.nodes[node as usize].reads.iter().position(Option::is_none)?;
                let reads = if self.has("only_what_is_in_the_log_decides") { s.log.len() } else { Self::seen(s).len() } as u8;
                if s.nodes[node as usize].reads.contains(&Some(reads)) {
                    return None;
                }
                next.nodes[node as usize].reads[i] = Some(reads);
            }
            Step::Hear(node, read) => {
                let heard = s.nodes[node as usize].reads[read as usize]?;
                next.nodes[node as usize].reads[read as usize] = None;
                let view = &mut next.nodes[node as usize];
                if heard >= view.position || !self.has("a_node_keeps_the_newest_it_heard") {
                    next.went_back |= heard < view.position;
                    view.position = heard;
                }
            }
            Step::LoseLease(node) => {
                next.nodes[node as usize].lease_lost = true;
                next.nodes[node as usize].lapsed_at = s.log.len() as u8;
                next.leases_lost += 1;
            }
            Step::Renew(node) => {
                if s.nodes[node as usize].position as usize != s.log.len() && self.has("a_lease_comes_back_only_caught_up") {
                    return None;
                }
                let view = &s.nodes[node as usize];
                next.renewed_behind |= s.log.len() > view.lapsed_at as usize && (view.position as usize) < s.log.len();
                next.nodes[node as usize].lease_lost = false;
                next.nodes[node as usize].lapsed_at = 0;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Grants {
    fn title() -> &'static str {
        "grants-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), entries: 3, tails_lost: 0, leases_lost: 0, contents: 1, nodes: 0, plain_changes: false };
        let mut chosen = match size {
            "default" => base,
            "two-versions" => Size { contents: 2, ..base },
            "lost-tail" => Size { entries: 2, tails_lost: 1, nodes: 1, plain_changes: true, ..base },
            "adoption" => Size { entries: 2, nodes: 2, plain_changes: true, ..base },
            "lease" => Size { entries: 2, leases_lost: 1, nodes: 2, plain_changes: true, ..base },
            "long" => Size { entries: 4, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "ENTRIES" => chosen.entries = number,
                "TAILS_LOST" => chosen.tails_lost = number,
                "LEASES_LOST" => chosen.leases_lost = number,
                "CONTENTS" => chosen.contents = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one app, size {} (ENTRIES {}, TAILS_LOST {}, LEASES_LOST {}, CONTENTS {}, NODES {}, PLAIN_CHANGES {}){}",
            c.name,
            c.entries,
            c.tails_lost,
            c.leases_lost,
            c.contents,
            c.nodes,
            c.plain_changes,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
