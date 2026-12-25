//! The kernel's one HTTP client (S-DOOR-01).
//!
//! Every outbound connection the kernel makes goes through here, apart from the pinned runtime's own
//! bucket client and node transport: the egress adapter for app effects, and the kernel's own connections
//! to operator-configured endpoints. App policy sits above this file, in the egress adapter, so those endpoints
//! skip it. Nothing here skips the one parse, [`Target::parse`], or the one connect check, in
//! `Client::connect`. The kernel keeps no native adapter and no code for any one service: what a
//! request means to the far side is its caller's, and what it is to the kernel is bytes.
//!
//! It speaks HTTP/1.1 and uses each connection once. It follows no redirect: a 3xx comes back as a
//! reply, and the next hop is another [`Client::send`], which checks that hop again.
//!
//! An `https` target gets TLS on the connection that reached the address checked, before any byte of a request:
//! rustls's own client, which checks the server's certificate and name against the authorities the client
//! trusts and no others (decision 143, item 12). A node's client trusts exactly the authorities its operator
//! names, and runs rustls's standard provider, with the operator's own randomness and clock. The simulator's
//! runs the same rustls over its own network, with one difference, which its [`World`] gives: its key exchange
//! draws its randomness from the seed, as every random byte there does.
//!
//! This file defines no limit. Each caller brings its own, from `temper_ir::limits`, in [`Bounds`].

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::mem;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use rustls::client::{ClientConnectionData, Resumption, UnbufferedClientConnection};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::ServerName;
use rustls::time_provider::{DefaultTimeProvider, TimeProvider};

use crate::sign::StoreKeys;
use rustls::unbuffered::{
    ConnectionState, EncodeError, EncodeTlsData, EncryptError, InsufficientSizeError, WriteTraffic,
};
use rustls::{CertificateError, ClientConfig, RootCertStore};
use temper_io::net::{CertificateRefused, CountedNetwork, NetError, Network, Pending, Stream};

use crate::authorities::Authorities;
use temper_ir::errors::{InputError, LimitReached};
use temper_ir::limits::{Bytes, Limit, Milliseconds, UPLOAD_STREAM_CHUNK};

pub use target::{ParseRefused, Scheme, Target};

/// A destination that passed the client's one parse. A [`Target`]'s fields are private to this module,
/// so the compiler holds everything outside it to what it offers, and it offers only [`Target::parse`].
/// Nothing here builds or changes a target but the parse. A path a module supplies joins its destination
/// as text, and the whole goes through the parse. `checks/one-way-out/held.rs` holds this module word for
/// word, and a change here changes that in the same commit.
mod target {
    use core::net::{Ipv4Addr, Ipv6Addr};

    /// What a request speaks on the wire.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Scheme {
        Http,
        Https,
    }

    impl Scheme {
        /// The port it uses when a target names none, as a target would name it.
        fn default_port(self) -> Result<u16, ParseRefused> {
            checked_port(match self {
                Self::Http => "80",
                Self::Https => "443",
            })
        }
    }

    /// A destination that passed the one parse. It does not print, since a query can hold what a caller
    /// would not log.
    #[derive(Clone, PartialEq, Eq)]
    pub struct Target {
        scheme: Scheme,
        host: String,
        port: u16,
        path_and_query: String,
    }

    /// Why text is not a [`Target`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ParseRefused {
        /// A byte that is not visible ASCII, or a backslash, which parsers read in different ways.
        Byte,
        /// A scheme other than `http` or `https`, in lower case.
        Scheme,
        /// A user or password in the authority, where one parser's host is another's user.
        Credentials,
        /// A fragment, which never leaves the client and so has no business in a destination.
        Fragment,
        /// A host that is not a plain name or an address in its one written form.
        Host,
        /// A port that is not a number from 1 to 65535.
        Port,
    }

    impl Target {
        /// The client's one parse. It takes one strict form and refuses the rest, so what it reads as the
        /// host can't differ from what anything else would.
        pub fn parse(text: &str) -> Result<Self, ParseRefused> {
            if !text.bytes().all(|byte| byte.is_ascii_graphic()) || text.contains('\\') {
                return Err(ParseRefused::Byte);
            }
            if text.contains('#') {
                return Err(ParseRefused::Fragment);
            }
            let (scheme, rest) = if let Some(rest) = text.strip_prefix("https://") {
                (Scheme::Https, rest)
            } else if let Some(rest) = text.strip_prefix("http://") {
                (Scheme::Http, rest)
            } else {
                return Err(ParseRefused::Scheme);
            };
            let end = rest.find(['/', '?']).unwrap_or(rest.len());
            let (authority, tail) = rest.split_at_checked(end).ok_or(ParseRefused::Host)?;
            if authority.contains('@') {
                return Err(ParseRefused::Credentials);
            }
            let (host, port) = split_authority(authority)?;
            let host = checked_host(host)?;
            let port = port.map_or_else(|| scheme.default_port(), checked_port)?;
            let path_and_query = if tail.starts_with('/') {
                tail.to_string()
            } else {
                format!("/{tail}")
            };
            Ok(Target {
                scheme,
                host,
                port,
                path_and_query,
            })
        }

        pub fn scheme(&self) -> Scheme {
            self.scheme
        }

        /// The name or address, in lower case and with no brackets.
        pub fn host(&self) -> &str {
            &self.host
        }

        pub fn port(&self) -> u16 {
            self.port
        }

        /// What a request's first line says, which holds only what the parse let through. The egress adapter's policy
        /// check reads the path here, so it checks what the connection sends.
        pub fn path_and_query(&self) -> &str {
            &self.path_and_query
        }

        /// As a `Host` header says it.
        pub(super) fn authority(&self) -> String {
            let host = if self.host.contains(':') {
                format!("[{}]", self.host)
            } else {
                self.host.clone()
            };
            if self.scheme.default_port() == Ok(self.port) {
                host
            } else {
                format!("{host}:{}", self.port)
            }
        }
    }

    /// The host and, if there is one, the port's text.
    fn split_authority(authority: &str) -> Result<(&str, Option<&str>), ParseRefused> {
        if let Some(rest) = authority.strip_prefix('[') {
            let (address, after) = rest.split_once(']').ok_or(ParseRefused::Host)?;
            if address.parse::<Ipv6Addr>().is_err() {
                return Err(ParseRefused::Host);
            }
            return match after.strip_prefix(':') {
                Some(port) => Ok((address, Some(port))),
                None if after.is_empty() => Ok((address, None)),
                None => Err(ParseRefused::Host),
            };
        }
        match authority.split_once(':') {
            Some((host, port)) => Ok((host, Some(port))),
            None => Ok((authority, None)),
        }
    }

    /// A host in its one written form. A name that ends in a number is an address to some parsers however
    /// it is written, as `2130706433` and `0x7f.1` are, so it must be an address written the plain way.
    fn checked_host(host: &str) -> Result<String, ParseRefused> {
        let host = host.to_ascii_lowercase();
        if host.parse::<Ipv6Addr>().is_ok() {
            return Ok(host);
        }
        let is_label = |label: &str| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        };
        if !host.split('.').all(is_label) {
            return Err(ParseRefused::Host);
        }
        let last = host.rsplit('.').next().unwrap_or_default();
        let ends_in_number = last.bytes().all(|byte| byte.is_ascii_digit()) || last.starts_with("0x");
        if ends_in_number && host.parse::<Ipv4Addr>().is_err() {
            return Err(ParseRefused::Host);
        }
        Ok(host)
    }

    fn checked_port(text: &str) -> Result<u16, ParseRefused> {
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ParseRefused::Port);
        }
        match text.parse::<u16>() {
            Ok(port) if port != 0 => Ok(port),
            _ => Err(ParseRefused::Port),
        }
    }
}

