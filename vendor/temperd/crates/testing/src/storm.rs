//! The storm: many transfers among a few accounts, with every fault from the layers below, and a recovery phase in which the
//! faults stop and every timer comes due. It follows the rules in `docs/simulation.md`: each seed draws its own configuration,
//! choices come from labelled streams, and every core's `validate` runs after every step.
//!
//! The audit knows nothing of what `Requests` or `Dispatch` decide. It reads what a restore would find in the bucket, what the
//! harness saw of each message, and what each `Outgoing` said as it left.
use crate::bank::{
    Account, AccountState, Add, BadHook, Deposit, Entry, Heard, Ids, Ledger, Mark, NewTally,
    Observed, OldTally, Outside, Read, Run, Transfer,
};
use crate::{Pending, TestCluster, TestError, Waits};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, PoisonError},
    time::Duration,
};
use temperd::frame::ResponseKind;
use temperd::requests::Counts;
use temperd::{ActorRef, Builder, CallError};
use temperd_dst::messaging::{Measures, MessagingTuning};
use temperd_dst::scenarios::{
    Kind, Swarm, admitting, block_steps, damage_steps, disk_error_steps, hiding_steps,
    messaging_tuning_for, node_steps, revive_steps, skew_steps, timer_steps, tuning_for,
};
use temperd_dst::{Ended, Schedule, Step, Tuning, stream_seed, timers_scenarios};

/// The release nodes start on, in a storm with two.
const OLD: u64 = 0;
/// The release that adds a message, a timer payload and an actor type.
const NEW: u64 = 1;
/// The keys of the two actors each new thing can reach, in a storm with two releases.
const EXTRA_KEYS: [&str; 2] = ["a", "b"];
/// A storm's client asks for at most this many of those.
const MOST_EXTRAS: u64 = 120;
/// How long a rolled-back cluster runs before it goes forward again, past more than one scan and one postponed timer.
const ROLLED_BACK_MS: u64 = 5 * MINUTE_MS;

/// The accounts' keys.
pub const KEYS: [&str; 4] = ["1", "2", "3", "4"];
/// A node with an empty disk, for the check at the very end.
const LAST_NODE: u64 = 9;
/// Every node a storm may use.
const NODES: [u64; 4] = [1, 2, 3, 4];
/// What each account starts with.
const OPENING: i64 = 1_000;
/// A storm's client asks for at most this many transfers.
const MOST_TRANSFERS: u64 = 80;
/// More than the wakes and messages a storm can have waiting on one peer at once, as in `routed_storm`.
const WAKE_BURST: usize = 64;
/// The longest wait a wake can need: a dead scanner, a scan, and the longest backoff a new scan can inherit.
const RECOVERY_LIMIT_MS: u64 = 40 * 60_000;
const MINUTE_MS: u64 = 60_000;

/// The kinds of step this storm draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorKind {
    /// Handlers and the disk.
    Executor,
    /// The bucket.
    Io,
    /// Frames and answers.
    Net,
    /// A connection fails.
    NetFault,
    /// A bucket request or its answer is lost.
    Loss,
    /// An upload is damaged.
    Damage,
    /// A listing leaves objects out.
    Hiding,
    /// A new message from the client.
    Client,
    /// The client sends again what it did not hear about.
    Retry,
    /// A node's timers.
    Timer,
    /// A scan for wakes.
    Scan,
    /// Time.
    Advance,
    /// A whole lease goes by.
    LeaseJump,
    /// A whole minute goes by.
    MinuteJump,
    /// Crashes, power losses and pauses.
    Node,
    /// A node comes back.
    Revive,
    /// A clock moves.
    Skew,
    /// A handler holds its thread.
    Block,
    /// A capture or a checkpoint gets a disk error.
    DiskError,
    /// A planned handoff.
    Shutdown,
    /// A node moves to the other release.
    Deploy,
}

impl Kind for ActorKind {
    fn optional(self) -> bool {
        matches!(
            self,
            Self::NetFault
                | Self::Loss
                | Self::Damage
                | Self::Hiding
                | Self::LeaseJump
                | Self::MinuteJump
                | Self::Skew
                | Self::Block
                | Self::DiskError
                | Self::Shutdown
        )
    }
    fn scaled(self) -> bool {
        matches!(self, Self::Loss | Self::Node | Self::Skew | Self::NetFault)
    }
}

/// How often this storm draws each kind, out of 10,000, before its swarm changes the mix.
const KINDS: [(ActorKind, u32); 21] = [
    (ActorKind::Executor, 3_400),
    (ActorKind::Io, 2_200),
    (ActorKind::Net, 1_400),
    (ActorKind::NetFault, 100),
    (ActorKind::Loss, 100),
    (ActorKind::Damage, 50),
    (ActorKind::Hiding, 50),
    (ActorKind::Client, 800),
    (ActorKind::Retry, 200),
    (ActorKind::Timer, 800),
    (ActorKind::Scan, 100),
    (ActorKind::Advance, 300),
    (ActorKind::LeaseJump, 12),
    (ActorKind::MinuteJump, 6),
    (ActorKind::Node, 40),
    (ActorKind::Revive, 200),
    (ActorKind::Skew, 25),
    (ActorKind::Block, 50),
    (ActorKind::DiskError, 12),
    (ActorKind::Shutdown, 6),
    // Only a storm with two releases draws this: see `swarm`.
    (ActorKind::Deploy, 120),
];

/// This seed's configuration. As in `Swarm::wakes`, one storm in two turns off what kills a node, because with every fault on
/// few requests live long enough to be answered. Half of those have a quiet network too.
#[must_use]
pub fn swarm(seed: u64) -> Swarm<ActorKind> {
    let mut swarm = releases_swarm(seed);
    swarm.retain_kinds(|k| *k != ActorKind::Deploy);
    swarm
}

/// The same configuration, in a storm with two releases.
#[must_use]
pub fn releases_swarm(seed: u64) -> Swarm<ActorKind> {
    let mut swarm = Swarm::draw(seed, &KINDS);
    if seed % 4 == 1 || seed % 4 == 3 {
        swarm.pauses = false;
        swarm.crashes = false;
        swarm.power_loss = false;
        swarm.retain_kinds(|k| {
            !matches!(
                k,
                ActorKind::LeaseJump | ActorKind::MinuteJump | ActorKind::Shutdown
            )
        });
    }
    if seed % 4 == 3 {
        swarm.retain_kinds(|k| *k != ActorKind::NetFault);
    }
    swarm
}

/// What the client asked for and heard.
#[derive(Debug, Default)]
struct Client {
    next: u64,
    /// Transfers on their way, and the message each one is.
    transfers: Vec<(Pending<Transfer>, Transfer, String)>,
    deposits: Vec<(Pending<Deposit>, Deposit, String)>,
    /// What to send again.
    transfers_to_retry: Vec<(Transfer, String)>,
    deposits_to_retry: Vec<(Deposit, String)>,
    /// Transfer ids it heard a reply for, and which account.
    acked_transfers: BTreeMap<String, String>,
    acked_deposits: BTreeMap<String, String>,
    declined: BTreeSet<String>,
    extras: Extras,
}

