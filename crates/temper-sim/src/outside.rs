//! The world outside the kernel, at the I/O boundary: names and the peers behind them (D11).
//!
//! [`Outside`] is the simulator's [`Network`], under the kernel's one client. It resolves names as a
//! scenario says and, for a number no name holds, as the system's resolver would read it, every written
//! form of an address included, so what a parse lets through reaches an address here too. Each address
//! answers as HTTP/1.1 peer: a scenario's answer for that request's target, or else a plain 200. It keeps
//! what a scenario asks about, every dial and every whole request heard, and the far side's own view
//! rather than the client's.
//!
//! Its faults come from the seed: a step waits some turns of the scheduler, a reply comes in pieces, and
//! now and then a name, a connection or a read fails.

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use temper_io::net::{Network, Pending, Protection, Stream};
use temper_ir::limits::Milliseconds;
use temperd_dst::Schedule;

use crate::Trace;

/// Why a connection was not made, as a scenario reads it from what the door hands back: the scenarios link no I/O crate
/// of their own.
pub use temper_io::net::{CertificateRefused, NetError};

/// One step in this many fails, by the seed.
const FAULT_ODDS: usize = 96;
/// One step in this many waits at all.
const WAIT_ODDS: usize = 3;
/// How many turns of the scheduler a step that waits may take.
const LONGEST_WAIT: usize = 6;
/// The most bytes of a reply that arrive at once.
const LARGEST_PIECE: usize = 64;

/// What an address answers one request's target with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub location: Option<String>,
    pub body: String,
    /// The length its head declares, if not the length of its body.
    pub declared_length: Option<u64>,
}

impl Answer {
    #[must_use]
    pub fn redirect(status: u16, location: &str) -> Self {
        Self {
            status,
            location: Some(location.to_owned()),
            body: String::new(),
            declared_length: None,
        }
    }

    #[must_use]
    pub fn plain(status: u16, body: &str) -> Self {
        Self {
            status,
            location: None,
            body: body.to_owned(),
            declared_length: None,
        }
    }

    /// An answer whose head declares this length, whatever its body holds.
    #[must_use]
    pub fn declaring(status: u16, length: u64) -> Self {
        Self {
            status,
            location: None,
            body: String::new(),
            declared_length: Some(length),
        }
    }
}

/// What a peer does with one whole request, once it has read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    Answer(Answer),
    /// It answers after this many simulated milliseconds. A reader that waits less hears nothing.
    AnswerAfter(u64, Answer),
    /// The connection breaks before any answer, so the far side's work is not known.
    Break,
}

/// What a TLS peer at an address shows a handshake (S-DOOR-08), as a scenario sets it. A peer no scenario set shows
/// [`Shown::Good`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Signed by the authority this world's clients trust, naming the host dialled, and inside its time.
    Good,
    /// Signed by an authority no client here trusts.
    Untrusted,
    /// Signed and naming the host dialled, but its time ended a second before [`Outside::shows`] was called, since a
    /// certificate's times are whole seconds.
    Expired,
    /// Signed and inside its time, but naming this host instead.
    OtherName(String),
}

/// How a TLS peer at an address ends every handshake, as a scenario scripts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// It closes the connection once it has read the client's first flight.
    Closes,
    /// It reads the client's first flight and never answers it.
    Stalls,
}

/// One dial: where it was asked to go, and what was asked of it. Failed dials count, since a dial is
/// already the door's decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dial {
    pub address: SocketAddr,
    pub tls_name: Option<String>,
}

/// One whole request, as the peer that got it read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    /// What the connection really reached.
    pub reached: SocketAddr,
    pub tls_name: Option<String>,
    pub method: String,
    pub target: String,
    /// Each name in lower case, in the order they came.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Heard {
    /// The values of this header, by its name in lower case.
    #[must_use]
    pub fn header(&self, name: &str) -> Vec<&str> {
        let named = self.headers.iter().filter(|(own, _)| own == name);
        named.map(|(_, value)| value.as_str()).collect()
    }
}

