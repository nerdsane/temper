//! An actor's log as rows (S-LOG-01): one row per commit, at its position, under one prefix. A value in a row
//! or a request is in the IR's one encoding, written by its own encoder and read back by its own decoder
//! (S-IR-03, S-IR-05), so what the store holds has no second form. What only the kernel keeps around those
//! values, a commit's kinds and tags, is built from the IR's bytes and numbers.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::{Canonical, read_back, write_u64};
use temper_ir::errors::InputError;
use temper_ir::json::Json;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::policy::{Grantable, GroupRef, RoleRef};
use temper_ir::limits::{DepthLeft, FORM_DEPTH, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Text, Value};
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

impl From<InputError> for MachineError {
    fn from(why: InputError) -> Self {
        Self(format!("{why:?}"))
    }
}

const fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

/// Appends a value's one form, by its own encoder, or refuses what does not read back as a value.
pub(crate) fn write<T: Canonical>(value: &T, out: &mut Vec<u8>) -> Result<(), InputError> {
    let from = out.len();
    value.encode(out, DepthLeft::of(FORM_DEPTH))?;
    read_back::<T>(out, from, DepthLeft::of(FORM_DEPTH))
}

pub(crate) fn put_bytes(bytes: &[u8], out: &mut Vec<u8>) -> Result<(), InputError> {
    write(&bytes.to_vec(), out)
}

/// What goes into a digest, framed by its count so that two parts can't read as one. A digest is never read back.
pub(crate) fn feed(bytes: &[u8], fed: &mut Vec<u8>) {
    write_u64(u64::try_from(bytes.len()).unwrap_or(u64::MAX), fed);
    fed.extend_from_slice(bytes);
}

/// What a commit row starts with.
pub(crate) fn put_schema_version(out: &mut Vec<u8>) -> Result<(), InputError> {
    put_bytes(LOG_SCHEMA_VERSION, out)
}

pub(crate) fn put_text(text: &str, out: &mut Vec<u8>) -> Result<(), InputError> {
    write(&Text::new(text), out)
}

pub(crate) fn put_count(count: usize, out: &mut Vec<u8>) {
    write_u64(u64::try_from(count).unwrap_or(u64::MAX), out);
}

/// A position of a log, if there is one to name.
pub(crate) fn put_position(position: Option<u64>, out: &mut Vec<u8>) {
    match position {
        Some(position) => {
            out.push(1);
            write_u64(position, out);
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

/// Appends a JSON value's form, as a caller's body said it and in no type: a letter for its kind, then what it holds. An
/// object's keys go in one order however they came, so two bodies that say one thing have one form. No row holds this:
/// what a commit keeps is what a type read from it, in the IR's one encoding.
fn put_json(json: &Json, depth: DepthLeft, out: &mut Vec<u8>) -> Result<(), InputError> {
    let below = depth.deeper()?;
    match json {
        Json::Null => out.push(b'n'),
        Json::Bool(held) => out.extend([b'b', u8::from(*held)]),
        Json::Number(number) => {
            out.push(b'i');
            put_text(&number.to_decimal(), out)?;
        }
        Json::Text(text) => {
            out.push(b't');
            put_text(text, out)?;
        }
        Json::Array(items) => {
            out.push(b'a');
            put_count(items.len(), out);
            for item in items {
                put_json(item, below.child(), out)?;
            }
        }
        Json::Object(fields) => {
            let mut ordered: Vec<&(String, Json)> = fields.iter().collect();
            ordered.sort_by(|one, two| one.0.cmp(&two.0));
            out.push(b'o');
            put_count(ordered.len(), out);
            for (key, value) in ordered {
                put_text(key, out)?;
                put_json(value, below.child(), out)?;
            }
        }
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
        put_schema_version(&mut ours)?;
        if self.bytes.get(self.at..).is_some_and(|rest| rest.starts_with(&ours)) {
            self.at = self.at.saturating_add(ours.len());
            Ok(())
        } else {
            Err(malformed("a commit row's schema version"))
        }
    }

    /// The value whose form comes next, by its own decoder, or the refusal of any other bytes.
    pub(crate) fn read<T: Canonical>(&mut self) -> Result<T, InputError> {
        let (found, next) = T::decode(self.bytes, self.at, DepthLeft::of(FORM_DEPTH))?;
        self.at = next;
        Ok(found)
    }

    pub(crate) fn byte(&mut self) -> Result<u8, InputError> {
        self.read()
    }

    pub(crate) fn number(&mut self) -> Result<u64, InputError> {
        self.read()
    }

    pub(crate) fn bytes(&mut self) -> Result<Vec<u8>, InputError> {
        self.read()
    }

    pub(crate) fn text(&mut self) -> Result<String, InputError> {
        Ok(String::from(self.read::<Text>()?.as_str()))
    }

    pub(crate) fn name(&mut self) -> Result<Name, InputError> {
        self.read()
    }

    pub(crate) fn id(&mut self) -> Result<OpaqueId, InputError> {
        self.read()
    }

    /// Reads the form [`put_json`] writes.
    fn json(&mut self, depth: DepthLeft) -> Result<Json, InputError> {
        let below = depth.deeper()?;
        Ok(match self.byte()? {
            b'n' => Json::Null,
            b'b' => Json::Bool(self.present()?),
            b'i' => Json::Number(Int::from_decimal(&self.text()?)?),
            b't' => Json::Text(self.text()?),
            b'a' => {
                let mut items = Vec::new();
                for _ in 0..self.number()? {
                    items.push(self.json(below.child())?);
                }
                Json::Array(items)
            }
            b'o' => {
                let mut fields = Vec::new();
                for _ in 0..self.number()? {
                    let key = self.text()?;
                    fields.push((key, self.json(below.child())?));
                }
                Json::Object(fields)
            }
            _ => return Err(malformed("a stored JSON value")),
        })
    }

    pub(crate) fn present(&mut self) -> Result<bool, InputError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed("a stored yes or no")),
        }
    }
}

