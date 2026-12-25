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
    A_READ_OF_A_REQUEST, ACCEPT_AGAIN_AFTER, Amount, Count, Milliseconds, REQUEST_ANSWER_WITHIN, REQUEST_READ_WITHIN,
    REQUESTS_AT_ONCE,
};

use temper_ir::views::{Shown, View, ViewWriter};

use crate::log::LogWriter;
use crate::{IoFailure, failed};

const LOOPBACK: &str = "127.0.0.1";

pub fn bind_address(named: &str) -> String {
    match named.strip_prefix(':') {
        Some(port) => format!("{LOOPBACK}:{port}"),
        None => named.to_owned(),
    }
}

pub type Waiting<'a, T> = Pin<Box<dyn Future<Output = Result<T, Ended>> + Send + 'a>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    TimedOut,
    Closed,
    Failed(ErrorKind),
}

pub trait Listener: Send + Sync {
    fn accept(&self) -> Waiting<'_, Box<dyn Connection>>;
}

pub trait Connection: Send {
    fn receive(&mut self, within: Milliseconds) -> Waiting<'_, Vec<u8>>;

    fn send<'a>(&'a mut self, bytes: &'a [u8], within: Milliseconds) -> Waiting<'a, ()>;

    fn finish_writing(&mut self);

    fn take_what_came(&mut self) -> Result<usize, Ended>;

    fn close(&mut self);
}

pub trait Turns: Send + Sync {
    fn now_ms(&self) -> u64;

    fn spawn(&self, work: Pin<Box<dyn Future<Output = ()> + Send>>) -> bool;

    fn until_ready<'a>(&'a self, ready: &'a Ready, until_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}

pub enum Reading<R> {
    More,
    Whole(R),
    Answer(Vec<u8>),
}

/// Framing outcome for a listener that also accepts streamed requests whose body is read on demand after head checks.
pub enum StreamReading<R, S> {
    More,
    Whole(R),
    Stream(S),
    Answer(Vec<u8>),
}

/// What a listener makes of the bytes a connection has given so far, told whether its node is ready, so a probe of that
/// can be answered at once.
pub type Reads<R> = fn(&[u8], bool) -> Reading<R>;

/// As [`Reads`], also returning [`StreamReading::Stream`] for routes whose body streams off the socket on demand.
pub type StreamReads<R, S> = fn(&[u8], bool) -> StreamReading<R, S>;

/// Handle to a connection's unread body bytes, handed to a streaming request handler after its HTTP head was parsed.
pub struct BodyConn<'a> {
    connection: &'a mut dyn Connection,
    turns: &'a dyn Turns,
    leftover: Vec<u8>,
}

impl<'a> BodyConn<'a> {
    /// Writes an interim response (such as `HTTP/1.1 100 Continue\r\n\r\n`) before reading the request body.
    pub fn send_interim(&mut self, bytes: &[u8]) -> Result<(), Ended> {
        on_this_thread(self.connection.send(bytes, REQUEST_ANSWER_WITHIN.value()))
    }

    /// Takes any body bytes that arrived in the same TCP read as the HTTP head.
    pub fn take_leftover(&mut self) -> Vec<u8> {
        core::mem::take(&mut self.leftover)
    }

    /// Reads the next chunk of wire bytes from the client connection within `within`.
    pub fn receive(&mut self, within: Milliseconds) -> Result<Vec<u8>, Ended> {
        on_this_thread(self.connection.receive(within))
    }

    /// Monotonic listener clock in milliseconds, for enforcing per-read and total upload deadlines.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.turns.now_ms()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Ready(Arc<(Mutex<bool>, Condvar)>);

impl Ready {
    #[must_use]
    pub fn not_yet() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn already() -> Self {
        let ready = Self::default();
        ready.open();
        ready
    }

