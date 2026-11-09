//! What the heavy-load scenarios share: clients keep asking through the seed's faults, on the real machine, and
//! [`Promises`] holds what they were told against every view of every log, on every transition inside each node.
//! A look runs a few seeds, and fails if they asked too little of the system to count, as a load that decays
//! would (`enough`, as in the platform's `load.rs`).
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use crate::Ending;
use crate::workload::folded;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Name, Time, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MoveReply, MoveRequest};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_sim::clients::{Asks, Clients, Shape};
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, World};
use temper_step::Planned;

/// A look runs at least this many seeds, and goes on to the most for as long as it has not seen enough.
const LEAST_SEEDS: u64 = 1;
const MOST_SEEDS: u64 = 3;

/// One seed's run, from the first ask to the last look at what it left.
pub struct RunShape {
    pub options: Options,
    pub clients: Shape,
    /// How many of a run's asks are made once more when its faults have ended, spread across them.
    pub asks_again: usize,
}

/// What a look showed, over its seeds. The checks hold what must be true. These say it was tried.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    pub runs: u64,
    /// Asks a caller heard an answer to while the faults were on.
    pub answered: u64,
    /// Those answered on a repeat, some attempt before it having been lost.
    pub answered_on_a_repeat: u64,
    /// Attempts lost or told they failed.
    pub attempts_lost: u64,
    /// Distinct commits a caller holds a receipt for, by the end.
    pub receipts: u64,
    /// Repeats answered with a first receipt, by the end.
    pub repeats_replayed: u64,
    /// Restores that had a receipt to hold, and held it.
    pub restores_checked: u64,
    /// Nodes that died in their own recovery.
    pub killed_in_recovery: u64,
    /// How often any fault did harm, and how much of it was to a node in its own recovery.
    pub harm: u64,
    pub harm_in_recovery: u64,
    /// Arming and fire pairs read in some log.
    pub fires: u64,
    /// Times a node stopped of its own accord, as a lease it could not renew makes it.
    pub stops: u64,
    /// The lease its seeds drew.
    pub lease_ms: u64,
    pub transitions: u64,
    pub elapsed_ms: u64,
}
impl Shown {
    fn add(&mut self, other: Self) {
        self.runs += other.runs;
        self.answered += other.answered;
        self.answered_on_a_repeat += other.answered_on_a_repeat;
        self.attempts_lost += other.attempts_lost;
        self.receipts += other.receipts;
        self.repeats_replayed += other.repeats_replayed;
        self.restores_checked += other.restores_checked;
        self.killed_in_recovery += other.killed_in_recovery;
        self.harm += other.harm;
        self.harm_in_recovery += other.harm_in_recovery;
        self.fires += other.fires;
        self.stops += other.stops;
        self.lease_ms += other.lease_ms;
        self.transitions += other.transitions;
        self.elapsed_ms += other.elapsed_ms;
    }
}

/// What one node's committed log of one actor holds, as a [`ViewRule`] reads it, and the epoch that last changed it.
#[derive(Debug)]
pub struct View<'a> {
    pub actor: &'a str,
    pub epoch: u64,
    pub commits: &'a [CommitRecord],
}

/// What a scenario holds of each view, besides what [`Promises`] does.
pub trait ViewRule {
    fn view(&mut self, _view: &View<'_>) -> Result<(), String> {
        Ok(())
    }
}
impl ViewRule for () {}

/// What a caller has been told of one commit.
#[derive(Clone, Debug)]
struct Told {
    key: String,
    /// The latest epoch whose holder let an answer of this key go, as of when it was heard. Every holder after
    /// that one owes it.
    epoch: u64,
}

/// What callers were told, held against what every node's log holds.
#[derive(Debug, Default)]
pub struct Promises<R> {
    pub rule: R,
    /// By actor and position.
    told: BTreeMap<String, BTreeMap<u64, Told>>,
    /// The position each key's first receipt named, by actor and key.
    first: BTreeMap<(String, String), u64>,
    /// Keys a caller heard were applied, not replayed.
    applied: BTreeSet<(String, String)>,
    /// The latest epoch a holder let this request's outcome go under, by actor and body.
    let_go: BTreeMap<(String, Vec<u8>), u64>,
    /// Views to read, by node and actor, with the epoch of the run or restore that changed them.
    unread: BTreeMap<(u64, String), u64>,
    /// Each arming that fired in some log, by actor, position and timer.
    fires: BTreeSet<(String, u64, String)>,
    repeats_replayed: u64,
    restores_checked: u64,
    stops: u64,
    /// The run ends when time gets here.
    until_ms: Option<u64>,
}

impl<R: Default> Promises<R> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl<R> Promises<R> {
    /// The run goes on with nothing else to wait for, until simulated time gets here.
    pub const fn run_until(&mut self, ms: u64) {
        self.until_ms = Some(ms);
    }

