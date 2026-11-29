//! The words of the one start path (S-CLUSTER-02, S-CLUSTER-03, S-TENANT-05): how an actor's start stands on a
//! node, why one failed, what the operator's configuration names and what a start reports of it. A start adds no
//! move to any log but the cluster's very first, so all of this is what a node says and nothing an actor stores.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Name, OpaqueId, Value};

use crate::log::Reader;
use crate::platform::{PlatformAction, PlatformRefusal, PlatformReply, PlatformRequest, field, key_named};
use crate::scope::RunningScope;
use crate::status::{ActorReport, Missed, MissesHeard, Placed};
use crate::{MachineError, NodeRow, OnNode, Row, Txn};

/// What a cluster's first start's asks are told from any caller's by, which every node's shares, so that one move
/// delivered by two nodes or twice is one move.
const FIRST_START: &str = "a cluster's first start";
/// The id of the platform principal a node asks as.
const PLATFORM: &str = "platform";

/*@ data { @*/

/// What the read an actor's start path put through the read door answered. Any of these shows the door works,
/// so the read needs no permit, and no other ending marks the actor ready (S-CLUSTER-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadAnswer {
    Found,
    Absent,
    Refused,
}

/*@ } @*/

impl ReadAnswer {
    /// How an instance says this, to whoever runs its node.
    pub const fn said(self) -> u8 {
        match self {
            Self::Found => b'f',
            Self::Absent => b'a',
            Self::Refused => b'r',
        }
    }

    /// What an instance said, if it is one of these.
    pub const fn of_said(said: &[u8]) -> Option<Self> {
        match said {
            [b'f'] => Some(Self::Found),
            [b'a'] => Some(Self::Absent),
            [b'r'] => Some(Self::Refused),
            _ => None,
        }
    }
}

/*@ data { @*/

/// What an actor's start read through its transaction, which is everything its machine can read: B-06's bytes read and
/// records decoded, on the way to being served (S-CLUSTER-06). The runtime's restore of the actor's database is its own
/// and shown apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartRead {
    pub rows: u64,
    pub bytes: u64,
}

/*@ } @*/

impl StartRead {
    /// One row more, or one that was not there, of this many bytes.
    pub fn read_row(&mut self, bytes: usize) {
        self.rows = self.rows.saturating_add(1);
        self.bytes = self.bytes.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
    }
}

/// How an instance says how its start went and what it read, to whoever runs its node.
pub fn said_at_start(read: ReadAnswer, cost: StartRead) -> Vec<u8> {
    let mut said = vec![read.said()];
    write_u64(cost.rows, &mut said);
    write_u64(cost.bytes, &mut said);
    said
}

/// What an instance said of a start that ended ready, if that is what this is, which a failure's word is not.
fn ready_said(said: &[u8]) -> Option<(ReadAnswer, StartRead)> {
    let (read, cost) = said.split_first()?;
    let mut reader = Reader::over(cost);
    let rows = reader.number().ok()?;
    let bytes = reader.number().ok()?;
    reader.finished().ok()?;
    Some((
        ReadAnswer::of_said(core::slice::from_ref(read))?,
        StartRead { rows, bytes },
    ))
}

/*@ data { @*/

/// Why a start failed (S-TENANT-05). It fails only the actor it names, or the app if that actor is its control actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartFailure {
    /// A row of its log does not read.
    CorruptRecord,
    /// What is stored under the hash its app's pointer names does not read as a bundle.
    MalformedBundle,
    /// What is stored under the hash its app's pointer names is written at an IR version this release does not read
    /// (`temper_ir::encoding::READS`: its own and the release before's), so its start is refused by that number.
    UnreadVersion,
    /// Its store refuses what its start has to write.
    StoreCannotWrite,
    /// Its start panicked.
    Panicked,
    /// Its recovery failed some other way.
    RecoveryFailed,
}

/*@ } @*/

/// What the runtime says a failure of an actor's store comes to, in a type of its own, as a host hands it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreSaid {
    /// A stored file does not read as one.
    FileUnreadable,
    /// Its disk has no room, or failed under SQLite.
    DiskRefused,
    /// Anything else, or nothing.
    Other,
}

/// Why the rest of a start path could not go on (S-TENANT-05): a failure it names, or what stopped a read of its log that
/// its store said nothing of by type, which goes up to its host as it came, as a failed `start` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRecovered {
    Failed(StartFailure),
    Stopped(MachineError),
}