struct State {
    rng: Schedule,
    trace: Trace,
    /// What each name answers each time it is asked, in turn, and the last for ever after.
    names: BTreeMap<String, Vec<Vec<IpAddr>>>,
    asked: BTreeMap<String, usize>,
    answers: BTreeMap<(IpAddr, String), Answer>,
    /// What each target does each time it is asked, in turn, and the last for ever after.
    turns: BTreeMap<(IpAddr, String), Vec<Turn>>,
    turns_taken: BTreeMap<(IpAddr, String), usize>,
    /// Addresses no connection reaches.
    unreachable: BTreeSet<IpAddr>,
    /// A scenario that scripts its far side ends these.
    seeded_faults: bool,
    /// Simulated time, as the run tells it.
    now_ms: u64,
    diverted: BTreeMap<IpAddr, IpAddr>,
    /// Addresses that are object stores: a PUT keeps a target's bytes, a GET gives them and a DELETE drops them.
    object_stores: BTreeSet<IpAddr>,
    /// What those stores hold, by target. They are off every node, so no node's loss touches them.
    objects: BTreeMap<String, Vec<u8>>,
    dials: Vec<Dial>,
    heard: Vec<Heard>,
    faults: u64,
    /// Handshakes that ended before they finished, by the seed or a script.
    handshakes_cut: u64,
}

/// The outside world of one run. A clone is the same world.
#[derive(Clone)]
pub struct Outside(Arc<Mutex<State>>);

impl Outside {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(Arc::new(Mutex::new(State {
            rng: Schedule::stream(seed, "outside"),
            trace: Trace(0xcbf2_9ce4_8422_2325),
            names: BTreeMap::new(),
            asked: BTreeMap::new(),
            answers: BTreeMap::new(),
            turns: BTreeMap::new(),
            turns_taken: BTreeMap::new(),
            unreachable: BTreeSet::new(),
            seeded_faults: true,
            now_ms: 0,
            diverted: BTreeMap::new(),
            object_stores: BTreeSet::new(),
            objects: BTreeMap::new(),
            dials: vec![],
            heard: vec![],
            faults: 0,
            handshakes_cut: 0,
        })))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `host` answers these from now on, one list each time it is asked, the last for ever after.
    pub fn name(&self, host: &str, answers: Vec<Vec<IpAddr>>) {
        let mut state = self.state();
        state.names.insert(host.to_owned(), answers);
        state.asked.remove(host);
    }

    /// What this address answers a request for this target with.
    pub fn answer(&self, address: IpAddr, target: &str, answer: Answer) {
        self.state().answers.insert((address, target.to_owned()), answer);
    }

    /// This target does these from now on, one for each request, the last for ever after. It wins over an
    /// [`Self::answer`].
    pub fn turns(&self, address: IpAddr, target: &str, turns: Vec<Turn>) {
        let mut state = self.state();
        let at = (address, target.to_owned());
        state.turns_taken.remove(&at);
        state.turns.insert(at, turns);
    }

    /// No connection reaches this address, or one does again.
    pub fn set_reachable(&self, address: IpAddr, reachable: bool) {
        let mut state = self.state();
        if reachable {
            state.unreachable.remove(&address);
        } else {
            state.unreachable.insert(address);
        }
    }

    /// Steps stop failing by the seed, so what a far side does is only what a scenario scripted.
    pub fn end_seeded_faults(&self) {
        self.state().seeded_faults = false;
    }

    /// The run's clock has reached this. Only a run calls this, on every transition.
    pub fn tell_time(&self, now_ms: u64) {
        self.state().now_ms = now_ms;
    }

    /// A connection dialled to `dialled` really reaches `reached`, as something on the path might do.
    pub fn divert(&self, dialled: IpAddr, reached: IpAddr) {
        self.state().diverted.insert(dialled, reached);
    }

    /// Every dial so far, in order.
    #[must_use]
    pub fn dials(&self) -> Vec<Dial> {
        self.state().dials.clone()
    }

    /// Every whole request a peer has read so far, in order.
    #[must_use]
    pub fn heard(&self) -> Vec<Heard> {
        self.state().heard.clone()
    }

    /// How many steps have failed by the seed so far.
    #[must_use]
    pub fn faults(&self) -> u64 {
        self.state().faults
    }

    /// What a TLS peer at this address shows every handshake from now on.
    pub fn shows(&self, address: IpAddr, shown: Shown) {
        let mut state = self.state();
        let at = state.now_ms;
        state.trace.absorb(&("shows", address, &shown, at));
    }

