//! The bank: one actor per account, written on temperd's low-level `Actor` trait.
//!
//! A message is one line of text, because the trait moves bytes and this is the least code that lets a
//! person read a log. An account keeps everything in its own database:
//!
//! | Key | Value | Meaning |
//! | --- | --- | --- |
//! | `balance` | `amount` | The money. Missing means 0. |
//! | `dep/<id>` | `amount:node` | A deposit, and the node that applied it. |
//! | `out/<id>` | `to:amount:state:node` | A transfer out. `state` is pending, settled or declined. |
//! | `in/<id>` | `from:amount:times:node` | A credit in. `times` is how often it applied, which must be 1. |
//! | `fired/<id>` | `times:node:resends` | What this transfer's check timer has done. |
//!
//! The money leaves in `Transfer`, and in the same commit a `Credit` goes through `ctx.send` and a check
//! timer is set. `ctx.send` is not durable past the commit: a send lost with its node, or one that spends
//! its budget, tells nobody. So the `Credit` answers with an `Ack`, and a timer that finds no `Ack` sends the
//! `Credit` again. Only the repeat check on `Credit` makes that safe.
//!
//! `ctx.send` can also refuse at once, which today means a read-only context, and a handler never has one.
//! Each site fails its handler if it does, so nothing commits as though the message had left. See the three sites.
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use temperd_execution::actor::{Actor, Ctx, Timer};

/// How long a check timer that found the transfer unfinished waits before it looks again.
pub const RECHECK_MS: u64 = 5_000;
/// The top bit marks an `Ack`'s message ID, so a log can tell it from the `Credit` of that transfer.
const ACK_BIT: u64 = 1 << 63;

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
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "none" => Ok(Self::None),
            "double-credit" => Ok(Self::DoubleCredit),
            "no-timer" => Ok(Self::NoTimer),
            other => Err(format!("no sabotage called {other}")),
        }
    }
}

/// `Actor::activate` gets a `Ctx` and nothing else, so what an actor needs from its node is a global.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub node: u64,
    pub sabotage: Sabotage,
}
static SETTINGS: OnceLock<Settings> = OnceLock::new();
pub fn configure(settings: Settings) {
    SETTINGS.set(settings).expect("configured once");
}
fn settings() -> Settings {
    *SETTINGS.get().expect("the node configures this at start")
}
fn node() -> u64 {
    settings().node
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// What goes to an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Deposit {
        id: u64,
        amount: u64,
    },
    Balance,
    /// `hold` keeps the first `Credit` back, so that only the check timer can finish this transfer.
    Transfer {
        id: u64,
        to: String,
        amount: u64,
        check_ms: u64,
        hold: bool,
    },
    Credit {
        transfer_id: u64,
        from: String,
        amount: u64,
    },
    Ack {
        transfer_id: u64,
    },
    /// Every row, on one line, for the checks at the end of a run.
    Dump,
}
impl Msg {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Deposit { id, amount } => format!("deposit {id} {amount}"),
            Self::Balance => "balance".to_owned(),
            Self::Transfer {
                id,
                to,
                amount,
                check_ms,
                hold,
            } => {
                let first = if *hold { "hold" } else { "send" };
                format!("transfer {id} {to} {amount} {check_ms} {first}")
            }
            Self::Credit {
                transfer_id,
                from,
                amount,
            } => {
                format!("credit {transfer_id} {from} {amount}")
            }
            Self::Ack { transfer_id } => format!("ack {transfer_id}"),
            Self::Dump => "dump".to_owned(),
        }
        .into_bytes()
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let words: Vec<&str> = text.split(' ').collect();
        let number = |word: &str| word.parse::<u64>().map_err(|e| format!("{text}: {e}"));
        match words.as_slice() {
            ["deposit", id, amount] => Ok(Self::Deposit {
                id: number(id)?,
                amount: number(amount)?,
            }),
            ["balance"] => Ok(Self::Balance),
            [
                "transfer",
                id,
                to,
                amount,
                check_ms,
                first @ ("hold" | "send"),
            ] => Ok(Self::Transfer {
                id: number(id)?,
                to: (*to).to_owned(),
                amount: number(amount)?,
                check_ms: number(check_ms)?,
                hold: *first == "hold",
            }),
            ["credit", id, from, amount] => Ok(Self::Credit {
                transfer_id: number(id)?,
                from: (*from).to_owned(),
                amount: number(amount)?,
            }),
            ["ack", id] => Ok(Self::Ack {
                transfer_id: number(id)?,
            }),
            ["dump"] => Ok(Self::Dump),
            _ => Err(format!("not a message: {text}")),
        }
    }
}

