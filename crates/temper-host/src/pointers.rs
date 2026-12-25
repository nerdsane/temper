//! What a node does for its apps' pointers, outside any handler (S-VERIFY-02, S-EVOLVE-03, and on one node
//! S-CLUSTER-01's barrier): the pointer swap and the drain.
//!
//! One [`Pointers`] belongs to one life of one node, and whatever drives that node gives it a turn after each thing
//! that happens, with the rows of the node's board and the replies to what it asked. Handlers and start hooks only
//! read and write that board, so this is all that moves between them and the control actor.
//!
//! - The swap. The node reads the pointer by an ordinary request of the control actor, and its reply has passed the
//!   reply check, so everything it shows is durable and in every later restore. Only then does the row handlers read
//!   move, and every handler started from then on runs under it. So nothing adopts a change that can drop out of
//!   history. A life's first read is what its waiting start hooks wait for.
//! - The drain. A handler already running or held behind its check when the row moves may have decided under the
//!   older position. A deploy is answered once each of those has ended, and new moves carry on meanwhile. Whatever drives
//!   the node moves the row after a turn, on its own thread, so a handler can start between the two and read the old one.
//!   So what is open is read on the turn after the one that moved the row, and no answer passes before that (the board
//!   model's `open_work_is_read_after_the_row_moves`, and its F-1).
//! - The older life. A process that died may have left a write on its way to the bucket. So before this life gives
//!   its first answer for any app, every write an older life signed has landed or can no longer land, and no commit
//!   decided under older rules lands after the answer. That is one wait per life, never a look at any actor: the
//!   store refuses a write past its signing's expiry, and an older process signs nothing once this one has begun, as
//!   serve holds the node's lock from before it signs (`temper_ir::limits::older_life_uploads_land_within_ms`).
//! - The background pass. Under a bundle with converters, once it has had time to answer, this asks each actor of
//!   the app in turn to commit its conversion, one at a time, so a record no one moves gets there too. An actor that
//!   can't be reached is left for its next move, and for the pass of this node's next life.
//!
//! All of this is for one node. Beyond one node the barrier waits on the answer to S-CLUSTER-01.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use temper_kernel::commit::index::INDEX_ACTOR;
use temper_kernel::commit::{KernelCause, KernelMove};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, position_on_board};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle};
use temper_kernel::status::OlderLife;
use temper_kernel::{MachineError, NodeRow, Row};
use temperd_execution::core::View;
use temperd_execution::facts::{NodeReads, held_under, newest_under, open_under};
use temperd_ownership::Process;
use temperd_ownership::store::{Operation, Response};

use temper_ir::limits::{
    CONVERSION_PASS_AFTER, POINTER_ASK_AGAIN, POINTER_ASK_LASTS, POINTER_TURN_EVERY, older_life_uploads_land_within_ms,
};

/// How a row of each kind starts its key.
const fn kind_of(row: NodeRow) -> &'static str {
    match row {
        NodeRow::Pointer => "pointer:",
        NodeRow::Barrier => "barrier:",
        NodeRow::Wants => "wants:",
        NodeRow::Counts => "counts:",
        NodeRow::Pass => "pass:",
        NodeRow::Settle => "settle:",
        NodeRow::Settled => "settled:",
        NodeRow::Waiting => "waiting:",
        NodeRow::WaitsForGrants => "unheard:",
    }
}

fn key_of(row: NodeRow, under: &str) -> Vec<u8> {
    format!("{}{under}", kind_of(row)).into_bytes()
}

/// A row whose value is a position: its key ends with [`AT_POSITION`] and that position ([`told_key`]).
const fn keyed_by_value(row: NodeRow) -> bool {
    matches!(row, NodeRow::Wants | NodeRow::Pass | NodeRow::Settle)
}

/// What ends the app in the key of a row keyed by value, as no app's prefix holds it.
const AT_POSITION: char = '@';

/// How a row a status wait puts on its node's board starts its key: no handler names one, as no machine reads it.
const WAITED_ON: &str = "waited:";

/// The row a wait on one app's status held on this node puts on its board (decision 221, DST-FINDINGS 282): the
/// node's next turn takes it off, and asks the app's control actor for its pointer once, and adopts what the reply
/// names if it is past what the node has adopted, which moves what the wait reads (`temper_api::StatusMoved::Adopted`).
/// It keeps nothing past that ask, so no ask is made again for it, whatever the reply. The app is named by its key
/// prefix, as the status read found it in its tenant's log, which starts its actors' names and the rows this board keeps
/// for it. Its value says nothing.
#[must_use]
pub fn wanted_by_a_wait(prefix: &str) -> Row {
    (format!("{WAITED_ON}{prefix}").into_bytes(), Vec::new())
}

/// How a row a node's ingress puts on its board with a pointer it asked for starts its key: no handler names one.
const ASKED_AT_INGRESS: &str = "ingress-asked:";

/// The row a node's ingress puts on its board once it has asked an app's control actor for the pointer itself, as it does
/// for an actor with no files while the node has adopted none (`crate::intercept`): its value is that reply, which has passed
/// the reply check, so what it names is durable. The node's next turn adopts what it names if that is past what the node
/// has adopted, as it adopts its own ask's reply, through the swap and the drain, and takes the row off. So the node's
/// later reads of the app find the pointer on its board, and its ingress does not ask the control actor for it again.
#[must_use]
pub fn asked_at_ingress(prefix: &str, reply: &[u8]) -> Row {
    (format!("{ASKED_AT_INGRESS}{prefix}").into_bytes(), reply.to_vec())
}

