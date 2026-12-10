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

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::policy::{Decision, GroupRef, RoleRef, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::{Amount, Limit, Reason, Unit};
use temper_ir::schema::{InputRefusal, InputRefusalReason};
use temper_ir::values::{Name, OpaqueId};
use temper_step::interpret::printed_form::printed;
use temper_step::rule_checks::Reads;

use crate::commit::{MoveRequest, RefusedFor};
use crate::log::{Reader, put_count, put_list, put_option, put_text};
use crate::policy::DecidedBy;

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
    /// An import's time is out of order with its others or after now (S-EVOLVE-05).
    OutOfOrder,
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
    /// Another record holds this value of this unique key, named when the caller may read it (S-COMMIT-04).
    KeyHeld { key: Name, by: Option<OpaqueId> },
    /// What this action reads could not be evaluated.
    CouldNotRun { action: Name },
    /// What the request carried beside its move: its key or its If-Match.
    Request,
    /// This limit of the kernel's, by its resource, how much of it it allows and what sets it (C-04).
    Limit {
        resource: String,
        unit: Unit,
        most: u64,
        set_by: LimitSetBy,
    },
}

/// What sets a limit, in the limit's own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LimitSetBy {
    /// What a provider or a resource can hold.
    Resource(String),
    /// The attack it stops, by name.
    Attack(String),
    /// The SPEC entry whose promise sets it, by ID, and what it sets.
    Spec(String),
}

/// One kind of caller a statement permits, and whether the statement's condition must hold too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LetThrough {
    pub who: Who,
    pub on_condition: bool,
}

/// What would pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WouldLetThrough {
    /// A caller under any of these: another role or group, each of which a grant gives, or another kind of caller.
    Callers { who: Vec<LetThrough> },
    /// The record in one of these statuses.
    Statuses { statuses: Vec<Name> },
    /// The record in a state where what refused holds.
    AnotherState,
    /// Another value of that unique key.
    AnotherValueOfTheKey,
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
    /// The same request within the limit that refused it.
    WithinTheLimit,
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
    pub would_pass: WouldLetThrough,
    pub how_to_ask: HowToAsk,
}

/// May this caller file a pending decision? A person, or an agent acting for one: anyone else has no one an answer
/// could reach.
pub(crate) fn may_ask(caller: &Principal) -> bool {
    matches!(caller.kind(), CallerKind::Person | CallerKind::AgentForPerson)
}

impl Asked {
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Move { action } => {
                out.push(b'm');
                put_text(action.as_str(), out)?;
            }
            Self::Read { record } => {
                out.push(b'r');
                put_text(record.as_str(), out)?;
            }
        }
        Ok(())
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
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Undeclared => out.push(b'u'),
            Self::ServerDerived => out.push(b's'),
            Self::WrongType => out.push(b't'),
            Self::Missing => out.push(b'm'),
            Self::Repeated => out.push(b'r'),
            Self::NoServerValue => out.push(b'n'),
            Self::PastALimit { resource } => {
                out.push(b'l');
                put_text(resource, out)?;
            }
            Self::OutOfOrder => out.push(b'o'),
        }
        Ok(())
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
            b'o' => Self::OutOfOrder,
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
            Self::OutOfOrder => String::from("an imported time is before the one it follows, or after now"),
        }
    }
}

