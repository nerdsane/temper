//! The way in, at the I/O boundary: the listener a node runs, `temper_io::listen::take_connections`, over the
//! simulator's connections and scheduler, as [`crate::outside`] stands in the network under the kernel's one client.
//!
//! What stands in here is only what the operating system gives a listener: connections that come in, the bytes
//! their callers send, the time on a clock, and somewhere to run each connection's work. The listener's cap, its
//! deadlines, how it reads a request and what it writes back are the production code's. A caller is a scenario's:
//! it connects, sends what it likes or nothing, closes or doesn't, and reads what the listener wrote. A whole request
//! the listener read is handed to the scenario to answer, by whatever path it answers by, and the listener writes
//! that answer back.
//!
//! It resets a connection as an OS TCP stack does: a close with what the caller sent still unread, or a byte from the
//! caller after the close, resets it, and the caller loses what it hadn't yet read of what was written back.
//!
//! Its faults come from the seed: what a caller sent arrives in pieces of a size the seed picks.
//!
//! A caller the simulator runs without a connection, a scenario's own call or a workload's request, is held at its node
//! by the same rule a node's listener holds each whole request by, `temper_io::listen::held_for_its_node`, until its node
//! is ready or its deadline comes ([`HeldAtItsNode`]): what stands in is only that node's clock and a look at each turn.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use temper_io::listen::{
    Answer, Connection, Ended, Listener, Turns, Waiting, deadline_from, held_for_its_node, take_connections,
};
pub use temper_io::listen::{Held, Reading, Reads, Ready};
use temper_ir::limits::Milliseconds;
use temperd_dst::Schedule;

/// The most bytes of what a caller sent that arrive at once.
const LARGEST_PIECE: usize = 512;

/// Work under way on the ingress's scheduler.
type Work = Pin<Box<dyn Future<Output = ()> + Send>>;
/// The listener itself, under way.
type Listening = Pin<Box<dyn Future<Output = Result<(), Ended>> + Send>>;

/// What one caller's connection holds.
#[derive(Debug, Default)]
struct Call {
    /// Sent by the caller and not yet read by the listener.
    sent: VecDeque<u8>,
    caller_closed: bool,
    /// What the listener wrote back.
    heard: Vec<u8>,
    /// The listener will write nothing more.
    writing_finished: bool,
    listener_closed: bool,
    /// The connection was reset, and what the listener wrote back was lost.
    reset: bool,
}

impl Call {
    fn reset(&mut self) {
        self.reset = true;
        self.heard.clear();
    }
}

/// What the ingress holds, shared by the listener's side and the scenario's.
struct IngressState<R> {
    now_ms: u64,
    pieces: Schedule,
    to_accept: VecDeque<u64>,
    calls: BTreeMap<u64, Call>,
    running: Vec<Work>,
    asked: VecDeque<(u64, R)>,
    answers: BTreeMap<u64, Vec<u8>>,
    next_caller: u64,
    next_ask: u64,
    /// How many times anything here has changed, so a turn knows when nothing more can.
    changes: u64,
}

fn held<R>(state: &Mutex<IngressState<R>>) -> MutexGuard<'_, IngressState<R>> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A listener of a node's, and the callers that reach it.
pub struct Ingress<R> {
    state: Arc<Mutex<IngressState<R>>>,
    listening: Option<Listening>,
    /// Why the listener stopped, if it has.
    pub stopped: Option<Ended>,
}

