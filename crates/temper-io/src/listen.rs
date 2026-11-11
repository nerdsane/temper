//! What takes a connection (S-DOOR-06): the one way in. What serves calls [`listen_from_now`] and names no socket.
//!
//! It opens the one listener its operator's configuration names, and nothing listens unless that says so. A name with
//! no host binds to loopback. What it hands over has its deadlines on it: each read's and each write's, and a whole
//! request's, since a request sent a byte at a time would pass each read's. And no more connections are out at once
//! than the cap: one past it hears that the node is busy, in the words its caller gave, and is closed. What a
//! connection says, and in what protection, is for whoever it is handed to.
//!
//! A node takes connections from its start, and answers none before it is [`Ready`] (S-CLUSTER-03): until then each
//! whole request it has read waits, its connection held and counted under the cap, and is answered once the node is.
//! None waits for good: one still waiting once the time a whole request is given has passed hears what its caller
//! gave for a node not ready, and is closed. [`listen_from_now`] is that listener, taking connections on a thread of
//! its own from the moment it binds.
//!
//! [`take_connections`] is the listener itself, over a [`Listener`] and the [`Turns`] its connections run on. The
//! simulator stands in its own connections and scheduler here and runs this same code, as it stands in its own
//! network under `net.rs`. [`take_requests`] runs it on this host's socket, threads and clock, so no scenario runs
//! [`OsListener`] or [`OsTurns`].

use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use std::future::ready as ready_now;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::task::Wake;
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

use temper_ir::limits::{
    A_READ_OF_A_REQUEST, Count, Milliseconds, REQUEST_ANSWER_WITHIN, REQUEST_READ_WITHIN, REQUESTS_AT_ONCE,
};

use crate::IoFailure;

/// The host a listener's name with none binds to.
const LOOPBACK: &str = "127.0.0.1";

fn failed(doing: &'static str) -> impl Fn(std::io::Error) -> IoFailure {
    move |error| IoFailure {
        doing,
        kind: error.kind(),
    }
}

/// The address to bind, which is loopback unless the configuration says otherwise.
pub fn bind_address(named: &str) -> String {
    match named.strip_prefix(':') {
        Some(port) => format!("{LOOPBACK}:{port}"),
        None => named.to_owned(),
    }
}

/// One step of a connection, still under way.
pub type Waiting<'a, T> = Pin<Box<dyn Future<Output = Result<T, Ended>> + Send + 'a>>;

/// Why a step of a connection, or the listener, did not do what was asked. It holds nothing a caller sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// It took longer than it was given.
    TimedOut,
    /// The connection ended under way.
    Closed,
    /// Any other failure, as the operating system names it.
    Failed(ErrorKind),
}

/// Where connections come in: this host's one listener, or the simulator's.
pub trait Listener: Send + Sync {
    /// The next connection to come in. An error is the listener's own, and it stops taking connections.
    fn accept(&self) -> Waiting<'_, Box<dyn Connection>>;
}

/// One connection a listener took.
pub trait Connection: Send {
    /// The next bytes its caller sent, waiting no longer than this. None at all means its caller has closed it.
    fn receive(&mut self, within: Milliseconds) -> Waiting<'_, Vec<u8>>;

    /// Sends all of these bytes, within this long.
    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Waiting<'a, ()>;

    /// Ends the writing side: the caller is told nothing more comes, and may go on sending.
    fn finish_writing(&mut self);

    /// Reads and drops what its caller has sent so far, waiting for nothing more. Comes back with how many bytes.
    fn take_what_came(&mut self) -> Result<usize, Ended>;

    /// Ends the connection both ways. It is done with. A caller whose bytes are still unread here, or that sends after
    /// this, is reset, as a real stack resets it, and may lose what it hadn't yet read of the answer.
    fn close(&mut self);
}

/// What a listener's connections run on, and the clock their deadlines are read by.
pub trait Turns: Send + Sync {
    /// Milliseconds on a clock that only goes forward.
    fn now_ms(&self) -> u64;

