//! The context a handler receives. It holds Execution's context for the handler's run and adds types, so a request with no
//! handler for its `Response`, or a timer with no handler, does not compile.
use crate::{
    AcceptedBy, Actor, ActorRef, AnsweredTo, Delivery, FiredOn, Message, Payload, Registered,
    Response, Timer, dispatch, frame, requests,
};
use std::{
    any::{Any, TypeId, type_name},
    collections::BTreeMap,
    fmt,
    marker::PhantomData,
    ops::Add,
    sync::Arc,
    time::Duration,
};
use temperd_execution::{Outgoing, actor::Ctx as Inner};

/// A time on the wall clock, in milliseconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp(pub u64);

impl Add<Duration> for Timestamp {
    type Output = Self;
    fn add(self, by: Duration) -> Self {
        Self(
            self.0
                .saturating_add(u64::try_from(by.as_millis()).unwrap_or(u64::MAX)),
        )
    }
}

/// Values the author provided at start, by type.
#[derive(Default)]
pub struct Deps(BTreeMap<TypeId, Arc<dyn Any + Send + Sync>>);

impl fmt::Debug for Deps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Deps({} values)", self.0.len())
    }
}

impl Deps {
    /// Provide a value. A second value of one type replaces the first.
    pub fn provide<T: Any + Send + Sync>(&mut self, value: T) {
        self.0.insert(TypeId::of::<T>(), Arc::new(value));
    }
    /// `provide`, for a value already shared.
    pub(crate) fn provide_arc<T: Any + Send + Sync>(&mut self, value: Arc<T>) {
        self.0.insert(TypeId::of::<T>(), value);
    }
    /// The value of this type, for a harness. A handler uses `Ctx::dep`.
    #[doc(hidden)]
    #[must_use]
    pub fn get<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.0
            .get(&TypeId::of::<T>())
            .cloned()
            .and_then(|v| v.downcast().ok())
    }
}

/// How a handler reaches its actor's saved values, other actors, timers and the time. It names its actor, so that the
/// compiler can check what it asks for.
pub struct Ctx<A> {
    inner: Inner,
    read_only: bool,
    next_send: u64,
    actor: PhantomData<fn() -> A>,
}

impl<A> fmt::Debug for Ctx<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ctx")
            .field("actor", &self.inner.actor())
            .field("now_ms", &self.inner.now_ms())
            .finish_non_exhaustive()
    }
}

