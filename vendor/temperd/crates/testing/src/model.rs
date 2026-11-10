//! `models/actor_requests.qnt`'s transfer on a real cluster, with each of the model's steps as one call. Rust does many things for
//! one model step, so each call here holds everything else back and runs one step's real pieces to their end: real frames and
//! answers, the real `Requests` and `Dispatch`, real uploads and ownership checks.
//!
//! [`drive`] follows a trace of the model on this and compares every field. [`journal`] runs this with no model at all, and writes
//! down what it saw for the model to judge.
//!
//! What a step cannot do on a real cluster is left out of the traces, and `models/actor_requests_mbt.qnt` says why for each.
use crate::{Pending, Sim, TestCluster, Waits, schedule::frame_tag};
use prost::{Message as _, Name};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use temperd::{
    Actor, ActorRef, CallError, Ctx, Handler, Message, Payload, RequestError, Response, Result,
    Timer, actor, frame,
};
use temperd_dst::exec::ExecTuning;
use temperd_dst::messaging::MessagingTuning;
use temperd_dst::{Cluster, IoId, Step, Tuning};
use temperd_execution::core::{Stage, View};
use temperd_messaging::WireId;
use temperd_messaging::wire::{answer, envelope::Kind};
use temperd_ownership::store::Operation;
use temperd_ownership::{Process, actor_prefix, owner_key};

pub mod drive;
pub mod journal;

type Res<T = ()> = std::result::Result<T, String>;

/// The model's `AMOUNT`.
pub const AMOUNT: i64 = 10;
/// The model's `TOTAL`.
pub const TOTAL: i64 = 20;
/// The model's `RETRIES`.
pub const RETRIES: u32 = 1;
/// The first account.
pub const ONE: &str = "account/1";
/// The second account.
pub const TWO: &str = "account/2";
/// Where the second account lives. A crash brings it back here.
pub(crate) const TWO_NODE: u64 = 2;
/// Where the first account starts.
const ONE_NODE: u64 = 1;
/// Where the first account goes when it moves.
const SPARE_NODE: u64 = 3;
/// A client's node, by its transfer, so that one client's connection breaks alone.
const fn client_node(t: u64) -> u64 {
    3 + t
}
/// Sends what fills a mailbox.
const FILLER_NODE: u64 = 6;
const NODES: u64 = 6;
/// Takes an account from a live owner.
const THIEF_NODE: u64 = 7;
const MAILBOX_LIMIT: usize = 4;
/// Time between two steps that move the clock, in a run that knows them in advance. It covers a lease and the first backoff.
pub(crate) const SLOT_MS: u64 = 12_000;
/// A deadline for a timer nothing will fire.
const FAR_MS: u64 = 30 * 24 * 3_600_000;
/// Far past anything the model's steps take, so only a step of the model breaks a connection.
const LONG_MS: u64 = 400 * 24 * 3_600_000;

macro_rules! named {
    ($($t:ty => $n:literal),* $(,)?) => {$(impl Name for $t {
        const NAME: &'static str = $n;
        const PACKAGE: &'static str = "model";
    })*};
}

/// Takes money from this account, as the design's example does: a repeat counts as new.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Transfer {
    /// The model's transfer, which is also its label and its timer's name.
    #[prost(uint64, tag = "1")]
    pub t: u64,
}
/// A reply with nothing in it.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Empty {}
/// Adds a transfer to this account, once.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Credit {
    /// The transfer.
    #[prost(uint64, tag = "1")]
    pub t: u64,
}
/// Says a credit ran.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Credited {
    /// The transfer.
    #[prost(uint64, tag = "1")]
    pub t: u64,
}
/// Asks for a credit again.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct RetryCredit {
    /// The transfer.
    #[prost(uint64, tag = "1")]
    pub t: u64,
}
/// Does nothing, and holds a place in a mailbox.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Poke {}
named!(Transfer => "Transfer", Credit => "Credit", RetryCredit => "RetryCredit", Poke => "Poke");
impl Message for Transfer {
    type Reply = Empty;
}
impl Message for Credit {
    type Reply = Credited;
}
impl Message for Poke {
    type Reply = Empty;
}
impl Payload for RetryCredit {}

/// What an account saves.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Book {
    /// What it holds.
    #[prost(int64, tag = "1")]
    pub balance: i64,
    /// Transfers not known to have arrived.
    #[prost(uint64, repeated, tag = "2")]
    pub pending: Vec<u64>,
    /// Transfers that arrived here.
    #[prost(uint64, repeated, tag = "3")]
    pub applied: Vec<u64>,
    /// How many times each transfer's debit was saved.
    #[prost(btree_map = "uint64, uint64", tag = "4")]
    pub debits: BTreeMap<u64, u64>,
    /// How many times each transfer's credit was saved.
    #[prost(btree_map = "uint64, uint64", tag = "5")]
    pub credits: BTreeMap<u64, u64>,
    /// How many times each transfer's request was sent again and saved.
    #[prost(btree_map = "uint64, uint64", tag = "6")]
    pub resends: BTreeMap<u64, u64>,
}

/// A handler ran. Handlers write this, from what they read in their own transaction, so it says what really ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    /// transfer, credit, repeat, resend, clear, heard, failed or poke.
    pub kind: &'static str,
    /// The transfer.
    pub t: u64,
    /// The account it ran on.
    pub at: String,
    /// For a `Response`: what it said.
    pub heard: Option<&'static str>,
    /// For a `Response`: the label it held.
    pub label: Option<String>,
    /// What the handler left in its transaction.
    pub balance: i64,
}

/// What a test tells the handlers, and what they tell it.
#[derive(Debug, Default)]
pub struct Script {
    fail_credit: AtomicBool,
    fail_firing: AtomicBool,
    fail_response: AtomicBool,
    /// A planted bug in the author's code: any `Response` clears its transfer.
    pub error_clears: AtomicBool,
    /// A planted bug in the author's code: a credit does not look at what it has applied.
    pub no_dedup: AtomicBool,
    /// When each transfer's timer should next come due, for a run that knows.
    fires: Mutex<BTreeMap<u64, Vec<u64>>>,
    /// No timer is set for this time or earlier. A firing can start while the clock is on its way to the step that runs it.
    floor: AtomicU64,
    log: Mutex<Vec<Ran>>,
}

impl Script {
    fn next_fire(&self, t: u64, now: u64) -> u64 {
        self.fires
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&t)
            .and_then(|times| {
                let floor = self.floor.load(Ordering::Relaxed).max(now);
                times.iter().find(|at| **at > floor).copied()
            })
            .unwrap_or(now + FAR_MS)
    }
    fn say(&self, ran: Ran) {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(ran);
    }
    /// What handlers have said since the last time this was asked.
    pub fn take(&self) -> Vec<Ran> {
        std::mem::take(&mut *self.log.lock().unwrap_or_else(PoisonError::into_inner))
    }
    /// No timer is set for this time or earlier from now on.
    pub fn set_floor(&self, floor: u64) {
        self.floor.store(floor, Ordering::Relaxed);
    }
    /// When each transfer's timer comes due from now on.
    pub fn set_fires(&self, fires: BTreeMap<u64, Vec<u64>>) {
        *self.fires.lock().unwrap_or_else(PoisonError::into_inner) = fires;
    }
}

