//! What application code gets from a call.
use std::fmt;
use temperd_messaging::{NeverRan, SendError};

/// How a call ended with no reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// The handler failed, and the actor is as it was.
    Handler(String),
    /// No handler ran, so the same call is safe to retry.
    NeverRan(NeverRan),
    /// A handler may have run.
    Unknown(String),
    /// The caller stopped waiting, and a handler may still run.
    TimedOut,
    /// The handler ran, and its reply did not decode.
    BadReply(String),
    /// This node did not register that actor type, so nothing retries.
    NotRegistered(String),
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Handler(e) => write!(f, "the handler failed: {e}"),
            Self::NeverRan(e) => write!(f, "no handler ran, so this is safe to retry: {e:?}"),
            Self::Unknown(e) => write!(f, "a handler may have run: {e}"),
            Self::TimedOut => write!(f, "the caller stopped waiting, and a handler may still run"),
            Self::BadReply(e) => write!(f, "the handler ran and its reply did not decode: {e}"),
            Self::NotRegistered(e) => write!(f, "this node did not register {e}"),
        }
    }
}

impl std::error::Error for CallError {}

impl From<SendError> for CallError {
    fn from(error: SendError) -> Self {
        match error {
            SendError::Handler(e) => Self::Handler(e),
            SendError::NeverRan(e) => Self::NeverRan(e),
            SendError::Unknown(e) => Self::Unknown(e),
        }
    }
}
