//! What travels as bytes. Messaging's body is opaque, so the library frames each message and timer payload with its name.
//! The name sits in a plain prefix so that a check can read it without decoding a body of up to 4 MiB.
//!
//! ```text
//! Frame:  2 bytes name length, big-endian, then the name, then the encoded value
//!   name is m:<message name>, r:<message name> or t:<payload name>
//! ```
//!
//! These formats are stored, in saved timers, so they get the same care as Messaging's wire format.

const MESSAGE: &str = "m:";
const RESPONSE: &str = "r:";
const TIMER: &str = "t:";

pub(crate) fn message_tag(name: &str) -> String {
    format!("{MESSAGE}{name}")
}
pub(crate) fn response_tag(name: &str) -> String {
    format!("{RESPONSE}{name}")
}
pub(crate) fn timer_tag(name: &str) -> String {
    format!("{TIMER}{name}")
}

/// Put a tag in front of an encoded value.
///
/// # Errors
/// The tag does not fit its two-byte length.
pub fn encode(tag: &str, value: &[u8]) -> crate::Result<Vec<u8>> {
    let length =
        u16::try_from(tag.len()).map_err(|_| format!("the name {tag} is over 65,535 bytes"))?;
    let mut out = Vec::with_capacity(2 + tag.len() + value.len());
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(tag.as_bytes());
    out.extend_from_slice(value);
    Ok(out)
}

/// Read a frame's tag and value.
///
/// # Errors
/// The bytes are too short to hold what their length says, or the tag is not text.
pub fn decode(frame: &[u8]) -> crate::Result<(&str, &[u8])> {
    let (length, rest) = frame
        .split_first_chunk::<2>()
        .ok_or("a frame holds at least its name's length")?;
    let length = usize::from(u16::from_be_bytes(*length));
    if rest.len() < length {
        return Err(format!(
            "a frame's name holds {length} bytes and {} follow",
            rest.len()
        ));
    }
    let (tag, value) = rest.split_at(length);
    Ok((std::str::from_utf8(tag).map_err(|e| e.to_string())?, value))
}

/// How a request ended, as a `Response`'s value. The numbers are stored and sent, so they never change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, prost::Enumeration)]
#[repr(i32)]
pub enum ResponseKind {
    /// A number this build does not know, which says nothing about whether a handler ran.
    Unspecified = 0,
    /// The handler returned this reply.
    Reply = 1,
    /// The handler failed, and its changes rolled back.
    HandlerFailed = 2,
    /// No handler ran.
    NeverRan = 3,
    /// A handler may have run.
    Unknown = 4,
}

/// A `Response`'s value.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct ResponseBody {
    /// What the actor passed to `request`.
    #[prost(string, tag = "1")]
    pub label: String,
    /// How the request ended.
    #[prost(enumeration = "ResponseKind", tag = "2")]
    pub kind: i32,
    /// The reply's encoded value.
    #[prost(bytes = "vec", tag = "3")]
    pub reply: Vec<u8>,
    /// Why there is no reply.
    #[prost(string, tag = "4")]
    pub error: String,
}