/// The model's accounts.
#[actor(name = "account", state_version = 1, handles(
    Transfer, Credit, Poke, Response<Credit>, Timer<RetryCredit>
))]
#[derive(Debug)]
pub struct Account;

impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}

/// What an account starts with, before it has saved anything.
#[must_use]
pub fn fresh(address: &str) -> Book {
    Book {
        balance: if address == ONE { TOTAL } else { 0 },
        ..Book::default()
    }
}

/// Every handler reads the saved state from its transaction, so what it sees is what the layers below keep.
fn read(ctx: &mut Ctx<Account>) -> Result<Book> {
    let address = ctx.address().to_owned();
    Ok(ctx.kv().get("state")?.unwrap_or_else(|| fresh(&address)))
}

fn add(list: &mut Vec<u64>, t: u64) {
    if let Err(at) = list.binary_search(&t) {
        list.insert(at, t);
    }
}

fn say(ctx: &Ctx<Account>, kind: &'static str, t: u64, balance: i64) -> Result {
    ctx.dep::<Arc<Script>>()?.say(Ran {
        kind,
        t,
        at: ctx.address().to_owned(),
        heard: None,
        label: None,
        balance,
    });
    Ok(())
}

impl Handler<Transfer> for Account {
    async fn handle(&mut self, msg: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        let mut book = read(ctx)?;
        book.balance -= AMOUNT;
        add(&mut book.pending, msg.t);
        *book.debits.entry(msg.t).or_default() += 1;
        ctx.kv().put("state", &book)?;
        let to = ctx.actor::<Self>("2");
        ctx.request(to, &msg.t.to_string(), Credit { t: msg.t })?;
        let deadline = ctx.dep::<Arc<Script>>()?.next_fire(msg.t, ctx.now().0);
        ctx.set_timer(
            &msg.t.to_string(),
            temperd::Timestamp(deadline),
            RetryCredit { t: msg.t },
            RETRIES,
        )?;
        say(ctx, "transfer", msg.t, book.balance)?;
        Ok(Empty {})
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        if ctx
            .dep::<Arc<Script>>()?
            .fail_credit
            .load(Ordering::Relaxed)
        {
            return Err("this credit fails".to_owned());
        }
        let mut book = read(ctx)?;
        let no_dedup = ctx.dep::<Arc<Script>>()?.no_dedup.load(Ordering::Relaxed);
        if !no_dedup && book.applied.binary_search(&msg.t).is_ok() {
            say(ctx, "repeat", msg.t, book.balance)?;
        } else {
            book.balance += AMOUNT;
            add(&mut book.applied, msg.t);
            *book.credits.entry(msg.t).or_default() += 1;
            ctx.kv().put("state", &book)?;
            say(ctx, "credit", msg.t, book.balance)?;
        }
        Ok(Credited { t: msg.t })
    }
}

impl Handler<Poke> for Account {
    async fn handle(&mut self, _: Poke, ctx: &mut Ctx<Self>) -> Result<Empty> {
        say(ctx, "poke", 0, 0)?;
        Ok(Empty {})
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let label = response.label.clone();
        let t = label
            .parse()
            .map_err(|_| format!("the label {label:?} names no transfer"))?;
        let (heard, reply_names) = match &response.result {
            Ok(done) => ("reply", Some(done.t)),
            Err(RequestError::Handler(_)) => ("handler", None),
            Err(RequestError::NeverRan(_)) => ("neverRan", None),
            Err(RequestError::Unknown(_)) => ("unknown", None),
            Err(RequestError::BadReply(_)) => ("badReply", None),
        };
        let script = ctx.dep::<Arc<Script>>()?;
        let mut book = read(ctx)?;
        if script.fail_response.load(Ordering::Relaxed) {
            script.say(Ran {
                kind: "failed",
                t,
                at: ctx.address().to_owned(),
                heard: Some(heard),
                label: Some(label),
                balance: book.balance,
            });
            return Err("this Response's handler fails".to_owned());
        }
        script.say(Ran {
            kind: "heard",
            t,
            at: ctx.address().to_owned(),
            heard: Some(heard),
            label: Some(label),
            balance: book.balance,
        });
        if reply_names.is_some_and(|named| named != t) {
            return Err(format!("the label says {t}, and the reply {reply_names:?}"));
        }
        if (heard == "reply" || script.error_clears.load(Ordering::Relaxed))
            && let Ok(at) = book.pending.binary_search(&t)
        {
            book.pending.remove(at);
            ctx.kv().put("state", &book)?;
            ctx.cancel_timer(&t.to_string())?;
            say(ctx, "clear", t, book.balance)?;
        }
        Ok(())
    }
}

impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, timer: Timer<RetryCredit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let script = ctx.dep::<Arc<Script>>()?;
        let t = timer.payload.t;
        if script.fail_firing.load(Ordering::Relaxed) {
            return Err("this firing fails".to_owned());
        }
        let mut book = read(ctx)?;
        if book.pending.binary_search(&t).is_err() {
            return Err(format!("a firing for {t}, which is not pending"));
        }
        *book.resends.entry(t).or_default() += 1;
        ctx.kv().put("state", &book)?;
        let to = ctx.actor::<Self>("2");
        ctx.request(to, &t.to_string(), Credit { t })?;
        let deadline = script.next_fire(t, ctx.now().0);
        ctx.set_timer(
            &t.to_string(),
            temperd::Timestamp(deadline),
            RetryCredit { t },
            RETRIES.saturating_sub(timer.attempt),
        )?;
        say(ctx, "resend", t, book.balance)?;
        Ok(())
    }
}

/// Production's checks, with nothing timing out by itself.
const fn tuning() -> Tuning {
    Tuning {
        peers_look_dead: false,
        // A request a step holds back must not time out and go again while another step moves the clock.
        timing: temperd_ownership::Timing {
            lease_ms: temperd_ownership::LEASE_MS,
            renew_ms: temperd_ownership::RENEW_MS,
            request_ms: LONG_MS,
            retry_ms: temperd_ownership::RETRY_MS,
        },
        ..Tuning::MODEL
    }
}

const fn thief_tuning() -> Tuning {
    Tuning {
        peers_look_dead: true,
        ..tuning()
    }
}

// ---- What is held back ----