/// The key of this row, from the handle minted for the move that asks: its app's prefix, or for a start that waits its
/// actor's own name. A machine names only a row's kind, so this is the one place a key takes an app, and that app is
/// the move's own. A platform log has no pointer, so it has no rows.
#[must_use]
pub fn board_key(running: &RunningScope, row: NodeRow) -> Option<Vec<u8>> {
    let RunningScope::Actor(actor) = running else {
        return None;
    };
    Some(match row {
        NodeRow::Waiting | NodeRow::WaitsForGrants => key_of(row, &actor.runtime_name()),
        NodeRow::Pointer
        | NodeRow::Barrier
        | NodeRow::Wants
        | NodeRow::Counts
        | NodeRow::Pass
        | NodeRow::Settle
        | NodeRow::Settled => key_of(row, &actor.app().app_key_prefix()),
    })
}

/// The key a handler's tell of this row goes under: [`board_key`]'s, ending with its position for a row keyed by value.
/// A turn takes off exactly the keys it read, so a newer position, on a key of its own, is never taken off unread (the
/// adoption model's `a_turn_takes_off_only_the_rows_it_read`).
#[must_use]
pub fn told_key(running: &RunningScope, row: NodeRow, value: &[u8]) -> Option<Vec<u8>> {
    let mut key = board_key(running, row)?;
    if keyed_by_value(row) {
        key.extend(format!("{AT_POSITION}{:016x}", position_on_board(value)?).bytes());
    }
    Some(key)
}

/// An app as a node's board holds it: by the key prefix of the handle minted for one of its moves, which the host wrote
/// into the key of each row it keeps for that app. It is made only from such a handle or read back from such a key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BoardApp(String);

impl BoardApp {
    /// The app of this handle.
    #[must_use]
    pub fn of(handle: &ScopeHandle<AppScope>) -> Self {
        Self(handle.app_key_prefix())
    }

    /// The app a row of this kind is kept for, read back from the key the host wrote.
    pub(crate) fn in_key(key: &[u8], row: NodeRow) -> Option<Self> {
        let app = Self::under(key, kind_of(row))?;
        if !keyed_by_value(row) {
            return Some(app);
        }
        Some(Self(app.0.rsplit_once(AT_POSITION)?.0.to_owned()))
    }

    /// The app a row whose key starts with this kind is kept for.
    fn under(key: &[u8], kind: &str) -> Option<Self> {
        let under = key.strip_prefix(kind.as_bytes())?;
        core::str::from_utf8(under).ok().map(|prefix| Self(prefix.to_owned()))
    }

    /// What starts the runtime's name of each of its actors.
    pub(crate) fn prefix(&self) -> &str {
        &self.0
    }

    /// The runtime's name of its control actor.
    fn control(&self) -> String {
        format!("{}{CONTROL_ACTOR}", self.0)
    }
}

/// The row that says the last deploy of this app the barrier has passed on this node.
#[must_use]
pub fn barrier_key(app: &BoardApp) -> Vec<u8> {
    key_of(NodeRow::Barrier, app.prefix())
}

/// The row that says the last hold or serve of this app whose pass has reached every actor of it from this node.
fn settled_key(app: &BoardApp) -> Vec<u8> {
    key_of(NodeRow::Settled, app.prefix())
}

/// What a whole actor's start waits on, as whatever runs its node asks: this row says it does.
#[must_use]
pub fn waiting_key(actor: &str) -> Vec<u8> {
    key_of(NodeRow::Waiting, actor)
}

/// The row that says this actor's start waits for its app's grants.
#[must_use]
pub fn unheard_key(actor: &str) -> Vec<u8> {
    key_of(NodeRow::WaitsForGrants, actor)
}

/// Each actor whose start waits for its app's grants, by the runtime's name for it, for the program to look through.
pub fn waits_for_grants(board: &[Row]) -> impl Iterator<Item = &str> {
    let kind = kind_of(NodeRow::WaitsForGrants).as_bytes();
    let names = board.iter().filter_map(move |(key, _)| key.strip_prefix(kind));
    names.filter_map(|name| core::str::from_utf8(name).ok())
}

/// What a row of a node's board asks of the node, which it takes off the board once it has read it.
enum NodeSignal {
    /// This position of this app's control log has to be adopted.
    Wants { app: BoardApp, position: u64 },
    /// Someone asked this app for an answer the barrier has not given.
    Counts { app: BoardApp },
    /// This deploy of this app has converters.
    Pass { app: BoardApp, deploy: u64 },
    /// This hold or serve of this app goes to every actor of it before it is answered.
    Settle { app: BoardApp, at: u64 },
    /// A status wait held here reads this app (`wanted_by_a_wait`).
    Waited { app: BoardApp },
    /// The node's ingress asked this app's control actor for its pointer, and the row's value is the reply
    /// (`asked_at_ingress`).
    AskedAtIngress { app: BoardApp },
    /// A start waits for its app's pointer (`waiting_key`). Each turn takes off every one it read, which wakes it to look
    /// again, as a removal in serve wakes every waiter: one whose node holds a row it can serve under goes on, and one
    /// that still wants more tells both its rows again. So no turn has to work out which waits it may end, and none is
    /// left standing by a Wants row taken off with another start's (grants seed 30).
    Waits,
}

