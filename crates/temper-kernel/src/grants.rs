//! What a node holds of an app's grants (S-POLICY-03, S-POLICY-04): the projection of its control actor's log up to the
//! position this life of the node has adopted, which every move and read of that app's actors on it is decided under.
//!
//! An app whose policy reads no grant has nothing to hold. For any other, one life of a node keeps one [`HeldGrants`], and
//! its program runs one [`FollowedGrants`] off any handler (section 0's way for a node-local task to ask), which asks the
//! control actor's holder what its log says and adopts the answer: at its start, on a commit of that actor it confirms,
//! and before a caller's request, once its time to ask has come (DST findings 181). Nothing
//! here matters past that life: a new one holds nothing, and until it has heard an answer it decides nothing of that app,
//! which is no refusal: its caller asks again.
//!
//! Once this life of a node has confirmed a commit of the control actor, so holds it or has held it, it asks that actor
//! before every caller's request, whatever the time, so what it decides of a caller's request is under its own latest
//! commit (DST findings 179). A timer's or a follow-on's move goes under what it has adopted, with no ask first.
//!
//! This asks on a period, which is thin: what `docs/NOT-WIRED.md` says should bring a change instead is the barrier.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Debug;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::task::Waker;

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
/// reads before it decides. A node's program says how it is kept, since a core crate holds no lock, and it reaches a
/// machine only as what its node holds of that app, under that app's handle.
pub trait HeldGrants: Debug + Send + Sync {
    /// The same place, for another machine of that app on this life of the node.
    fn again(&self) -> Box<dyn HeldGrants>;
    /// What this life has adopted, if it has adopted anything.
    fn adopted(&self) -> Option<AdoptedGrants>;
    /// From now on what this life decides, it decides under this.
    fn adopt(&self, grants: AdoptedGrants);
    /// A machine here needs these, so this life follows them from now on.
    fn need(&self);
    /// Has a machine here needed these?
    fn needed(&self) -> bool;
    /// Wake `waker` once this life adopts any, whatever asked: the start of the actor the runtime holds under `start`
    /// waits for them (S-CLUSTER-03), and goes on then. Each start is kept by its actor, one start of an actor at a time
    /// on a node, so what is kept of one is apart from every other's. Says whether this start is new here, so it marks
    /// its need once, and not each time it is looked at.
    fn wake_when_adopted(&self, start: &str, waker: &Waker) -> bool;
    /// The start of the actor under `start` ended before any was adopted (the runtime's limit on a hook, a fence, a
    /// let-go), so it alone is kept no more.
    fn stop_waking(&self, start: &str);
}

impl Clone for Box<dyn HeldGrants> {
    fn clone(&self) -> Self {
        self.again()
    }
}

/// Does this policy say anything by a grant? One that does not decides the same whatever the log holds.
pub fn reads_grants(policy: &Policy) -> bool {
    let by_a_grant = |who: &Who| matches!(who, Who::Group(_) | Who::Role(_) | Who::Owners);
    policy.statements.iter().any(|one| by_a_grant(&one.who))
}

/// One life of a node's following of one app's grants. It dies with the process, and all it keeps is when to ask next,
/// and whether this life has confirmed a commit of the control actor.
#[derive(Debug)]
pub struct FollowedGrants {
    control: String,
    held: Box<dyn HeldGrants>,
    next_ask_ms: AtomicU64,
    /// This life of the node has confirmed a commit of the control actor, as only its holder does, so it holds it or
    /// has held it. Every copy [`FollowedGrants::again`] makes shares it, so a commit one thread of a node's program
    /// hears reaches what another asks before a request.
    confirmed_here: Arc<AtomicBool>,
}

impl FollowedGrants {
    /// A life of a node that follows the control actor under this name, into this, and has asked nothing yet.
    pub fn of(control: String, held: Box<dyn HeldGrants>) -> Self {
        Self {
            control,
            held,
            next_ask_ms: AtomicU64::new(0),
            confirmed_here: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The same following, for another thread of a node's program. Each keeps its own time to ask, and all of them
    /// know whether this life has confirmed a commit of the control actor.
    #[must_use]
    pub fn again(&self) -> Self {
        Self {
            control: self.control.clone(),
            held: self.held.again(),
            next_ask_ms: AtomicU64::new(0),
            confirmed_here: Arc::clone(&self.confirmed_here),
        }
    }

    /// The name the runtime holds that control actor under.
    pub fn control(&self) -> &str {
        &self.control
    }

    /// What to ask that control actor now, if a machine here has needed its answer and it is time to.
    pub fn next_ask(&self, now_ms: u64) -> Option<Vec<u8>> {
        if !self.held.needed() || !self.due(now_ms) {
            return None;
        }
        self.ask()
    }

    /// Whether this following's time to ask has come; if it has, the next one counts from now.
    fn due(&self, now_ms: u64) -> bool {
        if now_ms < self.next_ask_ms.load(Ordering::Relaxed) {
            return false;
        }
        self.next_ask_ms
            .store(now_ms.saturating_add(GRANTS_ASK_AGAIN.value().0), Ordering::Relaxed);
        true
    }

    /// What to ask that control actor, whatever the time, for a program that has heard its log has moved.
    pub fn ask(&self) -> Option<Vec<u8>> {
        ControlRequest::Grants.to_bytes().ok()
    }

    /// This life of the node has heard the control actor's log confirm a commit, which only its holder hears. From now
    /// on [`FollowedGrants::before_a_request`] asks it before every request.
    pub fn confirmed_here(&self) {
        self.confirmed_here.store(true, Ordering::Release);
    }

    /// What to ask that control actor before this node decides a caller's request, if anything. A node that has
    /// confirmed a commit of it asks every time, since what it decides must be under its own latest commit, and the
    /// caller who heard that commit answered asks only after it was confirmed (S-POLICY-04, DST findings 179). Any other
    /// node asks once `GRANTS_ASK_AGAIN` has passed since this following last asked, whether or not a machine here has
    /// needed the grants (S-POLICY-04's window, decision 178; DST findings 181). The node that decides the request may be
    /// another, its actor's holder, and an ask with no answer leaves the older grants in place for that long again.
    pub fn before_a_request(&self, now_ms: u64) -> Option<Vec<u8>> {
        if self.confirmed_here.load(Ordering::Acquire) || self.due(now_ms) {
            return self.ask();
        }
        None
    }

    /// What came of an ask. What is no older than what it holds is what it decides under from here on, and an ask that
    /// found no answer changes nothing, with the next one on its way.
    pub fn heard(&self, reply: Option<&[u8]>) {
        let told = reply.and_then(|reply| ControlReply::from_bytes(reply).ok());
        let Some(ControlReply::Grants { position, grants }) = told else {
            return;
        };
        let later = |held: AdoptedGrants| held.position > position;
        if !self.held.adopted().is_some_and(later) {
            self.held.adopt(AdoptedGrants { position, grants });
        }
    }
}
