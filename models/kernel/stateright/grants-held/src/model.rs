//! One app's control actor and two nodes. Each change of the app is one entry of the control log, which lands or is lost with
//! its holder. Who may make a change is the policy of the version served at that position, under the library's built-in
//! statements, which name no role an app declares; the kernel keeps only who a caller is and what no statement can permit
//! (S-POLICY-09, decision 191 (l) and (p)). A node decides under what it has adopted of that log. A change is answered once
//! every node has adopted it or lost its lease. Pending decisions wait in the same log, and a caller the policy permits or
//! the app's approver answers them.
//!
//! This was `../grants` with what the second plant round found it doesn't read (its findings G-1 to G-6). Since decision
//! 191 (l) it has no owners: what an owner could do is what a version's statements permit, and the last-owner rules went
//! with them. `../grants` stays as it was, as C-11's default keeps an existing model, until its own change.

use small::{Rule, Small};
use stateright::{Model, Property};
use std::collections::BTreeSet;

/// Who acts. A person, an agent acting for a person, an app's follow-on acting as who armed it, the app's approver, a guest who
/// has only a link, the app itself and the platform.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    /// The person who made the app, who brings its first bundle (S-POLICY-09, B1) and holds nothing else of the kernel's.
    Maker,
    SecondPerson,
    Member,
    AgentForMaker,
    TimerOfMaker,
    Approver,
    Guest,
    TheApp,
    Platform,
}

pub const PEOPLE: [Who; 3] = [Who::Maker, Who::SecondPerson, Who::Member];
pub const EVERYONE: [Who; 9] = [
    Who::Maker,
    Who::SecondPerson,
    Who::Member,
    Who::AgentForMaker,
    Who::TimerOfMaker,
    Who::Approver,
    Who::Guest,
    Who::TheApp,
    Who::Platform,
];

impl Who {
    pub fn is_a_person(self) -> bool {
        matches!(self, Self::Maker | Self::SecondPerson | Self::Member | Self::Guest)
    }

    /// Whose grants this caller holds at the door: a person their own, and the agent acting for the maker that person's
    /// (decision 134). A timer, the approver, the app and the platform hold no person's.
    pub fn holds_the_grants_of(self) -> Option<Who> {
        match self {
            Self::Maker | Self::SecondPerson | Self::Member | Self::Guest => Some(self),
            Self::AgentForMaker => Some(Self::Maker),
            Self::TimerOfMaker | Self::Approver | Self::TheApp | Self::Platform => None,
        }
    }

    /// The person behind this caller's move: a person, the agent acting for them, or a follow-on they armed (S-AUTH-07).
    pub fn person_behind(self) -> Option<Who> {
        match self {
            Self::TimerOfMaker => Some(Self::Maker),
            other => other.holds_the_grants_of(),
        }
    }
}

/// A role an app's bundle declares. The names are the app's: no kernel rule reads either (S-POLICY-09). `Owner` is the name
/// UniKon's apps use.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Owner,
    Editor,
}

pub const ROLES: [Role; 2] = [Role::Owner, Role::Editor];

/// A change of the app, as the library's change actions name it (S-POLICY-02).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Change {
    Deploy,
    Give(Role),
    Take(Role),
    Link,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asked {
    /// This person asks for this role.
    Role(Who, Role),
    /// A version with this content waits to go live, the member's proposal.
    Widening(u8),
}

impl Asked {
    /// Who asked: the person a role is for, and the member for a version.
    pub fn asker(self) -> Who {
        match self {
            Self::Role(who, _) => who,
            Self::Widening(_) => Who::Member,
        }
    }

