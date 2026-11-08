//! What S-LOG-06's scenarios share: the conditions each must give the same answers under, how a run
//! shows it went through them, and a holder that stalls past a takeover.
//!
//! The seed chooses the condition, so a failing seed replays exactly and every condition is run by
//! every scenario over a few seeds. A run that never met its condition, or never ran a handler, has
//! tested nothing and fails, so no scenario here can pass without running.
use crate::Ending;
use crate::sample::{Sample, ids, pair_key, request, request_id, row_key};
use crate::workload::{Writes, ending};
use std::collections::{BTreeMap, BTreeSet};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::conformance::{FileTrip, KitFault, NodeEvent};
use temper_sim::{
    Event, Failure, FaultKind, IoId, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World, node_of,
};

/// The least a commit's trip to the store costs under `Condition::SlowStore`.
const SLOW_STORE_LEAST_MS: u64 = 170;
/// How long what a scenario sets up may take, on any store and network, and how finely time moves.
const SETTLE_MS: u64 = 60_000;
const SETTLE_TICK_MS: u64 = 500;
const QUIESCE_TICKS: usize = 4;
const SOAK_MS: u64 = 2_000;
/// How often a scenario tries again what a fault may have got in the way of.
pub const ATTEMPTS: usize = 8;
/// How many rounds a scenario tries, with the seed's schedule between them.
const ROUNDS: usize = 8;
/// More pages than a listing here has.
const LISTING_PAGES: usize = 64;

/// The timer that sends what a commit kept to send, until its receiver says it has it.
const OUTBOX_TIMER: &str = "outbox";
const OUTBOX_PREFIX: &[u8] = b"outbox/";
const OUTBOX_RESEND_MS: u64 = 2_000;
/// Enough that no scenario here sees a kept message's timer give up.
const OUTBOX_RETRIES: u32 = 8;
/// A receiver's word that it has a message is a message, and needs a number of its own.
const ACK_OF: u64 = 1 << 60;

/// The kit's actor: what the simulator's sample does, and:
/// - `pointer 7`, which sets the row the start hook reads of the app's pointer;
/// - `fill 0 5000`, which writes that many rows in one transaction;
/// - `spread 7 3000`, which writes that many empty spots, and `mark 7 10`, which fills one. A spot keeps its
///   size, so a mark changes only its own page and a file of one mark does not carry another along;
/// - `numbered 7 x`, which sends `x` a message naming the position this commit fills and the write;
/// - `kept 7 x me`, which sends `x` the message `arrive 7 me` the way the seam asks: the message is also
///   a row of the commit, and a timer in the commit keeps sending it from there, on whichever holder has
///   that row, until `x` answers with `ack for 7`.
#[derive(Debug, Default)]
pub struct KitActor(Sample);
impl ActorMachine for KitActor {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let text = String::from_utf8_lossy(request);
        let words: Vec<&str> = text.split_ascii_whitespace().collect();
        let number = |word: &str| word.parse().map_err(|_| MachineError(format!("bad request: {text}")));
        match words[..] {
            ["spread", _, spots] => {
                for spot in 0..number(spots)? {
                    txn.put(&spot_key(spot), &spot_value(EMPTY_SPOT))?;
                }
                Ok(b"spread".to_vec())
            }
            ["mark", id, spot] => {
                txn.put(&spot_key(number(spot)?), &spot_value(number(id)?))?;
                Ok(b"marked".to_vec())
            }
            ["numbered", id, to] => {
                let id: u64 = number(id)?;
                let position = txn.list(b"row/", b"", usize::MAX)?.len();
                write_both(txn, id)?;
                txn.send(to, id, format!("position {id} {position}").into_bytes());
                self.0.handle(&self::request("read", id), txn)
            }
            ["position", id, position] => {
                txn.put(format!("named/{position}").as_bytes(), id.as_bytes())?;
                Ok(b"named".to_vec())
            }
            ["kept", id, to, me] => {
                let id: u64 = number(id)?;
                write_both(txn, id)?;
                keep_message(txn, id, to, me)?;
                txn.send(to, id, arrive(id, me));
                self.0.handle(&self::request("read", id), txn)
            }
            ["arrive", id, from] => {
                let id: u64 = number(id)?;
                write_both(txn, id)?;
                txn.send(from, ACK_OF + id, format!("ack for {id}").into_bytes());
                Ok(b"arrived".to_vec())
            }
            ["ack", "for", id] => {
                txn.delete(format!("outbox/{:016}", number(id)?).as_bytes())?;
                if txn.list(OUTBOX_PREFIX, b"", usize::MAX)?.is_empty() {
                    txn.cancel_timer(OUTBOX_TIMER)?;
                }
                Ok(b"acked".to_vec())
            }
            ["pointer", value] => {
                txn.put(b"pointer", value.as_bytes())?;
                Ok(b"set".to_vec())
            }
            ["fill", from, to] => {
                for id in number(from)?..number(to)? {
                    txn.put(&row_key(id), b"1")?;
                }
                Ok(b"filled".to_vec())
            }
            _ => self.0.handle(request, txn),
        }
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        if timer.name == OUTBOX_TIMER {
            let kept_messages = txn.list(OUTBOX_PREFIX, b"", usize::MAX)?;
            let any = !kept_messages.is_empty();
            for (key, kept) in kept_messages {
                let id = ids(&[(key.clone(), vec![])]).first().copied();
                let kept = String::from_utf8_lossy(&kept).into_owned();
                let (Some(id), Some((to, me))) = (id, kept.split_once(' ')) else {
                    return Err(MachineError(format!("a message kept under {key:?} as {kept:?}")));
                };
                txn.send(to, id, arrive(id, me));
            }
            if any {
                let resend_at = txn.now() + OUTBOX_RESEND_MS;
                txn.set_timer(OUTBOX_TIMER, resend_at, &0_u64.to_be_bytes(), OUTBOX_RETRIES)?;
            }
        }
        self.0.on_timer(timer, txn)
    }
}
const EMPTY_SPOT: u64 = 0;
pub const SPOTS_PREFIX: &[u8] = b"spot/";
fn spot_key(spot: u64) -> Vec<u8> {
    format!("spot/{spot:08}").into_bytes()
}
fn spot_value(id: u64) -> Vec<u8> {
    format!("{id:016}").into_bytes()
}
/// The writes these rows of spots hold, by spot.
pub fn marks(rows: &[(Vec<u8>, Vec<u8>)]) -> BTreeMap<u64, u64> {
    let number = |bytes: &[u8]| String::from_utf8_lossy(bytes).parse::<u64>().ok();
    rows.iter()
        .filter_map(|(key, value)| {
            let spot = number(key.strip_prefix(SPOTS_PREFIX)?)?;
            Some((spot, number(value).filter(|id| *id != EMPTY_SPOT)?))
        })
        .collect()
}
fn write_both(txn: &mut impl Txn, id: u64) -> Result<(), MachineError> {
    txn.put(&row_key(id), b"1")?;
    txn.put(&pair_key(id), b"1")
}
/// The message goes in the commit, so a holder that restores the commit can still send it.
fn keep_message(txn: &mut impl Txn, id: u64, to: &str, me: &str) -> Result<(), MachineError> {
    txn.put(format!("outbox/{id:016}").as_bytes(), format!("{to} {me}").as_bytes())?;
    txn.set_timer(OUTBOX_TIMER, txn.now(), &0_u64.to_be_bytes(), OUTBOX_RETRIES)
}
/// The message a kept write sends.
pub fn arrive(id: u64, from: &str) -> Vec<u8> {
    format!("arrive {id} {from}").into_bytes()
}

