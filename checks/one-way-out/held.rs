// Read by `checks/43-one-way-out` alone, and never compiled. The kernel's one parse and one connect check,
// word for word as crates/temper-egress/src/client.rs says them, comments aside: the target module,
// `connect`, `check_address` and `is_same_place`, and the TLS `connect` puts on every `https` connection,
// `guarded` and `guard_of` (decision 143, item 12).
//
// The egress adapter's scenarios run these for an app's destinations, and none runs them for an operator's endpoint, so
// their words are what holds that. A guard that runs only sometimes, a refusal that refuses less or a host that
// skips `checked_host` still builds and still reads like a check, so each is held whole, and an operator's
// endpoint gets all of it, as an app's does (S-DOOR-01). `check_reach` is the one refusal an app's call gets on
// top of those.
//
// A change to one changes this file in the same commit. Adding a refusal needs nothing more. Narrowing one, or
// letting a caller skip one, loosens a check, which needs Sesh's words.

/// A destination that passed the client's one parse. A [`Target`]'s fields are private to this module,
/// so the compiler holds everything outside it to what it offers, and it offers only [`Target::parse`].
/// Nothing here builds or changes a target but the parse. A path a module supplies joins its destination
/// as text, and the whole goes through the parse.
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

/// The client's one connect check. Every address the name gives must pass before any is dialled,
/// and the connection must have reached the address that passed.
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

/// The TLS every `https` connection gets, before any byte of a request.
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

/// What that TLS checks a certificate and a name by, with no way to turn it off.
fn guard_of(
    crypto: Arc<CryptoProvider>,
    calendar: Arc<dyn TimeProvider>,
    trusted: RootCertStore,
) -> Result<ClientConfig, NetError> {
    let mut config = ClientConfig::builder_with_details(crypto, calendar)
        .with_safe_default_protocol_versions()
        .map_err(|_| NetError::Handshake)?
        .with_root_certificates(trusted)
        .with_no_client_auth();
    config.resumption = Resumption::disabled();
    Ok(config)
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

fn is_same_place(one: SocketAddr, other: SocketAddr) -> bool {
    one.ip().to_canonical() == other.ip().to_canonical() && one.port() == other.port()
}