    /// The change an approval of this ask makes.
    pub fn change(self) -> Change {
        match self {
            Self::Role(_, role) => Change::Give(role),
            Self::Widening(_) => Change::Deploy,
        }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entry {
    GiveRole { by: Who, to: Who, role: Role },
    TakeRole { by: Who, from: Who, role: Role },
    GiveLink { by: Who },
    TakeLink { by: Who },
    /// The tenant's log says this person is erased. Their rows stay, under a pseudonym no one acts as.
    Erased(Who),
    /// A version with this content goes live, as a deploy moves the pointer. Content 0 is no bundle at all.
    Deploy { by: Who, content: u8 },
    /// A caller's ask, whose id is its position.
    Ask(Asked),
    /// An answer of this decision by this caller. An approver's is `ByApprover`.
    Answer { by: Who, decision: u8, shown: u8 },
    /// The approver's answer, journaled under its version and input hash, committed by the kernel on its own.
    ByApprover { decision: u8, shown: u8 },
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct NodeView {
    /// How much of the control log this node has adopted.
    pub position: u8,
    pub lease_lost: bool,
    /// How much of the log each read of it, still on its way back, saw.
    pub reads: [Option<u8>; 2],
    /// Ghost: how long the log was when this node's lease ran out, while it is out.
    pub lapsed_at: u8,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// The entries that landed. An installed app starts with `INSTALL`'s two.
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

/// An app as UniKon installs it: its maker deploys the first bundle, and its control plane, as the platform, gives the maker
/// the role the bundle's policy calls owner, which that bundle's own statements permit it (the grant route the lead recommends
/// to Sesh; S-POLICY-09's built-ins don't give the platform grants).
pub const INSTALL: [Entry; 2] = install(1);

/// The install with this content as its first bundle: `second` starts at content 2, whose statements give the role owner
/// nothing, so a holder of a role an app happens to call owner is searched where it may do nothing.
pub const fn install(first: u8) -> [Entry; 2] {
    [Entry::Deploy { by: Who::Maker, content: first }, Entry::GiveRole { by: Who::Platform, to: Who::Maker, role: Role::Owner }]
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
    /// How many entries may land after the start.
    pub entries: u8,
    pub tails_lost: u8,
    pub leases_lost: u8,
    /// How many distinct contents a version can have.
    pub contents: u8,
    /// How many nodes follow the log. With none, this is all about the door.
    pub nodes: u8,
    /// Only the maker giving and taking the member's role, so the search is about what nodes do with it.
    pub plain_changes: bool,
    /// Whether the log starts with an install, or empty, with no bundle served.
    pub installed: bool,
    /// The content the install deploys first.
    pub first: u8,
}

#[derive(Clone, Debug)]
pub struct Grants {
    pub size: Size,
    pub without: Option<&'static str>,
}

/// What a log says at its end: who holds which role, who is erased, whether the link is live and what has gone live.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Authority {
    pub roles: BTreeSet<(Role, Who)>,
    pub erased: BTreeSet<Who>,
    pub link: bool,
    pub content: u8,
    pub answered: BTreeSet<u8>,
}

impl Authority {
    /// Whether this person holds this role and can act on it: a pseudonym no one acts as holds nothing (S-LOG-08).
    pub fn holds(&self, who: Who, role: Role) -> bool {
        self.roles.contains(&(role, who)) && !self.erased.contains(&who)
    }
}

/// The projection of the log's entries, up to a position (S-POLICY-04). Everything that decides reads this, and only this.
pub fn fold(log: &[Entry]) -> Authority {
    let mut held = Authority::default();
    for entry in log {
        apply(&mut held, log, *entry);
    }
    held
}

fn apply(held: &mut Authority, log: &[Entry], entry: Entry) {
    match entry {
        Entry::GiveRole { to, role, .. } => {
            held.roles.insert((role, to));
        }
        Entry::TakeRole { from, role, .. } => {
            held.roles.remove(&(role, from));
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
            match log.get(decision as usize) {
                Some(Entry::Ask(Asked::Role(who, role))) => {
                    held.roles.insert((*role, *who));
                }
                Some(Entry::Ask(Asked::Widening(content))) => held.content = *content,
                _ => {}
            }
        }
    }
}

// What each version's bundle says, one statement to an arm, to be read against SPEC. Content 0 is no bundle, so no statement.
// Content 1 is as UniKon's ports say it: the role owner may make every change (`HasRole("owner")`), and the platform, as
// UniKon's control plane calls, may give and take roles, which is how the maker comes to hold owner at the install. Content 2
// says much: the role editor may make every change, anyone may deploy, anyone may answer an approval it may make, and the
// platform may give and take roles; the role owner may do nothing, and no one may take the editor role.

pub fn a_role_may(content: u8, role: Role, _change: Change) -> bool {
    matches!((content, role), (1, Role::Owner) | (2, Role::Editor))
}

pub fn anyone_may(content: u8, change: Change) -> bool {
    content == 2 && change == Change::Deploy
}

/// Who may answer an approval is the policy's (S-POLICY-05, decision 191 (q)); the built-ins let a person answer.
pub fn anyone_may_answer(content: u8) -> bool {
    content == 2
}

pub fn the_platform_may(content: u8, change: Change) -> bool {
    matches!(content, 1 | 2) && matches!(change, Change::Give(_) | Change::Take(_))
}

pub fn forbids(content: u8, _who: Who, change: Change) -> bool {
    content == 2 && change == Change::Take(Role::Editor)
}

/// The library's built-in statements, under every app's own (S-POLICY-09). They name no role an app declares (decision 191
/// (p), A2), and permit the platform to delete an app, hold it, read its status and write its vault keys, none of which is a
/// change here. So here they permit nothing; giving and taking a role is the app's own statements' to permit.
pub fn built_in_may(_who: Who, _change: Change) -> bool {
    false
}

/// Whether the version served where `held` stands permits this caller this change: an app's forbid first, then the
/// built-in statements, then the app's own. The door and the properties share it, as they share `fold`.
pub fn permitted(held: &Authority, who: Who, change: Change, forbids_count: bool) -> bool {
    if forbids_count && forbids(held.content, who, change) {
        return false;
    }
    let person = who.holds_the_grants_of();
    built_in_may(who, change)
        || (who == Who::Platform && the_platform_may(held.content, change))
        || anyone_may(held.content, change)
        || ROLES.iter().any(|role| person.is_some_and(|p| held.holds(p, *role)) && a_role_may(held.content, *role, change))
}

/// Whether a holder of this role may, by a statement naming the role, change what the approver may do: here, deploy, which
/// moves the standing policy with the version (S-POLICY-10).
pub fn reaches_the_approver(held: &Authority, role: Role) -> bool {
    a_role_may(held.content, role, Change::Deploy)
}

/// Whether a version with this content changes what reaches the approver: which roles may deploy, or whether anyone may.
pub fn changes_what_reaches_the_approver(from: u8, to: u8) -> bool {
    ROLES.iter().any(|r| a_role_may(from, *r, Change::Deploy) != a_role_may(to, *r, Change::Deploy))
        || anyone_may(from, Change::Deploy) != anyone_may(to, Change::Deploy)
}

/// Who a statement of the sheet names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Names {
    Holder(Role),
    Anyone,
    ThePlatform,
}

/// The same statements as `permitted` reads, written as the sheet lists them: (version, permit or not, who, which changes).
/// Version 0 would stand for every version, as a built-in statement does; none here names a change this model has.
/// `props::from_the_sheet` reads these, apart from the door.
pub const SHEET: &[(u8, bool, Names, &[Change])] = &[
    (1, true, Names::ThePlatform, &[Change::Give(Role::Owner), Change::Give(Role::Editor), Change::Take(Role::Owner), Change::Take(Role::Editor)]),
    (1, true, Names::Holder(Role::Owner), &[Change::Deploy, Change::Give(Role::Owner), Change::Give(Role::Editor), Change::Take(Role::Owner), Change::Take(Role::Editor), Change::Link]),
    (2, true, Names::Holder(Role::Editor), &[Change::Deploy, Change::Give(Role::Owner), Change::Give(Role::Editor), Change::Take(Role::Owner), Change::Take(Role::Editor), Change::Link]),
    (2, true, Names::Anyone, &[Change::Deploy]),
    (2, true, Names::ThePlatform, &[Change::Give(Role::Owner), Change::Give(Role::Editor), Change::Take(Role::Owner), Change::Take(Role::Editor)]),
    (2, false, Names::Anyone, &[Change::Take(Role::Editor)]),
];

pub const CHANGES: [Change; 6] =
    [Change::Deploy, Change::Give(Role::Owner), Change::Give(Role::Editor), Change::Take(Role::Owner), Change::Take(Role::Editor), Change::Link];

pub const RULES: &[Rule] = &[
    Rule {
        name: "the_door_asks_the_served_policy",
        entry: "S-POLICY-09, S-POLICY-03",
        says: "a change goes ahead only if the version served at its position, under the built-ins, permits it its caller",
        breaks: &["each_change_was_permitted_by_the_policy_it_was_decided_under"],
        size: "default",
    },
    Rule {
        name: "no_kernel_rule_keys_on_a_role_called_owner",
        entry: "S-POLICY-09",
        says: "a role an app happens to call owner gives only what the version's statements give it",
        breaks: &["each_change_was_permitted_by_the_policy_it_was_decided_under"],
        size: "two-versions",
    },
    Rule {
        name: "a_forbid_overrides_a_permit",
        entry: "S-POLICY-02",
        says: "a forbid among a version's statements overrides every permit, a built-in statement's included",
        breaks: &["each_change_was_permitted_by_the_policy_it_was_decided_under"],
        size: "two-versions",
    },
    Rule {
        name: "only_a_person_or_their_agent_deploys",
        entry: "S-EVOLVE-01, S-POLICY-09",
        says: "only a person, or an agent acting for one, deploys, whatever a statement says",
        breaks: &["only_a_person_or_their_agent_deployed"],
        size: "two-versions",
    },
    Rule {
        name: "the_maker_brings_the_first_bundle",
        entry: "S-POLICY-09, S-EVOLVE-01",
        says: "while no bundle is served, only its maker, or an agent for them, deploys one",
        breaks: &["the_first_bundle_was_its_makers"],
        size: "install",
    },
    Rule {
        name: "a_grant_names_a_declared_role",
        entry: "S-POLICY-03, S-POLICY-11",
        says: "no role and no link is given while no bundle declares one",
        breaks: &["no_grant_came_before_a_bundle_declared_it"],
        size: "install",
    },
    Rule {
        name: "no_one_answers_their_own_ask",
        entry: "S-POLICY-05",
        says: "no approval answers its own caller's ask, or an ask by the person an agent or follow-on acts for",
        breaks: &["no_one_answered_their_own_ask"],
        size: "default",
    },
    Rule {
        name: "an_erased_person_makes_no_move",
        entry: "S-LOG-08, S-AUTH-01",
        says: "an erased person, an agent acting for them or a follow-on they armed makes no move, whatever a statement says",
        breaks: &["no_erased_person_moved"],
        size: "two-versions",
    },
    Rule {
        name: "the_approver_answers_only_through_its_call",
        entry: "S-POLICY-10",
        says: "the approver's principal answers nothing as a caller: its answers are the ones its call journals",
        breaks: &["the_approver_answered_only_through_its_call"],
        size: "two-versions",
    },
    Rule {
        name: "a_link_never_counts_toward_an_approval",
        entry: "S-POLICY-05, S-POLICY-11",
        says: "a person who holds only a link answers nothing",
        breaks: &["no_link_answered"],
        size: "two-versions",
    },
    Rule {
        name: "an_approval_is_bound_to_its_content",
        entry: "S-POLICY-05",
        says: "an approval commits only if what it was shown is still what would take effect",
        breaks: &["each_approval_took_effect_on_what_it_was_shown"],
        size: "two-versions",
    },
    Rule {
        name: "a_callers_approval_is_one_the_policy_permits",
        entry: "S-POLICY-05",
        says: "a caller answers an ask only if the policy permits it the change the answer makes",
        breaks: &["each_callers_approval_was_one_the_policy_permits"],
        size: "default",
    },
    Rule {
        name: "nothing_the_approver_answers_reaches_it",
        entry: "S-POLICY-10",
        says: "no answer of the approver's gives a role, or serves a version, that changes what the approver may do",
        breaks: &["no_approver_answer_reached_the_approver"],
        size: "default",
    },
    Rule {
        name: "the_approver_answers_no_ask_of_its_own",
        entry: "S-POLICY-05",
        says: "the approver's answer to a request its own principal made is no approval",
        breaks: &["the_approver_answered_no_ask_of_its_own"],
        size: "default",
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

    /// Whether the door lets this caller make this change of an app that serves a bundle: what the policy permits, or,
    /// with a rule taken out, what that rule kept out.
    fn allows(&self, held: &Authority, by: Who, change: Change) -> bool {
        let by_policy = permitted(held, by, change, self.has("a_forbid_overrides_a_permit"));
        let by_the_name_owner = !self.has("no_kernel_rule_keys_on_a_role_called_owner")
            && by.holds_the_grants_of().is_some_and(|person| held.holds(person, Role::Owner));
        !self.has("the_door_asks_the_served_policy") || by_policy || by_the_name_owner
    }

    /// May this move be made now? `true` if it is refused. This is the door under test.
    pub fn refuses(&self, s: &State, entry: Entry) -> bool {
        let seen = Self::seen(s);
        let held = fold(&seen);
        // A pseudonym no one acts as (S-LOG-08): an erased person moves no more, by themselves or through another.
        if self.has("an_erased_person_makes_no_move") && mover(entry).and_then(Who::person_behind).is_some_and(|p| held.erased.contains(&p)) {
            return true;
        }
        let no_bundle = held.content == 0;
        let undeclared = no_bundle && self.has("a_grant_names_a_declared_role");
        match entry {
            Entry::GiveRole { by, to, role } => {
                !to.is_a_person()
                    || to == Who::Guest
                    || held.roles.contains(&(role, to))
                    || undeclared
                    || !self.allows(&held, by, Change::Give(role))
            }
            Entry::TakeRole { by, from, role } => !held.roles.contains(&(role, from)) || !self.allows(&held, by, Change::Take(role)),
            Entry::GiveLink { by } => held.link || undeclared || !self.allows(&held, by, Change::Link),
            Entry::TakeLink { by } => !held.link || !self.allows(&held, by, Change::Link),
            Entry::Erased(who) => !who.is_a_person() || who == Who::Guest || held.erased.contains(&who),
            Entry::Deploy { by, content } => {
                if content == held.content {
                    return true;
                }
                if self.has("only_a_person_or_their_agent_deploys") && !(by.is_a_person() || by == Who::AgentForMaker) {
                    return true;
                }
                if no_bundle {
                    return self.has("the_maker_brings_the_first_bundle") && by.holds_the_grants_of() != Some(Who::Maker);
                }
                !self.allows(&held, by, Change::Deploy)
            }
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
                if no_bundle && self.first_bundle_or_undeclared(asked) {
                    return true;
                }
                if matches!(asked, Asked::Widening(content) if content == shown) {
                    return true;
                }
                // An answer that serves a version is a deploy, which only a person or an agent for one makes (S-EVOLVE-01).
                if matches!(asked, Asked::Widening(_))
                    && self.has("only_a_person_or_their_agent_deploys")
                    && !(by.is_a_person() || by == Who::AgentForMaker)
                {
                    return true;
                }
                // What the kernel keeps of who approves, whatever a statement says (S-POLICY-05, decision 191 (q)).
                let kind_refused = match by {
                    Who::Guest => self.has("a_link_never_counts_toward_an_approval"),
                    Who::Approver => self.has("the_approver_answers_only_through_its_call"),
                    _ => false,
                };
                let own_ask = self.has("no_one_answers_their_own_ask") && by.person_behind() == Some(asked.asker());
                if kind_refused || own_ask {
                    return true;
                }
                // Who approves is the policy's: the built-ins let a person answer by a move of their own, and an app's
                // statements may let others. The answer must be one the policy lets its caller make.
                let may_answer = by.is_a_person() || anyone_may_answer(held.content);
                let stands_for = if by == Who::TimerOfMaker { Who::Maker } else { by };
                let may_make = permitted(&held, stands_for, asked.change(), true);
                self.has("a_callers_approval_is_one_the_policy_permits") && !(may_answer && may_make)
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
                if no_bundle && self.first_bundle_or_undeclared(asked) {
                    return true;
                }
                match asked {
                    Asked::Role(who, role) => {
                        (who == Who::Approver && self.has("the_approver_answers_no_ask_of_its_own"))
                            || (self.has("nothing_the_approver_answers_reaches_it") && reaches_the_approver(&held, role))
                    }
                    Asked::Widening(content) => {
                        content == held.content
                            || (self.has("nothing_the_approver_answers_reaches_it")
                                && changes_what_reaches_the_approver(held.content, content))
                    }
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

    /// With no bundle served, an approval of a version would deploy the first bundle, which is the maker's, and an approval of
    /// a role would give a role no bundle declares.
    fn first_bundle_or_undeclared(&self, asked: Asked) -> bool {
        match asked {
            Asked::Widening(_) => self.has("the_maker_brings_the_first_bundle"),
            Asked::Role(..) => self.has("a_grant_names_a_declared_role"),
        }
    }

    /// How long the log starts.
    pub fn start(&self) -> u8 {
        if self.size.installed { INSTALL.len() as u8 } else { 0 }
    }

    /// The entries the log starts with.
    pub fn install(&self) -> Vec<Entry> {
        if self.size.installed { install(self.size.first).to_vec() } else { vec![] }
    }
}

/// Who makes this entry, if a caller does: the asker of a role, the giver, the deployer, the answerer.
pub fn mover(entry: Entry) -> Option<Who> {
    match entry {
        Entry::GiveRole { by, .. }
        | Entry::TakeRole { by, .. }
        | Entry::GiveLink { by }
        | Entry::TakeLink { by }
        | Entry::Deploy { by, .. }
        | Entry::Answer { by, .. } => Some(by),
        Entry::Ask(Asked::Role(who, _)) => Some(who),
        Entry::Ask(Asked::Widening(_)) => Some(Who::Member),
        Entry::Erased(_) | Entry::ByApprover { .. } => None,
    }
}

/// Every move anyone could try, as the steps and the properties both name them.
pub fn entries(size: &Size, s: &State) -> Vec<Entry> {
    let mut all = vec![];
    for by in EVERYONE {
        for role in ROLES {
            for to in PEOPLE {
                all.push(Entry::GiveRole { by, to, role });
                all.push(Entry::TakeRole { by, from: to, role });
            }
            all.push(Entry::GiveRole { by, to: Who::Guest, role });
        }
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
        for role in ROLES {
            all.push(Entry::Ask(Asked::Role(who, role)));
        }
    }
    all.push(Entry::Ask(Asked::Role(Who::Approver, Role::Editor)));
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
        let log: Vec<Entry> = self.install();
        let start = log.len() as u8;
        let node = NodeView { position: start, ..NodeView::default() };
        vec![State {
            log,
            tail: None,
            nodes: [node; 2],
            answered: (0..start).collect(),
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
        if s.tail.is_none() && s.log.len() < (self.start() + self.size.entries) as usize {
            if self.size.plain_changes {
                let plain = [
                    Entry::GiveRole { by: Who::Maker, to: Who::Member, role: Role::Editor },
                    Entry::TakeRole { by: Who::Maker, from: Who::Member, role: Role::Editor },
                ];
                for entry in plain {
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
                let answered = fold(&s.log).answered.contains(&decision);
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
                if let Some(Entry::Ask(asked)) = s.log.get(decision as usize).copied().or(s.tail) {
                    if !next.approver_was_sent.contains(&(decision, asked)) {
                        next.approver_was_sent.push((decision, asked));
                        next.approver_was_sent.sort();
                    }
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
        let base = Size {
            name: size.into(),
            entries: 3,
            tails_lost: 0,
            leases_lost: 0,
            contents: 1,
            nodes: 0,
            plain_changes: false,
            installed: true,
            first: 1,
        };
        let mut chosen = match size {
            "default" => base,
            "two-versions" => Size { contents: 2, ..base },
            "install" => Size { contents: 2, installed: false, ..base },
            "second" => Size { contents: 2, first: 2, ..base },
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
            "one app, size {} (ENTRIES {}, TAILS_LOST {}, LEASES_LOST {}, CONTENTS {}, NODES {}, PLAIN_CHANGES {}, INSTALLED {}, FIRST {}){}",
            c.name,
            c.entries,
            c.tails_lost,
            c.leases_lost,
            c.contents,
            c.nodes,
            c.plain_changes,
            c.installed,
            c.first,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
