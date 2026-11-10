//! The transfer a storm runs: the plan's, with a client that retries, so `Transfer` recognises its id as `Credit` does. It keeps
//! a ledger of what it did beside its balance, so the audit can read each account's history from what the bucket holds.
use prost::Name;
use std::{
    collections::BTreeMap,
    future::poll_fn,
    sync::{Arc, Mutex, PoisonError},
    task::Poll,
    time::Duration,
};
use temperd::{
    Actor, Ctx, Handler, Message, Payload, RequestError, Response, Result, Timer, actor,
};

/// How many times a firing may fail before its timer goes. Far more than faults alone can spend.
const RETRIES: u32 = 8;
/// How many a doomed transfer's timer gets, which is what the failure A14 needs.
const DOOMED_RETRIES: u32 = 2;

/// Adds to a balance, once for each id.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Deposit {
    /// What makes a repeat a repeat.
    #[prost(string, tag = "1")]
    pub id: String,
    /// How much.
    #[prost(int64, tag = "2")]
    pub amount: i64,
}
/// What a balance is now.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Balance {
    /// How much.
    #[prost(int64, tag = "1")]
    pub amount: i64,
}
/// Moves money to another account, once for each id.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Transfer {
    /// What makes a repeat a repeat.
    #[prost(string, tag = "1")]
    pub id: String,
    /// The other account's key.
    #[prost(string, tag = "2")]
    pub to: String,
    /// How much.
    #[prost(int64, tag = "3")]
    pub amount: i64,
    /// How long before the credit is asked for again.
    #[prost(uint64, tag = "4")]
    pub retry_ms: u64,
    /// Its timer's firings all fail, so it can run out of retries.
    #[prost(bool, tag = "5")]
    pub doomed: bool,
    /// The handler waits on an outside call first.
    #[prost(bool, tag = "6")]
    pub slow: bool,
    /// Its credit fails until this time.
    #[prost(uint64, tag = "7")]
    pub credit_fails_until_ms: u64,
    /// Its credit's handler hangs until this time, so only its limit can end it.
    #[prost(uint64, tag = "8")]
    pub credit_hangs_until_ms: u64,
}
/// A reply with nothing in it.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Empty {}
/// Adds a transfer to the balance here, once.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credit {
    /// The transfer.
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    /// How much.
    #[prost(int64, tag = "2")]
    pub amount: i64,
    /// This handler fails until this time.
    #[prost(uint64, tag = "3")]
    pub fails_until_ms: u64,
    /// The handler waits on an outside call first.
    #[prost(bool, tag = "4")]
    pub slow: bool,
    /// This handler hangs until this time.
    #[prost(uint64, tag = "5")]
    pub hangs_until_ms: u64,
}
/// Says a credit ran.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credited {
    /// The transfer.
    #[prost(string, tag = "1")]
    pub transfer_id: String,
}
/// Asks for a credit again.
#[derive(Clone, PartialEq, prost::Message)]
pub struct RetryCredit {
    /// The transfer.
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    /// The other account's key.
    #[prost(string, tag = "2")]
    pub to: String,
    /// How long before the next time.
    #[prost(uint64, tag = "3")]
    pub retry_ms: u64,
    /// See [`Transfer::doomed`].
    #[prost(bool, tag = "4")]
    pub doomed: bool,
    /// See [`Credit::fails_until_ms`].
    #[prost(uint64, tag = "5")]
    pub credit_fails_until_ms: u64,
    /// See [`Credit::hangs_until_ms`].
    #[prost(uint64, tag = "6")]
    pub credit_hangs_until_ms: u64,
}
/// Says a transfer left, with no answer wanted.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Note {}
/// Reads an account.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Read {}
/// A transfer this account made.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Debit {
    /// The other account's key.
    #[prost(string, tag = "1")]
    pub to: String,
    /// How much.
    #[prost(int64, tag = "2")]
    pub amount: i64,
    /// Whether its timer's firings fail.
    #[prost(bool, tag = "3")]
    pub doomed: bool,
}
/// What an account saves. Its maps are `btree_map`s, because prost encodes a `HashMap` in a random order, and a run has to
/// reproduce.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct AccountState {
    /// What it holds.
    #[prost(int64, tag = "1")]
    pub balance: i64,
    /// Each deposit, by its id.
    #[prost(btree_map = "string, int64", tag = "2")]
    pub deposits: BTreeMap<String, i64>,
    /// Each transfer that left here, by its id.
    #[prost(btree_map = "string, message", tag = "3")]
    pub debits: BTreeMap<String, Debit>,
    /// Those not known to have arrived.
    #[prost(btree_map = "string, int64", tag = "4")]
    pub pending: BTreeMap<String, i64>,
    /// Each transfer that arrived here, by its id.
    #[prost(btree_map = "string, int64", tag = "5")]
    pub applied: BTreeMap<String, i64>,
    /// Plain sends that reached this account, which only have to do no harm.
    #[prost(uint64, tag = "6")]
    pub notes: u64,
}