/// What stays still while a cluster settles. Each model step lets go of what it needs.
#[derive(Clone, Copy, Debug)]
struct Holding {
    /// Where the first account lives.
    home: u64,
    /// A node that still believes it holds the first account, whose upload must land after the account has moved.
    old: Option<u64>,
    /// A handler is polled only when a step says so.
    polls: bool,
    /// An account's uploads and checks wait for a step.
    io: bool,
}

fn view(c: &Cluster<Sim>, node: u64, address: &str) -> Option<View> {
    c.engine(node)?.execution().view(address)
}

fn running(view: &View) -> bool {
    view.running.is_some() || view.running_timer
}

fn holds(h: Holding, c: &Cluster<Sim>, step: &Step) -> bool {
    match step {
        Step::Poll(node, work) if h.polls => c
            .task_actor_name(*node, *work)
            .and_then(|actor| view(c, *node, &actor))
            .is_some_and(|v| running(&v)),
        // A client's route can be out of date. A frame to the account's old node comes back with its new one, and that is all
        // the model's `send` means by leaving: it waits where the account is.
        Step::NetCarry(id) => frame_tag(c, *id).is_some_and(|tag| {
            let to_home = c.net.frames.get(id).is_some_and(|f| f.to.node == h.home);
            (tag == <Transfer as temperd::Delivery>::tag() && to_home)
                || tag == <Credit as temperd::Delivery>::tag()
        }),
        Step::NetAnswer(stream) => credit_answer(c, *stream).is_some(),
        Step::Apply(id) | Step::Deliver(id) if h.io => held_io(h, c, *id),
        _ => false,
    }
}

/// The request this waiting answer ends, if it is one for a live process.
fn credit_answer(c: &Cluster<Sim>, stream: u64) -> Option<u64> {
    let a = c.net.answers.get(&stream)?;
    if c.process_on(a.to.node) != Some(a.to) {
        return None;
    }
    let wire = WireId {
        sender: a.to,
        sequence: a.sequence,
    };
    c.sends
        .sent
        .iter()
        .find(|(_, sent)| sent.wire == Some(wire) && sent.actor == TWO && a.to.node != FILLER_NODE)
        .map(|(id, _)| *id)
}

fn held_io(h: Holding, c: &Cluster<Sim>, id: IoId) -> bool {
    let node = id.process().node;
    let address = if node == h.home || h.old == Some(node) {
        ONE
    } else if node == TWO_NODE {
        TWO
    } else {
        return false;
    };
    let settled =
        view(c, node, address).is_some_and(|v| matches!(v.stage, Stage::Ready | Stage::Rebuilding));
    if !settled || !c.is_current(id) {
        return false;
    }
    c.operations()
        .any(|(i, op, _)| i == id && is_held_op(i, op, address))
}

fn is_held_op(id: IoId, op: &Operation, address: &str) -> bool {
    match op {
        Operation::Put { key, .. } => {
            matches!(id, IoId::Storage(_))
                && key.starts_with(&actor_prefix(address))
                && !key.ends_with(".snapshot")
        }
        Operation::Get { key } => matches!(id, IoId::Core(_)) && *key == owner_key(address),
        _ => false,
    }
}

// ---- The rig ----

/// Work a handler committed, as the model's `held` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// transfer, resend or clear on the first account, and credit or repeat on the second.
    pub kind: &'static str,
    /// The transfer.
    pub t: u64,
    /// The run of the first account waiting for the answer. Only the second account's work has one.
    pub origin: u64,
}

/// An account's state, as a handler or a restore reads it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    /// Its balance.
    pub balance: i64,
    /// Its pending transfers.
    pub pending: BTreeSet<u64>,
    /// The transfers applied to it.
    pub applied: BTreeSet<u64>,
    /// Its timers.
    pub timers: BTreeSet<u64>,
}

/// What the real system holds, in the model's terms. All of it is read from the cluster or from what handlers said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Real {
    /// What a restore of the first account finds.
    pub saved1: Seen,
    /// What the first account's next handler reads.
    pub local1: Seen,
    /// What a restore of the second account finds.
    pub saved2: Seen,
    /// What the second account's next handler reads.
    pub local2: Seen,
    /// Credits on their way, as (transfer, run).
    pub wire: BTreeSet<(u64, u64)>,
    /// Answers on their way, as (label, run, kind).
    pub answers: BTreeSet<(u64, u64, String)>,
    /// Each transfer's client, in the model's words.
    pub client: BTreeMap<u64, String>,
    /// Each transfer whose client's message is still on its way.
    pub attempts: BTreeSet<u64>,
    /// Each saved timer's retries.
    pub retries: BTreeMap<u64, u32>,
    /// Saved debits, by transfer.
    pub debits: BTreeMap<u64, u64>,
    /// Saved credits, by transfer.
    pub credits: BTreeMap<u64, u64>,
    /// Saved resends, by transfer.
    pub resends: BTreeMap<u64, u64>,
}

/// A real cluster, one model step at a time.
#[derive(Debug)]
pub struct Rig {
    /// The cluster.
    pub c: TestCluster,
    /// What the handlers are told and what they said.
    pub script: Arc<Script>,
    /// Where the first account lives.
    pub home: u64,
    /// The first account's current run, in the model's numbers.
    pub run: u64,
    /// The processes behind the runs.
    pub runs: BTreeMap<u64, Process>,
    /// The runs that have died.
    pub dead: BTreeSet<u64>,
    /// The first account's committed work that is not saved.
    pub held1: Vec<Held>,
    /// The second account's.
    pub held2: Vec<Held>,
    /// Repeats that were released.
    pub repeats: u64,
    /// What `Response`s said, as their handlers heard it.
    pub heard: BTreeSet<String>,
    calls: BTreeMap<u64, Pending<Transfer>>,
    /// The client's message reached a handler.
    ran: BTreeSet<u64>,
    /// The node where it did.
    ran_on: BTreeMap<u64, u64>,
}

fn proof(what: &str) -> impl Fn(String) -> String + '_ {
    move |e| format!("{what}: {e}")
}

