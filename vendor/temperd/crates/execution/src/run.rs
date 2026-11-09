//! The handler future and its panic boundary.
//!
//! A handler's future holds the instance by value and gives it back only on success. After
//! an error, a panic or a cancel the executor has no instance, so the next handler cannot
//! start without a rebuild.
use crate::actor::{Actor, Ctx, Timer};
use crate::{Firing, LibraryRun, POINTER_KEY, READ_POINTER, RunResult, TimerChange};
use std::{
    any::Any,
    future::Future,
    panic::{AssertUnwindSafe, catch_unwind},
    pin::Pin,
    task::{Context, Poll},
};
use temperd_ownership::Now;
use temperd_storage::{db::TimerRow, failure::Failure, local::Saved, local::Slot};
use temperd_timers::{Timers, names};

/// A handler that returned: the instance, what it sent and its reply, or what went wrong.
pub type Finished<A> = Result<(A, Ctx, Vec<u8>), (Ctx, String)>;

/// A panic's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panicked(pub String);

/// Catches a panic at each poll, so one handler's panic stays in that handler. This is a
/// future rather than a task's own boundary, so a simulator's poll and a runtime's task
/// behave the same.
#[derive(Debug)]
pub struct CatchPanic<F> {
    future: Pin<Box<F>>,
}

impl<F: Future> CatchPanic<F> {
    pub fn new(future: F) -> Self {
        Self {
            future: Box::pin(future),
        }
    }
}

impl<F: Future> Future for CatchPanic<F> {
    type Output = Result<F::Output, Panicked>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let future = self.future.as_mut();
        match catch_unwind(AssertUnwindSafe(|| future.poll(cx))) {
            Ok(Poll::Pending) => Poll::Pending,
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Err(payload) => Poll::Ready(Err(Panicked(message(payload.as_ref())))),
        }
    }
}

fn message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a handler panicked".to_owned())
}

/// The future of one handler.
pub fn start<A: Actor>(
    mut instance: A,
    given: std::sync::Arc<A::Given>,
    message: Vec<u8>,
    mut ctx: Ctx,
) -> CatchPanic<impl Future<Output = Finished<A>> + Send> {
    CatchPanic::new(async move {
        if message == READ_POINTER {
            return match ctx.get(POINTER_KEY) {
                Ok(pointer) => Ok((instance, ctx, pointer.unwrap_or_default())),
                Err(error) => Err((ctx, error)),
            };
        }
        match instance.handle(&given, message, &mut ctx).await {
            Ok(reply) => match ctx.note_change() {
                Ok(()) => Ok((instance, ctx, reply)),
                Err(error) => Err((ctx, error)),
            },
            // The instance drops here.
            Err(error) => Err((ctx, error)),
        }
    })
}

/// The future of one firing. A success deletes the row in the handler's transaction, unless the
/// handler set the name again.
pub fn fire<A: Actor>(
    mut instance: A,
    given: std::sync::Arc<A::Given>,
    row: TimerRow,
    mut ctx: Ctx,
) -> CatchPanic<impl Future<Output = Finished<A>> + Send> {
    CatchPanic::new(async move {
        let firing = Firing {
            name: row.name.clone(),
            generation: row.generation,
        };
        let gave_up = row.gave_up;
        let timer = Timer {
            name: row.name,
            deadline_ms: row.deadline_ms,
            attempt: row.attempt,
            payload: row.payload,
        };
        let ran = if gave_up {
            instance.on_give_up(&given, &mut ctx, timer).await
        } else {
            instance.on_timer(&given, &mut ctx, timer).await
        };
        let done = match ran {
            Ok(()) => ctx.fired(&firing).and_then(|()| ctx.note_change()),
            Err(error) => Err(error),
        };
        match done {
            Ok(()) => Ok((instance, ctx, vec![])),
            Err(error) => Err((ctx, error)),
        }
    })
}

/// What a database holds about timers right now.
pub fn read_change(slot: &Slot) -> Result<TimerChange, Failure> {
    let (earliest_ms, current) = slot.call(true, |txn| txn.timer_summary())?;
    Ok(TimerChange {
        earliest_ms,
        current,
    })
}

/// Begin a timer run and choose its row inside the transaction, so a timer cancelled or replaced
/// since the core last looked does not run. Without a row, the run has nothing to do.
pub fn begin_firing(slot: &Slot, now_ms: u64) -> Result<Option<TimerRow>, String> {
    slot.begin()?;
    Ok(slot.call(false, |txn| txn.next_due_timer(now_ms))?)
}