/// What this row asks of the node, if it asks anything. Its app is what the host wrote into its key from a handle.
fn node_signal(key: &[u8], value: &[u8]) -> Option<NodeSignal> {
    let app_after = |row: NodeRow| BoardApp::in_key(key, row);
    let position = position_on_board(value).unwrap_or_default();
    if let Some(app) = app_after(NodeRow::Wants) {
        return Some(NodeSignal::Wants { app, position });
    }
    if let Some(app) = app_after(NodeRow::Counts) {
        return Some(NodeSignal::Counts { app });
    }
    if let Some(app) = BoardApp::under(key, WAITED_ON) {
        return Some(NodeSignal::Waited { app });
    }
    if let Some(app) = BoardApp::under(key, ASKED_AT_INGRESS) {
        return Some(NodeSignal::AskedAtIngress { app });
    }
    if key.starts_with(kind_of(NodeRow::Waiting).as_bytes()) {
        return Some(NodeSignal::Waits);
    }
    if let Some(app) = app_after(NodeRow::Settle) {
        return Some(NodeSignal::Settle { app, at: position });
    }
    app_after(NodeRow::Pass).map(|app| NodeSignal::Pass { app, deploy: position })
}

/// What is still open on one actor, as its node's execution says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenWork {
    /// The messages running or held behind their check.
    pub messages: BTreeSet<u64>,
    /// A run with no caller is running or held.
    pub no_caller: bool,
}

/// What a node's turn reads of the node and its bucket.
pub trait NodeFacts {
    fn now_ms(&self) -> u64;
    /// What is open on each actor held here under this name's start, from a look at the node's execution asked under a
    /// number past `issued_after`, never waiting for it: that number, and what is open, `None` while it is unanswered.
    fn open_under(&self, prefix: &str, issued_after: u64) -> (u64, Option<BTreeMap<String, OpenWork>>);
    /// The actors held here under this name's start.
    fn held_under(&self, prefix: &str) -> Vec<String>;
    /// The actors the bucket holds files of under this name's start, or `None` for a listing not taken whole.
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>>;
}

/// A node's facts for its turn, read through what it reads of itself (`temperd_execution::facts::NodeReads`): its clock,
/// what its execution holds and its store. The rules over those reads are temperd's own (`temperd_execution::facts`), as
/// a production node's `open_under`, `held_under` and `stored_under` run them, so serve and the
/// simulator each hand over only their reads and neither keeps a rule of its own (A1-6).
pub struct FactsOf<'a, R: ?Sized>(pub &'a R);

impl<R: NodeReads + ?Sized> NodeFacts for FactsOf<'_, R> {
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
    fn open_under(&self, prefix: &str, issued_after: u64) -> (u64, Option<BTreeMap<String, OpenWork>>) {
        let looked = self.0.views_answered(issued_after);
        let answered = Answered {
            reads: self.0,
            views: looked.views,
        };
        let open = open_under(&answered, prefix).map(|open| {
            let open = open.into_iter().map(|(actor, open)| {
                let open = OpenWork {
                    messages: open.messages.into_iter().collect(),
                    no_caller: open.no_caller,
                };
                (actor, open)
            });
            open.collect()
        });
        (looked.issued, open)
    }
    fn held_under(&self, prefix: &str) -> Vec<String> {
        held_under(self.0, prefix)
    }
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        let newest = newest_under(self.0, prefix)?;
        Some(newest.into_iter().map(|(actor, _)| actor).collect())
    }
}

/// A node's reads with its execution's answer already in hand, or none: they ask its execution nothing.
struct Answered<'a, R: ?Sized> {
    reads: &'a R,
    views: Option<BTreeMap<String, View>>,
}

impl<R: NodeReads + ?Sized> NodeReads for Answered<'_, R> {
    fn now_ms(&self) -> u64 {
        self.reads.now_ms()
    }
    fn view_of(&self, actor: &str) -> Option<View> {
        self.views.as_ref()?.get(actor).cloned()
    }
    fn views(&self) -> Option<BTreeMap<String, View>> {
        self.views.clone()
    }
    fn of_store(&self, operation: Operation) -> Option<Response> {
        self.reads.of_store(operation)
    }
    fn life(&self) -> Option<Process> {
        self.reads.life()
    }
}

/// What a node asked an actor, for its reply to come back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// What the node wanted when this ask began: a reply says nothing of a position heard after that (the board model's
    /// `each_ask_remembers_what_it_is_from_before`, and its F-2).
    Pointer {
        app: BoardApp,
        wanted: Option<u64>,
    },
    Conversion {
        app: BoardApp,
    },
    /// A hold's or serve's kernel move, at its position, which is asked of this actor again if no reply came.
    Settle {
        app: BoardApp,
        at: u64,
        actor: String,
    },
}

/// A listing of the node's store that a turn asks for one app's background pass. Whoever drives the node makes it off
/// the thread that takes the turns, however long the store takes, and hands back what it found with
/// [`PointerTurns::store_read`]; a later turn takes that up. No ask, reply or swap waits on it: on a production node (1 December
/// 2026) a turn made its reads itself, each queued on the core behind the node's loads, one turn took 152 s, and a
/// deploy was answered and never served.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreRead {
    app: BoardApp,
}

