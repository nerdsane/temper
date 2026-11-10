//! One ask a node's own code makes of an actor, wherever it is: the send, how long the core goes on with it, how long
//! its asker waits to hear how it ended, and what the asker makes of what it heard by then. A real node asks this way
//! from a thread of its own (`temperd_runtime::node::Node::ask`), and a simulated one under the run's clock, so both
//! hold an ask to the one limit and read its end the one way. An answer that comes after its asker stopped waiting
//! reaches no one, so the asker can't tell whether a handler ran.
use crate::SendError;
use crate::retry::send_with_budget;
use crate::router::Input;

/// How long one ask waits, its goes again included. A taken-over actor's lease has to run out first.
pub const ASK_WITHIN_MS: u64 = 60_000;
/// How long past that an ask's caller waits to hear so, for the core to end what is out.
pub const HEAR_ITS_END_MS: u64 = 5_000;
/// How long an asker waits, from its ask, to hear how the ask ended.
pub const HEARD_WITHIN_MS: u64 = ASK_WITHIN_MS.saturating_add(HEAR_ITS_END_MS);

/// How an ask ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Its handler's reply, past the reply's check.
    Replied(Vec<u8>),
    /// Its handler failed, and the actor is as it was.
    HandlerFailed,
    /// It never reached a handler, for as long as it was tried.
    NeverRan,
    /// The node lost sight of it, so a handler may have run.
    MayHaveRun,
}

/// The send of one ask: the core goes on sending it while what stops it can clear up, until its time is up.
#[must_use]
pub fn ask(call: u64, actor: impl Into<String>, body: Vec<u8>) -> Input {
    send_with_budget(call, actor, body, None, ASK_WITHIN_MS)
}

/// Whether an asker that asked at `asked_at_ms` has waited out its time by `now_ms`, both on its own monotonic clock.
#[must_use]
pub const fn waited_out(asked_at_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(asked_at_ms) >= HEARD_WITHIN_MS
}

/// What the asker makes of what it heard while it waited: the end the core told it, or with none, that a handler may
/// have run.
#[must_use]
pub fn asked(heard: Option<Result<Vec<u8>, SendError>>) -> Asked {
    match heard {
        Some(Ok(reply)) => Asked::Replied(reply),
        Some(Err(SendError::Handler(_))) => Asked::HandlerFailed,
        Some(Err(SendError::NeverRan(_))) => Asked::NeverRan,
        Some(Err(SendError::Unknown(_))) | None => Asked::MayHaveRun,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NeverRan;

    #[test]
    fn an_ask_has_the_budget_and_its_asker_waits_past_it() {
        let Input::Send {
            has_caller,
            retry_ms,
            limit_ms,
            wait_ms,
            ..
        } = ask(1, "a", vec![])
        else {
            panic!("expected a send")
        };
        assert!(has_caller);
        assert_eq!(retry_ms, Some(ASK_WITHIN_MS));
        assert_eq!((limit_ms, wait_ms), (None, None));
        assert!(!waited_out(10, 10 + ASK_WITHIN_MS));
        assert!(!waited_out(10, 9 + HEARD_WITHIN_MS));
        assert!(waited_out(10, 10 + HEARD_WITHIN_MS));
    }

    #[test]
    fn nothing_heard_reads_as_may_have_run() {
        assert_eq!(asked(None), Asked::MayHaveRun);
        assert_eq!(
            asked(Some(Ok(b"r".to_vec()))),
            Asked::Replied(b"r".to_vec())
        );
        assert_eq!(
            asked(Some(Err(SendError::Handler("h".into())))),
            Asked::HandlerFailed
        );
        assert_eq!(
            asked(Some(Err(SendError::NeverRan(NeverRan::NoConnection)))),
            Asked::NeverRan
        );
        assert_eq!(
            asked(Some(Err(SendError::Unknown("u".into())))),
            Asked::MayHaveRun
        );
    }
}
