//! The egress door (S-DOOR-07, S-DOOR-08): how an app's effect leaves, over the one client.
//!
//! An app names a destination its bundle declares, and supplies at most the rest of the path, the query,
//! headers and a body. The door parses the destination once into the one value that both its policy check
//! and the connection use, checks the address the socket really reaches, repeats every check on each
//! redirect hop, drops any `Host` the descriptor supplies, and hands each refusal back as a typed
//! [`Outcome`] with its cause, never as an error that ends the run that asked.
//!
//! The one value is a [`Target`], from the client's one parse. The checks here and the connection read the
//! same one, on every hop, and only the client resolves or dials, so its connect check is what reads the
//! address the socket reaches.

use core::net::IpAddr;

use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::door::{self, Destination, Door, Endpoint, KeyHandle, KeyPlace, Reach};
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING, REDIRECTS_A_CALL_FOLLOWS, REPLY_THROUGH_THE_DOOR};
use temper_ir::values::{Int, Name, Value};

use crate::client::{
    Addresses, Bounds, Client, ClientError, ConnectRefused, Method, ParseRefused, Reply, Request, Scheme, Target,
};
use crate::secret::Secret;
use crate::secret::door::send_with_keys;

/// What each hop of a call may cost and reach. Each step gets the most a destination may declare: holding a
/// whole call to its own deadline is S-WORK-07's.
const APP_BOUNDS: Bounds = Bounds {
    reply: REPLY_THROUGH_THE_DOOR,
    step: DESTINATION_DEADLINE_CEILING,
    addresses: Addresses::PublicOnly,
};
/// The escapes a far side may read as a dot or a separator, decoded or decoded again.
const READ_AS_PATH: &[(&str, &str)] = &[
    ("%25", "%"),
    ("%2e", "."),
    ("%2E", "."),
    ("%2f", "/"),
    ("%2F", "/"),
    ("%5c", "/"),
    ("%5C", "/"),
];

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
            Self::KeysSharePlace => "keys_share_a_place",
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
        self.walked(descriptor, &[]).await
    }

    /// The door's one call function with keys: each key goes where its handle declares, only to a destination it is
    /// bound to, on every hop that stays there, and no two in one place (S-DOOR-10). How many a call carries has no
    /// bound of its own: each is a handle the bundle binds to the call's destination, and none can be there twice, so
    /// the bundle's own key handles for that destination are the most. What comes back holds nothing of any key, in any
    /// common encoding, whatever the far side sent (S-DOOR-02).
    pub async fn call_with_keys(&self, descriptor: &EffectDescriptor<'_>, keys: &[&Secret]) -> Outcome {
        self.walked(descriptor, keys).await
    }

    /// Where this key goes on a call to this destination, if the bundle binds it to that destination.
    fn place_of(&self, key: &Secret, destination: &Name) -> Result<&KeyPlace, RefusedFor> {
        let handle = self.destinations.iter().find(|door| door.name() == Some(key.handle()));
        match handle {
            Some(Door::KeyHandle(KeyHandle { place, .. })) if place.destination() == Some(destination) => Ok(place),
            Some(Door::KeyHandle(_) | Door::Route(_) | Door::Destination(_) | Door::Mark(_)) | None => {
                Err(RefusedFor::KeyNotBound)
            }
        }
    }

    /// One call, hop by hop, each hop checked before anything leaves.
    async fn walked(&self, descriptor: &EffectDescriptor<'_>, keys: &[&Secret]) -> Outcome {
        let endpoint = match self.endpoint(descriptor.destination) {
            Ok(endpoint) => endpoint,
            Err(cause) => return refused(0, cause),
        };
        let keyed = match keys
            .iter()
            .map(|key| self.place_of(key, descriptor.destination).map(|place| (place, *key)))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(keyed) => keyed,
            Err(cause) => return refused(0, cause),
        };
        let shared = keyed.iter().enumerate().any(|(at, (one, _))| {
            keyed
                .iter()
                .skip(at.saturating_add(1))
                .any(|(other, _)| one_place(one, other))
        });
        if shared {
            return refused(0, RefusedFor::KeysSharePlace);
        }
        let own = match first_target(endpoint, descriptor.path_and_query) {
            Ok(own) => own,
            Err(parse) => return refused(0, RefusedFor::NoParse(parse)),
        };
        let headers = without_host(descriptor.headers);
        let (mut method, mut body) = (descriptor.method, descriptor.body);
        let mut target = own.clone();
        let mut hop = 0_u32;
        loop {
            if let Err(cause) = self.check(&own, &endpoint.path_prefix, &target) {
                return refused(hop, cause);
            }
            let request = Request {
                method,
                target: &target,
                headers: &headers,
                body,
            };
            let reply = if keyed.is_empty() {
                self.client.send(&request, APP_BOUNDS).await
            } else {
                send_with_keys(&self.client, &request, &keyed, APP_BOUNDS).await
            };
            let reply = match reply {
                Ok(reply) => reply,
                Err(error) => return ended_by(hop, error),
            };
            let Some((redirect, location)) = location_to_follow(&reply) else {
                return Outcome::Answered(reply);
            };
            hop = hop.saturating_add(1);
            if REDIRECTS_A_CALL_FOLLOWS.within(Count(u64::from(hop))).is_err() {
                return refused(hop, RefusedFor::TooManyRedirects);
            }
            (method, body) = after_redirect(redirect, method, body);
            target = match next_target(&target, location) {
                Ok(next) => next,
                Err(parse) => return refused(hop, RefusedFor::NoParse(parse)),
            };
        }
    }

    /// What a destination's name reaches. Only a destination's name counts, as the bundle declares it.
    fn endpoint(&self, name: &Name) -> Result<&Endpoint, RefusedFor> {
        match self.destinations.iter().find(|door| door.name() == Some(name)) {
            Some(Door::Destination(Destination {
                reach: Reach::Endpoint(endpoint),
                ..
            })) => Ok(endpoint),
            Some(Door::Destination(Destination {
                reach: Reach::ConnectionService { .. },
                ..
            })) => Err(RefusedFor::NoConnectionService),
            Some(Door::Route(_) | Door::KeyHandle(_) | Door::Mark(_)) | None => Err(RefusedFor::NotDeclared),
        }
    }

    /// The door's policy check, the same on every hop, on the value the connection then uses.
    fn check(&self, own: &Target, prefix: &str, target: &Target) -> Result<(), RefusedFor> {
        if self.cluster_api_names.iter().any(|name| name == target.host()) {
            return Err(RefusedFor::ClusterApi);
        }
        let same_place = target.scheme() == own.scheme() && target.host() == own.host() && target.port() == own.port();
        if !same_place {
            return Err(RefusedFor::LeavesDestination);
        }
        if !stays_under(target, prefix) {
            return Err(RefusedFor::LeavesPrefix);
        }
        Ok(())
    }
}