impl From<StartFailure> for NotRecovered {
    fn from(why: StartFailure) -> Self {
        Self::Failed(why)
    }
}

impl NotRecovered {
    /// What a start whose read ended in this failure of its store comes to: what the runtime says of it, if that says
    /// anything, and otherwise the failure itself.
    pub fn of_store(why: MachineError, said: StoreSaid) -> Self {
        match said {
            StoreSaid::FileUnreadable | StoreSaid::DiskRefused => Self::Failed(StartFailure::of_store(said)),
            StoreSaid::Other => Self::Stopped(why),
        }
    }

    /// How a hook says this as its error: a failure's word, or what stopped it, whose words stand as
    /// [`StartFailure::RecoveryFailed`] by [`StartFailure::of_hook`] unless they are a failure's word.
    pub fn word(&self) -> &str {
        match self {
            Self::Failed(why) => why.word(),
            Self::Stopped(why) => &why.0,
        }
    }
}

impl StartFailure {
    /// How a hook says this as its error, which is the one thing the runtime carries of one.
    pub const fn word(self) -> &'static str {
        match self {
            Self::CorruptRecord => "corrupt-record",
            Self::MalformedBundle => "malformed-bundle",
            Self::UnreadVersion => "unread-ir-version",
            Self::StoreCannotWrite => "store-cannot-write",
            Self::Panicked => "panicked",
            Self::RecoveryFailed => "recovery-failed",
        }
    }

    /// Why a start whose store said this failed. Only a file that doesn't read as one says anything of what the actor
    /// holds. A disk that failed doesn't.
    pub const fn of_store(said: StoreSaid) -> Self {
        match said {
            StoreSaid::FileUnreadable => Self::CorruptRecord,
            StoreSaid::DiskRefused => Self::StoreCannotWrite,
            StoreSaid::Other => Self::RecoveryFailed,
        }
    }

    /// Why a hook that ended with this error failed: the word its machine said, or a panic, whose message the runtime
    /// starts with that word. Anything else says nothing of the actor, and what its store's failure comes to is never
    /// read from its words.
    pub fn of_hook(error: &str) -> Self {
        let every = [
            Self::CorruptRecord,
            Self::MalformedBundle,
            Self::UnreadVersion,
            Self::StoreCannotWrite,
            Self::RecoveryFailed,
        ];
        if let Some(said) = every.into_iter().find(|why| why.word() == error) {
            return said;
        }
        if error.starts_with(Self::Panicked.word()) {
            return Self::Panicked;
        }
        Self::RecoveryFailed
    }
}

/*@ data { @*/

/// How an actor's start stands on a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartStatus {
    /// This node has no finished start of it: it holds no such actor, or its start path is still going.
    Starting,
    /// Recovered, so it admits outside requests (S-CLUSTER-03).
    Ready {
        read: ReadAnswer,
    },
    Failed {
        why: StartFailure,
    },
}

/// How an app stands: as its control actor does (S-CLUSTER-03, S-TENANT-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppStatus {
    Starting,
    Ready,
    Failed { why: StartFailure },
}

/*@ } @*/

/// The platform issuer an operator names: its name, and its key set in the form a platform log takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfiguredIssuer {
    pub issuer: String,
    pub keys: Value,
}

/// What the operator's configuration names, as a node reads it when it boots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OperatorConfig {
    pub platform_issuer: Option<ConfiguredIssuer>,
}

/// What a start says of a configured value it did not apply (S-CLUSTER-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartReport {
    PlatformIssuerDiffers {
        stored: ConfiguredIssuer,
        configured: ConfiguredIssuer,
    },
}

/*@ data { @*/

/// How an actor's latest start on a node ended, as that node keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartEnded {
    Ready {
        epoch: u64,
        read: ReadAnswer,
        cost: StartRead,
    },
    Failed {
        epoch: u64,
        why: StartFailure,
    },
}

/*@ } @*/

impl StartEnded {
    /// The epoch this start ran under.
    pub const fn epoch(&self) -> u64 {
        match self {
            Self::Ready { epoch, .. } | Self::Failed { epoch, .. } => *epoch,
        }
    }

