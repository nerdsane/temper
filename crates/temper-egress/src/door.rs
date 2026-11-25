//! The egress door (S-DOOR-07, S-DOOR-08): how an app's effect leaves, over the one client.
//!
//! An app names a destination its bundle declares, and supplies at most the rest of the path, the query,
//! headers and a body. The door parses the destination once into the one value that both its policy check
//! and the connection use, checks the address the socket really reaches, repeats every check on each
//! redirect hop, drops any `Host` the descriptor supplies, and hands each refusal back as a typed
//! [`Outcome`] with its cause, never as an error that ends the run that asked.
//!
//! The one value is a [`crate::client::Target`], from the client's one parse. The checks and the connection read the
//! same one, on every hop, and only the client resolves or dials, so its connect check is what reads the
//! address the socket reaches. Every call's hops are walked in the door's crossing (`crate::secret::door`), the one
//! place a key's value is filled in, so the check on each hop is the same whether a call carries a key or not.

use core::net::IpAddr;

use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::door::{Destination, Door, Endpoint, Reach};
use temper_ir::values::{Int, Name, Value};
use temper_kernel::module_call::Piece;

use crate::client::{Client, ClientError, ConnectRefused, Method, ParseRefused, Reply};
use crate::secret::Secret;
use crate::secret::door::send_with_keys;

/// What an effect asks of the door. It holds no address: `destination` can only choose among the names
/// the bundle declares (S-DOOR-07). Its path, each header's value and its body are pieces: text, which is only ever
/// text, or a key by its handle, which only the door's crossing fills in, on a request to the destination's own host
/// (S-DOOR-10).
pub struct EffectDescriptor<'a> {
    pub destination: &'a Name,
    pub method: Method,
    /// The rest of the path below the destination's fixed prefix, joined with one slash between, and the
    /// query. The door normalises this once, with its keys filled in, and refuses any that leaves the prefix
    /// (S-DOOR-07).
    pub path_and_query: &'a [Piece],
    /// The door drops any `Host` among these, in any case, and sends the rest (S-DOOR-08).
    pub headers: &'a [(&'a str, &'a [Piece])],
    pub body: &'a [Piece],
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
    /// A connection service's destination, whose endpoint only the operator configures and this door has not
    /// been given (S-DOOR-04).
    NoConnectionService,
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
    /// A header no request may carry, such as one that could be read as more than one, or a key its declared place
    /// can't hold.
    Header,
    /// The bundle binds this key to no such destination, so no call to it carries the key (S-DOOR-10).
    KeyNotBound,
    /// The call asks to go with a key whose value its app's vault does not hold, so it goes out with none and sends
    /// nothing (decision 173).
    NoKey,
    /// Two of the call's keys would go in one place: one header, or one body, which holds one form, or one field of it.
    /// Neither could arrive as the bundle binds it, so the call sends nothing (S-DOOR-10).
    KeysSharePlace,
}

impl RefusedFor {
    /// This cause as one plain word, which a commit can hold. Two causes have two words.
    pub fn word(&self) -> &'static str {
        match self {
            Self::NotDeclared => "not_declared",
            Self::NoConnectionService => "no_connection_service",
            Self::NoParse(ParseRefused::Byte) => "unparsed_byte",
            Self::NoParse(ParseRefused::Scheme) => "unparsed_scheme",
            Self::NoParse(ParseRefused::Credentials) => "unparsed_credentials",
            Self::NoParse(ParseRefused::Fragment) => "unparsed_fragment",
            Self::NoParse(ParseRefused::Host) => "unparsed_host",
            Self::NoParse(ParseRefused::Port) => "unparsed_port",
            Self::LeavesPrefix => "leaves_prefix",
            Self::LeavesDestination => "leaves_destination",
            Self::ClusterApi => "cluster_api",
            Self::TooManyRedirects => "too_many_redirects",
            Self::PrivateAddress(_) | Self::Connect(ConnectRefused::Private(_)) => "private_address",
            Self::Connect(ConnectRefused::NoAddress) => "no_address",
            Self::Connect(ConnectRefused::NotADestination(_)) => "not_a_destination",
            Self::Connect(ConnectRefused::ReachedAnother { .. }) => "reached_another",
            Self::Header => "header",
            Self::KeyNotBound => "key_not_bound",
            Self::NoKey => "no_key",
        }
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
    pub fn next_move(&self, paths: &OutcomePaths) -> Option<NextMove> {
        let action = paths.refused.clone()?;
        let input = vec![
            ("cause".to_owned(), Value::Text(self.cause.word().to_owned().into())),
            ("hop".to_owned(), Value::Int(Int::from_i128(i128::from(self.hop)))),
        ];
        Some(NextMove { action, input })
    }
}

