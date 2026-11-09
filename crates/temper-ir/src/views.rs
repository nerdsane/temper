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
use crate::limits::{DepthLeft, RECURSION};
use crate::values::Name;

/// What a field of a view shows. The list is closed, and none of it holds text or bytes from a run: a
/// new form is a new variant here that holds a `&Name` or a `u64`, and the check refuses any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown<'a> {
    /// A secret, by its handle.
    SecretHandle(&'a Name),
    /// A name the app or the kernel declares.
    Name(&'a Name),
    Number(u64),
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
                Shown::Number(number) => {
                    put_word("number", &mut out);
                    write_u64(*number, &mut out);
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
                Shown::Number(number) => write!(out, " {label}={number}")?,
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