/// What a request asks the far side to do: the kernel's one list of the methods an egress sends, with their words.
pub use temper_kernel::module_call::EgressMethod as Method;

/// One request. It does not print, since its headers and body can hold a secret.
pub struct Request<'a> {
    pub method: Method,
    pub target: &'a Target,
    /// Names and values, none of them one the client writes itself (`WRITTEN_HERE`).
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
}

/// The headers that say where a request goes and where it ends. The client writes these, so no caller
/// can make one request read as two.
const WRITTEN_HERE: [&str; 4] = ["connection", "content-length", "host", "transfer-encoding"];
/// What a header's name may hold besides letters and digits.
const NAME_MARKS: &[u8] = b"!#$%&'*+-.^_`|~";

/// A whole reply. It does not print, since it can hold anything the far side sent.
pub struct Reply {
    pub status: u16,
    /// Each name in lower case, in the order they came.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A reply whose status and headers are read and whose body is still on its connection ([`Client::open`]). It does
/// not print, for the same reason as [`Reply`].
pub struct Opened {
    pub status: u16,
    /// Each name in lower case, in the order they came.
    pub headers: Vec<(String, String)>,
    pub body: ReplyBody,
}

/// A reply's body, read off its connection a part at a time.
pub struct ReplyBody {
    incoming: Incoming,
    /// What is left of a body that said its length up front, or none for one that did not, which this does not read.
    left: Option<u64>,
}

impl ReplyBody {
    /// How many bytes the body is, if the reply said it before the body: the one figure its caller can check against
    /// what it asked for before it reads a byte.
    #[must_use]
    pub fn length(&self) -> Option<u64> {
        self.left
    }

    /// The body's next part, as much of it as one receive brought, or none once all of it has come. Each part is held
    /// only until its caller takes it. A body of no stated length is refused, since nothing would bound it.
    pub async fn part(&mut self) -> Result<Option<Vec<u8>>, ClientError> {
        let Some(left) = self.left else {
            return Err(malformed("a body that did not say its length"));
        };
        if left == 0 {
            return Ok(None);
        }
        if self.incoming.buffered.is_empty() {
            let step = self.incoming.bounds.step.value();
            let bytes = self.incoming.stream.receive(step).await.map_err(ClientError::Lost)?;
            if bytes.is_empty() {
                return Err(malformed("a reply that ended inside its body"));
            }
            self.incoming.buffered = bytes;
        }
        let take = usize::try_from(left)
            .unwrap_or(usize::MAX)
            .min(self.incoming.buffered.len());
        let rest = self.incoming.buffered.split_off(take);
        let part = mem::replace(&mut self.incoming.buffered, rest);
        self.left = Some(left.saturating_sub(u64::try_from(part.len()).unwrap_or(u64::MAX)));
        Ok(Some(part))
    }
}

/// What one call may cost, each from its caller's own limit (C-04), and what it may reach.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    /// All the reply's bytes on the wire, its head included.
    pub reply: Limit<Bytes>,
    /// Each step: connecting, sending, and each wait for more of the reply.
    pub step: Limit<Milliseconds>,
    pub addresses: Addresses,
}

