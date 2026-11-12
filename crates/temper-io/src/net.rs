use core::net::SocketAddr;
use std::future::{Future, ready};
use std::io::{BufRead, BufReader, Error, ErrorKind, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::pin::Pin;
use std::time::Duration;

use temper_ir::limits::{Amount, Milliseconds};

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