/// Conditions the seam must hold under, as S-LOG-06 names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    TornReadsAndWrites,
    CrashesMidAppend,
    FaultsThroughRecovery,
    FullDisk,
    SlowStore,
    SlowNetwork,
}
impl Condition {
    pub const ALL: [Self; 6] = [
        Self::TornReadsAndWrites,
        Self::CrashesMidAppend,
        Self::FaultsThroughRecovery,
        Self::FullDisk,
        Self::SlowStore,
        Self::SlowNetwork,
    ];
    /// The condition this seed runs under.
    pub const fn of_seed(seed: u64) -> Self {
        Self::ALL[(seed % Self::ALL.len() as u64) as usize]
    }
    fn faults(self) -> Vec<FaultKind> {
        match self {
            Self::TornReadsAndWrites => vec![FaultKind::TornWrite, FaultKind::LostFsync, FaultKind::CrashRestart],
            Self::CrashesMidAppend => vec![FaultKind::CrashInCommit, FaultKind::CrashRestart],
            // A node lost with its disk stays gone and a run down to too few nodes can't set up what it came
            // for, a roll is no fault and takes nodes from under a script, and a split lasts through the quiet
            // a script holds still in. Each has scenarios of its own.
            Self::FaultsThroughRecovery => {
                let mut faults = Options::default().faults;
                let apart = |kind: &FaultKind| {
                    matches!(
                        kind,
                        FaultKind::NodeLost | FaultKind::RollingUpgrade | FaultKind::Partition
                    )
                };
                faults.retain(|kind| !apart(kind));
                faults
            }
            Self::FullDisk | Self::SlowStore | Self::SlowNetwork => vec![FaultKind::CrashRestart],
        }
    }
    /// What this condition asks for that the seed's faults above do not give.
    const fn kit_fault(self) -> Option<KitFault> {
        match self {
            Self::TornReadsAndWrites => Some(KitFault::TornRead),
            Self::FullDisk => Some(KitFault::FullDisk),
            Self::SlowStore => Some(KitFault::SlowStore),
            Self::SlowNetwork => Some(KitFault::SlowNetwork),
            Self::CrashesMidAppend | Self::FaultsThroughRecovery => None,
        }
    }
    /// A run under this condition, of so many transitions at a time.
    pub fn options(self, steps: usize) -> Options {
        Options {
            faults: self.faults(),
            steps,
            ..Options::default()
        }
    }
    /// The run has been through this condition, so what it found speaks for it.
    pub fn met(self, world: &World<'_>) -> Result<(), String> {
        let never = |kind| world.fired(kind) == 0;
        let never_bit = |fault| world.kit_fired(fault) == 0;
        let missing = match self {
            Self::TornReadsAndWrites if never_bit(KitFault::TornRead) => Some("no read came back torn"),
            Self::TornReadsAndWrites if never(FaultKind::TornWrite) => Some("no power loss tore a write"),
            Self::CrashesMidAppend if never(FaultKind::CrashInCommit) => Some("no crash landed inside a commit"),
            Self::FaultsThroughRecovery if world.fired_in_recovery() == 0 => Some("no fault landed during a recovery"),
            Self::FullDisk if never_bit(KitFault::FullDisk) => Some("no write met a full disk"),
            Self::SlowStore if !store_is_slow(world) => Some("no commit paid 170 to 300 ms for the store"),
            Self::SlowNetwork if never_bit(KitFault::SlowNetwork) => Some("no frame paid for a slow network"),
            _ => None,
        };
        missing.map_or(Ok(()), |what| Err(format!("{what}: nothing tested")))
    }
}
fn store_is_slow(world: &World<'_>) -> bool {
    world
        .store_trips_ms()
        .is_some_and(|(fastest, _)| fastest >= SLOW_STORE_LEAST_MS)
}