impl Rig {
    /// A cluster with the first account on node 1 and the second on node 2.
    ///
    /// # Errors
    /// The cluster did not start, or an account did not load.
    pub fn start(seed: u64, fires: BTreeMap<u64, Vec<u64>>) -> Res<Self> {
        let script = Arc::new(Script::default());
        script.set_fires(fires);
        let mut c = TestCluster::builder()
            .nodes(NODES)
            .seed(seed)
            .register::<Account>()
            .provide(script.clone())
            .execution(ExecTuning {
                scanner: true,
                mailbox_limit: MAILBOX_LIMIT,
                // The model has no idle close, and its steps move the clock.
                idle_ms: LONG_MS,
                ..ExecTuning::default()
            })
            .messaging(MessagingTuning {
                read_ms: LONG_MS,
                open_ms: LONG_MS,
                ..MessagingTuning::default()
            })
            .storage(tuning())
            .start()
            .map_err(|e| e.to_string())?;
        c.park_responses();
        let mut rig = Self {
            c,
            script,
            home: ONE_NODE,
            run: 1,
            runs: BTreeMap::new(),
            dead: BTreeSet::new(),
            held1: vec![],
            held2: vec![],
            repeats: 0,
            heard: BTreeSet::new(),
            calls: BTreeMap::new(),
            ran: BTreeSet::new(),
            ran_on: BTreeMap::new(),
        };
        rig.load(ONE_NODE, ONE)?;
        rig.load(TWO_NODE, TWO)?;
        let process = rig.process(ONE_NODE)?;
        rig.runs.insert(1, process);
        Ok(rig)
    }
    /// How many steps the simulator has taken.
    #[must_use]
    pub const fn steps(&self) -> usize {
        self.c.sim().trace.len()
    }
    /// The first credit on its way from each run, as (transfer, run), which is what can arrive next on its connection.
    ///
    /// # Errors
    /// A credit came from no run.
    pub fn next_credits(&self) -> Res<Vec<(u64, u64)>> {
        let mut next = BTreeMap::new();
        for (_, t, sender) in self.frames::<Credit>(|m| m.t) {
            let run = self
                .run_of(sender)
                .ok_or_else(|| format!("a credit from {sender:?}, which is no run"))?;
            next.entry(run).or_insert(t);
        }
        Ok(next.into_iter().map(|(run, t)| (t, run)).collect())
    }
    /// The soonest timer on the first account, with when it is due.
    ///
    /// # Errors
    /// A row does not name a transfer.
    pub fn soonest_timer(&self) -> Res<Option<(u64, u64)>> {
        let rows = self
            .c
            .sim()
            .local_timers(self.home, ONE)?
            .unwrap_or_default();
        let mut soonest: Option<(u64, u64)> = None;
        for row in rows {
            let t = label_of(&row.name)?;
            if soonest.is_none_or(|(_, at)| row.deadline_ms < at) {
                soonest = Some((t, row.deadline_ms));
            }
        }
        Ok(soonest)
    }
    /// Where the cluster's clock starts.
    #[must_use]
    pub const fn now_ms(&self) -> u64 {
        self.c.now().0
    }
    fn process(&self, node: u64) -> Res<Process> {
        self.c
            .sim()
            .process_on(node)
            .ok_or_else(|| format!("node {node} is down"))
    }
    const fn holding(&self) -> Holding {
        Holding {
            home: self.home,
            old: None,
            polls: true,
            io: true,
        }
    }
    fn settle(&mut self) -> Res<()> {
        let h = self.holding();
        self.settle_with(h)
    }
    fn settle_with(&mut self, h: Holding) -> Res<()> {
        self.c.try_settle(move |c, s| holds(h, c, s))
    }
    fn load(&mut self, node: u64, address: &str) -> Res<()> {
        let h = self.holding();
        self.load_holding(node, address, h)
    }
    fn load_holding(&mut self, node: u64, address: &str, h: Holding) -> Res<()> {
        for _ in 0..200 {
            if view(self.c.sim(), node, address).is_none() {
                self.c.step(Step::Load(node, address.to_owned()))?;
                self.settle_with(h)?;
            }
            let ready =
                view(self.c.sim(), node, address).is_some_and(|v| matches!(v.stage, Stage::Ready));
            if ready {
                return Ok(());
            }
            self.c
                .try_pass(Duration::from_millis(250), move |c, s| holds(h, c, s))?;
        }
        Err(format!(
            "{address} did not load on node {node}: {:?}, {}",
            view(self.c.sim(), node, address),
            self.describe()
        ))
    }
    /// Time passes, with every node's timers run.
    fn pass(&mut self, by: u64) -> Res<()> {
        let h = self.holding();
        self.c
            .try_pass(Duration::from_millis(by), move |c, s| holds(h, c, s))
    }
    /// The clock moves to this time, if it has not passed it. Every timer that comes due starts its firing.
    ///
    /// # Errors
    /// An audit or a core's rule failed.
    pub fn pass_to(&mut self, at: u64) -> Res<()> {
        let now = self.now_ms();
        if at > now {
            self.pass(at - now)?;
        }
        Ok(())
    }
    fn account_view(&self, node: u64, address: &str) -> Res<View> {
        view(self.c.sim(), node, address).ok_or_else(|| format!("{address} is not on node {node}"))
    }
    /// The first frame of this message type that says this transfer, with who sent it.
    fn frame_of<M: temperd::Message + temperd::Delivery>(
        &self,
        t: u64,
        read: impl Fn(&M) -> u64,
        from: Option<Process>,
    ) -> Option<u64> {
        self.frames::<M>(read)
            .into_iter()
            .find(|(_, seen, sender)| *seen == t && from.is_none_or(|p| p == *sender))
            .map(|(id, _, _)| id)
    }
    /// Every frame on the network holding this message type, as (frame, transfer, sender).
    fn frames<M: temperd::Message + temperd::Delivery>(
        &self,
        read: impl Fn(&M) -> u64,
    ) -> Vec<(u64, u64, Process)> {
        let tag = <M as temperd::Delivery>::tag();
        self.c
            .sim()
            .net
            .frames
            .iter()
            .filter_map(|(id, f)| {
                let Some(Kind::Body(body)) = &f.envelope.kind else {
                    return None;
                };
                let (_, framed) = body.split_first_chunk::<8>()?;
                let (seen, value) = frame::decode(framed).ok()?;
                if seen != tag {
                    return None;
                }
                Some((*id, read(&M::decode(value).ok()?), f.from))
            })
            .collect()
    }
    /// The operation this account's next upload or check is, if one waits.
    fn waiting_op(&self, node: u64, address: &str, upload: bool) -> Option<(IoId, bool)> {
        let sim = self.c.sim();
        sim.operations()
            .find(|(id, op, _)| {
                id.process().node == node
                    && sim.is_current(*id)
                    && is_held_op(*id, op, address)
                    && (matches!(op, Operation::Put { .. }) == upload)
            })
            .map(|(id, _, done)| (id, done))
    }
    fn answer_op(&mut self, id: IoId, done: bool) -> Res<()> {
        if !done {
            self.c.step(Step::Apply(id))?;
        }
        self.c.step(Step::Deliver(id))?;
        self.settle()
    }
    /// Run the handler that is at the front of this account, to its end.
    fn poll_handler(&mut self, node: u64, address: &str) -> Res<()> {
        let v = self.account_view(node, address)?;
        if !running(&v) {
            return Err(format!("{address} runs no handler on node {node}: {v:?}"));
        }
        let sim = self.c.sim();
        let work = sim
            .outstanding(node)
            .tasks
            .into_iter()
            .find(|w| sim.task_actor_name(node, *w).as_deref() == Some(address))
            .ok_or_else(|| format!("{address} has no future on node {node}"))?;
        self.c.step(Step::Poll(node, work))?;
        self.settle()
    }
    /// Ownership checks with nothing to save behind them run at once, unless a model step is waiting for that check.
    fn flush(&mut self) -> Res<()> {
        for _ in 0..16 {
            let mut moved = false;
            let at_two = self.held2.first().is_some_and(|w| w.kind == "repeat");
            if !at_two && let Some((id, done)) = self.waiting_op(TWO_NODE, TWO, false) {
                self.answer_op(id, done)?;
                moved = true;
            }
            if let Some((id, done)) = self.waiting_op(self.home, ONE, false) {
                self.answer_op(id, done)?;
                moved = true;
            }
            // With nothing the model holds, a file here is a library run's: a cleanup of the entries a commit retired.
            if self.held1.is_empty()
                && let Some((id, done)) = self.waiting_op(self.home, ONE, true)
            {
                self.answer_op(id, done)?;
                moved = true;
            }
            if !moved {
                return Ok(());
            }
        }
        Err("ownership checks kept coming".to_owned())
    }
    /// Fill this account's mailbox, so that the next arrival is refused and no handler runs.
    fn fill(&mut self, node: u64, address: &str) -> Res<()> {
        let key = address.split('/').nth(1).unwrap_or_default().to_owned();
        let to: ActorRef<Account> = self.c.actor(&key);
        // The first can go to a process that has died, if the filler's route is out of date.
        for _ in 0..(MAILBOX_LIMIT + 1) * 2 {
            let v = self.account_view(node, address)?;
            if v.mailbox.len() >= MAILBOX_LIMIT {
                return Ok(());
            }
            self.c
                .send(FILLER_NODE, &to, &Poke {}, Waits::default())
                .map_err(|e| e.to_string())?;
            self.settle()?;
        }
        Err(format!(
            "the mailbox did not fill: {:?}",
            self.account_view(node, address)?
        ))
    }
    /// Everything that filled the mailbox runs.
    fn empty(&mut self, node: u64, address: &str) -> Res<()> {
        for _ in 0..=MAILBOX_LIMIT + 1 {
            self.settle()?;
            let v = self.account_view(node, address)?;
            if running(&v) {
                self.poll_handler(node, address)?;
                self.script.take();
            } else if !v.mailbox.is_empty() {
                self.flush()?;
            }
        }
        self.flush()
    }

