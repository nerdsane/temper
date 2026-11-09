//! Each action's closed input schema (S-IR-06).
//!
//! An action's input is its own list of typed keys, apart from the record's fields, and nothing else
//! reaches the move. There is no lenient mode: a request with an undeclared key, a server-derived key
//! or a wrongly typed value is refused with a reason naming the key, and since `check_request` only
//! reads, that changes nothing. A field then changes only through an effect the action declares, which
//! may read this input. Server-derived and authority-bearing values come only from the verified
//! principal, the commit's time, the spec or stored bytes, which the kernel hands in beside the request.
//!
//! The API generated from the IR has this closed shape too, so the check is structural.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::errors::LimitReached;
use crate::kinds::principal::Principal;
use crate::limits::{DepthLeft, RECURSION};
use crate::values::{Blob, Name, Time, Type, Value};
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

/// The keys one action's input may hold, and no others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputSchema {
    pub keys: Vec<InputKey>,
}

/// One key of an action's input. A key of the library's optional type may be left out, meaning `None`,
/// and every other is required.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputKey {
    pub name: Name,
    pub ty: Type,
    pub source: InputSource,
}

/// Where a key's value comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputSource {
    /// The request's body gives it.
    Caller,
    /// The kernel gives it, and a request that names it is refused.
    Server(ServerSource),
}

/// What a server-derived value may come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSource {
    /// The verified principal.
    Principal,
    /// The person the verified principal acts for.
    ActingFor,
    /// The commit's time.
    CommitTime,
    /// A value the spec itself writes.
    Spec(Value),
    /// The hash and size the kernel computed from the bytes it stored.
    StoredBytes,
}

/*~ } ~*/
//@ } // verus!

impl ServerSource {
    /// The type this source's value has, or for the spec's value, the one its key must declare.
    pub fn gives(&self, expected: &Type) -> bool {
        match self {
            ServerSource::Principal => *expected == Type::Principal,
            ServerSource::ActingFor => *expected == Type::User,
            ServerSource::CommitTime => *expected == Type::Time,
            ServerSource::StoredBytes => *expected == Type::Blob,
            ServerSource::Spec(value) => value
                .conforms_to(expected, DepthLeft::of(RECURSION))
                .unwrap_or_default(),
        }
    }

    fn value(&self, server: &ServerValues) -> Option<Value> {
        match self {
            ServerSource::Principal => Some(Value::Principal(server.principal.clone())),
            ServerSource::ActingFor => server.principal.person().cloned().map(Value::User),
            ServerSource::CommitTime => Some(Value::Time(server.commit_time.clone())),
            ServerSource::Spec(value) => Some(value.clone()),
            ServerSource::StoredBytes => server.stored_bytes.clone().map(Value::Blob),
        }
    }
}

/*~ data { ~*/

/// What the kernel hands in beside a request, none of it from the request's body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerValues {
    pub principal: Principal,
    pub commit_time: Time,
    /// What the kernel computed from a file's bytes, on a blob field's upload route only.
    pub stored_bytes: Option<Blob>,
}

/// An input that passed its schema. Only `InputSchema::check_request` builds one, so a move can't read
/// a key its action does not declare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedInput {
    values: BTreeMap<Name, Value>,
}

/*~ } ~*/

impl CheckedInput {
    pub fn get(&self, key: &Name) -> Option<&Value> {
        self.values.get(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &Name> {
        self.values.keys()
    }
}

/*~ data { ~*/

/// A request refused by its schema, naming the key. The key is the caller's own text, so this shows it
/// back to that caller and nothing reads it as code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRefusal {
    pub key: String,
    pub reason: InputRefusalReason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputRefusalReason {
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
    /// This move has no value for a server-derived key, such as stored bytes off the upload route.
    NoServerValue,
    /// Its value is nested past the limit.
    Limit(LimitReached),
}

/*~ } ~*/

fn refuse<T>(key: &str, reason: InputRefusalReason) -> Result<T, InputRefusal> {
    Err(InputRefusal {
        key: key.to_string(),
        reason,
    })
}

fn conforms(key: &str, value: &Value, expected: &Type) -> Result<(), InputRefusal> {
    match value.conforms_to(expected, DepthLeft::of(RECURSION)) {
        Ok(true) => Ok(()),
        Ok(false) => refuse(key, InputRefusalReason::WrongType),
        Err(reached) => refuse(key, InputRefusalReason::Limit(reached)),
    }
}

impl InputSchema {
    pub fn key(&self, name: &Name) -> Option<&InputKey> {
        self.keys.iter().find(|key| key.name == *name)
    }

    /// Reads one request's keys against this schema, and refuses at the first that does not fit.
    pub fn check_request(
        &self,
        request: &[(String, Value)],
        server: &ServerValues,
    ) -> Result<CheckedInput, InputRefusal> {
        let mut values = BTreeMap::new();
        for (key, value) in request {
            let Some(declared) = self.keys.iter().find(|declared| declared.name.as_str() == key) else {
                return refuse(key, InputRefusalReason::Undeclared);
            };
            if matches!(declared.source, InputSource::Server(_)) {
                return refuse(key, InputRefusalReason::ServerDerived);
            }
            if values.contains_key(&declared.name) {
                return refuse(key, InputRefusalReason::Repeated);
            }
            conforms(key, value, &declared.ty)?;
            values.insert(declared.name.clone(), value.clone());
        }
        // What the caller left out comes first, and then what the kernel has no value for: keys are in the order
        // of their names, and which reason a request hears must not turn on how an app named them (C-05).
        for declared in &self.keys {
            if matches!(declared.source, InputSource::Caller) && !values.contains_key(&declared.name) {
                let Some(left_out) = declared.ty.left_out_value() else {
                    return refuse(declared.name.as_str(), InputRefusalReason::Missing);
                };
                values.insert(declared.name.clone(), left_out);
            }
        }
        for declared in &self.keys {
            if let InputSource::Server(source) = &declared.source {
                let key = declared.name.as_str();
                let Some(value) = source.value(server) else {
                    return refuse(key, InputRefusalReason::NoServerValue);
                };
                conforms(key, &value, &declared.ty)?;
                values.insert(declared.name.clone(), value);
            }
        }
        Ok(CheckedInput { values })
    }
}