/// The door of one app: its declared destinations and what this cluster calls its own API.
pub struct EgressDoor {
    client: Client,
    destinations: Vec<Door>,
    cluster_api_names: Vec<String>,
}

impl EgressDoor {
    /// `doors` is the app's as its served bundle declares them. `cluster_api_names` comes from the
    /// operator's configuration, since admission reads no host state (S-VERIFY-07).
    pub fn new(client: Client, doors: &[Door], cluster_api_names: &[&str]) -> Self {
        Self {
            client,
            destinations: doors.to_vec(),
            cluster_api_names: cluster_api_names.iter().map(|name| name.to_ascii_lowercase()).collect(),
        }
    }

    /// The door's one call function: a committed effect's call, or a calling module's. One refusal ends
    /// this call and nothing else.
    pub async fn call(&self, descriptor: &EffectDescriptor<'_>) -> Outcome {
        self.call_with_keys(descriptor, &[]).await
    }

    /// The door's one call function with keys: each key its pieces name must be one its destination lists, and is filled
    /// in where its piece sits, in its piece's encoding, only on a request to that destination's own host, a hop to any
    /// other being refused before anything is sent (S-DOOR-10). `keys` holds the value of each key the pieces name, as
    /// its node read it from the app's vault; a value for a handle no piece names is filled in nowhere. What comes back
    /// holds nothing of any key filled in, in any common encoding, whatever the far side sent (S-DOOR-02).
    pub async fn call_with_keys(&self, descriptor: &EffectDescriptor<'_>, keys: &[&Secret]) -> Outcome {
        let (endpoint, listed) = match self.endpoint(descriptor.destination) {
            Ok(found) => found,
            Err(cause) => return refused(0, cause),
        };
        let named = names_of(descriptor);
        if !named.iter().all(|handle| listed.contains(handle)) {
            return refused(0, RefusedFor::KeyNotBound);
        }
        if !named
            .iter()
            .all(|handle| keys.iter().any(|key| key.handle() == *handle))
        {
            return refused(0, RefusedFor::NoKey);
        }
        send_with_keys((&self.client, &self.cluster_api_names), endpoint, descriptor, keys).await
    }

    /// What a destination's name reaches, and the keys it lists. Only a destination's name counts, as the bundle
    /// declares it.
    fn endpoint(&self, name: &Name) -> Result<(&Endpoint, &[Name]), RefusedFor> {
        match self.destinations.iter().find(|door| door.name() == Some(name)) {
            Some(Door::Destination(Destination {
                reach: Reach::Endpoint(endpoint),
                keys,
                ..
            })) => Ok((endpoint, keys)),
            Some(Door::Destination(Destination {
                reach: Reach::ConnectionService { .. },
                ..
            })) => Err(RefusedFor::NoConnectionService),
            Some(Door::Route(_) | Door::KeyHandle(_) | Door::Mark(_)) | None => Err(RefusedFor::NotDeclared),
        }
    }
}

/// The handle of each key a descriptor's pieces name, each once.
fn names_of<'a>(descriptor: &'a EffectDescriptor<'_>) -> Vec<&'a Name> {
    let headers = descriptor.headers.iter().flat_map(|(_, value)| value.iter());
    let pieces = descriptor.path_and_query.iter().chain(headers).chain(descriptor.body);
    let mut named: Vec<&Name> = Vec::new();
    for handle in pieces.flat_map(Piece::handles) {
        if !named.contains(&handle) {
            named.push(handle);
        }
    }
    named
}

pub(crate) fn refused(hop: u32, cause: RefusedFor) -> Outcome {
    Outcome::Refused(Refused { hop, cause })
}