macro_rules! named {
    ($($t:ty => $n:literal),* $(,)?) => {$(impl Name for $t {
        const NAME: &'static str = $n;
        const PACKAGE: &'static str = "storm";
    })*};
}
named!(
    Deposit => "Deposit", Transfer => "Transfer", Credit => "Credit", RetryCredit => "RetryCredit", Read => "Read",
    Note => "Note",
);
impl Message for Deposit {
    type Reply = Balance;
}
impl Message for Transfer {
    type Reply = Empty;
}
impl Message for Credit {
    type Reply = Credited;
    const LIMIT: Option<Duration> = Some(Duration::from_secs(3));
}
impl Message for Note {
    type Reply = Empty;
}
impl Message for Read {
    type Reply = AccountState;
}
impl Payload for RetryCredit {}

/// A fake of an outside client, provided at start, as a test provides any client. A call gives way once, as a real wait does,
/// and whatever runs the schedule says when it comes back.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outside;

/// One account's `activate` fails for a while, as one whose saved state could not yet be read.
#[derive(Clone, Copy, Debug, Default)]
pub struct BadHook {
    /// Whose.
    pub address: &'static str,
    /// From when.
    pub from_ms: u64,
    /// Until when.
    pub until_ms: u64,
}

impl Outside {
    /// Wait on the outside world.
    pub async fn call(&self) {
        let mut waited = false;
        poll_fn(move |_| {
            if waited {
                Poll::Ready(())
            } else {
                waited = true;
                Poll::Pending
            }
        })
        .await;
    }
}

/// How a `Response` ended, as the actor read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heard {
    /// A reply of the type it asked for.
    Reply,
    /// The handler failed.
    Handler,
    /// No handler ran.
    NeverRan,
    /// A handler may have run.
    Unknown,
    /// The reply did not decode.
    BadReply,
}

/// A `Response`'s handler ran.
#[derive(Clone, Debug)]
pub struct Run {
    /// The actor it ran on.
    pub at: String,
    /// The label it held.
    pub label: String,
    /// What it held.
    pub heard: Heard,
    /// The transfer its reply named, if it held a reply.
    pub reply_names: Option<String>,
}

/// What handlers saw, across every node, for the audit. It is memory, like a test's own log, so a run that later rolled back
/// is here too.
#[derive(Debug, Default)]
pub struct Observed {
    /// Each run of a `Response`'s handler.
    pub runs: Mutex<Vec<Run>>,
    /// A handler's time that moved during its run.
    pub moved_clocks: Mutex<Vec<String>>,
    /// What else was reached, by how many times.
    pub reached: Mutex<BTreeMap<&'static str, u64>>,
    /// How many times a `Response`'s handler has failed on purpose, by its label.
    failed: Mutex<BTreeMap<String, u32>>,
}

impl Observed {
    fn may_fail(&self, label: &str) -> bool {
        let mut failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        let times = failed.entry(label.to_owned()).or_default();
        *times += 1;
        *times <= 2
    }
    fn reach(&self, what: &'static str) {
        *self
            .reached
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(what)
            .or_default() += 1;
    }
}