    /// The run no longer ends for the time.
    pub const fn run_on(&mut self) {
        self.until_ms = None;
    }

    fn answered(&mut self, actor: &str, body: &[u8], reply: &[u8], world: &World<'_>) -> Result<(), String> {
        let Ok(asked) = MoveRequest::from_bytes(body) else {
            return Ok(());
        };
        let (reply, decided_on) =
            MoveReply::reflecting(reply).map_err(|why| format!("{actor}'s reply does not read: {why:?}"))?;
        let at = (actor.to_owned(), asked.key.clone());
        let position = match (reply.clone(), self.first.get(&at)) {
            // An attempt that ran before its first receipt's commit may be heard after it, and it knew no better. One
            // that read a log holding that commit must have been told of it.
            (MoveReply::Refused { reason }, Some(first)) if decided_on.is_some_and(|read| read >= *first) => {
                return Err(format!(
                    "{:?} on {actor} has its receipt at {first}, and a repeat decided on a log as far as {decided_on:?} was refused: {reason:?}",
                    asked.key
                ));
            }
            (MoveReply::Refused { .. }, _) => return Ok(()),
            (MoveReply::Applied { position } | MoveReply::Replayed { position }, _) => position,
        };
        if let Some(first) = self.first.get(&at)
            && *first != position
        {
            return Err(format!(
                "{:?} on {actor} has its first receipt at {first}, and a repeat of it was told {position}",
                asked.key
            ));
        }
        if matches!(reply, MoveReply::Applied { .. }) && !self.applied.insert(at.clone()) {
            return Err(format!(
                "{:?} on {actor} was told it applied, at {position}, a second time",
                asked.key
            ));
        }
        self.repeats_replayed += u64::from(matches!(reply, MoveReply::Replayed { .. }));
        let released = self.let_go.get(&(actor.to_owned(), body.to_vec()));
        let epoch = released.copied().or_else(|| world.owner_epoch(actor)).unwrap_or(0);
        let told = self.told.entry(actor.to_owned()).or_default();
        if let Some(other) = told.get(&position)
            && other.key != asked.key
        {
            return Err(format!(
                "{actor} told {:?} and {:?} they were both at {position}",
                other.key, asked.key
            ));
        }
        told.entry(position)
            .and_modify(|one| one.epoch = one.epoch.max(epoch))
            .or_insert(Told {
                key: asked.key.clone(),
                epoch,
            });
        self.first.insert(at, position);
        Ok(())
    }

    /// Every receipt its epoch owes is in what this restore gave, under the key it was told to.
    fn restored(&mut self, node: u64, actor: &str, epoch: u64, rows: &[temper_kernel::Row]) -> Result<(), String> {
        let owed = self.told.get(actor).into_iter().flatten();
        let owed = owed.filter(|(_, told)| told.epoch < epoch);
        let log_at = rows.partition_point(|(key, _)| key.as_slice() < LOG_PREFIX);
        let first = rows.get(log_at).and_then(|(_, row)| CommitRecord::from_row(row).ok());
        let first = first.map_or(0, |commit| commit.position);
        let owed = owed.filter(|(position, _)| **position >= first);
        let mut any = false;
        for (position, told) in owed {
            any = true;
            let row = rows.binary_search_by(|(key, _)| key.as_slice().cmp(log_key(*position).as_slice()));
            let held = row.ok().and_then(|at| CommitRecord::from_row(&rows[at].1).ok());
            let held_key = held.as_ref().map(|commit| &commit.key);
            if held_key != Some(&CommitKey::Caller(told.key.clone())) {
                return Err(format!(
                    "{actor} restored on node {node} at epoch {epoch}: {:?} was answered at position {position} under epoch {}, and the restore holds {held_key:?} there",
                    told.key, told.epoch
                ));
            }
        }
        self.restores_checked += u64::from(any);
        Ok(())
    }
}