    /// How a TLS peer at this address ends every handshake from now on.
    pub fn cuts(&self, address: IpAddr, cut: Cut) {
        self.state().trace.absorb(&("cuts", address, cut));
    }

    /// How many handshakes have ended before they finished so far, by the seed or a script.
    #[must_use]
    pub fn handshakes_cut(&self) -> u64 {
        self.state().handshakes_cut
    }

    /// This address is an operator's object store, off every node, as the store that holds blob bytes is
    /// (S-DOOR-01). It takes the seed's faults like any peer.
    pub fn keeps_objects(&self, address: IpAddr) {
        self.state().object_stores.insert(address);
    }

    /// Every object the stores hold, by target.
    #[must_use]
    pub fn objects(&self) -> BTreeMap<String, Vec<u8>> {
        self.state().objects.clone()
    }

    /// Someone with access to the store puts these bytes at this target, past the kernel: a row moved or changed.
    pub fn place_object(&self, target: &str, bytes: Vec<u8>) {
        self.state().objects.insert(target.to_owned(), bytes);
    }

    /// The hash of everything this world did, which a run's own trace does not hold.
    #[must_use]
    pub fn trace(&self) -> String {
        format!("{:016x}", self.state().trace.0)
    }
}

impl State {
    /// How long this step waits, and whether it fails.
    fn draw(&mut self) -> (usize, bool) {
        let waits = if self.rng.choose(WAIT_ODDS) == 0 {
            self.rng.choose(LONGEST_WAIT).saturating_add(1)
        } else {
            0
        };
        let fails = self.rng.choose(FAULT_ODDS) == 0 && self.seeded_faults;
        if fails {
            self.faults = self.faults.saturating_add(1);
        }
        (waits, fails)
    }

    fn resolve(&mut self, host: &str, port: u16) -> Result<Vec<SocketAddr>, NetError> {
        let turn = self.asked.entry(host.to_owned()).or_insert(0);
        let at = *turn;
        *turn = at.saturating_add(1);
        let named = self.names.get(host).and_then(|answers| {
            let last = answers.len().saturating_sub(1);
            answers.get(at.min(last)).cloned()
        });
        let addresses = named
            .or_else(|| number_of(host).map(|address| vec![address]))
            .ok_or(NetError::NoSuchName)?;
        Ok(addresses.into_iter().map(|ip| SocketAddr::new(ip, port)).collect())
    }

    fn answer_to(&self, reached: SocketAddr, target: &str) -> Answer {
        let found = self.answers.get(&(reached.ip(), target.to_owned()));
        found.cloned().unwrap_or_else(|| Answer::plain(200, "ok"))
    }

    /// What an object store does with the request it just read, and what it answers.
    fn store_takes(&mut self, request: &Heard) -> Vec<u8> {
        match request.method.as_str() {
            "PUT" => {
                self.objects.insert(request.target.clone(), request.body.clone());
                store_reply(200, &[])
            }
            "GET" => self
                .objects
                .get(&request.target)
                .map_or_else(|| store_reply(404, &[]), |bytes| store_reply(200, bytes)),
            "DELETE" => {
                self.objects.remove(&request.target);
                store_reply(204, &[])
            }
            _ => store_reply(405, &[]),
        }
    }

    /// What this target does with the request it just read.
    fn turn_of(&mut self, reached: SocketAddr, target: &str) -> Turn {
        let at = (reached.ip(), target.to_owned());
        let Some(turns) = self.turns.get(&at) else {
            return Turn::Answer(self.answer_to(reached, target));
        };
        let taken = self.turns_taken.entry(at).or_insert(0);
        let turn = turns.get((*taken).min(turns.len().saturating_sub(1))).cloned();
        *taken = taken.saturating_add(1);
        turn.unwrap_or(Turn::Break)
    }
}

