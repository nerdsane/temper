//! The plan's transfer, as its section 9 writes it, with a log of what the handlers saw. Its maps are `btree_map`s, because a run
//! has to reproduce. A test binary uses some of this.
#![allow(dead_code)]
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use temperd::*;

pub const RETRY_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq, prost::Message)]
pub struct Empty {}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Deposit {
    #[prost(int64, tag = "1")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Balance {
    #[prost(int64, tag = "1")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Transfer {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub to: String,
    #[prost(int64, tag = "3")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credit {
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    #[prost(int64, tag = "2")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credited {
    #[prost(string, tag = "1")]
    pub transfer_id: String,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct RetryCredit {
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    #[prost(string, tag = "2")]
    pub to: String,
}
/// Asks for a credit and sets no timer, which the failure A13 is about.
#[derive(Clone, PartialEq, prost::Message)]
pub struct AskOnly {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub to: String,
    #[prost(int64, tag = "3")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Read {}
/// Saves a row and replies with this many bytes.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Big {
    #[prost(uint64, tag = "1")]
    pub reply_bytes: u64,
    #[prost(bytes = "vec", tag = "2")]
    pub fill: Vec<u8>,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct BigReply {
    #[prost(bytes = "vec", tag = "1")]
    pub fill: Vec<u8>,
}
/// Makes a request for `Big`, and for this message tells whether it could.
#[derive(Clone, PartialEq, prost::Message)]
pub struct AskBig {
    #[prost(string, tag = "1")]
    pub to: String,
    #[prost(uint64, tag = "2")]
    pub reply_bytes: u64,
    #[prost(uint64, tag = "3")]
    pub fill_bytes: u64,
    #[prost(uint64, tag = "4")]
    pub label_bytes: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Asked {
    #[prost(string, tag = "1")]
    pub refused: String,
}
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct AccountState {
    #[prost(int64, tag = "1")]
    pub balance: i64,
    #[prost(btree_map = "string, int64", tag = "2")]
    pub pending: BTreeMap<String, i64>,
    #[prost(btree_map = "string, bool", tag = "3")]
    pub applied: BTreeMap<String, bool>,
}
macro_rules! named {
    ($($t:ty => $n:literal),* $(,)?) => {$(impl prost::Name for $t {
        const NAME: &'static str = $n;
        const PACKAGE: &'static str = "bank";
    })*};
}
named!(Deposit => "Deposit", Transfer => "Transfer", Credit => "Credit", RetryCredit => "RetryCredit",
       AskOnly => "AskOnly", Read => "Read", Big => "Big", AskBig => "AskBig");
impl Message for Deposit {
    type Reply = Balance;
}
impl Message for Transfer {
    type Reply = Empty;
}
impl Message for Credit {
    type Reply = Credited;
}
impl Message for AskOnly {
    type Reply = Empty;
}
impl Message for Read {
    type Reply = AccountState;
}
impl Message for Big {
    type Reply = BigReply;
}
impl Message for AskBig {
    type Reply = Asked;
}
impl Payload for RetryCredit {}

/// What the handlers saw, across every node, and what a test tells them to do.
#[derive(Debug, Default)]
pub struct Seen {
    pub credit_runs: AtomicU64,
    pub firings: AtomicU64,
    /// Who heard a `Response`, its label and its error if it had one.
    pub responses: Mutex<Vec<(String, String, Option<RequestError>)>>,
    /// While true, `Credit`'s handler fails, having changed its memory first.
    pub credits_fail: AtomicBool,
    /// While true, a firing's handler fails.
    pub firings_fail: AtomicBool,
    /// How each request for `Big` ended, with its reply's size.
    pub bigs: Mutex<Vec<std::result::Result<usize, RequestError>>>,
}
impl Seen {
    pub fn credit_runs(&self) -> u64 {
        self.credit_runs.load(Ordering::Relaxed)
    }
    pub fn firings(&self) -> u64 {
        self.firings.load(Ordering::Relaxed)
    }
    pub fn responses(&self) -> Vec<(String, String, Option<RequestError>)> {
        self.responses.lock().unwrap().clone()
    }
}

#[actor(name = "account", state_version = 1, handles(
    Deposit, Read, Transfer, AskOnly, Credit, Response<Credit>, Timer<RetryCredit>,
    Big, AskBig, Response<Big>
))]
#[derive(Debug)]
pub struct Account {
    state: AccountState,
}

impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self {
            state: ctx.kv().get("state")?.unwrap_or_default(),
        })
    }
}

impl Handler<Deposit> for Account {
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        self.state.balance += msg.amount;
        ctx.kv().put("state", &self.state)?;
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
    // This is the design's handler, which does not recognise a repeat. A3 is about that.
    async fn handle(&mut self, msg: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        self.state.balance -= msg.amount;
        self.state.pending.insert(msg.id.clone(), msg.amount);
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Self>(&msg.to);
        ctx.request(
            to,
            &msg.id,
            Credit {
                transfer_id: msg.id.clone(),
                amount: msg.amount,
            },
        )?;
        let retry = RetryCredit {
            transfer_id: msg.id.clone(),
            to: msg.to,
        };
        ctx.set_timer(&msg.id, ctx.now() + RETRY_AFTER, retry, 3)?;
        Ok(Empty {})
    }
}

impl Handler<AskOnly> for Account {
    async fn handle(&mut self, msg: AskOnly, ctx: &mut Ctx<Self>) -> Result<Empty> {
        self.state.balance -= msg.amount;
        self.state.pending.insert(msg.id.clone(), msg.amount);
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Self>(&msg.to);
        ctx.request(
            to,
            &msg.id,
            Credit {
                transfer_id: msg.id.clone(),
                amount: msg.amount,
            },
        )?;
        Ok(Empty {})
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        let seen = ctx.dep::<Arc<Seen>>()?;
        seen.credit_runs.fetch_add(1, Ordering::Relaxed);
        if seen.credits_fail.load(Ordering::Relaxed) {
            self.state.balance += 1_000_000;
            return Err("this account takes no credits today".to_owned());
        }
        if self
            .state
            .applied
            .insert(msg.transfer_id.clone(), true)
            .is_none()
        {
            self.state.balance += msg.amount;
            ctx.kv().put("state", &self.state)?;
        }
        Ok(Credited {
            transfer_id: msg.transfer_id,
        })
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.dep::<Arc<Seen>>()?.responses.lock().unwrap().push((
            ctx.address().to_owned(),
            response.label.clone(),
            response.result.as_ref().err().cloned(),
        ));
        if let Ok(done) = response.result {
            self.state.pending.remove(&done.transfer_id);
            ctx.kv().put("state", &self.state)?;
            ctx.cancel_timer(&done.transfer_id)?;
        }
        Ok(())
    }
}

impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, timer: Timer<RetryCredit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let seen = ctx.dep::<Arc<Seen>>()?;
        seen.firings.fetch_add(1, Ordering::Relaxed);
        if seen.firings_fail.load(Ordering::Relaxed) {
            return Err("this timer's handler fails".to_owned());
        }
        let retry = timer.payload;
        let amount = *self
            .state
            .pending
            .get(&retry.transfer_id)
            .ok_or("the timer names no pending transfer")?;
        let to = ctx.actor::<Self>(&retry.to);
        ctx.request(
            to,
            &retry.transfer_id,
            Credit {
                transfer_id: retry.transfer_id.clone(),
                amount,
            },
        )?;
        let name = retry.transfer_id.clone();
        ctx.set_timer(&name, ctx.now() + RETRY_AFTER, retry, 3)
    }
}

impl Handler<Big> for Account {
    async fn handle(&mut self, msg: Big, ctx: &mut Ctx<Self>) -> Result<BigReply> {
        self.state.balance += 1;
        ctx.kv().put("state", &self.state)?;
        Ok(BigReply {
            fill: vec![7; usize::try_from(msg.reply_bytes).unwrap()],
        })
    }
}

impl Handler<AskBig> for Account {
    async fn handle(&mut self, msg: AskBig, ctx: &mut Ctx<Self>) -> Result<Asked> {
        let to = ctx.actor::<Self>(&msg.to);
        let big = Big {
            reply_bytes: msg.reply_bytes,
            fill: vec![7; usize::try_from(msg.fill_bytes).unwrap()],
        };
        Ok(Asked {
            refused: ctx
                .request(
                    to,
                    &"l".repeat(usize::try_from(msg.label_bytes).unwrap()),
                    big,
                )
                .err()
                .unwrap_or_default(),
        })
    }
}

impl Handler<Response<Big>> for Account {
    async fn handle(&mut self, response: Response<Big>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.dep::<Arc<Seen>>()?
            .bigs
            .lock()
            .unwrap()
            .push(response.result.map(|reply| reply.fill.len()));
        Ok(())
    }
}