/// What the client of a storm with two releases asks for beyond the transfers. A send that ends with no reply stays unanswered,
/// because what the audit needs is that what it heard about is there.
#[derive(Debug, Default)]
struct Extras {
    next: u64,
    adds: Vec<(Pending<Add>, String, String)>,
    marks: Vec<(Pending<Mark>, String, String, bool)>,
    entries: Vec<(Pending<Entry>, String, String, bool)>,
    /// What it heard a reply for: the actor's address, the row and the id.
    acked: Vec<(String, &'static str, String)>,
}

impl Extras {
    fn poll(&mut self, c: &TestCluster) {
        let mut adds = vec![];
        for (call, id, address) in std::mem::take(&mut self.adds) {
            match c.ended(&call) {
                None => adds.push((call, id, address)),
                Some(Ok(_)) => self.acked.push((address, "adds", id)),
                Some(Err(_)) => {}
            }
        }
        self.adds = adds;
        let mut marks = vec![];
        for (call, id, address, tick) in std::mem::take(&mut self.marks) {
            match c.ended(&call) {
                None => marks.push((call, id, address, tick)),
                Some(Ok(_)) => {
                    if tick {
                        self.acked.push((address.clone(), "ticks", id.clone()));
                    }
                    self.acked.push((address, "marks", id));
                }
                Some(Err(_)) => {}
            }
        }
        self.marks = marks;
        let mut entries = vec![];
        for (call, id, address, sweep) in std::mem::take(&mut self.entries) {
            match c.ended(&call) {
                None => entries.push((call, id, address, sweep)),
                Some(Ok(_)) => {
                    if sweep {
                        self.acked.push((address.clone(), "swept", id.clone()));
                    }
                    self.acked.push((address, "entries", id));
                }
                Some(Err(_)) => {}
            }
        }
        self.entries = entries;
    }
    /// Something only a second release makes interesting, from whichever node can send it.
    fn something_new(&mut self, c: &mut TestCluster, rng: &mut Schedule) -> Result<(), String> {
        if self.next >= MOST_EXTRAS {
            return Ok(());
        }
        let Some(node) = Client::node(c, rng) else {
            return Ok(());
        };
        self.next += 1;
        let id = format!("x{}", self.next);
        let key = EXTRA_KEYS[rng.choose(EXTRA_KEYS.len())];
        let new = c.sim().release_of(node) == Some(NEW);
        let waits = Client::waits(rng);
        let timer = rng.choose(2) == 0;
        let after = 1_000 + rng.choose(60_000) as u64;
        let text = |e: CallError| e.to_string();
        // A node with no such type cannot send these through `System`. Now and then one does here, which is how to reach what
        // such a node does with one: a wake takes the same path.
        let anyway = rng.choose(4) == 0;
        match (rng.choose(3), new) {
            (0, false) => {
                let to = c.actor::<OldTally>(key);
                let message = Add { id: id.clone() };
                let (step, call) = c.send_step(node, &to, &message, waits).map_err(text)?;
                c.step(step)?;
                self.adds.push((call, id, to.address().to_owned()));
            }
            (0, true) => {
                let to = c.actor::<NewTally>(key);
                let message = Add { id: id.clone() };
                let (step, call) = c.send_step(node, &to, &message, waits).map_err(text)?;
                c.step(step)?;
                self.adds.push((call, id, to.address().to_owned()));
            }
            (1, _) if new || anyway => {
                let to = c.actor::<NewTally>(key);
                let message = Mark {
                    id: id.clone(),
                    tick_after_ms: if timer { after } else { 0 },
                };
                let (step, call) = c
                    .unchecked_send_step(node, &to, &message, waits)
                    .map_err(text)?;
                c.step(step)?;
                self.marks.push((call, id, to.address().to_owned(), timer));
            }
            (2, _) if new || anyway => {
                let to: ActorRef<Ledger> = c.actor::<Ledger>(key);
                let message = Entry {
                    id: id.clone(),
                    sweep_after_ms: if timer { after } else { 0 },
                };
                let (step, call) = c
                    .unchecked_send_step(node, &to, &message, waits)
                    .map_err(text)?;
                c.step(step)?;
                self.entries
                    .push((call, id, to.address().to_owned(), timer));
            }
            _ => {}
        }
        Ok(())
    }
    /// What the client heard about is saved. Run once every node can run everything, with every timer ended.
    fn check(&self, c: &TestCluster) -> Result<(), String> {
        for (address, row, id) in &self.acked {
            let saved = c.saved::<Ids>(address, row).unwrap_or_default();
            if !saved.ids.contains_key(id) {
                return Err(format!(
                    "the client heard about {id} at {address}, and {row} there holds {saved:?}"
                ));
            }
        }
        Ok(())
    }
}

/// Every address a storm with two releases uses, beyond the accounts.
fn extra_addresses() -> Vec<String> {
    EXTRA_KEYS
        .iter()
        .flat_map(|key| [format!("tally/{key}"), format!("ledger/{key}")])
        .collect()
}

fn again<T>(ended: &Result<T, CallError>) -> bool {
    matches!(
        ended,
        Err(CallError::NeverRan(_) | CallError::Unknown(_) | CallError::TimedOut)
    )
}

impl Client {
    fn poll(&mut self, c: &TestCluster) {
        self.extras.poll(c);
        let mut waiting = vec![];
        for (call, message, key) in std::mem::take(&mut self.transfers) {
            match c.ended(&call) {
                None => waiting.push((call, message, key)),
                Some(Ok(_)) => {
                    self.acked_transfers.insert(message.id, key);
                }
                Some(ended) if again(&ended) => self.transfers_to_retry.push((message, key)),
                Some(_) => {
                    self.declined.insert(message.id);
                }
            }
        }
        self.transfers = waiting;
        let mut waiting = vec![];
        for (call, message, key) in std::mem::take(&mut self.deposits) {
            match c.ended(&call) {
                None => waiting.push((call, message, key)),
                Some(Ok(_)) => {
                    self.acked_deposits.insert(message.id, key);
                }
                Some(_) => self.deposits_to_retry.push((message, key)),
            }
        }
        self.deposits = waiting;
    }
    fn node(c: &TestCluster, rng: &mut Schedule) -> Option<u64> {
        // Mostly from nodes that are working, and now and then from one on its way down.
        let any_will_do = rng.choose(16) == 0;
        let nodes: Vec<u64> = NODES
            .into_iter()
            .filter(|n| {
                c.sim().booted(*n) && !c.sim().paused(*n) && (any_will_do || admitting(c.sim(), *n))
            })
            .collect();
        (!nodes.is_empty()).then(|| nodes[rng.choose(nodes.len())])
    }
    fn waits(rng: &mut Schedule) -> Waits {
        Waits {
            retrying: rng.choose(2) == 0,
            timeout: (rng.choose(5) == 0)
                .then(|| Duration::from_millis(100 + rng.choose(3_000) as u64)),
        }
    }
    fn send_transfer(
        &mut self,
        c: &mut TestCluster,
        rng: &mut Schedule,
        message: Transfer,
        key: String,
    ) -> Result<(), String> {
        let Some(node) = Self::node(c, rng) else {
            self.transfers_to_retry.push((message, key));
            return Ok(());
        };
        let to = c.actor::<Account>(&key);
        let (step, pending) = c
            .send_step(node, &to, &message, Self::waits(rng))
            .map_err(|e| e.to_string())?;
        c.step(step)?;
        self.transfers.push((pending, message, key));
        Ok(())
    }
    fn send_deposit(
        &mut self,
        c: &mut TestCluster,
        rng: &mut Schedule,
        message: Deposit,
        key: String,
    ) -> Result<(), String> {
        let Some(node) = Self::node(c, rng) else {
            self.deposits_to_retry.push((message, key));
            return Ok(());
        };
        let to = c.actor::<Account>(&key);
        let (step, pending) = c
            .send_step(node, &to, &message, Self::waits(rng))
            .map_err(|e| e.to_string())?;
        c.step(step)?;
        self.deposits.push((pending, message, key));
        Ok(())
    }
    fn something_new(&mut self, c: &mut TestCluster, rng: &mut Schedule) -> Result<(), String> {
        if self.next >= MOST_TRANSFERS {
            return Ok(());
        }
        self.next += 1;
        let n = self.next;
        let from = KEYS[rng.choose(KEYS.len())].to_owned();
        if rng.choose(10) == 0 {
            let amount = 1 + rng.choose(50) as i64;
            return self.send_deposit(
                c,
                rng,
                Deposit {
                    id: format!("d{n}"),
                    amount,
                },
                from,
            );
        }
        let to = loop {
            let to = KEYS[rng.choose(KEYS.len())];
            if to != from {
                break to.to_owned();
            }
        };
        let now = c.now().0;
        let message = Transfer {
            id: format!("t{n}"),
            to,
            // Now and then more than an account holds, so that a handler fails.
            amount: if rng.choose(12) == 0 {
                OPENING * 100
            } else {
                1 + rng.choose(100) as i64
            },
            retry_ms: [2_000, 5_000, 15_000][rng.choose(3)],
            doomed: rng.choose(16) == 0,
            slow: rng.choose(4) == 0,
            // Time moves fast in a storm, so this has to be long for a credit to meet it.
            credit_fails_until_ms: if rng.choose(5) == 0 {
                now + 1 + rng.choose(120_000) as u64
            } else {
                0
            },
            credit_hangs_until_ms: if rng.choose(12) == 0 {
                now + 1 + rng.choose(60_000) as u64
            } else {
                0
            },
        };
        self.send_transfer(c, rng, message, from)
    }
    fn retries(&mut self, c: &mut TestCluster, rng: &mut Schedule) -> Result<(), String> {
        if let Some((message, key)) = self.transfers_to_retry.pop() {
            return self.send_transfer(c, rng, message, key);
        }
        if let Some((message, key)) = self.deposits_to_retry.pop() {
            return self.send_deposit(c, rng, message, key);
        }
        Ok(())
    }
}

/// The audit's rules.
#[derive(Debug, Default)]
pub struct Audit {
    saved_changes: u64,
    runs_seen: usize,
    ended_seen: usize,
    /// Requests that ended, by the actor that made each one, its label and what it became.
    made: BTreeMap<(String, String, Heard), u64>,
    /// Runs of a `Response`'s handler, the same way.
    ran: BTreeMap<(String, String, Heard), u64>,
    /// How many times the balances were checked.
    pub checks: u64,
}

const fn heard_of(kind: ResponseKind) -> Heard {
    match kind {
        ResponseKind::Reply => Heard::Reply,
        ResponseKind::HandlerFailed => Heard::Handler,
        ResponseKind::NeverRan => Heard::NeverRan,
        ResponseKind::Unknown | ResponseKind::Unspecified => Heard::Unknown,
    }
}

fn saved_states(c: &TestCluster) -> BTreeMap<&'static str, AccountState> {
    KEYS.iter()
        .map(|key| {
            let address = c.actor::<Account>(key);
            (
                *key,
                c.saved::<AccountState>(address.address(), "state")
                    .unwrap_or_default(),
            )
        })
        .collect()
}

