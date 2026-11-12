//! What a node's shell does with one request it has read whole, as `temper-serve` runs it: the API's turns, each ask of
//! an actor through the node's door, each verdict admission wrote, until the API has its answer. A scenario that answers
//! a request on a simulated node can run this too, so that a node's shell is one piece of code. Nothing here does I/O:
//! the node it runs on does ([`ShellsNode`]), and decides nothing.
//!
//! An ask waits first for as long as the API says. A move's end is told to whoever runs the node. A reply to a platform
//! move is read as no reply until what that move changed outside every actor has been carried out ([`carried_out`]), so
//! a carry-out that fails reads as an ask that may have run, and the same request again carries it out again. Each ask
//! is asked once: the API, and the caller past it, decide what comes of an ask that ended without a reply. The verdict
//! an admission is told of is the one that lets its bundle load, if one does, and else the last ([`verdict_among`]).
//!
//! What a status asks of the node itself, rather than of an actor, the node answers (S-CLUSTER-07): what each node
//! says of itself, and a wait held until the node hears something that may have moved what the wait reads, which costs
//! nothing while nothing does (S-WORK-04).

use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{Load, decide_load};
use temper_kernel::asks::Asks;
use temper_kernel::control::ControlRequest;
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::platform::{PlatformAction, PlatformReply, PlatformRequest, changes_in_commit, commit_ask};
use temper_kernel::seal::Nonce;
use temper_kernel::status::NodeReport;

use crate::refusal::unavailable;
use crate::{Admitting, Api, ApiAnswer, ApiRequest, NodeAsk, NodeHeard, Turn};

/// How an ask of an actor through a node's door ended, as its shell hears it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskEnded {
    /// A reply came back: its handler's, past the ownership check, or the one the door gives an actor with no files.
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

/// What a node's shell meets of its node while it answers one request: its I/O, each as the node does it.
pub trait ShellsNode {
    /// The node's wall clock, in milliseconds.
    fn now_ms(&self) -> u64;
    /// What makes this request's nonce its own, drawn once for it.
    fn nonce(&self) -> Nonce;
    /// Waits this many milliseconds on the node's clock.
    fn wait_ms(&self, ms: u64);
    /// Asks this actor this, through the node's door.
    fn ask(&self, actor: &str, body: &[u8]) -> AskEnded;
    /// Asks this platform log this, as the node asks for its own work, past the door.
    fn ask_the_log(&self, log: &str, body: &[u8]) -> AskEnded;
    /// Whether the node keeps a vault, on the operator's store.
    fn keeps_a_vault(&self) -> bool;
    /// Carries this change out on the node's vault, with the value the request presented: whether it was.
    fn carry_out(&self, change: Journaled, value: &[u8]) -> bool;
    /// Every verdict admission wrote of the bundle this asks to admit, with this hash, or none if the node has no
    /// place to read them from or they don't read.
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>>;
    /// Says this, for whoever runs the node.
    fn say(&self, said: &str);
    /// How a move of this actor ended, for whoever runs the node.
    fn heard_a_move(&self, actor: &str, ended: CallEnded<'_>);
    /// What each node of the cluster says of itself now of these apps, by what each of their actors' names starts
    /// with, as this node can learn it (S-CLUSTER-07), or nothing if this node can't say what it is, such as which
    /// kernel commit it runs: a status is never told a node it doesn't know.
    fn reports(&self, apps: &[String]) -> Option<Vec<NodeReport>>;
    /// Holds a wait until this node hears something `moved` says may have moved what it reads, or until the longest it
    /// holds one, after which the wait reads again and, if nothing has moved, waits again.
    fn hold_until(&self, moved: &dyn Fn(&NodeHeard<'_>) -> bool);
}

/// What this request comes to, on this node.
pub fn answer(api: &Api, node: &impl ShellsNode, request: &ApiRequest) -> ApiAnswer {
    let mut turn = api.begin(request, node.now_ms(), &node.nonce());
    loop {
        match turn {
            Turn::Done(answer) => return answer,
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Reports) => {
                turn = match node.reports(&asking.status_apps()) {
                    Some(reports) => api.reported(asking, &reports, node.now_ms()),
                    None => Turn::Done(unavailable()),
                };
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Change) => {
                node.hold_until(&|heard| asking.moved_by(heard));
                turn = api.changed_under(asking, node.now_ms(), &node.nonce());
            }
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
                    .is_none_or(|reply| carried_out(node, &asking.actor, &asking.body, reply, &request.body));
                let ended = if carried { ended } else { CallEnded::MayHaveRun };
                turn = api.heard(asking, ended, node.now_ms());
            }
            Turn::Admit(asked) => {
                let verdict = verdict_for(node, &asked);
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

/// Whether what the platform move asked of this log, which replied this, changed outside every actor has been carried
/// out, for a request that holds this value (S-DOOR-03, S-LOG-04): the key table's keys, and the value its request holds
/// if it wrote a vault key. An ask that is no platform move's, or a move that applied nothing, has nothing to carry out.
/// A node with no vault has nowhere to put a vault key's value, so such a write is not carried out. Otherwise the log is
/// asked what that commit changed, and each change is carried out on the vault; anything that goes wrong is not.
pub fn carried_out(node: &impl ShellsNode, log: &str, asked: &[u8], reply: &[u8], value: &[u8]) -> bool {
    if PlatformRequest::from_bytes(asked).is_err() {
        return true;
    }
    let Ok(PlatformReply::Applied { position, .. }) = PlatformReply::from_bytes(reply) else {
        return true;
    };
    if !node.keeps_a_vault() {
        return !may_seal(asked);
    }
    let Ok(ask) = commit_ask(position) else {
        return false;
    };
    let Some(changes) = node.ask_the_log(log, &ask).ended().reply().and_then(changes_in_commit) else {
        return false;
    };
    changes.into_iter().all(|change| node.carry_out(change, value))
}

/// Whether this ask writes a vault key, whose value a node with no store has nowhere to put.
fn may_seal(asked: &[u8]) -> bool {
    PlatformRequest::from_bytes(asked).is_ok_and(|request| request.action == PlatformAction::WriteVaultKey)
}

/// What admission, a program of its own, wrote of the bundle this asks to admit: the verdict that lets it load if there
/// is one, and else the last. The shell writes none, so no record means none has run.
pub fn verdict_for(node: &impl ShellsNode, asked: &Admitting) -> Option<VerdictRecord> {
    let hash = temper_ir::hash::bundle_hash(&asked.bundle);
    let records = node.verdicts_of(asked, &hash)?;
    if records.is_empty() {
        node.say(&format!(
            "no verdict lets this node load {hash}, so it serves {} nothing",
            asked.store
        ));
    }
    verdict_among(&hash, records)
}

/// Of these verdicts on the bundle with this hash, the one that lets it load on this release, if one does, and else the
/// last.
#[must_use]
pub fn verdict_among(hash: &str, records: Vec<VerdictRecord>) -> Option<VerdictRecord> {
    match decide_load(hash, &THIS_RELEASE, &records) {
        Load::Serve { under, .. } => records.into_iter().find(|record| record.key == under),
        Load::Refused => records.into_iter().last(),
    }
}