/// An account, as a storm runs it.
#[actor(name = "account", state_version = 1, handles(
    Deposit, Read, Transfer, Credit, Note, Response<Credit>, Timer<RetryCredit>
))]
#[derive(Debug)]
pub struct Account {
    state: AccountState,
}

impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        let hook = ctx.dep::<BadHook>()?;
        if ctx.address() == hook.address && (hook.from_ms..hook.until_ms).contains(&ctx.now().0) {
            return Err(format!("{} cannot load yet", ctx.address()));
        }
        Ok(Self {
            state: ctx.kv().get("state")?.unwrap_or_default(),
        })
    }
}

/// Wait on the outside, if told to, and check that a handler's time holds across the wait.
async fn outside_call(slow: bool, ctx: &Ctx<Account>) -> Result {
    if !slow {
        return Ok(());
    }
    let before = ctx.now();
    ctx.dep::<Outside>()?.call().await;
    if ctx.now() != before {
        ctx.dep::<Arc<Observed>>()?
            .moved_clocks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!(
                "{}: {before:?} became {:?}",
                ctx.address(),
                ctx.now()
            ));
    }
    Ok(())
}

impl Handler<Deposit> for Account {
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        if !self.state.deposits.contains_key(&msg.id) {
            self.state.balance += msg.amount;
            self.state.deposits.insert(msg.id, msg.amount);
            ctx.kv().put("state", &self.state)?;
        }
        Ok(Balance {
            amount: self.state.balance,
        })
    }
}

impl Handler<Read> for Account {
    async fn handle(&mut self, _: Read, _: &mut Ctx<Self>) -> Result<AccountState> {
        Ok(self.state.clone())
    }
}

impl Handler<Transfer> for Account {
    async fn handle(&mut self, msg: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        outside_call(msg.slow, ctx).await?;
        if self.state.debits.contains_key(&msg.id) {
            ctx.dep::<Arc<Observed>>()?
                .reach("a repeat transfer did nothing");
            return Ok(Empty {});
        }
        // Memory changes first, so a failure that kept this instance would show in the ledger.
        self.state.balance -= msg.amount;
        if self.state.balance < 0 {
            ctx.dep::<Arc<Observed>>()?.reach("a transfer was declined");
            return Err(format!("{} cannot pay {}", ctx.address(), msg.amount));
        }
        self.state.pending.insert(msg.id.clone(), msg.amount);
        self.state.debits.insert(
            msg.id.clone(),
            Debit {
                to: msg.to.clone(),
                amount: msg.amount,
                doomed: msg.doomed,
            },
        );
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Self>(&msg.to);
        ctx.request(
            to,
            &msg.id,
            Credit {
                transfer_id: msg.id.clone(),
                amount: msg.amount,
                fails_until_ms: msg.credit_fails_until_ms,
                slow: msg.slow,
                hangs_until_ms: msg.credit_hangs_until_ms,
            },
        )?;
        ctx.send(ctx.actor::<Self>(&msg.to), Note {})?;
        let retry = RetryCredit {
            transfer_id: msg.id.clone(),
            to: msg.to,
            retry_ms: msg.retry_ms,
            doomed: msg.doomed,
            credit_fails_until_ms: msg.credit_fails_until_ms,
            credit_hangs_until_ms: msg.credit_hangs_until_ms,
        };
        let retries = if msg.doomed { DOOMED_RETRIES } else { RETRIES };
        ctx.set_timer(
            &msg.id,
            ctx.now() + Duration::from_millis(msg.retry_ms),
            retry,
            retries,
        )?;
        Ok(Empty {})
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        outside_call(msg.slow, ctx).await?;
        if ctx.now().0 < msg.hangs_until_ms {
            ctx.dep::<Arc<Observed>>()?
                .reach("a credit hung until its limit");
            std::future::pending::<()>().await;
        }
        if ctx.now().0 < msg.fails_until_ms {
            // As above: this change to memory must not last.
            self.state.balance += msg.amount;
            return Err(format!("{} is not taking credits yet", ctx.address()));
        }
        if self.state.applied.contains_key(&msg.transfer_id) {
            ctx.dep::<Arc<Observed>>()?.reach("a repeat credit");
        } else {
            self.state.balance += msg.amount;
            self.state
                .applied
                .insert(msg.transfer_id.clone(), msg.amount);
            ctx.kv().put("state", &self.state)?;
        }
        Ok(Credited {
            transfer_id: msg.transfer_id,
        })
    }
}