impl Audit {
    /// What every step has to leave true.
    ///
    /// # Errors
    /// A rule is broken.
    pub fn after_step(&mut self, c: &TestCluster, observed: &Observed) -> Result<(), String> {
        if c.saved_changes() != self.saved_changes {
            self.saved_changes = c.saved_changes();
            self.checks += 1;
            check_money(&saved_states(c))?;
        }
        self.check_requests(c)?;
        self.check_runs(observed)?;
        let moved = observed
            .moved_clocks
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(moved) = moved.first() {
            return Err(format!("a handler's time moved during its run: {moved}"));
        }
        Ok(())
    }
    /// A request's `Response` says what happened, and goes to who asked under what it was told.
    fn check_requests(&mut self, c: &TestCluster) -> Result<(), String> {
        for ended in &c.requests_ended()[self.ended_seen..] {
            let Some((from, label)) = c.request_made(ended.id) else {
                return Err(format!("request {} ended, and it never left", ended.id));
            };
            if ended.from != from || ended.label != label {
                return Err(format!(
                    "request {} left {from} with label {label}, and its Response goes to {} with label {}",
                    ended.id, ended.from, ended.label
                ));
            }
            match ended.kind {
                ResponseKind::NeverRan if ended.started => {
                    return Err(format!(
                        "request {} from {from}: its Response says never-ran, and its handler started",
                        ended.id
                    ));
                }
                ResponseKind::Reply | ResponseKind::HandlerFailed if !ended.started => {
                    return Err(format!(
                        "request {} from {from}: its Response says {:?}, and no handler started",
                        ended.id, ended.kind
                    ));
                }
                _ => {}
            }
            let kind = c
                .sim()
                .audit
                .call(ended.id)
                .and_then(temperd_dst::Call::ended);
            if ended.kind == ResponseKind::Reply && kind != Some(Ended::Reply) {
                return Err(format!(
                    "request {} has a Response with a reply, and what ran ended {kind:?}",
                    ended.id
                ));
            }
            *self
                .made
                .entry((from, label, heard_of(ended.kind)))
                .or_default() += 1;
        }
        self.ended_seen = c.requests_ended().len();
        for (id, sent) in c.responses() {
            let Some(request) = c.response_for(*id) else {
                return Err(format!("Response {id} answers no request that ended"));
            };
            if sent.to != request {
                return Err(format!(
                    "Response {id} went to {}, and {request} made the request",
                    sent.to
                ));
            }
        }
        Ok(())
    }
    /// A `Response`'s handler ran for a request that ended that way, at the actor that made it.
    fn check_runs(&mut self, observed: &Observed) -> Result<(), String> {
        let runs = observed.runs.lock().unwrap_or_else(PoisonError::into_inner);
        for Run {
            at,
            label,
            heard,
            reply_names,
        } in &runs[self.runs_seen..]
        {
            if let Some(named) = reply_names
                && named != label
            {
                return Err(format!(
                    "{at} heard a reply about {named} under the label {label}"
                ));
            }
            let key = (at.clone(), label.clone(), *heard);
            let ran = self.ran.entry(key.clone()).or_default();
            *ran += 1;
            let made = self.made.get(&key).copied().unwrap_or(0);
            if *ran > made {
                return Err(format!(
                    "{at} heard {heard:?} under the label {label} {ran} times, and {made} such requests ended"
                ));
            }
        }
        self.runs_seen = runs.len();
        Ok(())
    }
}