fn text(row: Vec<u8>) -> Result<String, String> {
    String::from_utf8(row).map_err(|e| e.to_string())
}
fn balance(ctx: &mut Ctx) -> Result<u64, String> {
    match ctx.get(b"balance")? {
        Some(row) => text(row)?
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string()),
        None => Ok(0),
    }
}
fn set_balance(ctx: &mut Ctx, amount: u64) -> Result<(), String> {
    ctx.put(b"balance", amount.to_string().as_bytes())
}
fn timer_name(id: u64) -> String {
    format!("check/{id}")
}

/// `to:amount:state:node`, as an account keeps a transfer out.
struct Out {
    to: String,
    amount: u64,
    state: String,
    node: u64,
}
impl Out {
    fn encode(&self) -> String {
        format!("{}:{}:{}:{}", self.to, self.amount, self.state, self.node)
    }
    fn decode(row: &str) -> Result<Self, String> {
        let fields: Vec<&str> = row.split(':').collect();
        let [to, amount, state, node] = fields.as_slice() else {
            return Err(format!("a bad transfer row: {row}"));
        };
        Ok(Self {
            to: (*to).to_owned(),
            amount: amount.parse().map_err(|_| format!("a bad amount: {row}"))?,
            state: (*state).to_owned(),
            node: node.parse().map_err(|_| format!("a bad node: {row}"))?,
        })
    }
}

fn credit_message(id: u64, from: &str, amount: u64) -> Vec<u8> {
    Msg::Credit {
        transfer_id: id,
        from: from.to_owned(),
        amount,
    }
    .encode()
}

/// An account holds no state in memory. The database is the whole of it, so a rebuild has nothing to do.
#[derive(Debug)]
pub struct Account;

impl Actor for Account {
    async fn activate(ctx: &mut Ctx) -> Result<Self, String> {
        println!("EV load account={} node={}", ctx.actor(), node());
        Ok(Self)
    }

    async fn handle(&mut self, message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        let reply = match Msg::decode(&message)? {
            Msg::Deposit { id, amount } => deposit(ctx, id, amount)?,
            Msg::Balance => balance(ctx)?.to_string(),
            Msg::Transfer {
                id,
                to,
                amount,
                check_ms,
                hold,
            } => transfer(ctx, id, &to, amount, check_ms, hold)?,
            Msg::Credit {
                transfer_id,
                from,
                amount,
            } => credit(ctx, transfer_id, &from, amount)?,
            Msg::Ack { transfer_id } => ack(ctx, transfer_id)?,
            Msg::Dump => dump(ctx)?,
        };
        Ok(reply.into_bytes())
    }

    async fn on_timer(&mut self, ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        if settings().sabotage == Sabotage::NoTimer {
            return Ok(());
        }
        let id: u64 = text(timer.payload)?
            .parse()
            .map_err(|_| "a bad timer payload")?;
        let key = format!("out/{id}");
        let row = ctx.get(key.as_bytes())?.ok_or("a timer for no transfer")?;
        let out = Out::decode(&text(row)?)?;
        let fired_key = format!("fired/{id}");
        let (times, resends) = match ctx.get(fired_key.as_bytes())? {
            Some(row) => {
                let row = text(row)?;
                let fields: Vec<&str> = row.split(':').collect();
                let [times, _, resends] = fields.as_slice() else {
                    return Err(format!("a bad fired row: {row}"));
                };
                (
                    times.parse::<u64>().map_err(|_| "a bad count")?,
                    resends.parse::<u64>().map_err(|_| "a bad count")?,
                )
            }
            None => (0, 0),
        };
        let unfinished = out.state == "pending";
        let resends = resends + u64::from(unfinished);
        if unfinished {
            // Refused: the firing fails and rolls back, so no resend is counted that never left, and the
            // timer's own retries try again. If those run out the transfer stays pending and the money debited,
            // which the run's checks would show.
            ctx.send(
                out.to.clone(),
                id,
                credit_message(id, ctx.actor(), out.amount),
            )?;
            ctx.set_timer(
                &timer_name(id),
                wall_ms() + RECHECK_MS,
                id.to_string().as_bytes(),
                3,
            )?;
        }
        let row = format!("{}:{}:{resends}", times + 1, node());
        ctx.put(fired_key.as_bytes(), row.as_bytes())?;
        println!(
            "EV fired id={id} account={} node={} set_on={} late_ms={} attempt={} unfinished={unfinished}",
            ctx.actor(),
            node(),
            out.node,
            wall_ms().saturating_sub(timer.deadline_ms),
            timer.attempt,
        );
        Ok(())
    }
}