/// Whether two keys' places are one: the same header, which a basic password's is too (`authorization`), or one body,
/// which holds one form, so a JSON field and a form field are one place, as two fields of one name are, and as two JSON
/// fields are when one is inside the other (`env` and `env.TOKEN`), whose order would decide what is sent.
fn one_place(one: &KeyPlace, other: &KeyPlace) -> bool {
    let header = |place: &KeyPlace| match place {
        KeyPlace::HeaderOf { header, .. } => Some(header.as_str().to_ascii_lowercase()),
        KeyPlace::BasicPasswordOf { .. } => Some("authorization".to_owned()),
        KeyPlace::JsonFieldOf { .. }
        | KeyPlace::FormFieldOf { .. }
        | KeyPlace::Header(_)
        | KeyPlace::QueryParameter(_) => None,
    };
    let under = |long: &str, short: &str| long.strip_prefix(short).is_some_and(|rest| rest.starts_with('.'));
    match (one, other) {
        (KeyPlace::JsonFieldOf { field: a, .. }, KeyPlace::JsonFieldOf { field: b, .. }) => {
            a == b || under(a.as_str(), b.as_str()) || under(b.as_str(), a.as_str())
        }
        (KeyPlace::FormFieldOf { field: a, .. }, KeyPlace::FormFieldOf { field: b, .. }) => a == b,
        (KeyPlace::JsonFieldOf { .. }, KeyPlace::FormFieldOf { .. })
        | (KeyPlace::FormFieldOf { .. }, KeyPlace::JsonFieldOf { .. }) => true,
        _ => header(one).is_some_and(|name| header(other).as_ref() == Some(&name)),
    }
}

pub(crate) fn refused(hop: u32, cause: RefusedFor) -> Outcome {
    Outcome::Refused(Refused { hop, cause })
}

fn ended_by(hop: u32, error: ClientError) -> Outcome {
    match error {
        ClientError::Header => refused(hop, RefusedFor::Header),
        ClientError::Connect(ConnectRefused::Private(address)) => refused(hop, RefusedFor::PrivateAddress(address)),
        ClientError::Connect(connect) => refused(hop, RefusedFor::Connect(connect)),
        ClientError::NotConnected(_) => Outcome::Failed(error),
        ClientError::Lost(_) | ClientError::Reply(_) => Outcome::Unknown(error),
    }
}

/// The destination's fixed scheme, host and port, with what was supplied joined under its prefix with one
/// slash between, normalised once, the whole through the one parse.
fn first_target(endpoint: &Endpoint, supplied: &str) -> Result<Target, ParseRefused> {
    let scheme = match endpoint.scheme {
        door::Scheme::Http => Scheme::Http,
        door::Scheme::Https => Scheme::Https,
    };
    let prefix = endpoint.path_prefix.as_str();
    let path = if supplied.is_empty() || supplied.starts_with('?') {
        format!("{prefix}{supplied}")
    } else {
        let (prefix, rest) = (prefix.trim_end_matches('/'), supplied.trim_start_matches('/'));
        format!("{prefix}/{rest}")
    };
    Target::parse(&written(scheme, &endpoint.host, endpoint.port, &normalised(&path)))
}

