//! What an actor's author writes against.
//!
//! Bytes go in and bytes come out. The typed `Handler<M>` API goes on top of this later.
use crate::{FirePace, Firing, MessageId, Outgoing, TimerChange};
use std::{
    any::Any,
    collections::BTreeMap,
    fmt,
    future::Future,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::Waker,
};
use temperd_storage::{
    db::{Page, Txn},
    failure::{Failure, FailureKind},
    local::{InFiles, Slot},
};

type Result<T = ()> = std::result::Result<T, String>;

/// A value whoever runs the node provides, which every context on that node can reach. This
/// layer does not look inside it.
pub type Shared = Arc<dyn Any + Send + Sync>;

/// What this node's release can run. Messaging asks before any claim or handler, so its refusal proves that nothing ran. An
/// address and a body are opaque to the layers below, so the code that knows their format answers.
pub trait Release: fmt::Debug + Send + Sync {
    /// This node runs the actor at this address.
    fn runs(&self, actor: &str) -> bool;
    /// This node has a handler for this message, at this address. It reads the message's name and nothing else.
    fn knows(&self, actor: &str, body: &[u8]) -> bool;
    /// The actor type at this address, as a lease lists it.
    fn type_of<'a>(&self, actor: &'a str) -> &'a str;
    /// Every actor type this node runs, for its lease.
    fn types(&self) -> Vec<String>;
}

