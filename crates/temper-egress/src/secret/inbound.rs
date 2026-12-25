//! The inbound check's crossing: where a credential a caller presents becomes a [`Secret`], and where an inbound
//! route's keys are handed ONLY to its sealed verifying module (S-DOOR-05, S-DOOR-09, decision 224).

use temper_ir::limits::{HOOK_FRESHNESS, Milliseconds};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Int, Name, Text, Time, Value};
use temper_wasm::Verifier;

use super::Secret;

/// What one delivery to an inbound route gives its verifying module: its HTTP method, path, headers, body, the
/// route's plain parameters, and the node's current time in milliseconds since the Unix epoch (S-DOOR-05).
pub struct Delivery<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub headers: &'a [(String, String)],
    pub body: &'a [u8],
    pub params: &'a SortedMap<Name, Text>,
    pub now_ms: u64,
}

/// Whether this delivery verifies under its route's sealed verifying module and present keys (S-DOOR-05, decision 224).
/// Any failure (missing key, trap, limit, bad shape, `Refused`, stale `VerifiedAt`) returns `false` with zero detail.
pub fn verifies(verifier: &Verifier, keys: &[&Secret], delivery: &Delivery<'_>) -> bool {
    let Some(input) = input_value(keys, delivery) else {
        return false;
    };
    let Some(Value::Sum { variant, payload }) = verifier.verify(&input) else {
        return false;
    };
    match (variant.as_str(), payload) {
        ("Verified", None) => true,
        ("VerifiedAt", Some(boxed)) => {
            if let Value::Time(Time(at)) = boxed.as_ref() {
                at.small().and_then(|ms| u64::try_from(ms).ok()).is_some_and(|at_ms| {
                    HOOK_FRESHNESS
                        .within(Milliseconds(delivery.now_ms.abs_diff(at_ms)))
                        .is_ok()
                })
            } else {
                false
            }
        }
        _ => false,
    }
}

/// The input record a verifying module reads (`temper_ir::kinds::module::verifying_input`).
fn input_value(keys: &[&Secret], delivery: &Delivery<'_>) -> Option<Value> {
    let mut params = SortedMap::default();
    for (name, value) in delivery.params.iter() {
        params.insert(Value::Text(name.as_str().into()), Value::Text(value.clone()));
    }
    let mut secrets = SortedMap::default();
    for key in keys {
        secrets.insert(
            Value::Text(key.handle().as_str().into()),
            Value::Bytes(key.open().to_vec()),
        );
    }
    let mut headers = Vec::new();
    for (name, value) in delivery.headers {
        headers.push(record(vec![
            ("name", Value::Text(name.as_str().into())),
            ("value", Value::Text(value.as_str().into())),
        ])?);
    }
    let request = record(vec![
        ("method", Value::Text(delivery.method.into())),
        ("path", Value::Text(delivery.path.into())),
        ("headers", Value::List(headers)),
        ("body", Value::Bytes(delivery.body.to_vec())),
    ])?;
    record(vec![
        ("request", request),
        ("params", Value::Map(params)),
        ("secrets", Value::Map(secrets)),
        ("now", Value::Time(Time(Int::from_i128(i128::from(delivery.now_ms))))),
    ])
}

/// A record of these fields.
fn record(fields: Vec<(&str, Value)>) -> Option<Value> {
    let mut made = SortedMap::default();
    for (name, value) in fields {
        made.insert(Name::parse(name).ok()?, value);
    }
    Some(Value::Record(made))
}

/// What a caller presented, read off its request, under the handle of the key it is checked against.
pub fn presented(handle: Name, bytes: Vec<u8>) -> Secret {
    Secret::create(handle, bytes)
}

/// Is what the caller presented what is kept? The time this takes does not depend on where they differ.
pub fn matches(presented: &Secret, kept: &Secret) -> bool {
    same(presented.open(), kept.open())
}

/// Are these the same bytes? The time this takes does not depend on where they differ.
fn same(presented: &[u8], kept: &[u8]) -> bool {
    let differences = presented
        .iter()
        .zip(kept)
        .fold(0, |seen, (one, other)| seen | (one ^ other));
    presented.len() == kept.len() && differences == 0
}
