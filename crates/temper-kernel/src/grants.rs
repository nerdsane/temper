//! What a node holds of an app's grants (S-POLICY-03, S-POLICY-04): the projection of its control actor's log up to the
//! position this life of the node has adopted, which every move and read of that app's actors on it is decided under.
//!
//! An app whose policy reads no grant has nothing to hold. For any other, one life of a node keeps one [`HeldGrants`], and
//! its program runs one [`FollowedGrants`] off any handler (section 0's way for a node-local task to ask), which asks the
//! control actor's holder what its log says and adopts the answer. Nothing here matters past that life: a new one holds
//! nothing and asks again, and until it has heard of a log with something in it, it decides nothing under that app's
//! policy, which is no refusal: its caller asks again.
//!
//! This asks on a period, which is thin: what `docs/NOT-WIRED.md` says should bring a change instead is the barrier.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Debug;

use temper_ir::kinds::policy::{Policy, Who};
use temper_ir::limits::GRANTS_ASK_AGAIN;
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
}

/// Where one life of a node keeps what it has adopted of one app's grants, which each machine of that app's actors on it
/// reads before it decides. A node's program says how it is kept, since a core crate holds no lock.
pub trait HeldGrants: Debug + Send + Sync {
    /// What this life has adopted, if it has adopted anything.
    fn adopted(&self) -> Option<Arc<AdoptedGrants>>;
    /// From now on what this life decides, it decides under this.
    fn adopt(&self, grants: AdoptedGrants);
}

/// Does this policy say anything by a grant? One that does not decides the same whatever the log holds.
pub fn reads_grants(policy: &Policy) -> bool {
    let by_a_grant = |who: &Who| matches!(who, Who::Group(_) | Who::Role(_) | Who::Owners);
    policy.statements.iter().any(|one| by_a_grant(&one.who))
}

/// One life of a node's following of one app's grants. It dies with the process, and all it keeps is when to ask next.
#[derive(Debug)]
pub struct FollowedGrants {
    control: String,
    held: Arc<dyn HeldGrants>,
    next_ask_ms: u64,
}

impl FollowedGrants {
    /// A life of a node that follows the control actor under this name, into this, and has asked nothing yet.
    pub fn of(control: String, held: Arc<dyn HeldGrants>) -> Self {
        Self {
            control,
            held,
            next_ask_ms: 0,
        }
    }

    /// The name the runtime holds that control actor under.
    pub fn control(&self) -> &str {
        &self.control
    }

    /// What to ask that control actor now, if it is time to.
    pub fn next_ask(&mut self, now_ms: u64) -> Option<Vec<u8>> {
        if now_ms < self.next_ask_ms {
            return None;
        }
        self.next_ask_ms = now_ms.saturating_add(GRANTS_ASK_AGAIN.value().0);
        ControlRequest::Grants.to_bytes().ok()
    }

    /// What came of an ask. A log with nothing in it has told this node nothing, and one later than what it holds is what
    /// it decides under from here on. An ask that found no answer changes nothing, and the next one is on its way.
    pub fn heard(&self, reply: Option<&[u8]>) {
        let told = reply.and_then(|reply| ControlReply::from_bytes(reply).ok());
        let Some(ControlReply::Grants { position, grants }) = told else {
            return;
        };
        let older = |held: Arc<AdoptedGrants>| held.position > position;
        if position > 0 && !self.held.adopted().is_some_and(older) {
            self.held.adopt(AdoptedGrants { position, grants });
        }
    }
}