    // ---- The client ----

    /// The model's `send`: the client's message leaves, and stays on its way.
    ///
    /// # Errors
    /// The cluster refused a step.
    pub fn send(&mut self, t: u64) -> Res<()> {
        let one: ActorRef<Account> = self.c.actor("1");
        let call = self
            .c
            .send(client_node(t), &one, &Transfer { t }, Waits::default())
            .map_err(|e| e.to_string())?;
        self.calls.insert(t, call);
        self.ran.remove(&t);
        self.settle()?;
        self.flush()
    }
    fn transfer_frame(&self, t: u64) -> Res<u64> {
        self.frame_of::<Transfer>(t, |m| m.t, None)
            .ok_or_else(|| format!("no message for transfer {t} is on its way"))
    }
    /// The model's `refuse`: the client's message arrives at a full mailbox.
    ///
    /// # Errors
    /// It was not refused.
    pub fn refuse(&mut self, t: u64) -> Res<()> {
        let home = self.home;
        self.fill(home, ONE)?;
        let frame = self.transfer_frame(t)?;
        self.c.step(Step::NetCarry(frame))?;
        self.settle()?;
        self.empty(home, ONE)?;
        self.flush()
    }
    /// The model's `clientBreak`.
    ///
    /// # Errors
    /// The cluster refused a step.
    pub fn client_break(&mut self, t: u64) -> Res<()> {
        let sim = self.c.sim();
        let on_way = self
            .frame_of::<Transfer>(t, |m| m.t, None)
            .and_then(|id| sim.net.frames.get(&id))
            .map(|f| f.to.node);
        let peer = on_way
            .or_else(|| self.ran_on.get(&t).copied())
            .ok_or_else(|| format!("client {t} has no connection"))?;
        self.c.step(Step::NetBreak(client_node(t), peer))?;
        self.settle()?;
        self.flush()
    }

    // ---- The first account ----