impl RefusedBy {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Guard {
                action,
                sentence,
                printed,
            } => {
                out.push(b'g');
                put_text(action.as_str(), out)?;
                put_text(sentence.0.as_str(), out)?;
                put_text(printed, out)?;
            }
            Self::Statement { name } => {
                out.push(b's');
                put_text(name, out)?;
            }
            Self::NoStatement => out.push(b'n'),
            Self::Rule { rule, sentence } => {
                out.push(b'r');
                put_text(rule.as_str(), out)?;
                put_text(sentence.0.as_str(), out)?;
            }
            Self::Sources { action } => {
                out.push(b'o');
                put_text(action.as_str(), out)?;
            }
            Self::Input { action, key, problem } => {
                out.push(b'i');
                put_text(action.as_str(), out)?;
                put_text(key, out)?;
                problem.put(out)?;
            }
            Self::Effect { action, effect } => {
                out.push(b'e');
                put_text(action.as_str(), out)?;
                put_text(effect.as_str(), out)?;
            }
            Self::Undeclared { action } => {
                out.push(b'u');
                put_text(action.as_str(), out)?;
            }
            Self::KeyHeld { key, by } => {
                out.push(b'h');
                put_text(key.as_str(), out)?;
                put_option(by.as_ref().map(|by| by.as_str()), out, put_text)?;
            }
            Self::CouldNotRun { action } => {
                out.push(b'c');
                put_text(action.as_str(), out)?;
            }
            Self::Request => out.push(b'q'),
            Self::Limit {
                resource,
                unit,
                most,
                set_by,
            } => {
                let unit_tag = match unit {
                    Unit::Bytes => b'b',
                    Unit::Milliseconds => b'm',
                    Unit::Count => b'c',
                    Unit::Levels => b'v',
                };
                let (set_tag, words) = match set_by {
                    LimitSetBy::Resource(words) => (b'r', words),
                    LimitSetBy::Attack(words) => (b'a', words),
                    LimitSetBy::Spec(words) => (b's', words),
                };
                out.extend([b'l', unit_tag]);
                put_text(resource, out)?;
                write_u64(*most, out);
                out.push(set_tag);
                put_text(words, out)?;
            }
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'l' => {
                let unit = match reader.byte()? {
                    b'b' => Unit::Bytes,
                    b'm' => Unit::Milliseconds,
                    b'c' => Unit::Count,
                    b'v' => Unit::Levels,
                    _ => return Err(malformed("what a limit is counted in")),
                };
                let resource = reader.text()?;
                let most = reader.number()?;
                let set_by = match reader.byte()? {
                    b'r' => LimitSetBy::Resource(reader.text()?),
                    b'a' => LimitSetBy::Attack(reader.text()?),
                    b's' => LimitSetBy::Spec(reader.text()?),
                    _ => return Err(malformed("what sets a limit")),
                };
                Self::Limit {
                    resource,
                    unit,
                    most,
                    set_by,
                }
            }
            b'g' => Self::Guard {
                action: reader.name()?,
                sentence: Sentence(reader.read()?),
                printed: reader.text()?,
            },
            b's' => Self::Statement { name: reader.text()? },
            b'n' => Self::NoStatement,
            b'r' => Self::Rule {
                rule: reader.name()?,
                sentence: Sentence(reader.read()?),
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
            b'h' => Self::KeyHeld {
                key: reader.name()?,
                by: if reader.present()? { Some(reader.id()?) } else { None },
            },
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
            Self::KeyHeld { key, by } => match by {
                Some(by) => alloc::format!("the unique key {}, whose value {} holds", key.as_str(), by.as_str()),
                None => alloc::format!("the unique key {}, whose value another record holds", key.as_str()),
            },
            Self::CouldNotRun { action } => {
                alloc::format!("what {} reads, which could not be evaluated", action.as_str())
            }
            Self::Request => String::from("what the request carried"),
            Self::Limit {
                resource,
                unit,
                most,
                set_by,
            } => alloc::format!(
                "the limit on {resource}, at most {most}{}, {}",
                unit_words(*unit),
                set_by.words()
            ),
        }
    }
}

const fn unit_words(unit: Unit) -> &'static str {
    match unit {
        Unit::Bytes => " bytes",
        Unit::Milliseconds => " milliseconds",
        Unit::Count => "",
        Unit::Levels => " levels",
    }
}

impl LimitSetBy {
    fn of(reason: Reason) -> Self {
        match reason {
            Reason::Resource(words) => Self::Resource(String::from(words)),
            Reason::Attack(words) => Self::Attack(String::from(words)),
            Reason::Spec(words) => Self::Spec(String::from(words)),
        }
    }

    fn words(&self) -> String {
        match self {
            Self::Resource(words) => alloc::format!("because {words}"),
            Self::Attack(words) => alloc::format!("against {words}"),
            Self::Spec(words) => alloc::format!("as {words}"),
        }
    }
}

