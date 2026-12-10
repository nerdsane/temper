//! The egress adapter (S-DOOR-07, S-DOOR-08): how an app's effect leaves, over the one client.
//!
//! An app names a destination its bundle declares, and supplies at most the rest of the path, the query,
//! headers and a body. The egress adapter parses the destination once into the one value that both its policy check
//! and the connection use, checks the address the socket really reaches, repeats every check on each
//! redirect hop, drops any `Host` the descriptor supplies, and hands each refusal back as a typed
//! [`Outcome`] with its cause, never as an error that ends the run that asked.
//!
//! The one value is a [`crate::client::Target`], from the client's one parse. The checks and the connection read the
//! same one, on every hop, and only the client resolves or dials, so its connect check is what reads the
//! address the socket reaches. Every call's hops are walked in the egress adapter's crossing (`crate::secret::egress`), the one
//! place a key's value is handed to anything, so the check on each hop is the same whether a call is signed or not.
//!
//! A destination that names a signing module has every call signed by it at send time, and only by it, under the hash
//! of its source the deployed bundle names (S-DOOR-10). A call to such a destination that comes with no signer, or with
//! another, sends nothing.

use core::net::IpAddr;

use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::integration::{Destination, Endpoint, Integration, Reach};
use temper_ir::kinds::module::ModuleContract;
use temper_ir::values::{Int, Name, Value};
use temper_wasm::Signer;

use crate::client::{Client, ClientError, ConnectRefused, Method, ParseRefused, Reply};
use crate::secret::Secret;
use crate::secret::egress::{Signing, send};

/// What an effect asks of the egress adapter. It holds no address: `destination` can only choose among the names
/// the bundle declares (S-DOOR-07).
pub struct EffectDescriptor<'a> {
    pub destination: &'a Name,
    pub method: Method,
    /// The rest of the path below the destination's fixed prefix, joined with one slash between, and the
    /// query. The egress adapter normalises this once, after any signing, and refuses any that leaves the prefix (S-DOOR-07).
    pub path_and_query: &'a str,
    /// The egress adapter drops any `Host` among these, in any case, and sends the rest (S-DOOR-08).
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
}

/// What signs one call at send time: its destination's signing module, the values of that destination's keys as its
/// node read them from the app's vault, and the time and fresh random bytes of the send, which nothing journals.
pub struct SignedBy<'a> {
    pub signer: &'a Signer,
    pub keys: &'a [&'a Secret],
    /// Milliseconds since the Unix epoch, on the node's wall clock at the send.
    pub now: i128,
    pub random: &'a [u8],
}

/// How a call through the egress adapter ended. It does not print, since a reply can hold anything the far side
/// sent.
pub enum Outcome {
    /// The far side answered, after any redirects the egress adapter followed and checked. A 3xx the egress adapter did not
    /// follow, such as one with no `Location`, is an answer too.
    Answered(Reply),
    /// The egress adapter refused. Nothing was sent on the hop this names.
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

/// Why the egress adapter refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedFor {
    /// The bundle declares no destination of this name (S-DOOR-07).
    NotDeclared,
    /// A connection service's destination, whose endpoint only the operator configures and this egress has not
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
    /// More redirects than the egress adapter follows, past a limit of at least three, as a typed value (C-04).
    TooManyRedirects,
    /// A loopback, link-local or private address, in any written form, such as an IPv4 address written as
    /// IPv6.
    PrivateAddress(IpAddr),
    /// The client's one connect check refused (S-DOOR-01).
    Connect(ConnectRefused),
    /// A header no request may carry, such as one that could be read as more than one.
    Header,
    /// The call comes with a key its destination does not list, so no call to it carries the key (S-DOOR-10).
    KeyNotBound,
    /// The call's destination lists a key whose value its app's vault does not hold, so it goes out with none and sends
    /// nothing (decision 173).
    NoKey,
    /// The call is not signed by the module its destination names under the hash of its source the deployed bundle
    /// names: it comes with no signer, another, or one to a destination that names none (S-DOOR-10).
    NotItsSigner,
    /// The destination's signing module made no request the egress adapter can send. It is one cause however that came about, and
    /// says nothing of why (S-DOOR-10).
    Signing,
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
            Self::NotItsSigner => "not_its_signer",
            Self::Signing => "signing",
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

/// The egress adapter of one app: its declared destinations and what this cluster calls its own API.
pub struct Egress {
    client: Client,
    destinations: Vec<Integration>,
    /// The app's module contracts as the same bundle declares them, whose source hashes a destination's keys are granted
    /// under.
    contracts: Vec<ModuleContract>,
    cluster_api_names: Vec<String>,
}

impl Egress {
    /// `destinations` and `contracts` are the app's as its served bundle declares them. `cluster_api_names` comes from the
    /// operator's configuration, since admission reads no host state (S-VERIFY-07).
    pub fn new(
        client: Client,
        (integrations, contracts): (&[Integration], &[ModuleContract]),
        cluster_api_names: &[&str],
    ) -> Self {
        Self {
            client,
            destinations: integrations.to_vec(),
            contracts: contracts.to_vec(),
            cluster_api_names: cluster_api_names.iter().map(|name| name.to_ascii_lowercase()).collect(),
        }
    }