impl<A: Actor> Ctx<A> {
    /// For a handler, around the context Execution made for it.
    #[doc(hidden)]
    #[must_use]
    pub const fn for_handler(inner: Inner) -> Self {
        Self {
            inner,
            read_only: false,
            next_send: 0,
            actor: PhantomData,
        }
    }
    /// For `activate`, where a send returns an error.
    #[doc(hidden)]
    #[must_use]
    pub const fn for_activate(inner: Inner) -> Self {
        Self {
            inner,
            read_only: true,
            next_send: 0,
            actor: PhantomData,
        }
    }
    /// Execution's context, for the dispatcher to put back on every path.
    #[doc(hidden)]
    pub fn into_inner(self) -> Inner {
        self.inner
    }
    /// This actor's saved values.
    pub const fn kv(&mut self) -> Kv<'_> {
        Kv {
            inner: &mut self.inner,
        }
    }
    /// The address of an actor, by its key.
    #[must_use]
    pub fn actor<B: Registered>(&self, key: &str) -> ActorRef<B> {
        ActorRef::new(key)
    }
    /// This actor's own address.
    #[must_use]
    pub fn address(&self) -> &str {
        self.inner.actor()
    }
    /// The time, fixed when the handler started, so a handler sees one time and a simulated run stays reproducible.
    #[must_use]
    pub const fn now(&self) -> Timestamp {
        Timestamp(self.inner.now_ms())
    }
    /// A value the author provided at start.
    ///
    /// # Errors
    /// Nothing of this type was provided, so this handler fails.
    pub fn dep<T: Any + Send + Sync>(&self) -> crate::Result<Arc<T>> {
        self.inner
            .shared()
            .downcast_ref::<Deps>()
            .and_then(Deps::get::<T>)
            .ok_or_else(|| format!("nothing of type {} was provided at start", type_name::<T>()))
    }
    fn checked(&self, what: &str) -> crate::Result {
        if self.read_only {
            return Err(format!(
                "{what} is not allowed in `activate`, and the message would be lost"
            ));
        }
        Ok(())
    }
    /// What a send or a request checks before it leaves. A node running under a `System` knows its actor types.
    fn may_reach<B: Registered>(&self, to: &ActorRef<B>) -> crate::Result {
        to.fits()?;
        if let Some(table) = dispatch::table_in(&self.inner)
            && !table.runs(B::NAME)
        {
            return Err(format!("this node did not register {}", B::NAME));
        }
        Ok(())
    }
    /// A message leaving under the next of this run's numbers, with its limit.
    fn leave<M: Message>(
        &mut self,
        to: &str,
        body: Vec<u8>,
        kept: Option<Vec<u8>>,
    ) -> crate::Result {
        if let Some(table) = dispatch::table_in(&self.inner)
            && body.len() > table.message_limit()
        {
            return Err(format!(
                "a message of {} bytes is over the limit of {} bytes, and nothing left",
                body.len(),
                table.message_limit()
            ));
        }
        self.next_send += 1;
        self.inner.send_outgoing(Outgoing {
            to: to.to_owned(),
            id: self.next_send,
            body,
            limit_ms: M::LIMIT.map(|limit| u64::try_from(limit.as_millis()).unwrap_or(u64::MAX)),
            kept,
        })
    }
    /// Deliver a message and drop its reply. It leaves with this handler's changes, or not at all.
    ///
    /// Leaving is not arriving. After the commit it can still be lost, to a broken connection or a crash of this node, and
    /// nothing hears of that but a count. A message that has to arrive needs a timer that sends it again and a receiver that
    /// recognises a repeat.
    ///
    /// # Errors
    /// This is `activate`, the address or the message is over its limit, or this node did not register that actor type.
    pub fn send<B, M>(&mut self, to: ActorRef<B>, message: M) -> crate::Result
    where
        B: Registered,
        M: Message + Delivery + AcceptedBy<B>,
    {
        self.checked("a send")?;
        self.may_reach(&to)?;
        let body = frame::encode(&<M as Delivery>::tag(), &message.encode_to_vec())?;
        self.leave::<M>(to.address(), body, None)
    }
    /// Deliver a message, and bring how it ended back to this actor as a `Response<M>` under this label. Both leave with this
    /// handler's changes, or not at all.
    ///
    /// A `Response` usually arrives, and it says whether a handler ran. It is not promised: a crash of this node loses the
    /// request and its `Response` with it, and a `Response` that cannot get through within its budget is dropped. An actor
    /// that must finish the work also sets a timer, as the transfer does, and the receiver recognises a repeat.
    ///
    /// # Errors
    /// This is `activate`, the address or the message is over its limit, or this node did not register that actor type.
    pub fn request<B, M>(&mut self, to: ActorRef<B>, label: &str, message: M) -> crate::Result
    where
        B: Registered,
        M: Message + Delivery + AcceptedBy<B> + AnsweredTo<A>,
    {
        self.checked("a request")?;
        self.may_reach(&to)?;
        let body = frame::encode(&<M as Delivery>::tag(), &message.encode_to_vec())?;
        let kept = requests::keep(&<Response<M> as Delivery>::tag(), label)?;
        self.leave::<M>(to.address(), body, Some(kept))
    }
    /// Run a timer at this time, replacing any timer of this name. It takes effect only if this handler's other changes do,
    /// and a failure may retry `retries` times.
    ///
    /// # Errors
    /// The database refused it, or the deadline is out of range.
    pub fn set_timer<P>(
        &mut self,
        name: &str,
        deadline: Timestamp,
        payload: P,
        retries: u32,
    ) -> crate::Result
    where
        P: Payload + FiredOn<A>,
    {
        let body = frame::encode(&<Timer<P> as Delivery>::tag(), &payload.encode_to_vec())?;
        self.inner.set_timer(name, deadline.0, &body, retries)
    }
    /// Cancel a timer. It takes effect only if this handler's other changes do.
    ///
    /// # Errors
    /// The database refused it.
    pub fn cancel_timer(&mut self, name: &str) -> crate::Result {
        self.inner.cancel_timer(name)
    }
}

/// An actor's saved protobuf values, under string keys, in the handler's transaction.
#[derive(Debug)]
pub struct Kv<'a> {
    inner: &'a mut Inner,
}

impl Kv<'_> {
    /// Read a saved value.
    ///
    /// # Errors
    /// The database failed, or the value does not decode as `T`.
    pub fn get<T: prost::Message + Default>(&mut self, key: &str) -> crate::Result<Option<T>> {
        self.inner
            .get(key.as_bytes())?
            .map(|bytes| T::decode(bytes.as_slice()).map_err(|e| e.to_string()))
            .transpose()
    }
    /// Save a value.
    ///
    /// # Errors
    /// The database failed, as it does for a read-only context.
    pub fn put<T: prost::Message>(&mut self, key: &str, value: &T) -> crate::Result {
        self.inner.put(key.as_bytes(), &value.encode_to_vec())
    }
    /// Delete a value.
    ///
    /// # Errors
    /// The database failed, as it does for a read-only context.
    pub fn delete(&mut self, key: &str) -> crate::Result {
        self.inner.delete(key.as_bytes())
    }
    /// The keys and encoded values under a prefix.
    ///
    /// # Errors
    /// The database failed.
    pub fn list(&mut self, prefix: &str) -> crate::Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.inner.list(prefix.as_bytes())
    }
}
