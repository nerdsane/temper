//! An action's identity, and what sets it apart from a kernel event (S-IR-05).
//!
//! An action name enters v2 once, through `ActionName::parse` or the decoder, which share one rule, and
//! leaves only through its own encoder or its `Display`. It holds no `.`, `:` or `/` to split on, it
//! gives out no text to split, and nothing folds or trims it, so one action has one spelling. A kind names an
//! action by a `Name`, which holds the same bytes by the same rule. `checks/48-typed-ids` holds kernel code to this.
//!
//! Each `//@` line is proved over this very file, as in `encoding.rs`.

extern crate alloc;

use alloc::vec::Vec;
use core::fmt;

use crate::encoding::{Canonical, read_byte, read_bytes, utf8, write_bytes};
//@ use crate::encoding::{counted, is_utf8};
use crate::errors::InputError;
use crate::limits::{DepthLeft, fits_a_record_id};
//@ use crate::limits::record_id_most;
/*~ use crate::encoding::is_utf8; ~*/
/*~ use crate::limits::record_id_most; ~*/
//@ use vstd::prelude::*;

//@ verus! {

//@ /// A byte a name may start with.
//@ pub open spec fn starts_a_name(byte: u8) -> bool {
//@     (b'a' <= byte <= b'z') || (b'A' <= byte <= b'Z') || byte == b'_'
//@ }

//@ /// The text of a name: a letter or an underscore, then letters, digits and underscores.
//@ pub open spec fn is_name_text(text: Seq<u8>) -> bool {
//@     text.len() > 0 && starts_a_name(text[0])
//@         && forall|i: int| 0 <= i < text.len() ==> starts_a_name(#[trigger] text[i]) || (b'0' <= text[i] <= b'9')
//@ }

/// The one rule of a name's text, for an action's and for a declared one. Nothing is folded or trimmed,
/// so what is refused here stays refused.
pub(crate) fn name_text(text: &[u8], reading: &'static str) -> Result<Vec<u8>, InputError>
//@ ensures
//@     result matches Ok(copy) ==> copy@ == text@,
//@     result is Ok <==> is_name_text(text@),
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
            _ => return Err(InputError::Malformed { reading }),
        }
        //@ assert(copy@ =~= text@.take(done + 1));
        done = done.saturating_add(1);
    }
    if done == 0 {
        return Err(InputError::Malformed { reading });
    }
    //@ assert(copy@ =~= text@);
    Ok(copy)
}

/*~ verus! { ~*/

//@ /// Does a control character (Unicode's Cc: U+0000 to U+001F and U+007F to U+009F) start at `at` of this text?
//@ pub open spec fn control_at(text: Seq<u8>, at: int) -> bool {
//@     text[at] < 0x20 || text[at] == 0x7f || (text[at] == 0xc2 && at + 1 < text.len() && text[at + 1] < 0xa0)
//@ }

//@ /// The text of an id: not empty, within its bound, and text with no control character.
//@ #[verifier::opaque]
//@ pub open spec fn is_id_text(text: Seq<u8>) -> bool {
//@     text.len() > 0 && text.len() <= record_id_most() && is_utf8(text)
//@         && forall|i: int| 0 <= i < text.len() ==> !#[trigger] control_at(text, i)
//@ }

/*~
/// Does a control character (Unicode's Cc: U+0000 to U+001F and U+007F to U+009F) start at `at` of this text?
pub open spec fn control_at(text: Seq<u8>, at: int) -> bool {
    text[at] < 0x20 || text[at] == 0x7f || (text[at] == 0xc2 && at + 1 < text.len() && text[at + 1] < 0xa0)
}

/// The text of an id: not empty, within its bound, and text with no control character. The same rule as the
/// encoding's proof states above, for the core's proof (checks/49-core-proofs).
pub open spec fn is_id_text(text: Seq<u8>) -> bool {
    text.len() > 0 && text.len() <= record_id_most() && is_utf8(text)
        && forall|i: int| 0 <= i < text.len() ==> !#[trigger] control_at(text, i)
}
~*/

/// The one rule of an id's text, for `OpaqueId::parse`, its encoder and its decoder (S-IR-05).
pub(crate) fn id_text(text: &[u8]) -> bool /*~ named holds ~*/
//@ ensures result == is_id_text(text@),
/*~ ensures holds == is_id_text(text@), ~*/
{
    //@ reveal(is_id_text);
    let length = text.len();
    if length == 0 || fits_a_record_id(length).is_none() || !utf8(text) {
        return false;
    }
    let mut done: usize = 0;
    while done < length
    //@ invariant
    //@     length == text@.len(),
    //@     done <= length,
    //@     forall|i: int| 0 <= i < done ==> !#[trigger] control_at(text@, i),
    //@ decreases length - done,
    /*~
        invariant
            length == text@.len(),
            done <= length,
            forall|i: int| 0 <= i < done ==> !#[trigger] control_at(text@, i),
        decreases length - done,
    ~*/
    {
        let next = done.saturating_add(1);
        let (byte, after) = match (text.get(done), text.get(next)) {
            (Some(byte), after) => (*byte, after),
            (None, _) => return false,
        };
        let opens_a_control = byte == b'\xc2' && matches!(after, Some(following) if *following < b'\xa0');
        if byte < b' ' || byte == b'\x7f' || opens_a_control {
            //@ assert(control_at(text@, done as int));
            //@ proof { reveal(is_id_text); }
            /*~ proof { assert(control_at(text@, done as int)); } ~*/
            return false;
        }
        done = next;
    }
    true
}

/*~ } ~*/

/// The name of an action, which the loader keeps unique in its app. The app comes from the scope it is
/// read in, so this is the action's one identity there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionName {
    text: Vec<u8>,
}

impl ActionName {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.text@ }

    /// The one way in.
    pub fn parse(text: &[u8]) -> Result<Self, InputError>
//@ ensures
    //@     result matches Ok(name) ==> name@ == text@,
    //@     result is Ok <==> is_name_text(text@),
    {
        let text = name_text(text, "an action name")?;
        Ok(Self { text })
    }
}

impl Canonical for ActionName {
    //@ open spec fn encoded(&self) -> Seq<u8> { counted(self@) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { is_name_text(self@) }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        name_text(self.text.as_slice(), "an action name")?;
        write_bytes(self.text.as_slice(), out);
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (bytes, next) = read_bytes(input, at)?;
        let text = name_text(bytes.as_slice(), "an action name")?;
        Ok((Self { text }, next))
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
    //@ open spec fn is_value(&self, levels: nat) -> bool { true }
    //@ open spec fn same_as(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        match self {
            KernelEvent::Deleted => out.push(0),
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use crate::encoding::lemma_holds_at_tag;
        let (tag, next) = read_byte(input, at)?;
        //@ proof { crate::encoding::lemma_byte_form(input@, at as int); }
        match tag {
            0 => Ok((KernelEvent::Deleted, next)),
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