    /// Runs one connection's work beside the listener's. False if it can't, and then the work is dropped.
    fn spawn(&self, work: Pin<Box<dyn Future<Output = ()> + Send>>) -> bool;

    /// Comes once this node is ready or this time on the clock has come, whichever is first. What the listener does
    /// then is the listener's: this only waits.
    fn until_ready<'a>(&'a self, ready: &'a Ready, until_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}

/// What the bytes of a connection come to so far, as whoever reads them says.
pub enum Reading<R> {
    /// More is needed.
    More,
    /// A whole request.
    Whole(R),
    /// It is no request, and this is what its sender hears.
    Answer(Vec<u8>),
}

/// What reads a whole request from what came so far.
pub type Reads<R> = Arc<dyn Fn(&[u8]) -> Reading<R> + Send + Sync>;

/// Whether the node a listener serves is ready to answer (S-CLUSTER-03): its start has ended. A listener is to hold a
/// whole request until it is opened, and let every one waiting go on once it is. Each clone is the same one.
#[derive(Clone, Debug, Default)]
pub struct Ready(Arc<(Mutex<bool>, Condvar)>);

impl Ready {
    /// A node not ready yet: what comes waits until [`Self::open`].
    #[must_use]
    pub fn not_yet() -> Self {
        Self::default()
    }

    /// A node ready from the start, as a listener with no start of its own is.
    #[must_use]
    pub fn already() -> Self {
        let ready = Self::default();
        ready.open();
        ready
    }

    /// The node is ready: each request waiting goes on, and every later one is answered as it comes.
    pub fn open(&self) {
        let (open, opened) = &*self.0;
        *open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        opened.notify_all();
    }

