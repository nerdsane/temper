//! The bank: one actor per account, written with `#[actor]`. See `apps/bank/src/lib.rs` for the same bank on the low-level trait.
//!
//! An account keeps one saved value, `AccountState`, under the key `state`, and holds a copy in memory. A handler changes the
//! copy and saves it. A handler that fails rolls back, and the next message gets a fresh instance from `activate`.
//!
//! The money leaves in `Transfer`, and in the same commit a `Credit` goes through `ctx.request` and a check timer is set. A
//! request is not durable past the commit: a crash of this node forgets it, and no `Response` ever comes. So the timer sends the
//! `Credit` again until a `Response` says it ran, and only the repeat check on `Credit` makes that safe.
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use temperd::{Actor, Ctx, Handler, Message, Payload, Response, Result, Timer, actor};

/// How long a check timer that found the transfer unfinished waits before it looks again.
pub const RECHECK: Duration = Duration::from_secs(5);

/// What a run may break on purpose, so that the verdicts have something to catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sabotage {
    None,
    /// `Credit` has no repeat check.
    DoubleCredit,
    /// A check timer does nothing.
    NoTimer,
}
impl Sabotage {
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        match text {
            "none" => Ok(Self::None),
            "double-credit" => Ok(Self::DoubleCredit),
            "no-timer" => Ok(Self::NoTimer),
            other => Err(format!("no sabotage called {other}")),
        }
    }
}

/// What a handler reaches through `ctx.dep`.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub node: u64,
    pub sabotage: Sabotage,
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

// ---- The messages. Generated code would get these from a `.proto`, and no `protoc` is installed here. ----

#[derive(Clone, PartialEq, prost::Message)]
pub struct Deposit {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    #[prost(uint64, tag = "2")]
    pub amount: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Deposited {
    #[prost(bool, tag = "1")]
    pub repeat: bool,
    #[prost(uint64, tag = "2")]
    pub balance: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Balance {}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Amount {
    #[prost(uint64, tag = "1")]
    pub amount: u64,
}
/// `hold` keeps the first `Credit` back, so that only the check timer can finish this transfer.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Transfer {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    #[prost(string, tag = "2")]
    pub to: String,
    #[prost(uint64, tag = "3")]
    pub amount: u64,
    #[prost(uint64, tag = "4")]
    pub check_ms: u64,
    #[prost(bool, tag = "5")]
    pub hold: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, prost::Enumeration)]