impl<R: Send + 'static> Ingress<R> {
    /// A listener that reads requests with `reading`, hands each whole one to the scenario to answer, and has a
    /// connection past its cap hear `busy`, as a node's program gives its listener each of these. Its node is ready
    /// from the start, as the scenario that answers stands in for all of what a node does.
    pub fn new(seed: u64, busy: Vec<u8>, reading: Reads<R>) -> Self {
        // Its node is ready from the start, so no request waits for it, and none hears that it is not.
        Self::listening(seed, (busy, Vec::new()), reading, Ready::already())
    }

    /// A listener as [`Self::new`] makes, whose node is not ready until the [`Ready`] that comes with it is opened, as a
    /// node's program opens its own once its start has ended. A whole request that has waited past its deadline hears
    /// `not_ready`, as a node's program gives its listener that too.
    pub fn before_ready(seed: u64, busy: Vec<u8>, not_ready: Vec<u8>, reading: Reads<R>) -> (Self, Ready) {
        let ready = Ready::not_yet();
        let ingress = Self::listening(seed, (busy, not_ready), reading, ready.clone());
        (ingress, ready)
    }

    fn listening(seed: u64, (busy, not_ready): (Vec<u8>, Vec<u8>), reading: Reads<R>, ready: Ready) -> Self {
        let state = Arc::new(Mutex::new(IngressState {
            now_ms: 0,
            pieces: Schedule::stream(seed, "ingress pieces"),
            to_accept: VecDeque::new(),
            calls: BTreeMap::new(),
            running: Vec::new(),
            asked: VecDeque::new(),
            answers: BTreeMap::new(),
            next_caller: 0,
            next_ask: 0,
            changes: 0,
        }));
        let listener = SimListener { state: state.clone() };
        let turns = SimTurns { state: state.clone() };
        let asks_of = state.clone();
        let answering = move |request| -> Answer {
            let ticket = {
                let mut state = held(&asks_of);
                let ticket = state.next_ask;
                state.next_ask = ticket.saturating_add(1);
                state.asked.push_back((ticket, request));
                state.changes = state.changes.saturating_add(1);
                ticket
            };
            Box::pin(Answered {
                state: asks_of.clone(),
                ticket,
            })
        };
        let listening = Box::pin(async move {
            let said = (Arc::new(busy), Arc::new(not_ready));
            take_connections(&listener, turns, said, reading, answering, ready).await
        });
        Self {
            state,
            listening: Some(listening),
            stopped: None,
        }
    }

    /// A new caller's connection, which the listener takes on its next turn.
    pub fn connect(&mut self) -> u64 {
        let mut state = held(&self.state);
        let caller = state.next_caller;
        state.next_caller = caller.saturating_add(1);
        state.calls.insert(caller, Call::default());
        state.to_accept.push_back(caller);
        state.changes = state.changes.saturating_add(1);
        caller
    }

    /// What this caller sends next. Sent to a connection the listener has closed, it resets it.
    pub fn send(&mut self, caller: u64, bytes: &[u8]) {
        let mut state = held(&self.state);
        if let Some(call) = state.calls.get_mut(&caller) {
            if call.listener_closed {
                if !bytes.is_empty() && !call.reset {
                    call.reset();
                }
            } else {
                call.sent.extend(bytes.iter().copied());
            }
        }
        state.changes = state.changes.saturating_add(1);
    }

    /// This caller closes its side.
    pub fn close(&mut self, caller: u64) {
        let mut state = held(&self.state);
        if let Some(call) = state.calls.get_mut(&caller) {
            call.caller_closed = true;
        }
        state.changes = state.changes.saturating_add(1);
    }

    /// Whether this caller's connection was reset.
    pub fn was_reset(&self, caller: u64) -> bool {
        held(&self.state).calls.get(&caller).is_some_and(|call| call.reset)
    }

    /// What the listener has written back to this caller, and whether it has closed the connection.
    pub fn heard(&self, caller: u64) -> (Vec<u8>, bool) {
        let state = held(&self.state);
        state
            .calls
            .get(&caller)
            .map_or((Vec::new(), false), |call| (call.heard.clone(), call.listener_closed))
    }

    /// Each whole request the listener has read and waits on an answer for, with the ticket to answer it by.
    pub fn asked(&mut self) -> Vec<(u64, R)> {
        held(&self.state).asked.drain(..).collect()
    }

    /// The answer to the request of this ticket, which the listener then writes back.
    pub fn answer(&mut self, ticket: u64, bytes: Vec<u8>) {
        let mut state = held(&self.state);
        state.answers.insert(ticket, bytes);
        state.changes = state.changes.saturating_add(1);
    }

    /// The time is now this, and the listener and every connection's work go as far as they can at it.
    pub fn turn(&mut self, now_ms: u64) {
        {
            let mut state = held(&self.state);
            if now_ms > state.now_ms {
                state.now_ms = now_ms;
                state.changes = state.changes.saturating_add(1);
            }
        }
        let mut context = Context::from_waker(Waker::noop());
        loop {
            let before = held(&self.state).changes;
            if let Some(listening) = self.listening.as_mut()
                && let Poll::Ready(ended) = listening.as_mut().poll(&mut context)
            {
                self.listening = None;
                self.stopped = ended.err();
            }
            let running = std::mem::take(&mut held(&self.state).running);
            let mut still = Vec::new();
            for mut work in running {
                if work.as_mut().poll(&mut context).is_pending() {
                    still.push(work);
                }
            }
            let mut state = held(&self.state);
            let spawned = std::mem::take(&mut state.running);
            state.running = still;
            state.running.extend(spawned);
            if state.changes == before {
                return;
            }
        }
    }
}

