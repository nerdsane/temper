//! What goes on the wire, as protobuf messages. These are written by hand with `prost`'s derive,
//! so the build needs no `protoc`. The tags are the ones in `docs/messaging.md`.
use temperd_execution::{Outcome, RefuseReason};

#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Envelope {
    #[prost(uint64, tag = "1")]
    pub sender_node: u64,
    #[prost(uint64, tag = "2")]
    pub sender_boot: u64,
    #[prost(uint64, tag = "3")]
    pub sequence: u64,
    #[prost(string, tag = "4")]
    pub actor: String,
    #[prost(bool, tag = "5")]
    pub wants_reply: bool,
    #[prost(uint64, optional, tag = "6")]
    pub limit_ms: Option<u64>,
    /// A full node may hold this message for Execution's wait for room.
    #[prost(bool, tag = "9")]
    pub may_wait_for_room: bool,
    #[prost(oneof = "envelope::Kind", tags = "7, 8")]
    pub kind: Option<envelope::Kind>,
    /// Which try at its send this frame is. A send's tries share its sequence, so the sender, the
    /// sequence and this name one frame, and a copy of it names the same one.
    #[prost(uint32, tag = "10")]
    pub attempt: u32,
    /// A request at the sending node's edge waits on this message's answer. A node from before it reads false.
    #[prost(bool, tag = "11")]
    pub live: bool,
}

pub mod envelope {
    #[derive(Clone, PartialEq, Eq, prost::Oneof)]
    pub enum Kind {
        #[prost(bytes = "vec", tag = "7")]
        Body(Vec<u8>),
        #[prost(bytes = "vec", tag = "8")]
        Wake(Vec<u8>),
    }
}

#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Answer {
    #[prost(oneof = "answer::Kind", tags = "1, 2, 3, 4, 5")]
    pub kind: Option<answer::Kind>,
}

pub mod answer {
    #[derive(Clone, PartialEq, Eq, prost::Oneof)]
    pub enum Kind {
        #[prost(bytes = "vec", tag = "1")]
        Ok(Vec<u8>),
        #[prost(string, tag = "2")]
        HandlerError(String),
        #[prost(string, tag = "3")]
        Unknown(String),
        #[prost(message, tag = "4")]
        Refused(super::Refusal),
        /// This frame is a copy of one this node has read. It ran nothing and says nothing of how
        /// the first read went, which answers for itself.
        #[prost(message, tag = "5")]
        Copy(super::Copied),
    }
}

#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Copied {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, prost::Enumeration)]
#[repr(i32)]
pub enum Reason {
    Unspecified = 0,
    Moved = 1,
    Fenced = 2,
    MailboxFull = 3,
    AtCapacity = 4,
    ShuttingDown = 5,
    LoadFailed = 6,
    Overloaded = 7,
    OutOfFiles = 8,
    WrongRelease = 9,
    CannotRun = 10,
    // 11 was `AtItsCap`, which older nodes of this tree still send: never reuse it.
}

#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Refusal {
    #[prost(enumeration = "Reason", tag = "1")]
    pub reason: i32,
    #[prost(uint64, optional, tag = "2")]
    pub owner_node: Option<u64>,
    #[prost(string, optional, tag = "3")]
    pub owner_address: Option<String>,
}

impl From<&RefuseReason> for Refusal {
    fn from(reason: &RefuseReason) -> Self {
        let plain = |r: Reason| Self {
            reason: r as i32,
            owner_node: None,
            owner_address: None,
        };
        match reason {
            RefuseReason::Moved { node, address } => Self {
                reason: Reason::Moved as i32,
                owner_node: Some(*node),
                owner_address: Some(address.clone()),
            },
            RefuseReason::Fenced => plain(Reason::Fenced),
            RefuseReason::MailboxFull => plain(Reason::MailboxFull),
            RefuseReason::AtCapacity => plain(Reason::AtCapacity),
            RefuseReason::ShuttingDown => plain(Reason::ShuttingDown),
            RefuseReason::LoadFailed => plain(Reason::LoadFailed),
            RefuseReason::Overloaded => plain(Reason::Overloaded),
            RefuseReason::OutOfFiles => plain(Reason::OutOfFiles),
            RefuseReason::WrongRelease => plain(Reason::WrongRelease),
            RefuseReason::CannotRun => plain(Reason::CannotRun),
        }
    }
}

impl Refusal {
    /// The reason a refusal gives. A reason this build does not know still proves that nothing ran,
    /// and waiting would not help with something this node cannot name.
    #[must_use]
    pub fn refuse_reason(&self) -> RefuseReason {
        match Reason::try_from(self.reason) {
            Ok(Reason::Moved) => match (self.owner_node, &self.owner_address) {
                (Some(node), Some(address)) => RefuseReason::Moved {
                    node,
                    address: address.clone(),
                },
                // A move that names nobody says only that this node lost the actor.
                _ => RefuseReason::Fenced,
            },
            Ok(Reason::Fenced) => RefuseReason::Fenced,
            Ok(Reason::AtCapacity) => RefuseReason::AtCapacity,
            Ok(Reason::ShuttingDown) => RefuseReason::ShuttingDown,
            Ok(Reason::LoadFailed) => RefuseReason::LoadFailed,
            Ok(Reason::Overloaded) => RefuseReason::Overloaded,
            Ok(Reason::OutOfFiles) => RefuseReason::OutOfFiles,
            Ok(Reason::WrongRelease) => RefuseReason::WrongRelease,
            Ok(Reason::CannotRun) => RefuseReason::CannotRun,
            Ok(Reason::MailboxFull | Reason::Unspecified) | Err(_) => RefuseReason::MailboxFull,
        }
    }
}

impl Answer {
    /// A wake reached its actor. A wake has no reply of its own.
    #[must_use]
    pub const fn wake_taken() -> Self {
        Self {
            kind: Some(answer::Kind::Ok(Vec::new())),
        }
    }
}

impl From<&Outcome> for Answer {
    fn from(outcome: &Outcome) -> Self {
        let kind = match outcome {
            Outcome::Ok(bytes) => answer::Kind::Ok(bytes.clone()),
            Outcome::HandlerError(e) => answer::Kind::HandlerError(e.clone()),
            Outcome::Unknown(e) => answer::Kind::Unknown(e.clone()),
        };
        Self { kind: Some(kind) }
    }
}

impl From<&RefuseReason> for Answer {
    fn from(reason: &RefuseReason) -> Self {
        Self {
            kind: Some(answer::Kind::Refused(reason.into())),
        }
    }
}