/// Which addresses a call may reach, past what `check_address` refuses every call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Addresses {
    /// An operator's endpoint, which may sit on the cluster's own network (S-DOOR-01).
    Any,
    /// An app's destination, which reaches no loopback, link-local or private address (S-DOOR-08).
    PublicOnly,
}

/// What the connect check refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectRefused {
    /// The name resolved to no address at all.
    NoAddress,
    /// An address that is no destination: unspecified, multicast, broadcast or link-local, where a
    /// cloud's metadata service answers.
    NotADestination(IpAddr),
    /// The connection reached another address than the one checked.
    ReachedAnother { checked: SocketAddr, reached: SocketAddr },
    /// A loopback, link-local or private address, for a call that may reach public ones alone.
    Private(IpAddr),
}

/// Why a call has no reply. The first three mean nothing left the kernel. The last two mean a request
/// may have reached the far side, so what it did there is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientError {
    /// A header a request may not carry: its name or value could be read as more than one header, or
    /// it is one the client writes itself.
    Header,
    /// The connect check refused.
    Connect(ConnectRefused),
    /// No connection could be made.
    NotConnected(NetError),
    /// The connection failed after it was made.
    Lost(NetError),
    /// What came back is past its limit or is not HTTP.
    Reply(InputError),
}

impl From<ConnectRefused> for ClientError {
    fn from(refused: ConnectRefused) -> Self {
        Self::Connect(refused)
    }
}

impl From<LimitReached> for ClientError {
    fn from(reached: LimitReached) -> Self {
        Self::Reply(InputError::Limit(reached))
    }
}

fn malformed(reading: &'static str) -> ClientError {
    ClientError::Reply(InputError::Malformed { reading })
}

/// What a network's world gives the TLS a client puts on its connections there: the crypto rustls runs, the clock
/// it reads a certificate's dates by, and the authorities it trusts. Only the simulator has one. A node's is
/// [`Client::on_this_host`]'s, and the one way the simulator's differs is its key exchange, whose randomness is
/// the seed's.
pub trait World: Network {
    fn crypto(&self) -> Arc<CryptoProvider>;
    fn calendar(&self) -> Arc<dyn TimeProvider>;
    fn authorities(&self) -> RootCertStore;
}

/// The kernel's one HTTP client.
pub struct Client {
    network: Box<dyn Network>,
    /// What every `https` connection is guarded by, a copy of it for each, or why none can be. Its clock, which it
    /// reads a certificate's dates by, is the one a signed request's time is read from too.
    guard: Result<ClientConfig, NetError>,
    /// The keys it signs each request with, when it calls an S3 store that wants them (the vault's, S-DOOR-03).
    signs: Option<StoreKeys>,
}

/// One node's count of the connections to outside destinations it holds open, under `OUTSIDE_CONNECTIONS_AT_ONCE`
/// (`temper_ir::limits`): a node makes one and hands it to each client it makes on this host, so every client's
/// connections count against the one file table of the node's process. A clone counts in the same count.
#[derive(Clone, Debug, Default)]
pub struct OutsideConnections(Arc<AtomicU64>);

impl Client {
    /// The client a node uses: this host's OS network, each connection counted in the node's one count of them, and
    /// rustls's standard provider, trusting exactly these authorities, which its operator names in one file. With none,
    /// no `https` target is reached.
    pub fn on_this_host(trusted: &Authorities, open: &OutsideConnections) -> Self {
        let crypto = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        Self {
            network: Box::new(CountedNetwork::counted_in(open.0.clone())),
            guard: guard_of(crypto, Arc::new(DefaultTimeProvider), Arc::clone(&trusted.0)),
            signs: None,
        }
    }

    /// The client over another world's network, such as the simulator's, with the TLS that world gives.
    pub fn over(network: Box<impl World + 'static>) -> Self {
        let guard = guard_of(network.crypto(), network.calendar(), network.authorities());
        Self {
            network,
            guard,
            signs: None,
        }
    }

    /// This client signing each request it sends with these keys, by the clock its TLS reads.
    #[must_use]
    pub fn signing_with(self, keys: StoreKeys) -> Self {
        Self {
            signs: Some(keys),
            ..self
        }
    }

    /// Sends one request and reads its whole reply.
    pub async fn send(&self, request: &Request<'_>, bounds: Bounds) -> Result<Reply, ClientError> {
        let stream = self.sent(request, bounds).await?;
        read_reply(stream, request.method, bounds).await
    }

    /// Sends one request and reads its reply's status and headers, under `bounds.reply`, and leaves its body on the
    /// connection, for [`ReplyBody::part`] to read a part at a time: a body of any length passes through one
    /// receive's memory (S-READ-08). What bounds the body is its stated length, which its caller checks.
    pub async fn open(&self, request: &Request<'_>, bounds: Bounds) -> Result<Opened, ClientError> {
        let stream = self.sent(request, bounds).await?;
        let mut incoming = Incoming {
            stream,
            bounds,
            buffered: Vec::new(),
            received: 0,
        };
        let (status, headers, framing) = incoming.head(request.method).await?;
        let left = match framing {
            Framing::Empty => Some(0),
            Framing::Length(length) => Some(length),
            Framing::Chunked | Framing::UntilClosed => None,
        };
        Ok(Opened {
            status,
            headers,
            body: ReplyBody { incoming, left },
        })
    }

