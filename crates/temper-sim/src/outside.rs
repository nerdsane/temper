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
//!
//! A peer whose first bytes open a TLS handshake answers as a production TLS server: rustls's own, with a certificate
//! made from the seed, signed by this world's one authority, which the client is told to trust, unless a
//! scenario says it shows another ([`Shown`]) or cuts the handshake ([`Cut`]). The client runs rustls's own client
//! over this network, as a node does over its sockets (decision 143, item 12), so what verifies a certificate
//! and a name is the same code in both. The one difference: a node's rustls runs ring's provider with the
//! operator's randomness, and here every random byte is the seed's, so ring's key exchange, which draws its own,
//! is swapped for a P-256 exchange whose secret the seed draws ([`SeededP256`]). Ring's suites, its signature
//! checks and its keys are the node's.

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use p256::elliptic_curve::point::AffineCoordinates as _;
use p256::elliptic_curve::sec1::ToSec1Point as _;
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, PKCS_ED25519, SerialNumber};
use rustls::crypto::{
    ActiveKeyExchange, CryptoProvider, GetRandomFailed, SecureRandom, SharedSecret, SupportedKxGroup,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime};
use rustls::server::{ClientHello, NoServerSessionStorage, ResolvesServerCert, UnbufferedServerConnection};
use rustls::sign::CertifiedKey;
use rustls::time_provider::TimeProvider;
use rustls::unbuffered::{ConnectionState, EncodeError, EncryptError, InsufficientSizeError};
use rustls::{NamedGroup, PeerMisbehaved, RootCertStore, ServerConfig};
use temper_egress::client::World;
use temper_io::net::{Network, Pending, Stream};
use temper_ir::limits::Milliseconds;
use temperd_dst::Schedule;

use crate::Trace;

/// Why a connection was not made, as a scenario reads it from what the egress adapter hands back: the scenarios link no I/O crate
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

/// One dial: where it was asked to go. Failed dials count, since a dial is already the egress adapter's decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dial {
    pub address: SocketAddr,
}

/// One whole request, as the peer that got it read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    /// What the connection really reached.
    pub reached: SocketAddr,
    /// The name the client's TLS asked this peer for, if the request came over TLS and named one.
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
    /// What a TLS peer at an address shows, and when a scenario said so.
    shown: BTreeMap<IpAddr, (Shown, u64)>,
    cuts: BTreeMap<IpAddr, Cut>,
    /// Handshakes that ended before they finished, by the seed or a script.
    handshakes_cut: u64,
    /// How late the next answer any destination gives comes, while one is to (`FaultKind::DestinationsSlow`).
    late: Option<u64>,
    /// The late answers a receive met still to come, each by the node it went to, when known.
    late_answers: Vec<Option<u64>>,
    /// The steps that wait their turns of the scheduler and have not ended, by the node whose turns poll them: while one
    /// has, a step is on the wire.
    waiting_turns: BTreeMap<Option<u64>, usize>,
    /// The steps the run's fronts poll that wait their turns and have not ended: a front polls its callers' work
    /// between the run's transitions, not in them, so a step it began waits for the front's next turn.
    fronts_turns: usize,
    /// A front is polling its callers' work now (`Outside::fronts_polling`): a step begun meanwhile is the front's.
    fronts_polling: bool,
}

/// The outside world of one run. A clone is the same world.
#[derive(Clone)]
pub struct Outside {
    world: Arc<Mutex<State>>,
    tls: Arc<Tls>,
    /// The node whose calls go through this clone, when it is one node's (`Outside::of_a_node`).
    node: Option<u64>,
    /// The node whose turns poll this clone's steps, when they are one node's (`Outside::of_a_node`,
    /// `Outside::polled_by`): a step it has on the wire is that node's wait.
    polled_by: Option<u64>,
}

