//! An action's identity, and what sets it apart from a kernel event (S-IR-05).
//!
//! An action name enters v2 once, through `ActionName::parse` or the decoder, which share one rule, and
//! leaves only through its own encoder or its `Display`. It holds no `.`, `:` or `/` to split on, it
//! gives out no text to split, and nothing folds or trims it, so one action has one spelling.
//! `checks/48-typed-ids` holds kernel code to this.
//!
//! Each `//@` line is proved over this very file, as in `encoding.rs`.

extern crate alloc;

use alloc::vec::Vec;
use core::fmt;

use crate::encoding::{Canonical, read_byte};
//@ use crate::encoding::{highest_first, holds_at};
use crate::errors::InputError;
//@ use vstd::prelude::*;

//@ verus! {

//@ /// A byte a name may start with.
//@ pub open spec fn starts_a_name(byte: u8) -> bool {
//@     (b'a' <= byte <= b'z') || (b'A' <= byte <= b'Z') || byte == b'_'
//@ }

//@ /// The text of an action name: a letter or an underscore, then letters, digits and underscores.
//@ pub open spec fn is_action_name(text: Seq<u8>) -> bool {
//@     text.len() > 0 && starts_a_name(text[0])
//@         && forall|i: int| 0 <= i < text.len() ==> starts_a_name(#[trigger] text[i]) || (b'0' <= text[i] <= b'9')
//@ }

/// The name of an action, which the loader keeps unique in its app. The app comes from the scope it is
/// read in, so this is the action's one identity there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionName {
    text: Vec<u8>,
}

impl ActionName {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.text@ }

    /// The one way in. Nothing is folded or trimmed, so what is refused here stays refused.
    pub fn parse(text: &[u8]) -> Result<Self, InputError>
//@ ensures
    //@     result matches Ok(name) ==> name@ == text@,
    //@     result is Ok <==> is_action_name(text@),
    {
        let mut copy = Vec::new();
        let mut done = 0;
        while done < text.len()
        //@ invariant
        //@     done <= text@.len(),
        //@     copy@ == text@.take(done as int),
        //@     done > 0 ==> starts_a_name(text@[0]),
        //@     forall|i: int| 0 <= i < done ==> starts_a_name(#[trigger] text@[i]) || (b'0' <= text@[i] <= b'9'),
        //@ decreases text@.len() - done,
        {
            match text.get(done) {
                Some(byte @ (b'a'..=b'z' | b'A'..=b'Z' | b'_')) => copy.push(*byte),
                Some(byte @ b'0'..=b'9') if done > 0 => copy.push(*byte),
                _ => {
                    return Err(InputError::Malformed {
                        reading: "an action name",
                    });
                }
            }
            //@ assert(copy@ =~= text@.take(done + 1));
            done = done.saturating_add(1);
        }
        if done == 0 {
            return Err(InputError::Malformed {
                reading: "an action name",
            });
        }
        //@ assert(copy@ =~= text@);
        Ok(Self { text: copy })
    }
}

impl Canonical for ActionName {
    //@ open spec fn encoded(&self) -> Seq<u8> { highest_first(self@.len() as u64) + self@ }
    //@ open spec fn is_value(&self) -> bool { is_action_name(self@) }
    //@ open spec fn same(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>) {
        self.text.encode(out);
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.text.encoded()) by {}
        let (text, next) = Vec::<u8>::decode(input, at)?;
        //@ assert forall|value: Self| value.is_value() && #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies text@ == value@ && is_action_name(text@) by {
        //@     assert(holds_at(input@, at as int, value.text.encoded()));
        //@ }
        let name = Self::parse(text.as_slice())?;
        Ok((name, next))
    }
}

/// What the kernel itself records, as against what an app's action does. It is a type of its own, with
/// no way to one from a name or from text, so an action named `Deleted` is never read as a deletion.
/// The list is closed, and a new event is a new variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KernelEvent {
    /// The record is gone, and only this event says so.
    Deleted,
}

impl Canonical for KernelEvent {
    //@ open spec fn encoded(&self) -> Seq<u8> { match self { KernelEvent::Deleted => seq![0u8] } }
    //@ open spec fn is_value(&self) -> bool { true }
    //@ open spec fn same(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            KernelEvent::Deleted => out.push(0),
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies at < input@.len() && input@[at as int] == 0 by {
        //@     assert(input@.subrange(at as int, at + 1)[0] == input@[at as int]);
        //@ }
        let (tag, next) = read_byte(input, at)?;
        match tag {
            0 => {
                //@ assert(input@.subrange(at as int, next as int) =~= seq![0u8]);
                Ok((KernelEvent::Deleted, next))
            }
            _ => Err(InputError::Malformed {
                reading: "a kernel event",
            }),
        }
    }
}

//@ } // verus!

/// The text of a name, its only way out as text.
impl fmt::Display for ActionName {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.text {
            fmt::Write::write_char(out, char::from(*byte))?;
        }
        Ok(())
    }
}