/// Nothing a boot does is checked.
struct NoChecks;
impl Scenario for NoChecks {}

/// Boot a run. A seed that cannot even boot its nodes is a crash of the simulator, not a failed
/// assertion.
pub fn boot<M: ActorMachine + Default + Send + 'static>(seed: u64, options: Options) -> Sim<M> {
    let options = Options { seam: true, ..options };
    match Sim::<M>::start(seed, options, &mut NoChecks) {
        Ok(sim) => sim,
        Err(failure) => panic!("seed {seed} did not boot: {}", failure.message),
    }
}

/// Boot a run under this condition.
pub fn start<M: ActorMachine + Default + Send + 'static>(seed: u64, condition: Condition, options: Options) -> Sim<M> {
    let mut sim = boot(seed, options);
    if let Some(fault) = condition.kit_fault() {
        sim.turn_on(fault);
    }
    sim
}

/// A scenario's own checks, with a goal that ends the run.
struct Until<'a, S, G> {
    checks: &'a mut S,
    goal: G,
}
impl<S: Scenario, G: Fn(&S, &World<'_>) -> bool> Scenario for Until<'_, S, G> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.checks.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.checks.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.checks.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.checks.across_nodes(world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        (self.goal)(self.checks, world)
    }
}

/// The seed's schedule, faults and all, until the goal holds or the run's steps are used. Says whether
/// it holds.
pub fn run_until<M, S, G>(sim: &mut Sim<M>, checks: &mut S, goal: G) -> Result<bool, Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
    G: Fn(&S, &World<'_>) -> bool,
{
    let mut until = Until { checks, goal };
    sim.run(&mut until)?;
    Ok((until.goal)(until.checks, &sim.world()))
}

/// The seed's schedule until the checks are done and the run has been through its condition.
pub fn run_through<M, S>(sim: &mut Sim<M>, condition: Condition, checks: &mut S) -> Result<(), Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
{
    run_until(sim, checks, |checks, world| {
        checks.done(world) && condition.met(world).is_ok()
    })
    .map(|_| ())
}

/// The seed's schedule for a while, and until the run has been through its condition, whatever else the
/// checks want.
pub fn soak<M, S>(sim: &mut Sim<M>, condition: Condition, checks: &mut S) -> Result<(), Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
{
    let until = sim.world().elapsed_ms() + SOAK_MS;
    run_until(sim, checks, |_, world| {
        world.elapsed_ms() >= until && condition.met(world).is_ok()
    })
    .map(|_| ())
}

/// The seed's schedule for a moment, which brings back what is down and lets faults land.
pub fn run_a_while<M, S>(sim: &mut Sim<M>, checks: &mut S) -> Result<(), Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
{
    let until = sim.world().elapsed_ms() + SOAK_MS;
    run_until(sim, checks, |_, world| world.elapsed_ms() >= until).map(|_| ())
}

/// Time and work with no faults from the seed, until the goal holds or a long time has passed. Says
/// whether it holds. For what a scenario sets up, and for a window it has to hold still.
pub fn settle<M, S, G>(sim: &mut Sim<M>, nodes: &[u64], checks: &mut S, goal: G) -> Result<bool, Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
    G: Fn(&S) -> bool,
{
    let mut left = SETTLE_MS;
    while left > 0 && !goal(checks) {
        sim.pass(SETTLE_TICK_MS, nodes, checks)?;
        left -= SETTLE_TICK_MS;
    }
    Ok(goal(checks))
}
/// Every node that is up, woken, with the work under way finished as far as a moment of time allows.
pub fn quiesce<M, S>(sim: &mut Sim<M>, checks: &mut S) -> Result<Vec<u64>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
{
    let up = up_nodes(&sim.world());
    for node in &up {
        sim.apply(Step::Resume(*node), checks)?;
    }
    sim.drive(checks, |_| true, |_| false)?;
    for _ in 0..QUIESCE_TICKS {
        sim.pass(SETTLE_TICK_MS, &up, checks)?;
    }
    Ok(up)
}

/// A scenario's own calls, one at a time, with other work going on if it wants some, and how each ended
/// by the number in its body.
#[derive(Debug, Default)]
pub struct Asks {
    pub load: Option<Writes>,
    pub answered: BTreeMap<u64, Vec<u8>>,
    pub ended: BTreeSet<u64>,
    /// The node that restored each actor last.
    pub holders: BTreeMap<String, u64>,
}
impl Scenario for Asks {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.load.as_mut()?.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, reply, .. } => {
                if let Some(id) = request_id(body) {
                    self.answered.insert(id, reply.clone());
                    self.ended.insert(id);
                }
            }
            Event::NotAnswered { body, .. } => self.ended.extend(request_id(body)),
            Event::Restored { node, actor, .. } => {
                self.holders.insert(actor.clone(), *node);
            }
            _ => {}
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        !self.answered.is_empty()
    }
}

/// Ask once from this node, and wait to hear how it ended. Returns the answer, if it was answered.
pub fn ask_once<M>(
    sim: &mut Sim<M>,
    checks: &mut Asks,
    node: u64,
    actor: &str,
    body: &[u8],
) -> Result<Option<Vec<u8>>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    let id = request_id(body);
    if let Some(id) = id {
        checks.ended.remove(&id);
    }
    if send_from(sim, node, actor, body, checks)? {
        let up = up_nodes(&sim.world());
        settle(sim, &up, checks, |checks| {
            id.is_some_and(|id| checks.ended.contains(&id))
        })?;
    }
    Ok(id.and_then(|id| checks.answered.get(&id).cloned()))
}