    fn drain(&mut self) -> Vec<Ran> {
        let said = self.script.take();
        for ran in &said {
            match ran.kind {
                "transfer" | "resend" | "clear" => self.held1.push(Held {
                    kind: ran.kind,
                    t: ran.t,
                    origin: 0,
                }),
                _ => {}
            }
        }
        said
    }
    /// The model's `handleTransfer`: the client's message arrives and its handler commits.
    ///
    /// # Errors
    /// The handler did not run.
    pub fn handle_transfer(&mut self, t: u64) -> Res<()> {
        let frame = self.transfer_frame(t)?;
        self.c.step(Step::NetCarry(frame))?;
        self.settle()?;
        self.poll_handler(self.home, ONE)?;
        let said = self.drain();
        if !said.iter().any(|r| r.kind == "transfer" && r.t == t) {
            return Err(format!("the handler for {t} said {said:?}"));
        }
        self.ran.insert(t);
        self.ran_on.insert(t, self.home);
        self.flush()
    }
    fn save(&mut self, node: u64, address: &str, needs_upload: bool) -> Res<()> {
        if needs_upload {
            let (id, done) = self
                .waiting_op(node, address, true)
                .ok_or_else(|| format!("{address} has no upload out"))?;
            self.answer_op(id, done)?;
        }
        if let Some((id, done)) = self.waiting_op(node, address, false) {
            self.answer_op(id, done)?;
        } else if needs_upload {
            return Err(format!(
                "{address} has no ownership check out: {}",
                self.describe()
            ));
        }
        Ok(())
    }
    /// The model's `save1`: the first account's oldest work reaches the bucket and passes its check.
    ///
    /// # Errors
    /// Nothing was waiting.
    pub fn save1(&mut self) -> Res<Held> {
        if self.held1.is_empty() {
            return Err("account 1 has nothing to save".to_owned());
        }
        self.save(self.home, ONE, true)?;
        let head = self.held1.remove(0);
        self.flush()?;
        Ok(head)
    }
    fn drop_dead_requests(&mut self, node: u64) -> Res<()> {
        let sim = self.c.sim();
        let lost: Vec<IoId> = sim
            .operations()
            .filter(|(id, _, done)| id.process().node == node && !sim.is_current(*id) && !done)
            .map(|(id, _, _)| id)
            .collect();
        for id in lost {
            self.c.step(Step::Drop(id))?;
        }
        Ok(())
    }
    fn restart(&mut self, node: u64, address: &str) -> Res<()> {
        self.c.step(Step::Crash(node))?;
        self.drop_dead_requests(node)?;
        self.c.step(Step::Boot(node))?;
        self.settle()?;
        self.load(node, address)
    }
    /// The model's `crash1`.
    ///
    /// # Errors
    /// The node did not come back.
    pub fn crash1(&mut self) -> Res<()> {
        let node = self.home;
        self.dead.insert(self.run);
        self.restart(node, ONE)?;
        self.script.take();
        self.held1.clear();
        self.run += 1;
        let process = self.process(node)?;
        self.runs.insert(self.run, process);
        self.flush()
    }
    /// The model's `move1`: a planned handoff, and the next owner loads it. The old node stays up.
    ///
    /// # Errors
    /// The handoff did not finish.
    pub fn move1(&mut self) -> Res<()> {
        let old = self.home;
        self.c.step(Step::Shutdown(old))?;
        self.settle()?;
        if self.c.sim().activation(old, ONE).is_some() {
            return Err(format!("the handoff from node {old} did not finish"));
        }
        self.home = SPARE_NODE;
        self.load(SPARE_NODE, ONE)?;
        self.run += 1;
        let process = self.process(SPARE_NODE)?;
        self.runs.insert(self.run, process);
        self.flush()
    }
    /// The model's `fence1`: the account moves away with its owner still up and its lease still live, and the owner finds out.
    /// A claim needs a lease that looks dead, and an expired lease stops a whole node. So a node that sees every other lease as
    /// absent takes the account and hands it on, as `execution_mbt.rs`'s rival does. Nothing else about the old owner changes.
    ///
    /// # Errors
    /// The account did not move, or its old owner did not hear.
    pub fn fence1(&mut self) -> Res<()> {
        let old = self.home;
        self.c.step(Step::Configure(thief_tuning()))?;
        self.c.step(Step::Boot(THIEF_NODE))?;
        let keep = Holding {
            home: SPARE_NODE,
            old: Some(old),
            polls: true,
            io: true,
        };
        self.c.try_settle(move |c, s| holds(keep, c, s))?;
        self.load_holding(THIEF_NODE, ONE, keep)?;
        self.c.step(Step::Configure(tuning()))?;
        self.c.step(Step::Shutdown(THIEF_NODE))?;
        self.c.try_settle(move |c, s| holds(keep, c, s))?;
        self.load_holding(SPARE_NODE, ONE, keep)?;
        self.c.step(Step::Crash(THIEF_NODE))?;
        self.home = SPARE_NODE;
        // A check there has nothing to fail for until its node looks at the record, so a message with nothing to save makes it.
        if self.held1.is_empty() {
            let one: ActorRef<Account> = self.c.actor("1");
            self.c
                .send(old, &one, &Poke {}, Waits::default())
                .map_err(|e| e.to_string())?;
        }
        let free = Holding {
            home: self.home,
            old: None,
            polls: false,
            io: true,
        };
        self.settle_with(free)?;
        if self.c.sim().activation(old, ONE).is_some() {
            return Err(format!(
                "node {old} never heard it lost the account: {}",
                self.describe()
            ));
        }
        self.script.take();
        self.held1.clear();
        self.run += 1;
        let process = self.process(SPARE_NODE)?;
        self.runs.insert(self.run, process);
        self.flush()
    }
    /// The timer row a handler on the first account's node would read.
    fn row(&self, t: u64) -> Res<Option<temperd_storage::db::TimerRow>> {
        let rows = self
            .c
            .sim()
            .local_timers(self.home, ONE)?
            .unwrap_or_default();
        Ok(rows.into_iter().find(|r| r.name == t.to_string()))
    }
    /// A firing of this timer starts: the clock reaches it, if it has not.
    fn start_firing(&mut self, t: u64) -> Res<()> {
        let row = self
            .row(t)?
            .ok_or_else(|| format!("timer {t} has no row"))?;
        self.pass_to(row.deadline_ms)?;
        if !self.account_view(self.home, ONE)?.running_timer {
            self.c.step(Step::Timer(self.home))?;
            self.settle()?;
        }
        for _ in 0..16 {
            if self.account_view(self.home, ONE)?.running_timer {
                return Ok(());
            }
            self.pass(250)?;
        }
        Err(format!(
            "timer {t} came due and did not start: {:?}",
            self.account_view(self.home, ONE)?
        ))
    }
    /// The model's `fire`: the handler sends the credit again and sets its timer again.
    ///
    /// # Errors
    /// The firing did not run.
    pub fn fire(&mut self, t: u64) -> Res<()> {
        self.start_firing(t)?;
        self.poll_handler(self.home, ONE)?;
        let said = self.drain();
        if !said.iter().any(|r| r.kind == "resend" && r.t == t) {
            let rows = self.c.sim().local_timers(self.home, ONE)?;
            return Err(format!(
                "the firing of {t} said {said:?}, at {} with rows {rows:?}",
                self.now_ms()
            ));
        }
        self.flush()
    }
    /// The model's `fireFails`: its one write of a library run reaches the bucket in this step, as in the model.
    ///
    /// # Errors
    /// The firing did not run.
    pub fn fire_fails(&mut self, t: u64) -> Res<()> {
        self.start_firing(t)?;
        self.script.fail_firing.store(true, Ordering::Relaxed);
        let polled = self.poll_handler(self.home, ONE);
        self.script.fail_firing.store(false, Ordering::Relaxed);
        polled?;
        let free = Holding {
            home: self.home,
            old: None,
            polls: false,
            io: true,
        };
        self.settle_with(free)?;
        self.save(self.home, ONE, true)
            .map_err(proof("the failed firing's write"))?;
        self.settle_with(free)?;
        // What the run before it left can still be in the log, so the retry's write may be in a second file.
        while self.waiting_op(self.home, ONE, true).is_some() {
            self.save(self.home, ONE, true)
                .map_err(proof("the failed firing's second write"))?;
            self.settle_with(free)?;
        }
        self.flush()?;
        Ok(())
    }

    // ---- The second account ----

