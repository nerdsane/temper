//! The optional retry helper. A client that sends again with no delay adds load when nodes are
//! already struggling, so this asks the core for a budget, and the waiting stays in one tested
//! place. The core waits out a reason that can clear up with time, a full mailbox among them, and
//! it ends a send at once on any other reason, so a hook that always fails costs one attempt.
use crate::{NeverRan, SendError, router::Input};
use temperd_execution::RefuseReason;

/// How long a node's ask has the core go on with its send, its goes again included: the budget the node part on plain
/// settings sends with (`temperd_runtime::node::Node::ask`), since a taken-over actor's lease has to run out first. It
/// lives here, beside the send it budgets, so a simulator of a node holds its asks to this number through this crate
/// alone and keeps no copy of it (v2's own patch, decision 188).
pub const ASK_WITHIN_MS: u64 = 60_000;
/// How long past that an ask's caller waits to hear how it ended, for the core to end what is out.
pub const HEAR_ITS_END_MS: u64 = 5_000;

/// A send with a caller that keeps trying for up to `budget_ms`, live when a request at the node's edge waits on it.
#[must_use]
pub fn send_with_budget(
    call: u64,
    actor: impl Into<String>,
    body: Vec<u8>,
    limit_ms: Option<u64>,
    budget_ms: u64,
    live: bool,
) -> Input {
    Input::Send {
        call,
        actor: actor.into(),
        body,
        limit_ms,
        wait_ms: None,
        has_caller: true,
        retry_ms: Some(budget_ms),
        live,
    }
}

/// More time could change this error. `LoadFailed` ends a send at once, and so does the unknown
/// error, because the message may have run.
#[must_use]
pub const fn can_clear_up(error: &SendError) -> bool {
    match error {
        SendError::NeverRan(NeverRan::Refused(
            RefuseReason::Fenced
            | RefuseReason::ShuttingDown
            | RefuseReason::Overloaded
            | RefuseReason::MailboxFull
            | RefuseReason::WrongRelease
            | RefuseReason::CannotRun,
        )) => true,
        SendError::NeverRan(NeverRan::NoConnection | NeverRan::BudgetUsed) => true,
        SendError::NeverRan(_) | SendError::Handler(_) | SendError::Unknown(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_asks_the_core_for_a_budget() {
        let Input::Send {
            has_caller,
            retry_ms,
            ..
        } = send_with_budget(1, "a", vec![], None, 750, false)
        else {
            panic!("expected a send")
        };
        assert!(has_caller);
        assert_eq!(retry_ms, Some(750));
    }

    #[test]
    fn only_a_reason_that_can_clear_up_is_worth_more_time() {
        for reason in [
            RefuseReason::Fenced,
            RefuseReason::ShuttingDown,
            RefuseReason::Overloaded,
            RefuseReason::MailboxFull,
            RefuseReason::WrongRelease,
            RefuseReason::CannotRun,
        ] {
            assert!(can_clear_up(&SendError::NeverRan(NeverRan::Refused(
                reason
            ))));
        }
        for reason in [
            RefuseReason::LoadFailed,
            RefuseReason::OutOfFiles,
            RefuseReason::AtCapacity,
        ] {
            assert!(!can_clear_up(&SendError::NeverRan(NeverRan::Refused(
                reason
            ))));
        }
        assert!(can_clear_up(&SendError::NeverRan(NeverRan::NoConnection)));
        assert!(!can_clear_up(&SendError::Unknown("broke".into())));
        assert!(!can_clear_up(&SendError::Handler("no".into())));
        assert!(!can_clear_up(&SendError::NeverRan(NeverRan::TooLarge)));
    }
}