    /// One request, signed when this client signs, sent whole on a connection of its own, which is handed back for its
    /// reply.
    async fn sent(&self, request: &Request<'_>, bounds: Bounds) -> Result<Box<dyn Stream>, ClientError> {
        let head = match &self.signs {
            None => head_of(request)?,
            Some(keys) => {
                let now = (self.guard.as_ref().ok())
                    .and_then(|guard| guard.time_provider.current_time())
                    .ok_or(malformed("the clock a signed request is made at"))?;
                let target = (request.target.authority(), request.target.path_and_query());
                let signed = keys
                    .headers(request.method, (&target.0, target.1), request.body, now.as_secs())
                    .ok_or(malformed("the clock a signed request is made at"))?;
                let mut headers = request.headers.to_vec();
                headers.extend(signed.iter().map(|(name, value)| (*name, value.as_str())));
                head_of(&Request {
                    headers: &headers,
                    ..*request
                })?
            }
        };
        let step = bounds.step.value();
        let mut stream = self.connect(request.target, bounds).await?;
        stream.send(&head, step).await.map_err(ClientError::Lost)?;
        stream.send(request.body, step).await.map_err(ClientError::Lost)?;
        Ok(stream)
    }

    /// Sends one request whose body is read from `reader` in `UPLOAD_STREAM_CHUNK` chunks without buffering the whole
    /// payload in memory (S-READ-08), using the precomputed `body_hash` hex for S3 SigV4 signing when configured.
    pub async fn send_stream<R: std::io::Read>(
        &self,
        method: Method,
        target: &Target,
        headers: &[(&str, &str)],
        (length, body_hash): (u64, &str),
        reader: &mut R,
        bounds: Bounds,
    ) -> Result<Reply, ClientError> {
        let head = match &self.signs {
            None => head_with_length(method, target, headers, length)?,
            Some(keys) => {
                let now = (self.guard.as_ref().ok())
                    .and_then(|guard| guard.time_provider.current_time())
                    .ok_or(malformed("the clock a signed request is made at"))?;
                let signed = keys
                    .headers_for_hash(
                        method,
                        (&target.authority(), target.path_and_query()),
                        body_hash,
                        now.as_secs(),
                    )
                    .ok_or(malformed("the clock a signed request is made at"))?;
                let mut all = headers.to_vec();
                all.extend(signed.iter().map(|(name, value)| (*name, value.as_str())));
                head_with_length(method, target, &all, length)?
            }
        };
        // Each send below waits at most one step for the store to take its buffer, a progress rule on every chunk, so
        // a store that stops taking bytes ends the upload within a step and a large file is never cut off by a clock.
        let step = bounds.step.value();
        let mut stream = self.connect(target, bounds).await?;
        stream.send(&head, step).await.map_err(ClientError::Lost)?;
        let chunk_size = usize::try_from(UPLOAD_STREAM_CHUNK.value().0.min(length)).unwrap_or(usize::MAX);
        let mut buf = vec![0_u8; chunk_size];
        let mut left = length;
        while left > 0 {
            let want = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
            let read = loop {
                match reader.read(buf.get_mut(..want).unwrap_or_default()) {
                    Ok(count) => break count,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => return Err(ClientError::Lost(NetError::Closed)),
                }
            };
            if read == 0 {
                return Err(ClientError::Lost(NetError::Closed));
            }
            stream
                .send(buf.get(..read).unwrap_or_default(), step)
                .await
                .map_err(ClientError::Lost)?;
            left = left.saturating_sub(u64::try_from(read).unwrap_or(u64::MAX));
        }
        read_reply(stream, method, bounds).await
    }

    /// The client's one connect check. Every address the name gives must pass before any is dialled,
    /// and the connection must have reached the address that passed. `checks/one-way-out/held.rs` holds
    /// this, `check_address` and `is_same_place` word for word, and a change here changes that too.
    async fn connect(&self, target: &Target, bounds: Bounds) -> Result<Box<dyn Stream>, ClientError> {
        let addresses = self
            .network
            .resolve(target.host(), target.port())
            .await
            .map_err(ClientError::NotConnected)?;
        if addresses.is_empty() {
            return Err(ConnectRefused::NoAddress.into());
        }
        for address in &addresses {
            check_address(address.ip())?;
            check_reach(address.ip(), bounds.addresses)?;
        }
        let mut failed = NetError::NoSuchName;
        for address in addresses {
            match self.network.open(address, bounds.step.value()).await {
                Ok(stream) => {
                    let reached = stream.peer().map_err(ClientError::NotConnected)?;
                    if !is_same_place(reached, address) {
                        let checked = address;
                        return Err(ConnectRefused::ReachedAnother { checked, reached }.into());
                    }
                    return match target.scheme() {
                        Scheme::Http => Ok(stream),
                        Scheme::Https => self.guarded(stream, target.host(), bounds).await,
                    };
                }
                Err(error) => failed = error,
            }
        }
        Err(ClientError::NotConnected(failed))
    }

