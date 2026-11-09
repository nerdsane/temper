//! What takes a connection (S-DOOR-06): the one way in. What serves calls [`take_connections`] and names no socket.
//!
//! It opens the one listener its operator's configuration names, and nothing listens unless that says so. A name with
//! no host binds to loopback. What it hands over has its deadlines on it: each read's and each write's, and a whole
//! request's, since a request sent a byte at a time would pass each read's. And no more connections are out at once
//! than the cap. What a connection says, and in what protection, is for whoever it is handed to.

use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use temper_ir::limits::{Limit, Milliseconds, REQUEST_ANSWER_WITHIN, REQUEST_READ_WITHIN, REQUESTS_AT_ONCE};

use crate::IoFailure;

/// The host a listener's name with none binds to.
const LOOPBACK: &str = "127.0.0.1";

fn failed(doing: &'static str) -> impl Fn(std::io::Error) -> IoFailure {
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

/// Ends a connection's reading at its deadline, unless told it is finished first.
struct Watch {
    finished: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Watch {
    fn over(stream: &TcpStream) -> Option<Self> {
        let held = stream.try_clone().ok()?;
        let finished = Arc::new(AtomicBool::new(false));
        let told = finished.clone();
        let until = Instant::now().checked_add(duration(REQUEST_READ_WITHIN))?;
        let thread = thread::Builder::new()
            .spawn(move || {
                while !told.load(Ordering::SeqCst) {
                    let Some(left) = until.checked_duration_since(Instant::now()) else {
                        drop(held.shutdown(Shutdown::Read));
                        return;
                    };
                    thread::park_timeout(left);
                }
            })
            .ok()?;
        Some(Self { finished, thread })
    }

    fn finish(&self) {
        self.finished.store(true, Ordering::SeqCst);
        self.thread.thread().unpark();
    }
}

/// One connection, handed over under its deadlines, and closed once it is done with.
fn one_connection(mut stream: TcpStream, on_connection: &impl Fn(&mut TcpStream)) {
    let deadlines = stream
        .set_read_timeout(Some(duration(REQUEST_READ_WITHIN)))
        .and_then(|()| stream.set_write_timeout(Some(duration(REQUEST_ANSWER_WITHIN))));
    let Some(watch) = deadlines.ok().and_then(|()| Watch::over(&stream)) else {
        return;
    };
    on_connection(&mut stream);
    watch.finish();
    drop(stream.shutdown(Shutdown::Both));
}

/// Takes connections on this address for as long as this process lives, each on a thread of its own, with no more out
/// at once than the cap: one past it is closed, and costs only itself. Comes back only if the listener can't start or
/// stops taking connections.
pub fn take_connections(
    address: &str,
    on_connection: impl Fn(&mut TcpStream) + Clone + Send + 'static,
) -> Result<(), IoFailure> {
    let listener = TcpListener::bind(bind_address(address)).map_err(failed("binding a listener"))?;
    let out = Arc::new(AtomicU64::new(0));
    loop {
        let (stream, _) = listener.accept().map_err(failed("taking a connection"))?;
        let at_once = temper_ir::limits::Count(out.load(Ordering::SeqCst).saturating_add(1));
        if REQUESTS_AT_ONCE.within(at_once).is_err() {
            continue;
        }
        out.fetch_add(1, Ordering::SeqCst);
        let (handler, done) = (on_connection.clone(), out.clone());
        let spawned = thread::Builder::new().spawn(move || {
            one_connection(stream, &handler);
            done.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            out.fetch_sub(1, Ordering::SeqCst);
        }
    }
}