    /// Whether it has been opened.
    #[must_use]
    pub fn is_open(&self) -> bool {
        *self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits on this thread until it is opened, or for this long at most.
    fn wait_within(&self, within: Duration) {
        let (open, opened) = &*self.0;
        let held = open.lock().unwrap_or_else(PoisonError::into_inner);
        drop(opened.wait_timeout_while(held, within, |open| !*open));
    }
}

/// How a whole request held for its node ends (S-CLUSTER-03, DST-FINDINGS 169).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Its node is ready, so it goes on to be answered.
    Goes,
    /// Its node was not ready by the request's deadline, so it never runs, and its caller is told so.
    NeverRuns,
}

/// When a request that comes at this time on a listener's clock must be whole by, and its node ready for it: the time a
/// listener gives a whole request.
#[must_use]
pub fn deadline_from(now_ms: u64) -> u64 {
    let Milliseconds(within) = REQUEST_READ_WITHIN.value();
    now_ms.saturating_add(within)
}

/// A whole request waits for its node, on these turns, until that node is ready or the request's deadline comes, and
/// then goes on or never runs: the rule of a request held for its node, which a node's listener keeps for each request it
/// reads ([`take_connections`]) and the simulator keeps for each caller of a node it runs.
pub async fn held_for_its_node(turns: &dyn Turns, ready: &Ready, until_ms: u64) -> Held {
    turns.until_ready(ready, until_ms).await;
    if ready.is_open() { Held::Goes } else { Held::NeverRuns }
}

/// What a whole request is answered with, once that answer is ready.
pub type Answers<R> = Arc<dyn Fn(R) -> Pin<Box<dyn Future<Output = Vec<u8>> + Send>> + Send + Sync>;

/// Reads one request from a connection, and writes back what it comes to once its node is ready. A connection that
/// closes or runs past its deadline before it is whole gets nothing. A whole one whose node is not ready by that
/// deadline hears `not_ready`, and what has come of its connection is read before it closes, as one past the cap's is.
async fn one_request<R>(
    connection: &mut dyn Connection,
    turns: &dyn Turns,
    reading: &Reads<R>,
    answering: &Answers<R>,
    (ready, not_ready): (&Ready, &[u8]),
) {
    let read_until = deadline_from(turns.now_ms());
    let mut held = Vec::new();
    let answer = loop {
        match reading(&held) {
            Reading::More => {}
            Reading::Whole(request) => {
                if held_for_its_node(turns, ready, read_until).await == Held::NeverRuns {
                    let _sent = connection.send(not_ready, REQUEST_ANSWER_WITHIN.value()).await;
                    connection.finish_writing();
                    let _taken = connection.take_what_came();
                    return;
                }
                break answering(request).await;
            }
            Reading::Answer(refusal) => {
                let _sent = connection.send(&refusal, REQUEST_ANSWER_WITHIN.value()).await;
                connection.finish_writing();
                drain_until(connection, turns, read_until).await;
                return;
            }
        }
        let left = read_until.saturating_sub(turns.now_ms());
        if left == 0 {
            return;
        }
        match connection.receive(Milliseconds(left)).await {
            Ok(bytes) if bytes.is_empty() => return,
            Ok(bytes) => held.extend_from_slice(&bytes),
            Err(_) => return,
        }
    };
    // What it came to is the caller's to hear or not: the connection ends either way.
    let _sent = connection.send(&answer, REQUEST_ANSWER_WITHIN.value()).await;
}

/// Reads and drops what a caller goes on sending after its refusal was written, until it closes or the deadline its
/// request had passes, so that the connection's close resets nothing the caller hadn't yet read.
async fn drain_until(connection: &mut dyn Connection, turns: &dyn Turns, until: u64) {
    loop {
        let left = until.saturating_sub(turns.now_ms());
        if left == 0 {
            return;
        }
        match connection.receive(Milliseconds(left)).await {
            Ok(bytes) if bytes.is_empty() => return,
            Ok(_) => {}
            Err(_) => return,
        }
    }
}

/// Takes connections from this listener for as long as it gives them, each run on `turns`, with no more out at once
/// than the cap. One past it hears `busy`, what its caller gave for that, and is closed, so a caller can tell a full
/// node from a dead one (S-TENANT-04, decision 155), and it costs only itself. A whole request is answered once its
/// node is `ready`, and waits until then, held under the cap, for no longer than the time a whole request is given:
/// then it hears `not_ready`, what its caller gave for that (S-CLUSTER-03). Comes back only if the listener stops.
pub async fn take_connections<R: Send + 'static>(
    listener: &dyn Listener,
    turns: Arc<dyn Turns>,
    (busy, not_ready): (Arc<Vec<u8>>, Arc<Vec<u8>>),
    reading: Reads<R>,
    answering: Answers<R>,
    ready: Ready,
) -> Result<(), Ended> {
    let out = Arc::new(AtomicU64::new(0));
    loop {
        let mut connection = listener.accept().await?;
        let at_once = Count(out.load(Ordering::SeqCst).saturating_add(1));
        if REQUESTS_AT_ONCE.within(at_once).is_err() {
            // On the listener's own turn and not one of its own, so what is past the cap takes nothing more to run.
            // A new connection's buffer holds an answer this short whole, so its write doesn't wait on its caller.
            // What has come of its request is read before it closes, so the close resets nothing; a caller still
            // sending then can still be reset, which waiting on it would cost what the cap bounds (decision 155).
            let _sent = connection.send(&busy, REQUEST_ANSWER_WITHIN.value()).await;
            connection.finish_writing();
            let _taken = connection.take_what_came();
            connection.close();
            continue;
        }
        out.fetch_add(1, Ordering::SeqCst);
        let (runs_on, reading, answering, done) = (turns.clone(), reading.clone(), answering.clone(), out.clone());
        let (ready, not_ready) = (ready.clone(), not_ready.clone());
        let work = Box::pin(async move {
            let held = (&ready, not_ready.as_slice());
            one_request(connection.as_mut(), runs_on.as_ref(), &reading, &answering, held).await;
            connection.close();
            done.fetch_sub(1, Ordering::SeqCst);
        });
        if !turns.spawn(work) {
            out.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Takes connections on this address, on this host's socket, threads and clock, for what reads a whole request from
/// what came so far and writes back what `answering` makes of it, and names no socket. `busy` is what a connection
/// past the cap is to hear. Comes back only if the listener can't start or stops taking connections.
pub fn take_requests<R: Send + 'static>(
    address: &str,
    busy: Vec<u8>,
    reading: impl Fn(&[u8]) -> Reading<R> + Send + Sync + 'static,
    answering: impl Fn(R) -> Vec<u8> + Send + Sync + 'static,
) -> Result<(), IoFailure> {
    let listener = OsListener(TcpListener::bind(bind_address(address)).map_err(failed("binding a listener"))?);
    // Its node is ready from the start, so no request waits for it, and none hears that it is not.
    take_on(&listener, (busy, Vec::new()), reading, answering, Ready::already())
}

/// Binds this address now, and takes connections on it from now, on a thread of its own and this host's socket,
/// threads and clock, as [`take_requests`] does, but answers each whole request only once `ready` is opened: until
/// then it waits, held under the cap, and one still waiting at its deadline hears `not_ready` (S-CLUSTER-03). Comes
/// back once bound, or with why it could not bind.
pub fn listen_from_now<R: Send + 'static>(
    address: &str,
    (busy, not_ready): (Vec<u8>, Vec<u8>),
    reading: impl Fn(&[u8]) -> Reading<R> + Send + Sync + 'static,
    answering: impl Fn(R) -> Vec<u8> + Send + Sync + 'static,
    ready: Ready,
) -> Result<Listening, IoFailure> {
    let listener = OsListener(TcpListener::bind(bind_address(address)).map_err(failed("binding a listener"))?);
    let taking = thread::Builder::new()
        .name("listener".to_owned())
        .spawn(move || take_on(&listener, (busy, not_ready), reading, answering, ready))
        .map_err(failed("starting the listener's thread"))?;
    Ok(Listening(taking))
}

/// A listener [`listen_from_now`] began, taking connections on its own thread.
#[derive(Debug)]
pub struct Listening(JoinHandle<Result<(), IoFailure>>);

impl Listening {
    /// Waits until it stops taking connections, which it does only on a failure, and says why.
    pub fn until_it_stops(self) -> Result<(), IoFailure> {
        self.0.join().unwrap_or(Err(IoFailure {
            doing: "taking a connection",
            kind: ErrorKind::Other,
        }))
    }
}

/// Takes connections from this listener on this thread, as [`take_connections`] does on this host's threads and clock.
fn take_on<R: Send + 'static>(
    listener: &OsListener,
    (busy, not_ready): (Vec<u8>, Vec<u8>),
    reading: impl Fn(&[u8]) -> Reading<R> + Send + Sync + 'static,
    answering: impl Fn(R) -> Vec<u8> + Send + Sync + 'static,
    ready: Ready,
) -> Result<(), IoFailure> {
    let turns: Arc<dyn Turns> = Arc::new(OsTurns { began: Instant::now() });
    let answering = Arc::new(answering);
    let answers: Answers<R> = Arc::new(move |request| {
        let answer = answering(request);
        Box::pin(ready_now(answer))
    });
    let taken = run_here(Box::pin(take_connections(
        listener,
        turns,
        (Arc::new(busy), Arc::new(not_ready)),
        Arc::new(reading),
        answers,
        ready,
    )));
    taken.map_err(|failure| IoFailure {
        doing: "taking a connection",
        kind: match failure {
            Ended::Failed(kind) => kind,
            Ended::TimedOut => ErrorKind::TimedOut,
            Ended::Closed => ErrorKind::ConnectionAborted,
        },
    })
}