/// An actor's code. An instance belongs to one activation of the actor on this node.
pub trait Actor: Send + Sized + 'static {
    /// What a node's program starts this actor's code with, for every activation of it on that
    /// node. The runtime holds it and never reads it, and it lasts as long as the program does.
    type Given: Default + Send + Sync + 'static;
    /// Build the instance from what its node was given and from saved state. The `Ctx` here
    /// refuses writes and sends, so a rebuild leaves state as it was, and a hook must cope with
    /// tables that do not exist yet.
    fn activate(given: &Self::Given, ctx: &mut Ctx) -> impl Future<Output = Result<Self>> + Send;
    /// What this instance says of how its start went, for whoever runs the node, once
    /// `activate` has made it. The runtime carries it and never reads it.
    fn said_at_start(&self) -> Vec<u8> {
        Vec::new()
    }
    /// How this node keeps this actor's overdue timers to a pace, asked once `activate` has made
    /// the instance. None runs each as soon as it can.
    fn fire_pace(&self) -> Option<FirePace> {
        None
    }
    /// Handle one message. The changes made through `ctx` and the messages sent through it
    /// take effect together, and only if this returns `Ok`.
    fn handle(
        &mut self,
        given: &Self::Given,
        message: Vec<u8>,
        ctx: &mut Ctx,
    ) -> impl Future<Output = Result<Vec<u8>>> + Send;
    /// Run a due timer. An error rolls its changes back and spends a retry. The timer runs at
    /// least once, so it may run again after a crash.
    fn on_timer(
        &mut self,
        given: &Self::Given,
        ctx: &mut Ctx,
        timer: Timer,
    ) -> impl Future<Output = Result> + Send {
        async move {
            let _ = (given, ctx, timer);
            Err("this actor has no timer handler".to_owned())
        }
    }
    /// A timer has spent its retries, and this is the actor's word of it, at least once. A row under
    /// `GAVE_UP_PREFIX` names the timer until the actor calls [`Ctx::forget_give_up`]. An error rolls
    /// its changes back, and this runs again after the backoff, since nothing has ended the timer yet.
    fn on_give_up(
        &mut self,
        given: &Self::Given,
        ctx: &mut Ctx,
        timer: Timer,
    ) -> impl Future<Output = Result> + Send {
        async move {
            let _ = (given, ctx, timer);
            Ok(())
        }
    }
    /// What the run that just returned `Ok` asks to be told with its commit once that commit passes its ownership
    /// check, and never if it does not: like a send, it goes with the run's changes or not at all. The runtime asks
    /// once after each such run, and drops an instance whose run failed, with whatever it held.
    fn told(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    /// What a node with this shared value can run. None says nothing, and the node takes every message.
    #[must_use]
    fn release(shared: &Shared) -> Option<Arc<dyn Release>> {
        let _ = shared;
        None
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

/// One row of a [`NodeBoard`].
pub type BoardRow = (Vec<u8>, Vec<u8>);

/// What one life of a node keeps for the code of its actors, and for whatever drives that node. It is
/// outside every transaction and dies with the process, so nothing on it is durable, and each boot
/// starts with an empty one. The runtime holds it and never reads it.
#[derive(Debug, Default)]
pub struct NodeBoard {
    held: Mutex<BoardHeld>,
}

#[derive(Debug, Default)]
struct BoardHeld {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    waiting: Vec<Waker>,
}

impl NodeBoard {
    fn held(&self) -> MutexGuard<'_, BoardHeld> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
    #[must_use]
    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.held().rows.get(key).cloned()
    }
    pub fn put(&self, key: &[u8], value: &[u8]) {
        self.held().rows.insert(key.to_vec(), value.to_vec());
    }
    /// Takes this row away, and wakes whatever waits on the board to look again.
    pub fn remove(&self, key: &[u8]) {
        let woken = {
            let mut held = self.held();
            held.rows.remove(key);
            std::mem::take(&mut held.waiting)
        };
        woken.into_iter().for_each(Waker::wake);
    }
    /// Every row, in key order.
    #[must_use]
    pub fn rows(&self) -> Vec<BoardRow> {
        let held = self.held();
        let rows = held.rows.iter();
        rows.map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
    /// Wakes this the next time a row is taken away.
    pub fn wake_me(&self, waker: &Waker) {
        self.held().waiting.push(waker.clone());
    }
}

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
    now_ms: u64,
    shared: Shared,
    board: Arc<NodeBoard>,
    sends: Vec<Outgoing>,
    read_only: bool,
    change: Option<TimerChange>,
    /// An activation's hook has yet to read, so what its connection holds cached is what a restore's check or anyone
    /// else read, and what the disk holds now is what this start is to say of.
    forgets_first: bool,
    /// What the last failure of its store came to.
    store_failure: Option<FailureKind>,
}

impl Ctx {
    /// For a handler, whose transaction the executor has begun.
    #[must_use]
    pub const fn handler(
        actor: String,
        epoch: u64,
        slot: Arc<Slot>,
        now_ms: u64,
        shared: Shared,
        board: Arc<NodeBoard>,
    ) -> Self {
        Self {
            actor,
            epoch,
            slot,
            now_ms,
            shared,
            board,
            sends: vec![],
            read_only: false,
            change: None,
            forgets_first: false,
            store_failure: None,
        }
    }
    /// For an activation hook, which may read and nothing else.
    #[must_use]
    pub const fn hook(
        actor: String,
        epoch: u64,
        slot: Arc<Slot>,
        now_ms: u64,
        shared: Shared,
        board: Arc<NodeBoard>,
    ) -> Self {
        Self {
            actor,
            epoch,
            slot,
            now_ms,
            shared,
            board,
            sends: vec![],
            read_only: true,
            change: None,
            forgets_first: true,
            store_failure: None,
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
    /// The wall clock when this run started, in milliseconds since 1970. It stays the same for
    /// the whole run, and a simulated run reproduces it.
    #[must_use]
    pub const fn now_ms(&self) -> u64 {
        self.now_ms
    }
    /// The value whoever runs this node provided.
    #[must_use]
    pub const fn shared(&self) -> &Shared {
        &self.shared
    }
    /// What this life of the node keeps for its actors' code.
    #[must_use]
    pub fn board(&self) -> &NodeBoard {
        &self.board
    }
    /// What the last failure of its store came to, if one has failed this handler or hook.
    #[must_use]
    pub const fn store_failure(&self) -> Option<FailureKind> {
        self.store_failure
    }
    /// How far this actor's database is in files on the bucket for this run (S-LOG-10; v2's own patch,
    /// t-v2-delete-starts-a-file): what its slot was told of the files this epoch's holder stored. A run takes a row out
    /// that a commit through `stored` wrote and need not wait for a file to hold it.
    pub fn in_files(&self) -> Result<InFiles> {
        self.slot
            .in_files(self.epoch)
            .map_err(|failure| failure.said)
    }
    /// Run one call against the database, with the lock held for the call alone.
    pub fn with<T>(
        &mut self,
        f: impl FnOnce(&mut Txn<'_>) -> std::result::Result<T, Failure>,
    ) -> Result<T> {
        let forgotten = if std::mem::take(&mut self.forgets_first) {
            self.slot.forget_cached_pages()
        } else {
            Ok(())
        };
        forgotten
            .and_then(|()| self.slot.call(self.read_only, f))
            .map_err(|failure| {
                self.store_failure = Some(failure.kind);
                failure.said
            })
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
    /// At most `limit` rows under a prefix, from `start` on, at the cost of those rows alone.
    pub fn list_page(&mut self, prefix: &[u8], start: &[u8], limit: usize) -> Result<Page> {
        self.with(|txn| txn.list_page(prefix, start, limit))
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
    /// A read-only context refuses, because a hook has no changes for it to leave with.
    pub fn send(&mut self, to: impl Into<String>, id: MessageId, body: Vec<u8>) -> Result {
        self.send_outgoing(Outgoing {
            to: to.into(),
            id,
            body,
            limit_ms: None,
            kept: None,
        })
    }
    /// `send`, for a message with a limit or a kept value.
    pub fn send_outgoing(&mut self, message: Outgoing) -> Result {
        if self.read_only {
            return Err("this context is read-only".into());
        }
        self.sends.push(message);
        Ok(())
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