    fn credit_frame(&self, t: u64, origin: u64) -> Res<u64> {
        let from = *self
            .runs
            .get(&origin)
            .ok_or_else(|| format!("no run {origin}"))?;
        self.frame_of::<Credit>(t, |m| m.t, Some(from))
            .ok_or_else(|| format!("no credit for {t} from run {origin} is on its way"))
    }
    /// The model's `arrive`.
    ///
    /// # Errors
    /// The handler did not run.
    pub fn arrive(&mut self, t: u64, origin: u64) -> Res<()> {
        let frame = self.credit_frame(t, origin)?;
        self.c.step(Step::NetCarry(frame))?;
        self.settle()?;
        self.poll_handler(TWO_NODE, TWO)?;
        for ran in self.script.take() {
            if matches!(ran.kind, "credit" | "repeat") {
                self.held2.push(Held {
                    kind: ran.kind,
                    t: ran.t,
                    origin,
                });
            }
        }
        self.flush()
    }
    /// The model's `save2`. A repeat wrote nothing, so it waits only for its check, and shares the check of the work before it.
    ///
    /// # Errors
    /// Nothing was waiting.
    pub fn save2(&mut self) -> Res<Held> {
        if self.held2.is_empty() {
            return Err("account 2 has nothing to save".to_owned());
        }
        let head = self.held2.remove(0);
        if head.kind == "repeat" {
            self.save(TWO_NODE, TWO, false)?;
            self.repeats += 1;
        } else {
            self.save(TWO_NODE, TWO, true)?;
        }
        self.flush()?;
        Ok(head)
    }
    /// The model's `crash2`.
    ///
    /// # Errors
    /// The node did not come back.
    pub fn crash2(&mut self) -> Res<()> {
        self.restart(TWO_NODE, TWO)?;
        self.script.take();
        self.held2.clear();
        self.flush()
    }
    /// The model's `creditFails`.
    ///
    /// # Errors
    /// The handler did not run.
    pub fn credit_fails(&mut self, t: u64, origin: u64) -> Res<()> {
        let frame = self.credit_frame(t, origin)?;
        self.c.step(Step::NetCarry(frame))?;
        self.settle()?;
        self.script.fail_credit.store(true, Ordering::Relaxed);
        let polled = self.poll_handler(TWO_NODE, TWO);
        self.script.fail_credit.store(false, Ordering::Relaxed);
        polled?;
        self.script.take();
        self.flush()
    }
    /// The model's `creditRefused`: the credit arrives at a full mailbox.
    ///
    /// # Errors
    /// It was not refused.
    pub fn credit_refused(&mut self, t: u64, origin: u64) -> Res<()> {
        self.fill(TWO_NODE, TWO)?;
        let frame = self.credit_frame(t, origin)?;
        self.c.step(Step::NetCarry(frame))?;
        self.settle()?;
        self.empty(TWO_NODE, TWO)?;
        self.flush()
    }
    fn break_link_of(&mut self, origin: u64) -> Res<()> {
        let from = *self
            .runs
            .get(&origin)
            .ok_or_else(|| format!("no run {origin}"))?;
        if self.dead.contains(&origin) {
            return Ok(());
        }
        self.c.step(Step::NetBreak(from.node, TWO_NODE))?;
        self.settle()
    }
    /// The model's `breakLost`: the connection breaks, and the frame on it never arrives.
    ///
    /// # Errors
    /// The cluster refused a step.
    pub fn break_lost(&mut self, t: u64, origin: u64) -> Res<()> {
        let frame = self.credit_frame(t, origin)?;
        self.break_link_of(origin)?;
        self.c.step(Step::NetLose(frame))?;
        self.settle()?;
        self.flush()
    }
    /// The model's `breakStillRuns`: the connection breaks, and the frame on it may still arrive.
    ///
    /// # Errors
    /// The cluster refused a step.
    pub fn break_still_runs(&mut self, t: u64, origin: u64) -> Res<()> {
        self.credit_frame(t, origin)?;
        self.break_link_of(origin)?;
        self.flush()
    }
    /// The model's `breakReply`: the connection breaks with a reply on it.
    ///
    /// # Errors
    /// The cluster refused a step.
    pub fn break_reply(&mut self, origin: u64) -> Res<()> {
        self.break_link_of(origin)?;
        self.flush()
    }

    // ---- The Response ----

    /// Every answer on its way with this label, run and kind goes on to its `Response`, which is released. Nothing is polled yet.
    fn release(&mut self, label: u64, origin: u64, kind: &str) -> Res<usize> {
        let from = *self
            .runs
            .get(&origin)
            .ok_or_else(|| format!("no run {origin}"))?;
        let streams: Vec<u64> = self
            .c
            .sim()
            .net
            .answers
            .iter()
            .filter(|(_, a)| a.to == from)
            .filter(|(stream, a)| {
                answer_kind(&a.answer) == Some(kind)
                    && credit_answer(self.c.sim(), **stream)
                        .and_then(|id| self.c.request_made(id))
                        .is_some_and(|(_, l)| l == label.to_string())
            })
            .map(|(stream, _)| *stream)
            .collect();
        for stream in streams {
            self.c.step(Step::NetAnswer(stream))?;
        }
        let parked: Vec<u64> = self
            .c
            .parked_responses()
            .into_iter()
            .filter(|p| {
                p.process == from && p.label == label.to_string() && response_kind(p.kind) == kind
            })
            .map(|p| p.id)
            .collect();
        for id in &parked {
            self.c.release_response(*id)?;
        }
        if parked.is_empty() {
            return Err(format!("no answer {label} from run {origin} says {kind}"));
        }
        self.settle()?;
        Ok(parked.len())
    }
    /// Run the handlers of this many `Response`s, each once it has reached the account.
    fn run_responses(&mut self, count: usize) -> Res<Vec<Ran>> {
        let mut said = vec![];
        for _ in 0..count {
            let mut waited = 0;
            while !running(&self.account_view(self.home, ONE)?) {
                // A `Response` from a node that has handed the account off finds its new home by asking, which can take a moment.
                waited += 1;
                if waited > 200 {
                    return Err("a Response never reached account 1".to_owned());
                }
                self.pass(100)?;
                self.flush()?;
            }
            self.poll_handler(self.home, ONE)?;
            said.extend(self.drain());
            self.flush()?;
        }
        Ok(said)
    }
    /// The model's `response`. Two answers the model cannot tell apart reach the account together.
    ///
    /// # Errors
    /// No such answer is on its way, or what its handler heard was not what it should say.
    pub fn response(&mut self, label: u64, origin: u64, kind: &str) -> Res<Vec<Ran>> {
        let count = self.release(label, origin, kind)?;
        let said = self.run_responses(count)?;
        for ran in said.iter().filter(|r| r.kind == "heard") {
            if ran.heard != Some(response_word(kind)) || ran.label != Some(label.to_string()) {
                return Err(format!(
                    "a Response for ({label}, {kind}) reached its handler as {ran:?}"
                ));
            }
            if ran.at != ONE {
                return Err(format!("a Response for {label} reached {}", ran.at));
            }
            self.heard.insert(kind.to_owned());
        }
        Ok(said)
    }
    /// The model's `responseLost`: the `Response` ends with no effect on the actor. Here its handler fails, which `Requests`
    /// reports as it does a `Response` that used up its budget.
    ///
    /// # Errors
    /// No such answer is on its way.
    pub fn response_lost(&mut self, label: u64, origin: u64, kind: &str) -> Res<()> {
        let count = self.release(label, origin, kind)?;
        self.script.fail_response.store(true, Ordering::Relaxed);
        let ran = self.run_responses(count);
        self.script.fail_response.store(false, Ordering::Relaxed);
        ran?;
        self.flush()
    }

    // ---- What is there ----

