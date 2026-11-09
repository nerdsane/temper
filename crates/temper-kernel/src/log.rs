//! An actor's log as rows (S-LOG-01): one row per commit, at its position, under one prefix, and the
//! byte form a value takes in a row or a request, built from the IR's encoding of bytes and numbers.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::policy::{Grantable, GroupRef, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Bytes, DepthLeft, RECURSION};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Value};
use temper_step::Planned;

use crate::{MachineError, Row, Txn};

/// The version of the log's one schema (S-LOG-04), the first thing in every commit row. A row of any other
/// version is refused, never read as this one. Every actor's log holds this form, a kernel-run actor's and a
/// platform log's too, and what else a change needs goes in it, so there is never a second format to replay.
pub const LOG_SCHEMA_VERSION: &[u8] = b"1";

/// Every commit row's key starts with this, and sorts by position after it. It is not `log/`, since
/// the pinned runtime's replay, which the simulator reads a stored file with, takes a row under `log/`
/// for its own test actor's.
pub const LOG_PREFIX: &[u8] = b"commit/";

/// Every row of the dedup index starts with this: its rows are the log's, each holding its commit's entry.
pub const DEDUP_PREFIX: &[u8] = LOG_PREFIX;

/// The key of the commit row at this position of the actor's log.
pub fn log_key(position: u64) -> Vec<u8> {
    format!("commit/{position:020}").into_bytes()
}

/// Every commit row of this actor's log, in position order, as this transaction sees them.
pub(crate) fn commit_rows(txn: &mut impl Txn) -> Result<Vec<Row>, MachineError> {
    txn.list(LOG_PREFIX, b"", usize::MAX)
}

/// The commit rows of this actor's log from this position to its end, in position order.
pub(crate) fn commit_rows_from(position: u64, txn: &mut impl Txn) -> Result<Vec<Row>, MachineError> {
    txn.list(LOG_PREFIX, &log_key(position), usize::MAX)
}

impl From<InputError> for MachineError {
    fn from(why: InputError) -> Self {
        Self(format!("{why:?}"))
    }
}

const fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

pub(crate) fn put_bytes(bytes: &[u8], out: &mut Vec<u8>) {
    bytes.to_vec().encode(out);
}

/// What a commit row starts with.
pub(crate) fn put_schema_version(out: &mut Vec<u8>) {
    put_bytes(LOG_SCHEMA_VERSION, out);
}

pub(crate) fn put_text(text: &str, out: &mut Vec<u8>) {
    put_bytes(text.as_bytes(), out);
}

pub(crate) fn put_count(count: usize, out: &mut Vec<u8>) {
    u64::try_from(count).unwrap_or(u64::MAX).encode(out);
}

/// A position of a log, if there is one to name.
pub(crate) fn put_position(position: Option<u64>, out: &mut Vec<u8>) {
    match position {
        Some(position) => {
            out.push(1);
            position.encode(out);
        }
        None => out.push(0),
    }
}

pub(crate) fn read_position(reader: &mut Reader<'_>) -> Result<Option<u64>, InputError> {
    if reader.present()? {
        Ok(Some(reader.number()?))
    } else {
        Ok(None)
    }
}

fn caller_kind_tag(kind: CallerKind) -> u8 {
    match kind {
        CallerKind::Person => b'p',
        CallerKind::AgentForPerson => b'g',
        CallerKind::App => b'a',
        CallerKind::Platform => b'f',
        CallerKind::Anonymous => b'n',
    }
}