#[repr(i32)]
pub enum State {
    Pending = 0,
    Settled = 1,
    Declined = 2,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Transferred {
    #[prost(bool, tag = "1")]
    pub repeat: bool,
    #[prost(enumeration = "State", tag = "2")]
    pub state: i32,
    #[prost(uint64, tag = "3")]
    pub balance: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credit {
    #[prost(uint64, tag = "1")]
    pub transfer_id: u64,
    #[prost(string, tag = "2")]
    pub from: String,
    #[prost(uint64, tag = "3")]
    pub amount: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credited {
    #[prost(uint64, tag = "1")]
    pub transfer_id: u64,
    #[prost(uint64, tag = "2")]
    pub balance: u64,
}
/// Everything the account holds, for the checks at the end of a run.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Dump {}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Check {
    #[prost(uint64, tag = "1")]
    pub transfer_id: u64,
}

// ---- What an account saves ----

#[derive(Clone, PartialEq, prost::Message)]
pub struct AccountState {
    #[prost(uint64, tag = "1")]
    pub balance: u64,
    #[prost(btree_map = "uint64, message", tag = "2")]
    pub deposits: std::collections::BTreeMap<u64, DepositRow>,
    #[prost(btree_map = "uint64, message", tag = "3")]
    pub out: std::collections::BTreeMap<u64, OutRow>,
    #[prost(btree_map = "uint64, message", tag = "4")]
    pub credits: std::collections::BTreeMap<u64, CreditRow>,
    #[prost(btree_map = "uint64, message", tag = "5")]
    pub fired: std::collections::BTreeMap<u64, FiredRow>,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct DepositRow {
    #[prost(uint64, tag = "1")]
    pub amount: u64,
    #[prost(uint64, tag = "2")]
    pub node: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct OutRow {
    #[prost(string, tag = "1")]
    pub to: String,
    #[prost(uint64, tag = "2")]
    pub amount: u64,
    #[prost(enumeration = "State", tag = "3")]
    pub state: i32,
    #[prost(uint64, tag = "4")]
    pub node: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct CreditRow {
    #[prost(string, tag = "1")]
    pub from: String,
    #[prost(uint64, tag = "2")]
    pub amount: u64,
    /// How often it applied, which must be 1.
    #[prost(uint64, tag = "3")]
    pub times: u64,
    #[prost(uint64, tag = "4")]
    pub node: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct FiredRow {
    #[prost(uint64, tag = "1")]
    pub times: u64,
    #[prost(uint64, tag = "2")]
    pub node: u64,
    #[prost(uint64, tag = "3")]
    pub resends: u64,
}

macro_rules! named {
    ($($t:ty => $n:literal),* $(,)?) => {$(impl prost::Name for $t {
        const NAME: &'static str = $n;
        const PACKAGE: &'static str = "bank";
    })*};
}
named!(Deposit => "Deposit", Balance => "Balance", Transfer => "Transfer", Credit => "Credit", Dump => "Dump", Check => "Check");
impl Message for Deposit {
    type Reply = Deposited;
}
impl Message for Balance {
    type Reply = Amount;
}
impl Message for Transfer {
    type Reply = Transferred;
}
impl Message for Credit {
    type Reply = Credited;
}
impl Message for Dump {
    type Reply = AccountState;
}
impl Payload for Check {}

// ---- The actor ----

#[actor(name = "account", state_version = 1, handles(
    Deposit, Balance, Transfer, Credit, Response<Credit>, Timer<Check>, Dump
))]
pub struct Account {
    state: AccountState,
}

impl Account {
    fn save(&self, ctx: &mut Ctx<Self>) -> Result {
        ctx.kv().put("state", &self.state)
    }
    fn request_credit(ctx: &mut Ctx<Self>, id: u64, to: &str, amount: u64) -> Result {
        let credit = Credit {
            transfer_id: id,
            from: ctx.address().to_owned(),
            amount,
        };
        ctx.request(ctx.actor::<Self>(to), &id.to_string(), credit)
    }
}

impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        let node = ctx.dep::<Settings>()?.node;
        println!(
            "EV load account={} node={node} at={}",
            ctx.address(),
            wall_ms()
        );
        Ok(Self {
            state: ctx.kv().get("state")?.unwrap_or_default(),
        })
    }
}

impl Handler<Deposit> for Account {
    /// A repeated ID does nothing, so a client that heard no answer can send it again.
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Deposited> {
        let node = ctx.dep::<Settings>()?.node;
        if self.state.deposits.contains_key(&msg.id) {
            return Ok(Deposited {
                repeat: true,
                balance: self.state.balance,
            });
        }
        self.state.balance += msg.amount;
        let row = DepositRow {
            amount: msg.amount,
            node,
        };
        self.state.deposits.insert(msg.id, row);
        self.save(ctx)?;
        println!(
            "EV deposit id={} account={} node={node} at={}",
            msg.id,
            ctx.address(),
            wall_ms()
        );
        Ok(Deposited {
            repeat: false,
            balance: self.state.balance,
        })
    }
}

impl Handler<Balance> for Account {
    async fn handle(&mut self, _: Balance, _: &mut Ctx<Self>) -> Result<Amount> {
        Ok(Amount {
            amount: self.state.balance,
        })
    }
}

impl Handler<Transfer> for Account {
    async fn handle(&mut self, msg: Transfer, ctx: &mut Ctx<Self>) -> Result<Transferred> {
        let node = ctx.dep::<Settings>()?.node;
        let id = msg.id;
        if let Some(out) = self.state.out.get(&id) {
            return Ok(Transferred {
                repeat: true,
                state: out.state,
                balance: self.state.balance,
            });
        }
        let state = if self.state.balance < msg.amount {
            State::Declined
        } else {
            State::Pending
        };
        let row = OutRow {
            to: msg.to.clone(),
            amount: msg.amount,
            state: state as i32,
            node,
        };
        self.state.out.insert(id, row);
        if state == State::Pending {
            self.state.balance -= msg.amount;
        }
        self.save(ctx)?;
        if state == State::Pending {
            let deadline = ctx.now() + Duration::from_millis(msg.check_ms);
            ctx.set_timer(
                &format!("check/{id}"),
                deadline,
                Check { transfer_id: id },
                3,
            )?;
            if !msg.hold {
                Self::request_credit(ctx, id, &msg.to, msg.amount)?;
            }
            println!(
                "EV transfer id={id} account={} to={} node={node} hold={} at={}",
                ctx.address(),
                msg.to,
                msg.hold,
                wall_ms()
            );
        }
        Ok(Transferred {
            repeat: false,
            state: state as i32,
            balance: self.state.balance,
        })
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        let settings = ctx.dep::<Settings>()?;
        let id = msg.transfer_id;
        let check = settings.sabotage != Sabotage::DoubleCredit;
        if !(check && self.state.credits.contains_key(&id)) {
            self.state.balance += msg.amount;
            let row = self.state.credits.entry(id).or_default();
            row.from = msg.from.clone();
            row.amount = msg.amount;
            row.times += 1;
            row.node = settings.node;
            self.save(ctx)?;
            println!(
                "EV credit id={id} account={} from={} node={} at={}",
                ctx.address(),
                msg.from,
                settings.node,
                wall_ms()
            );
        }
        // Also for a repeat: the first answer may be what was lost.
        Ok(Credited {
            transfer_id: id,
            balance: self.state.balance,
        })
    }
}

impl Handler<Response<Credit>> for Account {
    /// A failure changes nothing, because the timer sends the `Credit` again. Each re-send gets its own `Response`, so a
    /// settled transfer can hear another.
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result {
        let node = ctx.dep::<Settings>()?.node;
        let at = wall_ms();
        match response.result {
            Ok(done) => {
                let id = done.transfer_id;
                let out = self
                    .state
                    .out
                    .get_mut(&id)
                    .ok_or_else(|| format!("a Response for no transfer: {id}"))?;
                if out.state() == State::Pending {
                    out.set_state(State::Settled);
                    self.save(ctx)?;
                }
                println!(
                    "EV response id={id} account={} node={node} at={at}",
                    ctx.address()
                );
            }
            Err(error) => {
                let why = error.to_string().replace(' ', "_");
                println!(
                    "EV response_failed id={} account={} node={node} why={why} at={at}",
                    response.label,
                    ctx.address()
                );
            }
        }
        Ok(())
    }
}

impl Handler<Timer<Check>> for Account {
    async fn handle(&mut self, timer: Timer<Check>, ctx: &mut Ctx<Self>) -> Result {
        let settings = ctx.dep::<Settings>()?;
        if settings.sabotage == Sabotage::NoTimer {
            return Ok(());
        }
        let id = timer.payload.transfer_id;
        let out = self.state.out.get(&id).ok_or("a timer for no transfer")?;
        let (to, amount, set_on) = (out.to.clone(), out.amount, out.node);
        let unfinished = out.state() == State::Pending;
        let fired = self.state.fired.entry(id).or_default();
        fired.times += 1;
        fired.node = settings.node;
        fired.resends += u64::from(unfinished);
        self.save(ctx)?;
        if unfinished {
            Self::request_credit(ctx, id, &to, amount)?;
            let again = ctx.now() + RECHECK;
            ctx.set_timer(&timer.name, again, timer.payload, 3)?;
        }
        let now = wall_ms();
        println!(
            "EV fired id={id} account={} node={} set_on={set_on} late_ms={} attempt={} unfinished={unfinished} at={now}",
            ctx.address(),
            settings.node,
            now.saturating_sub(timer.deadline_ms),
            timer.attempt,
        );
        Ok(())
    }
}

impl Handler<Dump> for Account {
    async fn handle(&mut self, _: Dump, _: &mut Ctx<Self>) -> Result<AccountState> {
        Ok(self.state.clone())
    }
}