    /// TLS on a connection that reached the address checked, through rustls's own client: its whole handshake,
    /// and its check of the certificate and the name, before any byte of a request. A refusal comes back as the
    /// connection not made, since nothing of the request left. `checks/one-way-out/held.rs` holds this word for
    /// word.
    async fn guarded(
        &self,
        stream: Box<dyn Stream>,
        host: &str,
        bounds: Bounds,
    ) -> Result<Box<dyn Stream>, ClientError> {
        let Ok(settings) = &self.guard else {
            return Err(ClientError::NotConnected(NetError::Handshake));
        };
        let name = ServerName::try_from(host.to_owned()).map_err(|_| ClientError::NotConnected(NetError::Handshake))?;
        let tls = UnbufferedClientConnection::new(Arc::new(settings.clone()), name)
            .map_err(|error| ClientError::NotConnected(refused(&error)))?;
        let mut guarded = Guarded {
            stream,
            tls,
            incoming: Vec::new(),
            outgoing: Vec::new(),
            plain: Vec::new(),
            ended: false,
        };
        guarded.handshake(bounds).await?;
        Ok(Box::new(guarded))
    }
}

/// The one TLS a client puts on an `https` connection: rustls's own, checking each server's certificate and name
/// against these authorities and no others, by the time `calendar` says, and keeping nothing from one connection
/// for the next. rustls replaces its check only through what it calls `dangerous`, which no kernel file says, and
/// `checks/one-way-out/held.rs` holds this word for word.
fn guard_of(
    crypto: Arc<CryptoProvider>,
    calendar: Arc<dyn TimeProvider>,
    trusted: impl Into<Arc<RootCertStore>>,
) -> Result<ClientConfig, NetError> {
    let mut config = ClientConfig::builder_with_details(crypto, calendar)
        .with_safe_default_protocol_versions()
        .map_err(|_| NetError::Handshake)?
        .with_root_certificates(trusted)
        .with_no_client_auth();
    config.resumption = Resumption::disabled();
    Ok(config)
}

/// Why rustls refused, as the network says it: a certificate it would not take, or anything else of TLS.
fn refused(error: &rustls::Error) -> NetError {
    let rustls::Error::InvalidCertificate(why) = error else {
        return NetError::Handshake;
    };
    let out_of_time = matches!(
        why,
        CertificateError::Expired
            | CertificateError::ExpiredContext { .. }
            | CertificateError::NotValidYet
            | CertificateError::NotValidYetContext { .. }
    );
    let other_name = matches!(
        why,
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
    );
    NetError::Certificate(if out_of_time {
        CertificateRefused::Expired
    } else if other_name {
        CertificateRefused::OtherName
    } else {
        CertificateRefused::Untrusted
    })
}

/// What rustls's client wants once it has read what came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    /// To send what it wrote out.
    Send,
    /// More from the far side, to go on with its handshake.
    More,
    /// Nothing: its handshake is done, and it has read what it could.
    Nothing,
}

/// A connection with TLS on it. What goes out is sealed and what comes in opened by rustls, on the network's
/// connection under it, each step under the deadline its caller gives.
struct Guarded {
    stream: Box<dyn Stream>,
    tls: UnbufferedClientConnection,
    /// What came from the far side and rustls has not read yet.
    incoming: Vec<u8>,
    /// What rustls wrote that has not gone out yet.
    outgoing: Vec<u8>,
    /// What rustls opened that no caller has had yet.
    plain: Vec<u8>,
    /// The far side said its last, in TLS's own words.
    ended: bool,
}

impl Guarded {
    /// One turn of rustls over what came so far. Once it may, it seals what `sealing` holds, and takes it.
    fn turn(&mut self, sealing: &mut Option<&[u8]>) -> Result<Wants, NetError> {
        loop {
            let status = self.tls.process_tls_records(&mut self.incoming);
            let discard = status.discard;
            let wants = match status.state {
                Err(error) => Err(refused(&error)),
                Ok(ConnectionState::ReadTraffic(mut traffic)) => {
                    let mut read = Ok(None);
                    while let Some(record) = traffic.next_record() {
                        match record {
                            Ok(record) => self.plain.extend_from_slice(record.payload),
                            Err(error) => read = Err(refused(&error)),
                        }
                    }
                    read
                }
                Ok(ConnectionState::EncodeTlsData(mut encoding)) => {
                    encode(&mut encoding, &mut self.outgoing).map(|()| None)
                }
                Ok(ConnectionState::TransmitTlsData(sending)) => {
                    sending.done();
                    Ok(Some(Wants::Send))
                }
                Ok(ConnectionState::BlockedHandshake) => Ok(Some(Wants::More)),
                Ok(ConnectionState::WriteTraffic(mut traffic)) => match sealing.take() {
                    Some(plain) => seal(&mut traffic, plain, &mut self.outgoing).map(|()| Some(Wants::Send)),
                    None => Ok(Some(Wants::Nothing)),
                },
                Ok(ConnectionState::PeerClosed) => {
                    self.ended = true;
                    Ok(None)
                }
                Ok(ConnectionState::Closed) => {
                    self.ended = true;
                    Ok(Some(Wants::Nothing))
                }
                // A client hears no early data, and a state rustls adds later is one this does not know.
                Ok(ConnectionState::ReadEarlyData(_)) => Err(NetError::Handshake),
                Ok(_) => Err(NetError::Handshake),
            };
            let rest = self.incoming.split_off(discard.min(self.incoming.len()));
            self.incoming = rest;
            if let Some(wants) = wants? {
                return Ok(wants);
            }
        }
    }

