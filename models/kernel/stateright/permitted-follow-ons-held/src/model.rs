//! A family of small bundles of one shape: an action armed by whoever the policy lets, whose timer later runs a follow-on that needs some role,
//! with a declared path if refused, or none. `admits` is the obligation under test. The search takes each bundle it admits and runs it, with grants
//! changing, and the properties look for a record stuck: unable to move again although its state has an outgoing action. This is L2-045's shape.
//! S-AUTH-06 is admission's proof of each bundle proposed, which no check covers yet, so this holds what that proof must say, not that it says it.
//!
//! Beside `permitted-follow-ons`, as C-11's default puts anything new, with what the second plant round found it doesn't read
//! (P-1 to P-4): the authorizer at fire is read through what the fire met, a record stuck is read by its shape and not by a label, an
//! owner's grant can be taken back as a member's can, and a grant taken back can be given back.

use small::{Rule, Small};
use stateright::{Model, Property};

/// Who holds what. The follow-on acts as who armed it, with what they hold when it fires.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    Owner,
    Member,
}

/// Who a statement lets through.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Allows {
    Owners,
    Members,
    Both,
}

impl Allows {
    pub fn lets(self, who: Who) -> bool {
        matches!((self, who), (Self::Both, _) | (Self::Owners, Who::Owner) | (Self::Members, Who::Member))
    }
}

/// One bundle of the family.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bundle {
    pub arm: Allows,
    pub pass: Allows,
    /// A refusal at fire time takes this path, journaled, rather than leaving the record where it was.
    pub refused_path: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Status {
    Idle,
    /// The timer waits, armed by this caller.
    Armed(Who),
    Passed,
    /// The declared path took it here, with its refusal journaled.
    RefusedPath,
    /// Refused, with no path: the state has an outgoing action, and nothing can take it.
    Stuck,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub bundle: Bundle,
    pub status: Status,
    /// What the member holds: a person can lose a grant before a fire.
    pub member_holds_its_role: bool,
    /// What the owner holds: another owner can remove them before a fire (S-POLICY-09), so an owner's grant goes too.
    pub owner_holds_its_role: bool,
    pub revocations: u8,
    /// Ghost: a follow-on committed without the authorizer's yes.
    pub through_with_no_permit: bool,
    /// Ghost: a fire passed although what it met, the follow-on's statement and what its armer held at that moment, didn't let
    /// it. Set from the grants the fire meets, read apart from the authorizer.
    pub passed_without_the_role: bool,
    /// Ghost: the armer's grant was taken back and given back while its timer waited.
    pub given_back: bool,
    pub refusal_journaled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Arm(Who),
    Fire,
    Revoke,
    /// Another holder of the role takes this one's, as a version's statements may let a holder do (S-POLICY-09).
    RevokeOwner,
    /// A grant taken back is given again.
    GiveBack(Who),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    /// How many grant changes there may be: a member's or an owner's grant taken back, or one given back.
    pub revocations: u8,
}

#[derive(Clone, Debug)]
pub struct PermittedFollowOns {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "the_obligation_covers_every_armer",
        entry: "S-AUTH-06",
        says: "a bundle is admitted only if the follow-on is permitted for each identity that can arm it, so L2-045's is refused",
        breaks: &["what_is_admitted_runs_its_follow_on_for_each_armer"],
        size: "default",
    },
    Rule {
        name: "undecided_is_refused",
        entry: "S-AUTH-06",
        says: "a bundle whose follow-on can be refused at fire time has a declared path, or isn't admitted",
        breaks: &["a_refused_follow_on_leaves_no_record_stuck"],
        size: "revocation",
    },
    Rule {
        name: "a_timer_fire_requires_authorization",
        entry: "S-AUTH-06, S-AUTH-04",
        says: "at fire time the follow-on still passes the one authorizer, whatever admission proved",
        breaks: &["no_follow_on_goes_through_with_no_permit"],
        size: "revocation",
    },
    Rule {
        name: "a_refusal_at_fire_is_journaled",
        entry: "S-AUTH-06, S-WORK-09",
        says: "a follow-on refused at fire time takes its declared path with its refusal journaled",
        breaks: &["a_refused_path_is_journaled"],
        size: "revocation",
    },
    Rule {
        name: "a_fire_reads_what_an_owner_holds_now",
        entry: "S-AUTH-06, S-AUTH-04",
        says: "at fire time the authorizer reads the grants the armer holds then, an owner's as a member's",
        breaks: &["a_follow_on_passes_only_with_the_role_it_needs_at_fire"],
        size: "revocation",
    },
];