    /// A hook that ended under this epoch with this said by its instance: ready if that is what a ready start says.
    pub fn of_hook(epoch: u64, said: &[u8]) -> Self {
        match ready_said(said) {
            Some((read, cost)) => Self::Ready { epoch, read, cost },
            None => Self::Failed {
                epoch,
                why: StartFailure::of_hook(core::str::from_utf8(said).unwrap_or_default()),
            },
        }
    }

    /// A hook that ended under this epoch with this error, and no instance.
    pub fn hook_failed(epoch: u64, error: &str) -> Self {
        Self::Failed {
            epoch,
            why: StartFailure::of_hook(error),
        }
    }

    /// A start under this epoch whose store gave up on it, as the runtime says that comes to.
    pub fn store_failed(epoch: u64, said: StoreSaid) -> Self {
        Self::Failed {
            epoch,
            why: StartFailure::of_store(said),
        }
    }
}

/*@ data { @*/

/// How a node holds an actor right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holding {
    /// It has no place for it.
    NotHeld,
    /// Its hook has finished, and this activation serves.
    Serving { epoch: u64 },
    /// Its hook is running.
    InItsHook,
    /// It is on its way in or out.
    OnItsWay,
}

/*@ } @*/

/*@ verus! { @*/

/// How an actor's start stands on a node: how the latest one ended, read against how the node holds it now. A start
/// that has finished stands while nothing has taken its place, so an idle actor that unloaded is still ready. A later
/// start stands as starting until it ends, so no holder reads as ready on an earlier one's word.
pub const fn status_of(ended: Option<StartEnded>, holding: Holding) -> StartStatus /*@ named stands @*/
/*@
    ensures
        stands matches StartStatus::Ready { read } ==> (ended matches Some(StartEnded::Ready { epoch, read: said, .. })
            && said == read && (holding is NotHeld || holding == (Holding::Serving { epoch }))),
        stands matches StartStatus::Failed { why } ==> (ended matches Some(StartEnded::Failed { why: said, .. })
            && said == why && !(holding is InItsHook)),
@*/
{
    match (ended, holding) {
        (Some(StartEnded::Ready { read, .. }), Holding::NotHeld) => StartStatus::Ready { read },
        (Some(StartEnded::Ready { epoch, read, .. }), Holding::Serving { epoch: serves }) if epoch == serves => {
            StartStatus::Ready { read }
        }
        (Some(StartEnded::Failed { why, .. }), Holding::NotHeld | Holding::OnItsWay | Holding::Serving { .. }) => {
            StartStatus::Failed { why }
        }
        _ => StartStatus::Starting,
    }
}

/*@
/// What a node's word on an actor says of its app, if its start has ended: ready or failed, and why.
pub open spec fn says(status: StartStatus) -> Option<AppStatus> {
    match status {
        StartStatus::Starting => None,
        StartStatus::Ready { .. } => Some(AppStatus::Ready),
        StartStatus::Failed { why } => Some(AppStatus::Failed { why }),
    }
}

/// Whether a start under this epoch came no earlier than one under that, a node that names none being earliest.
pub open spec fn no_earlier(epoch: Option<u64>, than: Option<u64>) -> bool {
    match (epoch, than) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(one), Some(other)) => one >= other,
    }
}
@*/

/// Whether a start under this epoch came no earlier than one under that, as `Option`'s order has it.
const fn is_no_earlier(epoch: Option<u64>, than: Option<u64>) -> bool /*@ named is @*/
/*@ ensures is == no_earlier(epoch, than), @*/
{
    match (epoch, than) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(one), Some(other)) => one >= other,
    }
}