/// Between tries at something a fault got in the way of: the seed's schedule, which brings back what is
/// down, and enough time over all the tries for the lease of a node that died to run out.
pub fn wait_between_tries<M, S>(sim: &mut Sim<M>, checks: &mut S) -> Result<(), Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
{
    run_a_while(sim, checks)?;
    let up = up_nodes(&sim.world());
    sim.pass(LEASE_PASSED_MS / ATTEMPTS as u64, &up, checks)
}

/// Ask from whichever node is up until a caller is answered, letting the seed's schedule run between
/// tries. Asking again must be safe. Returns the answer.
pub fn ask_until_answered<M>(
    sim: &mut Sim<M>,
    checks: &mut Asks,
    actor: &str,
    body: &[u8],
) -> Result<Option<Vec<u8>>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    for _ in 0..ATTEMPTS {
        if let Some(node) = up_nodes(&sim.world()).first().copied()
            && let Some(answer) = ask_once(sim, checks, node, actor, body)?
        {
            return Ok(Some(answer));
        }
        wait_between_tries(sim, checks)?;
    }
    Ok(None)
}

/// Other work, on other actors, while a scenario waits for its condition: a fault that lands on a
/// commit needs commits to land on. It stops once the condition has bitten, so time can jump again.
pub struct Load {
    condition: Condition,
    writes: Writes,
    met: bool,
}
impl Load {
    pub fn new(condition: Condition) -> Self {
        Self {
            condition,
            writes: Writes::new(),
            met: false,
        }
    }
    pub fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.met {
            return None;
        }
        self.writes.next(rng)
    }
    /// For `Scenario::across_nodes`.
    pub fn look(&mut self, world: &World<'_>) {
        self.met = self.condition.met(world).is_ok();
    }
}

/// Send from this node if it is there, waking it first. Says whether it was.
pub fn send_from<M, S>(sim: &mut Sim<M>, node: u64, actor: &str, body: &[u8], checks: &mut S) -> Result<bool, Failure>
where
    M: ActorMachine + Default + Send + 'static,
    S: Scenario,
{
    if !is_up(&sim.world(), node) {
        return Ok(false);
    }
    sim.apply(Step::Resume(node), checks)?;
    sim.send(node, actor, body, checks)?;
    Ok(true)
}

/// What this node sends to the bucket's files, which a scenario holds back to see what waits for it.
pub fn upload_from(node: u64, step: &Step) -> bool {
    matches!(step, Step::Apply(IoId::Storage(request)) if request.process.node == node)
}
/// What this node asks the bucket about who owns what, its ownership check among them.
pub fn check_from(node: u64, step: &Step) -> bool {
    matches!(step, Step::Apply(IoId::Core(request)) if request.process.node == node)
}
/// A step on some other node.
fn elsewhere(node: u64, step: &Step) -> bool {
    node_of(step).is_some_and(|on| on != node)
}
/// For `Sim::drive_holding`: only this node's work goes on.
pub const fn only(node: u64) -> impl Fn(&Step, Option<FileTrip>) -> bool {
    move |step, _| elsewhere(node, step)
}
/// For `Sim::drive_holding`: only this node's work goes on, with nothing it wants of its files.
pub const fn only_short_of_its_files(node: u64) -> impl Fn(&Step, Option<FileTrip>) -> bool {
    move |step, trip| elsewhere(node, step) || trip.is_some()
}
/// For `Sim::drive_holding`: only this node's work goes on, with nothing it uploads.
pub const fn only_short_of_its_uploads(node: u64) -> impl Fn(&Step, Option<FileTrip>) -> bool {
    move |step, trip| elsewhere(node, step) || trip == Some(FileTrip::Upload)
}

pub fn is_up(world: &World<'_>, node: u64) -> bool {
    world.nodes().iter().any(|n| n.id() == node)
}
pub fn up_nodes(world: &World<'_>) -> Vec<u64> {
    world.nodes().iter().map(NodeView::id).collect()
}
/// A node with a run open on this actor.
pub fn run_open_on(world: &World<'_>, actor: &str) -> Option<u64> {
    world.nodes().iter().find(|n| n.run_open(actor)).map(NodeView::id)
}

/// The numbers a read or a write answered with: what its handler saw.
pub fn shown(reply: &[u8]) -> Vec<u64> {
    String::from_utf8_lossy(reply)
        .split_ascii_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect()
}

/// What a scenario made of a run: what failed in it, else what it still has to assert, else whether
/// the run really ran and really went through its condition.
pub fn verdict<M>(sim: &Sim<M>, condition: Condition, failure: Option<Failure>, fact: Result<(), String>) -> Ending
where
    M: ActorMachine + Default + Send + 'static,
{
    let failure = failure.map(|failure| Failure {
        message: format!("under {condition:?}: {}", failure.message),
        ..failure
    });
    let last = fact
        .and_then(|()| sim.self_check())
        .and_then(|()| condition.met(&sim.world()))
        .map_err(|message| format!("under {condition:?}: {message}"));
    ending(sim, failure, last)
}

/// Where a replaced holder's messages go.
pub const STALE_TARGET: &str = "target";
/// Far above any caller's number, since a message a handler sends is known by the ID the machine gave
/// it, among the numbers the simulator gives its callers.
const FIRST_WRITE: u64 = 1 << 40;
/// Past the longest lease a seed can draw.
pub const LEASE_PASSED_MS: u64 = 25_000;

/// When a holder stalls, and what it does when it wakes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StallAt {
    /// With a run open, which it finishes.
    RunOpen,
    /// With nothing open, and it takes one more write that sends a message.
    NothingOpen,
    /// With nothing open, and it takes one read.
    NothingOpenThenRead,
}

/// A holder that was replaced: its node, its actor, and the epoch it held that under, and what it was
/// asked when it woke.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Replaced {
    pub node: u64,
    pub actor: String,
    pub epoch: u64,
    pub late: Option<u64>,
}
impl Replaced {
    /// The signal that says this holder lost the actor.
    pub fn signal(&self) -> (u64, String, u64) {
        (self.node, self.actor.clone(), self.epoch)
    }
}

