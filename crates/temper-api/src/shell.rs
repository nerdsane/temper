use core::future::Future;

use temper_ir::kinds::integration::VerifierKind;
use temper_ir::values::Name;
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{Load, decide_load};
use temper_kernel::asks::Asks;
use temper_kernel::control::ControlRequest;
use temper_kernel::keys::{KeyId, VaultKey};
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::platform::{PlatformAction, PlatformReply, PlatformRequest, changes_in_commit, commit_ask};
use temper_kernel::seal::Nonce;
use temper_kernel::status::NodeReport;

use crate::refusal::unavailable;
use crate::{Admitting, Api, ApiAnswer, ApiRequest, Asking, NodeAsk, NodeHeard, Turn};

/// What the node is asked of one delivery: whether, under the app's own vault key at this handle and version, it
/// carries the signature (or the token) its route's verifier names. The key's value never leaves the node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookCheck {
    pub kind: VerifierKind,
    pub handle: Name,
    pub body: Vec<u8>,
    pub carried: Vec<u8>,
    pub signed_time: Option<Vec<u8>>,
}

impl HookCheck {
    /// The vault key this check reads: the route's key handle in this app, the app of the control actor that asked,
    /// which the caller reads of that actor's name through the scope parser (`mint_running`, which only the request handler's callers name).
    #[must_use]
    pub fn key(&self, app: &KeyId) -> Option<VaultKey> {
        VaultKey::of_app(app, self.handle.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskEnded {
    Replied(Vec<u8>),
    HandlerFailed,
    NeverRan,
    MayHaveRun,
}

impl AskEnded {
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

/// What the shell meets of its node while it answers one request. The ones that wait are futures, so a node that serves
/// many requests at once can hold many shells in flight, each awaiting its own asks, as serve's threads do: serve's
/// futures are ready as they are made, since its node blocks where it asks.
pub trait ShellsNode {
    fn now_ms(&self) -> u64;
    fn nonce(&self) -> Nonce;
    fn wait_ms(&self, ms: u64) -> impl Future<Output = ()>;
    fn ask(&self, actor: &str, body: &[u8]) -> impl Future<Output = AskEnded>;
    fn ask_the_log(&self, log: &str, body: &[u8]) -> impl Future<Output = AskEnded>;
    fn keeps_a_vault(&self) -> bool;
    fn carry_out(&self, change: Journaled, value: &[u8]) -> impl Future<Output = bool>;
    /// Puts a file's bytes on the store under this name, through the node's one store client, the vault's: whether they
    /// are there (S-READ-08).
    fn store_file(&self, object: &str, bytes: &[u8]) -> impl Future<Output = bool>;
    /// What the store holds under this file's name, through that client: none if the store could not be read.
    fn file(&self, object: &str) -> impl Future<Output = Option<Option<Vec<u8>>>>;
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>>;
    fn heard_no_verdict(&self, asked: &Admitting, hash: &str);
    fn heard_a_move(&self, actor: &str, ended: CallEnded<'_>);
    /// What this node alone says of these apps' actors it holds: a status read's `adopted_through` and `nodes` are of
    /// these reports, so of the answering node, never the whole cluster's.
    fn reports(&self, apps: &[String]) -> Option<Vec<NodeReport>>;
    /// Holds until something the node hears may have moved what this wait reads, or until the longest a wait is held.
    /// For each app a status wait reads (`Asking::status_waits_on`), by the prefix of its actors' names, the node asks
    /// its control actor once for what to adopt, as its own pointer turn asks (`temper_host::pointers::wanted_by_a_wait`),
    /// so a deploy adopted only where that actor runs moves what the wait reads here too (decision 221).
    fn hold_until(&self, apps: &[String], moved: &dyn Fn(&NodeHeard<'_>) -> bool) -> impl Future<Output = ()>;
    /// The reply this life of the node kept to this ask of this actor, from its `NodeClaims` (`temper_kernel::caller`),
    /// which says what may be answered so, under the node's own window: `claim` if it is the request handler's first ask
    /// (`Asking::asks_whose_issuer`). A new life keeps nothing.
    fn kept(&self, actor: &str, body: &[u8], claim: bool) -> Option<Vec<u8>>;
    /// This reply was heard to this ask of this actor, sent at `asked_ms` on the node's monotonic clock, for this life of
    /// the node's `NodeClaims` to keep, its window counted from that send, or to end what it kept, as it says.
    fn heard_reply(&self, actor: &str, body: &[u8], reply: &[u8], asked: (bool, u64));
    /// This node's monotonic clock now, read as an ask is sent: what it keeps of the answer counts in its window from
    /// then (decision 200, and decision 210, that the window counts from the ask, so no answer is more than 10 s
    /// stale however long it took).
    fn mono_ms(&self) -> u64;
    /// Whether a delivery to an inbound route carries what the app's own vault key under the check's handle, at this
    /// version, signs, or the key itself for a shared token (S-DOOR-05), the app named by its control actor. The key is
    /// read as a call's is, at exactly that version with no fallback (S-DOOR-03), and never leaves the node: `false` is
    /// a delivery that does not verify, or a key that holds no value that opens; `None` is a vault that could not be read
    /// now, or a node that keeps none.
    fn verifies(&self, control: &str, version: u64, check: &HookCheck) -> impl Future<Output = Option<bool>>;
    /// Runs the simulation program on this request, in a process apart from every serving process (S-READ-10, C-15),
    /// as serve's shell runs `temper-sim-app simulate` with the request on its standard input: what it answered, or none
    /// if it did not end, for no free slot, a run past its time or a crash, which the route answers as unavailable.
    fn simulate(&self, request: &[u8]) -> impl Future<Output = Option<Vec<u8>>>;
}

pub async fn answer(api: &Api, node: &impl ShellsNode, request: &ApiRequest) -> ApiAnswer {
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
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Verify) => {
                let said = match asking.hook_check() {
                    Some((control, version, check)) => node.verifies(&control, version, check).await,
                    None => None,
                };
                turn = api.hook_checked(asking, said);
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Simulate) => {
                let answered = node.simulate(&asking.body).await;
                turn = api.simulated(asking, answered);
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Change) => {
                node.hold_until(asking.status_waits_on(), &|heard| asking.moved_by(heard))
                    .await;
                turn = api.changed_under(asking, node.now_ms(), &node.nonce());
            }
            Turn::Ask(asking) => {
                if asking.wait_ms > 0 {
                    node.wait_ms(asking.wait_ms).await;
                }
                let asked = asked_or_kept(node, &asking).await;
                let ended = asked.ended();
                if is_of_a_move(&asking.body) {
                    node.heard_a_move(&asking.actor, ended);
                }
                let carried = match ended.reply() {
                    None => true,
                    Some(reply) => carried_out(node, &asking.actor, &asking.body, reply, &request.body).await,
                };
                let ended = if carried { ended } else { CallEnded::MayHaveRun };
                turn = api.heard(asking, ended, node.now_ms());
            }
            Turn::Admit(asked) => {
                let verdict = verdict_for(node, &asked);
                turn = api.admitted(asked, verdict.as_ref(), node.now_ms());
            }
            Turn::Store(storing) => {
                let stored = node.store_file(&storing.object, &storing.bytes).await;
                turn = api.stored(storing, stored, node.now_ms());
            }
            Turn::Fetch(fetching) => {
                let got = node.file(&fetching.object).await;
                turn = api.fetched(fetching, got);
            }
        }
    }
}

/// What this ask came to: the reply this life of the node kept to it, if it kept one, or else what the ask of its actor
/// ended with, whose reply goes to what the node keeps (DST-FINDINGS 202: every request asked the cluster's log and its
/// tenant's log first, so a fault on either's holder failed them all).
async fn asked_or_kept(node: &impl ShellsNode, asking: &Asking) -> AskEnded {
    if let Some(reply) = node.kept(&asking.actor, &asking.body, asking.asks_whose_issuer()) {
        return AskEnded::Replied(reply);
    }
    let asked_ms = node.mono_ms();
    let asked = node.ask(&asking.actor, &asking.body).await;
    if let AskEnded::Replied(reply) = &asked {
        let claim = asking.asks_whose_issuer();
        node.heard_reply(&asking.actor, &asking.body, reply, (claim, asked_ms));
    }
    asked
}

#[must_use]
pub fn is_of_a_move(body: &[u8]) -> bool {
    Asks::of(body) != Asks::Nothing
        && PlatformRequest::from_bytes(body).is_err()
        && ControlRequest::from_bytes(body).is_err()
}

pub async fn carried_out(node: &impl ShellsNode, log: &str, asked: &[u8], reply: &[u8], value: &[u8]) -> bool {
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
    let commit = node.ask_the_log(log, &ask).await;
    let Some(changes) = commit.ended().reply().and_then(changes_in_commit) else {
        return false;
    };
    for change in changes {
        if !node.carry_out(change, value).await {
            return false;
        }
    }
    true
}

fn may_seal(asked: &[u8]) -> bool {
    PlatformRequest::from_bytes(asked).is_ok_and(|request| request.action == PlatformAction::WriteVaultKey)
}

pub fn verdict_for(node: &impl ShellsNode, asked: &Admitting) -> Option<VerdictRecord> {
    let hash = temper_ir::hash::bundle_hash(&asked.bundle);
    let records = node.verdicts_of(asked, &hash)?;
    if records.is_empty() {
        node.heard_no_verdict(asked, &hash);
    }
    verdict_among(&hash, records)
}

#[must_use]
pub fn verdict_among(hash: &str, records: Vec<VerdictRecord>) -> Option<VerdictRecord> {
    match decide_load(hash, &THIS_RELEASE, &records) {
        Load::Serve { under, .. } => records.into_iter().find(|record| record.key == under),
        Load::Refused => records.into_iter().last(),
    }
}
