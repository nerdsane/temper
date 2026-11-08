//! Principal and cause: the step's types, which only the kernel builds (S-IR-04, S-IR-06).
//!
//! No bundle holds one: a spec's literal may not, and an input a caller gives may not. A skin names
//! neither constructor, and the loader refuses a spec that writes a principal.

use alloc::vec::Vec;

use crate::encoding::Canonical;
use crate::errors::InputError;
use crate::limits::DepthLeft;
use crate::values::OpaqueId;
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

/// The caller kinds, by section 0's names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CallerKind {
    Person,
    AgentForPerson,
    App,
    Platform,
    Anonymous,
}

/// Who a move runs as, from a verified credential. The fields stay private, so that a reader can't
/// change one and the one constructor is the one place to look.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Principal {
    kind: CallerKind,
    id: OpaqueId,
    acting_for: Option<OpaqueId>,
}

/*~ } ~*/

impl Principal {
    //@ /// Which kind of caller.
    //@ pub closed spec fn caller_kind(&self) -> CallerKind { self.kind }
    //@ /// Who, by an opaque id.
    //@ pub closed spec fn caller_id(&self) -> OpaqueId { self.id }
    //@ /// The person it acts for.
    //@ pub closed spec fn caller_acts_for(&self) -> Option<OpaqueId> { self.acting_for }
}

impl Canonical for Principal {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     self.caller_kind().encoded() + self.caller_id().encoded() + self.caller_acts_for().encoded()
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.caller_kind().is_value((levels - 1) as nat)
    //@         && self.caller_id().is_value((levels - 1) as nat)
    //@         && self.caller_acts_for().is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     self.caller_kind().same_as(&other.caller_kind()) && self.caller_id().same_as(&other.caller_id())
    //@         && self.caller_acts_for().same_as(&other.caller_acts_for())
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = crate::encoding::spent(depth.deeper())?;
        self.kind.encode(out, below.child())?;
        self.id.encode(out, below.child())?;
        self.acting_for.encode(out, below.child())?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use crate::encoding::lemma_holds_at_both;
        let below = crate::encoding::spent(depth.deeper())?;
        let (kind, n1) = CallerKind::decode(input, at, below.child())?;
        let (id, n2) = OpaqueId::decode(input, n1, below.child())?;
        let (acting_for, n3) = Option::<OpaqueId>::decode(input, n2, below.child())?;
        //@ proof {
        //@     crate::encoding::lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
        //@     crate::encoding::lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
        //@ }
        Ok((Self { kind, id, acting_for }, n3))
    }
}

//@ } // verus!

impl Principal {
    /// The kernel builds this once it has verified who is calling.
    pub fn verified(kind: CallerKind, id: OpaqueId, acting_for: Option<OpaqueId>) -> Self {
        Self { kind, id, acting_for }
    }

    pub fn kind(&self) -> CallerKind {
        self.kind
    }

    pub fn id(&self) -> &OpaqueId {
        &self.id
    }

    /// The person behind the move, if any.
    pub fn acting_for(&self) -> Option<&OpaqueId> {
        self.acting_for.as_ref()
    }
}

//@ verus! {

/*~ data { ~*/

/// Why a move runs: a request, or the follow-on that started it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    Request,
    TimerFire,
    IntentDelivery,
    Message,
    ModuleAnswer,
    EffectAnswer,
}

/*~ } ~*/
//@ } // verus!

/// The cause a library condition names: a skin reads a cause by its word and can write none (S-IR-04).
pub fn cause_named(word: &str) -> Option<Cause> {
    match word {
        "by_request" => Some(Cause::Request),
        "by_timer" => Some(Cause::TimerFire),
        "by_intent" => Some(Cause::IntentDelivery),
        "by_message" => Some(Cause::Message),
        "by_module_answer" => Some(Cause::ModuleAnswer),
        "by_effect_answer" => Some(Cause::EffectAnswer),
        _ => None,
    }
}