/// How an app stands, from each node's word on its control actor and the epoch of the start it speaks of: as the latest
/// start that has ended came out (S-CLUSTER-03, S-TENANT-05). Starting only while no node's start has ended; otherwise
/// what the ended start under the latest epoch says, the last of those that name one epoch.
fn latest_word(words: &[(StartStatus, Option<u64>)]) -> AppStatus /*@ named stands @*/
/*@
    ensures
        (stands is Starting) == (forall|at: int| 0 <= at < words@.len() ==> says(#[trigger] words@[at].0) is None),
        !(stands is Starting) ==> exists|at: int| 0 <= at < words@.len() && says(#[trigger] words@[at].0) == Some(stands)
            && forall|other: int| 0 <= other < words@.len() && says(#[trigger] words@[other].0) is Some
                ==> no_earlier(words@[at].1, words@[other].1),
@*/
{
    let mut latest = None;
    let mut stands = AppStatus::Starting;
    /*@ let ghost mut chosen: int = -1; @*/
    for at in 0..words.len()
    /*@
        invariant
            (chosen == -1) == (forall|before: int| 0 <= before < at ==> says(#[trigger] words@[before].0) is None),
            chosen == -1 ==> stands is Starting && latest is None,
            chosen != -1 ==> 0 <= chosen < at && says(words@[chosen].0) == Some(stands) && words@[chosen].1 == latest,
            chosen != -1 ==> forall|before: int| 0 <= before < at && says(#[trigger] words@[before].0) is Some
                ==> no_earlier(latest, words@[before].1),
    @*/
    {
        let Some((status, epoch)) = words.get(at) else {
            return stands;
        };
        let said = match status {
            StartStatus::Ready { .. } => Some(AppStatus::Ready),
            StartStatus::Failed { why } => Some(AppStatus::Failed { why: *why }),
            StartStatus::Starting => None,
        };
        match said {
            Some(said) if is_no_earlier(*epoch, latest) => {
                latest = *epoch;
                stands = said;
                /*@ proof { chosen = at as int; } @*/
            }
            Some(_) | None => {}
        }
    }
    stands
}

/*@ } @*/

/// How an app stands, given how its control actor stands on each node and the epoch of the start that node speaks of:
/// as the latest start that has ended came out (S-CLUSTER-03, S-TENANT-05). A node that stalled, or has heard nothing,
/// still says what it last knew, so a later start's end stands over its word, whichever way that went. A start still
/// going takes nothing back.
pub fn app_status_of(control_on_each_node: impl IntoIterator<Item = (StartStatus, Option<u64>)>) -> AppStatus {
    let words: Vec<(StartStatus, Option<u64>)> = control_on_each_node.into_iter().collect();
    latest_word(&words)
}

/// What a node says of one actor it has a place for (S-CLUSTER-07): how it holds it, read against how its latest start
/// there ended, if one has, the epoch of its activation there or else of that start, and what its commits this node
/// confirmed missed.
pub fn actor_report(one: Placed, ended: Option<StartEnded>, missed: MissesHeard) -> ActorReport {
    ActorReport {
        start: status_of(ended, one.holding),
        epoch: one.epoch.or_else(|| ended.map(|ended| ended.epoch())),
        actor: one.actor,
        holding: one.holding,
        next_due_ms: one.next_due_ms,
        missed: missed.latest,
        misses: missed.count,
    }
}

/// What one life of a node keeps of its starts and says of its configuration. It dies with the process, so none of
/// it is a fact of any log (S-CLUSTER-02).
#[derive(Clone, Debug)]
pub struct NodeStarts {
    ended: BTreeMap<String, StartEnded>,
    /// What each actor's commits this life confirmed missed (S-CLUSTER-07).
    missed: BTreeMap<String, MissesHeard>,
    reports: Vec<StartReport>,
    first_start: FirstStart,
}

impl NodeStarts {
    /// A life of a node that booted on this configuration.
    pub fn booted_on(config: &OperatorConfig) -> Self {
        Self {
            ended: BTreeMap::new(),
            missed: BTreeMap::new(),
            reports: Vec::new(),
            first_start: FirstStart::new(config),
        }
    }

    /// This actor's hook ended, with this said by its instance.
    pub fn hook_said(&mut self, actor: &str, epoch: u64, said: &[u8]) {
        self.ended.insert(String::from(actor), StartEnded::of_hook(epoch, said));
    }

    /// This actor's hook ended with this error, and there is no instance.
    pub fn hook_failed(&mut self, actor: &str, epoch: u64, error: &str) {
        self.ended
            .insert(String::from(actor), StartEnded::hook_failed(epoch, error));
    }

    /// This actor's store gave up on it here, under this epoch, and this is what the runtime says that comes to.
    pub fn store_failed(&mut self, actor: &str, epoch: u64, said: StoreSaid) {
        self.ended
            .insert(String::from(actor), StartEnded::store_failed(epoch, said));
    }

    /// A commit of this actor's that this life confirmed missed this.
    pub fn heard_missed(&mut self, actor: &str, missed: Missed) {
        self.missed.entry(String::from(actor)).or_default().heard(missed);
    }

    /// What this actor's commits this life confirmed have missed.
    pub fn missed(&self, actor: &str) -> MissesHeard {
        self.missed.get(actor).copied().unwrap_or_default()
    }