/// Money stays. The plan's sum of all balances and all pending amounts counts a credited transfer twice while its `Response` is
/// on its way, so the sum here leaves out what has arrived.
fn check_money(states: &BTreeMap<&'static str, AccountState>) -> Result<(), String> {
    let (mut total, mut deposited, mut out) = (0, 0, 0);
    for (key, state) in states {
        let paid_in: i64 = state.deposits.values().sum();
        let debited: i64 = state.debits.values().map(|d| d.amount).sum();
        let credited: i64 = state.applied.values().sum();
        if state.balance != paid_in - debited + credited {
            return Err(format!(
                "account {key} holds {}, and its ledger says {paid_in} in, {debited} out and {credited} credited: {state:?}",
                state.balance
            ));
        }
        for (id, amount) in &state.pending {
            if state.debits.get(id).map(|d| d.amount) != Some(*amount) {
                return Err(format!(
                    "account {key} has {id} pending at {amount} with no such debit"
                ));
            }
        }
        for (id, debit) in &state.debits {
            let arrived = states
                .get(debit.to.as_str())
                .and_then(|to| to.applied.get(id));
            if let Some(amount) = arrived {
                if *amount != debit.amount {
                    return Err(format!(
                        "transfer {id} left {key} at {} and arrived at {amount}",
                        debit.amount
                    ));
                }
            } else {
                out += debit.amount;
                if !state.pending.contains_key(id) {
                    return Err(format!(
                        "account {key} stopped waiting for {id}, and account {} never saved it",
                        debit.to
                    ));
                }
            }
        }
        for id in state.applied.keys() {
            let debit = states
                .iter()
                .find_map(|(from, s)| s.debits.get(id).map(|d| (*from, d.to.as_str())));
            match debit {
                Some((_, to)) if to == *key => {}
                Some((from, to)) => {
                    return Err(format!(
                        "transfer {id} from {from} to {to} was credited at {key}"
                    ));
                }
                None => {
                    return Err(format!(
                        "account {key} holds a credit for {id}, and no debit of it is saved"
                    ));
                }
            }
        }
        total += state.balance;
        deposited += paid_in;
    }
    if total + out != deposited {
        return Err(format!(
            "{deposited} went in, and the accounts hold {total} with {out} on its way: {states:?}"
        ));
    }
    Ok(())
}

/// What one storm did.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Steps in its trace.
    pub steps: usize,
    /// Paths and probes it reached.
    pub coverage: BTreeSet<&'static str>,
    /// What `Requests` counted, across every process.
    pub counts: Counts,
    /// What Messaging counted.
    pub measures: Measures,
    /// Transfers the client heard a reply for.
    pub transfers_acked: u64,
    /// Transfers declined.
    pub transfers_declined: u64,
    /// Transfers saved as debited.
    pub transfers_debited: u64,
    /// Transfers saved as credited.
    pub transfers_credited: u64,
    /// Transfers whose timer ran out of retries with no credit.
    pub transfers_gave_up: u64,
    /// Sends that ended with a reply, never-ran, unknown or a handler's error.
    pub sends: [u64; 4],
    /// Timer firings started.
    pub firings: u64,
    /// How many times the money was checked.
    pub money_checks: u64,
    /// Requests a crash of their sender forgot, in flight, with no `Response` to come.
    pub requests_forgotten: u64,
    /// How many times a timer asked for a credit again.
    pub resent_by_timer: u64,
    /// What handlers reached, by how many times.
    pub reached: BTreeMap<&'static str, u64>,
    /// Timers a node could not name, and set again for later.
    pub timers_postponed: u64,
}

/// A storm that failed.
#[derive(Debug)]
pub struct Failure {
    /// What broke.
    pub error: String,
    /// The schedule that got there.
    pub trace: Vec<Step>,
}

/// How a seed's cluster starts: its swarm's nodes and its limits.
///
/// # Errors
/// Another cluster stands in the way.
pub fn start(seed: u64, observed: Arc<Observed>) -> Result<TestCluster, TestError> {
    builder(seed, observed).start()
}

/// How a seed's cluster starts in a storm with two releases. Each node starts on the old one, which adds a tally to the accounts.
/// The new one has the same accounts, a tally that knows more and a ledger.
///
/// # Errors
/// Another cluster stands in the way.
pub fn start_releases(seed: u64, observed: Arc<Observed>) -> Result<TestCluster, TestError> {
    releases_builder(seed, observed).start()
}

/// The one-release builds with no node booted, for a replay, whose trace boots them.
#[must_use]
pub fn builder_with_no_nodes(seed: u64, observed: Arc<Observed>) -> crate::TestClusterBuilder {
    builder(seed, observed).nodes(0)
}

/// The same builds with no node booted, for a replay, whose trace boots them.
#[must_use]
pub fn releases_builder_with_no_nodes(
    seed: u64,
    observed: Arc<Observed>,
) -> crate::TestClusterBuilder {
    releases_builder(seed, observed).nodes(0)
}

fn releases_builder(seed: u64, observed: Arc<Observed>) -> crate::TestClusterBuilder {
    let new = Builder::default()
        .register::<Account>()
        .register::<NewTally>()
        .register::<Ledger>()
        .provide(Outside)
        .provide(observed.clone())
        .provide(bad_hook(seed));
    builder(seed, observed)
        .register::<OldTally>()
        .release(NEW, new)
}

/// In a storm's first minutes, after the accounts open. One seed in four.
fn bad_hook(seed: u64) -> BadHook {
    if seed % 4 == 2 {
        BadHook {
            address: "account/3",
            from_ms: 60_000,
            until_ms: 180_000,
        }
    } else {
        BadHook::default()
    }
}

