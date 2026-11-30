//! What an author implements, and what the attribute writes.
use crate::{Ctx, Delivery, Incoming, Message, Payload, Response, Timer};
use std::{future::Future, pin::Pin};

/// A future a handler's table returns, which the runtime's threads can move.
pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = crate::Result<T>> + Send + 'a>>;

/// An actor's code. An instance belongs to one activation of the actor on one node.
pub trait Actor: Send + Sized + 'static {
    /// Build the instance from saved state. The context here refuses writes and sends.
    fn activate(ctx: &mut Ctx<Self>) -> impl Future<Output = crate::Result<Self>> + Send;
}

/// The code that runs for one message, `Response<M>` or `Timer<P>`. Its changes, its messages and its timers take effect
/// together, and only if this returns `Ok`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has `{I}` on its list and no handler for it",
    label = "this needs `impl Handler<{I}> for {Self}`",
    note = "a type on the `handles(...)` list needs a handler, and so does a type a send names"
)]
pub trait Handler<I: Delivery>: Actor {
    /// Handle it. An error rolls back the changes, and the next message gets a fresh instance from `activate`.
    fn handle(
        &mut self,
        input: I,
        ctx: &mut Ctx<Self>,
    ) -> impl Future<Output = crate::Result<I::Output>> + Send;
}

/// Says `I` is on the actor's list. Each typed send requires this, and this requires a handler, so a send to a handler off
/// the list does not compile and neither does a listed type with no handler.
///
/// Only the `#[actor]` attribute should write this. Writing it by hand compiles and then fails at run time with no handler
/// found, and the compiler cannot stop that.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not accept `{I}`",
    label = "`{I}` is not on the `handles(...)` list of `{Self}`",
    note = "add it to the list in `#[actor(name = ..., handles(...))]`, and write `impl Handler<{I}> for {Self}`"
)]
pub trait Accepts<I: Delivery>: Handler<I> {}

/// The same bound as `A: Accepts<Self>`, written from the other side. Typed sends use this form because of how the compiler
/// infers. When a send's bound starts from the actor, the compiler tries it before it has read the message's type: with one
/// item on the list it decides the message must be that item and reports a mismatch, and otherwise it reports
/// `Accepts<Response<_>>`, which does not say what to add. Starting from the message, it waits until it knows the type.
/// Nothing but the blanket impls below write these three.
pub trait AcceptedBy<A> {}
impl<I: Delivery, A: Accepts<I>> AcceptedBy<A> for I {}
/// `A: Accepts<Response<Self>>`, starting from the bare message for the reason `AcceptedBy` gives.
pub trait AnsweredTo<A> {}
impl<M: Message, A: Accepts<Response<M>>> AnsweredTo<A> for M {}
/// `A: Accepts<Timer<Self>>`, starting from the bare payload for the reason `AcceptedBy` gives.
pub trait FiredOn<A> {}
impl<P: Payload, A: Accepts<Timer<P>>> FiredOn<A> for P {}

/// The declared name, the state version and the table from names to handlers. The `#[actor]` attribute writes this.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not declared as an actor",
    label = "this needs `#[actor(name = \"...\", handles(...))]` on `{Self}`"
)]
pub trait Registered: Actor {
    /// The name addresses use. Renaming or moving the Rust type leaves it, and every saved actor, where they are.
    const NAME: &'static str;
    /// Raised when saved values or timer payloads gain a field. A missing number reads as zero.
    const STATE_VERSION: u32;
    /// The frame name of each item on the list, in the list's order.
    fn tags() -> Vec<String>;
    /// Decode what came in, run its handler and encode what it returned.
    fn dispatch<'a>(
        &'a mut self,
        tag: &'a str,
        incoming: Incoming<'a>,
        ctx: &'a mut Ctx<Self>,
    ) -> Boxed<'a, Vec<u8>>;
}
