//! What the journal, telemetry and log writers take: typed views, in which a secret is its handle
//! (S-DOOR-09). The journal a move reaches is the commit line, whose typed record names a secret the same
//! way, by its handle.
//!
//! A writer takes a [`View`] and nothing else, so no text or bytes reach one. A view's words are written
//! in the code, and its fields are typed. This crate can't name the secret type, which sits above it in
//! `temper-egress`, so no field can hold one, and a secret shows up only as the name of its handle.
//! `checks/44-secret-type` holds the writers to this.

use alloc::vec::Vec;
use core::fmt;

use crate::encoding::{Canonical, write_u64};
use crate::hash::sha256;
use crate::limits::{DepthLeft, RECURSION};
use crate::values::{Name, OpaqueId};

/// What a field of a view shows. The list is closed, and none of it holds text or bytes from a run: a
/// new form is a new variant here that holds a `&Name`, a `&OpaqueId`, a `u64`, a `bool`, a `TraceId` or a `SpanId`,
/// and the check refuses any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown<'a> {
    /// A secret, by its handle.
    SecretHandle(&'a Name),
    /// A name the app or the kernel declares.
    Name(&'a Name),
    /// A record's id, as the name of its actor already holds it.
    Id(&'a OpaqueId),
    Number(u64),
    Flag(bool),
    Trace(TraceId),
    SpanId(SpanId),
}

/// A trace's id: the 16 bytes W3C Trace Context gives one, as one number. Its number is private, so one is made only
/// from a traceparent's own hex, which is the caller's to send, or drawn as a hash, and a secret, which no crate below
/// the authorizer can name, is neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceId(u128);

/// The id of one span of a trace, as OTLP names it: 8 bytes, made as a trace's id is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanId(u64);

impl TraceId {
    /// The trace and the caller's span a W3C traceparent names, `00-<32 hex>-<16 hex>-<2 hex>` in lower-case hex, if
    /// this is one whose ids are not all zeros, as Trace Context says a receiver reads it.
    #[must_use]
    pub fn of_traceparent(traceparent: &[u8]) -> Option<(Self, SpanId)> {
        let text = core::str::from_utf8(traceparent).ok()?;
        let mut parts = text.split('-');
        let (version, trace, part, flags) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        // Two lower-case hex digits for each byte of what they write, and nothing else, as a parse alone would let by.
        fn digits(text: &str, bytes: usize) -> Option<&str> {
            let lower_hex = |digit: u8| digit.is_ascii_hexdigit() && !digit.is_ascii_uppercase();
            Some(text).filter(|text| Some(text.len()) == bytes.checked_mul(2) && text.bytes().all(lower_hex))
        }
        if version != "00" || parts.next().is_some() || digits(flags, size_of::<u8>()).is_none() {
            return None;
        }
        let trace = u128::from_str_radix(digits(trace, size_of::<u128>())?, 16).ok()?;
        let part = u64::from_str_radix(digits(part, size_of::<u64>())?, 16).ok()?;
        (trace != 0 && part != 0).then_some((Self(trace), SpanId(part)))
    }

    /// The first bytes of these bytes' hash, for work no traceparent came with: what they name, never what they are.
    #[must_use]
    pub fn drawn(of: &[u8]) -> Self {
        Self(
            sha256(of)
                .0
                .first_chunk()
                .map_or(0, |bytes| u128::from_be_bytes(*bytes)),
        )
    }
}

impl SpanId {
    /// The last bytes of these bytes' hash.
    #[must_use]
    pub fn drawn(of: &[u8]) -> Self {
        Self(sha256(of).0.last_chunk().map_or(0, |bytes| u64::from_be_bytes(*bytes)))
    }
}

/// Each as lower-case hex, two digits a byte, as W3C Trace Context and OTLP's JSON write one.
impl fmt::Display for TraceId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .to_be_bytes()
            .iter()
            .try_for_each(|byte| write!(out, "{byte:02x}"))
    }
}

impl fmt::Display for SpanId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:016x}", self.0)
    }
}

/// One thing to write: what it is, and its fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View<'a> {
    pub what: &'static str,
    pub fields: &'a [(&'static str, Shown<'a>)],
}

impl View<'_> {
    /// The bytes a writer that keeps bytes keeps: each word as bytes are in the IR's encoding, and the
    /// count of fields before them.
    pub fn encoded(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_word(self.what, &mut out);
        write_u64(u64::try_from(self.fields.len()).unwrap_or(u64::MAX), &mut out);
        for (label, shown) in self.fields {
            put_word(label, &mut out);
            match shown {
                Shown::SecretHandle(handle) => {
                    put_word("secret", &mut out);
                    put_word(handle.as_str(), &mut out);
                }
                Shown::Name(name) => {
                    put_word("name", &mut out);
                    put_word(name.as_str(), &mut out);
                }
                Shown::Id(id) => {
                    put_word("id", &mut out);
                    put_word(id.as_str(), &mut out);
                }
                Shown::Number(number) => {
                    put_word("number", &mut out);
                    write_u64(*number, &mut out);
                }
                Shown::Flag(flag) => {
                    put_word("flag", &mut out);
                    write_u64(u64::from(*flag), &mut out);
                }
                Shown::Trace(TraceId(id)) => {
                    put_word("trace", &mut out);
                    out.extend_from_slice(&id.to_be_bytes());
                }
                Shown::SpanId(SpanId(id)) => {
                    put_word("span", &mut out);
                    out.extend_from_slice(&id.to_be_bytes());
                }
            }
        }
        out
    }
}

fn put_word(text: &str, out: &mut Vec<u8>) {
    // Bytes hold nothing nested, so the top of the depth limit is never past. Nothing half written goes out if it is.
    if text.as_bytes().to_vec().encode(out, DepthLeft::of(RECURSION)).is_err() {
        out.clear();
    }
}

/// The one line a log shows: `what label=shown label=shown`.
impl fmt::Display for View<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.what)?;
        for (label, shown) in self.fields {
            match shown {
                Shown::SecretHandle(handle) => write!(out, " {label}=secret:{}", handle.as_str())?,
                Shown::Name(name) => write!(out, " {label}={}", name.as_str())?,
                Shown::Id(id) => write!(out, " {label}={}", id.as_str())?,
                Shown::Number(number) => write!(out, " {label}={number}")?,
                Shown::Flag(flag) => write!(out, " {label}={flag}")?,
                Shown::Trace(id) => write!(out, " {label}={id}")?,
                Shown::SpanId(id) => write!(out, " {label}={id}")?,
            }
        }
        Ok(())
    }
}

/// A journal, telemetry or log writer.
pub trait ViewWriter {
    type Failed;
    fn write(&mut self, view: &View<'_>) -> Result<(), Self::Failed>;
}
