//! Typed addresses.
use crate::{AcceptedBy, Call, Delivery, Message, Registered, system::Node};
use std::{fmt, marker::PhantomData, sync::Arc};

/// The most bytes an address may hold. `actor_segment` percent-encodes an address for the bucket, which can triple its
/// size, and an S3 key stops at 1,024 bytes.
pub const MAX_ADDRESS_BYTES: usize = 256;

/// An address that says which actor type it reaches, so a send through it can be checked.
pub struct ActorRef<A> {
    address: String,
    /// The node this reference can call through, if it came from a `System`.
    node: Option<Arc<Node>>,
    actor: PhantomData<fn() -> A>,
}

impl<A> fmt::Debug for ActorRef<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ActorRef({})", self.address)
    }
}
impl<A> Clone for ActorRef<A> {
    fn clone(&self) -> Self {
        Self {
            address: self.address.clone(),
            node: self.node.clone(),
            actor: PhantomData,
        }
    }
}

impl<A: Registered> ActorRef<A> {
    /// The actor of this type with this key. Its address depends only on the declared name and the key.
    #[must_use]
    pub fn new(key: &str) -> Self {
        Self {
            address: format!("{}/{key}", A::NAME),
            node: None,
            actor: PhantomData,
        }
    }
    pub(crate) fn through(key: &str, node: Arc<Node>) -> Self {
        Self {
            node: Some(node),
            ..Self::new(key)
        }
    }
    /// Send a message and wait for its reply. Nothing is sent until the returned future is first polled. This works on a
    /// reference from `System::actor`. A handler has `Ctx::send` and `Ctx::request`, because it cannot wait for a reply.
    pub fn send<M>(&self, message: M) -> Call<M>
    where
        M: Message + Delivery + AcceptedBy<A>,
    {
        Call::new(
            self.node.clone(),
            A::NAME,
            self.address.clone(),
            self.fits().is_ok(),
            message,
        )
    }
}

impl<A> ActorRef<A> {
    /// `<name>/<key>`.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }
    /// A send checks this before anything leaves.
    pub(crate) fn fits(&self) -> crate::Result {
        if self.address.len() > MAX_ADDRESS_BYTES {
            return Err(format!(
                "the address {}... holds {} bytes, over the limit of {MAX_ADDRESS_BYTES}",
                self.address.chars().take(32).collect::<String>(),
                self.address.len()
            ));
        }
        Ok(())
    }
}
