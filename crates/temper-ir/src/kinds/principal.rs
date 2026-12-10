//! Principal and cause: the step's types, which only the kernel builds (S-IR-04, S-IR-06).
//!
//! No bundle holds one: a spec's literal may not, and an input a caller gives may not. A skin names
//! neither constructor, and the loader refuses a spec that writes a principal.

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::encoding::Canonical;
use crate::errors::InputError;
use crate::limits::DepthLeft;
use crate::values::{Name, OpaqueId};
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
    /// An app's inbound route, a provider's webhook its verifier accepted (S-DOOR-05, S-AUTH-07). Its id is the
    /// route's name. Only the hook verifier makes one, and no credential verifies as one.
    Hook,
}

/// Who a move runs as, from a verified credential. The fields stay private, so that a reader can't
/// change one and the one constructor is the one place to look.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Principal {
    kind: CallerKind,
    id: OpaqueId,
    acting_for: Option<OpaqueId>,
    /// Boxed, since few principals hold one and every value makes room for a principal.
    agent_kind: Option<Box<Name>>,
}

/*~ } ~*/

impl Principal {
    //@ /// Which kind of caller.
    //@ pub closed spec fn caller_kind(&self) -> CallerKind { self.kind }
    //@ /// Who, by an opaque id.
    //@ pub closed spec fn caller_id(&self) -> OpaqueId { self.id }
    //@ /// The person it acts for.
    //@ pub closed spec fn caller_acts_for(&self) -> Option<OpaqueId> { self.acting_for }
    //@ /// The agent kind it holds.
    //@ pub closed spec fn caller_agent_kind(&self) -> Option<Box<Name>> { self.agent_kind }
    //@ /// Only an agent acting for a person holds a kind, as the one constructor that gives one says.
    //@ pub open spec fn holds_a_kind_rightly(&self) -> bool {
    //@     self.caller_agent_kind() is Some ==> self.caller_kind() is AgentForPerson && self.caller_acts_for() is Some
    //@ }
}

/// A boxed name's form is the name's. A principal holds its kind in a box so that a value stays small.
impl Canonical for Box<Name> {
    //@ open spec fn encoded(&self) -> Seq<u8> { (**self).encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool { (**self).is_value(levels) }
    //@ open spec fn same_as(&self, other: &Self) -> bool { (**self).same_as(&**other) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        (**self).encode(out, depth)
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (name, next) = Name::decode(input, at, depth)?;
        Ok((Box::new(name), next))
    }
}

impl Canonical for Principal {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     self.caller_kind().encoded() + self.caller_id().encoded() + self.caller_acts_for().encoded() + self.caller_agent_kind().encoded()
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.caller_kind().is_value((levels - 1) as nat)
    //@         && self.caller_id().is_value((levels - 1) as nat)
    //@         && self.caller_acts_for().is_value((levels - 1) as nat)
    //@         && self.caller_agent_kind().is_value((levels - 1) as nat)
    //@         && self.holds_a_kind_rightly()
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     self.caller_kind().same_as(&other.caller_kind()) && self.caller_id().same_as(&other.caller_id())
    //@         && self.caller_acts_for().same_as(&other.caller_acts_for())
    //@         && self.caller_agent_kind().same_as(&other.caller_agent_kind())
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = crate::encoding::spent(depth.deeper())?;
        self.kind.encode(out, below.child())?;
        self.id.encode(out, below.child())?;
        self.acting_for.encode(out, below.child())?;
        self.agent_kind.encode(out, below.child())?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use crate::encoding::lemma_holds_at_both;
        let below = crate::encoding::spent(depth.deeper())?;
        let (kind, n1) = CallerKind::decode(input, at, below.child())?;
        let (id, n2) = OpaqueId::decode(input, n1, below.child())?;
        let (acting_for, n3) = Option::<OpaqueId>::decode(input, n2, below.child())?;
        let (agent_kind, n4) = Option::<Box<Name>>::decode(input, n3, below.child())?;
        //@ proof {
        //@     crate::encoding::lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
        //@     crate::encoding::lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
        //@     crate::encoding::lemma_subrange_join(input@, at as int, n3 as int, n4 as int);
        //@ }
        // Only an agent acting for a person holds a kind: no constructor makes any other, so no bytes do.
        if agent_kind.is_some() && !(matches!(kind, CallerKind::AgentForPerson) && acting_for.is_some()) {
            return Err(InputError::Malformed { reading: "a principal" });
        }
        Ok((
            Self {
                kind,
                id,
                acting_for,
                agent_kind,
            },
            n4,
        ))
    }
}

//@ } // verus!

impl Principal {
    /// The kernel builds this once it has verified who is calling. This holds no agent kind.
    pub fn verified(kind: CallerKind, id: OpaqueId, acting_for: Option<OpaqueId>) -> Self {
        Self {
            kind,
            id,
            acting_for,
            agent_kind: None,
        }
    }

    /// An agent acting for this person, of the kind a verified claim named if its issuer's binding lists that kind
    /// (S-AUTH-08). Nothing else gives a principal a kind, and this makes only an agent, so a person has none.
    pub fn verified_agent(id: OpaqueId, person: OpaqueId, agent_kind: Option<Name>) -> Self {
        Self {
            kind: CallerKind::AgentForPerson,
            id,
            acting_for: Some(person),
            agent_kind: agent_kind.map(Box::new),
        }
    }

    pub fn kind(&self) -> CallerKind {
        self.kind
    }

    pub fn id(&self) -> &OpaqueId {
        &self.id
    }

    /// The person behind the move, if any, as a commit stores it.
    pub fn acting_for(&self) -> Option<&OpaqueId> {
        self.acting_for.as_ref()
    }

    /// The agent type apps read, not one of the caller kinds. Only an agent can have one, and an agent whose kind
    /// no list held has none, which is never the same as having some other.
    pub fn agent_kind(&self) -> Option<&Name> {
        self.agent_kind.as_deref()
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

/*~ verus! { ~*/

impl Principal {
    /*~
    /// The person this principal is, or acts for.
    pub closed spec fn the_person(&self) -> Option<OpaqueId> {
        match self.kind {
            CallerKind::Person => Some(self.id),
            CallerKind::AgentForPerson | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous | CallerKind::Hook => self.acting_for,
        }
    }
    ~*/

    /// The person this principal is, or acts for, if any: what the library's `person_of` and `acting_for` read, so a
    /// person calling for themselves is who they act for.
    pub fn person(&self) -> Option<&OpaqueId> /*~ named person ~*/
    /*~
        ensures
            person matches Some(person) ==> self.the_person() == Some(*person),
            person is None ==> self.the_person() is None,
    ~*/ {
        match self.kind {
            CallerKind::Person => Some(&self.id),
            CallerKind::AgentForPerson
            | CallerKind::App
            | CallerKind::Platform
            | CallerKind::Anonymous
            | CallerKind::Hook => self.acting_for.as_ref(),
        }
    }
}

/*~ } ~*/
