//! A node's request handler as a run gives it I/O. The request handler a request goes through is production's (`temper_host::intercept`), the one
//! serve's shell runs; here each thing it waits on is something the run does for it under the seed's schedule: a listing
//! of an actor's files, an ask of the node's own, or the caller's request handed on to its actor. Nothing here decides.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use temper_api::shell::AskEnded;
use temper_host::node_io::{Going, InterceptIo, NodeIo};
use temper_host::told::WakeTimes;
use temper_ir::views::{Shown, View};

/// What the request handler waits on now, for the run to do.
pub(crate) enum Wants {
    /// A listing of this actor's files, read-only.
    Listing(String),
    /// The node's own ask of this actor.
    Ask(String, Vec<u8>),
    /// The caller's request, handed on to its actor: the request is the actor's from here.
    HandOn,
}

/// What the request handler and the run share: what the node's clocks and board read when the request handler was last polled, what it wants
/// next, and what the run has answered it.
#[derive(Default)]
struct Desk {
    wall_ms: u64,
    mono_ms: u64,
    board: BTreeMap<Vec<u8>, Vec<u8>>,
    wants: Option<Wants>,
    listed: Option<Option<bool>>,
    replied: Option<Option<Vec<u8>>>,
    said: String,
    /// Each span the request handler told, in the order it told them, which serve's node writes to its collector's file.
    told: Vec<String>,
    /// When the request handler took the ask, on the node's wall clock: what it first read of it.
    took_ms: Option<u64>,
    /// Whether the node's life had seen a file of the actor asked when the request handler took the ask.
    knows_files: bool,
    /// The rows the ingress told the node's turns at its pointers, for the run to put on its board.
    puts: Vec<(Vec<u8>, Vec<u8>)>,
}

/// One request's request handler I/O on one node.
#[derive(Clone, Default)]
pub(crate) struct CallIo {
    desk: Arc<Mutex<Desk>>,
}

impl CallIo {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The node as it is now, before the request handler is polled: its clocks and its board, which the request handler reads as a production
    /// node's reads its own.
    pub(crate) fn now(&self, (wall_ms, mono_ms): (u64, u64), board: Vec<(Vec<u8>, Vec<u8>)>) {
        let mut desk = self.desk();
        (desk.wall_ms, desk.mono_ms) = (wall_ms, mono_ms);
        desk.board = board.into_iter().collect();
    }

    /// What the request handler waits on, once: the run does it.
    pub(crate) fn wants(&self) -> Option<Wants> {
        self.desk().wants.take()
    }

    /// The node's life has seen a file of the actor this asks, or not, as production's `Node::knows_files` reads it.
    pub(crate) fn knows_files_of_it(&self, knows: bool) {
        self.desk().knows_files = knows;
    }

    pub(crate) fn listed(&self, listed: Option<bool>) {
        self.desk().listed = Some(listed);
    }

    /// The node's own ask ended so: a reply, or `None` if no end was heard in its time.
    pub(crate) fn replied(&self, reply: Option<Vec<u8>>) {
        self.desk().replied = Some(reply);
    }

    /// The rows the ingress told the pointers since this was last asked, which the run puts on the node's board.
    pub(crate) fn puts(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        std::mem::take(&mut self.desk().puts)
    }

    /// What the ingress last said, for whoever runs the node.
    pub(crate) fn said(&self) -> String {
        self.desk().said.clone()
    }

    /// Each span the request handler told since this was last asked, and when it took the ask, if it read a clock.
    pub(crate) fn told(&self) -> (Vec<String>, Option<u64>) {
        let mut desk = self.desk();
        (std::mem::take(&mut desk.told), desk.took_ms)
    }

    /// Work that asks for `wants` when first polled, and ends with what `answer` takes off the desk once the run has
    /// answered.
    fn waiting<T: Send + 'static>(
        &self,
        mut wants: Option<Wants>,
        answer: impl Fn(&mut Desk) -> Option<T> + Send + 'static,
    ) -> Going<T> {
        let io = self.clone();
        Box::pin(std::future::poll_fn(move |_| {
            let mut desk = io.desk();
            if let Some(wanted) = wants.take() {
                desk.wants = Some(wanted);
                return Poll::Pending;
            }
            answer(&mut desk).map_or(Poll::Pending, Poll::Ready)
        }))
    }
}

impl NodeIo for CallIo {
    fn now_ms(&self) -> u64 {
        let mut desk = self.desk();
        let wall_ms = desk.wall_ms;
        desk.took_ms.get_or_insert(wall_ms);
        wall_ms
    }

    fn mono_ms(&self) -> u64 {
        self.desk().mono_ms
    }

    fn sleep(&self, ms: u64) -> Going<()> {
        let (io, mut until) = (self.clone(), None);
        Box::pin(std::future::poll_fn(move |_| {
            let mono_ms = io.desk().mono_ms;
            let until = *until.get_or_insert(mono_ms.saturating_add(ms));
            if mono_ms >= until {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }))
    }

    fn ask(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded> {
        self.waiting(Some(Wants::Ask(actor.to_owned(), body)), |desk| {
            desk.replied
                .take()
                .map(|reply| reply.map_or(AskEnded::MayHaveRun, AskEnded::Replied))
        })
    }

    /// Nothing here holds a thread, so work goes on where it is, under the seed's schedule.
    fn beside<T: Send + 'static>(&self, work: Going<T>) -> Going<T> {
        work
    }

    /// A call's request handler tells nothing of a node's own work, so a view kept here is the last, as the last thing said is; a
    /// span of a request's trace goes with the rest it told, as serve's goes to its collector's file and is said nowhere
    /// else.
    fn tell(&self, view: &View<'_>) {
        let traced = view
            .fields
            .iter()
            .any(|(label, shown)| *label == "trace_id" && matches!(shown, Shown::Trace(_)));
        let mut desk = self.desk();
        if traced {
            desk.told.push(view.to_string());
        } else {
            desk.said = view.to_string();
        }
    }
}

impl InterceptIo for CallIo {
    fn has_files(&self, actor: &str) -> Going<Option<bool>> {
        self.waiting(Some(Wants::Listing(actor.to_owned())), |desk| desk.listed.take())
    }

    fn knows_files(&self, _actor: &str) -> bool {
        self.desk().knows_files
    }

    fn board_get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.desk().board.get(key).cloned()
    }

    /// The run puts it on the node's board once the ingress is polled, as serve's ingress puts it there itself.
    fn tell_the_pointers(&self, row: (Vec<u8>, Vec<u8>)) {
        self.desk().puts.push(row);
    }

    /// The run takes the request from here, as its actor's: the ingress's work ends, and this never does. The run tells the
    /// ask's step once its call ends, as serve's ingress does once `Node::ask` returns.
    fn hand_on(&self, _actor: &str, _body: Vec<u8>) -> Going<AskEnded> {
        self.waiting(Some(Wants::HandOn), |_| None)
    }

    /// The run tells an ask's wake from its engine's outputs (`Sim::tell_an_ask_in_a_trace`), not the request handler.
    fn woke(&self, _actor: &str, _within: (u64, u64)) -> Option<WakeTimes> {
        None
    }
}