impl Handler<Note> for Account {
    async fn handle(&mut self, _: Note, ctx: &mut Ctx<Self>) -> Result<Empty> {
        self.state.notes += 1;
        ctx.kv().put("state", &self.state)?;
        Ok(Empty {})
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let (heard, reply_names) = match &response.result {
            Ok(done) => (Heard::Reply, Some(done.transfer_id.clone())),
            Err(RequestError::Handler(_)) => (Heard::Handler, None),
            Err(RequestError::NeverRan(_)) => (Heard::NeverRan, None),
            Err(RequestError::Unknown(_)) => (Heard::Unknown, None),
            Err(RequestError::BadReply(_)) => (Heard::BadReply, None),
        };
        let observed = ctx.dep::<Arc<Observed>>()?;
        observed
            .runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Run {
                at: ctx.address().to_owned(),
                label: response.label.clone(),
                heard,
                reply_names,
            });
        // Now and then a `Response`'s own handler fails, and only the timer recovers from that. Never more than twice for one
        // transfer: a failure tied to the time alone can meet every retry of a timer, and then the transfer never ends, which is
        // correct and says nothing.
        if ctx.now().0.is_multiple_of(11) && observed.may_fail(&response.label) {
            observed.reach("a Response's handler failed");
            return Err("this Response's handler failed".to_owned());
        }
        if let Ok(done) = response.result {
            if self.state.pending.remove(&done.transfer_id).is_some() {
                ctx.kv().put("state", &self.state)?;
            }
            ctx.cancel_timer(&done.transfer_id)?;
        }
        Ok(())
    }
}

impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, timer: Timer<RetryCredit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let retry = timer.payload;
        let Some(amount) = self.state.pending.get(&retry.transfer_id).copied() else {
            return Ok(());
        };
        let observed = ctx.dep::<Arc<Observed>>()?;
        if retry.doomed {
            observed.reach("a doomed timer's firing failed");
            return Err(format!("{}'s timer always fails", retry.transfer_id));
        }
        let to = ctx.actor::<Self>(&retry.to);
        ctx.request(
            to,
            &retry.transfer_id,
            Credit {
                transfer_id: retry.transfer_id.clone(),
                amount,
                fails_until_ms: retry.credit_fails_until_ms,
                slow: false,
                hangs_until_ms: retry.credit_hangs_until_ms,
            },
        )?;
        let name = retry.transfer_id.clone();
        let deadline = ctx.now() + Duration::from_millis(retry.retry_ms);
        ctx.set_timer(&name, deadline, retry, RETRIES)?;
        observed.reach("a timer fired and was set again");
        Ok(())
    }
}

// ---- What a second release adds, for the storm with two releases ----