/// Appends one value's form: a letter for its kind, then what it holds.
fn put_value(value: &Value, depth: DepthLeft, out: &mut Vec<u8>) -> Result<(), InputError> {
    let below = depth.deeper()?;
    match value {
        Value::Bool(held) => {
            out.extend([b'b', u8::from(*held)]);
        }
        Value::Int(number) => {
            out.push(b'i');
            put_bytes(&number.to_store_bytes(), out);
        }
        Value::Text(text) => {
            out.push(b't');
            put_text(text, out);
        }
        Value::Time(Time(number)) => {
            out.push(b'T');
            put_bytes(&number.to_store_bytes(), out);
        }
        Value::Milliseconds(number) => {
            out.push(b'm');
            put_bytes(&number.to_store_bytes(), out);
        }
        Value::Blob(blob) => {
            out.push(b'B');
            put_bytes(&blob.hash, out);
            blob.size.0.encode(out);
        }
        Value::Record(fields) => {
            out.push(b'r');
            put_count(fields.len(), out);
            for (name, field) in fields {
                put_text(name.as_str(), out);
                put_value(field, below.child(), out)?;
            }
        }
        Value::List(items) => {
            out.push(b'l');
            put_count(items.len(), out);
            for item in items {
                put_value(item, below.child(), out)?;
            }
        }
        Value::Set(items) => {
            out.push(b's');
            put_count(items.len(), out);
            for item in items {
                put_value(item, below.child(), out)?;
            }
        }
        Value::Map(entries) => {
            out.push(b'M');
            put_count(entries.len(), out);
            for (key, entry) in entries {
                put_value(key, below.child(), out)?;
                put_value(entry, below.child(), out)?;
            }
        }
        Value::Sum { variant, payload } => {
            out.push(b'S');
            put_text(variant.as_str(), out);
            match payload {
                Some(payload) => {
                    out.push(1);
                    put_value(payload, below.child(), out)?;
                }
                None => out.push(0),
            }
        }
        Value::Id { record, id } => {
            out.push(b'I');
            put_text(record.as_str(), out);
            put_text(id.as_str(), out);
        }
        Value::ForeignId { alias, id } => {
            out.push(b'F');
            put_text(alias.as_str(), out);
            put_text(id.as_str(), out);
        }
        Value::User(id) => {
            out.push(b'U');
            put_text(id.as_str(), out);
        }
        Value::Principal(principal) => match (principal.agent_kind(), principal.acting_for()) {
            // An agent of a kind has a letter of its own, so every other principal's form stays as it was.
            (Some(kind), Some(person)) => {
                out.push(b'A');
                put_text(principal.id().as_str(), out);
                put_text(person.as_str(), out);
                put_text(kind.as_str(), out);
            }
            (_, acting_for) => {
                out.push(b'P');
                out.push(caller_kind_tag(principal.kind()));
                put_text(principal.id().as_str(), out);
                match acting_for {
                    Some(person) => {
                        out.push(1);
                        put_text(person.as_str(), out);
                    }
                    None => out.push(0),
                }
            }
        },
    }
    Ok(())
}

/// A row or a request being read, front to back.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) const fn over(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    /// Refuses what is left over, so one row or request has one form.
    pub(crate) fn finished(&self) -> Result<(), InputError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(malformed("the end of a stored form"))
        }
    }

    /// Reads what [`put_schema_version`] writes, and refuses any other version. The version is held only there:
    /// the row must start with what it writes, and the length that goes first keeps a longer version out.
    pub(crate) fn schema_version(&mut self) -> Result<(), InputError> {
        let mut ours = Vec::new();
        put_schema_version(&mut ours);
        if self.bytes.get(self.at..).is_some_and(|rest| rest.starts_with(&ours)) {
            self.at = self.at.saturating_add(ours.len());
            Ok(())
        } else {
            Err(malformed("a commit row's schema version"))
        }
    }

    fn take<T: Canonical>(&mut self) -> Result<T, InputError> {
        let (found, next) = T::decode(self.bytes, self.at)?;
        self.at = next;
        Ok(found)
    }

    pub(crate) fn byte(&mut self) -> Result<u8, InputError> {
        self.take()
    }

    pub(crate) fn number(&mut self) -> Result<u64, InputError> {
        self.take()
    }

    pub(crate) fn bytes(&mut self) -> Result<Vec<u8>, InputError> {
        self.take()
    }

    pub(crate) fn text(&mut self) -> Result<String, InputError> {
        String::from_utf8(self.take()?).map_err(|_| malformed("stored text"))
    }

    pub(crate) fn name(&mut self) -> Result<Name, InputError> {
        Name::parse(&self.text()?)
    }

    pub(crate) fn id(&mut self) -> Result<OpaqueId, InputError> {
        Ok(OpaqueId::new(self.text()?))
    }

    fn int(&mut self) -> Result<Int, InputError> {
        Int::from_store_bytes(&self.take::<Vec<u8>>()?)
    }

    pub(crate) fn present(&mut self) -> Result<bool, InputError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed("a stored yes or no")),
        }
    }

    fn caller_kind(&mut self) -> Result<CallerKind, InputError> {
        match self.byte()? {
            b'p' => Ok(CallerKind::Person),
            b'g' => Ok(CallerKind::AgentForPerson),
            b'a' => Ok(CallerKind::App),
            b'f' => Ok(CallerKind::Platform),
            b'n' => Ok(CallerKind::Anonymous),
            _ => Err(malformed("a stored caller kind")),
        }
    }

    /// Reads the form [`put_value`] writes.
    fn value(&mut self, depth: DepthLeft) -> Result<Value, InputError> {
        let below = depth.deeper()?;
        Ok(match self.byte()? {
            b'b' => Value::Bool(self.present()?),
            b'i' => Value::Int(self.int()?),
            b't' => Value::Text(self.text()?),
            b'T' => Value::Time(Time(self.int()?)),
            b'm' => Value::Milliseconds(self.int()?),
            b'B' => Value::Blob(Blob {
                hash: self.take()?,
                size: Bytes(self.number()?),
            }),
            b'r' => {
                let mut fields = BTreeMap::new();
                for _ in 0..self.number()? {
                    let name = self.name()?;
                    fields.insert(name, self.value(below.child())?);
                }
                Value::Record(fields)
            }
            b'l' => {
                let mut items = Vec::new();
                for _ in 0..self.number()? {
                    items.push(self.value(below.child())?);
                }
                Value::List(items)
            }
            b's' => {
                let mut items = BTreeSet::new();
                for _ in 0..self.number()? {
                    items.insert(self.value(below.child())?);
                }
                Value::Set(items)
            }
            b'M' => {
                let mut entries = BTreeMap::new();
                for _ in 0..self.number()? {
                    let key = self.value(below.child())?;
                    entries.insert(key, self.value(below.child())?);
                }
                Value::Map(entries)
            }
            b'S' => {
                let variant = self.name()?;
                let payload = if self.present()? {
                    Some(Box::new(self.value(below.child())?))
                } else {
                    None
                };
                Value::Sum { variant, payload }
            }
            b'I' => Value::Id {
                record: self.name()?,
                id: self.id()?,
            },
            b'F' => Value::ForeignId {
                alias: self.name()?,
                id: self.id()?,
            },
            b'U' => Value::User(self.id()?),
            b'P' => {
                let kind = self.caller_kind()?;
                let id = self.id()?;
                let acting_for = if self.present()? { Some(self.id()?) } else { None };
                Value::Principal(Principal::verified(kind, id, acting_for))
            }
            b'A' => {
                let id = self.id()?;
                let person = self.id()?;
                Value::Principal(Principal::verified_agent(id, person, Some(self.name()?)))
            }
            _ => return Err(malformed("a stored value's kind")),
        })
    }
}

