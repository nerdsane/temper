//! What a handler can receive: a message, a `Response` or a `Timer`.
use crate::frame::{self, ResponseBody};
use prost::Message as _;
use std::{fmt, time::Duration};

/// A protobuf value sent to an actor, with the type of its reply. Its name is `prost::Name`'s full name, such as
/// `bank.Credit`, so a rename is a visible change in a `.proto` file and moving the Rust type changes nothing.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a message",
    label = "this needs `impl Message for {Self} {{ type Reply = ...; }}`",
    note = "a message also needs `prost::Message` and `prost::Name`, which `prost-build` writes with `enable_type_names`"
)]
pub trait Message: prost::Message + prost::Name + Default + Send + 'static {
    /// What a handler for this message returns.
    type Reply: prost::Message + Default + Send + 'static;
    /// How long a handler for this message may run. The sender's release decides this during a deploy.
    const LIMIT: Option<Duration> = None;
}

/// A timer's protobuf value, with the same promise about its name as a message has. It is saved with the actor.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a timer payload",
    label = "this needs `impl Payload for {Self} {{}}`",
    note = "a payload also needs `prost::Message` and `prost::Name`, which `prost-build` writes with `enable_type_names`"
)]
pub trait Payload: prost::Message + prost::Name + Default + Send + 'static {}

/// Why a request produced no reply. It holds text because it has crossed the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestError {
    /// The receiver's handler returned this error, and its changes rolled back.
    Handler(String),
    /// No handler ran, so the same request is safe to send again.
    NeverRan(String),
    /// A handler may have run.
    Unknown(String),
    /// The handler ran and its changes stand, and its reply did not decode as `M::Reply`.
    BadReply(String),
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Handler(e) => write!(f, "the handler failed: {e}"),
            Self::NeverRan(e) => write!(f, "no handler ran: {e}"),
            Self::Unknown(e) => write!(f, "a handler may have run: {e}"),
            Self::BadReply(e) => write!(f, "the handler ran and its reply did not decode: {e}"),
        }
    }
}

/// How a request ended, delivered to the actor that made it.
#[derive(Debug)]
pub struct Response<M: Message> {
    /// What the actor passed to `request`, so an error can say which of its requests failed.
    pub label: String,
    /// The reply, or why there is none.
    pub result: std::result::Result<M::Reply, RequestError>,
}

/// A timer that has come due.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer<P: Payload> {
    /// The name it was set under.
    pub name: String,
    /// When it was due, in milliseconds on the wall clock.
    pub deadline_ms: u64,
    /// How many times this timer has failed so far.
    pub attempt: u32,
    /// What it was set with.
    pub payload: P,
}

/// What reaches the table of handlers, with the name already read.
#[derive(Clone, Copy, Debug)]
pub enum Incoming<'a> {
    /// A message's or a `Response`'s encoded value.
    Body(&'a [u8]),
    /// A timer's row.
    Timer {
        /// The name it was set under.
        name: &'a str,
        /// When it was due.
        deadline_ms: u64,
        /// How many times it has failed so far.
        attempt: u32,
        /// Its payload's encoded value.
        payload: &'a [u8],
    },
}

/// Anything `Handler` can take: a message, a `Response<M>` or a `Timer<P>`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be delivered to an actor",
    label = "an actor's list holds messages, `Response<M>` and `Timer<P>`",
    note = "a message needs `impl Message`, and a timer's payload needs `impl Payload`"
)]
pub trait Delivery: Sized + Send + 'static {
    /// What its handler returns.
    type Output: Send;
    /// Its name in a frame, which is stored in saved timers and so has to stay stable.
    fn tag() -> String;
    /// Decode it. A failure here is a handler's error, because an author's types disagree with the bytes.
    ///
    /// # Errors
    /// The bytes do not decode as this type.
    fn decode_from(incoming: Incoming<'_>) -> crate::Result<Self>;
    /// Encode what its handler returned.
    fn encode_output(output: &Self::Output) -> Vec<u8>;
}

fn body(incoming: Incoming<'_>) -> crate::Result<&[u8]> {
    match incoming {
        Incoming::Body(body) => Ok(body),
        Incoming::Timer { name, .. } => {
            Err(format!("timer {name} reached a handler for a message"))
        }
    }
}

impl<M: Message> Delivery for M {
    type Output = M::Reply;
    fn tag() -> String {
        frame::message_tag(&M::full_name())
    }
    fn decode_from(incoming: Incoming<'_>) -> crate::Result<Self> {
        M::decode(body(incoming)?).map_err(|e| e.to_string())
    }
    fn encode_output(output: &M::Reply) -> Vec<u8> {
        output.encode_to_vec()
    }
}

impl<M: Message> Delivery for Response<M> {
    type Output = ();
    fn tag() -> String {
        frame::response_tag(&M::full_name())
    }
    fn decode_from(incoming: Incoming<'_>) -> crate::Result<Self> {
        let frame = ResponseBody::decode(body(incoming)?).map_err(|e| e.to_string())?;
        let result = match frame.kind() {
            frame::ResponseKind::Reply => M::Reply::decode(frame.reply.as_slice())
                .map_err(|e| RequestError::BadReply(e.to_string())),
            frame::ResponseKind::HandlerFailed => Err(RequestError::Handler(frame.error)),
            frame::ResponseKind::NeverRan => Err(RequestError::NeverRan(frame.error)),
            // A kind this build cannot name says nothing about whether a handler ran.
            frame::ResponseKind::Unknown | frame::ResponseKind::Unspecified => {
                Err(RequestError::Unknown(frame.error))
            }
        };
        Ok(Self {
            label: frame.label,
            result,
        })
    }
    fn encode_output((): &()) -> Vec<u8> {
        vec![]
    }
}

impl<P: Payload> Delivery for Timer<P> {
    type Output = ();
    fn tag() -> String {
        frame::timer_tag(&P::full_name())
    }
    fn decode_from(incoming: Incoming<'_>) -> crate::Result<Self> {
        let Incoming::Timer {
            name,
            deadline_ms,
            attempt,
            payload,
        } = incoming
        else {
            return Err(format!("a message reached the handler for {}", Self::tag()));
        };
        Ok(Self {
            name: name.to_owned(),
            deadline_ms,
            attempt,
            payload: P::decode(payload).map_err(|e| e.to_string())?,
        })
    }
    fn encode_output((): &()) -> Vec<u8> {
        vec![]
    }
}
