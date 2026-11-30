//! What a node holds of an app's grants (S-POLICY-03, S-POLICY-04): the projection of its control actor's log up to the
//! position this life of the node has adopted, which every move and read of that app's actors on it is decided under.
//!
//! An app whose policy reads no grant has nothing to hold. For any other, one life of a node keeps where it holds what it
//! has adopted, and when to ask the control actor's holder again, in its program (`temper_host::grants`), since a core crate
//! holds no lock, atomic or period. Its host hands each machine of that app what the node holds by now as a value before
//! each run, under that app's handle, as the shell hands in a transaction's keys (section 0; decision 157 (13)). What the
//! kernel keeps here is what it decides: which answer of the control actor a node decides under, and what that gives a
//! move. Nothing here matters past a life: a new one holds nothing, and until it has heard an answer it decides nothing of
//! that app, which is no refusal: its caller asks again.

use alloc::vec::Vec;

use temper_ir::kinds::policy::{Policy, Who};
use temper_ir::values::Time;

use crate::control::{ControlReply, ControlRequest, Grant, authority_at};
use crate::policy::Authority;

/// What a node has adopted of an app's grants, and the position of the control actor's log it reads them at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdoptedGrants {
    pub position: u64,
    pub grants: Vec<Grant>,
}

impl AdoptedGrants {
    /// What they give a move decided at this time.
    pub fn authority_at(&self, now: &Time) -> Authority {
        authority_at(&self.grants, now)
    }

    /// What a node asks its app's control actor of the grants: one way to ask, which a node's program and each walk of
    /// the production code send alike.
    #[must_use]
    pub fn ask() -> Option<Vec<u8>> {
        ControlRequest::Grants.to_bytes().ok()
    }

    /// What a node decides under from here on, having held `held` and heard this from the control actor: the grants it
    /// answered with, if they are no older than what it holds, which it now holds. An ask that found no answer, or an
    /// older one, changes nothing, with the next ask on its way. Says whether it adopted them.
    pub fn heard(reply: Option<&[u8]>, held: &mut Option<Self>) -> bool {
        let told = reply.and_then(|reply| ControlReply::from_bytes(reply).ok());
        let Some(ControlReply::Grants { position, grants }) = told else {
            return false;
        };
        if held.as_ref().is_some_and(|held| held.position > position) {
            return false;
        }
        *held = Some(Self { position, grants });
        true
    }
}

/// Does this policy say anything by a grant? One that does not decides the same whatever the log holds.
pub fn reads_grants(policy: &Policy) -> bool {
    let by_a_grant = |who: &Who| matches!(who, Who::Group(_) | Who::Role(_) | Who::Owners);
    policy.statements.iter().any(|one| by_a_grant(&one.who))
}
