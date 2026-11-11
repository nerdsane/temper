//! What a node's shell does with one request it has read whole, as `temper-serve` runs it: the API's turns, each ask of
//! an actor through the node's door, each verdict admission wrote, until the API has its answer. A scenario that answers
//! a request runs this too, on a simulated node, so a node's shell is one piece of code. Nothing here does I/O: the node
//! it runs on does ([`ShellsNode`]).
//!
//! An ask waits first for as long as the API says. A move's end is told to whoever runs the node. A reply to a platform
//! move is read as no reply until what that move changed outside every actor has been carried out, so a carry-out that
//! fails reads as an ask that may have run, and the same request again carries it out again. Each ask is asked once: the
//! API, and the caller past it, decide what comes of an ask that ended without a reply.

use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::asks::Asks;
use temper_kernel::control::ControlRequest;
use temper_kernel::outcome::CallEnded;
use temper_kernel::platform::PlatformRequest;
use temper_kernel::seal::Nonce;

use crate::{Admitting, Api, ApiAnswer, ApiRequest, Turn};

/// How an ask of an actor through a node's door ended, as its shell hears it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskEnded {
    /// The handler's reply passed the ownership check and came back.
    Replied(Vec<u8>),
    /// The handler failed, and the actor is as it was.
    HandlerFailed,
    /// No handler ran.
    NeverRan,
    /// The runtime blocked the reply or lost sight of it, so a handler may have run.
    MayHaveRun,
}

impl AskEnded {
    /// The same, in the terms the kernel reads.
    #[must_use]
    pub const fn ended(&self) -> CallEnded<'_> {
        match self {
            Self::Replied(reply) => CallEnded::Replied(reply.as_slice()),
            Self::HandlerFailed => CallEnded::HandlerFailed,
            Self::NeverRan => CallEnded::NeverRan,
            Self::MayHaveRun => CallEnded::MayHaveRun,
        }
    }
}

/// What a node's shell meets of its node while it answers one request.
pub trait ShellsNode {
    /// The node's wall clock, in milliseconds.
    fn now_ms(&self) -> u64;
    /// Waits this many milliseconds on the node's clock.
    fn wait_ms(&self, ms: u64);
    /// Asks this actor this, through the node's door.
    fn ask(&self, actor: &str, body: &[u8]) -> AskEnded;
    /// Whether what the platform move asked of this log, which replied this, changed outside every actor has been
    /// carried out, for a request that holds this value (S-DOOR-03, S-LOG-04). An ask that is no platform move's has
    /// nothing to carry out.
    fn carried_out(&self, log: &str, asked: &[u8], reply: &[u8], value: &[u8]) -> bool;
    /// What admission wrote of the bundle this asks to admit: the verdict that lets it load if there is one, and else
    /// the last, or none.
    fn verdict_for(&self, asked: &Admitting) -> Option<VerdictRecord>;
    /// How a move of this actor ended, for whoever runs the node.
    fn heard_a_move(&self, actor: &str, ended: CallEnded<'_>);
}

/// What this request comes to, on this node, with this nonce its own.
pub fn answer(api: &Api, node: &impl ShellsNode, request: &ApiRequest, nonce: &Nonce) -> ApiAnswer {
    let mut turn = api.begin(request, node.now_ms(), nonce);
    loop {
        match turn {
            Turn::Done(answer) => return answer,
            Turn::Ask(asking) => {
                if asking.wait_ms > 0 {
                    node.wait_ms(asking.wait_ms);
                }
                let asked = node.ask(&asking.actor, &asking.body);
                let ended = asked.ended();
                if is_of_a_move(&asking.body) {
                    node.heard_a_move(&asking.actor, ended);
                }
                let carried = ended
                    .reply()
                    .is_none_or(|reply| node.carried_out(&asking.actor, &asking.body, reply, &request.body));
                let ended = if carried { ended } else { CallEnded::MayHaveRun };
                turn = api.heard(asking, ended, node.now_ms());
            }
            Turn::Admit(asked) => {
                let verdict = node.verdict_for(&asked);
                turn = api.admitted(asked, verdict.as_ref(), node.now_ms());
            }
        }
    }
}

/// Whether this ask is of a move's: one that may change its record, as the kernel reads what a request asks
/// ([`Asks::of`]), and no platform log's or control actor's.
#[must_use]
pub fn is_of_a_move(body: &[u8]) -> bool {
    Asks::of(body) != Asks::Nothing
        && PlatformRequest::from_bytes(body).is_err()
        && ControlRequest::from_bytes(body).is_err()
}
