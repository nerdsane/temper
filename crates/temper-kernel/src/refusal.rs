//! What a refused caller reads (S-POLICY-06): one typed value that names what refused, states what would pass or that
//! nothing in this version would, and says how to ask.
//!
//! A client reads these fields and never parses text: [`TypedRefusal::words`] is built from them and from nothing else.
//! They hold names the bundle declares, a statement's stable name (S-POLICY-01), what the caller itself sent, and no
//! value of any record, so a refusal says nothing its caller could not have read.
//!
//! A refusal files nothing. Only the caller's own ask does, through
//! [`ControlRequest::AskDecision`](crate::control::ControlRequest::AskDecision), which is what
//! [`HowToAsk::FileDecision`] names.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::errors::InputError;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::policy::{GroupRef, RoleRef, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Name, OpaqueId};

use crate::log::{Reader, put_count, put_text};

/// What a pending decision is asked about: one move of an action, or a read of a record type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    Move { action: Name },
    Read { record: Name },
}

/// Why a request's input did not fit its action's closed schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputProblem {
    /// The schema has no such key.
    Undeclared,
    /// The kernel gives this key, and a request may not.
    ServerDerived,
    /// Its value is not of the key's declared type.
    WrongType,
    /// A declared key the request left out.
    Missing,
    /// The request gave this key twice.
    Repeated,
    /// This move has no value for a server-derived key.
    NoServerValue,
    /// Its value is past this limit.
    PastALimit { resource: String },
}

/// What refused a move or a read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusedBy {
    /// One link of this action's guard, by its sentence, with its one printed form, which no rule reads.
    Guard {
        action: Name,
        sentence: Sentence,
        printed: String,
    },
    /// A forbid of the app's policy, by its stable name (S-POLICY-01).
    Statement { name: String },
    /// No statement permits it, so there is no statement to name.
    NoStatement,
    /// This rule of the app would break, or could not be read.
    Rule { rule: Name, sentence: Sentence },
    /// Where this action's moves may start.
    Sources { action: Name },
    /// This action's closed input schema, at this key.
    Input {
        action: Name,
        key: String,
        problem: InputProblem,
    },
    /// This declared effect of this action, by what it writes.
    Effect { action: Name, effect: Name },
    /// The app declares no such action.
    Undeclared { action: Name },
    /// What this action reads could not be evaluated.
    CouldNotRun { action: Name },
    /// What the request carried beside its move: its key or its If-Match.
    Request,
}

/// One kind of caller a statement permits, and whether the statement's condition must hold too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passes {
    pub who: Who,
    pub on_condition: bool,
}

/// What would pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WouldPass {
    /// A caller under any of these: another role or group, each of which a grant gives, or another kind of caller.
    Callers { who: Vec<Passes> },
    /// The record in one of these statuses.
    Statuses { statuses: Vec<Name> },
    /// The record in a state where what refused holds.
    AnotherState,
    /// The forbid that refused no longer holding, since it has a condition.
    ForbidNoLongerHolding,
    /// A record that isn't there yet.
    AnAbsentRecord,
    /// A record that is there.
    ARecordThatExists,
    /// Input the action's schema takes.
    InputItsSchemaTakes,
    /// A request with an idempotency key.
    AKey,
    /// Another idempotency key, since this one names another write.
    AnotherKey,
    /// An If-Match at the position the record stands at now.
    TheRecordAsItStands,
    /// Nothing in this version would.
    Nothing,
}

/// How to ask for what would pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HowToAsk {
    /// Ask the app's control actor to file a pending decision on this.
    FileDecision { asked: Asked, record: OpaqueId },
    /// No decision would change this answer.
    NoDecisionHelps,
}

/// One refusal as its caller reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedRefusal {
    pub refused_by: RefusedBy,
    pub would_pass: WouldPass,
    pub how_to_ask: HowToAsk,
}

/// May this caller file a pending decision? A person, or an agent acting for one: anyone else has no one an answer
/// could reach.
pub(crate) fn may_ask(caller: &Principal) -> bool {
    matches!(caller.kind(), CallerKind::Person | CallerKind::AgentForPerson)
}