impl PermittedFollowOns {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// The obligation: what admission says of a bundle. It asks of every identity the policy lets arm it, and of the owner alone without the
    /// rule, which is how a member-armed owner-only Pass got through.
    pub fn admits(&self, bundle: &Bundle) -> bool {
        let armers: &[Who] = if self.has("the_obligation_covers_every_armer") {
            match bundle.arm {
                Allows::Owners => &[Who::Owner],
                Allows::Members => &[Who::Member],
                Allows::Both => &[Who::Owner, Who::Member],
            }
        } else {
            &[Who::Owner]
        };
        let permitted = armers.iter().all(|armer| bundle.pass.lets(*armer));
        // A role can go by the time it fires, so a path that holds that is part of the obligation.
        let safe_when_refused = bundle.refused_path || !self.has("undecided_is_refused");
        permitted && safe_when_refused
    }

    pub fn policy_permits(&self, s: &State, who: Who) -> bool {
        let as_the_owner_holds = who != Who::Owner || s.owner_holds_its_role || !self.has("a_fire_reads_what_an_owner_holds_now");
        s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role) && as_the_owner_holds
    }

    /// Ghost, not the authorizer: whether what a fire meets lets it pass, the follow-on's statement and what this armer holds now.
    pub fn met_at_fire(s: &State, who: Who) -> bool {
        Self::holds(s, who) && s.bundle.pass.lets(who)
    }

    /// What this caller holds now. The authorizer doesn't read this: it is the ghost's and the steps'.
    pub fn holds(s: &State, who: Who) -> bool {
        match who {
            Who::Owner => s.owner_holds_its_role,
            Who::Member => s.member_holds_its_role,
        }
    }
}

impl Model for PermittedFollowOns {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let mut starts = vec![];
        for arm in [Allows::Owners, Allows::Members, Allows::Both] {
            for pass in [Allows::Owners, Allows::Members, Allows::Both] {
                for refused_path in [false, true] {
                    let bundle = Bundle { arm, pass, refused_path };
                    if self.admits(&bundle) {
                        starts.push(State {
                            bundle,
                            status: Status::Idle,
                            member_holds_its_role: true,
                            owner_holds_its_role: true,
                            revocations: 0,
                            through_with_no_permit: false,
                            passed_without_the_role: false,
                            given_back: false,
                            refusal_journaled: false,
                        });
                    }
                }
            }
        }
        starts
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        steps.extend([
            Step::Arm(Who::Owner),
            Step::Arm(Who::Member),
            Step::Fire,
            Step::Revoke,
            Step::RevokeOwner,
            Step::GiveBack(Who::Owner),
            Step::GiveBack(Who::Member),
        ]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Arm(who) => {
                if s.status != Status::Idle || !s.bundle.arm.lets(who) {
                    return None;
                }
                next.status = Status::Armed(who);
            }
            Step::Fire => {
                let Status::Armed(who) = s.status else { return None };
                if self.policy_permits(s, who) {
                    next.status = Status::Passed;
                    next.passed_without_the_role |= !Self::met_at_fire(s, who);
                } else if !self.has("a_timer_fire_requires_authorization") {
                    next.status = Status::Passed;
                    next.through_with_no_permit = true;
                } else if s.bundle.refused_path {
                    next.status = Status::RefusedPath;
                    next.refusal_journaled = self.has("a_refusal_at_fire_is_journaled");
                } else {
                    next.status = Status::Stuck;
                }
            }
            Step::Revoke => {
                if !s.member_holds_its_role || s.revocations >= self.size.revocations {
                    return None;
                }
                next.member_holds_its_role = false;
                next.revocations += 1;
            }
            Step::RevokeOwner => {
                if !s.owner_holds_its_role || s.revocations >= self.size.revocations {
                    return None;
                }
                next.owner_holds_its_role = false;
                next.revocations += 1;
            }
            Step::GiveBack(who) => {
                if Self::holds(s, who) || s.revocations >= self.size.revocations {
                    return None;
                }
                match who {
                    Who::Owner => next.owner_holds_its_role = true,
                    Who::Member => next.member_holds_its_role = true,
                }
                next.given_back |= s.status == Status::Armed(who);
                next.revocations += 1;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for PermittedFollowOns {
    fn title() -> &'static str {
        "permitted-follow-ons-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let mut chosen = match size {
            "default" => Size { name: size.into(), revocations: 0 },
            "revocation" => Size { name: size.into(), revocations: 1 },
            "comes-back" => Size { name: size.into(), revocations: 3 },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "REVOCATIONS" => chosen.revocations = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        format!(
            "every bundle of one shape that admission admits, size {} (REVOCATIONS {}){}",
            self.size.name,
            self.size.revocations,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