/// A repeated ID does nothing, so a client that heard no answer can send it again.
fn deposit(ctx: &mut Ctx, id: u64, amount: u64) -> Result<String, String> {
    let key = format!("dep/{id}");
    let balance_now = balance(ctx)?;
    if ctx.get(key.as_bytes())?.is_some() {
        return Ok(format!("repeat {balance_now}"));
    }
    let after = balance_now + amount;
    set_balance(ctx, after)?;
    ctx.put(key.as_bytes(), format!("{amount}:{}", node()).as_bytes())?;
    println!("EV deposit id={id} account={} node={}", ctx.actor(), node());
    Ok(format!("ok {after}"))
}

fn transfer(
    ctx: &mut Ctx,
    id: u64,
    to: &str,
    amount: u64,
    check_ms: u64,
    hold: bool,
) -> Result<String, String> {
    let key = format!("out/{id}");
    let balance_now = balance(ctx)?;
    if let Some(row) = ctx.get(key.as_bytes())? {
        let out = Out::decode(&text(row)?)?;
        return Ok(format!("repeat {} {balance_now}", out.state));
    }
    if balance_now < amount {
        let row = Out {
            to: to.to_owned(),
            amount,
            state: "declined".to_owned(),
            node: node(),
        };
        ctx.put(key.as_bytes(), row.encode().as_bytes())?;
        return Ok(format!("declined {balance_now}"));
    }
    let after = balance_now - amount;
    set_balance(ctx, after)?;
    let row = Out {
        to: to.to_owned(),
        amount,
        state: "pending".to_owned(),
        node: node(),
    };
    ctx.put(key.as_bytes(), row.encode().as_bytes())?;
    ctx.set_timer(
        &timer_name(id),
        wall_ms() + check_ms,
        id.to_string().as_bytes(),
        3,
    )?;
    if !hold {
        // Refused: the transfer fails and rolls back whole, so no money leaves and the client hears why.
        // Its ID stays unused, so it can send the transfer again.
        ctx.send(to.to_owned(), id, credit_message(id, ctx.actor(), amount))?;
    }
    println!(
        "EV transfer id={id} account={} to={to} node={} hold={hold}",
        ctx.actor(),
        node()
    );
    Ok(format!("ok {after}"))
}

fn credit(ctx: &mut Ctx, id: u64, from: &str, amount: u64) -> Result<String, String> {
    let key = format!("in/{id}");
    let seen = ctx.get(key.as_bytes())?;
    let balance_now = balance(ctx)?;
    let check = settings().sabotage != Sabotage::DoubleCredit;
    let reply = if seen.is_some() && check {
        balance_now
    } else {
        let times = match seen {
            Some(row) => {
                let row = text(row)?;
                let fields: Vec<&str> = row.split(':').collect();
                let [_, _, times, _] = fields.as_slice() else {
                    return Err(format!("a bad credit row: {row}"));
                };
                times.parse::<u64>().map_err(|_| "a bad count")?
            }
            None => 0,
        };
        let after = balance_now + amount;
        set_balance(ctx, after)?;
        let row = format!("{from}:{amount}:{}:{}", times + 1, node());
        ctx.put(key.as_bytes(), row.as_bytes())?;
        println!(
            "EV credit id={id} account={} from={from} node={}",
            ctx.actor(),
            node()
        );
        after
    };
    // Also for a repeat: the first `Ack` may be what was lost.
    // Refused: the credit fails and rolls back, and the sender's check timer sends it again.
    ctx.send(
        from.to_owned(),
        id | ACK_BIT,
        Msg::Ack { transfer_id: id }.encode(),
    )?;
    Ok(format!("ok {reply}"))
}

fn ack(ctx: &mut Ctx, id: u64) -> Result<String, String> {
    let key = format!("out/{id}");
    let Some(row) = ctx.get(key.as_bytes())? else {
        return Err(format!("an ack for no transfer: {id}"));
    };
    let mut out = Out::decode(&text(row)?)?;
    if out.state == "pending" {
        out.state = "settled".to_owned();
        ctx.put(key.as_bytes(), out.encode().as_bytes())?;
    }
    println!("EV ack id={id} account={} node={}", ctx.actor(), node());
    Ok("ok".to_owned())
}

fn dump(ctx: &mut Ctx) -> Result<String, String> {
    let mut words = vec![format!("balance={}", balance(ctx)?)];
    for prefix in ["dep/", "out/", "in/", "fired/"] {
        for (key, value) in ctx.list(prefix.as_bytes())? {
            words.push(format!("{}={}", text(key)?, text(value)?));
        }
    }
    Ok(words.join(" "))
}
