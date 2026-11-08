//! What the wake scenarios share: a timer on an unloaded actor, with the scan that finds it due placed
//! exactly, so that nothing else has woken the actor first and what the wake meets is what the script
//! set up. The entry's minute is where a scan starts to see it, so a script comes up to that minute with
//! every node's timers running and then takes no timer step until its scan has done its work.
use crate::sample::Sample;
use std::collections::{BTreeMap, BTreeSet};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, Step, World};

pub const ACTOR: &str = "woken";
pub const IDLE_MS: u64 = 5_000;
/// Long past the actor's unloading, and long past what a script does before its scan.
const DUE_IN_MS: u64 = 5 * 60_000;
const MINUTE_MS: u64 = 60_000;
/// Long past the scan, through later scans and their backoff.
pub const WATCHED_MS: u64 = 45 * 60_000;

/// `Sample`, which keeps only that a timer ran, and a row that counts how often each one has. The count
/// joins the run's transaction, so it says how many runs the actor's history holds.
#[derive(Debug, Default)]
pub struct Counting(Sample);
impl ActorMachine for Counting {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.0.handle(request, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)?;
        let key = format!("applied/{}", timer.name);
        let count = txn.get(key.as_bytes())?.map_or(0, |value| count_of(&value));
        txn.put(key.as_bytes(), &(count + 1).to_be_bytes())
    }
}
fn count_of(value: &[u8]) -> u64 {
    value.try_into().map_or(0, u64::from_be_bytes)
}

/// What a script can see of a wake and of what it woke.
#[derive(Default)]
pub struct Watch {
    pub answered: bool,
    pub unloaded_from: BTreeSet<u64>,
    /// From each node to each other, in the order they left.
    pub wakes: Vec<(u64, u64)>,
    pub connections_asked: Vec<(u64, u64)>,
    /// The nodes that restored the actor, in order.
    pub restored_on: Vec<u64>,
    pub fired_on: BTreeSet<u64>,
    pub stopped: BTreeSet<u64>,
    /// When each timer's first run showed, on a [`Counting`] actor.
    pub first_applied_ms: BTreeMap<String, u64>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, .. } if actor == ACTOR => self.answered = true,
            Event::Unloaded { node, actor } if actor == ACTOR => {
                self.unloaded_from.insert(*node);
            }
            Event::WakeSent { from, to, actor, .. } if actor == ACTOR => self.wakes.push((*from, *to)),
            Event::ConnectionAsked { from, to } => self.connections_asked.push((*from, *to)),
            Event::Restored { node, actor, .. } if actor == ACTOR => self.restored_on.push(*node),
            Event::Stopped { node, .. } => {
                self.stopped.insert(*node);
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if node.rows(ACTOR, b"fired/t")?.is_some_and(|rows| !rows.is_empty()) {
            self.fired_on.insert(node.id());
        }
        Ok(())
    }
    /// However many copies of a wake arrive, no holder's history may hold a timer's run twice.
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for node in world.nodes() {
            for (key, value) in node.rows(ACTOR, b"applied/")?.unwrap_or_default() {
                let timer = String::from_utf8_lossy(&key).trim_start_matches("applied/").to_owned();
                let count = count_of(&value);
                if count > 1 {
                    return Err(format!("node {} holds {count} runs of timer {timer}", node.id()));
                }
                self.first_applied_ms.entry(timer).or_insert_with(|| world.wall_ms());
            }
        }
        Ok(())
    }
}
impl Watch {
    /// A wake left `from` for `to`, as a frame or by asking for a connection to send it on.
    pub fn reached_for(&self, from: u64, to: u64) -> bool {
        self.wakes.contains(&(from, to)) || self.connections_asked.contains(&(from, to))
    }
}

/// The actor's first request sets its timer on this node, which claims it. Returns the minute a scan
/// starts to see the timer's entry.
pub fn timer_set_on<M: ActorMachine + Default + Send + 'static>(
    owner: u64,
    seed: u64,
    checks: &mut Watch,
) -> Result<(Sim<M>, u64), Failure> {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut sim = Sim::<M>::start(seed, options, checks)?;
    let due = sim.world().wall_ms() + DUE_IN_MS;
    sim.send(owner, ACTOR, format!("timer t {DUE_IN_MS} 8 0").as_bytes(), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok((sim, due / MINUTE_MS * MINUTE_MS))
}

/// This node sends the actor a request, which leaves it with a route to the actor's holder and a
/// connection to it.
pub fn knows_the_way<M: ActorMachine + Default + Send + 'static>(
    sim: &mut Sim<M>,
    node: u64,
    checks: &mut Watch,
) -> Result<(), Failure> {
    sim.send(node, ACTOR, b"read", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(())
}

/// Time passes on these nodes until the actor's entry is one millisecond from due.
pub fn up_to_the_minute<M: ActorMachine + Default + Send + 'static>(
    sim: &mut Sim<M>,
    minute: u64,
    nodes: &[u64],
    checks: &mut Watch,
) -> Result<(), Failure> {
    let now = sim.world().wall_ms();
    sim.pass(minute.saturating_sub(1).saturating_sub(now), nodes, checks)
}

/// The minute comes and this node scans, before any node's timer can.
pub fn scan_at_the_minute<M: ActorMachine + Default + Send + 'static>(
    sim: &mut Sim<M>,
    node: u64,
    checks: &mut Watch,
) -> Result<(), Failure> {
    sim.apply(Step::Advance(1), checks)?;
    sim.apply(Step::Scan(node), checks)
}

/// Everything moves along but the frames on their way, so a wake a scan sent is still out.
pub fn frames_held_back<M: ActorMachine + Default + Send + 'static>(
    sim: &mut Sim<M>,
    checks: &mut Watch,
) -> Result<(), Failure> {
    sim.drive(checks, |step| !matches!(step, Step::NetCarry(_)), |_| false)?;
    Ok(())
}