fn builder(seed: u64, observed: Arc<Observed>) -> crate::TestClusterBuilder {
    let swarm = swarm(seed);
    let limits = messaging_tuning_for(seed);
    TestCluster::builder()
        .nodes(swarm.nodes.len() as u64)
        .seed(seed)
        .register::<Account>()
        .provide(Outside)
        .provide(observed)
        .provide(bad_hook(seed))
        .storage(Tuning {
            timing: swarm.timing,
            disk_seed: Some(stream_seed(seed, "disk")),
            draw_seed: Some(stream_seed(seed, "draws")),
            peers_look_dead: seed.is_multiple_of(3),
            ..tuning_for(seed)
        })
        .execution(timers_scenarios::tuning(seed))
        .messaging(MessagingTuning {
            max_message_bytes: MessagingTuning::default().max_message_bytes,
            peer_waiting_limit: limits.peer_waiting_limit.max(WAKE_BURST),
            arrival_limit: limits.arrival_limit.max(WAKE_BURST),
            ..limits
        })
}

/// Run one storm.
///
/// # Errors
/// An audit or a rule failed, with the schedule that got there.
///
/// # Panics
/// Another cluster on this thread stands in the way.
pub fn run(seed: u64, steps: usize) -> Result<Outcome, Failure> {
    let observed = Arc::new(Observed::default());
    let mut c = start(seed, observed.clone()).unwrap_or_else(|e| panic!("{e}"));
    let mut audit = Audit::default();
    let ran = faults(&mut c, seed, steps, &observed, &mut audit, false);
    finished(seed, &c, &observed, &audit, ran, false)
}

/// Run one storm with two releases. Nodes move between them as the faults run. One seed in three then goes back to the old release
/// with every node, and each then goes forward, and each timer has to run.
///
/// # Errors
/// An audit or a rule failed, with the schedule that got there.
///
/// # Panics
/// Another cluster on this thread stands in the way.
pub fn run_releases(seed: u64, steps: usize) -> Result<Outcome, Failure> {
    let observed = Arc::new(Observed::default());
    let mut c = start_releases(seed, observed.clone()).unwrap_or_else(|e| panic!("{e}"));
    let mut audit = Audit::default();
    let ran = faults(&mut c, seed, steps, &observed, &mut audit, true);
    finished(seed, &c, &observed, &audit, ran, true)
}

fn finished(
    seed: u64,
    c: &TestCluster,
    observed: &Observed,
    audit: &Audit,
    ran: Result<Client, String>,
    releases: bool,
) -> Result<Outcome, Failure> {
    match ran {
        Ok(client) => match outcome(c, observed, audit, &client, releases) {
            Ok(outcome) => Ok(outcome),
            Err(error) => Err(Failure {
                error: format!("seed {seed}: {error}"),
                trace: c.sim().trace.clone(),
            }),
        },
        Err(error) => Err(Failure {
            error: format!("seed {seed}: {error}"),
            trace: c.sim().trace.clone(),
        }),
    }
}

/// A storm with two releases on a cluster that has started. It returns what a replay has to match: the notices, the stored facts
/// and the paths.
///
/// # Panics
/// The storm failed.
pub fn run_on(
    c: &mut TestCluster,
    seed: u64,
    steps: usize,
    observed: &Observed,
) -> (String, String, String) {
    let mut audit = Audit::default();
    faults(c, seed, steps, observed, &mut audit, true)
        .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    (
        format!("{:?}", c.sim().notices),
        format!("{:?}", c.sim().stored),
        format!("{:?}", c.sim().coverage),
    )
}

/// A run's trace and what it left on disk, which a seed has to reproduce.
///
/// # Panics
/// The storm failed.
#[must_use]
pub fn trace_of(seed: u64, steps: usize) -> (Vec<Step>, BTreeMap<u64, u64>) {
    let observed = Arc::new(Observed::default());
    let mut c = start(seed, observed.clone()).unwrap_or_else(|e| panic!("{e}"));
    let mut audit = Audit::default();
    faults(&mut c, seed, steps, &observed, &mut audit, false)
        .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    (c.sim().trace.clone(), c.sim().disk_hashes())
}

/// The same, in a storm with two releases.
///
/// # Panics
/// The storm failed.
#[must_use]
pub fn releases_trace_of(seed: u64, steps: usize) -> (Vec<Step>, BTreeMap<u64, u64>) {
    let observed = Arc::new(Observed::default());
    let mut c = start_releases(seed, observed.clone()).unwrap_or_else(|e| panic!("{e}"));
    let mut audit = Audit::default();
    faults(&mut c, seed, steps, &observed, &mut audit, true)
        .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    (c.sim().trace.clone(), c.sim().disk_hashes())
}