    /// How this actor's start stands, given how this node holds it now.
    pub fn status(&self, actor: &str, holding: Holding) -> StartStatus {
        status_of(self.ended.get(actor).copied(), holding)
    }

    /// How this actor's latest start here ended, if one has.
    pub fn ended(&self, actor: &str) -> Option<StartEnded> {
        self.ended.get(actor).copied()
    }

    /// The epoch of this actor's latest start that has ended here.
    pub fn ended_under(&self, actor: &str) -> Option<u64> {
        self.ended.get(actor).map(StartEnded::epoch)
    }

    /// What this actor's latest start read, if it ended ready (S-CLUSTER-06, B-06).
    pub fn read_by_start(&self, actor: &str) -> Option<StartRead> {
        match self.ended.get(actor)? {
            StartEnded::Ready { cost, .. } => Some(*cost),
            StartEnded::Failed { .. } => None,
        }
    }

    /// What this life says of each actor it has a place for, and of each other it has seen a start of end
    /// (S-CLUSTER-07).
    pub fn actor_reports(&self, placed: Vec<Placed>) -> Vec<ActorReport> {
        let gone = self
            .ended
            .iter()
            .filter(|(actor, _)| !placed.iter().any(|one| one.actor == **actor));
        let not_placed: Vec<ActorReport> = gone
            .map(|(actor, ended)| ActorReport {
                actor: actor.clone(),
                holding: Holding::NotHeld,
                start: status_of(Some(*ended), Holding::NotHeld),
                epoch: Some(ended.epoch()),
                next_due_ms: None,
                missed: self.missed(actor).latest,
                misses: self.missed(actor).count,
            })
            .collect();
        let placed = placed.into_iter().map(|one| {
            let ended = self.ended(&one.actor);
            let missed = self.missed(&one.actor);
            actor_report(one, ended, missed)
        });
        placed.chain(not_placed).collect()
    }

    /// What this life's starts have said of its configuration.
    pub fn reports(&self) -> Vec<StartReport> {
        self.reports.clone()
    }

    /// What this life has to ask of the cluster's log now, if anything: nothing while an ask is out, or while its last
    /// came to nothing and no wait to ask again has passed since ([`Self::waited`]).
    pub fn next_ask(&mut self) -> Option<Vec<u8>> {
        self.first_start.next_ask()
    }

    /// Whether this life's first start still owes the cluster's log an ask: its configuration names an issuer, and it
    /// has not yet read one the log holds. A start does not end while it does (S-CLUSTER-02).
    #[must_use]
    pub const fn owes_an_ask(&self) -> bool {
        self.first_start.configured.is_some()
    }

    /// A wait to ask again has passed, on whatever clock the node waits by, since an ask came to nothing.
    pub const fn waited(&mut self) {
        self.first_start.again = false;
    }

    /// What came of an ask of the cluster's log, `None` when no reply came.
    pub fn heard(&mut self, reply: Option<&[u8]>) {
        if let Some(report) = self.first_start.heard(reply) {
            self.reports.push(report);
        }
    }
}

/// What a node asks the cluster's log when it boots (S-CLUSTER-02). It reads what the log holds of the platform
/// issuer. If the log holds none, this is the cluster's very first start, so it records what the operator named, as
/// one journaled move under one key however many nodes ask, and reads again. What it then reads is what stands: if
/// the configuration differs it says so, and it applies nothing. A node whose configuration names no issuer asks
/// nothing.
#[derive(Clone, Debug)]
struct FirstStart {
    configured: Option<ConfiguredIssuer>,
    /// It has seen that the log holds no issuer, so its next ask records one.
    to_record: bool,
    /// Its last ask has not ended, and every ask ends: a node's ask returns, and takes its own wait with it.
    out: bool,
    /// Its last ask came to nothing, so no ask goes until a wait to ask again has passed. The node waits that on its
    /// own clock, which is told here as passed, and no time is kept here: a wall clock can step back, and an ask
    /// due by one would be put off for as long as it stepped back.
    again: bool,
}

impl FirstStart {
    fn new(config: &OperatorConfig) -> Self {
        Self {
            configured: config.platform_issuer.clone(),
            to_record: false,
            out: false,
            again: false,
        }
    }