/// What a holder replaced under its feet did, watched on every transition. A run that ended while the
/// bucket's owner record had moved past its epoch is a replaced holder's: whatever it wrote, its reply
/// and its messages must not leave, its task gets no go-ahead, and once the next holder has answered, and
/// so stored its first snapshot, no later restore may show it. Each round has an actor of its own, so no
/// node has a route to it from before.
#[derive(Debug)]
pub struct Stale {
    /// Work elsewhere, for the seed's faults to land on between rounds.
    load: Writes,
    next: u64,
    rounds: u64,
    /// No new work while a holder is stalled on purpose.
    pub quiet: bool,
    /// Writes go to this actor too, to bring it back.
    asking: Option<String>,
    /// The epoch each write ended under, while that epoch held its actor.
    ended_in: BTreeMap<u64, u64>,
    /// The node and epoch of each actor's last restore.
    restored: BTreeMap<String, (u64, u64)>,
    /// The highest epoch of each actor that has reached a caller.
    answering: BTreeMap<String, u64>,
    /// Writes a replaced holder ended.
    pub stale: BTreeSet<u64>,
    /// Those that ended after a later epoch had answered, with their actor and that epoch.
    pub after_snapshot: BTreeMap<u64, (String, u64)>,
    /// Those whose caller heard that they may have run.
    pub told_unknown: BTreeSet<u64>,
    /// Every write whose caller has heard how it ended, and those that were answered.
    pub ended: BTreeSet<u64>,
    pub answered: BTreeSet<u64>,
    /// The node each write's run ended on.
    pub ended_on: BTreeMap<u64, u64>,
    /// What the lost-ownership signal has said: each node, actor and epoch.
    pub lost_signals: BTreeSet<(u64, String, u64)>,
    /// Restores that had a write in `after_snapshot` to look for.
    pub restores_checked: u64,
    /// What each actor's last restore held.
    pub restored_rows: BTreeMap<String, Vec<u64>>,
    /// A task asks to hear the commits of each new actor a holder takes, from then on.
    pub listening_as: Option<u64>,
    /// What each task has heard: each commit's sequence, by task.
    pub commits_heard: BTreeMap<u64, Vec<u64>>,
    /// What each answered write or read of a round's actor said.
    pub replies: BTreeMap<u64, Vec<u8>>,
    /// What reached the actors named `target-...`, whichever holder sent it.
    pub arrived: BTreeMap<String, BTreeSet<Vec<u8>>>,
}
impl Default for Stale {
    fn default() -> Self {
        Self {
            load: Writes::new(),
            next: 0,
            rounds: 0,
            quiet: false,
            asking: None,
            ended_in: BTreeMap::new(),
            restored: BTreeMap::new(),
            answering: BTreeMap::new(),
            stale: BTreeSet::new(),
            after_snapshot: BTreeMap::new(),
            told_unknown: BTreeSet::new(),
            ended: BTreeSet::new(),
            answered: BTreeSet::new(),
            ended_on: BTreeMap::new(),
            lost_signals: BTreeSet::new(),
            restores_checked: 0,
            restored_rows: BTreeMap::new(),
            listening_as: None,
            commits_heard: BTreeMap::new(),
            replies: BTreeMap::new(),
            arrived: BTreeMap::new(),
        }
    }
}
fn is_round_actor(actor: &str) -> bool {
    actor.starts_with("held-")
}
impl Stale {
    pub fn id(&mut self) -> u64 {
        self.next += 1;
        FIRST_WRITE + self.next
    }
    fn relay(&mut self) -> Vec<u8> {
        format!("relay {} {STALE_TARGET}", self.id()).into_bytes()
    }
    fn write(&mut self) -> Vec<u8> {
        let id = self.id();
        request("add", id)
    }
    fn answering(&self, actor: &str) -> u64 {
        self.answering.get(actor).copied().unwrap_or(0)
    }
    /// The node that restored this actor last.
    pub fn holder(&self, actor: &str) -> Option<u64> {
        self.restored.get(actor).map(|(node, _)| *node)
    }
    /// Write to this actor too, from now on, or stop.
    pub fn ask(&mut self, actor: Option<String>) {
        self.asking = actor;
    }
    /// What this write or read's handler saw, if it reached its caller.
    pub fn shown_to_caller(&self, id: u64) -> Option<Vec<u64>> {
        self.replies.get(&id).map(|reply| shown(reply))
    }
}
impl Scenario for Stale {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.quiet {
            return None;
        }
        match self.asking.clone() {
            Some(actor) if rng.choose(2) == 0 => {
                let body = self.write();
                Some(Request { actor, body })
            }
            _ => self.load.next(rng),
        }
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Node(NodeEvent::CommitHeard { task, sequence, .. }) => {
                let heard = self.commits_heard.entry(*task).or_default();
                if heard.last().is_some_and(|last| last >= sequence) {
                    return Err(format!("task {task} heard commit {sequence} after {heard:?}"));
                }
                heard.push(*sequence);
            }
            Event::Finished {
                node,
                actor,
                epoch,
                body: Some(body),
                ..
            } if is_round_actor(actor) => {
                let Some(id) = request_id(body) else {
                    return Ok(());
                };
                self.ended_on.insert(id, *node);
                if world.owner_epoch(actor).is_some_and(|owner| owner > *epoch) {
                    self.stale.insert(id);
                    let answering = self.answering(actor);
                    if answering > *epoch {
                        self.after_snapshot.insert(id, (actor.clone(), answering));
                    }
                } else {
                    self.ended_in.insert(id, *epoch);
                }
            }
            Event::Started { actor, body, .. } if actor == STALE_TARGET => {
                if let Some(id) = request_id(body).filter(|id| self.stale.contains(id)) {
                    return Err(format!(
                        "write {id}'s message left a replaced holder and reached its target"
                    ));
                }
            }
            Event::Started { actor, body, .. } if actor.starts_with("target-") => {
                self.arrived.entry(actor.clone()).or_default().insert(body.clone());
            }
            Event::Answered { actor, body, reply, .. } if is_round_actor(actor) => {
                let Some(id) = request_id(body) else {
                    return Ok(());
                };
                self.ended.insert(id);
                self.answered.insert(id);
                self.replies.insert(id, reply.clone());
                if self.stale.contains(&id) {
                    return Err(format!("a replaced holder's reply to {id} reached its caller"));
                }
                if let Some(epoch) = self.ended_in.get(&id).copied() {
                    let answering = self.answering.entry(actor.clone()).or_default();
                    *answering = (*answering).max(epoch);
                }
            }
            Event::NotAnswered {
                actor,
                body,
                may_have_run,
                ..
            } if is_round_actor(actor) => {
                self.ended.extend(request_id(body));
                let Some(id) = request_id(body).filter(|id| self.stale.contains(id)) else {
                    return Ok(());
                };
                if !*may_have_run {
                    return Err(format!(
                        "{id} ran on a replaced holder and its caller heard it never ran"
                    ));
                }
                self.told_unknown.insert(id);
            }
            Event::Node(NodeEvent::OwnershipLost { node, actor, epoch }) if is_round_actor(actor) => {
                if world.owner_epoch(actor).is_none_or(|owner| owner < *epoch) {
                    return Err(format!(
                        "node {node} heard it lost epoch {epoch} of {actor}, which never was"
                    ));
                }
                self.lost_signals.insert((*node, actor.clone(), *epoch));
            }
            Event::Restored { node, actor, epoch, .. } if is_round_actor(actor) => {
                self.restored.insert(actor.clone(), (*node, *epoch));
                let owed: Vec<u64> = (self.after_snapshot.iter())
                    .filter(|(_, (of, later))| of == actor && *later <= *epoch)
                    .map(|(id, _)| *id)
                    .collect();
                let view = world.nodes().into_iter().find(|n| n.id() == *node);
                let rows = view.map(|view| view.rows(actor, b"row/")).transpose()?.flatten();
                let Some(held) = rows.map(|rows| ids(&rows)) else {
                    return Ok(());
                };
                if !owed.is_empty() {
                    self.restores_checked += 1;
                    if let Some(id) = owed.iter().find(|id| held.contains(id)) {
                        return Err(format!(
                            "a restore of {actor} at epoch {epoch} shows write {id}, written by a replaced holder after the next holder's first snapshot"
                        ));
                    }
                }
                self.restored_rows.insert(actor.clone(), held);
            }
            _ => {}
        }
        Ok(())
    }
}