/// The ingress's listener: a connection comes in when a caller connects.
struct SimListener<R> {
    state: Arc<Mutex<IngressState<R>>>,
}

impl<R: Send + 'static> Listener for SimListener<R> {
    fn accept(&self) -> Waiting<'_, Box<dyn Connection>> {
        Box::pin(Accepting {
            state: self.state.clone(),
        })
    }
}

struct Accepting<R> {
    state: Arc<Mutex<IngressState<R>>>,
}

impl<R: Send + 'static> Future for Accepting<R> {
    type Output = Result<Box<dyn Connection>, Ended>;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = held(&self.state);
        let Some(caller) = state.to_accept.pop_front() else {
            return Poll::Pending;
        };
        state.changes = state.changes.saturating_add(1);
        let connection: Box<dyn Connection> = Box::new(SimConnection {
            state: self.state.clone(),
            caller,
        });
        Poll::Ready(Ok(connection))
    }
}

/// The listener's side of one caller's connection.
struct SimConnection<R> {
    state: Arc<Mutex<IngressState<R>>>,
    caller: u64,
}

impl<R: Send + 'static> Connection for SimConnection<R> {
    fn receive(&mut self, within: Milliseconds) -> Waiting<'_, Vec<u8>> {
        Box::pin(Receiving {
            state: self.state.clone(),
            caller: self.caller,
            within,
            until: None,
        })
    }

    fn send<'a>(&'a mut self, bytes: &'a [u8], _within: Milliseconds) -> Waiting<'a, ()> {
        let mut state = held(&self.state);
        state.changes = state.changes.saturating_add(1);
        let sent = match state.calls.get_mut(&self.caller) {
            Some(call) if !call.listener_closed && !call.writing_finished => {
                call.heard.extend_from_slice(bytes);
                Ok(())
            }
            _ => Err(Ended::Closed),
        };
        Box::pin(std::future::ready(sent))
    }

    fn finish_writing(&mut self) {
        let mut state = held(&self.state);
        if let Some(call) = state.calls.get_mut(&self.caller) {
            call.writing_finished = true;
        }
        state.changes = state.changes.saturating_add(1);
    }

    fn take_what_came(&mut self) -> Result<usize, Ended> {
        let mut state = held(&self.state);
        let taken = state.calls.get_mut(&self.caller).map_or(0, |call| {
            let taken = call.sent.len();
            call.sent.clear();
            taken
        });
        state.changes = state.changes.saturating_add(1);
        Ok(taken)
    }

    fn close(&mut self) {
        let mut state = held(&self.state);
        if let Some(call) = state.calls.get_mut(&self.caller) {
            if !call.sent.is_empty() && !call.reset {
                call.reset();
            }
            call.listener_closed = true;
        }
        state.changes = state.changes.saturating_add(1);
    }
}

/// A read of what a caller sent: a piece of it as soon as there is any, nothing once it has closed, or a deadline met.
struct Receiving<R> {
    state: Arc<Mutex<IngressState<R>>>,
    caller: u64,
    within: Milliseconds,
    until: Option<u64>,
}

impl<R> Future for Receiving<R> {
    type Output = Result<Vec<u8>, Ended>;

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        let shared = self.state.clone();
        let mut state = held(&shared);
        let now = state.now_ms;
        let within = self.within.0;
        let until = *self.until.get_or_insert(now.saturating_add(within));
        let Some((waiting, caller_closed)) = state
            .calls
            .get(&self.caller)
            .map(|call| (call.sent.len(), call.caller_closed))
        else {
            return Poll::Ready(Err(Ended::Closed));
        };
        if waiting > 0 {
            let piece = state.pieces.choose(LARGEST_PIECE).saturating_add(1).min(waiting);
            let taken: Vec<u8> = state
                .calls
                .get_mut(&self.caller)
                .map(|call| call.sent.drain(..piece).collect())
                .unwrap_or_default();
            state.changes = state.changes.saturating_add(1);
            return Poll::Ready(Ok(taken));
        }
        if caller_closed {
            return Poll::Ready(Ok(Vec::new()));
        }
        if now >= until {
            return Poll::Ready(Err(Ended::TimedOut));
        }
        Poll::Pending
    }
}