impl Outside {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let world = Arc::new(Mutex::new(State {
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
            shown: BTreeMap::new(),
            cuts: BTreeMap::new(),
            handshakes_cut: 0,
            late: None,
            late_answers: vec![],
            waiting_turns: BTreeMap::new(),
            fronts_turns: 0,
            fronts_polling: false,
        }));
        Self {
            world,
            tls: Arc::new(Tls::new(seed)),
            node: None,
            polled_by: None,
        }
    }

    /// The same world, as one node's calls reach it, so what it does to them is known to be that node's.
    #[must_use]
    pub fn of_a_node(&self, node: u64) -> Self {
        Self {
            node: Some(node),
            polled_by: Some(node),
            ..self.clone()
        }
    }

    /// The same world, as work a node's own turns poll reaches it, with its calls not known to be that node's: a
    /// node's vault, whose late answers land on no node.
    #[must_use]
    pub(crate) fn polled_by(&self, node: u64) -> Self {
        Self {
            polled_by: Some(node),
            ..self.clone()
        }
    }

    /// The nodes with a step of this world on the wire, waiting its turns of the scheduler (`State::draw`), each by the
    /// node whose turns poll it: none for a step no node's turns poll.
    pub(crate) fn on_the_wire(&self) -> BTreeSet<Option<u64>> {
        let state = self.state();
        state
            .waiting_turns
            .iter()
            .filter(|(_, steps)| **steps > 0)
            .map(|(node, _)| *node)
            .collect()
    }

    /// Whether a step of this world the run's fronts poll is on the wire, waiting the front's next turn.
    pub(crate) fn on_a_fronts_wire(&self) -> bool {
        self.state().fronts_turns > 0
    }

    /// A front polls its callers' work now, or has stopped: a step begun while it does is the front's, and waits for the
    /// front's turns, not a node's.
    pub(crate) fn fronts_polling(&self, polling: bool) {
        self.state().fronts_polling = polling;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.world.lock().unwrap_or_else(PoisonError::into_inner)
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

    /// The next answer any destination gives comes this many ms late, or none does from now on.
    pub fn answer_late(&self, late: Option<u64>) {
        let mut state = self.state();
        state.trace.absorb(&("late", late));
        state.late = late;
    }

    /// Whether the next answer a destination gives is still to come late.
    #[must_use]
    pub fn answers_late(&self) -> bool {
        self.state().late.is_some()
    }

    /// The answers a destination gave late, in order, each by the node it went to, when known.
    #[must_use]
    pub fn late_answers(&self) -> Vec<Option<u64>> {
        self.state().late_answers.clone()
    }

    /// Steps stop failing by the seed, so what a far side does is only what a scenario scripted: a held start's, until
    /// its faults begin, and a quiet run's from then on.
    pub fn end_seeded_faults(&self) {
        self.state().seeded_faults = false;
    }

    /// Steps fail by the seed again, after a run that held its faults begins them (`Sim::begin_faults`).
    pub fn resume_seeded_faults(&self) {
        self.state().seeded_faults = true;
    }

    /// The run's clock has reached this. Only a run calls this, on every transition.
    pub fn tell_time(&self, now_ms: u64) {
        self.state().now_ms = now_ms;
        self.tls.draws.now_ms.store(now_ms, Ordering::SeqCst);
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

    /// Those past the first `from` of them: what a reader that kept the first `from` has not heard yet, since what has
    /// been heard is only ever added to.
    #[must_use]
    pub fn heard_since(&self, from: usize) -> Vec<Heard> {
        self.state().heard.get(from..).unwrap_or_default().to_vec()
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
        state.shown.insert(address, (shown, at));
    }

    /// How a TLS peer at this address ends every handshake from now on.
    pub fn cuts(&self, address: IpAddr, cut: Cut) {
        let mut state = self.state();
        state.trace.absorb(&("cuts", address, cut));
        state.cuts.insert(address, cut);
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
    /// The world this step waits its turns in, until it ends (`State::waiting_turns`), and whether a front polls it
    /// (`State::fronts_turns`).
    on_the_wire: Option<(Outside, bool)>,
}

impl<T> Later<T> {
    /// The step is over, as it ends or is dropped: it is no longer on the wire.
    fn off_the_wire(&mut self) {
        if let Some((world, fronts)) = self.on_the_wire.take() {
            let mut state = world.state();
            if fronts {
                state.fronts_turns = state.fronts_turns.saturating_sub(1);
            } else if let Some(steps) = state.waiting_turns.get_mut(&world.polled_by) {
                *steps = steps.saturating_sub(1);
            }
        }
    }
}

impl<T> Drop for Later<T> {
    fn drop(&mut self) {
        self.off_the_wire();
    }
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
        self.off_the_wire();
        Poll::Ready(self.ending.take().unwrap_or(Err(NetError::Closed)))
    }
}

/// A step that ends after `waits` turns of the scheduler, on the wire of `world` until then (`state` is its state).
fn later<'a, T: Send + Unpin + 'a>(
    state: &mut State,
    world: &Outside,
    waits: usize,
    ending: Result<T, NetError>,
) -> Pending<'a, T> {
    let on_the_wire = (waits > 0).then(|| {
        let fronts = state.fronts_polling;
        if fronts {
            state.fronts_turns = state.fronts_turns.saturating_add(1);
        } else {
            let steps = state.waiting_turns.entry(world.polled_by).or_default();
            *steps = steps.saturating_add(1);
        }
        (world.clone(), fronts)
    });
    Box::pin(Later {
        waits,
        until: None,
        ending: Some(ending),
        on_the_wire,
    })
}