fn put_who(who: &Who, out: &mut Vec<u8>) -> Result<(), InputError> {
    match who {
        Who::Caller(kind) => out.extend([b'c', kind_tag(*kind)]),
        Who::AgentOfKind(kind) => {
            out.push(b'a');
            put_text(kind.as_str(), out)?;
        }
        Who::Group(group) => {
            out.push(b'g');
            put_text(group.0.as_str(), out)?;
        }
        Who::Role(role) => {
            out.push(b'r');
            put_text(role.0.as_str(), out)?;
        }
        Who::ImportedApp(alias) => {
            out.push(b'i');
            put_text(alias.as_str(), out)?;
        }
        Who::Owners => out.push(b'o'),
    }
    Ok(())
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
        CallerKind::Hook => b'h',
    }
}

const fn kind_of_tag(tag: u8) -> Result<CallerKind, InputError> {
    match tag {
        b'p' => Ok(CallerKind::Person),
        b'g' => Ok(CallerKind::AgentForPerson),
        b'a' => Ok(CallerKind::App),
        b'f' => Ok(CallerKind::Platform),
        b'n' => Ok(CallerKind::Anonymous),
        b'h' => Ok(CallerKind::Hook),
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
        CallerKind::Hook => "one of the app's inbound routes",
    }
}

impl LetThrough {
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

fn put_names(names: &[Name], out: &mut Vec<u8>) -> Result<(), InputError> {
    put_list(names, out, |name, out| put_text(name.as_str(), out))?;
    Ok(())
}

fn joined(parts: &[String]) -> String {
    parts.join(", or ")
}

impl WouldLetThrough {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Callers { who } => {
                out.push(b'c');
                put_count(who.len(), out);
                for one in who {
                    put_who(&one.who, out)?;
                    out.push(u8::from(one.on_condition));
                }
            }
            Self::Statuses { statuses } => {
                out.push(b's');
                put_names(statuses, out)?;
            }
            Self::AnotherState => out.push(b'o'),
            Self::AnotherValueOfTheKey => out.push(b'v'),
            Self::ForbidNoLongerHolding => out.push(b'f'),
            Self::AnAbsentRecord => out.push(b'a'),
            Self::ARecordThatExists => out.push(b'e'),
            Self::InputItsSchemaTakes => out.push(b'i'),
            Self::AKey => out.push(b'k'),
            Self::AnotherKey => out.push(b'K'),
            Self::TheRecordAsItStands => out.push(b'r'),
            Self::WithinTheLimit => out.push(b'l'),
            Self::Nothing => out.push(b'n'),
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'c' => {
                let who = reader.many(|reader| {
                    Ok(LetThrough {
                        who: read_who(reader)?,
                        on_condition: reader.present()?,
                    })
                })?;
                Self::Callers { who }
            }
            b's' => {
                let statuses = reader.many(Reader::name)?;
                Self::Statuses { statuses }
            }
            b'o' => Self::AnotherState,
            b'v' => Self::AnotherValueOfTheKey,
            b'f' => Self::ForbidNoLongerHolding,
            b'a' => Self::AnAbsentRecord,
            b'e' => Self::ARecordThatExists,
            b'i' => Self::InputItsSchemaTakes,
            b'k' => Self::AKey,
            b'K' => Self::AnotherKey,
            b'r' => Self::TheRecordAsItStands,
            b'l' => Self::WithinTheLimit,
            b'n' => Self::Nothing,
            _ => return Err(malformed("what would pass")),
        })
    }

    fn words(&self) -> String {
        match self {
            Self::Callers { who } => {
                let each: Vec<String> = who.iter().map(LetThrough::words).collect();
                alloc::format!("{} would pass", joined(&each))
            }
            Self::Statuses { statuses } => {
                let each: Vec<String> = statuses.iter().map(|status| String::from(status.as_str())).collect();
                alloc::format!("a record in {} would pass", joined(&each))
            }
            Self::AnotherState => String::from("the record in a state where that holds would pass"),
            Self::AnotherValueOfTheKey => String::from("another value of that key would pass"),
            Self::ForbidNoLongerHolding => String::from("it would pass where that statement's condition does not hold"),
            Self::AnAbsentRecord => String::from("a record that is not there yet would pass"),
            Self::ARecordThatExists => String::from("a record that is there would pass"),
            Self::InputItsSchemaTakes => String::from("input its schema takes would pass"),
            Self::AKey => String::from("a request with an idempotency key would pass"),
            Self::AnotherKey => String::from("another idempotency key would pass"),
            Self::TheRecordAsItStands => String::from("an If-Match at the position the record stands at would pass"),
            Self::WithinTheLimit => String::from("the same request within that limit would pass"),
            Self::Nothing => String::from("nothing in this version would pass"),
        }
    }
}