impl<R: ViewRule> Promises<R> {
    /// Each row is a commit in its place, no key is in it twice, each receipt its epoch owes is in it, and each
    /// arming fired once at most, once it was due.
    fn read(&mut self, node: &NodeView<'_>, actor: &str, epoch: u64) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        let here = format!("{actor} on node {} at epoch {epoch}", node.id());
        let mut commits = Vec::with_capacity(rows.len());
        let mut keys = BTreeSet::new();
        let mut armed: BTreeMap<u64, Vec<(Name, Time)>> = BTreeMap::new();
        let mut fired = BTreeSet::new();
        for (at, (key, row)) in rows.iter().enumerate() {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{here}: a row of its log does not read: {why:?}"))?;
            let first = commits
                .first()
                .map_or(commit.position, |first: &CommitRecord| first.position);
            let in_place = u64::try_from(at).is_ok_and(|at| first + at == commit.position);
            if !in_place || *key != log_key(commit.position) {
                return Err(format!("{here}: row {at} holds position {}", commit.position));
            }
            if matches!(commit.key, CommitKey::Caller(_)) && !keys.insert(commit.key.clone()) {
                return Err(format!(
                    "{here}: {:?} is in its log twice, the second time at {}",
                    commit.key, commit.position
                ));
            }
            if commit.cause == CommitCause::Move(Cause::TimerFire) {
                fires_once(&here, &commit, &armed, &mut fired)?;
                if let (Some(armed_at), Some(timer)) = (commit.caused_by(), &commit.fired) {
                    self.fires
                        .insert((actor.to_owned(), armed_at, timer.as_str().to_owned()));
                }
            }
            for follow_on in &commit.follow_ons {
                if let Planned::ArmTimer {
                    timer,
                    at: Value::Time(due),
                    ..
                } = follow_on
                {
                    let armings = armed.entry(commit.position).or_default();
                    armings.push((timer.clone(), due.clone()));
                }
            }
            commits.push(commit);
        }
        let first = commits.first().map_or(0, |first| first.position);
        for (position, told) in self.told.get(actor).into_iter().flatten() {
            if told.epoch > epoch || *position < first {
                continue;
            }
            let held = usize::try_from(position - first).ok().and_then(|at| commits.get(at));
            let held_key = held.map(|commit| &commit.key);
            if held_key != Some(&CommitKey::Caller(told.key.clone())) {
                return Err(format!(
                    "{here}: {:?} was answered at position {position} under epoch {}, and this log holds {held_key:?} there",
                    told.key, told.epoch
                ));
            }
        }
        self.rule.view(&View {
            actor,
            epoch,
            commits: &commits,
        })?;
        Ok(true)
    }
}

/// This fire names an arming its log holds, was due, and that arming has not fired before in this log.
fn fires_once(
    here: &str,
    commit: &CommitRecord,
    armed: &BTreeMap<u64, Vec<(Name, Time)>>,
    fired: &mut BTreeSet<(u64, Name)>,
) -> Result<(), String> {
    let at = commit.position;
    let (Some(armed_at), Some(timer)) = (commit.caused_by(), &commit.fired) else {
        return Err(format!("{here}: the fire at {at} names no arming it spent"));
    };
    let armings = armed.get(&armed_at).into_iter().flatten();
    let Some((_, due)) = armings.into_iter().find(|(armed, _)| armed == timer) else {
        return Err(format!(
            "{here}: the fire at {at} names the arming at {armed_at}, which armed no {}",
            timer.as_str()
        ));
    };
    if commit.commit_time < *due {
        return Err(format!(
            "{here}: the fire at {at} committed at {:?}, before its arming's due time {due:?}",
            commit.commit_time
        ));
    }
    if !fired.insert((armed_at, timer.clone())) {
        return Err(format!(
            "{here}: the arming of {} at {armed_at} fired again at {at}",
            timer.as_str()
        ));
    }
    Ok(())
}

impl<R: ViewRule + Debug> Scenario for Promises<R> {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, epoch, .. } => {
                self.unread.insert((*node, actor.clone()), *epoch);
            }
            Event::Restored {
                node,
                actor,
                epoch,
                rows,
            } => {
                self.restored(*node, actor, *epoch, rows)?;
                self.unread.insert((*node, actor.clone()), *epoch);
            }
            Event::Released {
                actor,
                epoch,
                requests,
                found_own: true,
                ..
            } => {
                for request in requests {
                    let latest = self.let_go.entry((actor.clone(), request.clone())).or_default();
                    *latest = (*latest).max(*epoch);
                }
            }
            Event::Answered { actor, body, reply, .. } => self.answered(actor, body, reply, world)?,
            Event::Stopped { .. } => self.stops += 1,
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if self.unread.is_empty() {
            return Ok(());
        }
        let here = (node.id(), String::new());
        let of_this_node = self
            .unread
            .range(here..)
            .take_while(|((on, _), _)| *on == node.id())
            .map(|((_, actor), epoch)| (actor.clone(), *epoch));
        let of_this_node: Vec<(String, u64)> = of_this_node.collect();
        for (actor, epoch) in of_this_node {
            // A node that no longer serves it has no view of it, until a restore makes one and says so.
            if !node.ready(&actor) || self.read(node, &actor, epoch)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.until_ms.is_some_and(|until| world.elapsed_ms() >= until)
    }
}

/// How a run under these clients came to an end, for the look around it.
fn failed<M: MakesMachine>(sim: &Sim<M>, failure: &Failure) -> Ending {
    Ending::failed(
        sim.trace_hash(),
        format!(
            "seed {}, transition {}: {}",
            failure.seed, failure.transition, failure.message
        ),
    )
}