/// Counts an id, on both releases.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Add {
    /// What it counts.
    #[prost(string, tag = "1")]
    pub id: String,
}
/// A message only the new release has, for an actor type both have.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Mark {
    /// What it marks.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Sets a timer with a payload only the new release has, this long from now, if not zero.
    #[prost(uint64, tag = "2")]
    pub tick_after_ms: u64,
}
/// A message for the actor type only the new release has.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Entry {
    /// What it records.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Sets a timer this long from now, if not zero.
    #[prost(uint64, tag = "2")]
    pub sweep_after_ms: u64,
}
/// A timer payload only the new release has.
#[derive(Clone, PartialEq, prost::Message)]
pub struct MarkTick {
    /// The mark.
    #[prost(string, tag = "1")]
    pub id: String,
}
/// The timer of the actor type only the new release has.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Sweep {
    /// The entry.
    #[prost(string, tag = "1")]
    pub id: String,
}
/// Ids, saved under a key of their own. The new release adds rows and no field to what the old one saves, as the two-release rule
/// asks.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct Ids {
    /// Each id.
    #[prost(btree_map = "string, bool", tag = "1")]
    pub ids: BTreeMap<String, bool>,
}
named!(Add => "Add", Mark => "Mark", Entry => "Entry", MarkTick => "MarkTick", Sweep => "Sweep");
impl Message for Add {
    type Reply = Empty;
}
impl Message for Mark {
    type Reply = Empty;
}
impl Message for Entry {
    type Reply = Empty;
}
impl Payload for MarkTick {}
impl Payload for Sweep {}

fn ids_with<A: temperd::Registered>(ctx: &mut Ctx<A>, key: &str, id: String) -> Result<()> {
    let mut saved: Ids = ctx.kv().get(key)?.unwrap_or_default();
    saved.ids.insert(id, true);
    ctx.kv().put(key, &saved)
}

/// A tally on the old release.
#[actor(name = "tally", state_version = 1, handles(Add))]
#[derive(Debug)]
pub struct OldTally;
impl Actor for OldTally {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Add> for OldTally {
    async fn handle(&mut self, msg: Add, ctx: &mut Ctx<Self>) -> Result<Empty> {
        ids_with(ctx, "adds", msg.id)?;
        Ok(Empty {})
    }
}

/// A tally on the new release, which knows a message and a timer the old one does not.
#[actor(name = "tally", state_version = 1, handles(Add, Mark, Timer<MarkTick>))]
#[derive(Debug)]
pub struct NewTally;
impl Actor for NewTally {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Add> for NewTally {
    async fn handle(&mut self, msg: Add, ctx: &mut Ctx<Self>) -> Result<Empty> {
        ids_with(ctx, "adds", msg.id)?;
        Ok(Empty {})
    }
}
impl Handler<Mark> for NewTally {
    async fn handle(&mut self, msg: Mark, ctx: &mut Ctx<Self>) -> Result<Empty> {
        ctx.dep::<Arc<Observed>>()?.reach("a new message ran");
        ids_with(ctx, "marks", msg.id.clone())?;
        if msg.tick_after_ms > 0 {
            let at = ctx.now() + Duration::from_millis(msg.tick_after_ms);
            let name = format!("mark-{}", msg.id);
            ctx.set_timer(&name, at, MarkTick { id: msg.id }, RETRIES)?;
        }
        Ok(Empty {})
    }
}
impl Handler<Timer<MarkTick>> for NewTally {
    async fn handle(&mut self, timer: Timer<MarkTick>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.dep::<Arc<Observed>>()?.reach("a new payload ran");
        ids_with(ctx, "ticks", timer.payload.id)
    }
}

/// The actor type only the new release has.
#[actor(name = "ledger", state_version = 1, handles(Entry, Timer<Sweep>))]
#[derive(Debug)]
pub struct Ledger;
impl Actor for Ledger {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Entry> for Ledger {
    async fn handle(&mut self, msg: Entry, ctx: &mut Ctx<Self>) -> Result<Empty> {
        ctx.dep::<Arc<Observed>>()?.reach("a new type ran");
        ids_with(ctx, "entries", msg.id.clone())?;
        if msg.sweep_after_ms > 0 {
            let at = ctx.now() + Duration::from_millis(msg.sweep_after_ms);
            let name = format!("sweep-{}", msg.id);
            ctx.set_timer(&name, at, Sweep { id: msg.id }, RETRIES)?;
        }
        Ok(Empty {})
    }
}
impl Handler<Timer<Sweep>> for Ledger {
    async fn handle(&mut self, timer: Timer<Sweep>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.dep::<Arc<Observed>>()?.reach("a new type's timer ran");
        ids_with(ctx, "swept", timer.payload.id)
    }
}