/// What a [`StoreRead`] found: each actor some life stored under the app, or none for a listing not taken whole.
#[derive(Debug)]
pub struct StoreReadAnswer {
    app: BoardApp,
    named: Option<Vec<String>>,
}

impl StoreRead {
    /// Makes this read of the node's store, waiting on the store as long as it takes.
    #[must_use]
    pub fn made(self, facts: &impl NodeFacts) -> StoreReadAnswer {
        let named = facts.stored_under(self.app.prefix());
        StoreReadAnswer { app: self.app, named }
    }

    /// The key prefix of the app it reads for, for whoever drives the node to say.
    #[must_use]
    pub fn app(&self) -> &str {
        self.app.prefix()
    }
}

/// What whoever drives the node does for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeWork {
    /// Send this to this actor, as a call with this node as its caller, and hand back the reply.
    Ask { asked: Asked, actor: String, body: Vec<u8> },
    /// Write this on the node's board.
    Put { key: Vec<u8>, value: Vec<u8> },
    /// Take this off the node's board, which wakes whatever waits on it.
    Remove { key: Vec<u8> },
}

/// A work that a handler began before a swap may still end under its older position.
#[derive(Debug)]
struct Older {
    messages: BTreeSet<u64>,
    no_caller: bool,
}

impl Older {
    fn has_ended(&self, now: &OpenWork) -> bool {
        self.messages.is_disjoint(&now.messages) && !(self.no_caller && now.no_caller)
    }
}

/// A background pass on one app.
#[derive(Debug)]
struct Pass {
    deploy: u64,
    /// A hold's or serve's (S-EVOLVE-15), at `deploy`, rather than a deploy's converters': each actor is asked until it
    /// replies, and the node says once every one has.
    settles: bool,
    due_ms: u64,
    /// Who it has yet to reach, once it has begun.
    left: Option<Vec<String>>,
    /// When its asking of the last one began, while that is out.
    asking_since_ms: Option<u64>,
    /// Its listing is asked of the store and not yet heard.
    listing_out: bool,
    /// It asked the listing out itself, so what comes back was taken after it began.
    listed_by_it: bool,
}

/// What one life of a node knows of one app.
#[derive(Debug, Default)]
struct OnNode {
    adopted: Option<u64>,
    /// The latest position this node has heard it must adopt.
    wants: Option<u64>,
    /// When its asking for the pointer began, while it is out.
    asking_since_ms: Option<u64>,
    ask_again_ms: u64,
    /// A status wait asked for the pointer since the last ask began, which the next ask answers.
    waited: bool,
    older: BTreeMap<String, Older>,
    /// The row was told to move on the last turn, so what is open has yet to be read, once it has.
    drain_unread: bool,
    /// This life was asked for an answer (a Counts row), so a status says how its wait for an older life stands.
    answer_asked: bool,
    passed: Option<u64>,
    pass: Option<Pass>,
    /// A converters' pass a hold's or serve's took the place of, or that was told while one went on, which goes on once
    /// that ends: nothing tells it again.
    owed: Option<Pass>,
    /// The last deploy a pass was begun for in this life.
    pass_of: Option<u64>,
    /// What was said of how the last pointer ask left the node behind, and of a listing not taken whole.
    ask_said: Option<String>,
    listing_said: Option<String>,
}

/// One life of one node's work for its apps' pointers.
#[derive(Debug, Default)]
pub struct Pointers {
    apps: BTreeMap<BoardApp, OnNode>,
    /// When no write an older life of this node signed can still land, on this node's clock: set at this life's first
    /// turn, after the older process ended. No app's answer is given before it.
    older_life_ends_ms: Option<u64>,
    /// The clock at the latest turn, which a status's wait is counted from.
    last_turn_ms: u64,
    /// Lines for whoever drives the node to say, each once until what it says changes.
    said: Vec<String>,
    /// The number of the latest look at the execution asked, and of the latest asked before a turn that moved a row:
    /// what is open is read only from a look asked past that, after the row moved.
    looked: u64,
    open_after: u64,
    /// The store's listings the turns asked, for whoever drives the node to make off the turn, and what they found, for
    /// the next turn to take up.
    store_reads: Vec<StoreRead>,
    heard_reads: Vec<StoreReadAnswer>,
}

impl Pointers {
    /// The reads of the store the turns asked since this was last called, for whoever drives the node to make off the
    /// turn ([`StoreRead::made`]) and hand back with [`Self::store_read`].
    pub fn store_reads(&mut self) -> Vec<StoreRead> {
        core::mem::take(&mut self.store_reads)
    }

    /// What a read of the store found, which the next turn takes up.
    pub fn store_read(&mut self, answer: StoreReadAnswer) {
        self.heard_reads.push(answer);
    }