    async fn flush(&mut self, within: Milliseconds) -> Result<(), NetError> {
        let out = mem::take(&mut self.outgoing);
        self.stream.send(&out, within).await
    }

    /// The far side's next bytes, for rustls to read. A far side that closed before TLS said it was done may have
    /// been cut short, so that is the connection ending under way, never the end of what it sent.
    async fn more(&mut self, within: Milliseconds) -> Result<u64, NetError> {
        let bytes = self.stream.receive(within).await?;
        if bytes.is_empty() {
            return Err(NetError::Closed);
        }
        self.incoming.extend_from_slice(&bytes);
        Ok(u64::try_from(bytes.len()).unwrap_or(u64::MAX))
    }

    /// rustls's handshake, to its end: each step under the step's deadline, as a connection's are, and each byte
    /// the far side sends counted against the reply's cap, as a reply's are. Whatever ends it, nothing of the request
    /// has left, so the connection was not made.
    async fn handshake(&mut self, bounds: Bounds) -> Result<(), ClientError> {
        let step = bounds.step.value();
        let mut received = 0_u64;
        loop {
            match self.turn(&mut None).map_err(ClientError::NotConnected)? {
                Wants::Send => self.flush(step).await.map_err(ClientError::NotConnected)?,
                Wants::More if self.ended => return Err(ClientError::NotConnected(NetError::Closed)),
                Wants::More => {
                    let count = self.more(step).await.map_err(ClientError::NotConnected)?;
                    received = received.saturating_add(count);
                    // Nothing of the request has left, so a far side past the cap has only broken TLS's rules.
                    if bounds.reply.within(Bytes(received)).is_err() {
                        return Err(ClientError::NotConnected(NetError::Handshake));
                    }
                }
                Wants::Nothing => return Ok(()),
            }
        }
    }

    async fn sealed(&mut self, bytes: &[u8], within: Milliseconds) -> Result<(), NetError> {
        let mut sealing = Some(bytes);
        loop {
            let wants = self.turn(&mut sealing)?;
            if wants == Wants::Send {
                self.flush(within).await?;
            }
            if sealing.is_none() && self.outgoing.is_empty() {
                return Ok(());
            }
            if wants == Wants::Nothing {
                return Err(NetError::Closed);
            }
            if wants == Wants::More {
                self.more(within).await?;
            }
        }
    }

    async fn opened(&mut self, within: Milliseconds) -> Result<Vec<u8>, NetError> {
        loop {
            if !self.plain.is_empty() {
                return Ok(mem::take(&mut self.plain));
            }
            if self.ended {
                return Ok(Vec::new());
            }
            match self.turn(&mut None)? {
                Wants::Send => self.flush(within).await?,
                _ if !self.plain.is_empty() || self.ended => {}
                Wants::More | Wants::Nothing => {
                    self.more(within).await?;
                }
            }
        }
    }
}

impl Stream for Guarded {
    fn peer(&self) -> Result<SocketAddr, NetError> {
        self.stream.peer()
    }

    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Pending<'a, ()> {
        Box::pin(self.sealed(bytes, within))
    }

    fn receive(&mut self, within: Milliseconds) -> Pending<'_, Vec<u8>> {
        Box::pin(self.opened(within))
    }
}

/// What rustls wrote of its handshake, at the end of `into`.
fn encode(encoding: &mut EncodeTlsData<'_, ClientConnectionData>, into: &mut Vec<u8>) -> Result<(), NetError> {
    let needed = match encoding.encode(&mut []) {
        Ok(_) => return Ok(()),
        Err(EncodeError::InsufficientSize(InsufficientSizeError { required_size })) => required_size,
        Err(EncodeError::AlreadyEncoded) => return Err(NetError::Handshake),
    };
    let at = into.len();
    into.resize(at.saturating_add(needed), 0);
    let written = encoding
        .encode(into.get_mut(at..).unwrap_or_default())
        .map_err(|_| NetError::Handshake)?;
    into.truncate(at.saturating_add(written));
    Ok(())
}

/// `plain`, sealed by rustls, at the end of `into`.
fn seal(
    traffic: &mut WriteTraffic<'_, ClientConnectionData>,
    plain: &[u8],
    into: &mut Vec<u8>,
) -> Result<(), NetError> {
    let needed = match traffic.encrypt(plain, &mut []) {
        Ok(_) => return Ok(()),
        Err(EncryptError::InsufficientSize(InsufficientSizeError { required_size })) => required_size,
        Err(EncryptError::EncryptExhausted) => return Err(NetError::Handshake),
    };
    let at = into.len();
    into.resize(at.saturating_add(needed), 0);
    let written = traffic
        .encrypt(plain, into.get_mut(at..).unwrap_or_default())
        .map_err(|_| NetError::Handshake)?;
    into.truncate(at.saturating_add(written));
    Ok(())
}

/// Refuses what is never a destination. An IPv4 address written as IPv6 is the IPv4 one.
fn check_address(address: IpAddr) -> Result<(), ConnectRefused> {
    let refused = match address.to_canonical() {
        IpAddr::V4(v4) => v4.is_unspecified() || v4.is_multicast() || v4.is_broadcast() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unspecified() || v6.is_multicast() || v6.is_unicast_link_local(),
    };
    if refused {
        return Err(ConnectRefused::NotADestination(address));
    }
    Ok(())
}

