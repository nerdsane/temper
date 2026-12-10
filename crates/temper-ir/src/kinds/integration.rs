//! Integration: a route with the middleware that verifies it, a key handle, a destination with the middleware that signs its
//! calls and the keys that middleware may use, or a mark on what crosses one (S-IR-04).
//!
//! A destination is a name the bundle declares, and no address reaches egress any other way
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
pub enum Integration {
    Route(Route),
    KeyHandle(KeyHandle),
    Destination(Destination),
    Mark(WireHint),
}

/// The wire format or retention policy of a value, kept beside what it marks and naming it. The loader refuses one that names
/// nothing declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireHint {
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

impl Integration {
    /// What a route, a key handle or a destination is called. A mark is none of them, and has no name.
    pub fn name(&self) -> Option<&Name> {
        match self {
            Integration::Route(route) => Some(&route.name),
            Integration::KeyHandle(handle) => Some(&handle.name),
            Integration::Destination(destination) => Some(&destination.name),
            Integration::Mark(_) => None,
        }
    }

    /// Return the declared destination, if any.
    pub fn destination(&self) -> Option<&Destination> {
        match self {
            Integration::Destination(destination) => Some(destination),
            Integration::Route(_) | Integration::KeyHandle(_) | Integration::Mark(_) => None,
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

/// What checks a route's caller: a verifier the kernel ships, the key handle it checks with, and the header of the
/// delivery it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verifier {
    pub kind: VerifierKind,
    pub key: Name,
    pub header: Text,
}

/// The closed set of verifiers the kernel ships. No app declares one, and a route can say no other, since it would be
/// declared and then run by nothing (S-IR-02). Each is a scheme the route fills in, never a provider's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifierKind {
    /// A spec's `hmac`: the header holds `prefix` then the hex of an HMAC of the raw body under the route's key. A
    /// signed time, where the scheme has one, must be within the freshness limit of the verifier's clock.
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

/// A secret by its handle. Where its value goes is the calling module's to say, piece by piece (S-DOOR-10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyHandle {
    pub name: Name,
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
    /// The signing module every call here goes through at send time, if any: it alone is handed the keys, and what it
    /// makes goes only to this destination's own host (S-DOOR-10). A call to a destination with none goes as its module
    /// made it.
    pub middleware: Option<Name>,
    /// What the middleware is handed besides, as plain text no one need keep secret, such as the header a key goes in
    /// and its prefix: shown on the sheet and journaled like any other part of the bundle. A destination with no
    /// middleware has none.
    pub params: SortedMap<Name, Text>,
    /// The key handles the middleware is handed, and no other. A destination with no middleware lists none.
    pub keys: Vec<Name>,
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
