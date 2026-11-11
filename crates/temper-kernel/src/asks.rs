//! What a caller's request asks of the actor it is sent to, by the kernel's own forms and the kernel's own test of a
//! caller's key (S-COMMIT-03): whether it may change anything there, and if it may, whether a repeat of it is settled
//! by its key. A move's write under no key the kernel takes is refused `NoKey` before it runs by the same test,
//! [`is_a_callers_key`], so what a caller is told of a key and what is said here of it are one decision.

use crate::asked::AskedMove;
use crate::commit::{Conditional, MoveRequest};
use crate::control::ControlRequest;
use crate::facts::CallerKey;
use crate::history::HistoryRequest;
use crate::outcome::ReadRequest;
use crate::platform::PlatformRequest;

/// What a request asks of its actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// Nothing changed: a read of a record, a page of its history, an ask about a move, or a control actor's read of
    /// its pointer, grants, a proposal's admission or a deploy's answer.
    Nothing,
    /// A write under a caller's key the kernel takes, so a repeat of it is answered by its first receipt; a platform
    /// log's ask, which is always under its key.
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
        {
            return Self::Nothing;
        }
        if let Ok(asked) = MoveRequest::from_bytes(body) {
            return keyed(&asked.key);
        }
        if let Ok(asked) = Conditional::from_bytes(body) {
            return keyed(&asked.request.key);
        }
        if let Ok(asked) = ControlRequest::from_bytes(body) {
            return match asked {
                ControlRequest::Pointer
                | ControlRequest::Grants
                | ControlRequest::AdmissionOf { .. }
                | ControlRequest::AnswerOf { .. } => Self::Nothing,
                ControlRequest::Propose { key, .. }
                | ControlRequest::Deploy { key, .. }
                | ControlRequest::RecordOwner { key, .. }
                | ControlRequest::Give { key, .. }
                | ControlRequest::Take { key, .. } => keyed(&key),
                ControlRequest::EndAdmission { .. } | ControlRequest::AskDecision { .. } => Self::UnderNoKey,
            };
        }
        if PlatformRequest::from_bytes(body).is_ok() {
            return Self::UnderItsKey;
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
