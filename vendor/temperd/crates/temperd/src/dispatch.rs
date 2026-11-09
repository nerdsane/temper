//! Execution runs one Rust type on a node and sees bytes. `Dispatch` is that type: it holds an instance of whichever actor type
//! an address names, and routes each frame to its handler.
//!
//! The typed `Ctx<A>` owns Execution's context, and Execution lends it to each run. A borrowing `Ctx<'_, A>` would put a lifetime
//! in every handler's signature, and an `async fn` cannot leave that one out (E0726). So a run moves the real context into the
//! typed one, leaves a stand-in behind, and puts the real one back before it returns. A panic or a cancel skips that, and then
//! Execution throws the context away unread, as it does on every failure.
use crate::{Boxed, Ctx, Deps, Incoming, Registered, frame};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use temperd_execution::actor::{Actor, Ctx as Inner, Release, Shared, Timer};

/// What a reply leaves under the limit on a message, for what its `Response` adds: the frame's name and the actor's label.
pub const REPLY_ROOM: usize = 4 * 1024;
/// How long a timer whose payload this build cannot name waits before it comes due again.
pub(crate) const POSTPONE_MS: u64 = 60_000;

/// An instance of some actor type.
trait Instance: Send {
    fn run<'a>(
        &'a mut self,
        tag: &'a str,
        incoming: Incoming<'a>,
        inner: &'a mut Inner,
    ) -> Boxed<'a, Vec<u8>>;
}

struct Typed<A>(A);

impl<A: Registered> Instance for Typed<A> {
    fn run<'a>(
        &'a mut self,
        tag: &'a str,
        incoming: Incoming<'a>,
        inner: &'a mut Inner,
    ) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let stand_in = Inner::handler(
                inner.actor().to_owned(),
                inner.epoch(),
                inner.slot(),
                inner.now_ms(),
                inner.shared().clone(),
                Arc::default(),
            );
            let mut ctx = Ctx::<A>::for_handler(std::mem::replace(inner, stand_in));
            let result = self.0.dispatch(tag, incoming, &mut ctx).await;
            *inner = ctx.into_inner();
            result
        })
    }
}

type Build = for<'a> fn(&'a mut Inner) -> Boxed<'a, Box<dyn Instance>>;

fn build<A: Registered>(inner: &mut Inner) -> Boxed<'_, Box<dyn Instance>> {
    Box::pin(async move {
        let stand_in = Inner::hook(
            inner.actor().to_owned(),
            inner.epoch(),
            inner.slot(),
            inner.now_ms(),
            inner.shared().clone(),
            Arc::default(),
        );
        let mut ctx = Ctx::<A>::for_activate(std::mem::replace(inner, stand_in));
        let built = A::activate(&mut ctx).await;
        *inner = ctx.into_inner();
        let instance: Box<dyn Instance> = Box::new(Typed(built?));
        Ok(instance)
    })
}

struct Entry {
    tags: BTreeSet<String>,
    build: Build,
}

/// How many frames arrived that this node has no handler for, which a rolling deploy can cause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnknownNames {
    /// Messages, each of which failed as a handler error.
    pub messages: u64,
    /// Timers, each of which was set again for later.
    pub timers: u64,
    /// Actor types this node was asked to load. Messaging refuses these before a claim, so this stays zero.
    pub types: u64,
}

/// The actor types this node runs. It is one of the values in `Deps`, under a type only this crate can name, so a context
/// reaches it the way a handler reaches what the author provided, and an author cannot ask for it.
pub(crate) struct Table {
    entries: BTreeMap<&'static str, Arc<Entry>>,
    /// The most bytes Messaging carries in one body, on this node.
    message_limit: usize,
    unknown_messages: AtomicU64,
    unknown_timers: AtomicU64,
    unknown_types: AtomicU64,
}

impl Table {
    pub(crate) fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            message_limit: temperd_messaging::Config::default().max_message_bytes,
            unknown_messages: AtomicU64::new(0),
            unknown_timers: AtomicU64::new(0),
            unknown_types: AtomicU64::new(0),
        }
    }
    pub(crate) fn register<A: Registered>(&mut self) {
        self.entries.insert(
            A::NAME,
            Arc::new(Entry {
                tags: A::tags().into_iter().collect(),
                build: build::<A>,
            }),
        );
    }
    pub(crate) const fn set_message_limit(&mut self, limit: usize) {
        self.message_limit = limit;
    }
    pub(crate) const fn message_limit(&self) -> usize {
        self.message_limit
    }
    pub(crate) fn runs(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }
    pub(crate) fn unknown_names(&self) -> UnknownNames {
        UnknownNames {
            messages: self.unknown_messages.load(Ordering::Relaxed),
            timers: self.unknown_timers.load(Ordering::Relaxed),
            types: self.unknown_types.load(Ordering::Relaxed),
        }
    }
}