impl HowToAsk {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::FileDecision { asked, record } => {
                out.push(b'f');
                asked.put(out)?;
                put_text(record.as_str(), out)?;
            }
            Self::NoDecisionHelps => out.push(b'n'),
        }
        Ok(())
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
    /// What a caller reads of a value another record holds, which a machine or a task that claimed it may say.
    #[must_use]
    pub fn of_key_held(key: &Name, by: Option<&OpaqueId>) -> Self {
        by_a_declaration(
            RefusedBy::KeyHeld {
                key: key.clone(),
                by: by.cloned(),
            },
            WouldLetThrough::AnotherValueOfTheKey,
        )
    }

    /// What a caller reads of a request that went past this limit: the limit, in its own words, and that the same
    /// request within it would pass.
    #[must_use]
    pub fn of_limit<A: Amount>(limit: Limit<A>) -> Self {
        by_a_declaration(
            RefusedBy::Limit {
                resource: String::from(limit.resource()),
                unit: A::unit(),
                most: limit.value().get(),
                set_by: LimitSetBy::of(limit.reason()),
            },
            WouldLetThrough::WithinTheLimit,
        )
    }

    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        self.refused_by.put(out)?;
        self.would_pass.put(out)?;
        self.how_to_ask.put(out)?;
        Ok(())
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(Self {
            refused_by: RefusedBy::read(reader)?,
            would_pass: WouldLetThrough::read(reader)?,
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

/// A refusal's place in a reply: whether there is one, and then it.
pub(crate) fn put_told(told: Option<&TypedRefusal>, out: &mut Vec<u8>) -> Result<(), InputError> {
    put_option(told, out, |told, out| told.put(out))
}

pub(crate) fn read_told(reader: &mut Reader<'_>) -> Result<Option<TypedRefusal>, InputError> {
    reader.optional(TypedRefusal::read)
}

/// Everyone a permit of what `covers` names lets through, each once, in the order the app's policy holds them.
fn who_it_lets_through(app: &App, covers: impl Fn(&What) -> bool) -> Vec<LetThrough> {
    let mut who = Vec::new();
    let permits = app
        .policy
        .statements
        .iter()
        .filter(|one| one.decision == Decision::Permit);
    for statement in permits.filter(|one| covers(&one.what)) {
        let passes = LetThrough {
            who: statement.who.clone(),
            on_condition: statement.condition.is_some(),
        };
        if !who.contains(&passes) {
            who.push(passes);
        }
    }
    who
}

/// A statement names a move by its record type and its name (S-IR-05).
fn permits_this_move(what: &What, (set, action): (&Name, &Name)) -> bool {
    matches!(what, What::Moves { record, actions } if record.0 == *set && actions.iter().any(|one| one.0 == *action))
}

fn permits_this_read(what: &What, record: &Name) -> bool {
    matches!(what, What::Reads { record: read, .. } if read.0 == *record)
}

/// The refusal of a request no statement let through. A forbid is named, and no decision overrides one (S-POLICY-05).
/// Otherwise there is no statement to name: it says who would pass, and to ask only where a grant could make this
/// caller one of them and an answer could reach it.
fn by_policy(
    said: Option<&DecidedBy>,
    who: Vec<LetThrough>,
    asked: Asked,
    record: &OpaqueId,
    caller: &Principal,
) -> TypedRefusal {
    if let Some(DecidedBy::Forbid {
        statement,
        on_condition,
    }) = said
    {
        return TypedRefusal {
            refused_by: RefusedBy::Statement {
                name: statement.clone(),
            },
            would_pass: if *on_condition {
                WouldLetThrough::ForbidNoLongerHolding
            } else {
                WouldLetThrough::Nothing
            },
            how_to_ask: HowToAsk::NoDecisionHelps,
        };
    }
    let by_a_grant = |one: &LetThrough| matches!(one.who, Who::Group(_) | Who::Role(_) | Who::Owners);
    let how_to_ask = if who.iter().any(by_a_grant) && may_ask(caller) {
        HowToAsk::FileDecision {
            asked,
            record: record.clone(),
        }
    } else {
        HowToAsk::NoDecisionHelps
    };
    TypedRefusal {
        refused_by: RefusedBy::NoStatement,
        would_pass: if who.is_empty() {
            WouldLetThrough::Nothing
        } else {
            WouldLetThrough::Callers { who }
        },
        how_to_ask,
    }
}

/// Does a refusal for this reason say something of the state of a record? The authorizer decides whether its caller hears it.
const fn tells_of_the_record(reason: &RefusedFor) -> bool {
    matches!(
        reason,
        RefusedFor::WrongStatus
            | RefusedFor::Guard { .. }
            | RefusedFor::NoSuchChild { .. }
            | RefusedFor::ChildExists { .. }
            | RefusedFor::ChildOfAnother { .. }
            | RefusedFor::RuleBroken { .. }
            | RefusedFor::RuleUnreadable { .. }
            | RefusedFor::EffectCannotApply { .. }
            | RefusedFor::CouldNotRun { .. }
            | RefusedFor::RecordMoved
    )
}

fn by_a_declaration(refused_by: RefusedBy, would_pass: WouldLetThrough) -> TypedRefusal {
    TypedRefusal {
        refused_by,
        would_pass,
        how_to_ask: HowToAsk::NoDecisionHelps,
    }
}

fn of_input(action: &Name, refused: &InputRefusal) -> TypedRefusal {
    let problem = match &refused.reason {
        InputRefusalReason::Undeclared => InputProblem::Undeclared,
        InputRefusalReason::ServerDerived => InputProblem::ServerDerived,
        InputRefusalReason::WrongType => InputProblem::WrongType,
        InputRefusalReason::Missing => InputProblem::Missing,
        InputRefusalReason::Repeated => InputProblem::Repeated,
        InputRefusalReason::NoServerValue => InputProblem::NoServerValue,
        InputRefusalReason::Limit(reached) => InputProblem::PastALimit {
            resource: String::from(reached.resource),
        },
        InputRefusalReason::OutOfOrder => InputProblem::OutOfOrder,
    };
    by_a_declaration(
        RefusedBy::Input {
            action: action.clone(),
            key: refused.key.clone(),
            problem,
        },
        WouldLetThrough::InputItsSchemaTakes,
    )
}

/// Everyone who may read what this action's guard reads: what stops a caller the policy lets make the move (S-READ-01).
fn who_may_read_its_guard(app: &App, declared: Option<&Action>) -> Vec<LetThrough> {
    let links = declared.into_iter().flat_map(|action| &action.guard);
    let mut tables: Vec<Name> = Vec::new();
    for table in links.flat_map(|link| Reads::of(&link.condition).tables) {
        if !tables.contains(&table) {
            tables.push(table);
        }
    }
    who_it_lets_through(app, |what| tables.iter().any(|table| permits_this_read(what, table)))
}

/// What the caller of this refused move reads, from what the app declares, what the authorizer said of it if an authorizer was
/// asked, and what its schema said if that refused it. A policy that could not decide refused nothing (S-AUTH-11). A
/// caller the policy would not let make the move hears only that, and nothing of the record's state, so nothing here
/// says what it may not read.
pub(crate) fn of_move(
    app: &App,
    asked: &MoveRequest,
    reason: &RefusedFor,
    said: Option<&DecidedBy>,
    input: Option<&InputRefusal>,
) -> Option<TypedRefusal> {
    let action = &asked.action;
    let declared = app.action(&asked.set, action);
    let statuses = || match declared.map(|one| &one.sources) {
        Some(Sources::Statuses(statuses) | Sources::Opening(statuses)) => statuses.clone(),
        Some(Sources::Absent | Sources::Imported) | None => Vec::new(),
    };
    let on_policy = |who| {
        let move_of_it = Asked::Move { action: action.clone() };
        by_policy(said, who, move_of_it, &asked.record, &asked.principal)
    };
    let may_not_make_it = said.is_some_and(|said| *said != DecidedBy::Permit);
    if tells_of_the_record(reason) && may_not_make_it {
        return Some(on_policy(who_it_lets_through(app, |what| {
            permits_this_move(what, (&asked.set, action))
        })));
    }
    let effect = |effect: &Name| RefusedBy::Effect {
        action: action.clone(),
        effect: effect.clone(),
    };
    let sources = || RefusedBy::Sources { action: action.clone() };
    Some(match reason {
        // Neither of these refused anything: a task goes on from the one, and the other says to retry.
        RefusedFor::EngineError { .. } | RefusedFor::NeedsClaims { .. } | RefusedFor::DispatchTransient => return None,
        // Nothing of the request or the record lets it through, but the platform's serve of the app (S-EVOLVE-15).
        RefusedFor::AppHeld => return None,
        RefusedFor::KeyHeld { key, by } => TypedRefusal::of_key_held(key, by.as_ref()),
        RefusedFor::PolicyRefused if said == Some(&DecidedBy::Permit) => {
            on_policy(who_may_read_its_guard(app, declared))
        }
        RefusedFor::PolicyRefused => on_policy(who_it_lets_through(app, |what| {
            permits_this_move(what, (&asked.set, action))
        })),
        RefusedFor::UndeclaredAction => by_a_declaration(
            RefusedBy::Undeclared { action: action.clone() },
            WouldLetThrough::Nothing,
        ),
        RefusedFor::InvalidId => by_a_declaration(RefusedBy::Request, WouldLetThrough::Nothing),
        RefusedFor::BadInput { .. } => match input {
            Some(input) => of_input(action, input),
            None => by_a_declaration(RefusedBy::Request, WouldLetThrough::InputItsSchemaTakes),
        },
        RefusedFor::RecordExists => by_a_declaration(sources(), WouldLetThrough::AnAbsentRecord),
        RefusedFor::NoSuchRecord => by_a_declaration(sources(), WouldLetThrough::ARecordThatExists),
        RefusedFor::WrongStatus => by_a_declaration(sources(), WouldLetThrough::Statuses { statuses: statuses() }),
        RefusedFor::Guard { sentence } => {
            let links = declared.into_iter().flat_map(|one| &one.guard);
            let link = links.into_iter().find(|link| link.sentence == *sentence);
            by_a_declaration(
                RefusedBy::Guard {
                    action: action.clone(),
                    sentence: sentence.clone(),
                    printed: link.map(|link| printed(&link.condition)).unwrap_or_default(),
                },
                WouldLetThrough::AnotherState,
            )
        }
        RefusedFor::NoSuchChild { record } | RefusedFor::ChildExists { record } => {
            by_a_declaration(effect(record), WouldLetThrough::AnotherState)
        }
        // No state of this record lets a child under another record's id be made here: only another request would.
        RefusedFor::ChildOfAnother { record } => by_a_declaration(effect(record), WouldLetThrough::Nothing),
        RefusedFor::EffectCannotApply { effect: named } => {
            by_a_declaration(effect(named), WouldLetThrough::AnotherState)
        }
        RefusedFor::RuleBroken { rule, sentence } => by_a_declaration(
            RefusedBy::Rule {
                rule: rule.clone(),
                sentence: sentence.clone(),
            },
            WouldLetThrough::AnotherState,
        ),
        RefusedFor::RuleUnreadable { rule, .. } => {
            let declared_rule = app.rules.iter().find(|one| one.name == *rule);
            by_a_declaration(
                RefusedBy::Rule {
                    rule: rule.clone(),
                    sentence: declared_rule.map_or_else(|| Sentence(String::new().into()), |one| one.sentence.clone()),
                },
                WouldLetThrough::Nothing,
            )
        }
        RefusedFor::CouldNotRun { .. } => by_a_declaration(
            RefusedBy::CouldNotRun { action: action.clone() },
            WouldLetThrough::Nothing,
        ),
        RefusedFor::NoKey => by_a_declaration(RefusedBy::Request, WouldLetThrough::AKey),
        RefusedFor::KeyConflict => by_a_declaration(RefusedBy::Request, WouldLetThrough::AnotherKey),
        RefusedFor::RecordMoved => by_a_declaration(RefusedBy::Request, WouldLetThrough::TheRecordAsItStands),
    })
}

/// What the caller of this refused read reads. A refused read is no ask: filing a decision on it is the caller's to do.
pub(crate) fn of_read(
    app: &App,
    record: &Name,
    id: &OpaqueId,
    caller: &Principal,
    said: Option<&DecidedBy>,
) -> TypedRefusal {
    let who = who_it_lets_through(app, |what| permits_this_read(what, record));
    let read_of_it = Asked::Read { record: record.clone() };
    by_policy(said, who, read_of_it, id, caller)
}