/// A new actor, held by a node that is up, with a write of it answered, and the nodes up with it. The
/// work under way has ended, and no node has a route to the actor from before.
fn take_a_new_actor<M>(sim: &mut Sim<M>, checks: &mut Stale) -> Result<Option<(String, u64, Vec<u64>)>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    let up = quiesce(sim, checks)?;
    let [claimant, _, ..] = up[..] else {
        return Ok(None);
    };
    checks.rounds += 1;
    let actor = format!("held-{}", checks.rounds);
    let first = checks.write();
    sim.send(claimant, &actor, &first, checks)?;
    settle(sim, &up, checks, |checks| checks.answering(&actor) > 0)?;
    let holder = checks.holder(&actor).filter(|node| up.contains(node));
    Ok(holder
        .filter(|_| checks.answering(&actor) > 0)
        .map(|holder| (actor, holder, up)))
}

/// A new actor and its holder, for a scenario to put questions to. Nothing else is asked of them until it
/// says so with `Stale::quiet`.
pub fn new_actor_and_holder<M>(sim: &mut Sim<M>, checks: &mut Stale) -> Result<Option<(String, u64)>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    for _ in 0..ATTEMPTS {
        checks.quiet = true;
        if let Some((actor, holder, _)) = take_a_new_actor(sim, checks)? {
            return Ok(Some((actor, holder)));
        }
        checks.quiet = false;
        wait_between_tries(sim, checks)?;
    }
    Ok(None)
}

/// A new actor, its holder and another node up, for a scenario to put questions to.
pub fn new_actor_holder_and_another<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
) -> Result<Option<(String, u64, u64)>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    for _ in 0..ATTEMPTS {
        let Some((actor, holder)) = new_actor_and_holder(sim, checks)? else {
            return Ok(None);
        };
        let other = up_nodes(&sim.world()).into_iter().find(|node| *node != holder);
        if let Some(other) = other {
            return Ok(Some((actor, holder, other)));
        }
        checks.quiet = false;
        wait_between_tries(sim, checks)?;
    }
    Ok(None)
}

/// Write to this actor from a node up other than this one, with the seed's schedule between tries, until
/// a caller is answered. Returns the write.
pub fn write_from_elsewhere<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
    actor: &str,
    not_from: u64,
) -> Result<Option<u64>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    for _ in 0..ATTEMPTS {
        let up = up_nodes(&sim.world());
        if let Some(from) = up.iter().copied().find(|node| *node != not_from) {
            let id = checks.id();
            sim.send(from, actor, &request("add", id), checks)?;
            settle(sim, &up, checks, |checks| checks.ended.contains(&id))?;
            if checks.answered.contains(&id) {
                return Ok(Some(id));
            }
        }
        wait_between_tries(sim, checks)?;
    }
    Ok(None)
}

