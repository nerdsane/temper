//! One record's actor, its log, and the authorizer a request goes through. `authorizer` here is the order under test. `props.rs` holds
//! its own reading of what the policy says and what the record is, and reads nothing of that order.
//!
//! A move commits in one step, so nothing here is about two writes. The race is between a task's first ask and its commit
//! (S-COMMIT-04), with the grant and the record moving between them.
//!
//! policy-first-held: ../policy-first with what the second plant round (../plant-round-2, its PF-1) found it doesn't read. Its
//! steps are ../policy-first's; `props.rs` adds properties on the log itself, read by replaying it, so a commit whose step no longer
//! applied at the position it filled fails whatever `authorizer` would answer now.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Caller {
    /// Holds the group's grant, while `member_holds`.
    Member,
    /// A person a statement may name by the record's owner field. Holds no grant.
    Owner,
    /// A person who holds nothing and is named by nothing.
    Stranger,
    /// An app or an anonymous caller: no person behind it, which a statement must not read as a value.
    NoPerson,
}

pub const CALLERS: [Caller; 4] = [Caller::Member, Caller::Owner, Caller::Stranger, Caller::NoPerson];

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Act {
    /// A first move: only on an absent record, making it with the owner its input names.
    Open,
    Close,
    Reopen,
    /// No such action in the bundle.
    Undeclared,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Input {
    Plain,
    /// Past the action's closed schema.
    Bad,
    /// So deep the policy's budget runs out on it.
    Deep,
    ForMember,
    ForOwner,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Status {
    Open,
    Closed,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Record {
    pub status: Status,
    pub owner: Caller,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Request {
    pub caller: Caller,
    pub act: Act,
    pub input: Input,
    pub key: Option<u8>,
    /// The record's last position, as a pinned write names it.
    pub if_match: Option<u8>,
}

/// What a caller hears. A position in it says how far the log has come.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Answer {
    NoKey,
    Undeclared,
    BadInput,
    PolicyRefused { at: Option<u8> },
    EngineError,
    NotFound { at: u8 },
    Exists { at: u8 },
    Guard { at: u8, status: Status },
    KeyConflict { at: u8 },
    IfMatch { at: u8 },
    Committed { position: u8 },
    FirstReceipt { position: u8, body: bool },
}

impl Answer {
    pub fn says_of_the_log(self) -> bool {
        !matches!(
            self,
            Self::NoKey | Self::Undeclared | Self::BadInput | Self::EngineError | Self::PolicyRefused { at: None }
        )
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ReadAnswer {
    Refused { at: Option<u8> },
    Absent { at: u8 },
    Found { at: u8 },
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Row {
    pub key: u8,
    pub caller: Caller,
    pub act: Act,
    pub input: Input,
    /// Ghost: what the policy said of it at the position it fills, by `props.rs`'s reading.
    pub permitted_then: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub record: Option<Record>,
    pub log: Vec<Row>,
    pub member_holds: bool,
    pub grant_changes: u8,
    /// A task's first ask has gone through for each of these, and it has not committed yet.
    pub asked: Vec<Request>,
    pub pending: Vec<(Caller, Act)>,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub max_log: u8,
    pub max_grant_changes: u8,
    pub max_asked: u8,
}

#[derive(Clone, Debug)]
pub struct PolicyFirst {
    pub size: Size,
    pub without: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Try(Request),
    Ask(Request),
    CommitAsked(u8),
    DropAsked(u8),
    ChangeGrant,
    AskDecision(Caller, Act),
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "policy_decides_before_the_step",
        entry: "S-POLICY-06, decision 99",
        says: "a caller the policy refuses hears that before anything reads the record",
        breaks: &["a_refused_caller_hears_only_the_refusal"],
        size: "default",
    },
    Rule {
        name: "a_conflict_goes_only_to_who_may_move",
        entry: "S-POLICY-06, S-COMMIT-03",
        says: "a key another caller used is a conflict only for a caller the policy lets make this move",
        breaks: &["a_used_key_tells_a_stranger_nothing"],
        size: "default",
    },
    Rule {
        name: "a_repeat_comes_before_the_policy",
        entry: "S-COMMIT-03",
        says: "a repeat by its own caller gets its first receipt, grant or no grant",
        breaks: &["a_repeat_gets_its_first_receipt"],
        size: "default",
    },
    Rule {
        name: "a_repeat_comes_before_if_match",
        entry: "S-COMMIT-03, S-READ-03",
        says: "a pinned write whose first attempt moved its record on is answered, not refused",
        breaks: &["a_repeat_gets_its_first_receipt"],
        size: "default",
    },
    Rule {
        name: "a_refusal_names_no_position",
        entry: "S-POLICY-06, decision 99",
        says: "a refused answer does not say how far the log has come",
        breaks: &["a_refused_caller_hears_the_same_on_every_record"],
        size: "default",
    },
    Rule {
        name: "a_statement_of_nothing_holds_nothing",
        entry: "S-AUTH-05, decision 99",
        says: "a statement that reads a field of a record that is not there does not hold, whoever asks",
        breaks: &["a_refused_caller_hears_only_the_refusal"],
        size: "default",
    },
    Rule {
        name: "a_first_move_is_asked_of_what_it_would_make",
        entry: "S-POLICY-06, S-AUTH-05",
        says: "a first move's statement reads what it would make, never what is there",
        breaks: &["who_may_move_hears_why"],
        size: "default",
    },
    Rule {
        name: "a_permit_is_decided_again_at_its_commit",
        entry: "S-COMMIT-04",
        says: "a task's first ask decides nothing at the position its commit fills",
        breaks: &["each_commit_had_a_permit_at_its_position"],
        size: "default",
    },
    Rule {
        name: "a_refusal_writes_nothing",
        entry: "section 0, S-COMMIT-02",
        says: "a refused request appends nothing of its own",
        breaks: &["the_record_is_what_its_log_says"],
        size: "default",
    },
    Rule {
        name: "a_receipt_shows_what_may_be_read_now",
        entry: "S-COMMIT-03",
        says: "a first receipt holds a body only for a caller who may read the record now",
        breaks: &["a_receipt_shows_only_what_may_be_read_now"],
        size: "default",
    },
    Rule {
        name: "one_decision_waits_per_caller",
        entry: "S-POLICY-06",
        says: "a caller's ask finds what waits, so at most one waits per caller, action and record",
        breaks: &["at_most_one_decision_waits"],
        size: "default",
    },
    Rule {
        name: "an_engine_error_never_permits",
        entry: "S-AUTH-11",
        says: "a statement whose evaluation ran out ends the move, even where a permit matched",
        breaks: &["an_engine_error_is_never_a_permit"],
        size: "default",
    },
    Rule {
        name: "a_read_is_refused_the_same_on_nothing",
        entry: "S-POLICY-06, decision 99",
        says: "a read the policy refuses hears the one refusal, whether or not the record is there",
        breaks: &["a_refused_read_tells_nothing"],
        size: "default",
    },
];

impl PolicyFirst {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// The policy as the authorizer asks it.
    fn policy_permits(&self, s: &State, r: &Request) -> Result<bool, ()> {
        if r.input == Input::Deep && self.has("an_engine_error_never_permits") {
            return Err(());
        }
        let member = r.caller == Caller::Member && s.member_holds;
        let owner_field = |record: &Option<Record>| match record {
            Some(record) => record.owner == r.caller,
            // A blank record's owner reads as no person, which is what a caller with no person behind it is.
            None => !self.has("a_statement_of_nothing_holds_nothing") && r.caller == Caller::NoPerson,
        };
        Ok(match r.act {
            Act::Open => {
                if !self.has("a_first_move_is_asked_of_what_it_would_make") {
                    if let Some(stored) = s.record {
                        return Ok(member || stored.owner == r.caller);
                    }
                }
                member || (r.caller == Caller::Owner && r.input == Input::ForOwner)
            }
            Act::Close => member || owner_field(&s.record),
            Act::Reopen => member,
            Act::Undeclared => false,
        })
    }

    /// The order under test.
    pub fn authorizer(&self, s: &State, r: &Request) -> Answer {
        let at = s.log.len() as u8;
        let Some(key) = r.key else { return Answer::NoKey };
        let used = s.log.iter().position(|row| row.key == key);
        let same = |row: &Row| row.caller == r.caller && row.act == r.act && row.input == r.input;
        let repeat = used.filter(|i| same(&s.log[*i]));
        if !self.has("a_repeat_comes_before_if_match") {
            if let Some(pinned) = r.if_match {
                if moved_past(at, pinned) {
                    return Answer::IfMatch { at };
                }
            }
        }
        let receipt = |i: usize| Answer::FirstReceipt {
            position: i as u8,
            body: !self.has("a_receipt_shows_what_may_be_read_now") || self.authorized_reads(s, r.caller),
        };
        if self.has("a_repeat_comes_before_the_policy") {
            if let Some(i) = repeat {
                return receipt(i);
            }
        }
        if !self.has("a_conflict_goes_only_to_who_may_move") && used.is_some() && repeat.is_none() {
            return Answer::KeyConflict { at };
        }
        let refused = Answer::PolicyRefused { at: if self.has("a_refusal_names_no_position") { None } else { Some(at) } };
        if r.act == Act::Undeclared {
            return Answer::Undeclared;
        }
        let good_input = match r.act {
            Act::Open => matches!(r.input, Input::ForMember | Input::ForOwner | Input::Deep),
            Act::Close | Act::Reopen | Act::Undeclared => matches!(r.input, Input::Plain | Input::Deep),
        };
        if !good_input {
            return Answer::BadInput;
        }
        let first = self.has("policy_decides_before_the_step");
        if first {
            match self.policy_permits(s, r) {
                Err(()) => return Answer::EngineError,
                Ok(false) => return refused,
                Ok(true) => {}
            }
        }
        if let Some(i) = repeat {
            return receipt(i);
        }
        if used.is_some() {
            return Answer::KeyConflict { at };
        }
        if let Some(pinned) = r.if_match {
            if moved_past(at, pinned) {
                return Answer::IfMatch { at };
            }
        }
        let stepped = match (r.act, s.record) {
            (Act::Open, Some(_)) => Answer::Exists { at },
            (Act::Open, None) => Answer::Committed { position: at },
            (_, None) => Answer::NotFound { at },
            (Act::Close, Some(Record { status: Status::Closed, .. })) => Answer::Guard { at, status: Status::Closed },
            (Act::Reopen, Some(Record { status: Status::Open, .. })) => Answer::Guard { at, status: Status::Open },
            _ => Answer::Committed { position: at },
        };
        if !first && matches!(stepped, Answer::Committed { .. }) {
            match self.policy_permits(s, r) {
                Err(()) => return Answer::EngineError,
                Ok(false) => return refused,
                Ok(true) => {}
            }
        }
        stepped
    }

    fn authorized_reads(&self, s: &State, caller: Caller) -> bool {
        caller == Caller::Member && s.member_holds || s.record.is_some_and(|record| record.owner == caller)
    }

    pub fn authorized_read(&self, s: &State, caller: Caller) -> ReadAnswer {
        let at = s.log.len() as u8;
        if !self.has("a_read_is_refused_the_same_on_nothing") && s.record.is_none() {
            return ReadAnswer::Absent { at };
        }
        if !self.authorized_reads(s, caller) {
            return ReadAnswer::Refused { at: None };
        }
        if s.record.is_some() { ReadAnswer::Found { at } } else { ReadAnswer::Absent { at } }
    }

    fn commit(&self, s: &State, r: &Request, permitted_then: bool) -> State {
        let mut next = s.clone();
        next.record = Some(match (r.act, s.record) {
            (Act::Open, _) => Record {
                status: Status::Open,
                owner: if r.input == Input::ForOwner { Caller::Owner } else { Caller::Member },
            },
            (Act::Close, Some(record)) => Record { status: Status::Closed, ..record },
            (Act::Reopen, Some(record)) => Record { status: Status::Open, ..record },
            (_, record) => record.expect("a step that applied has a record"),
        });
        next.log.push(Row { key: r.key.unwrap_or(0), caller: r.caller, act: r.act, input: r.input, permitted_then });
        next
    }
}

/// Whether the record has moved past the position a pin names, on a log of `at` commits, each of which writes it: its last
/// commit is later than the pin. A record no commit has written has moved past nothing (S-READ-03).
pub fn moved_past(at: u8, pinned: u8) -> bool {
    at.checked_sub(1).is_some_and(|last| last > pinned)
}

/// The requests the model can send and its properties ask about.
pub fn requests() -> Vec<Request> {
    let mut all = vec![];
    for caller in CALLERS {
        for (act, inputs) in [
            (Act::Open, &[Input::ForMember, Input::ForOwner, Input::Plain, Input::Deep][..]),
            (Act::Close, &[Input::Plain, Input::Bad, Input::Deep][..]),
            (Act::Reopen, &[Input::Plain][..]),
            (Act::Undeclared, &[Input::Plain][..]),
        ] {
            for &input in inputs {
                for key in [None, Some(1), Some(2), Some(3)] {
                    for if_match in [None, Some(0)] {
                        all.push(Request { caller, act, input, key, if_match });
                    }
                }
            }
        }
    }
    all
}

impl Model for PolicyFirst {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { record: None, log: vec![], member_holds: true, grant_changes: 0, asked: vec![], pending: vec![] }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for r in requests() {
            steps.push(Step::Try(r));
            if r.act == Act::Open && s.asked.len() < self.size.max_asked as usize && !s.asked.contains(&r) {
                steps.push(Step::Ask(r));
            }
        }
        for i in 0..s.asked.len() {
            steps.push(Step::CommitAsked(i as u8));
            steps.push(Step::DropAsked(i as u8));
        }
        if s.grant_changes < self.size.max_grant_changes {
            steps.push(Step::ChangeGrant);
        }
        for caller in CALLERS {
            for act in [Act::Close, Act::Reopen] {
                steps.push(Step::AskDecision(caller, act));
            }
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        match step {
            Step::Try(r) => match self.authorizer(s, &r) {
                Answer::Committed { .. } => {
                    if s.log.len() >= self.size.max_log as usize {
                        return None;
                    }
                    Some(self.commit(s, &r, crate::props::policy_says(s, &r) == Some(true)))
                }
                Answer::PolicyRefused { .. } if !self.has("a_refusal_writes_nothing") => {
                    if s.log.len() >= self.size.max_log as usize {
                        return None;
                    }
                    let mut next = s.clone();
                    let row = Row { key: r.key.unwrap_or(0), caller: r.caller, act: r.act, input: r.input, permitted_then: false };
                    next.log.push(row);
                    Some(next)
                }
                _ => None,
            },
            // A task asks first, and that writes nothing. What it hears lets it go on or not.
            Step::Ask(r) => match self.authorizer(s, &r) {
                Answer::Committed { .. } => {
                    let mut next = s.clone();
                    next.asked.push(r);
                    Some(next)
                }
                _ => None,
            },
            Step::CommitAsked(i) => {
                let r = s.asked[i as usize];
                let mut left = s.clone();
                left.asked.remove(i as usize);
                if s.log.len() >= self.size.max_log as usize {
                    return Some(left);
                }
                let goes_on = if self.has("a_permit_is_decided_again_at_its_commit") {
                    matches!(self.authorizer(s, &r), Answer::Committed { .. })
                } else {
                    // The step alone: a first move still needs its record absent, and its key new.
                    s.record.is_none() && !s.log.iter().any(|row| Some(row.key) == r.key)
                };
                if goes_on {
                    let mut next = self.commit(&left, &r, crate::props::policy_says(s, &r) == Some(true));
                    next.asked = left.asked;
                    Some(next)
                } else {
                    Some(left)
                }
            }
            Step::DropAsked(i) => {
                let mut next = s.clone();
                next.asked.remove(i as usize);
                Some(next)
            }
            Step::ChangeGrant => {
                let mut next = s.clone();
                next.member_holds = !s.member_holds;
                next.grant_changes += 1;
                Some(next)
            }
            Step::AskDecision(caller, act) => {
                if self.has("one_decision_waits_per_caller") && s.pending.contains(&(caller, act)) {
                    return None;
                }
                if s.pending.len() >= 2 {
                    return None;
                }
                let mut next = s.clone();
                next.pending.push((caller, act));
                next.pending.sort();
                Some(next)
            }
        }
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for PolicyFirst {
    fn title() -> &'static str {
        "policy-first-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let mut chosen = match size {
            "default" => Size { name: size.into(), max_log: 3, max_grant_changes: 2, max_asked: 1 },
            "two-moves" => Size { name: size.into(), max_log: 2, max_grant_changes: 1, max_asked: 1 },
            "long" => Size { name: size.into(), max_log: 4, max_grant_changes: 2, max_asked: 2 },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "MAX_LOG" => chosen.max_log = number,
                "MAX_GRANT_CHANGES" => chosen.max_grant_changes = number,
                "MAX_ASKED" => chosen.max_asked = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        format!(
            "one record's actor, size {} (MAX_LOG {}, MAX_GRANT_CHANGES {}, MAX_ASKED {}, 4 callers, keys 1 to 3){}",
            self.size.name,
            self.size.max_log,
            self.size.max_grant_changes,
            self.size.max_asked,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}