/// The ingress's scheduler and clock: a connection's work runs on its turns, and its time is the run's.
struct SimTurns<R> {
    state: Arc<Mutex<IngressState<R>>>,
}

/// Each connection's work holds its own, on the one listener.
impl<R> Clone for SimTurns<R> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
        }
    }
}

impl<R: Send + 'static> Turns for SimTurns<R> {
    fn now_ms(&self) -> u64 {
        held(&self.state).now_ms
    }

    fn spawn(&self, work: Work) -> bool {
        let mut state = held(&self.state);
        state.running.push(work);
        state.changes = state.changes.saturating_add(1);
        true
    }

    /// Looked at on each of the ingress's turns, which look at all its work again at its time.
    fn until_ready<'a>(&'a self, ready: &'a Ready, until_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(std::future::poll_fn(move |_| {
            if ready.is_open() || held(&self.state).now_ms >= until_ms {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }))
    }
}

/// An answer the scenario gives a request's ticket, once it has.
struct Answered<R> {
    state: Arc<Mutex<IngressState<R>>>,
    ticket: u64,
}

impl<R> Future for Answered<R> {
    type Output = Vec<u8>;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = held(&self.state);
        match state.answers.remove(&self.ticket) {
            Some(answer) => {
                state.changes = state.changes.saturating_add(1);
                Poll::Ready(answer)
            }
            None => Poll::Pending,
        }
    }
}

/// A node's clock, for a caller the simulator runs without a connection, held at that node: the time on the node's
/// monotonic clock, told it before each look, and a wait looked at again each time. It runs no connection's work.
#[derive(Debug, Default)]
struct NodeTurns {
    now_ms: AtomicU64,
}

impl Turns for NodeTurns {
    fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::Relaxed)
    }

    /// No connection's work runs here: the caller is the simulator's own.
    fn spawn(&self, _work: Work) -> bool {
        false
    }

    /// Looked at each time the run looks at the caller it holds, at the node's time then.
    fn until_ready<'a>(&'a self, ready: &'a Ready, until_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(std::future::poll_fn(move |_| {
            if ready.is_open() || self.now_ms() >= until_ms {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }))
    }
}

/// A caller's whole request held at its node until that node is ready or the request's deadline comes, by the rule a
/// node's listener holds each it reads by (`temper_io::listen::held_for_its_node`, S-CLUSTER-03), on its node's clock.
pub(crate) struct HeldAtItsNode {
    turns: Arc<NodeTurns>,
    holding: Pin<Box<dyn Future<Output = Held> + Send>>,
    until_ms: u64,
}

impl std::fmt::Debug for HeldAtItsNode {
    /// When it is held until, as what it holds is a future.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeldAtItsNode")
            .field("until_ms", &self.until_ms)
            .finish_non_exhaustive()
    }
}

impl HeldAtItsNode {
    /// A whole request that came at this time on its node's clock, to a node that is ready once this is.
    pub(crate) fn from(now_ms: u64, ready: Ready) -> Self {
        let turns = Arc::new(NodeTurns {
            now_ms: AtomicU64::new(now_ms),
        });
        let until_ms = deadline_from(now_ms);
        let on = turns.clone();
        let holding = Box::pin(async move { held_for_its_node(on.as_ref(), &ready, until_ms).await });
        Self {
            turns,
            holding,
            until_ms,
        }
    }

    /// How it stands at this time on its node's clock: how its hold ended, or `None` while it is held.
    pub(crate) fn look(&mut self, now_ms: u64) -> Option<Held> {
        self.turns.now_ms.store(now_ms, Ordering::Relaxed);
        match self.holding.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(held) => Some(held),
            Poll::Pending => None,
        }
    }

    /// When on its node's clock its hold ends if its node is not ready by then.
    pub(crate) const fn until_ms(&self) -> u64 {
        self.until_ms
    }
}