impl Asked {
    pub(crate) fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Move { action } => {
                out.push(b'm');
                put_text(action.as_str(), out);
            }
            Self::Read { record } => {
                out.push(b'r');
                put_text(record.as_str(), out);
            }
        }
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        match reader.byte()? {
            b'm' => Ok(Self::Move { action: reader.name()? }),
            b'r' => Ok(Self::Read { record: reader.name()? }),
            _ => Err(malformed("what a decision is asked about")),
        }
    }

    fn words(&self) -> String {
        match self {
            Self::Move { action } => alloc::format!("a move of {}", action.as_str()),
            Self::Read { record } => alloc::format!("a read of a {}", record.as_str()),
        }
    }
}

const fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

impl InputProblem {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Undeclared => out.push(b'u'),
            Self::ServerDerived => out.push(b's'),
            Self::WrongType => out.push(b't'),
            Self::Missing => out.push(b'm'),
            Self::Repeated => out.push(b'r'),
            Self::NoServerValue => out.push(b'n'),
            Self::PastALimit { resource } => {
                out.push(b'l');
                put_text(resource, out);
            }
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'u' => Self::Undeclared,
            b's' => Self::ServerDerived,
            b't' => Self::WrongType,
            b'm' => Self::Missing,
            b'r' => Self::Repeated,
            b'n' => Self::NoServerValue,
            b'l' => Self::PastALimit {
                resource: reader.text()?,
            },
            _ => return Err(malformed("what was wrong with an input")),
        })
    }

    fn words(&self) -> String {
        match self {
            Self::Undeclared => String::from("it declares no such key"),
            Self::ServerDerived => String::from("the kernel gives that key"),
            Self::WrongType => String::from("its value is not of the key's type"),
            Self::Missing => String::from("it was left out"),
            Self::Repeated => String::from("it was given twice"),
            Self::NoServerValue => String::from("this move has no value for it"),
            Self::PastALimit { resource } => alloc::format!("its value is past the limit on {resource}"),
        }
    }
}

impl RefusedBy {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Guard {
                action,
                sentence,
                printed,
            } => {
                out.push(b'g');
                put_text(action.as_str(), out);
                put_text(&sentence.0, out);
                put_text(printed, out);
            }
            Self::Statement { name } => {
                out.push(b's');
                put_text(name, out);
            }
            Self::NoStatement => out.push(b'n'),
            Self::Rule { rule, sentence } => {
                out.push(b'r');
                put_text(rule.as_str(), out);
                put_text(&sentence.0, out);
            }
            Self::Sources { action } => {
                out.push(b'o');
                put_text(action.as_str(), out);
            }
            Self::Input { action, key, problem } => {
                out.push(b'i');
                put_text(action.as_str(), out);
                put_text(key, out);
                problem.put(out);
            }
            Self::Effect { action, effect } => {
                out.push(b'e');
                put_text(action.as_str(), out);
                put_text(effect.as_str(), out);
            }
            Self::Undeclared { action } => {
                out.push(b'u');
                put_text(action.as_str(), out);
            }
            Self::CouldNotRun { action } => {
                out.push(b'c');
                put_text(action.as_str(), out);
            }
            Self::Request => out.push(b'q'),
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'g' => Self::Guard {
                action: reader.name()?,
                sentence: Sentence(reader.text()?),
                printed: reader.text()?,
            },
            b's' => Self::Statement { name: reader.text()? },
            b'n' => Self::NoStatement,
            b'r' => Self::Rule {
                rule: reader.name()?,
                sentence: Sentence(reader.text()?),
            },
            b'o' => Self::Sources { action: reader.name()? },
            b'i' => Self::Input {
                action: reader.name()?,
                key: reader.text()?,
                problem: InputProblem::read(reader)?,
            },
            b'e' => Self::Effect {
                action: reader.name()?,
                effect: reader.name()?,
            },
            b'u' => Self::Undeclared { action: reader.name()? },
            b'c' => Self::CouldNotRun { action: reader.name()? },
            b'q' => Self::Request,
            _ => return Err(malformed("what refused a request")),
        })
    }

    fn words(&self) -> String {
        match self {
            Self::Guard { action, sentence, .. } => {
                alloc::format!("the guard of {}, which says: {}", action.as_str(), sentence.0)
            }
            Self::Statement { name } => alloc::format!("the statement {name} of the app's policy"),
            Self::NoStatement => String::from("the app's policy, where no statement permits it"),
            Self::Rule { rule, sentence } => alloc::format!("the rule {}, which says: {}", rule.as_str(), sentence.0),
            Self::Sources { action } => alloc::format!("where {} may start", action.as_str()),
            Self::Input { action, key, problem } => {
                alloc::format!("the input of {} at {key}: {}", action.as_str(), problem.words())
            }
            Self::Effect { action, effect } => {
                alloc::format!("what {} does to {}", action.as_str(), effect.as_str())
            }
            Self::Undeclared { action } => alloc::format!("the app, which declares no {}", action.as_str()),
            Self::CouldNotRun { action } => {
                alloc::format!("what {} reads, which could not be evaluated", action.as_str())
            }
            Self::Request => String::from("what the request carried"),
        }
    }
}