impl fmt::Debug for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Table")
            .field("types", &self.entries.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// An address is `<name>/<key>`, and a name holds no slash.
fn type_of(actor: &str) -> &str {
    actor.split('/').next().unwrap_or_default()
}

impl Release for Table {
    fn runs(&self, actor: &str) -> bool {
        self.entries.contains_key(type_of(actor))
    }
    /// The name sits in a plain prefix, so a body of any size costs the same. A body with no frame goes on, and its handler
    /// fails with what is wrong with it, as it would have.
    fn knows(&self, actor: &str, body: &[u8]) -> bool {
        let Some(entry) = self.entries.get(type_of(actor)) else {
            return false;
        };
        frame::decode(body).map_or(true, |(tag, _)| entry.tags.contains(tag))
    }
    fn type_of<'a>(&self, actor: &'a str) -> &'a str {
        type_of(actor)
    }
    fn types(&self) -> Vec<String> {
        self.entries.keys().map(|name| (*name).to_owned()).collect()
    }
}

/// How many frames reached the nodes that share this value with no handler, for a harness that runs `Dispatch` by itself.
#[doc(hidden)]
#[must_use]
pub fn unknown_names_in(shared: &Shared) -> UnknownNames {
    shared
        .downcast_ref::<Deps>()
        .and_then(Deps::get::<Table>)
        .map_or_else(UnknownNames::default, |table| table.unknown_names())
}

/// The table a context reaches, if a `System` or a test made one.
pub(crate) fn table_in(inner: &Inner) -> Option<Arc<Table>> {
    inner
        .shared()
        .downcast_ref::<Deps>()
        .and_then(Deps::get::<Table>)
}

/// What a node's `Runtime` runs: one instance of some registered actor type, built from the type its address names.
pub struct Dispatch {
    instance: Box<dyn Instance>,
    entry: Arc<Entry>,
    table: Arc<Table>,
}

impl fmt::Debug for Dispatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dispatch")
            .field("items", &self.entry.tags.len())
            .finish_non_exhaustive()
    }
}

impl Actor for Dispatch {
    type Given = ();
    /// Messaging refuses an address naming a type this node did not register before any claim, so reaching the error here
    /// is a bug in the library. Its sender hears `LoadFailed`, which says no handler ran.
    async fn activate(_given: &(), ctx: &mut Inner) -> Result<Self, String> {
        let table = table_in(ctx).ok_or("this node has no table of actor types")?;
        let name = ctx.actor().split('/').next().unwrap_or_default().to_owned();
        let Some(entry) = table.entries.get(name.as_str()).cloned() else {
            table.unknown_types.fetch_add(1, Ordering::Relaxed);
            return Err(format!(
                "this node did not register the actor type {name:?}"
            ));
        };
        let instance = (entry.build)(ctx).await?;
        Ok(Self {
            instance,
            entry,
            table,
        })
    }

    /// Messaging refuses a name this actor does not list before it gets here, so reaching this is a bug in the library, or a
    /// message that was already on its way as an owner went back a release. It fails as a handler error, before any of the
    /// author's code runs and with nothing changed, and it is counted in `UnknownNames`.
    async fn handle(
        &mut self,
        _: &(),
        message: Vec<u8>,
        ctx: &mut Inner,
    ) -> Result<Vec<u8>, String> {
        let (tag, value) = frame::decode(&message)?;
        if !self.entry.tags.contains(tag) {
            self.table.unknown_messages.fetch_add(1, Ordering::Relaxed);
            return Err(format!("{} has no handler for {tag}", ctx.actor()));
        }
        let reply = self.instance.run(tag, Incoming::Body(value), ctx).await?;
        // The transport would refuse it after the commit, so its changes would stand and the sender would hear unknown. Its
        // `Response` also has to fit, which is why it stops short of the limit.
        let most = self.table.message_limit.saturating_sub(REPLY_ROOM);
        if reply.len() > most {
            return Err(format!(
                "a reply of {} bytes is over the limit of {most} bytes",
                reply.len()
            ));
        }
        Ok(reply)
    }

    /// A payload this build cannot name may be a timer from a newer release, and failing would spend its retries. It is set
    /// again for later with the retries it had, which resets its attempt count, and the row stays because the name was set
    /// again.
    async fn on_timer(&mut self, _: &(), ctx: &mut Inner, timer: Timer) -> Result<(), String> {
        let (tag, value) = frame::decode(&timer.payload)?;
        if !self.entry.tags.contains(tag) {
            self.table.unknown_timers.fetch_add(1, Ordering::Relaxed);
            let retries = ctx
                .with(|txn| txn.timer(&timer.name))?
                .map_or(0, |row| row.retries_left);
            let deadline = ctx.now_ms().saturating_add(POSTPONE_MS);
            return ctx.set_timer(&timer.name, deadline, &timer.payload, retries);
        }
        let incoming = Incoming::Timer {
            name: &timer.name,
            deadline_ms: timer.deadline_ms,
            attempt: timer.attempt,
            payload: value,
        };
        self.instance.run(tag, incoming, ctx).await.map(drop)
    }

    /// What this node's table of actor types says it can run.
    fn release(shared: &Shared) -> Option<Arc<dyn Release>> {
        let table = shared.downcast_ref::<Deps>()?.get::<Table>()?;
        Some(table)
    }
}
