//! What takes a connection (S-DOOR-06): the one way in. What serves calls [`take_connections`] and names no socket.
//!
//! It opens the one listener its operator's configuration names, and nothing listens unless that says so. A name with
//! no host binds to loopback. What it hands over has its deadlines on it: a whole request's, read from the moment the
//! connection came, and each write's. And no more connections are out at once than the cap. What a connection says,
//! and in what protection, is for whoever it is handed to.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use temper_ir::limits::{Count, Limit, Milliseconds, REQUEST_ANSWER_WITHIN, REQUEST_READ_WITHIN, REQUESTS_AT_ONCE};

use crate::IoFailure;

/// The host a listener's name with none binds to.
const LOOPBACK: &str = "127.0.0.1";

fn failed(doing: &'static str) -> impl Fn(io::Error) -> IoFailure {
    move |error| IoFailure {
        doing,
        kind: error.kind(),
    }
}

fn duration(limit: Limit<Milliseconds>) -> Duration {
    let Milliseconds(ms) = limit.value();
    Duration::from_millis(ms)
}

/// The address to bind, which is loopback unless the configuration says otherwise.
pub fn bind_address(named: &str) -> String {
    match named.strip_prefix(':') {
        Some(port) => format!("{LOOPBACK}:{port}"),
        None => named.to_owned(),
    }
}

/// One connection, under its deadlines.
#[derive(Debug)]
pub struct Connection {
    stream: TcpStream,
    /// Past this, nothing more of a request is waited for.
    read_until: Option<Instant>,
}

impl Read for Connection {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.read_until.is_none_or(|until| Instant::now() >= until) {
            return Err(ErrorKind::TimedOut.into());
        }
        self.stream.read(into)
    }
}

impl Write for Connection {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// Puts a connection's deadlines on it. A socket's own timeout bounds each read and each write, and the deadline bounds
/// a request sent a byte at a time.
fn with_deadlines(stream: TcpStream) -> io::Result<Connection> {
    stream.set_read_timeout(Some(duration(REQUEST_READ_WITHIN)))?;
    stream.set_write_timeout(Some(duration(REQUEST_ANSWER_WITHIN)))?;
    Ok(Connection {
        stream,
        read_until: Instant::now().checked_add(duration(REQUEST_READ_WITHIN)),
    })
}

/// Takes connections on this address for as long as this process lives, each on a thread of its own, with no more out
/// at once than the cap: one past it is closed, and costs only itself. Comes back only if the listener can't start or
/// stops taking connections.
pub fn take_connections(
    address: &str,
    on_connection: impl Fn(Connection) + Clone + Send + 'static,
) -> Result<(), IoFailure> {
    let listener = TcpListener::bind(bind_address(address)).map_err(failed("binding a listener"))?;
    let out = Arc::new(AtomicU64::new(0));
    loop {
        let (stream, _) = listener.accept().map_err(failed("taking a connection"))?;
        let at_once = Count(out.load(Ordering::SeqCst).saturating_add(1));
        let Ok(connection) = with_deadlines(stream) else {
            continue;
        };
        if REQUESTS_AT_ONCE.within(at_once).is_err() {
            continue;
        }
        out.fetch_add(1, Ordering::SeqCst);
        let (handler, done) = (on_connection.clone(), out.clone());
        let spawned = thread::Builder::new().spawn(move || {
            handler(connection);
            done.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            out.fetch_sub(1, Ordering::SeqCst);
        }
    }
}
