//! A destination that passed the client's one parse (S-DOOR-01).
//!
//! A [`Target`]'s fields are private to this file, so the compiler holds the rest of the kernel to what
//! this file offers, and it offers only [`Target::parse`]. Nothing else here builds or changes a target:
//! `checks/43-one-way-out` holds that. A path a module supplies joins its destination as text, and the
//! whole goes through the parse.

use core::net::{Ipv4Addr, Ipv6Addr};

/// What a request speaks on the wire. Each one's discriminant is the port it uses when a target names
/// none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Http = 80,
    Https = 443,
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
        let port = port.map_or(Ok(scheme as u16), checked_port)?;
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

    /// What a request's first line says, which holds only what the parse let through.
    pub(super) fn path_and_query(&self) -> &str {
        &self.path_and_query
    }

    /// As a `Host` header says it.
    pub(super) fn authority(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == self.scheme as u16 {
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
