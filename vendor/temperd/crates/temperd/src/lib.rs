//! Typed actors. An author writes messages, handlers and an `#[actor]` declaration, and the compiler checks that each
//! send goes to an actor that handles it and that each reply has the type its message declares.
//!
//! The layers below carry bytes. Execution runs one Rust type per node, and Messaging treats a body as opaque.
//!
//! ```text
//! #[actor(name = "account", state_version = 1, handles(Deposit, Credit, Response<Credit>, Timer<RetryCredit>))]
//! struct Account { state: AccountState }
//! ```
//!
//! [`System`] starts a node and calls its actors from outside. Under it, [`Dispatch`] is the one type Execution runs, which routes
//! each frame to a handler, and [`requests::Requests`] turns a finished request into a [`Response`].
//!
//! A node needs a number, a store (an S3 [`Bucket`] or any other [`ObjectStore`]), a port with certificates, and a directory.
//! The other settings have production's defaults.
//!
//! ```text
//! let system = System::builder()
//!     .node(7)
//!     .bucket(bucket)
//!     .messaging(MessagingOptions::new(listener, tls))
//!     .data_dir("/var/lib/temperd")
//!     .threads(Threads { handlers: 64, ..Threads::default() })
//!     .register::<Account>()
//!     .start()?;
//! system.ready().await?;
//! ```
//!
//! `start` raises the node's boot number in the bucket and blocks on it, so a node that can't reach its bucket doesn't start. It
//! returns before the node holds its lease, and [`System::ready`] waits for that. Each
//! running node needs its own number: see [`Builder::node`]. A node that loses its lease logs why, closes its port and ends its
//! calls, and [`System::stopped`] says why, so a process can exit for its supervisor to start it again.
mod actor;
mod address;
mod ctx;
mod delivery;
mod dispatch;
mod error;
pub mod frame;
pub mod requests;
mod system;

pub use actor::{AcceptedBy, Accepts, Actor, AnsweredTo, Boxed, FiredOn, Handler, Registered};
pub use address::{ActorRef, MAX_ADDRESS_BYTES};
pub use ctx::{Ctx, Deps, Kv, Timestamp};
pub use delivery::{Delivery, Incoming, Message, Payload, RequestError, Response, Timer};
pub use dispatch::{Dispatch, REPLY_ROOM, UnknownNames, unknown_names_in};
pub use error::CallError;
pub use prost;
pub use system::{Builder, Call, StartError, Stopped, Storage, System, TimerScan, read_ending};
pub use temperd_execution::RefuseReason;
pub use temperd_macros::actor;
pub use temperd_messaging::NeverRan;
pub use temperd_ownership::store::{self, ObjectStore};
pub use temperd_runtime::store_choice::{PostgresCommit, STARTUP_LIMIT, StoreChoice, open_store};
pub use temperd_runtime::{
    MessagingOptions, PeerTransport, RuntimeFeatures, TLS_NAME, Threads, Tls, Vacuum,
};
pub use temperd_s3::Bucket;

/// What a handler returns. A handler's error text crosses the network as a string, as it does in Execution.
pub type Result<T = ()> = std::result::Result<T, String>;
