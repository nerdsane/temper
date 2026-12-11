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
//!   its first answer for an app, each actor an older life still names has been claimed and its first snapshot
//!   stored, which puts that write where no restore reads it. Being asked for an answer is what starts this, an actor
//!   no one asks for included: one whole listing, a load of each actor still named, and an owner read for each one left
//!   at each look.
//! - The background pass. Under a bundle with converters, once it has had time to answer, this asks each actor of
//!   the app in turn to commit its conversion, one at a time, so a record no one moves gets there too. An actor that
//!   can't be reached is left for its next move, and for the pass of this node's next life.
//!
//! All of this is for one node. Beyond one node the barrier waits on Sesh's answer (S-CLUSTER-01).

use core::ops::Bound;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use temper_kernel::commit::{KernelCause, KernelMove};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, position_on_board};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle};
use temper_kernel::status::OlderLife;
use temper_kernel::{MachineError, NodeRow, Row};
use temperd_execution::facts::{NodeReads, Standing as Stands, barrier_standing, held_under, newest_under, open_work};

use temper_ir::limits::{
    CONVERSION_PASS_AFTER, OLDER_LIFE_READS_PER_TURN, POINTER_ASK_AGAIN, POINTER_ASK_LASTS, POINTER_TURN_EVERY,
};

/// How a row of each kind starts its key.
const fn kind_of(row: NodeRow) -> &'static str {
    match row {
        NodeRow::Pointer => "pointer:",
        NodeRow::Barrier => "barrier:",
        NodeRow::Wants => "wants:",
        NodeRow::Counts => "counts:",
        NodeRow::Pass => "pass:",
        NodeRow::Waiting => "waiting:",
        NodeRow::WaitsForGrants => "unheard:",
    }
}

fn key_of(row: NodeRow, under: &str) -> Vec<u8> {
    format!("{}{under}", kind_of(row)).into_bytes()
}

/// A row whose value is a position: its key ends with [`AT_POSITION`] and that position ([`told_key`]).
const fn keyed_by_value(row: NodeRow) -> bool {
    matches!(row, NodeRow::Wants | NodeRow::Pass)
}

/// What ends the app in the key of a row keyed by value, as no app's prefix holds it.
const AT_POSITION: char = '@';

/// How a row a status wait puts on its node's board starts its key: no handler names one, as no machine reads it.
const WAITED_ON: &str = "waited:";

/// The row a status wait held on this node puts on its board for an app it reads (decision 221, DST-FINDINGS 282): the
/// node's next turn takes it off, and asks the app's control actor for its pointer once, and adopts what the reply
/// names if it is past what the node has adopted, which moves what the wait reads (`temper_api::StatusMoved::Adopted`).
/// It keeps nothing past that ask, so no ask is made again for it, whatever the reply. The app is named by its key
/// prefix, as the status read found it in its tenant's log, which starts its actors' names and the rows this board keeps
/// for it. Its value says nothing.
#[must_use]
pub fn wanted_by_a_wait(prefix: &str) -> Row {
    (format!("{WAITED_ON}{prefix}").into_bytes(), Vec::new())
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
        NodeRow::Pointer | NodeRow::Barrier | NodeRow::Wants | NodeRow::Counts | NodeRow::Pass => {
            key_of(row, &actor.app().app_key_prefix())
        }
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
    /// A status wait held here reads this app (`wanted_by_a_wait`).
    Waited { app: BoardApp },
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
    if key.starts_with(kind_of(NodeRow::Waiting).as_bytes()) {
        return Some(NodeSignal::Waits);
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

/// How an actor stands in the bucket, as far as an older life goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// No owner record names a holder, so it was handed off clean.
    Clean,
    /// The current local or live sibling claim has a stored snapshot, held in memory or not.
    Stored,
    /// This life holds it under the epoch its owner record names, and its first snapshot there is on its way.
    Claimed,
    /// A holder other than this life is named, this life's claim has no snapshot stored and is not held, or the store
    /// did not say.
    Older,
}

/// What a node's turn reads of the node and its bucket.
pub trait NodeFacts {
    fn now_ms(&self) -> u64;
    /// What is open on this actor now.
    fn open_work(&self, actor: &str) -> OpenWork;
    /// The actors held here under this name's start.
    fn held_under(&self, prefix: &str) -> Vec<String>;
    /// The actors the bucket holds files of under this name's start, or `None` for a listing not taken whole.
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>>;
    fn standing(&self, actor: &str) -> Standing;
    /// A live sibling that must seal the claim is returned separately. Other
    /// readers can keep reporting the four original kinds of standing.
    fn barrier_standing(&self, actor: &str) -> Result<Standing, temperd_ownership::Process> {
        Ok(self.standing(actor))
    }
}

/// A node's facts for its turn, read through what it reads of itself (`temperd_execution::facts::NodeReads`): its clock,
/// what its execution holds and its store. The rules over those reads are temperd's own (`temperd_execution::facts`), as
/// a production node's `Node::open_work`, `held_under`, `stored_under` and `standing` run them, so serve and the
/// simulator each hand over only their reads and neither keeps a rule of its own (A1-6).
pub struct FactsOf<'a, R: ?Sized>(pub &'a R);