/// Where a `Location` points from here, through the one parse. Only text that names no place of its own is
/// read against this target. The rest names its own, and the door's check then reads what that is.
fn next_target(from: &Target, location: &str) -> Result<Target, ParseRefused> {
    let whole = if let Some(rest) = location.strip_prefix("//") {
        format!("{}://{rest}", scheme_word(from.scheme()))
    } else if names_a_scheme(location) {
        location.to_owned()
    } else {
        let path = against(from.path_and_query(), location);
        return Target::parse(&written(from.scheme(), from.host(), from.port(), &normalised(&path)));
    };
    let place = Target::parse(&whole)?;
    let path = normalised(place.path_and_query());
    Target::parse(&written(place.scheme(), place.host(), place.port(), &path))
}

/// Does this say a scheme, before any path or query can start? What reads that way goes to the parse whole,
/// so a form it refuses is not read as a path.
fn names_a_scheme(location: &str) -> bool {
    let first = location.split(['/', '?']).next().unwrap_or_default();
    first.contains(':')
}

/// A path that names no place of its own, read against the path of the target it came from.
fn against(from: &str, location: &str) -> String {
    let (path, _) = in_two(from);
    if location.starts_with('/') {
        return location.to_owned();
    }
    if location.starts_with('?') {
        return format!("{path}{location}");
    }
    let directory = path.trim_end_matches(|letter| letter != '/');
    format!("{directory}{location}")
}

fn written(scheme: Scheme, host: &str, port: u16, path_and_query: &str) -> String {
    let scheme = scheme_word(scheme);
    if host.contains(':') {
        format!("{scheme}://[{host}]:{port}{path_and_query}")
    } else {
        format!("{scheme}://{host}:{port}{path_and_query}")
    }
}

fn scheme_word(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Http => "http",
        Scheme::Https => "https",
    }
}

/// The path, and the query with its mark if there is one.
fn in_two(path_and_query: &str) -> (&str, &str) {
    let end = path_and_query.find('?').unwrap_or(path_and_query.len());
    path_and_query.split_at_checked(end).unwrap_or((path_and_query, ""))
}

/// The one normalising: the path with its dot segments gone. The query stays as it was written.
fn normalised(path_and_query: &str) -> String {
    let (path, query) = in_two(path_and_query);
    format!("{}{query}", without_dots(path))
}

/// Removes `.` and `..`, however a dot is written, as a far side would. Going up from the root stays there,
/// so what that leaves is what the prefix check reads.
fn without_dots(path: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut segments = path.strip_prefix('/').unwrap_or(path).split('/').peekable();
    while let Some(segment) = segments.next() {
        let plain = segment.replace("%2e", ".").replace("%2E", ".");
        if plain == ".." {
            kept.pop();
        }
        if plain == "." || plain == ".." {
            if segments.peek().is_none() {
                kept.push("");
            }
        } else {
            kept.push(segment);
        }
    }
    format!("/{}", kept.join("/"))
}

/// Is this target's path under the prefix, whole segments of it, however its far side reads an escape? A
/// prefix of `/v1` holds `/v1/x` and not `/v10/x`, and `/v1/..%2fadmin` is read as `/admin` by some.
fn stays_under(target: &Target, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    let holds = |path: &str| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let (path, _) = in_two(target.path_and_query());
    holds(path) && holds(&without_dots(&as_far_as_it_decodes(path)))
}

fn as_far_as_it_decodes(path: &str) -> String {
    let mut read = path.to_owned();
    loop {
        let once = READ_AS_PATH
            .iter()
            .fold(read.clone(), |text, (from, to)| text.replace(from, to));
        if once == read {
            return read;
        }
        read = once;
    }
}

/// A descriptor's headers without any `Host`, in any case and whatever it holds: only the client writes one,
/// from the target.
fn without_host<'a>(headers: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let kept = headers.iter().filter(|(name, _)| !name.eq_ignore_ascii_case("host"));
    kept.copied().collect()
}

/// What a redirect's status asks of the next hop.
#[derive(Clone, Copy)]
enum Redirect {
    /// 301 and 302, which read as a 303 after a POST.
    Moved,
    /// 303: the answer is elsewhere.
    SeeOther,
    /// 307 and 308: the same again, there.
    SameAgain,
}

/// A redirect and its `Location`, if this reply is one to follow.
fn location_to_follow(reply: &Reply) -> Option<(Redirect, &str)> {
    let redirect = match reply.status {
        301 | 302 => Redirect::Moved,
        303 => Redirect::SeeOther,
        307 | 308 => Redirect::SameAgain,
        _ => return None,
    };
    let location = reply.headers.iter().find(|(name, _)| name == "location")?;
    Some((redirect, location.1.as_str()))
}

/// What the next hop asks. A 303 asks for the answer elsewhere, and a 301 or a 302 reads that way after a POST,
/// so those go on as a GET with no body.
fn after_redirect(redirect: Redirect, method: Method, body: &[u8]) -> (Method, &[u8]) {
    let becomes_get = match redirect {
        Redirect::SeeOther => method != Method::Head,
        Redirect::Moved => method == Method::Post,
        Redirect::SameAgain => false,
    };
    if becomes_get {
        (Method::Get, &[])
    } else {
        (method, body)
    }
}