/// One round, between stretches of the seed's schedule, which has its faults. The work under way ends,
/// so the holder has no check in flight that would tell it what is coming. It takes a new actor and
/// stalls, and with it held still another node takes the actor over and answers. It wakes and goes on
/// as if nothing had happened. Returns who was replaced, if it came to that.
pub fn stall_a_holder<M>(sim: &mut Sim<M>, checks: &mut Stale, at: StallAt) -> Result<Option<Replaced>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    checks.quiet = true;
    let replaced = stale_window(sim, checks, at);
    checks.quiet = false;
    replaced
}

fn stale_window<M>(sim: &mut Sim<M>, checks: &mut Stale, at: StallAt) -> Result<Option<Replaced>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    let Some((actor, node, up)) = take_a_new_actor(sim, checks)? else {
        return Ok(None);
    };
    let Some(epoch) = sim.world().owner_epoch(&actor) else {
        return Ok(None);
    };
    let others: Vec<u64> = up.iter().copied().filter(|other| *other != node).collect();
    let Some(asker) = others.first().copied() else {
        return Ok(None);
    };
    if let Some(task) = checks.listening_as {
        sim.hear_commits(node, &actor, task, checks)?;
    }
    if at == StallAt::RunOpen {
        let open = checks.relay();
        sim.send(node, &actor, &open, checks)?;
        sim.drive(checks, |_| true, |world| run_open_on(world, &actor) == Some(node))?;
    }
    sim.apply(Step::Pause(node), checks)?;
    sim.pass(LEASE_PASSED_MS, &others, checks)?;
    let write = checks.write();
    sim.send(asker, &actor, &write, checks)?;
    settle(sim, &others, checks, |checks| checks.answering(&actor) > epoch)?;
    sim.apply(Step::Resume(node), checks)?;
    let before = checks.stale.len();
    let late = match at {
        StallAt::RunOpen => {
            settle(sim, &up, checks, |checks| checks.stale.len() > before)?;
            None
        }
        StallAt::NothingOpen | StallAt::NothingOpenThenRead => {
            let late = if at == StallAt::NothingOpen {
                checks.relay()
            } else {
                request("read", checks.id())
            };
            let late_id = request_id(&late);
            sim.send(node, &actor, &late, checks)?;
            settle(sim, &[node], checks, |checks| {
                late_id.is_some_and(|id| checks.ended.contains(&id))
            })?;
            late_id
        }
    };
    Ok(Some(Replaced {
        node,
        actor,
        epoch,
        late,
    }))
}

/// Code on this node asks this actor, wherever it is held, through the transaction, and waits to hear how
/// that ended. Its answer is its go-ahead. The actor is quiet meanwhile.
pub fn ask_from_a_node<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
    node: u64,
    actor: &str,
    task: u64,
) -> Result<bool, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    let quiet = std::mem::replace(&mut checks.quiet, true);
    let asked = sim.send(node, actor, &request("add", task), checks);
    let up = up_nodes(&sim.world());
    let settled = asked.and_then(|()| settle(sim, &up, checks, |checks| checks.ended.contains(&task)));
    checks.quiet = quiet;
    settled?;
    Ok(checks.answered.contains(&task))
}

/// A new actor with a write answered, and the nodes that could take it from its holder.
#[derive(Clone, Debug)]
pub struct Held {
    pub actor: String,
    pub node: u64,
    pub epoch: u64,
    pub others: Vec<u64>,
}

/// A new actor for a round to work on, if this many other nodes are up to take it from its holder.
pub fn a_held_actor<M>(sim: &mut Sim<M>, checks: &mut Stale, others_wanted: usize) -> Result<Option<Held>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    let Some((actor, node, up)) = take_a_new_actor(sim, checks)? else {
        return Ok(None);
    };
    let others: Vec<u64> = up.into_iter().filter(|other| *other != node).collect();
    let epoch = sim.world().owner_epoch(&actor);
    Ok(epoch.filter(|_| others.len() >= others_wanted).map(|epoch| Held {
        actor,
        node,
        epoch,
        others,
    }))
}

/// The holder stalls, and the others' clocks go past its lease. Its work stays where it stands, so what
/// it has on its way to the bucket stays on its way.
pub fn stall<M>(sim: &mut Sim<M>, checks: &mut Stale, held: &Held) -> Result<(), Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    sim.apply(Step::Pause(held.node), checks)?;
    sim.pass(LEASE_PASSED_MS, &held.others, checks)
}

/// This node is asked for the actor and claims it, and goes no further: what it would ask of the actor's
/// files stays with it. Says whether the claim landed, so that the node's listing is still to come.
pub fn claim_short_of_the_listing<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
    claimant: u64,
    held: &Held,
    body: &[u8],
) -> Result<bool, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    sim.send(claimant, &held.actor, body, checks)?;
    sim.drive_holding(checks, only_short_of_its_files(claimant))?;
    let epoch = sim.world().owner_epoch(&held.actor);
    Ok(epoch.is_some_and(|epoch| epoch > held.epoch) && sim.listing_on_its_way(claimant).is_some())
}

/// What the next holder does about the files a replaced holder is still storing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// With no failure at all, it lists them once it has claimed, and serves.
    Serves,
    /// It claims and dies before it lists anything, and the node after it lists them and serves.
    FailsFirst,
}

/// A replaced holder's write that lands after the next holder's claim and before its listing.
#[derive(Clone, Debug)]
pub struct LateWrite {
    pub actor: String,
    pub late: u64,
    /// The node now serving, and a write it answered.
    pub serving: u64,
    pub answered: u64,
}

