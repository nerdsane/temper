use core::net::SocketAddr;
use std::future::{Future, ready};
use std::io::{BufRead, BufReader, Error, ErrorKind, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use temper_ir::limits::{Amount, Milliseconds, OUTSIDE_CONNECTIONS_AT_ONCE};

pub type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, NetError>> + Send + 'a>>;

pub trait Network: Send + Sync {
    fn resolve<'a>(&'a self, host: &'a str, port: u16) -> Pending<'a, Vec<SocketAddr>>;

    fn open<'a>(&'a self, address: SocketAddr, within: Milliseconds) -> Pending<'a, Box<dyn Stream>>;
}

pub trait Stream: Send {
    fn peer(&self) -> Result<SocketAddr, NetError>;

    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Pending<'a, ()>;

    fn receive(&mut self, within: Milliseconds) -> Pending<'_, Vec<u8>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    NoSuchName,
    Refused,
    TimedOut,
    Closed,
    Certificate(CertificateRefused),
    Handshake,
    Failed(ErrorKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertificateRefused {
    Untrusted,
    Expired,
    OtherName,
}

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

    fn open<'a>(&'a self, address: SocketAddr, within: Milliseconds) -> Pending<'a, Box<dyn Stream>> {
        Box::pin(ready(open_socket(address, within)))
    }
}

/// This host's OS network as one node reaches it: each connection to an outside destination takes a place in the
/// node's one count, under `OUTSIDE_CONNECTIONS_AT_ONCE`, and gives it back when it closes. One count for the node, as
/// the file table its connections come from is its process's one, so every client the node makes counts against it.
#[derive(Clone, Debug)]
pub struct CountedNetwork {
    os: OsNetwork,
    open: Arc<AtomicU64>,
}

impl CountedNetwork {
    /// The OS network, counted in this node's count.
    #[must_use]
    pub const fn counted_in(open: Arc<AtomicU64>) -> Self {
        Self { os: OsNetwork, open }
    }
}

impl Network for CountedNetwork {
    fn resolve<'a>(&'a self, host: &'a str, port: u16) -> Pending<'a, Vec<SocketAddr>> {
        self.os.resolve(host, port)
    }

    fn open<'a>(&'a self, address: SocketAddr, within: Milliseconds) -> Pending<'a, Box<dyn Stream>> {
        // Past the limit the attempt fails before it opens a file, as one the OS could not open does.
        let Some(place) = Place::take(&self.open) else {
            return Box::pin(ready(Err(NetError::Failed(ErrorKind::ResourceBusy))));
        };
        let opening = self.os.open(address, within);
        Box::pin(async move {
            let stream = opening.await?;
            let placed: Box<dyn Stream> = Box::new(Placed { stream, _place: place });
            Ok(placed)
        })
    }
}

/// One connection's place in its node's count, given back when the connection closes.
struct Place(Arc<AtomicU64>);

impl Place {
    /// A place, or none while the node holds as many connections as the limit allows.
    fn take(open: &Arc<AtomicU64>) -> Option<Self> {
        let most = OUTSIDE_CONNECTIONS_AT_ONCE.value().get();
        // A take past the limit gives its count back at once: no socket is opened under it.
        if open.fetch_add(1, Ordering::SeqCst) < most {
            Some(Self(open.clone()))
        } else {
            open.fetch_sub(1, Ordering::SeqCst);
            None
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A connection with its place in its node's count, which it gives back once the connection is dropped.
struct Placed {
    stream: Box<dyn Stream>,
    /// Dropped after the stream is.
    _place: Place,
}

impl Stream for Placed {
    fn peer(&self) -> Result<SocketAddr, NetError> {
        self.stream.peer()
    }

    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Pending<'a, ()> {
        self.stream.send(bytes, within)
    }

    fn receive(&mut self, within: Milliseconds) -> Pending<'_, Vec<u8>> {
        self.stream.receive(within)
    }
}

fn open_socket(address: SocketAddr, within: Milliseconds) -> Result<Box<dyn Stream>, NetError> {
    let socket = TcpStream::connect_timeout(&address, clock(within)).map_err(classify)?;
    Ok(Box::new(OsStream {
        reader: BufReader::new(socket),
    }))
}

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