/// One value's form, as a whole row's or a request's fields use it.
pub(crate) fn write_value(value: &Value, out: &mut Vec<u8>) -> Result<(), InputError> {
    write(value, out)
}

/// The value at the reader, read from the top of the depth limit.
pub(crate) fn write_json(json: &Json, out: &mut Vec<u8>) -> Result<(), InputError> {
    put_json(json, DepthLeft::of(RECURSION), out)
}

pub(crate) fn read_json(reader: &mut Reader<'_>) -> Result<Json, InputError> {
    reader.json(DepthLeft::of(RECURSION))
}

pub(crate) fn read_value(reader: &mut Reader<'_>) -> Result<Value, InputError> {
    reader.read()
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
    let fields =
        |input: &BTreeMap<Name, Value>, out: &mut Vec<u8>| write_value(&Value::Record(input.clone().into()), out);
    let paths = |paths: &OutcomePaths, out: &mut Vec<u8>| -> Result<(), InputError> {
        for path in [&paths.applied, &paths.failed, &paths.unknown, &paths.refused] {
            match path {
                Some(name) => {
                    out.push(1);
                    write(name, out)?;
                }
                None => out.push(0),
            }
        }
        Ok(())
    };
    match follow_on {
        Planned::Intent { action, on, input } => {
            out.push(b'i');
            write(action, out)?;
            match on {
                Some((record, id)) => {
                    out.push(1);
                    write(record, out)?;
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
            write(action, out)?;
            write_value(to, out)?;
            fields(input, out)?;
            paths(outcomes, out)?;
        }
        Planned::ToOtherApp {
            alias,
            action,
            foreign_id,
            input,
            paths: outcomes,
        } => {
            out.push(b'o');
            write(alias, out)?;
            write(action, out)?;
            write_optional(foreign_id.as_ref(), out)?;
            fields(input, out)?;
            paths(outcomes, out)?;
        }
        Planned::ArmTimer { timer, at, input } => {
            out.push(b'a');
            write(timer, out)?;
            write_value(at, out)?;
            fields(input, out)?;
        }
        Planned::CancelTimer { timer } => {
            out.push(b'c');
            write(timer, out)?;
        }
        Planned::OutsideCall {
            destination,
            request,
            paths: outcomes,
        } => {
            out.push(b'x');
            write(destination, out)?;
            write_value(request, out)?;
            paths(outcomes, out)?;
        }
        Planned::ModuleCall {
            module,
            input,
            paths: outcomes,
        } => {
            out.push(b'f');
            write(module, out)?;
            write_value(input, out)?;
            paths(outcomes, out)?;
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
                    write(group, out)?;
                }
                Grantable::Role(RoleRef(role)) => {
                    out.push(b'r');
                    write(role, out)?;
                }
                Grantable::ConsequenceClass(class) => {
                    out.push(b'c');
                    write(class, out)?;
                }
                Grantable::KeyUse { module, destination } => {
                    out.push(b'k');
                    write(module, out)?;
                    write(destination, out)?;
                }
                Grantable::Ownership => out.push(b'o'),
                Grantable::Approver => out.push(b'a'),
            }
            write_optional(scope.as_ref(), out)?;
            write_optional(expiry.as_ref(), out)?;
            write_optional(budget.as_ref(), out)?;
            paths(outcomes, out)?;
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
        Ok(fields.into_entries().into_iter().collect())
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
