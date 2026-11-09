//! Principal and cause: the step's types, which only the kernel builds (S-IR-04, S-IR-06).
//!
//! No bundle holds one: a spec's literal may not, and an input a caller gives may not. A skin names
//! neither constructor, and the loader refuses a spec that writes a principal.

use alloc::boxed::Box;

use crate::values::{Name, OpaqueId};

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
    /// Boxed, since few principals hold one and every value makes room for a principal.
    agent_kind: Option<Box<Name>>,
}

/*~ } ~*/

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
            CallerKind::AgentForPerson | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous => self.acting_for,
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
            CallerKind::AgentForPerson | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous => {
                self.acting_for.as_ref()
            }
        }
    }
}

/*~ } ~*/