    /// One turn: what a reply says, then what handlers left on the board, then what is due now.
    pub fn turn(
        &mut self,
        board: &[Row],
        replies: Vec<(Asked, Option<Vec<u8>>)>,
        facts: &impl NodeFacts,
    ) -> Result<Vec<NodeWork>, MachineError> {
        let mut work = Vec::new();
        let now_ms = facts.now_ms();
        self.last_turn_ms = now_ms;
        let older_life_ended = now_ms >= self.life_began(now_ms);
        // Whatever drives the node did the last turn's work before it asked for this one, so a row that turn moved has
        // moved: its drain is read this turn, after every app's ask, so no app's drain holds another's adoption.
        let draining: Vec<BoardApp> = self
            .apps
            .iter_mut()
            .filter_map(|(app, on)| core::mem::take(&mut on.drain_unread).then(|| app.clone()))
            .collect();
        for (asked, reply) in replies {
            self.heard(asked, reply.as_deref(), facts, &mut work)?;
        }
        for (key, value) in board {
            match node_signal(key, value) {
                None => continue,
                Some(NodeSignal::Wants { app, position }) => {
                    let on = self.apps.entry(app).or_default();
                    on.wants = on.wants.max(Some(position));
                }
                Some(NodeSignal::Counts { app }) => self.apps.entry(app).or_default().answer_asked = true,
                Some(NodeSignal::Waited { app }) => self.apps.entry(app).or_default().waited = true,
                // As the turn's own ask's reply is adopted ([`Self::heard`]), but for the ask the turn may have out,
                // whose reply it still hears, and for what the node wants, which a reply asked before it says nothing of.
                Some(NodeSignal::AskedAtIngress { app }) => {
                    let read = ControlReply::from_bytes(value).ok();
                    if let Some((_, position)) = read.as_ref().and_then(ControlReply::pointer_named) {
                        self.apps
                            .entry(app.clone())
                            .or_default()
                            .adopt(&app, value, position, &mut work);
                    }
                }
                Some(NodeSignal::Waits) => {}
                // A converters' pass never takes a hold's or serve's place: it waits as owed until that ends.
                Some(NodeSignal::Pass { app, deploy }) => {
                    let on = self.apps.entry(app).or_default();
                    if on.pass_of.is_none_or(|last| last < deploy) {
                        on.pass_of = Some(deploy);
                        // A listing an older deploy's pass asked is the app's, whatever its deploy: this pass takes it
                        // up when it comes, and asks no second one meanwhile.
                        let listing_out = on.pass.as_ref().is_some_and(|older| older.listing_out);
                        let converting = Pass {
                            deploy,
                            settles: false,
                            due_ms: facts.now_ms().saturating_add(CONVERSION_PASS_AFTER.value().0),
                            left: None,
                            asking_since_ms: None,
                            listing_out,
                            listed_by_it: false,
                        };
                        if on.pass.as_ref().is_some_and(|pass| pass.settles) {
                            on.owed = Some(converting);
                        } else {
                            on.pass = Some(converting);
                        }
                    }
                }
                // A hold or serve goes at once, and takes the place of any converters' pass, which is owed until this
                // ends; once it has reached every actor, a tell of it again finds the node saying so and is not made.
                Some(NodeSignal::Settle { app, at }) => {
                    let on = self.apps.entry(app).or_default();
                    let settling = on.pass.as_ref().is_some_and(|pass| pass.settles && pass.deploy >= at);
                    if !settling {
                        let listing_out = on.pass.as_ref().is_some_and(|older| older.listing_out);
                        if let Some(converting) = on.pass.take().filter(|older| !older.settles) {
                            on.owed = Some(converting);
                        }
                        on.pass = Some(Pass {
                            deploy: at,
                            settles: true,
                            due_ms: facts.now_ms(),
                            left: None,
                            asking_since_ms: None,
                            listing_out,
                            listed_by_it: false,
                        });
                    }
                }
            }
            // Exactly the key read: a newer Wants or Pass is on a key of its own (`told_key`). A repeat of a row with
            // no value loses nothing: a Counts left `answer_asked` set for good, a Waited's ask begins after this, and a
            // start whose Waiting row goes is woken by its going, and tells it again if it still waits.
            work.push(NodeWork::Remove { key: key.clone() });
        }
        for (app, on) in &mut self.apps {
            on.ask_for_the_pointer(app, facts, &mut work);
        }
        // What is open on every actor, in one read of the node's execution and only while a drain is read or waited on:
        // a read for each actor held makes the turn as long as the node is full (a production node, 30 November).
        // A read not answered in time says nothing of what is open: a drain is read again next turn, and no entry ends.
        // The turn never waits on the execution for it: the look stays out and is read on a later turn once answered, so
        // a slow execution holds only the drains and answers that need it, never an app's ask or swap (a production node at
        // ed0e5d7af1, 30 November: a turn waiting 60 s on each read took 124 s, and 51 of 52 apps went unadopted). A look
        // asked before a row moved says nothing of what ran after it, so only one asked since counts.
        let waiting = !draining.is_empty() || self.apps.values().any(|on| !on.older.is_empty());
        let open = if waiting {
            let (issued, open) = facts.open_under("", self.open_after);
            self.looked = self.looked.max(issued);
            open
        } else {
            Some(BTreeMap::new())
        };
        for app in &draining {
            if let Some(on) = self.apps.get_mut(app) {
                match &open {
                    Some(open) => on.read_what_is_open(app, open),
                    None => on.drain_unread = true,
                }
            }
        }
        for StoreReadAnswer { app, named } in core::mem::take(&mut self.heard_reads) {
            if let Some(on) = self.apps.get_mut(&app) {
                on.pass_listing_heard(&app, named, now_ms, &mut self.said);
            }
        }
        for (app, on) in &mut self.apps {
            on.give_the_answer(app, open.as_ref(), older_life_ended, &mut work);
            on.go_on_with_the_pass(app, now_ms, &mut self.store_reads, &mut work);
        }
        let rows = key_of(NodeRow::Pointer, "");
        if work
            .iter()
            .any(|one| matches!(one, NodeWork::Put { key, .. } if key.starts_with(&rows)))
        {
            self.open_after = self.looked;
        }
        Ok(work)
    }