impl<R: NodeReads + ?Sized> NodeFacts for FactsOf<'_, R> {
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
    fn open_work(&self, actor: &str) -> OpenWork {
        let open = open_work(self.0, actor);
        OpenWork {
            messages: open.messages.into_iter().collect(),
            no_caller: open.no_caller,
        }
    }
    fn held_under(&self, prefix: &str) -> Vec<String> {
        held_under(self.0, prefix)
    }
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        let newest = newest_under(self.0, prefix)?;
        Some(newest.into_iter().map(|(actor, _)| actor).collect())
    }
    fn standing(&self, actor: &str) -> Standing {
        self.barrier_standing(actor).unwrap_or(Standing::Older)
    }
    fn barrier_standing(&self, actor: &str) -> Result<Standing, temperd_ownership::Process> {
        barrier_standing(self.0, actor).map(|stands| match stands {
            Stands::Clean => Standing::Clean,
            Stands::Stored => Standing::Stored,
            Stands::Claimed => Standing::Claimed,
            Stands::Older => Standing::Older,
        })
    }
}

/// What a node asked an actor, for its reply to come back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// What the node wanted when this ask began: a reply says nothing of a position heard after that (the board model's
    /// `each_ask_remembers_what_it_is_from_before`, and its F-2).
    Pointer { app: BoardApp, wanted: Option<u64> },
    /// Completion of background deploy work for this app. Both a conversion
    /// and a read to activate an older claim discard the reply body.
    Conversion { app: BoardApp },
}

/// What whoever drives the node does for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeWork {
    /// Send this to this actor, as a call with this node as its caller, and hand back the reply.
    Ask { asked: Asked, actor: String, body: Vec<u8> },
    /// Load this actor, with no message.
    Load { actor: String },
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
    due_ms: u64,
    /// Who it has yet to reach, once it has begun.
    left: Option<Vec<String>>,
    /// When its asking of the last one began, while that is out.
    asking_since_ms: Option<u64>,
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
    /// This life was asked for an answer (a Counts row), so it looks at the older life until that settles.
    answer_asked: bool,
    /// Once a listing was taken whole, each actor an older life named not yet seen `Clean` or `Stored`. Empty once no
    /// older life's write can still land for this app.
    older_life: Option<BTreeSet<String>>,
    look_again_ms: u64,
    passed: Option<u64>,
    pass: Option<Pass>,
    /// The last deploy a pass was begun for in this life.
    pass_of: Option<u64>,
    /// The last actor a look read, while a look at the older life has more to read.
    look_from: Option<String>,
    /// How many actors the latest look read `Claimed` and `Older`, so far while it goes on, for a status to say.
    read_claimed: u64,
    read_older: u64,
    /// What was said of how the last pointer ask left the node behind, and of a listing not taken whole.
    ask_said: Option<String>,
    listing_said: Option<String>,
}