/// Refuses what this call may not reach. This reads every address a socket could connect to, since `connect`
/// dials only what passed it and refuses a connection that reached anything else (S-DOOR-08).
fn check_reach(address: IpAddr, addresses: Addresses) -> Result<(), ConnectRefused> {
    let public_only = addresses == Addresses::PublicOnly;
    if public_only && is_private(address) {
        return Err(ConnectRefused::Private(address));
    }
    Ok(())
}

/// Is this loopback, link-local or private, in any written form? An IPv4 address inside IPv6 is the IPv4 one.
fn is_private(address: IpAddr) -> bool {
    let v6 = match address {
        IpAddr::V4(v4) => return is_private_v4(v4),
        IpAddr::V6(v6) => v6,
    };
    match inside_v6(v6) {
        Some(v4) => is_private_v4(v4),
        None => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

/// Loopback, private, link-local, and the two ranges a host treats the same way: 0.0.0.0/8, this network, and
/// 100.64.0.0/10, the shared space of a carrier's or a cloud's own network.
fn is_private_v4(v4: Ipv4Addr) -> bool {
    let [first, second, ..] = v4.octets();
    let unrouted = first == 0 || (first ^ 0x64 == 0 && second >> 6 == 1);
    unrouted || v4.is_loopback() || v4.is_private() || v4.is_link_local()
}

/// The IPv4 address this one writes: mapped, compatible, NAT64 or 6to4.
fn inside_v6(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    match v6.segments() {
        [0x64, 0xff9b, 0, 0, 0, 0, high, low] | [0x2002, high, low, ..] => {
            let ([one, two], [three, four]) = (high.to_be_bytes(), low.to_be_bytes());
            Some(Ipv4Addr::new(one, two, three, four))
        }
        _ => v6.to_ipv4(),
    }
}

fn is_same_place(one: SocketAddr, other: SocketAddr) -> bool {
    one.ip().to_canonical() == other.ip().to_canonical() && one.port() == other.port()
}

fn head_of(request: &Request<'_>) -> Result<Vec<u8>, ClientError> {
    let length = u64::try_from(request.body.len()).unwrap_or(u64::MAX);
    head_with_length(request.method, request.target, request.headers, length)
}

fn head_with_length(
    method: Method,
    target: &Target,
    headers: &[(&str, &str)],
    length: u64,
) -> Result<Vec<u8>, ClientError> {
    let mut head = Vec::new();
    head.extend_from_slice(method.word().as_bytes());
    head.push(b' ');
    head.extend_from_slice(target.path_and_query().as_bytes());
    head.extend_from_slice(b" HTTP/1.1\r\n");
    push_header(&mut head, "host", &target.authority());
    for (name, value) in headers {
        if !may_carry(name, value) {
            return Err(ClientError::Header);
        }
        push_header(&mut head, name, value);
    }
    let sends_a_body = matches!(method, Method::Post | Method::Put | Method::Patch);
    if sends_a_body || length > 0 {
        push_header(&mut head, "content-length", &length.to_string());
    }
    push_header(&mut head, "connection", "close");
    head.extend_from_slice(b"\r\n");
    Ok(head)
}

/// May a request carry this header: one the client doesn't write itself, whose name and value read as one header?
pub(crate) fn may_carry(name: &str, value: &str) -> bool {
    let written_here = WRITTEN_HERE.iter().any(|own| name.eq_ignore_ascii_case(own));
    !written_here && is_header_name(name) && is_header_value(value)
}

fn push_header(head: &mut Vec<u8>, name: &str, value: &str) {
    head.extend_from_slice(name.as_bytes());
    head.extend_from_slice(b": ");
    head.extend_from_slice(value.as_bytes());
    head.extend_from_slice(b"\r\n");
}

fn is_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || NAME_MARKS.contains(&byte))
}

fn is_header_value(value: &str) -> bool {
    value.bytes().all(|byte| !byte.is_ascii_control() || byte == b'\t')
}

/// How a reply's body ends.
enum Framing {
    Empty,
    Length(u64),
    Chunked,
    UntilClosed,
}

/// The reply as it comes in, every byte counted against its limit.
struct Incoming {
    stream: Box<dyn Stream>,
    bounds: Bounds,
    buffered: Vec<u8>,
    received: u64,
}

impl Incoming {
    /// Reads what comes next, and says whether anything did.
    async fn more(&mut self) -> Result<bool, ClientError> {
        let step = self.bounds.step.value();
        let bytes = self.stream.receive(step).await.map_err(ClientError::Lost)?;
        let count = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.received = self.received.saturating_add(count);
        self.bounds.reply.within(Bytes(self.received))?;
        self.buffered.extend_from_slice(&bytes);
        Ok(!bytes.is_empty())
    }

    /// One line, without its CRLF, which it must end in.
    async fn line(&mut self) -> Result<Vec<u8>, ClientError> {
        let mut searched = 0;
        loop {
            let fresh = self.buffered.get(searched..).unwrap_or_default();
            if let Some(at) = fresh.iter().position(|byte| *byte == b'\n') {
                let after = searched.saturating_add(at).saturating_add(1);
                let rest = self.buffered.split_off(after);
                let mut line = mem::replace(&mut self.buffered, rest);
                line.pop();
                if line.pop() != Some(b'\r') {
                    return Err(malformed("the end of a line of a reply"));
                }
                return Ok(line);
            }
            searched = self.buffered.len();
            if !self.more().await? {
                return Err(malformed("a reply that ended inside a line"));
            }
        }
    }