/// The holder stalls past its lease and the next node claims the actor. The holder wakes, takes one more
/// write, stores it, and is fenced. Then the next holder, or the one after it, lists what is there and
/// serves. Returns that write, if it came to all of that.
pub fn a_late_write<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
    next: Next,
    body: impl FnOnce(u64, &str) -> Vec<u8>,
) -> Result<Option<LateWrite>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    let others_wanted = if next == Next::Serves { 1 } else { 2 };
    let Some(held) = a_held_actor(sim, checks, others_wanted)? else {
        return Ok(None);
    };
    stall(sim, checks, &held)?;
    let claimant = held.others[0];
    let claiming = checks.id();
    if !claim_short_of_the_listing(sim, checks, claimant, &held, &request("add", claiming))? {
        return Ok(None);
    }
    sim.apply(Step::Resume(held.node), checks)?;
    let late = checks.id();
    sim.send(held.node, &held.actor, &body(late, &held.actor), checks)?;
    sim.drive_holding(checks, only(held.node))?;
    // Its caller hears only after the ownership check, and that begins only once the file is stored.
    if !checks.told_unknown.contains(&late) {
        return Ok(None);
    }
    let (serving, answered) = match next {
        Next::Serves => (claimant, claiming),
        Next::FailsFirst => {
            let after = held.others[1];
            sim.apply(Step::Crash(claimant), checks)?;
            sim.pass(LEASE_PASSED_MS, &[after], checks)?;
            let answered = checks.id();
            sim.send(after, &held.actor, &request("add", answered), checks)?;
            (after, answered)
        }
    };
    settle(sim, &[serving], checks, |checks| checks.answered.contains(&answered))?;
    Ok(checks.answered.contains(&answered).then_some(LateWrite {
        actor: held.actor,
        late,
        serving,
        answered,
    }))
}

/// A case for each way a late write can come back, with the seed's schedule between tries, which brings
/// back what a case left down. Says whether both got as far as testing what they came for.
pub fn in_both_cases<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
    mut case: impl FnMut(&mut Sim<M>, &mut Stale, Next) -> RoundResult,
) -> RoundResult
where
    M: ActorMachine + Default + Send + 'static,
{
    for next in [Next::Serves, Next::FailsFirst] {
        let mut tested = false;
        for _ in 0..ATTEMPTS {
            let ended = case(sim, checks, next)?;
            wait_between_tries(sim, checks)?;
            match ended {
                Ok(true) => {
                    tested = true;
                    break;
                }
                Ok(false) => {}
                found @ Err(_) => return Ok(found),
            }
        }
        if !tested {
            return Ok(Ok(false));
        }
    }
    Ok(Ok(true))
}

/// This node's listing reaches the bucket, a page at a time, leaving out what `leave_out` picks of what
/// landed since it began, as a listing that passed its place first would. Says whether it left any out.
pub fn list_leaving_out<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
    node: u64,
    leave_out: impl Fn(&[String]) -> Vec<String>,
) -> Result<bool, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    let mut left_out = false;
    for _ in 0..LISTING_PAGES {
        sim.drive_holding(checks, only_short_of_its_files(node))?;
        let Some((listing, landed_since)) = sim.listing_on_its_way(node) else {
            return Ok(left_out);
        };
        let hidden = leave_out(&landed_since);
        left_out |= !hidden.is_empty();
        sim.apply(Step::ApplyHiding(listing, hidden), checks)?;
    }
    Ok(left_out)
}

/// The holder dies, and the seed's schedule brings the actor back somewhere. Returns what that restore
/// holds, if one came.
pub fn restore_again<M>(
    sim: &mut Sim<M>,
    checks: &mut Stale,
    actor: &str,
    holder: u64,
) -> Result<Option<Vec<u64>>, Failure>
where
    M: ActorMachine + Default + Send + 'static,
{
    if is_up(&sim.world(), holder) {
        sim.apply(Step::Crash(holder), checks)?;
    }
    checks.restored_rows.remove(actor);
    let quiet = std::mem::replace(&mut checks.quiet, false);
    checks.ask(Some(actor.to_owned()));
    let restored = run_until(sim, checks, |checks, _| checks.restored_rows.contains_key(actor));
    checks.ask(None);
    checks.quiet = quiet;
    restored?;
    Ok(checks.restored_rows.get(actor).cloned())
}

/// What a round made of itself: whether it got as far as testing what it came for, or what it found.
pub type RoundResult = Result<Result<bool, String>, Failure>;

/// A run of rounds with the seed's schedule between them, faults and all, each round with a new actor and
/// nothing else asked of the cluster, until one has tested what it came for and the run has been through
/// the seed's condition.
pub fn in_rounds<M>(
    seed: u64,
    steps: usize,
    nothing_tested: &str,
    mut round: impl FnMut(&mut Sim<M>, &mut Stale) -> RoundResult,
) -> Ending
where
    M: ActorMachine + Default + Send + 'static,
{
    let condition = Condition::of_seed(seed);
    let mut checks = Stale::default();
    let mut sim = start::<M>(seed, condition, condition.options(steps));
    let mut tested = false;
    let mut found = Ok(());
    let mut failure = None;
    for _ in 0..ROUNDS {
        if let Err(stopped) = soak(&mut sim, condition, &mut checks) {
            failure = Some(stopped);
            break;
        }
        checks.quiet = true;
        let ended = round(&mut sim, &mut checks);
        checks.quiet = false;
        match ended {
            Ok(Ok(got_there)) => tested |= got_there,
            Ok(Err(why)) => {
                found = Err(why);
                break;
            }
            Err(stopped) => {
                failure = Some(stopped);
                break;
            }
        }
        if tested && condition.met(&sim.world()).is_ok() {
            break;
        }
    }
    let fact = found.and_then(|()| {
        if tested {
            Ok(())
        } else {
            Err(format!("{nothing_tested}: nothing tested"))
        }
    });
    verdict(&sim, condition, failure, fact)
}
