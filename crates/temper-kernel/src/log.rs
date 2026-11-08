//! An actor's log as rows (S-LOG-01): one row per commit, at its position, under one prefix, and the
//! byte form a value takes in a row or a request, built from the IR's encoding of bytes and numbers.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Bytes, DepthLeft, RECURSION};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Value};

use crate::MachineError;

/// The version of the log's one schema (S-LOG-04), the first thing in every commit row. A row of any other
/// version is refused, never read as this one. Every actor's log holds this form, a kernel-run actor's and a
/// platform log's too, and what else a change needs goes in it, so there is never a second format to replay.
pub const LOG_SCHEMA_VERSION: &[u8] = b"1";

/// Every commit row's key starts with this, and sorts by position after it. It is not `log/`, since
/// the pinned runtime's replay, which the simulator reads a stored file with, takes a row under `log/`
/// for its own test actor's.
pub const LOG_PREFIX: &[u8] = b"commit/";

/// The key of the commit row at this position of the actor's log.
pub fn log_key(position: u64) -> Vec<u8> {
    format!("commit/{position:020}").into_bytes()
}

impl From<InputError> for MachineError {
    fn from(why: InputError) -> Self {
        Self(format!("{why:?}"))
    }
}

const fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

fn put_bytes(bytes: &[u8], out: &mut Vec<u8>) {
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
        Value::Principal(principal) => {
            out.push(b'P');
            out.push(caller_kind_tag(principal.kind()));
            put_text(principal.id().as_str(), out);
            match principal.acting_for() {
                Some(person) => {
                    out.push(1);
                    put_text(person.as_str(), out);
                }
                None => out.push(0),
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

    /// Reads what [`put_schema_version`] writes, and refuses any other version.
    pub(crate) fn schema_version(&mut self) -> Result<(), InputError> {
        if self.take::<Vec<u8>>()? == LOG_SCHEMA_VERSION {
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

    fn present(&mut self) -> Result<bool, InputError> {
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