fn put_who(who: &Who, out: &mut Vec<u8>) {
    match who {
        Who::Caller(kind) => out.extend([b'c', kind_tag(*kind)]),
        Who::AgentOfKind(kind) => {
            out.push(b'a');
            put_text(kind.as_str(), out);
        }
        Who::Group(group) => {
            out.push(b'g');
            put_text(group.0.as_str(), out);
        }
        Who::Role(role) => {
            out.push(b'r');
            put_text(role.0.as_str(), out);
        }
        Who::ImportedApp(alias) => {
            out.push(b'i');
            put_text(alias.as_str(), out);
        }
        Who::Owners => out.push(b'o'),
    }
}

fn read_who(reader: &mut Reader<'_>) -> Result<Who, InputError> {
    Ok(match reader.byte()? {
        b'c' => Who::Caller(kind_of_tag(reader.byte()?)?),
        b'a' => Who::AgentOfKind(reader.name()?),
        b'g' => Who::Group(GroupRef(reader.name()?)),
        b'r' => Who::Role(RoleRef(reader.name()?)),
        b'i' => Who::ImportedApp(reader.name()?),
        b'o' => Who::Owners,
        _ => return Err(malformed("who a statement permits")),
    })
}

const fn kind_tag(kind: CallerKind) -> u8 {
    match kind {
        CallerKind::Person => b'p',
        CallerKind::AgentForPerson => b'g',
        CallerKind::App => b'a',
        CallerKind::Platform => b'f',
        CallerKind::Anonymous => b'n',
    }
}

const fn kind_of_tag(tag: u8) -> Result<CallerKind, InputError> {
    match tag {
        b'p' => Ok(CallerKind::Person),
        b'g' => Ok(CallerKind::AgentForPerson),
        b'a' => Ok(CallerKind::App),
        b'f' => Ok(CallerKind::Platform),
        b'n' => Ok(CallerKind::Anonymous),
        _ => Err(malformed("a caller's kind")),
    }
}

const fn kind_words(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::Person => "a person",
        CallerKind::AgentForPerson => "an agent acting for a person",
        CallerKind::App => "an app",
        CallerKind::Platform => "the platform",
        CallerKind::Anonymous => "an anonymous caller",
    }
}

impl Passes {
    fn words(&self) -> String {
        let who = match &self.who {
            Who::Caller(kind) => String::from(kind_words(*kind)),
            Who::AgentOfKind(kind) => alloc::format!("an agent of the kind {}", kind.as_str()),
            Who::Group(group) => alloc::format!("a member of the group {}, by a grant", group.0.as_str()),
            Who::Role(role) => alloc::format!("a holder of the role {}, by a grant", role.0.as_str()),
            Who::ImportedApp(alias) => alloc::format!("the app imported as {}", alias.as_str()),
            Who::Owners => String::from("an owner of the app, by a grant"),
        };
        if self.on_condition {
            alloc::format!("{who}, where its statement's condition holds")
        } else {
            who
        }
    }
}

fn put_names(names: &[Name], out: &mut Vec<u8>) {
    put_count(names.len(), out);
    for name in names {
        put_text(name.as_str(), out);
    }
}

fn joined(parts: &[String]) -> String {
    parts.join(", or ")
}