    /// The egress adapter's one call function: a committed effect's call, or a calling module's, to a destination that names no
    /// signing module, sent as it was made. One refusal ends this call and nothing else.
    pub async fn call(&self, descriptor: &EffectDescriptor<'_>) -> Outcome {
        self.call_signed(descriptor, None).await
    }

    /// The egress adapter's one call function, signed: a call to a destination that names a signing module goes only signed by
    /// that module, under the hash of its source the bundle names, handed exactly the destination's keys, and what it
    /// makes goes only to the destination's own host, on every hop (S-DOOR-10). A call to a destination that names none
    /// goes unsigned. What comes back holds nothing of any key the module was handed, in any common encoding, whatever
    /// the far side sent (S-DOOR-02).
    pub async fn call_signed(&self, descriptor: &EffectDescriptor<'_>, signed_by: Option<&SignedBy<'_>>) -> Outcome {
        let (endpoint, destination) = match self.endpoint(descriptor.destination) {
            Ok(found) => found,
            Err(cause) => return refused(0, cause),
        };
        let signing = match (&destination.middleware, signed_by) {
            (None, None) => None,
            (Some(module), Some(signed_by)) => match self.granted(destination, module, signed_by) {
                Ok(()) => Some(Signing {
                    signer: signed_by.signer,
                    params: &destination.params,
                    keys: signed_by.keys,
                    now: signed_by.now,
                    random: signed_by.random,
                }),
                Err(cause) => return refused(0, cause),
            },
            (None, Some(_)) | (Some(_), None) => return refused(0, RefusedFor::NotItsSigner),
        };
        send(
            (&self.client, &self.cluster_api_names),
            endpoint,
            descriptor,
            signing.as_ref(),
        )
        .await
    }

    /// Whether this signer may sign calls to this destination with these keys: it is the module the destination names, at
    /// the hash of its source the bundle names, and it is handed each key the destination lists and no other (S-DOOR-10).
    fn granted(&self, destination: &Destination, module: &Name, signed_by: &SignedBy<'_>) -> Result<(), RefusedFor> {
        let named = self.contracts.iter().find(|contract| contract.name == *module);
        let its_own = signed_by.signer.module() == module
            && named.is_some_and(|contract| contract.source_hash.as_slice() == signed_by.signer.source_hash());
        if !its_own {
            return Err(RefusedFor::NotItsSigner);
        }
        if !signed_by.keys.iter().all(|key| destination.keys.contains(key.handle())) {
            return Err(RefusedFor::KeyNotBound);
        }
        if !destination
            .keys
            .iter()
            .all(|handle| signed_by.keys.iter().any(|key| key.handle() == handle))
        {
            return Err(RefusedFor::NoKey);
        }
        Ok(())
    }

    /// What a destination's name reaches, and the destination. Only a destination's name counts, as the bundle declares
    /// it.
    fn endpoint(&self, name: &Name) -> Result<(&Endpoint, &Destination), RefusedFor> {
        match self
            .destinations
            .iter()
            .find(|integration| integration.name() == Some(name))
        {
            Some(Integration::Destination(
                destination @ Destination {
                    reach: Reach::Endpoint(endpoint),
                    ..
                },
            )) => Ok((endpoint, destination)),
            Some(Integration::Destination(Destination {
                reach: Reach::ConnectionService { .. },
                ..
            })) => Err(RefusedFor::NoConnectionService),
            Some(Integration::Route(_) | Integration::KeyHandle(_) | Integration::Mark(_)) | None => {
                Err(RefusedFor::NotDeclared)
            }
        }
    }
}

pub(crate) fn refused(hop: u32, cause: RefusedFor) -> Outcome {
    Outcome::Refused(Refused { hop, cause })
}
