//! Principal and cause: the step's types, which only the kernel builds (S-IR-04, S-IR-06).
//!
//! No bundle holds one: a spec's literal may not, and an input a caller gives may not. A skin names
//! neither constructor, and the loader refuses a spec that writes a principal.

use crate::values::OpaqueId;

/*@ data { @*/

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

/*@ } @*/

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

/*@ data { @*/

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

/*@ } @*/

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