fn at_time<'a, T: Send + Unpin + 'a>(clock: Outside, at: u64, ending: Result<T, NetError>) -> Pending<'a, T> {
    Box::pin(Later {
        waits: 0,
        until: Some((clock, at)),
        ending: Some(ending),
        on_the_wire: None,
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
        later(&mut state, self, waits, ending)
    }

    fn open<'a>(&'a self, address: SocketAddr, _within: Milliseconds) -> Pending<'a, Box<dyn Stream>> {
        let mut state = self.state();
        let dial = Dial { address };
        state.trace.absorb(&dial);
        state.dials.push(dial);
        let (waits, fails) = state.draw();
        let ending: Result<Box<dyn Stream>, NetError> = if fails || state.unreachable.contains(&address.ip()) {
            Err(NetError::Refused)
        } else {
            let reached = state.diverted.get(&address.ip()).copied().unwrap_or(address.ip());
            let shown = state.shown.get(&reached).cloned().unwrap_or((Shown::Good, 0));
            let cut = state.cuts.get(&reached).copied();
            Ok(Box::new(Connection {
                outside: self.clone(),
                reached: SocketAddr::new(reached, address.port()),
                tls_name: None,
                inbound: vec![],
                outbound: vec![],
                answers_at: None,
                late_unmet: false,
                broken: false,
                far: None,
                began: false,
                shown,
                cut,
                stalled: false,
            }))
        };
        later(&mut state, self, waits, ending)
    }
}

/// One connection, with its peer at the far end.
struct Connection {
    outside: Outside,
    reached: SocketAddr,
    /// The name the client's TLS asked for, once its handshake has said one.
    tls_name: Option<String>,
    /// What the peer has of a request, in plain bytes.
    inbound: Vec<u8>,
    /// What the peer has sent that the client has not read, as the wire carries it.
    outbound: Vec<u8>,
    /// The simulated time the peer's answer comes at, if it takes any.
    answers_at: Option<u64>,
    /// The peer's answer was made late (`FaultKind::DestinationsSlow`), and no receive has waited on it yet.
    late_unmet: bool,
    /// The peer read a request, and the connection then broke.
    broken: bool,
    /// The peer's TLS, once the client's first bytes opened a handshake.
    far: Option<Far>,
    /// Some byte has come from the client.
    began: bool,
    /// What this peer shows a handshake, and when a scenario said so, as it stood at the dial.
    shown: (Shown, u64),
    cut: Option<Cut>,
    /// The peer read the client's first flight and answers nothing more.
    stalled: bool,
}

impl Connection {
    /// What the client sent reaches the peer: through its TLS if the client opened a handshake.
    fn arrived(&mut self, bytes: &[u8], state: &mut State) {
        if !self.began {
            self.began = true;
            if bytes.first() == Some(&HANDSHAKE_RECORD) {
                self.far = Far::serving(&self.outside.tls, &self.shown, self.reached);
                if self.far.is_none() {
                    self.broken = true;
                }
            }
        }
        let Some(finished) = self.far.as_ref().map(Far::finished) else {
            self.inbound.extend_from_slice(bytes);
            self.peer_reads(state);
            return;
        };
        if let (false, Some(cut)) = (finished, self.cut) {
            match cut {
                Cut::Closes => self.broken = true,
                Cut::Stalls => self.stalled = true,
            }
            state.handshakes_cut = state.handshakes_cut.saturating_add(1);
            self.far = None;
            return;
        }
        let Some(far) = &mut self.far else {
            return;
        };
        far.incoming.extend_from_slice(bytes);
        let read = far.read(&mut self.outbound, &mut self.inbound);
        let name = if far.finished() { far.name() } else { None };
        if read.is_err() {
            self.broken = true;
            return;
        }
        if name.is_some() {
            self.tls_name = name;
        }
        self.peer_reads(state);
    }

    /// Whether a handshake is under way on this connection.
    fn handshaking(&self) -> bool {
        self.far.as_ref().is_some_and(|far| !far.finished())
    }

    /// The peer's answer, as the wire carries it: sealed and then closed in TLS's own words if the request came
    /// over TLS.
    fn answer_with(&mut self, plain: Vec<u8>) {
        match &mut self.far {
            Some(far) => {
                if far.seal(&plain, &mut self.outbound).is_err() {
                    self.broken = true;
                }
            }
            None => self.outbound = plain,
        }
    }