/// What a run's faults did, read from the harness.
fn what_the_faults_did<M: MakesMachine>(sim: &Sim<M>, shown: &mut Shown) {
    let landed = sim.landed();
    shown.killed_in_recovery = sim.killed_in_own_recovery() as u64;
    shown.harm = landed.values().map(|one| one.times).sum();
    shown.harm_in_recovery = landed.values().map(|one| one.in_recovery).sum();
    shown.transitions = sim.world().transition() as u64;
    shown.elapsed_ms = sim.world().elapsed_ms();
}

/// What a scenario looks at last, with the clients settled.
type LastLook<M, A, R> = fn(u64, &mut Sim<M>, &mut Clients<A, Promises<R>>) -> Result<(), Failure>;

/// One seed: clients ask under its faults for as long as its steps last, the faults end, every ask is made once more
/// through the real path, and each must be answered. Then whatever a scenario looks at last.
fn one_seed<M, A, R>(
    seed: u64,
    run: RunShape,
    asks: A,
    last_look: LastLook<M, A, R>,
    total: &mut Shown,
) -> Result<String, Ending>
where
    M: MakesMachine,
    A: Asks + Debug,
    R: ViewRule + Debug + Default,
{
    let run_again = run.asks_again;
    let mut clients = Clients::new(run.clients, asks, Promises::<R>::new());
    let mut sim = Sim::<M>::start(seed, run.options, &mut clients).map_err(|failure| failed_at_boot(seed, &failure))?;
    sim.run(&mut clients).map_err(|failure| failed(&sim, &failure))?;
    let mut shown = Shown {
        runs: 1,
        answered: clients.tally().answered,
        answered_on_a_repeat: clients.tally().answered_on_a_repeat,
        attempts_lost: clients.tally().lost + clients.tally().never_ran + clients.tally().failed,
        ..Shown::default()
    };
    what_the_faults_did(&sim, &mut shown);

    sim.faults_end();
    let asked = clients.asked();
    let stride = (asked.len() / run_again.max(1)).max(1);
    let again: Vec<_> = asked.iter().step_by(stride).cloned().collect();
    clients.ask_again(again);
    clients.finish();
    sim.run(&mut clients).map_err(|failure| failed(&sim, &failure))?;
    if !clients.settled() {
        return Err(Ending::failed(
            sim.trace_hash(),
            format!(
                "seed {seed}: the faults ended, every ask was made again, and by step {} callers still wait: {:?}, {:?}",
                sim.world().transition(),
                clients.waiting(),
                clients.tally()
            ),
        ));
    }
    last_look(seed, &mut sim, &mut clients).map_err(|failure| failed(&sim, &failure))?;
    shown.receipts = clients.checks.first.len() as u64;
    shown.repeats_replayed = clients.checks.repeats_replayed;
    shown.restores_checked = clients.checks.restores_checked;
    shown.fires = clients.checks.fires.len() as u64;
    shown.stops = clients.checks.stops;
    shown.lease_ms = sim.lease_ms();
    total.add(shown);
    Ok(sim.trace_hash())
}

fn failed_at_boot(seed: u64, failure: &Failure) -> Ending {
    Ending::failed(
        failure.trace.clone(),
        format!("seed {seed} did not boot: {}", failure.message),
    )
}

/// Seeds from this one under this load, until they have shown what this scenario looks for.
pub fn look<M, A, R>(
    seed: u64,
    run: fn() -> (RunShape, A),
    last_look: LastLook<M, A, R>,
    enough: fn(&Shown) -> Result<(), String>,
) -> Ending
where
    M: MakesMachine,
    A: Asks + Debug,
    R: ViewRule + Debug + Default,
{
    let mut shown = Shown::default();
    let mut hashes = vec![];
    for one in seed..seed.saturating_add(MOST_SEEDS) {
        let (shape, asks) = run();
        match one_seed::<M, A, R>(one, shape, asks, last_look, &mut shown) {
            Ok(hash) => hashes.push(hash),
            Err(mut failed) => {
                hashes.push(failed.trace);
                failed.trace = folded(&hashes);
                return failed;
            }
        }
        if one.saturating_sub(seed) + 1 >= LEAST_SEEDS && enough(&shown).is_ok() {
            break;
        }
    }
    let trace = folded(&hashes);
    match enough(&shown) {
        Ok(()) => Ending::passed(trace),
        Err(said) => Ending::failed(
            trace,
            format!("over {} seeds under faults {said}: {shown:?}", hashes.len()),
        ),
    }
}

/// A floor on what one count must reach per run of a look.
pub fn floor(what: &str, count: u64, runs: u64, per_run: u64) -> Result<(), String> {
    if count >= per_run.saturating_mul(runs) {
        Ok(())
    } else {
        Err(format!(
            "{what} {count} times over {runs} runs, under its floor of {per_run} a run"
        ))
    }
}