    fn next_ask(&mut self) -> Option<Vec<u8>> {
        let configured = self.configured.as_ref()?;
        if self.out || self.again {
            return None;
        }
        let (action, input) = if self.to_record {
            let input = vec![
                (
                    String::from(field::ISSUER),
                    Value::Text(configured.issuer.clone().into()),
                ),
                (String::from(field::KEYS), configured.keys.clone()),
            ];
            (PlatformAction::RecordPlatformIssuer, input)
        } else {
            (PlatformAction::ReadPlatformIssuer, Vec::new())
        };
        let ask = PlatformRequest {
            key: key_named(FIRST_START),
            action,
            input,
            principal: Principal::verified(CallerKind::Platform, OpaqueId::parse(PLATFORM).ok()?, None),
            verified_under: None,
        };
        let body = ask.to_bytes().ok()?;
        self.out = true;
        Some(body)
    }

    /// What came of an ask. A reply says for itself which ask it answers, so a late one still counts. A log that holds
    /// an issuer ends this, and that is when anything is said.
    fn heard(&mut self, reply: Option<&[u8]>) -> Option<StartReport> {
        self.out = false;
        let told = reply.and_then(|reply| PlatformReply::from_bytes(reply).ok());
        match (told, self.configured.clone()) {
            (Some(PlatformReply::Found { fact, .. }), Some(configured)) => {
                self.configured = None;
                let stored = stored_issuer(&fact)?;
                (stored != configured).then_some(StartReport::PlatformIssuerDiffers { stored, configured })
            }
            (
                Some(PlatformReply::Refused {
                    reason: PlatformRefusal::NoSuch,
                    ..
                }),
                _,
            ) => {
                self.to_record = true;
                None
            }
            (
                // Another node's first start recorded one under this key, and with what it was configured with.
                Some(
                    PlatformReply::Applied { .. }
                    | PlatformReply::Refused {
                        reason: PlatformRefusal::AlreadyRecorded | PlatformRefusal::KeyConflict,
                        ..
                    },
                ),
                _,
            ) => {
                self.to_record = false;
                None
            }
            _ => {
                self.again = true;
                None
            }
        }
    }
}

/// The issuer a platform log's fact holds.
fn stored_issuer(fact: &BTreeMap<Name, Value>) -> Option<ConfiguredIssuer> {
    let field_of = |called: &str| fact.get(&Name::parse(called).ok()?).cloned();
    match (field_of(field::ISSUER)?, field_of(field::KEYS)?) {
        (Value::Text(issuer), keys) => Some(ConfiguredIssuer {
            issuer: String::from(issuer.as_str()),
            keys,
        }),
        _ => None,
    }
}

/// A transaction on an actor with no files, for what a door asks a machine before anything claims it. It holds no row
/// and takes none, and says whether the machine tried to leave one, which only an actual holder can.
#[derive(Debug)]
pub struct NothingStored {
    pub now_ms: u64,
    pub wrote: bool,
}

impl Txn for NothingStored {
    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        0
    }
    fn get(&mut self, _key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(None)
    }
    fn put(&mut self, _key: &[u8], _value: &[u8]) -> Result<(), MachineError> {
        self.wrote = true;
        Ok(())
    }
    fn delete(&mut self, _key: &[u8]) -> Result<(), MachineError> {
        self.wrote = true;
        Ok(())
    }
    fn list(&mut self, _prefix: &[u8], _start: &[u8], _most: usize) -> Result<Vec<Row>, MachineError> {
        Ok(Vec::new())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        self.wrote = true;
        Ok(())
    }
    fn set_timer(&mut self, _name: &str, _deadline: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.wrote = true;
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        self.wrote = true;
        Ok(())
    }
}

/// An actor with no files runs in no holder's node, so it finds nothing there and leaves nothing.
impl OnNode for NothingStored {
    fn running(&self) -> Option<&RunningScope> {
        None
    }
    fn on_node(&self, _row: NodeRow) -> Option<Vec<u8>> {
        None
    }
    fn tell_node(&mut self, _row: NodeRow, _value: &[u8]) {}
}

/// Why what a host holds of a bundle can't be loaded (S-TENANT-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleUnreadable {
    Malformed,
    /// It is written at this IR version, which this release does not read.
    Version(u64),
}

impl BundleUnreadable {
    /// What a start that found its bundle so fails for.
    pub const fn start_failure(self) -> StartFailure {
        match self {
            Self::Malformed => StartFailure::MalformedBundle,
            Self::Version(_) => StartFailure::UnreadVersion,
        }
    }
}