/// This host's listener. Each accept is done by the time it returns, so it holds the listener's thread until then.
#[derive(Debug)]
pub struct OsListener(TcpListener);

impl Listener for OsListener {
    fn accept(&self) -> Waiting<'_, Box<dyn Connection>> {
        let taken = self.0.accept().map_err(classify).map(|(stream, _)| {
            let connection: Box<dyn Connection> = Box::new(OsConnection {
                stream,
                chunk: Vec::new(),
            });
            connection
        });
        Box::pin(ready_now(taken))
    }
}

/// A connection on this host's socket, read a chunk at a time, each read and write under the deadline it is given.
struct OsConnection {
    stream: TcpStream,
    chunk: Vec<u8>,
}

impl OsConnection {
    /// Room for one read, made the first time it is needed.
    fn room(&mut self) -> Result<(), Ended> {
        if self.chunk.is_empty() {
            let room = usize::try_from(A_READ_OF_A_REQUEST.value().0).unwrap_or(usize::MAX);
            if self.chunk.try_reserve_exact(room).is_err() {
                return Err(Ended::Failed(ErrorKind::OutOfMemory));
            }
            self.chunk.resize(room, 0);
        }
        Ok(())
    }

    fn read_some(&mut self, within: Milliseconds) -> Result<Vec<u8>, Ended> {
        let Milliseconds(ms) = within;
        let wait = Duration::from_millis(ms);
        if wait.is_zero() {
            return Err(Ended::TimedOut);
        }
        self.room()?;
        self.stream.set_read_timeout(Some(wait)).map_err(classify)?;
        loop {
            match self.stream.read(&mut self.chunk) {
                Ok(read) => return Ok(self.chunk.get(..read).unwrap_or_default().to_vec()),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(classify(error)),
            }
        }
    }

