//! What a caller's request asks of the actor it is sent to, by the kernel's own forms and the kernel's own test of a
//! caller's key (S-COMMIT-03): whether it may change anything there, and if it may, whether a repeat of it is settled
//! by its key. A move's write under no key the kernel takes is refused `NoKey` before it runs by the same test,
//! [`is_a_callers_key`], so what a caller is told of a key and what is said here of it are one decision.

use alloc::format;

use crate::asked::AskedMove;
use crate::chain::CommitRange;
use crate::claims::GrantedMove;
use crate::commit::{AskedOfASet, Conditional, KernelMove, MoveRequest};
use crate::control::ControlRequest;
use crate::facts::CallerKey;
use crate::history::HistoryRequest;
use crate::outcome::ReadRequest;
use crate::platform::PlatformRequest;
use crate::snapshot::SnapshotAsk;

/// What a request asks of its actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// Nothing changed: a read of a record, a page of its history, a range of its commits, an ask about a move, an actor's
    /// snapshot, or what a control actor or a platform log says only reads.
    Nothing,
    /// A write under a caller's key the kernel takes, or a node-local task's kernel move under its cause's key, so a
    /// repeat of it is answered by its first receipt.
    UnderItsKey,
    /// A write under no key the kernel takes, or of a form no caller's key settles: a control actor's end of an
    /// admission or ask for a decision, and anything else.
    UnderNoKey,
}

impl Asks {
    /// What this request asks, read by the kernel's forms.
    #[must_use]
    pub fn of(body: &[u8]) -> Self {
        let keyed = |key: &str| {
            if is_a_callers_key(key) {
                Self::UnderItsKey
            } else {
                Self::UnderNoKey
            }
        };
        if ReadRequest::from_bytes(body).is_ok()
            || HistoryRequest::from_bytes(body).is_ok()
            || AskedMove::from_bytes(body).is_ok()
            || CommitRange::from_bytes(body).is_ok()
            || SnapshotAsk::from_bytes(body).is_ok()
        {
            return Self::Nothing;
        }
        if let Ok(asked) = MoveRequest::from_bytes(body) {
            return keyed(&asked.key);
        }
        if let Ok(asked) = Conditional::from_bytes(body) {
            return keyed(&asked.request.key);
        }
        // A move with the claims it was granted is run as the move's write (`MoveMachine::handle`'s `run_write`), and a
        // move asked of its record's set as the move it carries, so each is under the key that move names (DST findings
        // 177).
        if let Ok(asked) = GrantedMove::from_bytes(body) {
            return keyed(&asked.request.key);
        }
        if let Ok(asked) = AskedOfASet::from_bytes(body) {
            return asked.request().map_or(Self::UnderNoKey, |request| keyed(&request.key));
        }
        // A control actor's and a platform log's own dispatch read what follows: which of their requests only read,
        // and under which key a write goes.
        if let Ok(asked) = ControlRequest::from_bytes(body) {
            if asked.only_reads() {
                return Self::Nothing;
            }
            return asked.callers_key().map_or(Self::UnderNoKey, keyed);
        }
        if let Ok(asked) = PlatformRequest::from_bytes(body) {
            if asked.action.only_reads() {
                return Self::Nothing;
            }
            return keyed(&format!("{}", asked.key));
        }
        // A kernel move is kept under its cause's key, which the actor's log answers a repeat of the same cause by
        // (`run_kernel_move`, `kernel_move_key`), and a conversion's repeat finds its log converted already.
        if KernelMove::from_bytes(body).is_ok() {
            return Self::UnderItsKey;
        }
        // An index's list, its page of changes and an actor's rows for its feed only read (S-READ-04).
        if crate::commit::index::only_reads(body) == Some(true) {
            return Self::Nothing;
        }
        Self::UnderNoKey
    }
}

/// Whether this text is a key the kernel keeps a caller's write under (S-COMMIT-03): one line of any alphabet, not
/// blank, within its bound. A move under anything else is refused `NoKey`.
#[must_use]
pub fn is_a_callers_key(text: &str) -> bool {
    CallerKey::parse(text).is_some()
}
