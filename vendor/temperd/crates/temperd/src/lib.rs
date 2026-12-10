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
//! [`Dispatch`] is the one type Execution runs, which routes each frame to a handler, and [`requests::Requests`] turns a
//! finished request into a [`Response`]. [`Builder`] holds the list of actor types a node runs. The simulator
//! (`temperd-testing`) runs nodes from it; this copy has no node on real threads.
mod actor;
mod address;
mod builder;
mod ctx;
mod delivery;
mod dispatch;
mod error;
pub mod frame;
pub mod requests;

pub use actor::{AcceptedBy, Accepts, Actor, AnsweredTo, Boxed, FiredOn, Handler, Registered};
pub use address::{ActorRef, MAX_ADDRESS_BYTES};
pub use builder::{Builder, StartError, read_ending};
pub use ctx::{Ctx, Deps, Kv, Timestamp};
pub use delivery::{Delivery, Incoming, Message, Payload, RequestError, Response, Timer};
pub use dispatch::{Dispatch, REPLY_ROOM, UnknownNames, unknown_names_in};
pub use error::CallError;
pub use prost;
pub use temperd_execution::RefuseReason;
pub use temperd_macros::actor;
pub use temperd_messaging::NeverRan;
pub use temperd_ownership::store::{self, ObjectStore};

/// What a handler returns. A handler's error text crosses the network as a string, as it does in Execution.
pub type Result<T = ()> = std::result::Result<T, String>;
