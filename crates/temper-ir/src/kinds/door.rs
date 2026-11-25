//! Door: a route with its verifier, a key handle with its place, a destination, or a mark on what crosses
//! one (S-IR-04).
//!
//! A destination is a name the bundle declares, and no address reaches the door any other way
//! (S-DOOR-07), so nothing here is built from a request or a record.

use alloc::vec::Vec;

use crate::kinds::record::ShortLived;
use crate::limits::Milliseconds;
use crate::sorted::SortedMap;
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

impl VerifierKind {
    /// What a spec and the sheet call this one.
    pub const fn word(&self) -> &'static str {
        match self {
            Self::RequestSignature { .. } => "hmac",
            Self::Token => "token",
        }
    }
}

impl Digest {
    /// What a spec and the sheet call this one.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Sha256 => "sha256",
            Self::Sha1 => "sha1",
        }
    }
}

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

impl KeyPlace {
    /// The one destination a key in this place goes to. A place that names none takes it to no call at all.
    pub fn destination(&self) -> Option<&Name> {
        match self {
            Self::Header(_) | Self::QueryParameter(_) => None,
            Self::HeaderOf { destination, .. }
            | Self::BasicPasswordOf { destination, .. }
            | Self::JsonFieldOf { destination, .. }
            | Self::FormFieldOf { destination, .. } => Some(destination),
        }
    }
}

//@ verus! {

/*~ data { ~*/

/// An inbound route: a provider's webhook at `/apps/<app>/hooks/<name>`, which its verifier checks, and which runs
/// the first of its moves whose conditions all hold over the delivery, or none (S-DOOR-05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub name: Name,
    pub path: Text,
    pub verifier: Verifier,
    /// What names one delivery, which the move's key holds, so a redelivery is the same move (S-COMMIT-03). None is
    /// the digest of the body the verifier checked, so two deliveries of one body are one event whatever else differs,
    /// a signed time included: a provider whose distinct events can share a body names its event id here.
    pub event_id: Option<Part>,
    /// In order: the first whose conditions all hold runs, and a delivery none matches moves nothing.
    pub moves: Vec<HookMove>,
}

/// One move a route can run, on the record its id names, with inputs read from the delivery (S-IR-05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookMove {
    /// Each part must be present and equal its text, all of them, for this move to be the one.
    pub when: Vec<PartIs>,
    /// The record type whose action it runs.
    pub record: Name,
    pub action: Name,
    /// The record it moves, or for an initial action, the one it makes.
    pub id: Part,
    /// Each input field, read from this part of the delivery.
    pub inputs: SortedMap<Name, Part>,
}

/// A condition on a delivery: this part is present and is this text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartIs {
    pub part: Part,
    pub is: Text,
}

/// Where in a delivery a value sits: a header by its name, or a value in the JSON body by its pointer (RFC 6901). A
/// value the body holds as a number or a bool reads as its JSON text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Header(Text),
    Body(Text),
}

/// What checks a route's caller: a verifier the kernel ships, and the key handle it checks with, whose place is the
/// header it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verifier {
    pub kind: VerifierKind,
    pub key: Name,
}

/// The closed set of verifiers the kernel ships. No app declares one, and a route can say no other, since it would be
/// declared and then run by nothing (S-IR-02). Each is a scheme the route fills in, never a provider's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifierKind {
    /// A spec's `hmac`: the header holds `prefix` then the hex of an HMAC of the raw body under the route's key. A
    /// signed time, where the scheme has one, must be within the freshness limit of the door's clock.
    RequestSignature {
        digest: Digest,
        prefix: Text,
        signed_time: Option<Part>,
    },
    /// A spec's `token`: the header's whole value is the route's key, for providers that sign nothing.
    Token,
}

/// The hash an HMAC is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digest {
    Sha256,
    Sha1,
}

/// A secret by its handle, and where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyHandle {
    pub name: Name,
    pub place: KeyPlace,
}

/// Where a key sits. The four places that name a destination are the closed set a key leaves the kernel by, and none
/// of them is in an address (S-DOOR-10). The two that name none are what an inbound route's verifier reads, and the
/// door attaches a key held in either to no call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyPlace {
    Header(Text),
    QueryParameter(Text),
    /// A header of a call to this destination, behind this fixed prefix.
    HeaderOf {
        destination: Name,
        header: Text,
        prefix: Text,
    },
    /// The password of basic auth on a call to this destination, under this fixed user.
    BasicPasswordOf {
        destination: Name,
        user: Text,
    },
    /// One named field of the JSON body of a call to this destination.
    JsonFieldOf {
        destination: Name,
        field: Text,
    },
    /// One named field of the form body of a call to this destination.
    FormFieldOf {
        destination: Name,
        field: Text,
    },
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