    fn stored(&self, address: &str) -> Book {
        self.c
            .saved::<Book>(address, "state")
            .unwrap_or_else(|| fresh(address))
    }
    fn seen(book: &Book, timers: BTreeSet<u64>) -> Seen {
        Seen {
            balance: book.balance,
            pending: book.pending.iter().copied().collect(),
            applied: book.applied.iter().copied().collect(),
            timers,
        }
    }
    fn local(&self, node: u64, address: &str, saved: &Seen) -> Res<Seen> {
        let sim = self.c.sim();
        let Some(value) = sim.local_value(node, address, b"state")? else {
            return Ok(saved.clone());
        };
        let book = value
            .map(|bytes| Book::decode(bytes.as_slice()).map_err(|e| e.to_string()))
            .transpose()?
            .unwrap_or_else(|| fresh(address));
        let timers = timer_names(&sim.local_timers(node, address)?.unwrap_or_default())?;
        Ok(Self::seen(&book, timers))
    }
    fn run_of(&self, process: Process) -> Option<u64> {
        self.runs
            .iter()
            .find(|(_, p)| **p == process)
            .map(|(run, _)| *run)
    }
    /// What is out, for a message about a step that could not go on.
    #[must_use]
    pub fn describe(&self) -> String {
        let sim = self.c.sim();
        let ops: Vec<String> = sim
            .operations()
            .map(|(id, op, done)| {
                let what = match op {
                    Operation::Put { key, .. } => format!("put {key}"),
                    Operation::Get { key } => format!("get {key}"),
                    Operation::Delete { key } => format!("delete {key}"),
                    Operation::List { prefix, .. } => format!("list {prefix}"),
                };
                format!("{id:?} {what} done={done}")
            })
            .collect();
        let held = holds_nothing(sim, self.home);
        format!(
            "ops {ops:?}; one {:?}; two {:?}; out one {:?}; out two {:?}; moving {held:?}",
            view(sim, self.home, ONE),
            view(sim, TWO_NODE, TWO),
            sim.outstanding(self.home),
            sim.outstanding(TWO_NODE),
        )
    }
    /// Read everything.
    ///
    /// # Errors
    /// Something does not read as the model's terms can say.
    pub fn real(&self) -> Res<Real> {
        let sim = self.c.sim();
        let (book1, book2) = (self.stored(ONE), self.stored(TWO));
        let rows1 = sim
            .restorable_timers(ONE)
            .map_or_else(Vec::new, |image| image.rows.clone());
        let rows2 = sim
            .restorable_timers(TWO)
            .map_or_else(Vec::new, |image| image.rows.clone());
        let saved1 = Self::seen(&book1, timer_names(&rows1)?);
        let saved2 = Self::seen(&book2, timer_names(&rows2)?);
        let local1 = self.local(self.home, ONE, &saved1)?;
        let local2 = self.local(TWO_NODE, TWO, &saved2)?;
        let mut wire = BTreeSet::new();
        for (_, t, sender) in self.frames::<Credit>(|m| m.t) {
            let run = self
                .run_of(sender)
                .ok_or_else(|| format!("a credit from {sender:?}, which is no run"))?;
            wire.insert((t, run));
        }
        let mut answers = BTreeSet::new();
        for (stream, a) in &sim.net.answers {
            let Some(id) = credit_answer(sim, *stream) else {
                continue;
            };
            let (_, label) = self
                .c
                .request_made(id)
                .ok_or_else(|| format!("an answer to {id}, which no handler sent"))?;
            let kind = answer_kind(&a.answer).ok_or("an answer that says nothing")?;
            let run = self
                .run_of(a.to)
                .ok_or_else(|| format!("an answer for {:?}, which is no run", a.to))?;
            answers.insert((label_of(&label)?, run, kind.to_owned()));
        }
        for parked in self.c.parked_responses() {
            let run = self
                .run_of(parked.process)
                .ok_or_else(|| format!("a Response from {:?}, no run", parked.process))?;
            answers.insert((
                label_of(&parked.label)?,
                run,
                response_kind(parked.kind).to_owned(),
            ));
        }
        let mut client = BTreeMap::new();
        for t in [1, 2] {
            let word = self
                .calls
                .get(&t)
                .map_or("idle", |call| match self.c.ended(call) {
                    None if self.ran.contains(&t) => "waiting",
                    None => "sending",
                    Some(Ok(_)) => "ok",
                    Some(Err(CallError::NeverRan(_))) => "neverRan",
                    Some(Err(CallError::Handler(_))) => "failed",
                    Some(Err(_)) => "unknown",
                });
            client.insert(t, word.to_owned());
        }
        let attempts = self
            .frames::<Transfer>(|m| m.t)
            .into_iter()
            .map(|(_, t, _)| t)
            .collect();
        let mut retries = BTreeMap::new();
        for row in &rows1 {
            retries.insert(label_of(&row.name)?, row.retries_left);
        }
        Ok(Real {
            saved1,
            local1,
            saved2,
            local2,
            wire,
            answers,
            client,
            attempts,
            retries,
            debits: book1.debits,
            credits: book2.credits,
            resends: book1.resends,
        })
    }
}

fn holds_nothing(c: &Cluster<Sim>, home: u64) -> Vec<Step> {
    let mut steps = c.io_steps();
    steps.extend(c.net_steps());
    for node in 1..=NODES {
        steps.extend(c.executor_steps(node));
    }
    let h = Holding {
        home,
        old: None,
        polls: true,
        io: true,
    };
    steps.retain(|s| !holds(h, c, s));
    steps
}

fn label_of(text: &str) -> Res<u64> {
    text.parse()
        .map_err(|_| format!("{text:?} names no transfer"))
}

fn timer_names(rows: &[temperd_storage::db::TimerRow]) -> Res<BTreeSet<u64>> {
    rows.iter().map(|row| label_of(&row.name)).collect()
}

fn answer_kind(a: &temperd_messaging::wire::Answer) -> Option<&'static str> {
    Some(match a.kind.as_ref()? {
        answer::Kind::Ok(_) => "reply",
        answer::Kind::HandlerError(_) => "handler",
        answer::Kind::Unknown(_) => "unknown",
        answer::Kind::Refused(_) => "neverRan",
        // A copy of a frame says nothing of how its send ended.
        answer::Kind::Copy(_) => return None,
    })
}

const fn response_kind(kind: temperd::frame::ResponseKind) -> &'static str {
    match kind {
        temperd::frame::ResponseKind::Reply => "reply",
        temperd::frame::ResponseKind::HandlerFailed => "handler",
        temperd::frame::ResponseKind::NeverRan => "neverRan",
        temperd::frame::ResponseKind::Unknown => "unknown",
        temperd::frame::ResponseKind::Unspecified => "nobody wrote this",
    }
}

fn response_word(kind: &str) -> &'static str {
    match kind {
        "reply" => "reply",
        "handler" => "handler",
        "neverRan" => "neverRan",
        _ => "unknown",
    }
}