    /// When no write of an older life can still land, set the first time this life asks (`older_life_ends_ms`).
    fn life_began(&mut self, now_ms: u64) -> u64 {
        *self
            .older_life_ends_ms
            .get_or_insert_with(|| now_ms.saturating_add(older_life_uploads_land_within_ms()))
    }

    fn heard(
        &mut self,
        asked: Asked,
        reply: Option<&[u8]>,
        facts: &impl NodeFacts,
        work: &mut Vec<NodeWork>,
    ) -> Result<(), MachineError> {
        match asked {
            Asked::Pointer { app, wanted } => {
                let on = self.apps.entry(app.clone()).or_default();
                let (now_ms, since) = (facts.now_ms(), on.asking_since_ms.take());
                let took_ms = now_ms.saturating_sub(since.unwrap_or(now_ms));
                let read = reply.map(ControlReply::from_bytes).transpose()?;
                let named = read.as_ref().and_then(ControlReply::pointer_named);
                if let (Some(body), Some((_, position))) = (reply, named) {
                    on.adopt(&app, body, position, work);
                    // A position ahead of a read begun after it was heard was never committed: nothing is owed.
                    if on.wants > on.adopted && on.wants <= wanted {
                        on.wants = None;
                    }
                } else {
                    on.ask_again_ms = facts.now_ms().saturating_add(POINTER_ASK_AGAIN.value().0);
                }
                // Kinds only, never a reason's text or a body, and said once until they change.
                let behind = (on.wants > on.adopted).then(|| {
                    let kind = |shown: String| shown.split([' ', '(', '{']).next().unwrap_or_default().to_owned();
                    let ended = match &read {
                        Some(ControlReply::Refused { reason }) => format!("Refused:{}", kind(format!("{reason:?}"))),
                        Some(other) => kind(format!("{other:?}")),
                        None => String::from("no reply"),
                    };
                    let (control, at, of) = (app.control(), on.adopted, on.wants);
                    format!("pointers: {control} answered {ended}, at {at:?} of {of:?}")
                });
                if let Some(line) = on_change(&mut on.ask_said, behind) {
                    self.said.push(format!("{line}, {took_ms} ms after it was asked"));
                }
            }
            Asked::Conversion { app } => {
                let on = self.apps.entry(app).or_default();
                if let Some(pass) = &mut on.pass {
                    pass.asking_since_ms = None;
                }
            }
            // No reply, as when its node had yet to adopt the hold and turned the move away, is asked again a
            // `POINTER_ASK_AGAIN` later, of the pass the ask was made for, after every other actor it has yet to reach.
            Asked::Settle { app, at, actor } => {
                let on = self.apps.entry(app).or_default();
                if let Some(pass) = on.pass.as_mut().filter(|pass| pass.settles && pass.deploy == at) {
                    pass.asking_since_ms = None;
                    if let Some(left) = pass.left.as_mut().filter(|_| reply.is_none()) {
                        left.insert(0, actor);
                        pass.due_ms = facts.now_ms().saturating_add(POINTER_ASK_AGAIN.value().0);
                    }
                }
            }
        }
        Ok(())
    }
}

impl OnNode {
    /// The swap: from here on, every handler started runs under this. What may have decided under an older position
    /// is what is open on the app's actors once the row has moved, and hooks that waited for a first read can go on.
    fn adopt(&mut self, app: &BoardApp, body: &[u8], position: u64, work: &mut Vec<NodeWork>) {
        if self.adopted.is_some_and(|adopted| adopted >= position) {
            return;
        }
        let swapped = self.adopted.is_some();
        self.adopted = Some(position);
        work.push(NodeWork::Put {
            key: key_of(NodeRow::Pointer, app.prefix()),
            value: body.to_vec(),
        });
        self.drain_unread |= swapped;
    }

    /// What is open now, on a turn after the one that moved the row, may have read the old row. What starts from here on
    /// reads the new one.
    fn read_what_is_open(&mut self, app: &BoardApp, open: &BTreeMap<String, OpenWork>) {
        let control = app.control();
        let held = open
            .iter()
            .filter(|(actor, _)| actor.starts_with(app.prefix()) && **actor != control);
        for (actor, open) in held {
            if !open.messages.is_empty() || open.no_caller {
                let older = Older {
                    messages: open.messages.clone(),
                    no_caller: open.no_caller,
                };
                self.older.insert(actor.clone(), older);
            }
        }
    }

    fn ask_for_the_pointer(&mut self, app: &BoardApp, facts: &impl NodeFacts, work: &mut Vec<NodeWork>) {
        let now_ms = facts.now_ms();
        let behind = self.wants > self.adopted;
        let asked_lately = self
            .asking_since_ms
            .is_some_and(|since| now_ms < since.saturating_add(POINTER_ASK_LASTS.value().0));
        // A wait's ask waits for one already out, which may have begun before what the wait read was committed.
        if !(behind || self.waited) || asked_lately || now_ms < self.ask_again_ms {
            return;
        }
        let Ok(body) = ControlRequest::Pointer.to_bytes() else {
            return;
        };
        self.waited = false;
        self.asking_since_ms = Some(now_ms);
        work.push(NodeWork::Ask {
            asked: Asked::Pointer {
                app: app.clone(),
                wanted: self.wants,
            },
            actor: app.control(),
            body,
        });
    }