/// One life of one node's work for its apps' pointers.
#[derive(Debug, Default)]
pub struct Pointers {
    apps: BTreeMap<BoardApp, OnNode>,
    /// Lines for whoever drives the node to say, each once until what it says changes.
    said: Vec<String>,
}

impl Pointers {
    /// One turn: what a reply says, then what handlers left on the board, then what is due now.
    pub fn turn(
        &mut self,
        board: &[Row],
        replies: Vec<(Asked, Option<Vec<u8>>)>,
        facts: &impl NodeFacts,
    ) -> Result<Vec<NodeWork>, MachineError> {
        let mut work = Vec::new();
        // Whatever drives the node did the last turn's work before it asked for this one, so a row that turn moved has moved.
        for (app, on) in &mut self.apps {
            on.read_what_is_open(app, facts);
        }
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
                Some(NodeSignal::Waits) => {}
                Some(NodeSignal::Pass { app, deploy }) => {
                    let on = self.apps.entry(app).or_default();
                    if on.pass_of.is_none_or(|last| last < deploy) {
                        on.pass_of = Some(deploy);
                        on.pass = Some(Pass {
                            deploy,
                            due_ms: facts.now_ms().saturating_add(CONVERSION_PASS_AFTER.value().0),
                            left: None,
                            asking_since_ms: None,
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
        // No look while any app's pointer ask is out or due, or a pointer moves: the turn's reads come before its work.
        // Not while one backs off after a failed ask: a control actor failing for good would hold every answer. The
        // slip: a backing-off app's retry waits at most one turn's `OLDER_LIFE_READS_PER_TURN` reads, as that limit
        // states.
        let now_ms = facts.now_ms();
        let moves = |one: &NodeWork| matches!(one, NodeWork::Ask { .. } | NodeWork::Put { .. });
        let asking = |on: &OnNode| on.wants > on.adopted && (on.asking_since_ms.is_some() || now_ms >= on.ask_again_ms);
        let swaps = self.apps.values().any(asking) || work.iter().any(moves);
        let mut reads = usize::try_from(OLDER_LIFE_READS_PER_TURN.value().0).unwrap_or(usize::MAX);
        // The reads are shared among the apps looking now, each taking its part of what the apps before it left, so an
        // app's answer waits on its own size and not on the apps before it (a production node, 30 November: a look at Arni Ops'
        // 14,500 actors took every turn's reads, and Axia's and Pulse's answers waited on all of them).
        let mut looking = self.apps.values().filter(|on| !swaps && on.looks_now(now_ms)).count();
        for (app, on) in &mut self.apps {
            let mut asked_peer = false;
            if !swaps && on.looks_now(now_ms) {
                let share = reads.div_ceil(looking.max(1));
                let mut left = share;
                asked_peer = on.look_at_the_older_life(app, facts, &mut left, &mut self.said, &mut work);
                reads = reads.saturating_sub(share.saturating_sub(left));
                looking = looking.saturating_sub(1);
            }
            on.give_the_answer(app, facts, &mut work);
            if !asked_peer {
                on.go_on_with_the_pass(app, facts, &mut self.said, &mut work)?;
            }
        }
        Ok(work)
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
                if let (Some(body), Some(ControlReply::Pointer { position, .. })) = (reply, &read) {
                    on.adopt(&app, body, *position, work);
                    // A position ahead of a read begun after it was heard was never committed: nothing is owed.
                    if on.wants > on.adopted && on.wants <= wanted {
                        on.wants = None;
                    }
                } else {
                    on.ask_again_ms = facts.now_ms().saturating_add(POINTER_ASK_AGAIN.value().0);
                }
                // Kinds only, never a reason's text or a body (a Forum post), and said once until they change.
                let behind = (on.wants > on.adopted).then(|| {
                    let kind = |shown: String| shown.split([' ', '(', '{']).next().unwrap_or_default().to_owned();
                    let ended = match &read {
                        Some(ControlReply::Refused { reason }) => format!("Refused/{}", kind(format!("{reason:?}"))),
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
    fn read_what_is_open(&mut self, app: &BoardApp, facts: &impl NodeFacts) {
        if !std::mem::take(&mut self.drain_unread) {
            return;
        }
        let control = app.control();
        for actor in facts
            .held_under(app.prefix())
            .into_iter()
            .filter(|actor| *actor != control)
        {
            let open = facts.open_work(&actor);
            if !open.messages.is_empty() || open.no_caller {
                let older = Older {
                    messages: open.messages,
                    no_caller: open.no_caller,
                };
                self.older.insert(actor, older);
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

    /// Each actor an older life still names is loaded, at each look until a snapshot under this life's claim of it is
    /// stored, since a load the node turned away or an actor let go before it stored leaves it named still; and the
    /// answer waits until each is `Clean` or so stored. A look reads the store for each actor left, and an app can
    /// hold 24,000, so a turn reads at most `OLDER_LIFE_READS_PER_TURN` and the next goes on from there; a look begins
    /// again a `POINTER_ASK_AGAIN` after the last one ended, never while a pointer ask is out or due (on a production node the
    /// row stayed 6 minutes behind a deploy while one turn read).
    /// Returns whether a routed read took this turn's background ask for the app.
    fn look_at_the_older_life(
        &mut self,
        app: &BoardApp,
        facts: &impl NodeFacts,
        reads: &mut usize,
        said: &mut Vec<String>,
        work: &mut Vec<NodeWork>,
    ) -> bool {
        if !self.looks_now(facts.now_ms()) || *reads == 0 {
            return false;
        }
        if self.older_life.is_none() {
            *reads = reads.saturating_sub(1);
            self.older_life = listed(app.prefix(), facts, &mut self.listing_said, said).map(BTreeSet::from_iter);
        }
        let Some(left) = &mut self.older_life else {
            self.look_again_ms = facts.now_ms().saturating_add(POINTER_ASK_AGAIN.value().0);
            return false;
        };
        let from = self.look_from.take();
        if from.is_none() {
            (self.read_claimed, self.read_older) = (0, 0);
        }
        let next: Vec<String> = left
            .range::<String, _>((
                from.as_ref().map_or(Bound::Unbounded, Bound::Excluded),
                Bound::Unbounded,
            ))
            .take(*reads)
            .cloned()
            .collect();
        let ended = next.len() < *reads;
        for actor in next {
            *reads = reads.saturating_sub(1);
            match facts.barrier_standing(&actor) {
                Ok(Standing::Clean | Standing::Stored) => _ = left.remove(&actor),
                Ok(Standing::Claimed) => self.read_claimed = self.read_claimed.saturating_add(1),
                Err(_) => {
                    self.read_older = self.read_older.saturating_add(1);
                    self.look_from = Some(actor.clone());
                    // Both background asks use the same completion tag. Never
                    // issue a peer read over an outstanding conversion.
                    if self.pass.as_ref().is_some_and(|pass| pass.asking_since_ms.is_some()) {
                        return false;
                    }
                    work.push(NodeWork::Ask {
                        asked: Asked::Conversion { app: app.clone() },
                        actor,
                        body: temper_kernel::commit::index::rows_ask(),
                    });
                    // At most one routed read per app per turn. Resume past it,
                    // even on refusal, and revisit it on the next sweep.
                    return true;
                }
                Ok(Standing::Older) => {
                    self.read_older = self.read_older.saturating_add(1);
                    work.push(NodeWork::Load { actor: actor.clone() });
                }
            }
            self.look_from = Some(actor);
        }
        if ended {
            self.look_from = None;
            // The answer is asked again every 2 s, so a look each second after the last ended answers it no later.
            self.look_again_ms = facts.now_ms().saturating_add(POINTER_ASK_AGAIN.value().0);
        }
        false
    }

    /// Whether a look at the older life goes on now, or begins: its answer is asked, the older life is not yet settled,
    /// and a look is part way or due again.
    fn looks_now(&self, now_ms: u64) -> bool {
        let due = self.look_from.is_some() || now_ms >= self.look_again_ms;
        let settled = self.older_life.as_ref().is_some_and(BTreeSet::is_empty);
        self.answer_asked && !settled && due
    }

    /// A deploy is answered once what ran under older positions has ended and no older life can write.
    fn give_the_answer(&mut self, app: &BoardApp, facts: &impl NodeFacts, work: &mut Vec<NodeWork>) {
        // A run with no caller seen not running has ended: one running at a later look is a newer one, such as a
        // timer's, which no answer waits on, so an actor whose timers keep it busy cannot hold its app's answer.
        self.older.retain(|actor, older| {
            let now = facts.open_work(actor);
            older.no_caller &= now.no_caller;
            !older.has_ended(&now)
        });
        let Some(adopted) = self.adopted else {
            return;
        };
        if !self.drain_unread
            && self.older.is_empty()
            && self.older_life.as_ref().is_some_and(BTreeSet::is_empty)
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
        facts: &impl NodeFacts,
        said: &mut Vec<String>,
        work: &mut Vec<NodeWork>,
    ) -> Result<(), MachineError> {
        let Some(pass) = &mut self.pass else {
            return Ok(());
        };
        let now_ms = facts.now_ms();
        let asked_lately = pass
            .asking_since_ms
            .is_some_and(|since| now_ms < since.saturating_add(POINTER_ASK_LASTS.value().0));
        if asked_lately || now_ms < pass.due_ms || self.adopted.is_none_or(|adopted| adopted < pass.deploy) {
            return Ok(());
        }
        if pass.left.is_none() {
            let control = app.control();
            let actors = listed(app.prefix(), facts, &mut self.listing_said, said);
            pass.left = actors.map(|actors| actors.into_iter().filter(|actor| *actor != control).collect());
        }
        let Some(left) = &mut pass.left else {
            // Again a `POINTER_ASK_AGAIN` later, not each turn: a listing pages the store, and the turn's asks wait.
            pass.due_ms = now_ms.saturating_add(POINTER_ASK_AGAIN.value().0);
            return Ok(());
        };
        let Some(actor) = left.pop() else {
            self.pass = None;
            return Ok(());
        };
        pass.asking_since_ms = Some(now_ms);
        let cause = KernelCause::Conversion { deploy: pass.deploy };
        work.push(NodeWork::Ask {
            asked: Asked::Conversion { app: app.clone() },
            actor,
            body: KernelMove { cause }.to_bytes(),
        });
        Ok(())
    }
}

/// What there is to say now, unless it was said last: a line is said once, until it changes.
fn on_change(said_now: &mut Option<String>, now: Option<String>) -> Option<String> {
    let changed = *said_now != now;
    *said_now = now;
    said_now.clone().filter(|_| changed)
}

/// What some life stored under the prefix `of`, or none for a listing not taken whole, said once until that changes.
fn listed(of: &str, facts: &impl NodeFacts, last: &mut Option<String>, said: &mut Vec<String>) -> Option<Vec<String>> {
    let named = facts.stored_under(of);
    let short = format!("pointers: a listing of {of} was not taken whole");
    said.extend(on_change(last, named.is_none().then_some(short)));
    named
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
        let behind = self.pointers.apps.values().any(|on| on.wants > on.adopted);
        if board.is_empty() && self.replies.is_empty() && !behind {
            return Ok(());
        }
        let heard = core::mem::take(&mut self.replies);
        self.work = self.pointers.turn(board, heard, facts)?.into();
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
            let reply = if matches!(asked, Asked::Conversion { .. }) {
                None
            } else {
                reply
            };
            self.replies.push((asked, reply));
        }
    }

    /// How this life looks at an older life for each app it was asked a deploy's answer of, by the app's key prefix,
    /// for a status to say (`temper_kernel::status::OlderLife`).
    #[must_use]
    pub fn older_lives(&self) -> Vec<(String, OlderLife)> {
        let asked = self.pointers.apps.iter().filter(|(_, on)| on.answer_asked);
        asked
            .map(|(app, on)| {
                let left = on
                    .older_life
                    .as_ref()
                    .map(|left| u64::try_from(left.len()).unwrap_or(u64::MAX));
                let look = OlderLife {
                    left,
                    claimed: on.read_claimed,
                    older: on.read_older,
                    looking: on.look_from.is_some(),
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
