//! Door: a route with its verifier, a key handle with its place, a destination, or a mark on what crosses
//! one (S-IR-04).
//!
//! A destination is a name the bundle declares, and no address reaches the door any other way
//! (S-DOOR-07), so nothing here is built from a request or a record.

use crate::kinds::record::ShortLived;
use crate::limits::Milliseconds;
use crate::values::{Name, Text};
//@ use vstd::prelude::*;

/// What no bundle's route may start with, since these paths are the platform's (S-AUTH-03).
pub const RESERVED_ROUTE_PREFIXES: [&str; 1] = ["/platform/"];

/// The names of the platform's hooks, which no bundle may name (S-AUTH-03).
pub const PLATFORM_HOOKS: [&str; 1] = ["GenerateCedarPolicy"];

/// The names of the platform's types, which no bundle may declare (S-AUTH-03).
pub const PLATFORM_TYPES: [&str; 1] = ["AgentCredential"];

//@ verus! {

/*~ data { ~*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Door {
    Route(Route),
    KeyHandle(KeyHandle),
    Destination(Destination),
    Mark(DoorMark),
}

/// How a value crosses a door, kept beside what it marks and naming it. The loader refuses one that names
/// nothing declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DoorMark {
    /// A number field whose JSON form must stay text, in decimal digits, and not the table's number
    /// (`crate::json`).
    KeepsTextForm { record: Name, field: Name },
    /// The replies of this destination, or the answers of this module, are short-lived.
    ShortLivedReply { of: Name, mark: ShortLived },
}

/*~ } ~*/
//@ } // verus!

/// The verifiers the kernel ships. A route that names any other would be declared and then run by nothing
/// (S-IR-02).
pub const SHIPPED_VERIFIERS: [&str; 1] = ["hmac"];

impl Door {
    /// What a route, a key handle or a destination is called. A mark is none of them, and has no name.
    pub fn name(&self) -> Option<&Name> {
        match self {
            Door::Route(route) => Some(&route.name),
            Door::KeyHandle(handle) => Some(&handle.name),
            Door::Destination(destination) => Some(&destination.name),
            Door::Mark(_) => None,
        }
    }
}

impl KeyHandle {
    /// A key that goes only to this destination, in this header behind this fixed prefix (S-DOOR-10). Not built:
    /// a handle has nowhere yet to hold the destination or the prefix, and the vault unit's builder gives it them.
    pub fn in_header(name: Name, _destination: Name, header: &str, _prefix: &str) -> Self {
        Self {
            name,
            place: KeyPlace::Header(header.into()),
        }
    }
}

//@ verus! {

/*~ data { ~*/

/// An inbound route, which runs one declared action for a caller its verifier accepts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub name: Name,
    pub path: Text,
    pub verifier: Verifier,
    pub action: Name,
}

/// What checks a route's caller: a verifier the kernel ships, by name, and the key handle it checks
/// with. The loader refuses any name [`SHIPPED_VERIFIERS`] does not list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verifier {
    pub name: Name,
    pub key: Name,
}

/// A secret by its handle, and where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyHandle {
    pub name: Name,
    pub place: KeyPlace,
}

/// Where a key goes in a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyPlace {
    Header(Text),
    QueryParameter(Text),
}

/// A declared way out, with what the app declares of its target. Every destination states these marks,
/// whether it reaches an endpoint or a connection service (S-DOOR-12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub name: Name,
    /// No higher than the host's ceiling (C-04). Both kinds of destination declare one (S-WORK-07).
    pub deadline: Milliseconds,
    /// Does the target honour the effect's idempotency key (S-DOOR-12)?
    pub honours_keys: bool,
    /// May this destination carry personal data (S-DOOR-07)?
    pub may_carry_personal_data: bool,
    /// How long the target keeps keys, which bounds resends. Only a target that honours keys has this.
    pub keeps_keys_for: Option<Milliseconds>,
    /// What settles an unknown outcome before any resend (S-DOOR-12).
    pub status_query: Option<StatusQuery>,
    /// Never resend after an unknown outcome. This wins over a status query (S-DOOR-12).
    pub at_most_once: bool,
    pub reach: Reach,
}

/*~ } ~*/
//@ } // verus!

impl Destination {
    /// The "may repeat" label: an effect here may run twice, since the target does not honour its key
    /// (S-DOOR-12). It is read from the mark and never kept beside it, so the two can't differ.
    pub fn may_repeat(&self) -> bool {
        !self.honours_keys
    }
}

//@ verus! {

/*~ data { ~*/

/// What a destination reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Endpoint(Endpoint),
    /// A connection service and the tool it runs, never the service's endpoint (S-DOOR-04).
    ConnectionService {
        service: Name,
        tool: Name,
    },
}

/// A fixed scheme, host, port and path prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub scheme: Scheme,
    pub host: Text,
    pub port: u16,
    pub path_prefix: Text,
    /// Relays deltas to the client through one decoder (S-DOOR-13).
    pub streamed: Option<StreamDecoder>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

/// The path the kernel calls with the effect's key (S-DOOR-12). At an endpoint it sits under the path
/// prefix. A connection service has no prefix, so there the path stands alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusQuery {
    pub path: Text,
}

/// The closed set of stream decoders (S-DOOR-13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamDecoder {
    TextDeltasInServerSentEvents,
    TextDeltasInNewlineDelimitedJson,
}

/*~ } ~*/
//@ } // verus!