    /// A deploy is answered once what ran under older positions has ended and no older life can write.
    fn give_the_answer(
        &mut self,
        app: &BoardApp,
        open: Option<&BTreeMap<String, OpenWork>>,
        older_life_ended: bool,
        work: &mut Vec<NodeWork>,
    ) {
        // A run with no caller seen not running has ended: one running at a later look is a newer one, such as a
        // timer's, which no answer waits on, so an actor whose timers keep it busy cannot hold its app's answer. An
        // actor not held has nothing open. With no read answered in time, every entry waits.
        if let Some(open) = open {
            self.older.retain(|actor, older| {
                let now = open.get(actor).cloned().unwrap_or_default();
                older.no_caller &= now.no_caller;
                !older.has_ended(&now)
            });
        }
        let Some(adopted) = self.adopted else {
            return;
        };
        if !self.drain_unread
            && self.older.is_empty()
            && older_life_ended
            && self.passed.is_none_or(|passed| passed < adopted)
        {
            self.passed = Some(adopted);
            work.push(NodeWork::Put {
                key: barrier_key(app),
                value: adopted.to_be_bytes().to_vec(),
            });
        }
    }

    fn go_on_with_the_pass(
        &mut self,
        app: &BoardApp,
        now_ms: u64,
        asked: &mut Vec<StoreRead>,
        work: &mut Vec<NodeWork>,
    ) {
        let Some(pass) = &mut self.pass else {
            return;
        };
        let asked_lately = pass
            .asking_since_ms
            .is_some_and(|since| now_ms < since.saturating_add(POINTER_ASK_LASTS.value().0));
        let waits = asked_lately || pass.listing_out || now_ms < pass.due_ms;
        if waits || self.adopted.is_none_or(|adopted| adopted < pass.deploy) {
            return;
        }
        let Some(left) = &mut pass.left else {
            pass.listing_out = true;
            pass.listed_by_it = true;
            asked.push(StoreRead { app: app.clone() });
            return;
        };
        let Some(actor) = left.pop() else {
            if pass.settles {
                work.push(NodeWork::Put {
                    key: settled_key(app),
                    value: pass.deploy.to_be_bytes().to_vec(),
                });
            }
            // A converters' pass this one took the place of goes on, its listing asked again if it had one out.
            self.pass = self.owed.take().map(|owed| Pass {
                listing_out: false,
                ..owed
            });
            return;
        };
        pass.asking_since_ms = Some(now_ms);
        let (cause, asked) = if pass.settles {
            let asked = Asked::Settle {
                app: app.clone(),
                at: pass.deploy,
                actor: actor.clone(),
            };
            (KernelCause::Hold { at: pass.deploy }, asked)
        } else {
            (
                KernelCause::Conversion { deploy: pass.deploy },
                Asked::Conversion { app: app.clone() },
            )
        };
        work.push(NodeWork::Ask {
            asked,
            actor,
            body: KernelMove { cause }.to_bytes(),
        });
    }

    /// The pass's listing, heard: whom it asks, or none for a listing not taken whole, asked again a
    /// `POINTER_ASK_AGAIN` later.
    fn pass_listing_heard(&mut self, app: &BoardApp, named: Option<Vec<String>>, now_ms: u64, said: &mut Vec<String>) {
        listing_said(app.prefix(), named.is_none(), &mut self.listing_said, said);
        let Some(pass) = &mut self.pass else {
            return;
        };
        pass.listing_out = false;
        // A hold's or serve's listing is one taken after the hold was made, so every actor made before it is in it: one
        // an older pass asked is let go, and the next turn asks again.
        if pass.settles && !pass.listed_by_it {
            return;
        }
        let control = app.control();
        // An app's app-wide index is a view of its records' logs, written only by its feed, and arms no timer.
        // Only bare `INDEX_ACTOR` is skipped here so apps declaring a record literally named `"index"` never skip
        // settling their `index-<id>` record actors; per-record index actors answer settle moves directly in the
        // kernel (`MoveMachine::run_kernel_move`).
        let index = pass.settles.then(|| format!("{}{INDEX_ACTOR}", app.prefix()));
        let taken = |actor: &String| *actor != control && Some(actor) != index.as_ref();
        pass.left = named.map(|actors| actors.into_iter().filter(taken).collect());
        if pass.left.is_none() {
            pass.due_ms = now_ms.saturating_add(POINTER_ASK_AGAIN.value().0);
        }
    }
}

/// What there is to say now, unless it was said last: a line is said once, until it changes.
fn on_change(said_now: &mut Option<String>, now: Option<String>) -> Option<String> {
    let changed = *said_now != now;
    *said_now = now;
    said_now.clone().filter(|_| changed)
}

/// That a listing of the prefix `of` was not taken whole, said once until that changes.
fn listing_said(of: &str, short: bool, last: &mut Option<String>, said: &mut Vec<String>) {
    let line = format!("pointers: a listing of {of} was not taken whole");
    said.extend(on_change(last, short.then_some(line)));
}

