//! The network at the I/O boundary: how an outbound connection is opened and carried (S-DOOR-01).
//!
//! In kernel code only `temper_egress::client` names this module, and `checks/43-one-way-out` holds
//! that, so a request can't leave the kernel without passing that client's checks. The simulator stands
//! in its own [`Network`] here, and the code above this file is the same in both. So no scenario runs
//! [`OsNetwork`], and that check holds its `open` and the start of `open_socket` word for word. What
//! takes a connection is not here: `listen.rs` in this crate is where that goes.
//!
//! The steps return futures so that a simulated network can leave one pending and let the seeded
//! scheduler run other work while a call is in flight.

use core::net::SocketAddr;
use std::future::{Future, ready};
use std::io::{BufRead, BufReader, Error, ErrorKind, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::pin::Pin;
use std::time::Duration;

use temper_ir::limits::{Amount, Milliseconds};

/// One step of a connection, still under way.
pub type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, NetError>> + Send + 'a>>;

/// Where outbound connections go.
pub trait Network: Send + Sync {
    /// Every address `host` names at this moment.
    fn resolve<'a>(&'a self, host: &'a str, port: u16) -> Pending<'a, Vec<SocketAddr>>;

    /// A connection to exactly this address. It takes an address and not a name, so what the caller
    /// checked is what gets dialled.
    fn open<'a>(
        &'a self,
        address: SocketAddr,
        protection: Protection<'a>,
        within: Milliseconds,
    ) -> Pending<'a, Box<dyn Stream>>;
}

/// One open connection.
pub trait Stream: Send {
    /// The address this connection really reached.
    fn peer(&self) -> Result<SocketAddr, NetError>;

    /// Sends all of these bytes.
    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Pending<'a, ()>;

    /// The next bytes the far side sent. None at all means it has closed.
    fn receive(&mut self, within: Milliseconds) -> Pending<'_, Vec<u8>>;
}

/// What guards a connection on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection<'a> {
    /// Nothing.
    Plain,
    /// TLS, with a certificate that names this server.
    Tls { server_name: &'a str },
}

/// Why the network did not do what was asked. This holds nothing the far side sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// The name resolves to nothing.
    NoSuchName,
    /// Nothing took the connection.
    Refused,
    /// A step took longer than it was given.
    TimedOut,
    /// The connection ended under way.
    Closed,
    /// This network has no TLS. A connection that asked for it is refused and is never made plain.
    NoTls,
    /// The far side's certificate is not one this connection's trust takes for the name it asked for, so nothing
    /// was sent on it.
    Certificate(CertificateRefused),
    /// The far side broke TLS's rules, or ended the handshake with an alert, so nothing was sent on it.
    Handshake,
    /// Any other failure, as the operating system names it.
    Failed(ErrorKind),
}

/// Why a far side's certificate was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertificateRefused {
    /// No root this connection trusts signed it, or a signature on the way there does not hold.
    Untrusted,
    /// Its time has ended, or not yet begun, by the clock this connection reads.
    Expired,
    /// It names other servers than the one asked for.
    OtherName,
}

/// The real network: this host's resolver and sockets. Each step is done by the time it returns, so it
/// holds its thread until then, and whatever runs outside calls gives them a thread of their own.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsNetwork;

impl Network for OsNetwork {
    fn resolve<'a>(&'a self, host: &'a str, port: u16) -> Pending<'a, Vec<SocketAddr>> {
        let found = (host, port)
            .to_socket_addrs()
            .map(Iterator::collect)
            .map_err(|_| NetError::NoSuchName);
        Box::pin(ready(found))
    }

    fn open<'a>(
        &'a self,
        address: SocketAddr,
        protection: Protection<'a>,
        within: Milliseconds,
    ) -> Pending<'a, Box<dyn Stream>> {
        Box::pin(ready(open_socket(address, protection, within)))
    }
}

fn open_socket(
    address: SocketAddr,
    protection: Protection<'_>,
    within: Milliseconds,
) -> Result<Box<dyn Stream>, NetError> {
    if let Protection::Tls { .. } = protection {
        return Err(NetError::NoTls);
    }
    let socket = TcpStream::connect_timeout(&address, clock(within)).map_err(classify)?;
    Ok(Box::new(OsStream {
        reader: BufReader::new(socket),
    }))
}

/// A socket, read through a buffer of the standard library's size.
struct OsStream {
    reader: BufReader<TcpStream>,
}

impl OsStream {
    fn send_all(&mut self, bytes: &[u8], within: Milliseconds) -> Result<(), NetError> {
        let socket = self.reader.get_mut();
        socket.set_write_timeout(Some(clock(within))).map_err(classify)?;
        socket.write_all(bytes).map_err(classify)
    }

    fn read_some(&mut self, within: Milliseconds) -> Result<Vec<u8>, NetError> {
        let socket = self.reader.get_ref();
        socket.set_read_timeout(Some(clock(within))).map_err(classify)?;
        loop {
            match self.reader.fill_buf() {
                Ok(bytes) => {
                    let bytes = bytes.to_vec();
                    self.reader.consume(bytes.len());
                    return Ok(bytes);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(classify(error)),
            }
        }
    }
}

impl Stream for OsStream {
    fn peer(&self) -> Result<SocketAddr, NetError> {
        self.reader.get_ref().peer_addr().map_err(classify)
    }

    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Pending<'a, ()> {
        Box::pin(ready(self.send_all(bytes, within)))
    }

    fn receive(&mut self, within: Milliseconds) -> Pending<'_, Vec<u8>> {
        Box::pin(ready(self.read_some(within)))
    }
}

fn clock(within: Milliseconds) -> Duration {
    Duration::from_millis(within.get())
}

fn classify(error: Error) -> NetError {
    let kind = error.kind();
    if matches!(kind, ErrorKind::TimedOut | ErrorKind::WouldBlock) {
        NetError::TimedOut
    } else if kind == ErrorKind::ConnectionRefused {
        NetError::Refused
    } else if matches!(
        kind,
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof
    ) {
        NetError::Closed
    } else {
        NetError::Failed(kind)
    }
}
