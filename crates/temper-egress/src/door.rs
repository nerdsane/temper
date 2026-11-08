//! The egress door (S-DOOR-07, S-DOOR-08): how an app's effect leaves, over the one client.
//!
//! An app names a destination its bundle declares, and supplies at most the rest of the path, the query,
//! headers and a body. The door parses the destination once into the one value that both its policy check
//! and the connection use, checks the address the socket really reaches, repeats every check on each
//! redirect hop, drops any `Host` the descriptor supplies, and hands each refusal back as a typed
//! [`Outcome`] with its cause, never as an error that ends the run that asked.
//!
//! NOT BUILT YET: this is the door's shape, for the scenarios under `scenarios/door/declared-destinations/`
//! to fail against. [`EgressDoor::call`] refuses every request and [`Refused::next_move`] gives no move.

use core::net::IpAddr;

use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::door::Door;
use temper_ir::values::{Name, Value};

use crate::client::{Client, ClientError, ConnectRefused, Method, ParseRefused, Reply};

/// What an effect asks of the door. It holds no address: `destination` can only choose among the names
/// the bundle declares (S-DOOR-07). It does not print, since its headers and body can hold a secret.
pub struct EffectDescriptor<'a> {
    pub destination: &'a Name,
    pub method: Method,
    /// The rest of the path below the destination's fixed prefix, joined with one slash between, and the
    /// query. The door normalises this once and refuses any that leaves the prefix (S-DOOR-07).
    pub path_and_query: &'a str,
    /// The door drops any `Host` among these, in any case, and sends the rest (S-DOOR-08).
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
}

/// How a call through the door ended. It does not print, since a reply can hold anything the far side
/// sent.
pub enum Outcome {
    /// The far side answered, after any redirects the door followed and checked. A 3xx the door did not
    /// follow, such as one with no `Location`, is an answer too.
    Answered(Reply),
    /// The door refused. Nothing was sent on the hop this names.
    Refused(Refused),
    /// No check refused it and nothing left the kernel on its last hop: no connection could be made.
    Failed(ClientError),
    /// A request may have reached the far side, so what it did there is unknown.
    Unknown(ClientError),
}

/// A refusal, for the next transition or as a calling module's reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// Where it was refused: 0 is the destination itself and n is the nth redirect.
    pub hop: u32,
    pub cause: RefusedFor,
}

/// Why the door refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedFor {
    /// The bundle declares no destination of this name (S-DOOR-07).
    NotDeclared,
    /// The one parse refused what a destination or a redirect's `Location` wrote.
    NoParse(ParseRefused),
    /// Once normalised, the path is not under the destination's fixed prefix: a prefix of `/v1` holds
    /// `/v1/x` and not `/v10/x` (S-DOOR-07).
    LeavesPrefix,
    /// A redirect names another scheme, host or port than the destination fixes.
    LeavesDestination,
    /// The host is one of this cluster's own API names, on any hop (S-DOOR-07).
    ClusterApi,
    /// More redirects than the door follows, past a limit of at least three, as a typed value (C-04).
    TooManyRedirects,
    /// A loopback, link-local or private address, in any written form, such as an IPv4 address written as
    /// IPv6.
    PrivateAddress(IpAddr),
    /// The client's one connect check refused (S-DOOR-01).
    Connect(ConnectRefused),
    /// A header no request may carry, such as one that could be read as more than one.
    Header,
}

impl RefusedFor {
    /// This cause as one plain word, which a commit can hold. Two causes have two words.
    pub fn word(&self) -> &'static str {
        ""
    }
}

/// The move an outcome goes on to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextMove {
    pub action: Name,
    pub input: Vec<(String, Value)>,
}

impl Refused {
    /// The next transition (D48): the action on the effect's `refused` path, with the input `cause`, this
    /// cause's [`RefusedFor::word`] as a `Value::Text`, then `hop` as a `Value::Int`, and nothing else. None
    /// if the effect declares no such path.
    pub fn next_move(&self, _paths: &OutcomePaths) -> Option<NextMove> {
        None
    }
}

/// The door of one app: its declared destinations and what this cluster calls its own API.
pub struct EgressDoor {
    _client: Client,
    _destinations: Vec<Door>,
    _cluster_api_names: Vec<String>,
}

impl EgressDoor {
    /// `doors` is the app's as its served bundle declares them. `cluster_api_names` comes from the
    /// operator's configuration, since admission reads no host state (S-VERIFY-07).
    pub fn new(client: Client, doors: &[Door], cluster_api_names: &[&str]) -> Self {
        Self {
            _client: client,
            _destinations: doors.to_vec(),
            _cluster_api_names: cluster_api_names.iter().map(ToString::to_string).collect(),
        }
    }

    /// The door's one call function: a committed effect's call, or a calling module's. One refusal ends
    /// this call and nothing else.
    pub async fn call(&self, _descriptor: &EffectDescriptor<'_>) -> Outcome {
        Outcome::Refused(Refused {
            hop: 0,
            cause: RefusedFor::NotDeclared,
        })
    }
}