fn faults(
    c: &mut TestCluster,
    seed: u64,
    steps: usize,
    observed: &Observed,
    audit: &mut Audit,
    releases: bool,
) -> Result<Client, String> {
    let swarm = if releases {
        releases_swarm(seed)
    } else {
        swarm(seed)
    };
    let mut class = Schedule::stream(seed, "class");
    let mut pick = Schedule::stream(seed, "pick");
    let mut work = Schedule::stream(seed, "work");
    let mut fault = Schedule::stream(seed, "fault");
    let mut client = Client::default();
    open_accounts(c, &mut client)?;
    if releases {
        // An old node holds each tally, so a new message meets a live old owner.
        for key in EXTRA_KEYS {
            let to = c.actor::<OldTally>(key);
            let message = Add {
                id: format!("open-{key}"),
            };
            let (step, _) = c
                .send_step(1, &to, &message, Waits::default())
                .map_err(|e| e.to_string())?;
            c.step(step)?;
        }
        c.try_settle(|_, _| false)?;
        // A deploy begins on a node other than the one that opened the accounts.
        c.step(Step::UseRelease {
            node: 2,
            release: NEW,
        })?;
        c.step(Step::Crash(2))?;
    }
    for _ in 0..steps {
        client.poll(c);
        let options = match swarm.kind(&mut class) {
            ActorKind::Executor => temperd_dst::scenarios::executor_steps(c.sim()),
            ActorKind::Io => c.sim().io_steps(),
            ActorKind::Net => c.sim().net_steps(),
            ActorKind::NetFault => c.sim().net_fault_steps(),
            ActorKind::Loss => c.sim().loss_steps(),
            ActorKind::Damage => damage_steps(c.sim()),
            ActorKind::Hiding => hiding_steps(c.sim(), &mut work),
            ActorKind::Client if releases && work.choose(2) == 0 => {
                client.extras.something_new(c, &mut work)?;
                audit.after_step(c, observed)?;
                vec![]
            }
            ActorKind::Client => {
                client.something_new(c, &mut work)?;
                audit.after_step(c, observed)?;
                vec![]
            }
            ActorKind::Retry => {
                client.retries(c, &mut work)?;
                audit.after_step(c, observed)?;
                vec![]
            }
            ActorKind::Timer => timer_steps(c.sim()),
            ActorKind::Scan => NODES
                .into_iter()
                .filter(|n| c.sim().booted(*n) && !c.sim().paused(*n))
                .map(Step::Scan)
                .collect(),
            ActorKind::Advance => vec![Step::Advance(50 + fault.choose(1_000) as u64)],
            ActorKind::LeaseJump => vec![Step::Advance(swarm.timing.lease_ms + 1)],
            ActorKind::MinuteJump => vec![Step::Advance(MINUTE_MS)],
            ActorKind::Node => node_steps(c.sim(), &swarm, &mut fault),
            ActorKind::Revive => revive_steps(c.sim(), &swarm),
            ActorKind::Skew => skew_steps(c.sim(), &swarm, &mut fault),
            ActorKind::Block => block_steps(c.sim()),
            ActorKind::DiskError => disk_error_steps(c.sim()),
            ActorKind::Shutdown => NODES
                .into_iter()
                .filter(|n| c.sim().booted(*n) && !c.sim().paused(*n))
                .map(Step::Shutdown)
                .collect(),
            ActorKind::Deploy => deploy_steps(c, &swarm, &mut fault)?,
        };
        if options.is_empty() {
            continue;
        }
        c.step(options[pick.choose(options.len())].clone())?;
        audit.after_step(c, observed)?;
    }
    if releases {
        if seed.is_multiple_of(3) {
            rolled_back(c, seed, &swarm, &mut client, observed, audit)?;
        }
        // The deploy finishes: each node on the new release, however it got where it is.
        move_every_node(c, &swarm, NEW)?;
    }
    let mut addresses = account_addresses(c);
    if releases {
        addresses.extend(extra_addresses());
    }
    recover(
        c,
        seed,
        &swarm,
        &mut client,
        observed,
        audit,
        &addresses,
        false,
    )?;
    settle_extras(c, &mut client)?;
    Ok(client)
}

fn settle_extras(c: &TestCluster, client: &mut Client) -> Result<(), String> {
    client.extras.poll(c);
    client.extras.check(c)
}

fn account_addresses(c: &TestCluster) -> Vec<String> {
    KEYS.iter()
        .map(|key| c.actor::<Account>(key).address().to_owned())
        .collect()
}

/// A node moves to a release. A crash leaves any record naming it, with its lease live at once, which is what a give-up is for. A
/// planned restart hands off first.
fn deploy_steps(
    c: &mut TestCluster,
    swarm: &Swarm<ActorKind>,
    rng: &mut Schedule,
) -> Result<Vec<Step>, String> {
    let node = swarm.nodes[rng.choose(swarm.nodes.len())];
    // Mostly forward, as a deploy goes, and sometimes back.
    let release = if rng.choose(4) == 0 { OLD } else { NEW };
    let was = c.sim().release_of(node).unwrap_or(OLD);
    c.step(Step::UseRelease { node, release })?;
    if was == release || !c.sim().booted(node) || c.sim().paused(node) {
        return Ok(vec![]);
    }
    Ok(vec![if swarm.crashes && rng.choose(2) == 0 {
        Step::Crash(node)
    } else {
        Step::Shutdown(node)
    }])
}

/// Each node goes to this release. A node paused for good would hold up the end of the run, so it comes back first.
fn move_every_node(
    c: &mut TestCluster,
    swarm: &Swarm<ActorKind>,
    release: u64,
) -> Result<(), String> {
    for node in swarm.nodes.iter().copied() {
        let was = c.sim().release_of(node).unwrap_or(OLD);
        c.step(Step::UseRelease { node, release })?;
        if c.sim().paused(node) {
            c.step(Step::Resume(node))?;
        }
        if was != release && c.sim().booted(node) {
            c.step(Step::Crash(node))?;
        }
    }
    Ok(())
}

/// Every timer row on these addresses, by address and name.
fn timer_names(c: &TestCluster, addresses: &[String]) -> BTreeSet<(String, String)> {
    addresses
        .iter()
        .flat_map(|address| {
            c.sim()
                .restorable_timers(address)
                .into_iter()
                .flat_map(|t| t.rows.iter())
                .map(|row| (address.clone(), row.name.clone()))
        })
        .collect()
}

/// A ledger and a tally get timers that cannot come due before the rollback does, if a new node is up to take them.
fn leave_a_timer(
    c: &mut TestCluster,
    swarm: &Swarm<ActorKind>,
    client: &mut Client,
) -> Result<(), String> {
    let Some(node) = swarm.nodes.iter().copied().find(|n| {
        c.sim().release_of(*n) == Some(NEW) && c.sim().booted(*n) && admitting(c.sim(), *n)
    }) else {
        return Ok(());
    };
    let far = 20 * MINUTE_MS;
    let to = c.actor::<Ledger>(EXTRA_KEYS[1]);
    let message = Entry {
        id: "left for the rollback".to_owned(),
        sweep_after_ms: far,
    };
    let (step, call) = c
        .send_step(node, &to, &message, Waits::default())
        .map_err(|e| e.to_string())?;
    c.step(step)?;
    client
        .extras
        .entries
        .push((call, message.id, to.address().to_owned(), true));
    let to = c.actor::<NewTally>(EXTRA_KEYS[1]);
    let message = Mark {
        id: "left for the rollback".to_owned(),
        tick_after_ms: 1,
    };
    let (step, call) = c
        .send_step(node, &to, &message, Waits::default())
        .map_err(|e| e.to_string())?;
    c.step(step)?;
    client
        .extras
        .marks
        .push((call, message.id, to.address().to_owned(), true));
    c.try_settle(|_, _| false)
}