    /// If all of a request is here, the peer reads it and writes its answer.
    fn peer_reads(&mut self, state: &mut State) {
        let Some(request) = whole_request(&self.inbound, self.reached, self.tls_name.as_deref()) else {
            return;
        };
        self.inbound.clear();
        if state.object_stores.contains(&self.reached.ip()) {
            let reply = state.store_takes(&request);
            self.answer_with(reply);
        } else {
            let turn = match (state.turn_of(self.reached, &request.target), state.late) {
                (Turn::Answer(answer), Some(late_ms)) => {
                    state.late = None;
                    self.late_unmet = true;
                    Turn::AnswerAfter(late_ms, answer)
                }
                (turn, _) => turn,
            };
            match turn {
                Turn::Answer(answer) => self.answer_with(reply_bytes(&answer)),
                Turn::AnswerAfter(after_ms, answer) => {
                    self.answer_with(reply_bytes(&answer));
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
            if self.handshaking() {
                state.handshakes_cut = state.handshakes_cut.saturating_add(1);
            }
            Err(NetError::Closed)
        } else {
            self.arrived(bytes, &mut state);
            Ok(())
        };
        state.trace.absorb(&("send", self.reached, bytes.len(), &ending));
        later(&mut state, &outside, waits, ending)
    }

    fn receive(&mut self, within: Milliseconds) -> Pending<'_, Vec<u8>> {
        let outside = self.outside.clone();
        let mut state = outside.state();
        if self.broken {
            return later(&mut state, &outside, 0, Err(NetError::Closed));
        }
        if self.stalled {
            let gives_up_at = state.now_ms.saturating_add(within.0);
            return at_time(outside.clone(), gives_up_at, Err(NetError::TimedOut));
        }
        if let Some(at) = self.answers_at {
            let gives_up_at = state.now_ms.saturating_add(within.0);
            // A late answer lands on the run when a receive first meets it still to come, as it waits or gives up:
            // one made for a node that never read again never slowed it.
            if self.late_unmet && at > state.now_ms {
                self.late_unmet = false;
                state.late_answers.push(self.outside.node);
            }
            if at > gives_up_at {
                return at_time(outside.clone(), gives_up_at, Err(NetError::TimedOut));
            }
            if at > state.now_ms {
                // The far side's time is the wait, and its first piece is read as any other is: it may fail by the seed.
                self.answers_at = None;
                let (_, fails) = state.draw();
                let ending = if fails {
                    Err(NetError::TimedOut)
                } else {
                    let most = state.rng.choose(LARGEST_PIECE).saturating_add(1);
                    let cut = most.min(self.outbound.len());
                    let rest = self.outbound.split_off(cut);
                    Ok(std::mem::replace(&mut self.outbound, rest))
                };
                state.trace.absorb(&("receive", self.reached, &ending));
                return at_time(outside.clone(), at, ending);
            }
        }
        let (waits, fails) = state.draw();
        let ending = if fails {
            if self.handshaking() {
                state.handshakes_cut = state.handshakes_cut.saturating_add(1);
            }
            Err(NetError::TimedOut)
        } else {
            let most = state.rng.choose(LARGEST_PIECE).saturating_add(1);
            let cut = most.min(self.outbound.len());
            let rest = self.outbound.split_off(cut);
            Ok(std::mem::replace(&mut self.outbound, rest))
        };
        state.trace.absorb(&("receive", self.reached, &ending));
        later(&mut state, &outside, waits, ending)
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

// ---- the simulated world's TLS ----

/// The first byte of a TLS handshake's record, which is how a peer tells a client that opened one.
const HANDSHAKE_RECORD: u8 = 0x16;
/// Where this world's calendar starts: a run's time 0 is 1 January 2026, 00:00 UTC, in seconds since 1970.
const CALENDAR_STARTS_S: i64 = 1_767_225_600;
/// A day, in seconds, which a good certificate's time starts before the run's does.
const A_DAY_S: i64 = 86_400;
/// How long a good certificate lasts past the start of the run, in seconds: ten years.
const GOOD_FOR_S: i64 = 3_650 * A_DAY_S;
/// What comes before an Ed25519 key's 32 bytes in its PKCS #8 form (RFC 8410).
const ED25519_PKCS8: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

/// The randomness and the clock of this world's TLS. They sit apart from the world's lock, since a far side's
/// rustls draws on them while one of its steps holds that.
struct Draws {
    rng: Mutex<Schedule>,
    now_ms: AtomicU64,
}

impl std::fmt::Debug for Draws {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Draws")
    }
}

impl Draws {
    fn fill(&self, into: &mut [u8]) {
        let mut rng = self.rng.lock().unwrap_or_else(PoisonError::into_inner);
        for byte in into {
            *byte = u8::try_from(rng.choose(256)).unwrap_or(0);
        }
    }

    fn key(&self) -> [u8; 32] {
        let mut key = [0; 32];
        self.fill(&mut key);
        key
    }
}

/// Every random byte rustls asks for here, from the seed.
#[derive(Debug)]
struct Seeded(Arc<Draws>);

impl SecureRandom for Seeded {
    fn fill(&self, into: &mut [u8]) -> Result<(), GetRandomFailed> {
        self.0.fill(into);
        Ok(())
    }
}

/// The one way this world's TLS differs from a node's (decision 143, item 12): ring's key exchange draws its own
/// randomness, past the provider's, so here P-256's exchange is made with the `p256` crate and its secret is drawn
/// from the seed. It is the group rustls's standard provider offers by the same name.
#[derive(Debug)]
struct SeededP256(Arc<Draws>);

impl SupportedKxGroup for SeededP256 {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, rustls::Error> {
        // A draw at or past the curve's order is no key, and is drawn again: about once in 2^32 draws.
        loop {
            if let Ok(secret) = p256::SecretKey::from_slice(&self.0.key()) {
                let public = secret.public_key().to_sec1_point(false).as_bytes().to_vec();
                return Ok(Box::new(P256Exchange { secret, public }));
            }
        }
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::secp256r1
    }
}

struct P256Exchange {
    secret: p256::SecretKey,
    public: Vec<u8>,
}

impl ActiveKeyExchange for P256Exchange {
    fn complete(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, rustls::Error> {
        let peer = p256::PublicKey::from_sec1_bytes(peer).map_err(|_| PeerMisbehaved::InvalidKeyShare)?;
        let shared = (peer.to_projective() * *self.secret.to_nonzero_scalar()).to_affine();
        Ok(SharedSecret::from(shared.x().as_slice()))
    }

    fn pub_key(&self) -> &[u8] {
        &self.public
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::secp256r1
    }
}

/// This world's calendar: the run's clock, from where the calendar starts.
#[derive(Debug)]
struct Calendar(Arc<Draws>);

impl TimeProvider for Calendar {
    fn current_time(&self) -> Option<UnixTime> {
        let start_ms = u64::try_from(CALENDAR_STARTS_S).ok()?.checked_mul(1_000)?;
        let now_ms = start_ms.checked_add(self.0.now_ms.load(Ordering::SeqCst))?;
        Some(UnixTime::since_unix_epoch(Duration::from_millis(now_ms)))
    }
}

/// An authority of this world: what signs a peer's certificate.
struct Authority {
    params: CertificateParams,
    key: KeyPair,
    certificate: CertificateDer<'static>,
}

impl Authority {
    fn made(draws: &Draws, name: &str) -> Option<Self> {
        let key = ed25519_key(draws.key())?;
        let mut params = CertificateParams::default();
        params.distinguished_name.push(DnType::CommonName, name);
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.not_before = at_second(CALENDAR_STARTS_S.checked_sub(A_DAY_S)?)?;
        params.not_after = at_second(CALENDAR_STARTS_S.checked_add(GOOD_FOR_S)?)?;
        params.serial_number = Some(SerialNumber::from(1_u64));
        let certificate = params.self_signed(&key).ok()?.der().clone();
        Some(Self {
            params,
            key,
            certificate,
        })
    }
}

/// What this world's TLS runs on: the seed's randomness, the run's clock, ring's provider with its one swap, and
/// two authorities, the one a client here trusts and one no client does.
struct Tls {
    draws: Arc<Draws>,
    crypto: Arc<CryptoProvider>,
    trusted: Option<Authority>,
    stranger: Option<Authority>,
}

impl Tls {
    fn new(seed: u64) -> Self {
        let draws = Arc::new(Draws {
            rng: Mutex::new(Schedule::stream(seed, "tls")),
            now_ms: AtomicU64::new(0),
        });
        // rustls holds a provider's exchange and randomness for as long as the process runs, and here there is one
        // world a run, so each is made once a world and kept.
        let exchange: &'static dyn SupportedKxGroup = Box::leak(Box::new(SeededP256(draws.clone())));
        let random: &'static dyn SecureRandom = Box::leak(Box::new(Seeded(draws.clone())));
        let crypto = Arc::new(CryptoProvider {
            kx_groups: vec![exchange],
            secure_random: random,
            ..rustls::crypto::ring::default_provider()
        });
        let trusted = Authority::made(&draws, "the simulated world's authority");
        let stranger = Authority::made(&draws, "an authority no client trusts");
        Self {
            draws,
            crypto,
            trusted,
            stranger,
        }
    }

    /// A good certificate for `name` from this world's authority, and the secret of its Ed25519 key.
    fn leaf(&self, names: &[&str]) -> Option<(CertificateDer<'static>, [u8; 32])> {
        let signer = self.trusted.as_ref()?;
        let secret = self.draws.key();
        let key = ed25519_key(secret)?;
        let mut params =
            CertificateParams::new(names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>()).ok()?;
        params.distinguished_name.push(DnType::CommonName, *names.first()?);
        params.not_before = at_second(CALENDAR_STARTS_S.checked_sub(A_DAY_S)?)?;
        params.not_after = at_second(CALENDAR_STARTS_S.checked_add(GOOD_FOR_S)?)?;
        params.serial_number = Some(SerialNumber::from(3_u64));
        let issuer = Issuer::from_params(&signer.params, &signer.key);
        let certificate = params.signed_by(&key, &issuer).ok()?.der().clone();
        Some((certificate, secret))
    }

    /// A certificate for `name`, as `shown` says, with its key.
    fn certificate_for(&self, name: &str, shown: &(Shown, u64)) -> Option<Arc<CertifiedKey>> {
        let (shown, at_ms) = shown;
        let signer = match shown {
            Shown::Untrusted => self.stranger.as_ref()?,
            Shown::Good | Shown::Expired | Shown::OtherName(_) => self.trusted.as_ref()?,
        };
        let named = match shown {
            Shown::OtherName(other) => other.clone(),
            Shown::Good | Shown::Untrusted | Shown::Expired => name.to_owned(),
        };
        let ends_s = match shown {
            Shown::Expired => {
                let at_s = i64::try_from(at_ms / 1_000).ok()?;
                CALENDAR_STARTS_S.checked_add(at_s)?.checked_sub(1)?
            }
            Shown::Good | Shown::Untrusted | Shown::OtherName(_) => CALENDAR_STARTS_S.checked_add(GOOD_FOR_S)?,
        };
        let secret = self.draws.key();
        let key = ed25519_key(secret)?;
        let mut params = CertificateParams::new(vec![named.clone()]).ok()?;
        params.distinguished_name.push(DnType::CommonName, named);
        params.not_before = at_second(CALENDAR_STARTS_S.checked_sub(A_DAY_S)?)?;
        params.not_after = at_second(ends_s)?;
        params.serial_number = Some(SerialNumber::from(2_u64));
        let issuer = Issuer::from_params(&signer.params, &signer.key);
        let certificate = params.signed_by(&key, &issuer).ok()?.der().clone();
        let signing = self
            .crypto
            .key_provider
            .load_private_key(PrivateKeyDer::Pkcs8(pkcs8_of(secret)))
            .ok()?;
        Some(Arc::new(CertifiedKey::new(vec![certificate], signing)))
    }
}

/// An Ed25519 key from its 32 bytes, as rcgen signs with it.
fn ed25519_key(secret: [u8; 32]) -> Option<KeyPair> {
    KeyPair::from_pkcs8_der_and_sign_algo(&pkcs8_of(secret), &PKCS_ED25519).ok()
}

fn pkcs8_of(secret: [u8; 32]) -> PrivatePkcs8KeyDer<'static> {
    let mut der = ED25519_PKCS8.to_vec();
    der.extend_from_slice(&secret);
    PrivatePkcs8KeyDer::from(der)
}

fn at_second(unix_s: i64) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::from_unix_timestamp(unix_s).ok()
}

/// What a peer shows each handshake: a certificate for the name the client asked for, or for the address it
/// reached if it asked for none, as a scenario said. It keeps the name asked for, which is what the peer heard.
#[derive(Debug)]
struct Shows {
    tls: Arc<Tls>,
    shown: (Shown, u64),
    reached: IpAddr,
    asked: Mutex<Option<String>>,
}

impl ResolvesServerCert for Shows {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let asked = hello.server_name().map(str::to_owned);
        let name = asked.clone().unwrap_or_else(|| self.reached.to_string());
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = asked;
        self.tls.certificate_for(&name, &self.shown)
    }
}