/// One value's form, as a whole row's or a request's fields use it.
pub(crate) fn write_value(value: &Value, out: &mut Vec<u8>) -> Result<(), InputError> {
    put_value(value, DepthLeft::of(RECURSION), out)
}

/// The value at the reader, read from the top of the depth limit.
pub(crate) fn read_value(reader: &mut Reader<'_>) -> Result<Value, InputError> {
    reader.value(DepthLeft::of(RECURSION))
}

/// A value that may be missing: a yes or no, then the value.
pub(crate) fn write_optional(value: Option<&Value>, out: &mut Vec<u8>) -> Result<(), InputError> {
    match value {
        Some(value) => {
            out.push(1);
            write_value(value, out)
        }
        None => {
            out.push(0);
            Ok(())
        }
    }
}

/// Reads the form [`write_optional`] writes.
pub(crate) fn read_optional(reader: &mut Reader<'_>) -> Result<Option<Value>, InputError> {
    if reader.present()? {
        read_value(reader).map(Some)
    } else {
        Ok(None)
    }
}

/// One follow-on's form, as a commit keeps it: a letter for its kind, then what it holds. A map of names
/// to values goes as a record, and a follow-on's four outcome paths each as a name or none.
pub(crate) fn write_follow_on(follow_on: &Planned<Value>, out: &mut Vec<u8>) -> Result<(), InputError> {
    let fields = |input: &BTreeMap<Name, Value>, out: &mut Vec<u8>| write_value(&Value::Record(input.clone()), out);
    let paths = |paths: &OutcomePaths, out: &mut Vec<u8>| {
        for path in [&paths.applied, &paths.failed, &paths.unknown, &paths.refused] {
            match path {
                Some(name) => {
                    out.push(1);
                    put_text(name.as_str(), out);
                }
                None => out.push(0),
            }
        }
    };
    match follow_on {
        Planned::Intent { action, on, input } => {
            out.push(b'i');
            put_text(action.as_str(), out);
            match on {
                Some((record, id)) => {
                    out.push(1);
                    put_text(record.as_str(), out);
                    write_value(id, out)?;
                }
                None => out.push(0),
            }
            fields(input, out)?;
        }
        Planned::Message {
            action,
            to,
            input,
            paths: outcomes,
        } => {
            out.push(b'm');
            put_text(action.as_str(), out);
            write_value(to, out)?;
            fields(input, out)?;
            paths(outcomes, out);
        }
        Planned::ToOtherApp {
            alias,
            action,
            foreign_id,
            input,
            paths: outcomes,
        } => {
            out.push(b'o');
            put_text(alias.as_str(), out);
            put_text(action.as_str(), out);
            write_optional(foreign_id.as_ref(), out)?;
            fields(input, out)?;
            paths(outcomes, out);
        }
        Planned::ArmTimer { timer, at, input } => {
            out.push(b'a');
            put_text(timer.as_str(), out);
            write_value(at, out)?;
            fields(input, out)?;
        }
        Planned::CancelTimer { timer } => {
            out.push(b'c');
            put_text(timer.as_str(), out);
        }
        Planned::OutsideCall {
            destination,
            request,
            paths: outcomes,
        } => {
            out.push(b'x');
            put_text(destination.as_str(), out);
            write_value(request, out)?;
            paths(outcomes, out);
        }
        Planned::ModuleCall {
            module,
            input,
            paths: outcomes,
        } => {
            out.push(b'f');
            put_text(module.as_str(), out);
            write_value(input, out)?;
            paths(outcomes, out);
        }
        Planned::Grant {
            gives,
            holder,
            what,
            scope,
            expiry,
            budget,
            paths: outcomes,
        } => {
            out.extend([b'g', u8::from(*gives)]);
            write_value(holder, out)?;
            match what {
                Grantable::Group(GroupRef(group)) => {
                    out.push(b'g');
                    put_text(group.as_str(), out);
                }
                Grantable::Role(RoleRef(role)) => {
                    out.push(b'r');
                    put_text(role.as_str(), out);
                }
                Grantable::ConsequenceClass(class) => {
                    out.push(b'c');
                    put_text(class.as_str(), out);
                }
                Grantable::KeyUse { module, destination } => {
                    out.push(b'k');
                    put_text(module.as_str(), out);
                    put_text(destination.as_str(), out);
                }
                Grantable::Ownership => out.push(b'o'),
                Grantable::Approver => out.push(b'a'),
            }
            write_optional(scope.as_ref(), out)?;
            write_optional(expiry.as_ref(), out)?;
            write_optional(budget.as_ref(), out)?;
            paths(outcomes, out);
        }
    }
    Ok(())
}