    /// Exactly this many bytes. A count past the limit is refused before waiting for any of them.
    async fn take(&mut self, count: u64) -> Result<Vec<u8>, ClientError> {
        self.bounds.reply.within(Bytes(count))?;
        let count = usize::try_from(count).map_err(|_| malformed("a body too long to hold"))?;
        while self.buffered.len() < count {
            if !self.more().await? {
                return Err(malformed("a reply that ended inside its body"));
            }
        }
        let rest = self.buffered.split_off(count);
        Ok(mem::replace(&mut self.buffered, rest))
    }

    async fn until_closed(&mut self) -> Result<Vec<u8>, ClientError> {
        while self.more().await? {}
        Ok(mem::take(&mut self.buffered))
    }

    async fn headers(&mut self) -> Result<Vec<(String, String)>, ClientError> {
        let mut headers = Vec::new();
        loop {
            let line = self.line().await?;
            if line.is_empty() {
                return Ok(headers);
            }
            headers.push(header_of(&line)?);
        }
    }

    async fn chunks(&mut self) -> Result<Vec<u8>, ClientError> {
        let mut body = Vec::new();
        loop {
            let size = chunk_size(&self.line().await?)?;
            if size == 0 {
                break;
            }
            body.extend_from_slice(&self.take(size).await?);
            if !self.line().await?.is_empty() {
                return Err(malformed("the end of a chunk"));
            }
        }
        while !self.line().await?.is_empty() {}
        Ok(body)
    }

    /// The reply's final status and headers, past any interim one, and how its body ends.
    async fn head(&mut self, method: Method) -> Result<(u16, Vec<(String, String)>, Framing), ClientError> {
        loop {
            let status = status_in_line(&self.line().await?)?;
            let headers = self.headers().await?;
            match status {
                101 => return Err(malformed("a switch of protocol no request asked for")),
                interim if interim / 100 == 1 => {}
                204 | 304 => return Ok((status, headers, Framing::Empty)),
                _ => {
                    let framing = framing_of(method, &headers)?;
                    return Ok((status, headers, framing));
                }
            }
        }
    }
}

async fn read_reply(stream: Box<dyn Stream>, method: Method, bounds: Bounds) -> Result<Reply, ClientError> {
    let mut incoming = Incoming {
        stream,
        bounds,
        buffered: Vec::new(),
        received: 0,
    };
    let (status, headers, framing) = incoming.head(method).await?;
    let body = match framing {
        Framing::Empty => Vec::new(),
        Framing::Length(length) => incoming.take(length).await?,
        Framing::Chunked => incoming.chunks().await?,
        Framing::UntilClosed => incoming.until_closed().await?,
    };
    Ok(Reply { status, headers, body })
}

fn status_in_line(line: &[u8]) -> Result<u16, ClientError> {
    let bad = || malformed("a reply's status line");
    let mut words = line.split(|byte| *byte == b' ');
    let version = words.next().ok_or_else(bad)?;
    if version != b"HTTP/1.1" && version != b"HTTP/1.0" {
        return Err(bad());
    }
    let digits = words.next().ok_or_else(bad)?;
    let [_, _, _] = digits else {
        return Err(bad());
    };
    let text = core::str::from_utf8(digits).map_err(|_| bad())?;
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(bad());
    }
    let status = text.parse::<u16>().map_err(|_| bad())?;
    if status / 100 == 0 {
        return Err(bad());
    }
    Ok(status)
}

/// One header, as a name in lower case and a value with no space around it. A line that continues the
/// one before it has a space where a name starts, so it is refused.
fn header_of(line: &[u8]) -> Result<(String, String), ClientError> {
    let bad = || malformed("a reply's header");
    let text = String::from_utf8_lossy(line);
    let (name, value) = text.split_once(':').ok_or_else(bad)?;
    let value = value.trim_matches([' ', '\t']);
    if !is_header_name(name) || !is_header_value(value) {
        return Err(bad());
    }
    Ok((name.to_ascii_lowercase(), value.to_string()))
}

/// How the body ends. A reply that says it two ways can be read two ways, so it is refused.
fn framing_of(method: Method, headers: &[(String, String)]) -> Result<Framing, ClientError> {
    if method == Method::Head {
        return Ok(Framing::Empty);
    }
    let named = |name: &str| -> Vec<&str> {
        let found = headers.iter().filter(|(own, _)| own == name);
        found.map(|(_, value)| value.as_str()).collect()
    };
    let bad = || malformed("how a reply's body is framed");
    match (
        named("transfer-encoding").as_slice(),
        named("content-length").as_slice(),
    ) {
        ([], []) => Ok(Framing::UntilClosed),
        ([], [length]) => {
            if !length.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(bad());
            }
            length.parse::<u64>().map(Framing::Length).map_err(|_| bad())
        }
        ([coding], []) if coding.eq_ignore_ascii_case("chunked") => Ok(Framing::Chunked),
        _ => Err(bad()),
    }
}

/// A chunk's size, in hex, with any extension after it dropped.
fn chunk_size(line: &[u8]) -> Result<u64, ClientError> {
    let bad = || malformed("a chunk's size");
    let digits = line.split(|byte| *byte == b';').next().ok_or_else(bad)?;
    let text = core::str::from_utf8(digits).map_err(|_| bad())?;
    if !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(bad());
    }
    u64::from_str_radix(text, 16).map_err(|_| bad())
}