/// One library run's work, with its transaction left open for the commit. Run on disk work.
pub fn library(
    slot: &Slot,
    run: &LibraryRun,
    now: Now,
) -> Result<(RunResult, TimerChange), String> {
    slot.begin()?;
    let result = match run {
        LibraryRun::Retry(firing) => {
            slot.call(false, |txn| {
                if let Some(row) = txn
                    .timer(&firing.name)?
                    .filter(|row| row.generation == firing.generation)
                {
                    let wait = names::backoff_ms(u64::from(row.attempt));
                    let deadline = now.wall_ms.saturating_add(wait);
                    let attempts = row.attempt.saturating_add(1);
                    if row.gave_up {
                        txn.timer_give_up(&firing.name, firing.generation, attempts, deadline)?;
                    } else if row.retries_left == 0 {
                        // The actor hears of it next, so it comes due now.
                        txn.timer_give_up(&firing.name, firing.generation, attempts, now.wall_ms)?;
                    } else {
                        txn.timer_retry(&firing.name, firing.generation, deadline)?;
                    }
                }
                Ok(())
            })?;
            RunResult::Ok(vec![])
        }
        LibraryRun::Reconcile => {
            if Timers::needs_reconcile(&summary(slot)?, now) {
                RunResult::Ok(vec![])
            } else {
                RunResult::NothingDue
            }
        }
        LibraryRun::Cleanup { entry } => {
            if summary(slot)?.current.as_deref() == Some(entry) {
                RunResult::NothingDue
            } else {
                RunResult::Ok(vec![])
            }
        }
    };
    Ok((result, summary(slot)?))
}

/// What the open transaction holds.
pub fn summary(slot: &Slot) -> Result<TimerChange, String> {
    let (earliest_ms, current) = slot.call(false, |txn| txn.timer_summary())?;
    Ok(TimerChange {
        earliest_ms,
        current,
    })
}

/// A run's commit, with the name of the entry it relies on written just before it.
pub fn save(slot: &Slot, current: Option<&Option<String>>) -> Result<Saved, String> {
    if let Some(current) = current {
        slot.call(false, |txn| txn.set_current_entry(current.as_deref()))?;
    }
    Ok(slot.save()?)
}

/// What a hook that panicked ended with, which says it was a panic and not any other way a hook ends.
pub fn hook_panicked(message: &str) -> String {
    format!("panicked: {message}")
}

/// The future of one activation hook.
pub fn activate<A: Actor>(
    given: std::sync::Arc<A::Given>,
    mut ctx: Ctx,
) -> CatchPanic<impl Future<Output = Result<A, String>> + Send> {
    CatchPanic::new(async move { A::activate(&given, &mut ctx).await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, task::Waker};

    fn poll_once<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
        future.poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn a_panic_at_any_poll_becomes_a_value() {
        let mut first = Box::pin(CatchPanic::new(async { panic!("at once") }));
        assert_eq!(
            poll_once::<CatchPanic<_>>(first.as_mut()).map(|r: Result<(), _>| r),
            Poll::Ready(Err(Panicked("at once".into())))
        );
        let mut later = Box::pin(CatchPanic::new(async {
            let mut yielded = false;
            std::future::poll_fn(move |_| {
                if yielded {
                    Poll::Ready(())
                } else {
                    yielded = true;
                    Poll::Pending
                }
            })
            .await;
            panic!("{}", String::from("later"));
        }));
        assert_eq!(
            poll_once::<CatchPanic<_>>(later.as_mut()).map(|r: Result<(), _>| r),
            Poll::Pending
        );
        assert_eq!(
            poll_once::<CatchPanic<_>>(later.as_mut()).map(|r: Result<(), _>| r),
            Poll::Ready(Err(Panicked("later".into())))
        );
    }

    #[test]
    fn a_handler_future_is_send() {
        fn must_be_send<T: Send>(_: &T) {}
        struct Nothing;
        impl Actor for Nothing {
            type Given = ();
            async fn activate(_: &(), _: &mut Ctx) -> Result<Self, String> {
                Ok(Self)
            }
            async fn handle(&mut self, _: &(), _: Vec<u8>, _: &mut Ctx) -> Result<Vec<u8>, String> {
                Ok(vec![])
            }
        }
        fn check(slot: Arc<temperd_storage::local::Slot>) {
            let ctx = Ctx::handler("a".into(), 1, slot, 0, Arc::new(()), Arc::default());
            must_be_send(&start(Nothing, Arc::default(), vec![], ctx));
        }
        let _ = check;
    }
}