/// Reads the form [`write_follow_on`] writes.
pub(crate) fn read_follow_on(reader: &mut Reader<'_>) -> Result<Planned<Value>, InputError> {
    let fields = |reader: &mut Reader<'_>| {
        let Value::Record(fields) = read_value(reader)? else {
            return Err(malformed("a follow-on's input"));
        };
        Ok(fields)
    };
    let paths = |reader: &mut Reader<'_>| {
        let mut path = || -> Result<Option<Name>, InputError> {
            if reader.present()? {
                reader.name().map(Some)
            } else {
                Ok(None)
            }
        };
        Ok::<_, InputError>(OutcomePaths {
            applied: path()?,
            failed: path()?,
            unknown: path()?,
            refused: path()?,
        })
    };
    Ok(match reader.byte()? {
        b'i' => Planned::Intent {
            action: reader.name()?,
            on: if reader.present()? {
                Some((reader.name()?, read_value(reader)?))
            } else {
                None
            },
            input: fields(reader)?,
        },
        b'm' => Planned::Message {
            action: reader.name()?,
            to: read_value(reader)?,
            input: fields(reader)?,
            paths: paths(reader)?,
        },
        b'o' => Planned::ToOtherApp {
            alias: reader.name()?,
            action: reader.name()?,
            foreign_id: read_optional(reader)?,
            input: fields(reader)?,
            paths: paths(reader)?,
        },
        b'a' => Planned::ArmTimer {
            timer: reader.name()?,
            at: read_value(reader)?,
            input: fields(reader)?,
        },
        b'c' => Planned::CancelTimer { timer: reader.name()? },
        b'x' => Planned::OutsideCall {
            destination: reader.name()?,
            request: read_value(reader)?,
            paths: paths(reader)?,
        },
        b'f' => Planned::ModuleCall {
            module: reader.name()?,
            input: read_value(reader)?,
            paths: paths(reader)?,
        },
        b'g' => Planned::Grant {
            gives: reader.present()?,
            holder: read_value(reader)?,
            what: match reader.byte()? {
                b'g' => Grantable::Group(GroupRef(reader.name()?)),
                b'r' => Grantable::Role(RoleRef(reader.name()?)),
                b'c' => Grantable::ConsequenceClass(reader.name()?),
                b'k' => Grantable::KeyUse {
                    module: reader.name()?,
                    destination: reader.name()?,
                },
                b'o' => Grantable::Ownership,
                b'a' => Grantable::Approver,
                _ => return Err(malformed("what a grant gives")),
            },
            scope: read_optional(reader)?,
            expiry: read_optional(reader)?,
            budget: read_optional(reader)?,
            paths: paths(reader)?,
        },
        _ => return Err(malformed("a follow-on's kind")),
    })
}