/// One life of a node's turns at its apps' pointers, as a node's program takes them: `temper-serve`'s, and the
/// simulator's on each of its nodes. A turn reads the board and, unless the board is empty and nothing asked has come
/// back, what the node says of its actors ([`Pointers::turn`]). Its work then goes in order, each ask waited out before
/// the next work and its reply kept for the next turn, and the next turn begins [`POINTER_TURN_EVERY`] after this one
/// ends. Nothing here does I/O: whoever drives the node does each work as [`Self::next_work`] hands it over.
#[derive(Debug, Default)]
pub struct PointerTurns {
    pointers: Pointers,
    replies: Vec<(Asked, Option<Vec<u8>>)>,
    work: VecDeque<NodeWork>,
    /// The ask out now, whose reply the next turn hears.
    asking: Option<Asked>,
}

impl PointerTurns {
    /// A turn begins, on what the board holds now. A board with nothing on it, and nothing heard since the last turn,
    /// has nothing to do, unless a position is wanted past what is adopted: a failed ask's retry is still owed.
    pub fn begin(&mut self, board: &[Row], facts: &impl NodeFacts) -> Result<(), MachineError> {
        // A life's first begin, which its driver makes as the node starts, empty board or not, starts its wait for an
        // older life's writes: from a later one, a deploy asked long after a restart would wait for nothing.
        let now_ms = facts.now_ms();
        self.pointers.life_began(now_ms);
        self.pointers.last_turn_ms = now_ms;
        let behind = self.pointers.apps.values().any(|on| on.wants > on.adopted);
        if board.is_empty() && self.replies.is_empty() && self.pointers.heard_reads.is_empty() && !behind {
            return Ok(());
        }
        let heard = core::mem::take(&mut self.replies);
        // After any work still left: serve and the simulator begin only once a turn's work is done, and a driver that
        // begins sooner, as the model ties do to take up their reads, loses none of it.
        self.work.extend(self.pointers.turn(board, heard, facts)?);
        Ok(())
    }

    /// The turn's next work, in its order, for whoever drives the node to do now. An ask is out until [`Self::heard`]
    /// is told how it ended, and nothing more comes until then. `None` once the turn has done its work, or while an ask
    /// is out.
    pub fn next_work(&mut self) -> Option<NodeWork> {
        if self.asking.is_some() {
            return None;
        }
        let work = self.work.pop_front()?;
        if let NodeWork::Ask { asked, .. } = &work {
            self.asking = Some(asked.clone());
        }
        Some(work)
    }

    /// How the ask out now ended: its reply, or none.
    pub fn heard(&mut self, reply: Option<Vec<u8>>) {
        if let Some(asked) = self.asking.take() {
            self.replies.push((asked, reply));
        }
    }

    /// The store's listings the turns asked since this was last called, for whoever drives the node to make off the
    /// thread that takes the turns ([`StoreRead::made`]) and hand back with [`Self::store_read`]. Each app has at most
    /// one pass's listing out at a time, and its pass goes on only once it is handed back.
    pub fn store_reads(&mut self) -> Vec<StoreRead> {
        self.pointers.store_reads()
    }

    /// What a read of the store found, which the next turn takes up.
    pub fn store_read(&mut self, answer: StoreReadAnswer) {
        self.pointers.store_read(answer);
    }

    /// How this life's wait for an older life stands for each app it was asked a deploy's answer of, by the app's key
    /// prefix, as of the latest turn, for a status to say (`temper_kernel::status::OlderLife`).
    #[must_use]
    pub fn older_lives(&self) -> Vec<(String, OlderLife)> {
        let (ends_ms, now_ms) = (
            self.pointers.older_life_ends_ms.unwrap_or_default(),
            self.pointers.last_turn_ms,
        );
        let asked = self.pointers.apps.iter().filter(|(_, on)| on.answer_asked);
        asked
            .map(|(app, on)| {
                let look = OlderLife {
                    left_ms: ends_ms.saturating_sub(now_ms),
                    older_work: u64::try_from(on.older.len()).unwrap_or(u64::MAX),
                };
                (app.prefix().to_owned(), look)
            })
            .collect()
    }

    /// What the turns so far had to say, for whoever drives the node to say it.
    pub fn said(&mut self) -> Vec<String> {
        core::mem::take(&mut self.pointers.said)
    }

    /// Whether a pointer ask's reply waits for a turn to hear it: whoever drives the node begins that turn at once, not
    /// a [`POINTER_TURN_EVERY`] later, so a pointer is adopted as soon as its reply comes. A pass's replies wait as ever,
    /// so a pass asks its actors no faster than a turn apart.
    #[must_use]
    pub fn has_heard(&self) -> bool {
        self.replies
            .iter()
            .any(|(asked, _)| matches!(asked, Asked::Pointer { .. }))
    }

    /// Whether the turn begun has work left or an ask out.
    #[must_use]
    pub fn is_turning(&self) -> bool {
        self.asking.is_some() || !self.work.is_empty()
    }

    /// Whether the turn's work left moves a row of the board.
    #[must_use]
    pub fn moves_a_row(&self) -> bool {
        self.work.iter().any(|one| matches!(one, NodeWork::Put { .. }))
    }

    /// How long after a turn ends the next begins, in milliseconds on the node's clock.
    #[must_use]
    pub const fn every_ms() -> u64 {
        POINTER_TURN_EVERY.value().0
    }
}