/// A rollback: every node on the old release, with no faults. Quiet means less here. Every account is served and its timers end,
/// as they must. An actor of a type only the new release has cannot be served. Its messages end as never-ran, and its timers and
/// its entries stay where they are, for a node that can run them.
fn rolled_back(
    c: &mut TestCluster,
    seed: u64,
    swarm: &Swarm<ActorKind>,
    client: &mut Client,
    observed: &Observed,
    audit: &mut Audit,
) -> Result<(), String> {
    leave_a_timer(c, swarm, client)?;
    move_every_node(c, swarm, OLD)?;
    let accounts = account_addresses(c);
    recover(c, seed, swarm, client, observed, audit, &accounts, true)?;
    let ledgers: Vec<String> = EXTRA_KEYS
        .iter()
        .map(|key| format!("ledger/{key}"))
        .collect();
    let waiting = timer_names(c, &ledgers);
    if seed.is_multiple_of(2) && waiting.is_empty() {
        c.sim_coverage("a rollback had no timer to keep");
    }
    c.try_pass(Duration::from_millis(ROLLED_BACK_MS), |_, _| false)?;
    audit.after_step(c, observed)?;
    if timer_names(c, &ledgers) != waiting {
        return Err(format!(
            "nothing can run a ledger on the old release, and its timers went from {waiting:?} to {:?}",
            timer_names(c, &ledgers)
        ));
    }
    if !waiting.is_empty() {
        c.sim_coverage("a rollback's timer waited");
    }
    let to = c.actor::<Ledger>(EXTRA_KEYS[0]);
    let message = Entry {
        id: "after the rollback".to_owned(),
        sweep_after_ms: 0,
    };
    let Some(node) = swarm
        .nodes
        .iter()
        .copied()
        .find(|n| c.sim().booted(*n) && admitting(c.sim(), *n))
    else {
        return Ok(());
    };
    let (step, call) = c
        .unchecked_send_step(node, &to, &message, Waits::default())
        .map_err(|e| e.to_string())?;
    c.step(step)?;
    c.try_settle(|_, _| false)?;
    for _ in 0..30 {
        if c.ended(&call).is_some() {
            break;
        }
        c.try_pass(Duration::from_secs(1), |_, _| false)?;
    }
    match c.ended(&call) {
        Some(Err(CallError::NeverRan(_))) => {
            c.sim_coverage("a rollback's message ended as never-ran")
        }
        other => {
            return Err(format!(
                "every node is old, and a message for a type only the new release has ended {other:?}"
            ));
        }
    }
    Ok(())
}

/// Each account gets its opening money before the faults start, so that a storm's transfers have something to move.
fn open_accounts(c: &mut TestCluster, client: &mut Client) -> Result<(), String> {
    for key in KEYS {
        let to = c.actor::<Account>(key);
        let message = Deposit {
            id: format!("open-{key}"),
            amount: OPENING,
        };
        let mut heard = false;
        for _ in 0..200 {
            let (step, pending) = c
                .send_step(
                    1,
                    &to,
                    &message,
                    Waits {
                        retrying: true,
                        timeout: None,
                    },
                )
                .map_err(|e| e.to_string())?;
            c.step(step)?;
            c.try_settle(|_, _| false)?;
            for _ in 0..30 {
                if c.ended(&pending).is_some() {
                    break;
                }
                c.try_pass(Duration::from_secs(1), |_, _| false)?;
            }
            if matches!(c.ended(&pending), Some(Ok(_))) {
                heard = true;
                break;
            }
            c.try_pass(Duration::from_secs(1), |_, _| false)?;
        }
        if !heard {
            return Err(format!("account {key} did not open"));
        }
        client.acked_deposits.insert(message.id, key.to_owned());
    }
    Ok(())
}

/// The faults stop, and every timer comes due. Every actor must be served again, and a node with an empty disk finds the same.
#[allow(clippy::too_many_arguments)]
fn recover(
    c: &mut TestCluster,
    seed: u64,
    swarm: &Swarm<ActorKind>,
    client: &mut Client,
    observed: &Observed,
    audit: &mut Audit,
    addresses: &[String],
    rolling_back: bool,
) -> Result<(), String> {
    let mut rng = Schedule::stream(seed, "recover");
    for node in NODES {
        if c.sim().paused(node) {
            c.step(Step::Resume(node))?;
        }
    }
    let begin = c.sim().wall_now();
    let mut finished = false;
    for _ in 0..4_000_000 {
        client.poll(c);
        let mut options = c.moving_steps(|_, _| false);
        // A stopped or missing node comes back, as an operator would see to.
        options.extend(revive_steps(c.sim(), swarm));
        if options.is_empty() {
            let timers_left = addresses.iter().any(|a| {
                c.sim()
                    .restorable_timers(a)
                    .is_some_and(|t| !t.rows.is_empty())
            });
            if !timers_left
                && c.sim().audit.unfinished().is_empty()
                && c.sim().sends.unfinished().is_empty()
                && c.responses_in_flight() == 0
            {
                finished = true;
                break;
            }
            // A node that shut down has finished, so its process ends.
            if let Some(node) = swarm
                .nodes
                .iter()
                .copied()
                .find(|n| c.sim().booted(*n) && c.sim().live(*n) && !admitting(c.sim(), *n))
            {
                c.step(Step::Crash(node))?;
                continue;
            }
            // A rollback leaves old nodes reloading each actor whose timer they cannot name, once a minute. On a node with little
            // room, whose peers look dead, a wake for an account can lose to those several times, each at a longer backoff.
            let limit = if rolling_back {
                3 * RECOVERY_LIMIT_MS
            } else {
                RECOVERY_LIMIT_MS
            };
            if c.sim().wall_now() - begin > limit {
                let timers: Vec<_> = addresses
                    .iter()
                    .filter_map(|a| c.sim().restorable_timers(a).map(|t| (a, t.rows.len())))
                    .collect();
                let debug: Vec<String> = addresses
                    .iter()
                    .filter(|a| {
                        c.sim()
                            .restorable_timers(a)
                            .is_some_and(|t| !t.rows.is_empty())
                    })
                    .flat_map(|a| {
                        let rows = format!(
                            "{a} rows {:?} current {:?}",
                            c.sim().restorable_timers(a).map(|t| t
                                .rows
                                .iter()
                                .map(|r| (r.name.clone(), r.deadline_ms, r.attempt, r.retries_left))
                                .collect::<Vec<_>>()),
                            c.sim().restorable_timers(a).map(|t| t.current.clone()),
                        );
                        std::iter::once(rows).chain(swarm.nodes.iter().map(|n| {
                            format!(
                                "node {n} booted {} live {} scanner {:?}: {}",
                                c.sim().booted(*n),
                                c.sim().live(*n),
                                c.sim().scanner_view(*n),
                                c.sim().timer_debug(*n, a)
                            )
                        }))
                    })
                    .collect();
                let ended: Vec<String> = c
                    .requests_ended()
                    .iter()
                    .rev()
                    .take(6)
                    .map(|r| {
                        format!(
                            "{} {} {:?} started {} {:?} refused {:?}",
                            r.label,
                            r.from,
                            r.kind,
                            r.started,
                            c.sim().sends.sent.get(&r.id).map(|s| &s.result),
                            c.sim().sends.sent.get(&r.id).map(|s| &s.refusals),
                        )
                    })
                    .collect();
                let answers: Vec<String> = c
                    .responses()
                    .iter()
                    .rev()
                    .take(6)
                    .map(|(id, sent)| {
                        format!(
                            "to {} {:?} from node {} ended {:?} refusals {:?}",
                            sent.to,
                            sent.kind,
                            sent.process.node,
                            sent.result,
                            c.sim().sends.sent.get(id).map(|s| &s.refusals),
                        )
                    })
                    .collect();
                let last_runs: Vec<_> = observed
                    .runs
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .iter()
                    .rev()
                    .take(4)
                    .cloned()
                    .collect();
                let debug = [debug, ended, answers, vec![format!("{last_runs:?}")]].concat();
                return Err(format!(
                    "recovery took over {limit} ms: timers left {timers:?}, messages {:?}, sends {:?}, \
                     Responses in flight {}, now {}, entries {:?}, {debug:#?}",
                    c.sim().audit.unfinished(),
                    c.sim().sends.unfinished(),
                    c.responses_in_flight(),
                    c.sim().wall_now(),
                    c.sim().wake_entries(),
                ));
            }
            options = timer_steps(c.sim());
            if options.is_empty() {
                options = vec![Step::Advance(1_000)];
            }
            if let Some(Step::Advance(ms)) = options.first() {
                options = vec![Step::Advance((*ms).min(1_000))];
            }
        }
        c.step(options[rng.choose(options.len())].clone())?;
        audit.after_step(c, observed)?;
    }
    if !finished {
        return Err("recovery did not finish".to_owned());
    }
    c.sim_coverage("every timer ended after recovery");
    check_settled(c, client)?;
    // A rollback's recovery is not the end of the run.
    if !rolling_back {
        from_an_empty_disk(c)?;
        c.sim_coverage("a node with an empty disk found the same");
    }
    Ok(())
}