impl WouldPass {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Callers { who } => {
                out.push(b'c');
                put_count(who.len(), out);
                for one in who {
                    put_who(&one.who, out);
                    out.push(u8::from(one.on_condition));
                }
            }
            Self::Statuses { statuses } => {
                out.push(b's');
                put_names(statuses, out);
            }
            Self::AnotherState => out.push(b'o'),
            Self::ForbidNoLongerHolding => out.push(b'f'),
            Self::AnAbsentRecord => out.push(b'a'),
            Self::ARecordThatExists => out.push(b'e'),
            Self::InputItsSchemaTakes => out.push(b'i'),
            Self::AKey => out.push(b'k'),
            Self::AnotherKey => out.push(b'K'),
            Self::TheRecordAsItStands => out.push(b'r'),
            Self::Nothing => out.push(b'n'),
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'c' => {
                let mut who = Vec::new();
                for _ in 0..reader.number()? {
                    who.push(Passes {
                        who: read_who(reader)?,
                        on_condition: reader.present()?,
                    });
                }
                Self::Callers { who }
            }
            b's' => {
                let mut statuses = Vec::new();
                for _ in 0..reader.number()? {
                    statuses.push(reader.name()?);
                }
                Self::Statuses { statuses }
            }
            b'o' => Self::AnotherState,
            b'f' => Self::ForbidNoLongerHolding,
            b'a' => Self::AnAbsentRecord,
            b'e' => Self::ARecordThatExists,
            b'i' => Self::InputItsSchemaTakes,
            b'k' => Self::AKey,
            b'K' => Self::AnotherKey,
            b'r' => Self::TheRecordAsItStands,
            b'n' => Self::Nothing,
            _ => return Err(malformed("what would pass")),
        })
    }

    fn words(&self) -> String {
        match self {
            Self::Callers { who } => {
                let each: Vec<String> = who.iter().map(Passes::words).collect();
                alloc::format!("{} would pass", joined(&each))
            }
            Self::Statuses { statuses } => {
                let each: Vec<String> = statuses.iter().map(|status| String::from(status.as_str())).collect();
                alloc::format!("a record in {} would pass", joined(&each))
            }
            Self::AnotherState => String::from("the record in a state where that holds would pass"),
            Self::ForbidNoLongerHolding => String::from("it would pass where that statement's condition does not hold"),
            Self::AnAbsentRecord => String::from("a record that is not there yet would pass"),
            Self::ARecordThatExists => String::from("a record that is there would pass"),
            Self::InputItsSchemaTakes => String::from("input its schema takes would pass"),
            Self::AKey => String::from("a request with an idempotency key would pass"),
            Self::AnotherKey => String::from("another idempotency key would pass"),
            Self::TheRecordAsItStands => String::from("an If-Match at the position the record stands at would pass"),
            Self::Nothing => String::from("nothing in this version would pass"),
        }
    }
}

impl HowToAsk {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::FileDecision { asked, record } => {
                out.push(b'f');
                asked.put(out);
                put_text(record.as_str(), out);
            }
            Self::NoDecisionHelps => out.push(b'n'),
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'f' => Self::FileDecision {
                asked: Asked::read(reader)?,
                record: reader.id()?,
            },
            b'n' => Self::NoDecisionHelps,
            _ => return Err(malformed("how to ask")),
        })
    }

    fn words(&self) -> String {
        match self {
            Self::FileDecision { asked, record } => alloc::format!(
                "To ask, file a pending decision on {} on {}",
                asked.words(),
                record.as_str()
            ),
            Self::NoDecisionHelps => String::from("No decision would change this"),
        }
    }
}

impl TypedRefusal {
    pub(crate) fn put(&self, out: &mut Vec<u8>) {
        self.refused_by.put(out);
        self.would_pass.put(out);
        self.how_to_ask.put(out);
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(Self {
            refused_by: RefusedBy::read(reader)?,
            would_pass: WouldPass::read(reader)?,
            how_to_ask: HowToAsk::read(reader)?,
        })
    }

    /// Its words, which come from its fields and nothing else, so a client never needs to read them.
    pub fn words(&self) -> String {
        alloc::format!(
            "Refused by {}; {}. {}.",
            self.refused_by.words(),
            self.would_pass.words(),
            self.how_to_ask.words()
        )
    }
}
