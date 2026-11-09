//! What an actor's author writes against.
//!
//! Bytes go in and bytes come out. The typed `Handler<M>` API goes on top of this later.
use crate::{Firing, MessageId, Outgoing, TimerChange};
use std::{any::Any, future::Future, sync::Arc};
use temperd_storage::{db::Txn, local::Slot};

type Result<T = ()> = std::result::Result<T, String>;

/// An actor's code. An instance belongs to one activation of the actor on this node.
pub trait Actor: Send + Sized + 'static {
    /// Build the instance from saved state. The `Ctx` here refuses writes, so a rebuild
    /// leaves state as it was, and a hook must cope with tables that do not exist yet.
    fn activate(ctx: &mut Ctx) -> impl Future<Output = Result<Self>> + Send;
    /// Handle one message. The changes made through `ctx` and the messages sent through it
    /// take effect together, and only if this returns `Ok`.
    fn handle(
        &mut self,
        message: Vec<u8>,
        ctx: &mut Ctx,
    ) -> impl Future<Output = Result<Vec<u8>>> + Send;
    /// Run a due timer. An error rolls its changes back and spends a retry. The timer runs at
    /// least once, so it may run again after a crash.
    fn on_timer(&mut self, ctx: &mut Ctx, timer: Timer) -> impl Future<Output = Result> + Send {
        async move {
            let _ = (ctx, timer);
            Err("this actor has no timer handler".to_owned())
        }
    }
    /// A timer has spent its retries, and this is the actor's word of it, at least once. A row under
    /// `GAVE_UP_PREFIX` names the timer until the actor calls [`Ctx::forget_give_up`]. An error rolls
    /// its changes back, and this runs again after the backoff, since nothing has ended the timer yet.
    fn on_give_up(&mut self, ctx: &mut Ctx, timer: Timer) -> impl Future<Output = Result> + Send {
        async move {
            let _ = (ctx, timer);
            Ok(())
        }
    }
}

/// A timer that has come due.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer {
    pub name: String,
    pub deadline_ms: u64,
    /// How many times this timer has failed so far.
    pub attempt: u32,
    pub payload: Vec<u8>,
}

/// What a node's program hands the code of every actor it hosts, as the bucket and the disk are handed to
/// the runtime. The runtime holds it and never reads it, and it outlasts each activation.
pub type NodeValue = Arc<dyn Any + Send + Sync>;

/// How a handler reaches its actor's database and other actors.
///
/// Each call locks the database for that call alone. The lock's guard is not `Send`, so a
/// handler that kept one across an await would not compile, and that is what lets the
/// capturer run while a handler waits:
///
/// ```compile_fail
/// fn must_be_send<T: Send>(_: T) {}
/// fn holds_the_lock(slot: &temperd_storage::local::Slot) {
///     must_be_send(async {
///         let _guard = slot.writer().unwrap();
///         std::future::ready(()).await;
///     });
/// }
/// ```
#[derive(Debug)]
pub struct Ctx {
    actor: String,
    /// The epoch this node holds the actor under.
    epoch: u64,
    slot: Arc<Slot>,
    node_value: NodeValue,
    sends: Vec<Outgoing>,
    read_only: bool,
    change: Option<TimerChange>,
}

impl Ctx {
    /// For a handler, whose transaction the executor has begun.
    #[must_use]
    pub const fn handler(
        actor: String,
        epoch: u64,
        slot: Arc<Slot>,
        node_value: NodeValue,
    ) -> Self {
        Self {
            actor,
            epoch,
            slot,
            node_value,
            sends: vec![],
            read_only: false,
            change: None,
        }
    }
    /// For an activation hook, which may read and nothing else.
    #[must_use]
    pub const fn hook(actor: String, epoch: u64, slot: Arc<Slot>, node_value: NodeValue) -> Self {
        Self {
            actor,
            epoch,
            slot,
            node_value,
            sends: vec![],
            read_only: true,
            change: None,
        }
    }
    #[must_use]
    pub fn actor(&self) -> &str {
        &self.actor
    }
    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }
    /// What this node's program hands the code of its actors.
    #[must_use]
    pub fn node_value(&self) -> &NodeValue {
        &self.node_value
    }
    /// Run one call against the database, with the lock held for the call alone.
    pub fn with<T>(&mut self, f: impl FnOnce(&mut Txn<'_>) -> Result<T>) -> Result<T> {
        self.slot.call(self.read_only, f)
    }
    pub fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.with(|txn| txn.get(key))
    }
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result {
        self.with(|txn| txn.put(key, value))
    }
    pub fn delete(&mut self, key: &[u8]) -> Result {
        self.with(|txn| txn.delete(key))
    }
    pub fn list(&mut self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.with(|txn| txn.list(prefix))
    }
    /// At most `most` rows under `prefix`, from `start` on, in key order, so a page costs what it
    /// returns.
    pub fn list_page(
        &mut self,
        prefix: &[u8],
        start: &[u8],
        most: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.with(|txn| txn.list_page(prefix, start, most))
    }
    /// Run `name` at `deadline_ms` on the wall clock, replacing any timer of that name. It
    /// takes effect only if this handler's other changes do. A failure may retry `retries` times.
    pub fn set_timer(
        &mut self,
        name: &str,
        deadline_ms: u64,
        payload: &[u8],
        retries: u32,
    ) -> Result {
        if deadline_ms > temperd_timers::names::MAX_DEADLINE_MS {
            return Err("a timer's deadline must be within the year 9999".into());
        }
        self.with(|txn| txn.set_timer(name, deadline_ms, payload, retries))
    }
    /// Cancel a timer. It takes effect only if this handler's other changes do.
    pub fn cancel_timer(&mut self, name: &str) -> Result {
        self.with(|txn| txn.cancel_timer(name))
    }
    /// This actor has journaled this timer's give-up, so the record of it goes.
    pub fn forget_give_up(&mut self, name: &str) -> Result {
        self.with(|txn| txn.forget_give_up(name))
    }
    /// A timer's handler succeeded, so its row goes in the same transaction.
    pub(crate) fn fired(&mut self, firing: &Firing) -> Result {
        self.with(|txn| txn.timer_fired(&firing.name, firing.generation))
    }
    /// Read what the open transaction holds, for the executor.
    pub(crate) fn note_change(&mut self) -> Result {
        let (earliest_ms, current) = self.with(|txn| txn.timer_summary())?;
        self.change = Some(TimerChange {
            earliest_ms,
            current,
        });
        Ok(())
    }
    /// What the open transaction held when the handler returned, for the executor.
    #[must_use]
    pub fn take_change(&mut self) -> Option<TimerChange> {
        self.change.take()
    }
    /// Send a message to another actor. It leaves with this handler's changes, or not at all.
    pub fn send(&mut self, to: impl Into<String>, id: MessageId, body: Vec<u8>) {
        self.sends.push(Outgoing {
            to: to.into(),
            id,
            body,
        });
    }
    /// The messages this handler sent, for the executor.
    #[must_use]
    pub fn take_sends(&mut self) -> Vec<Outgoing> {
        std::mem::take(&mut self.sends)
    }
    /// The database this context works on, for the executor.
    #[must_use]
    pub fn slot(&self) -> Arc<Slot> {
        self.slot.clone()
    }
}
