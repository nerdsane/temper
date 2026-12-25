use core::future::Future;

use temper_ir::hash::Sha256;
use temper_ir::limits::{Bytes, UPLOAD_STREAM_CHUNK};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Blob, Name, Text};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{Load, decide_load};
use temper_kernel::asks::Asks;
use temper_kernel::control::ControlRequest;
use temper_kernel::keys::{KeyId, VaultKey};
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::platform::{
    PlatformAction, PlatformRefusal, PlatformReply, PlatformRequest, changes_in_commit, commit_ask,
};
use temper_kernel::seal::Nonce;
use temper_kernel::status::NodeReport;

use crate::refusal::unavailable;
use crate::{
    Admitting, Api, ApiAnswer, ApiRequest, AskedFor, Asking, FileOpened, NodeAsk, NodeHeard, Turn, UploadRead,
};

/// What the node is asked of one delivery: whether, under its deployed bundle's verifying middleware and the route's
/// vault keys at their tenant-log versions, the delivery verifies (S-DOOR-05, decision 224). Key values never leave
/// the node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookCheck {
    pub bundle: String,
    pub middleware: Name,
    pub params: SortedMap<Name, Text>,
    pub keys: Vec<(Name, Option<u64>)>,
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub now_ms: u64,
}

impl HookCheck {
    /// The vault keys this check reads, each paired with its tenant-log version (or `None` when unwritten): the
    /// route's key handles in this app, read from its control actor's name through the scope parser (`mint_running`).
    #[must_use]
    pub fn keys(&self, app: &KeyId) -> Option<Vec<(VaultKey, Option<u64>)>> {
        self.keys
            .iter()
            .map(|(handle, version)| Some((VaultKey::of_app(app, handle.clone())?, *version)))
            .collect()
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
    /// Asks this of this actor through the node's ingress, for what the route says it is for (`Asking::asked_for`), which the
    /// node decides nothing by.
    fn ask(&self, actor: &str, body: &[u8], asked_for: AskedFor) -> impl Future<Output = AskEnded>;
    /// Asks these reads of their actors for the route, all answered in their order. Each is asked as `ask` asks it, one
    /// after another; `temper-serve` overrides this to ask them at once, each on a thread of its own.
    fn ask_all(&self, asks: &[(String, Vec<u8>)]) -> impl Future<Output = Vec<AskEnded>> {
        async move {
            let mut ended = Vec::with_capacity(asks.len());
            for (actor, body) in asks {
                ended.push(self.ask(actor, body, AskedFor::TheRoute).await);
            }
            ended
        }
    }
    fn ask_the_log(&self, log: &str, body: &[u8]) -> impl Future<Output = AskEnded>;
    fn keeps_a_vault(&self) -> bool;
    fn carry_out(&self, change: Journaled, value: &[u8]) -> impl Future<Output = bool>;
    /// Streams and hashes a `PUT /$value` upload body up to `limit` bytes without buffering it in memory (S-READ-08).
    /// Fronts that already hold `request.body` (such as DST's front) use the default chunked-slice hasher;
    /// `temper-serve` overrides this to stream straight off the TCP connection into its bounded disk spool.
    fn read_upload(&self, limit: Bytes, body: &[u8]) -> impl Future<Output = UploadRead> {
        core::future::ready(stream_slice_upload(limit, body))
    }
    /// Puts a file's bytes on the store under this name, through the node's one store client, the vault's: whether they
    /// are there (S-READ-08).
    fn store_file(&self, object: &str, bytes: &[u8]) -> impl Future<Output = bool>;
    /// What the store holds under this file's name, of the size the record names, through that client: none if the
    /// store could not be read.
    fn file(&self, object: &str, size: u64) -> impl Future<Output = Option<Option<Vec<u8>>>>;
    /// A single inclusive byte range `[start, end_inclusive]` of the object on the store, paired with the store's
    /// reported total object size when available (S-READ-08, RFC 9110), read via [`Self::file`] and sliced in memory.
    fn file_range(
        &self,
        object: &str,
        (start, end_inclusive): (u64, u64),
        size: u64,
    ) -> impl Future<Output = Option<Option<(Vec<u8>, Option<u64>)>>> {
        async move {
            match self.file(object, size).await {
                None => None,
                Some(None) => Some(None),
                Some(Some(full)) => {
                    let total = u64::try_from(full.len()).ok()?;
                    let from = usize::try_from(start).ok()?;
                    let to = usize::try_from(end_inclusive).ok()?;
                    let slice = full.get(from..=to)?;
                    Some(Some((slice.to_vec(), Some(total))))
                }
            }
        }
    }
    /// Whether this node sends a file read's body itself, a part at a time off the store, after the answer's head, so
    /// it never holds a whole file (S-READ-08). A front that holds each answer whole reads files by [`Self::file`].
    fn streams_files(&self) -> bool {
        false
    }
    /// Opens the file's bytes on the store, all of them or the inclusive range asked, of the size and hash the record
    /// names, and holds them open for the answer's body; only a node that [`Self::streams_files`] is asked this.
    fn open_file(
        &self,
        _object: &str,
        _range: Option<(u64, u64)>,
        _named: (u64, &[u8]),
    ) -> impl Future<Output = FileOpened> {
        core::future::ready(FileOpened::Unread)
    }
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>>;
    fn heard_no_verdict(&self, asked: &Admitting, hash: &str);
    fn heard_a_move(&self, actor: &str, ended: CallEnded<'_>);
    /// What this node alone says of these apps' actors it holds: a status read's `adopted_through` and `nodes` are of
    /// these reports, so of the answering node, never the whole cluster's.
    fn reports(&self, apps: &[String]) -> Option<Vec<NodeReport>>;
    /// How many starts, commits and adoptions this node has heard so far (`StatusHeard::count`), read before an ask or
    /// report so a wait begun after it misses nothing confirmed meanwhile (`Self::hold_until`).
    fn heard_count(&self) -> u64;
    /// Holds until something the node hears since `since` (or since now if none) may have moved what this wait reads,
    /// or until the longest a wait is held. For the app a wait on its status reads (`Asking::status_waits_on`), by the
    /// prefix of its actors' names, the node asks its control actor once for what to adopt, as its own pointer turn
    /// asks (`temper_host::pointers::wanted_by_a_wait`), so a deploy adopted only where that actor runs moves what the
    /// wait reads here too (decision 221). For a wait on the list it asks none (DST-FINDINGS 308).
    fn hold_until(
        &self,
        apps: &[String],
        since: Option<u64>,
        moved: &dyn Fn(&NodeHeard<'_>) -> bool,
    ) -> impl Future<Output = ()>;
    /// The reply this life of the node kept to this ask of this actor, from its `NodeClaims` (`temper_kernel::caller`),
    /// which says what may be answered so, under the node's own window: `claim` if it is the request handler's first ask
    /// (`Asking::asks_whose_issuer`). A new life keeps nothing.
    fn kept(&self, actor: &str, body: &[u8], claim: bool) -> Option<Vec<u8>>;
    /// A kept reply to this ask of this actor was just answered from: the node asks it again beside the request, if its
    /// `NodeClaims` says it is due (`NodeClaims::ask_ahead`), and hands the answer to `heard_reply` with when it sent
    /// the ask, so no request after waits for it once the window ends. A node that asks nothing ahead, as a simulated
    /// one, asks the next request's ask past the window in that request, as before.
    fn ask_ahead(&self, _actor: &str, _body: &[u8]) {}
    /// The pointer this node has adopted for the app of this control actor, as that actor's reply to a pointer ask
    /// gave it, or none before the node has adopted one. A served request reads it here, not by an ask of the control
    /// actor: that ask waited on the actor's ownership check, a round trip to the store, on every request (55-110 ms each
    /// on production nodes).
    fn adopted_pointer(&self, control: &str) -> Option<Vec<u8>>;
    /// This reply was heard to this ask of this actor, sent at `asked_ms` on the node's monotonic clock, for this life of
    /// the node's `NodeClaims` to keep, its window counted from that send, or to end what it kept, as it says.
    fn heard_reply(&self, actor: &str, body: &[u8], reply: &[u8], asked: (bool, u64));
    /// This node's monotonic clock now, read as an ask is sent: what it keeps of the answer counts in its window from
    /// then (decision 200, and decision 210, that the window counts from the ask, so no answer is more than 10 s
    /// stale however long it took).
    fn mono_ms(&self) -> u64;
    /// Whether a delivery to an inbound route verifies under its deployed bundle's sealed verifying module and the
    /// route's vault keys at their tenant-log versions (S-DOOR-05, decision 224), the app named by its control actor.
    /// Keys are read at exactly their declared versions with no fallback (S-DOOR-03) and never leave the node: `false`
    /// is a delivery that does not verify; `None` is a vault or bundle store that could not be read now.
    fn verifies(&self, control: &str, check: &HookCheck) -> impl Future<Output = Option<bool>>;
    /// Runs the simulation program on this request, in a process apart from every serving process (S-READ-10, C-15),
    /// as serve's shell runs `temper-sim-app simulate` with the request on its standard input: what it answered, or none
    /// if it did not end, for no free slot, a run past its time or a crash, which the route answers as unavailable.
    fn simulate(&self, request: &[u8]) -> impl Future<Output = Option<Vec<u8>>>;
}

pub async fn answer(api: &Api, node: &impl ShellsNode, request: &ApiRequest) -> ApiAnswer {
    let began_ms = node.now_ms();
    let mut turn = api.begin(request, began_ms, &node.nonce());
    let mut before_last_ask = None;
    loop {
        match turn {
            Turn::Done(mut answer) => {
                api.apply_upload_cors(request, began_ms, &mut answer);
                if request.method == "HEAD" {
                    if !answer
                        .headers
                        .iter()
                        .any(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                    {
                        answer
                            .headers
                            .push(("content-length".to_owned(), answer.body.len().to_string()));
                    }
                    answer.body.clear();
                }
                return answer;
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Reports) => {
                before_last_ask = Some(node.heard_count());
                turn = match node.reports(&asking.status_apps()) {
                    Some(reports) => api.reported(asking, &reports, node.now_ms()),
                    None => Turn::Done(unavailable()),
                };
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Verify) => {
                let said = match asking.hook_check() {
                    Some((control, check)) => node.verifies(&control, check).await,
                    None => None,
                };
                turn = api.hook_checked(asking, said);
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Simulate) => {
                let answered = node.simulate(&asking.body).await;
                turn = api.simulated(asking, answered);
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::ReadUpload) => {
                let read = node.read_upload(asking.upload_budget(), &request.body).await;
                turn = api.upload_read(asking, read, node.now_ms());
            }
            Turn::Ask(asking) if asking.of_the_node() == Some(NodeAsk::Change) => {
                let since = before_last_ask.take();
                node.hold_until(asking.status_waits_on(), since, &|heard| asking.moved_by(heard))
                    .await;
                turn = api.changed_under(asking, node.now_ms(), &node.nonce());
            }
            Turn::Ask(asking) => {
                if asking.wait_ms > 0 {
                    node.wait_ms(asking.wait_ms).await;
                }
                before_last_ask = Some(node.heard_count());
                let adopted = asking
                    .serves_under_the_adopted_pointer()
                    .then(|| node.adopted_pointer(&asking.actor))
                    .flatten();
                let asked = match adopted {
                    Some(pointer) => AskEnded::Replied(pointer),
                    None => asked_or_kept(node, &asking).await,
                };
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
            Turn::AskAll(asking) => {
                before_last_ask = Some(node.heard_count());
                let ended = node.ask_all(asking.asks()).await;
                turn = api.heard_all(asking, ended.iter().map(AskEnded::ended));
            }
            Turn::Admit(asked) => {
                let verdict = verdict_for(node, &asked);
                turn = api.admitted(asked, verdict.as_ref(), node.now_ms());
            }
            Turn::Store(storing) => {
                let stored = node.store_file(&storing.object, &request.body).await;
                turn = api.stored(storing, stored, node.now_ms());
            }
            Turn::Fetch(fetching) if node.streams_files() => {
                let opened = node
                    .open_file(&fetching.object, fetching.range(), fetching.named())
                    .await;
                turn = api.opened(fetching, opened);
            }
            Turn::Fetch(fetching) => {
                let (size, _) = fetching.named();
                if let Some(range) = fetching.range() {
                    let got = node.file_range(&fetching.object, range, size).await;
                    turn = api.fetched_range(fetching, got);
                } else {
                    let got = node.file(&fetching.object, size).await;
                    turn = api.fetched(fetching, got);
                }
            }
        }
    }
}

/// What this ask came to: the reply this life of the node kept to it, if it kept one, or else what the ask of its actor
/// ended with, whose reply goes to what the node keeps (DST-FINDINGS 202: every request asked the cluster's log and its
/// tenant's log first, so a fault on either's holder failed them all).
async fn asked_or_kept(node: &impl ShellsNode, asking: &Asking) -> AskEnded {
    if asking.for_the_request_alone() {
        return node.ask(&asking.actor, &asking.body, asking.asked_for()).await;
    }
    if let Some(reply) = node.kept(&asking.actor, &asking.body, asking.asks_whose_issuer()) {
        node.ask_ahead(&asking.actor, &asking.body);
        return AskEnded::Replied(reply);
    }
    let asked_ms = node.mono_ms();
    let asked = node.ask(&asking.actor, &asking.body, asking.asked_for()).await;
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
    let Ok(request) = PlatformRequest::from_bytes(asked) else {
        return true;
    };
    let Ok(PlatformReply::Applied { position, .. }) = PlatformReply::from_bytes(reply) else {
        return true;
    };
    if !node.keeps_a_vault() {
        return !may_seal(asked);
    }
    // The commit's key finds it once a checkpoint took it out, on a log that keeps them. A log of the release before
    // this one takes the position alone and refuses the key as an input it does not take, and is asked again so.
    let Some(mut commit) = read_commit(node, log, position, Some(request.key)).await else {
        return false;
    };
    if commit.ended().reply().is_some_and(refuses_its_inputs) {
        let Some(again) = read_commit(node, log, position, None).await else {
            return false;
        };
        commit = again;
    }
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

/// What the log answers a read of the commit at this position, asked under this key if one is named.
async fn read_commit(node: &impl ShellsNode, log: &str, position: u64, key: Option<u64>) -> Option<AskEnded> {
    let ask = commit_ask(position, key).ok()?;
    Some(node.ask_the_log(log, &ask).await)
}

/// Whether this answer refuses the inputs it was asked with, as a log of the release before this one refuses a read of
/// a commit that names its key.
fn refuses_its_inputs(reply: &[u8]) -> bool {
    matches!(
        PlatformReply::from_bytes(reply),
        Ok(PlatformReply::Refused {
            reason: PlatformRefusal::BadInput { .. },
            ..
        })
    )
}

fn may_seal(asked: &[u8]) -> bool {
    PlatformRequest::from_bytes(asked).is_ok_and(|request| {
        matches!(
            request.action,
            PlatformAction::WriteVaultKey | PlatformAction::DeleteVaultKey
        )
    })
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

/// Streams a request body slice in `UPLOAD_STREAM_CHUNK` chunks through incremental `Sha256`, enforcing `limit` (S-READ-08).
fn stream_slice_upload(limit: Bytes, body: &[u8]) -> UploadRead {
    let chunk_size = usize::try_from(UPLOAD_STREAM_CHUNK.value().0).unwrap_or(usize::MAX);
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    for chunk in body.chunks(chunk_size) {
        total = total.saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
        if total > limit.0 {
            return UploadRead::TooLarge;
        }
        hasher.update(chunk);
    }
    UploadRead::Ready(Blob {
        hash: hasher.finish().0.to_vec(),
        size: Bytes(total),
    })
}