    fn send_all(&mut self, bytes: &[u8], within: Milliseconds) -> Result<(), Ended> {
        let Milliseconds(ms) = within;
        let wait = Duration::from_millis(ms);
        if wait.is_zero() {
            return Err(Ended::TimedOut);
        }
        self.stream.set_write_timeout(Some(wait)).map_err(classify)?;
        self.stream.write_all(bytes).map_err(classify)
    }
}

impl OsConnection {
    fn drain_without_waiting(&mut self) -> Result<usize, Ended> {
        self.room()?;
        self.stream.set_nonblocking(true).map_err(classify)?;
        let mut taken = 0_usize;
        let ended = loop {
            match self.stream.read(&mut self.chunk) {
                Ok(0) => break Ok(taken),
                Ok(read) => taken = taken.saturating_add(read),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break Ok(taken),
                Err(error) => break Err(classify(error)),
            }
        };
        self.stream.set_nonblocking(false).map_err(classify)?;
        ended
    }
}

impl Connection for OsConnection {
    fn receive(&mut self, within: Milliseconds) -> Waiting<'_, Vec<u8>> {
        Box::pin(ready_now(self.read_some(within)))
    }

    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Waiting<'a, ()> {
        Box::pin(ready_now(self.send_all(bytes, within)))
    }

    fn finish_writing(&mut self) {
        drop(self.stream.shutdown(Shutdown::Write));
    }

    fn take_what_came(&mut self) -> Result<usize, Ended> {
        self.drain_without_waiting()
    }

    fn close(&mut self) {
        drop(self.stream.shutdown(Shutdown::Both));
    }
}

/// This host's threads and clock: each connection on a thread of its own.
#[derive(Debug)]
pub struct OsTurns {
    began: Instant,
}

impl Turns for OsTurns {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn spawn(&self, work: Pin<Box<dyn Future<Output = ()> + Send>>) -> bool {
        thread::Builder::new().spawn(move || run_here(work)).is_ok()
    }

    /// On the connection's own thread, which waits for its node and nothing else.
    fn until_ready<'a>(&'a self, ready: &'a Ready, until_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        ready.wait_within(Duration::from_millis(until_ms.saturating_sub(self.now_ms())));
        Box::pin(ready_now(()))
    }
}

/// Wakes the thread that waits on work, when that work can go on.
struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs this work to its end on this thread. What this host's connections do is done by the time each step returns,
/// so it waits only on what wakes it.
fn run_here<T>(mut work: Pin<Box<dyn Future<Output = T> + Send + '_>>) -> T {
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut context = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(done) = work.as_mut().poll(&mut context) {
            return done;
        }
        thread::park();
    }
}

fn classify(error: std::io::Error) -> Ended {
    let kind = error.kind();
    if matches!(kind, ErrorKind::TimedOut | ErrorKind::WouldBlock) {
        Ended::TimedOut
    } else if matches!(
        kind,
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof
    ) {
        Ended::Closed
    } else {
        Ended::Failed(kind)
    }
}