/// After recovery each debited transfer has been credited, unless its timer used up its retries. What the client heard about
/// is all still there.
fn check_settled(c: &TestCluster, client: &Client) -> Result<(), String> {
    let states = saved_states(c);
    check_money(&states)?;
    for (id, key) in &client.acked_transfers {
        let holds = states
            .get(key.as_str())
            .is_some_and(|s| s.debits.contains_key(id));
        if !holds {
            return Err(format!(
                "the client heard a reply for transfer {id}, and account {key} has not saved it"
            ));
        }
    }
    for (id, key) in &client.acked_deposits {
        let holds = states
            .get(key.as_str())
            .is_some_and(|s| s.deposits.contains_key(id));
        if !holds {
            return Err(format!(
                "the client heard a reply for deposit {id}, and account {key} has not saved it"
            ));
        }
    }
    for (key, state) in &states {
        for (id, debit) in &state.debits {
            let arrived = states
                .get(debit.to.as_str())
                .is_some_and(|to| to.applied.contains_key(id));
            if state.pending.contains_key(id) && !debit.doomed {
                return Err(format!(
                    "transfer {id} from account {key} is still pending after recovery, with credited {arrived}"
                ));
            }
            if !arrived && !debit.doomed {
                return Err(format!(
                    "transfer {id} from account {key} was never credited, and its timer was not one that fails"
                ));
            }
        }
    }
    Ok(())
}

/// Every node dies. A node with an empty disk reads each account from the bucket, and it holds what the audit read there.
fn from_an_empty_disk(c: &mut TestCluster) -> Result<(), String> {
    let states = saved_states(c);
    for node in NODES {
        if c.sim().booted(node) {
            c.step(Step::Crash(node))?;
        }
    }
    c.step(Step::Boot(LAST_NODE))?;
    c.try_settle(|_, _| false)?;
    for key in KEYS {
        let to = c.actor::<Account>(key);
        let mut read = None;
        for _ in 0..400 {
            if !c.sim().live(LAST_NODE) {
                c.step(Step::Crash(LAST_NODE))?;
                c.step(Step::Boot(LAST_NODE))?;
                c.try_settle(|_, _| false)?;
            }
            let (step, pending) = c
                .send_step(LAST_NODE, &to, &Read {}, Waits::default())
                .map_err(|e| e.to_string())?;
            c.step(step)?;
            c.try_settle(|_, _| false)?;
            for _ in 0..10 {
                if c.ended(&pending).is_some() {
                    break;
                }
                c.try_pass(Duration::from_secs(1), |_, _| false)?;
            }
            if let Some(Ok(state)) = c.ended(&pending) {
                read = Some(state);
                break;
            }
            c.try_pass(Duration::from_secs(1), |_, _| false)?;
        }
        let Some(read) = read else {
            return Err(format!("account {key} did not answer after recovery"));
        };
        if Some(&read) != states.get(key) {
            return Err(format!(
                "account {key} loaded as {read:?}, and the bucket held {:?}",
                states.get(key)
            ));
        }
    }
    Ok(())
}

fn outcome(
    c: &TestCluster,
    observed: &Observed,
    audit: &Audit,
    client: &Client,
    releases: bool,
) -> Result<Outcome, String> {
    let unknown = c.unknown_names();
    if unknown.messages != 0 || unknown.types != 0 {
        return Err(format!(
            "a message or a type no node can handle stops at Messaging, and this run counted {unknown:?}"
        ));
    }
    if unknown.timers != 0 && !releases {
        return Err(format!(
            "one release has no name it cannot handle, and this run counted {unknown:?}"
        ));
    }
    let counts = c.request_counts();
    if counts.bad_kept != 0 {
        return Err(format!("{} kept values could not be read", counts.bad_kept));
    }
    let states = saved_states(c);
    let debits = || states.values().flat_map(|s| s.debits.iter());
    let credited = |id: &str, to: &str| states.get(to).is_some_and(|s| s.applied.contains_key(id));
    let mut coverage = c.sim().coverage.clone();
    let reached = observed
        .reached
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    coverage.extend(reached.keys().copied());
    let sends = &c.sim().sends;
    let requests_forgotten = sends
        .sent
        .iter()
        .filter(|(id, sent)| sent.sender_died && c.request_made(**id).is_some())
        .count() as u64;
    if requests_forgotten > 0 {
        coverage.insert("a crash forgot a request in flight");
    }
    let resent_by_timer = reached
        .get("a timer fired and was set again")
        .copied()
        .unwrap_or(0);
    Ok(Outcome {
        steps: c.sim().trace.len(),
        coverage,
        counts,
        measures: c.sim().messaging_measures(),
        transfers_acked: client.acked_transfers.len() as u64,
        transfers_declined: client.declined.len() as u64,
        transfers_debited: debits().count() as u64,
        transfers_credited: debits().filter(|(id, d)| credited(id, &d.to)).count() as u64,
        transfers_gave_up: debits().filter(|(id, d)| !credited(id, &d.to)).count() as u64,
        sends: [
            sends.ok,
            sends.never_ran,
            sends.unknown,
            sends.handler_errors,
        ],
        firings: c.sim().timers_fired(),
        money_checks: audit.checks,
        requests_forgotten,
        resent_by_timer,
        reached,
        timers_postponed: unknown.timers,
    })
}

/// Every probe of `Requests`, for a sweep to report.
#[must_use]
pub fn request_probes() -> Vec<&'static str> {
    temperd::requests::Probe::ALL
        .iter()
        .map(|p| p.name())
        .collect()
}