/// The address a resolver reads in a name, however it is written. It takes what the system's resolver
/// takes: an IPv6 address, a dotted address with fewer than four parts, and each part in decimal, octal
/// or hex.
fn number_of(host: &str) -> Option<IpAddr> {
    if let Ok(address) = host.parse::<Ipv6Addr>() {
        return Some(IpAddr::V6(address));
    }
    let parts: Vec<u64> = host.split('.').map(number_in).collect::<Option<_>>()?;
    let (last, first) = parts.split_last()?;
    if first.len() > 3 || first.iter().any(|part| *part > 255) {
        return None;
    }
    // The last part fills what the others leave.
    let room = 1_u64 << (8 * (4 - first.len()));
    if *last >= room {
        return None;
    }
    let leading = first.iter().fold(0, |so_far, part| so_far * 256 + part);
    let whole = u32::try_from(leading * room + last).ok()?;
    Some(IpAddr::V4(Ipv4Addr::from(whole)))
}

/// One part of a dotted address, in the base its prefix says.
fn number_in(part: &str) -> Option<u64> {
    if part.is_empty() {
        return None;
    }
    let lower = part.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix("0x") {
        return u64::from_str_radix(digits, 16).ok();
    }
    if lower.len() > 1 && lower.starts_with('0') {
        return u64::from_str_radix(&lower, 8).ok();
    }
    lower.parse().ok()
}

/// A step that takes its turns, waits for the simulated time it names, and then ends as already decided.
struct Later<T> {
    waits: usize,
    until: Option<(Outside, u64)>,
    ending: Option<Result<T, NetError>>,
}

impl<T: Unpin> Future for Later<T> {
    type Output = Result<T, NetError>;

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        if self.waits > 0 {
            self.waits = self.waits.saturating_sub(1);
            return Poll::Pending;
        }
        if self
            .until
            .as_ref()
            .is_some_and(|(clock, at)| clock.state().now_ms < *at)
        {
            return Poll::Pending;
        }
        Poll::Ready(self.ending.take().unwrap_or(Err(NetError::Closed)))
    }
}

fn later<'a, T: Send + Unpin + 'a>(waits: usize, ending: Result<T, NetError>) -> Pending<'a, T> {
    Box::pin(Later {
        waits,
        until: None,
        ending: Some(ending),
    })
}

fn at_time<'a, T: Send + Unpin + 'a>(clock: Outside, at: u64, ending: Result<T, NetError>) -> Pending<'a, T> {
    Box::pin(Later {
        waits: 0,
        until: Some((clock, at)),
        ending: Some(ending),
    })
}

impl Network for Outside {
    fn resolve<'a>(&'a self, host: &'a str, port: u16) -> Pending<'a, Vec<SocketAddr>> {
        let mut state = self.state();
        let (waits, fails) = state.draw();
        let ending = if fails {
            Err(NetError::TimedOut)
        } else {
            state.resolve(host, port)
        };
        state.trace.absorb(&("resolve", host, port, &ending));
        later(waits, ending)
    }

    fn open<'a>(
        &'a self,
        address: SocketAddr,
        protection: Protection<'a>,
        _within: Milliseconds,
    ) -> Pending<'a, Box<dyn Stream>> {
        let mut state = self.state();
        let tls_name = match protection {
            Protection::Plain => None,
            Protection::Tls { server_name } => Some(server_name.to_owned()),
        };
        let dial = Dial {
            address,
            tls_name: tls_name.clone(),
        };
        state.trace.absorb(&dial);
        state.dials.push(dial);
        let (waits, fails) = state.draw();
        let ending: Result<Box<dyn Stream>, NetError> = if fails || state.unreachable.contains(&address.ip()) {
            Err(NetError::Refused)
        } else {
            let reached = state.diverted.get(&address.ip()).copied().unwrap_or(address.ip());
            Ok(Box::new(Connection {
                outside: self.clone(),
                reached: SocketAddr::new(reached, address.port()),
                tls_name,
                inbound: vec![],
                outbound: vec![],
                answers_at: None,
                broken: false,
            }))
        };
        later(waits, ending)
    }
}

/// One connection, with its peer at the far end.
struct Connection {
    outside: Outside,
    reached: SocketAddr,
    tls_name: Option<String>,
    inbound: Vec<u8>,
    outbound: Vec<u8>,
    /// The simulated time the peer's answer comes at, if it takes any.
    answers_at: Option<u64>,
    /// The peer read a request, and the connection then broke.
    broken: bool,
}