impl std::fmt::Debug for Tls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tls")
    }
}

/// A peer's side of one TLS connection: rustls's own server, through its unbuffered API, as a TLS server is.
struct Far {
    session: UnbufferedServerConnection,
    shows: Arc<Shows>,
    /// What came from the client and rustls has not read.
    incoming: Vec<u8>,
    finished: bool,
}

impl Far {
    fn serving(tls: &Arc<Tls>, shown: &(Shown, u64), reached: SocketAddr) -> Option<Self> {
        let shows = Arc::new(Shows {
            tls: tls.clone(),
            shown: shown.clone(),
            reached: reached.ip(),
            asked: Mutex::new(None),
        });
        let mut config = ServerConfig::builder_with_details(tls.crypto.clone(), Arc::new(Calendar(tls.draws.clone())))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .ok()?
            .with_no_client_auth()
            .with_cert_resolver(shows.clone());
        config.send_tls13_tickets = 0;
        config.session_storage = Arc::new(NoServerSessionStorage {});
        let session = UnbufferedServerConnection::new(Arc::new(config)).ok()?;
        Some(Self {
            session,
            shows,
            incoming: vec![],
            finished: false,
        })
    }

    fn finished(&self) -> bool {
        self.finished
    }

    fn name(&self) -> Option<String> {
        self.shows.asked.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// rustls reads what came: what it writes back goes on the wire, and what it opens is the request's.
    fn read(&mut self, wire: &mut Vec<u8>, plain: &mut Vec<u8>) -> Result<(), rustls::Error> {
        loop {
            let status = self.session.process_tls_records(&mut self.incoming);
            let discard = status.discard;
            let goes_on = match status.state {
                Err(error) => Err(error),
                Ok(ConnectionState::ReadTraffic(mut traffic)) => {
                    while let Some(Ok(record)) = traffic.next_record() {
                        plain.extend_from_slice(record.payload);
                    }
                    Ok(true)
                }
                Ok(ConnectionState::EncodeTlsData(mut encoding)) => {
                    let wrote = written(wire, |room| match encoding.encode(room) {
                        Ok(count) => Ok(count),
                        Err(EncodeError::InsufficientSize(InsufficientSizeError { required_size })) => {
                            Err(Some(required_size))
                        }
                        Err(EncodeError::AlreadyEncoded) => Err(None),
                    });
                    Ok(wrote)
                }
                Ok(ConnectionState::TransmitTlsData(sending)) => {
                    sending.done();
                    Ok(true)
                }
                Ok(ConnectionState::WriteTraffic(_)) => {
                    self.finished = true;
                    Ok(false)
                }
                Ok(ConnectionState::ReadEarlyData(mut early)) => {
                    while let Some(Ok(record)) = early.next_record() {
                        plain.extend_from_slice(record.payload);
                    }
                    Ok(true)
                }
                Ok(_) => Ok(false),
            };
            let rest = self.incoming.split_off(discard.min(self.incoming.len()));
            self.incoming = rest;
            if !goes_on? {
                return Ok(());
            }
        }
    }

    /// An answer, sealed, and then TLS's own word that nothing more comes, onto the wire.
    fn seal(&mut self, plain: &[u8], wire: &mut Vec<u8>) -> Result<(), ()> {
        let status = self.session.process_tls_records(&mut self.incoming);
        let discard = status.discard;
        let sealed = match status.state {
            Ok(ConnectionState::WriteTraffic(mut traffic)) => {
                written(wire, |room| traffic.encrypt(plain, room).map_err(too_small))
                    && written(wire, |room| traffic.queue_close_notify(room).map_err(too_small))
            }
            Ok(_) | Err(_) => false,
        };
        let rest = self.incoming.split_off(discard.min(self.incoming.len()));
        self.incoming = rest;
        if sealed { Ok(()) } else { Err(()) }
    }
}

fn too_small(error: EncryptError) -> Option<usize> {
    match error {
        EncryptError::InsufficientSize(InsufficientSizeError { required_size }) => Some(required_size),
        EncryptError::EncryptExhausted => None,
    }
}

/// What `write` writes onto the end of `wire`, given as much room as it says it needs. Says whether it wrote.
fn written(wire: &mut Vec<u8>, mut write: impl FnMut(&mut [u8]) -> Result<usize, Option<usize>>) -> bool {
    let needed = match write(&mut []) {
        Ok(_) => return true,
        Err(Some(needed)) => needed,
        Err(None) => return false,
    };
    let at = wire.len();
    wire.resize(at.saturating_add(needed), 0);
    match write(wire.get_mut(at..).unwrap_or_default()) {
        Ok(count) => {
            wire.truncate(at.saturating_add(count));
            true
        }
        Err(_) => {
            wire.truncate(at);
            false
        }
    }
}

impl Outside {
    /// A far side of this world that answers https to each of these names, as one server behind several hosts does,
    /// for a check that stands its own network between the kernel's client and the world: rustls's own server with a
    /// certificate for the names from this world's authority, under the world's seeded provider and the run's clock,
    /// TLS 1.3 alone, with no tickets and no session kept, as this world's own far sides serve.
    #[must_use]
    pub fn far_side(&self, names: &[&str]) -> Option<FarSide> {
        let (certificate, secret) = self.tls.leaf(names)?;
        let calendar = Arc::new(Calendar(self.tls.draws.clone()));
        let mut config = ServerConfig::builder_with_details(self.tls.crypto.clone(), calendar)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .ok()?
            .with_no_client_auth()
            .with_single_cert(vec![certificate], PrivateKeyDer::Pkcs8(pkcs8_of(secret)))
            .ok()?;
        config.send_tls13_tickets = 0;
        config.session_storage = Arc::new(NoServerSessionStorage {});
        Some(FarSide(Arc::new(config)))
    }
}

/// What [`Outside::far_side`] gives: one far side's TLS, each connection a [`FarConnection`] of its own.
pub struct FarSide(Arc<ServerConfig>);

impl FarSide {
    /// The far side's TLS for one new connection.
    #[must_use]
    pub fn connection(&self) -> Option<FarConnection> {
        let session = UnbufferedServerConnection::new(Arc::clone(&self.0)).ok()?;
        Some(FarConnection {
            session,
            incoming: vec![],
        })
    }
}

/// One connection's TLS at a [`FarSide`]: rustls's server over the bytes the check's network moves.
pub struct FarConnection {
    session: UnbufferedServerConnection,
    /// What came from the client and rustls has not read.
    incoming: Vec<u8>,
}

/// Why a far side's TLS can't go on: rustls refused what came, a record did not open, or it could not write.
#[derive(Debug)]
pub struct FarRefused;

impl FarConnection {
    /// What came from the client: what rustls opens goes on the end of `plain`, and what it writes back now, as a
    /// handshake's, on the end of `wire`.
    pub fn came(&mut self, raw: &[u8], plain: &mut Vec<u8>, wire: &mut Vec<u8>) -> Result<(), FarRefused> {
        self.incoming.extend_from_slice(raw);
        loop {
            let status = self.session.process_tls_records(&mut self.incoming);
            let discard = status.discard;
            let goes_on = match status.state {
                Err(_) => Err(FarRefused),
                Ok(ConnectionState::ReadTraffic(mut traffic)) => {
                    let mut opened = Ok(true);
                    while let Some(record) = traffic.next_record() {
                        match record {
                            Ok(record) => plain.extend_from_slice(record.payload),
                            Err(_) => {
                                opened = Err(FarRefused);
                                break;
                            }
                        }
                    }
                    opened
                }
                Ok(ConnectionState::EncodeTlsData(mut encoding)) => {
                    let wrote = written(wire, |room| match encoding.encode(room) {
                        Ok(count) => Ok(count),
                        Err(EncodeError::InsufficientSize(InsufficientSizeError { required_size })) => {
                            Err(Some(required_size))
                        }
                        Err(EncodeError::AlreadyEncoded) => Err(None),
                    });
                    if wrote { Ok(true) } else { Err(FarRefused) }
                }
                Ok(ConnectionState::TransmitTlsData(sending)) => {
                    sending.done();
                    Ok(true)
                }
                Ok(ConnectionState::BlockedHandshake | ConnectionState::WriteTraffic(_)) => Ok(false),
                Ok(_) => Err(FarRefused),
            };
            let rest = self.incoming.split_off(discard.min(self.incoming.len()));
            self.incoming = rest;
            if !goes_on? {
                return Ok(());
            }
        }
    }

    /// The answer, sealed, and then TLS's own word that nothing more comes, on the end of `wire`.
    pub fn last(&mut self, answer: &[u8], wire: &mut Vec<u8>) -> Result<(), FarRefused> {
        let status = self.session.process_tls_records(&mut []);
        let Ok(ConnectionState::WriteTraffic(mut traffic)) = status.state else {
            return Err(FarRefused);
        };
        let sealed = written(wire, |room| traffic.encrypt(answer, room).map_err(too_small))
            && written(wire, |room| traffic.queue_close_notify(room).map_err(too_small));
        if sealed { Ok(()) } else { Err(FarRefused) }
    }
}

impl World for Outside {
    fn crypto(&self) -> Arc<CryptoProvider> {
        self.tls.crypto.clone()
    }

    fn calendar(&self) -> Arc<dyn TimeProvider> {
        Arc::new(Calendar(self.tls.draws.clone()))
    }

    fn authorities(&self) -> RootCertStore {
        let mut trusted = RootCertStore::empty();
        if let Some(authority) = &self.tls.trusted {
            let _ = trusted.add(authority.certificate.clone());
        }
        trusted
    }
}