    pub fn open(&self) {
        let (open, opened) = &*self.0;
        *open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        opened.notify_all();
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        *self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn wait_within(&self, within: Duration) {
        let (open, opened) = &*self.0;
        let held = open.lock().unwrap_or_else(PoisonError::into_inner);
        drop(opened.wait_timeout_while(held, within, |open| !*open));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Goes,
    NeverRuns,
}

#[must_use]
pub fn deadline_from(now_ms: u64) -> u64 {
    let Milliseconds(within) = REQUEST_READ_WITHIN.value();
    now_ms.saturating_add(within)
}

pub async fn held_for_its_node(turns: &dyn Turns, ready: &Ready, until_ms: u64) -> Held {
    turns.until_ready(ready, until_ms).await;
    if ready.is_open() { Held::Goes } else { Held::NeverRuns }
}

/// What answers one whole request, once it is answered.
pub type Answer = Pin<Box<dyn Future<Output = Vec<u8>> + Send>>;

async fn one_request<R>(
    connection: &mut dyn Connection,
    turns: &dyn Turns,
    reading: Reads<R>,
    answering: &impl Fn(R) -> Answer,
    (ready, not_ready): (&Ready, &[u8]),
) {
    let read_until = deadline_from(turns.now_ms());
    let mut held = Vec::new();
    let answer = loop {
        match reading(&held, ready.is_open()) {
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
    let _sent = connection.send(&answer, REQUEST_ANSWER_WITHIN.value()).await;
}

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

pub async fn take_connections<R: Send + 'static, T: Turns + Clone + 'static>(
    listener: &dyn Listener,
    turns: T,
    (busy, not_ready): (Arc<Vec<u8>>, Arc<Vec<u8>>),
    reading: Reads<R>,
    answering: impl Fn(R) -> Answer + Clone + Send + Sync + 'static,
    ready: Ready,
) -> Result<(), Ended> {
    let out = Arc::new(AtomicU64::new(0));
    loop {
        let mut connection = listener.accept().await?;
        let at_once = Count(out.load(Ordering::SeqCst).saturating_add(1));
        if REQUESTS_AT_ONCE.within(at_once).is_err() {
            let _sent = connection.send(&busy, REQUEST_ANSWER_WITHIN.value()).await;
            connection.finish_writing();
            let _taken = connection.take_what_came();
            connection.close();
            continue;
        }
        out.fetch_add(1, Ordering::SeqCst);
        let (runs_on, answering, done) = (turns.clone(), answering.clone(), out.clone());
        let (ready, not_ready) = (ready.clone(), not_ready.clone());
        let work = Box::pin(async move {
            let held = (&ready, not_ready.as_slice());
            one_request(connection.as_mut(), &runs_on, reading, &answering, held).await;
            connection.close();
            done.fetch_sub(1, Ordering::SeqCst);
        });
        if !turns.spawn(work) {
            out.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

pub fn take_requests<R: Send + 'static>(
    address: &str,
    busy: Vec<u8>,
    reading: Reads<R>,
    answering: impl Fn(R) -> Vec<u8> + Send + Sync + 'static,
) -> Result<(), IoFailure> {
    let listener = OsListener(TcpListener::bind(bind_address(address)).map_err(failed("binding a listener"))?);
    take_on(&listener, (busy, Vec::new()), reading, answering, Ready::already())
}

pub fn listen_from_now<R: Send + 'static>(
    address: &str,
    (busy, not_ready): (Vec<u8>, Vec<u8>),
    reading: Reads<R>,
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

/// One request handed to [`listen_streaming_from_now`]'s answering callback: either a buffered whole request or a
/// streaming upload head paired with its live [`BodyConn`].
pub enum IncomingRequest<'a, R, S> {
    Whole(R),
    Stream(S, BodyConn<'a>),
}

/// The rest of an answer's body, sent after the bytes its handler returned, a part at a time, so a body of any size
/// passes through one part's memory (S-READ-08). Each call gives the next part, or none at its end. A source that
/// fails gives none early, and the connection closes short of the length the answer's head said, which its caller
/// reads as a broken answer, never as a whole one.
pub type Tail = Box<dyn FnMut() -> Option<Vec<u8>> + Send>;

/// As [`listen_from_now`], also supporting routes whose body streams off the socket on demand after head checks
/// (S-READ-08). `answering` returns `(response_bytes, drain_remaining, tail)` where `drain_remaining` is true when a
/// streaming request was refused before reading the body to EOF, so the listener half-closes writing and drains unread
/// bytes cleanly so the caller receives the refusal status instead of a reset, and `tail` is the rest of the body, if
/// it streams.
pub fn listen_streaming_from_now<R: Send + 'static, S: Send + 'static>(
    address: &str,
    (busy, not_ready): (Vec<u8>, Vec<u8>),
    reading: StreamReads<R, (S, usize)>,
    answering: impl Fn(IncomingRequest<'_, R, S>) -> (Vec<u8>, bool, Option<Tail>) + Send + Sync + 'static,
    ready: Ready,
) -> Result<Listening, IoFailure> {
    let listener = OsListener(TcpListener::bind(bind_address(address)).map_err(failed("binding a listener"))?);
    let taking = thread::Builder::new()
        .name("listener".to_owned())
        .spawn(move || take_streaming_on(&listener, (busy, not_ready), reading, answering, ready))
        .map_err(failed("starting the listener's thread"))?;
    Ok(Listening(taking))
}

async fn one_streaming_request<R, S>(
    connection: &mut dyn Connection,
    turns: &dyn Turns,
    reading: StreamReads<R, (S, usize)>,
    answering: &impl Fn(IncomingRequest<'_, R, S>) -> (Vec<u8>, bool, Option<Tail>),
    (ready, not_ready): (&Ready, &[u8]),
) {
    let read_until = deadline_from(turns.now_ms());
    let mut held = Vec::new();
    let (answer, drain_after, tail) = loop {
        match reading(&held, ready.is_open()) {
            StreamReading::More => {}
            StreamReading::Whole(request) => {
                if held_for_its_node(turns, ready, read_until).await == Held::NeverRuns {
                    let _sent = connection.send(not_ready, REQUEST_ANSWER_WITHIN.value()).await;
                    connection.finish_writing();
                    let _taken = connection.take_what_came();
                    return;
                }
                break answering(IncomingRequest::Whole(request));
            }
            StreamReading::Stream((request, body_at)) => {
                if held_for_its_node(turns, ready, read_until).await == Held::NeverRuns {
                    let _sent = connection.send(not_ready, REQUEST_ANSWER_WITHIN.value()).await;
                    connection.finish_writing();
                    let _taken = connection.take_what_came();
                    return;
                }
                let leftover = held.split_off(body_at.min(held.len()));
                drop(held);
                let body_conn = BodyConn {
                    connection,
                    turns,
                    leftover,
                };
                break answering(IncomingRequest::Stream(request, body_conn));
            }
            StreamReading::Answer(refusal) => {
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
    let mut sent = connection.send(&answer, REQUEST_ANSWER_WITHIN.value()).await;
    // Each part of a streamed body leaves under the same wait as any write of an answer, one part held at a time.
    if let Some(mut tail) = tail {
        while sent.is_ok()
            && let Some(part) = tail()
        {
            sent = connection.send(&part, REQUEST_ANSWER_WITHIN.value()).await;
        }
    }
    if drain_after {
        connection.finish_writing();
        drain_until(connection, turns, deadline_from(turns.now_ms())).await;
    }
}

fn take_streaming_on<R: Send + 'static, S: Send + 'static>(
    listener: &OsListener,
    (busy, not_ready): (Vec<u8>, Vec<u8>),
    reading: StreamReads<R, (S, usize)>,
    answering: impl Fn(IncomingRequest<'_, R, S>) -> (Vec<u8>, bool, Option<Tail>) + Send + Sync + 'static,
    ready: Ready,
) -> Result<(), IoFailure> {
    let turns = OsTurns { began: Instant::now() };
    let answering = Arc::new(answering);
    let (busy, not_ready) = (Arc::new(busy), Arc::new(not_ready));
    let taken: Result<(), Ended> = on_this_thread(Box::pin(async move {
        let out = Arc::new(AtomicU64::new(0));
        loop {
            let mut connection = listener.accept().await?;
            let at_once = Count(out.load(Ordering::SeqCst).saturating_add(1));
            if REQUESTS_AT_ONCE.within(at_once).is_err() {
                let _sent = connection.send(&busy, REQUEST_ANSWER_WITHIN.value()).await;
                connection.finish_writing();
                let _taken = connection.take_what_came();
                connection.close();
                continue;
            }
            out.fetch_add(1, Ordering::SeqCst);
            let (runs_on, answering, done) = (turns, answering.clone(), out.clone());
            let (ready, not_ready) = (ready.clone(), not_ready.clone());
            let work = Box::pin(async move {
                let held = (&ready, not_ready.as_slice());
                one_streaming_request(connection.as_mut(), &runs_on, reading, answering.as_ref(), held).await;
                connection.close();
                done.fetch_sub(1, Ordering::SeqCst);
            });
            if !turns.spawn(work) {
                out.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }));
    taken.map_err(|failure| IoFailure {
        doing: "taking a connection",
        kind: match failure {
            Ended::Failed(kind) => kind,
            Ended::TimedOut => ErrorKind::TimedOut,
            Ended::Closed => ErrorKind::ConnectionAborted,
        },
    })
}

#[derive(Debug)]
pub struct Listening(JoinHandle<Result<(), IoFailure>>);

impl Listening {
    pub fn until_it_stops(self) -> Result<(), IoFailure> {
        self.0.join().unwrap_or(Err(IoFailure {
            doing: "taking a connection",
            kind: ErrorKind::Other,
        }))
    }
}

fn take_on<R: Send + 'static>(
    listener: &OsListener,
    (busy, not_ready): (Vec<u8>, Vec<u8>),
    reading: Reads<R>,
    answering: impl Fn(R) -> Vec<u8> + Send + Sync + 'static,
    ready: Ready,
) -> Result<(), IoFailure> {
    let turns = OsTurns { began: Instant::now() };
    let answering = Arc::new(answering);
    let answers = move |request| -> Answer { Box::pin(ready_now(answering(request))) };
    let taken = on_this_thread(Box::pin(take_connections(
        listener,
        turns,
        (Arc::new(busy), Arc::new(not_ready)),
        reading,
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

#[derive(Debug)]
pub struct OsListener(TcpListener);

impl Listener for OsListener {
    fn accept(&self) -> Waiting<'_, Box<dyn Connection>> {
        // No error of the OS's ends the serve: a full file table (EMFILE) or memory clears as connections end and
        // idle actors are put out, and a connection that went away before it was taken costs only itself. The
        // listener says so when a run of them starts, waits and takes again.
        let mut tries = 0_u64;
        let taken = loop {
            match self.0.accept() {
                Ok(taken) => break taken,
                Err(error) => {
                    if tries == 0 {
                        // The OS's error by its number alone: a log line is a typed view (S-DOOR-09).
                        let os_error = error.raw_os_error().and_then(|code| u64::try_from(code).ok());
                        let _logged = LogWriter.write(&View {
                            what: "listener: could not take a connection, taking again",
                            fields: &[("os_error", Shown::Number(os_error.unwrap_or(0)))],
                        });
                    }
                    tries = tries.saturating_add(1);
                    thread::sleep(Duration::from_millis(ACCEPT_AGAIN_AFTER.value().get()));
                }
            }
        };
        if tries > 0 {
            let _logged = LogWriter.write(&View {
                what: "listener: took a connection again",
                fields: &[("tries_that_could_not", Shown::Number(tries))],
            });
        }
        let (stream, _) = taken;
        let connection: Box<dyn Connection> = Box::new(OsConnection {
            stream,
            chunk: Vec::new(),
        });
        Box::pin(ready_now(Ok(connection)))
    }
}

struct OsConnection {
    stream: TcpStream,
    chunk: Vec<u8>,
}

impl OsConnection {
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

#[derive(Clone, Copy, Debug)]
pub struct OsTurns {
    began: Instant,
}

impl Turns for OsTurns {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn spawn(&self, work: Pin<Box<dyn Future<Output = ()> + Send>>) -> bool {
        thread::Builder::new().spawn(move || on_this_thread(work)).is_ok()
    }

    fn until_ready<'a>(&'a self, ready: &'a Ready, until_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        ready.wait_within(Duration::from_millis(until_ms.saturating_sub(self.now_ms())));
        Box::pin(ready_now(()))
    }
}

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// A future run to its end on this thread, which parks between polls until its waker unparks it. The listener runs its
/// loop and each connection's work so. A future may borrow what this thread holds, as a connection's shell does, whose
/// node's waits block this thread, so it is ready when it is polled.
pub fn on_this_thread<T>(work: impl Future<Output = T>) -> T {
    let mut work = core::pin::pin!(work);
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