impl Connection {
    /// If all of a request is here, the peer reads it and writes its answer.
    fn peer_reads(&mut self, state: &mut State) {
        let Some(request) = whole_request(&self.inbound, self.reached, self.tls_name.as_deref()) else {
            return;
        };
        self.inbound.clear();
        if state.object_stores.contains(&self.reached.ip()) {
            self.outbound = state.store_takes(&request);
        } else {
            match state.turn_of(self.reached, &request.target) {
                Turn::Answer(answer) => self.outbound = reply_bytes(&answer),
                Turn::AnswerAfter(after_ms, answer) => {
                    self.outbound = reply_bytes(&answer);
                    self.answers_at = Some(state.now_ms.saturating_add(after_ms));
                }
                Turn::Break => self.broken = true,
            }
        }
        state.trace.absorb(&request);
        state.heard.push(request);
    }
}

impl Stream for Connection {
    fn peer(&self) -> Result<SocketAddr, NetError> {
        Ok(self.reached)
    }

    fn send<'a>(&'a mut self, bytes: &'a [u8], _within: Milliseconds) -> Pending<'a, ()> {
        let outside = self.outside.clone();
        let mut state = outside.state();
        let (waits, fails) = state.draw();
        let ending = if fails {
            Err(NetError::Closed)
        } else {
            self.inbound.extend_from_slice(bytes);
            self.peer_reads(&mut state);
            Ok(())
        };
        state.trace.absorb(&("send", self.reached, bytes.len(), &ending));
        later(waits, ending)
    }

    fn receive(&mut self, within: Milliseconds) -> Pending<'_, Vec<u8>> {
        let outside = self.outside.clone();
        let mut state = outside.state();
        if self.broken {
            return later(0, Err(NetError::Closed));
        }
        if let Some(at) = self.answers_at {
            let gives_up_at = state.now_ms.saturating_add(within.0);
            if at > gives_up_at {
                return at_time(outside.clone(), gives_up_at, Err(NetError::TimedOut));
            }
            if at > state.now_ms {
                self.answers_at = None;
                let most = state.rng.choose(LARGEST_PIECE).saturating_add(1);
                let cut = most.min(self.outbound.len());
                let rest = self.outbound.split_off(cut);
                let piece = std::mem::replace(&mut self.outbound, rest);
                return at_time(outside.clone(), at, Ok(piece));
            }
        }
        let (waits, fails) = state.draw();
        let ending = if fails {
            Err(NetError::TimedOut)
        } else {
            let most = state.rng.choose(LARGEST_PIECE).saturating_add(1);
            let cut = most.min(self.outbound.len());
            let rest = self.outbound.split_off(cut);
            Ok(std::mem::replace(&mut self.outbound, rest))
        };
        state.trace.absorb(&("receive", self.reached, &ending));
        later(waits, ending)
    }
}

/// A request, once all of it has come. A line of its head is read as a line wherever it came from, so
/// whatever a sender smuggled in reads here as the far side would read it.
fn whole_request(bytes: &[u8], reached: SocketAddr, tls_name: Option<&str>) -> Option<Heard> {
    let end = bytes.windows(4).position(|four| four == b"\r\n\r\n")?;
    let (head, rest) = bytes.split_at(end);
    let body = rest.get(4..)?;
    let head = String::from_utf8_lossy(head);
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let target = first.next()?.to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    (body.len() >= length).then(|| Heard {
        reached,
        tls_name: tls_name.map(str::to_owned),
        method,
        target,
        headers,
        body: body.to_vec(),
    })
}

/// An object store's answer, whose body is bytes and not text.
fn store_reply(status: u16, body: &[u8]) -> Vec<u8> {
    let mut bytes = format!("HTTP/1.1 {status} Answer\r\ncontent-length: {}\r\n\r\n", body.len()).into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn reply_bytes(answer: &Answer) -> Vec<u8> {
    let mut head = format!("HTTP/1.1 {} Answer\r\n", answer.status);
    if let Some(location) = &answer.location {
        let _ = write!(head, "location: {location}\r\n");
    }
    let length = answer.declared_length.unwrap_or(answer.body.len() as u64);
    let _ = write!(head, "content-length: {length}\r\n\r\n");
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(answer.body.as_bytes());
    bytes
}
