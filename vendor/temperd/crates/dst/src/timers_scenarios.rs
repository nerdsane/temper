//! Schedules and storms for durable timers, on the real engine with real SQLite on the
//! simulated disk.
use super::exec::{ExecTuning, HookMode, JobKind, Op};
use super::messaging::MessagingTuning;
use super::scenarios::{
    Swarm, TimerKind, WakeKind, block_steps, damage_steps, disk_error_steps, executor_steps,
    hiding_steps, messaging_tuning_for, node_steps, revive_steps, skew_steps, timer_steps,
    tuning_for,
};
use super::{Cluster, IoId, Operation, Schedule, Step, Tuning, stream_seed};
use temperd_execution::core::Stage;

type Result<T = ()> = std::result::Result<T, String>;

const SETTLE_STEPS: usize = 200_000;
/// A step of time small enough that leases renew on the way.
const TICK_MS: u64 = 1_000;
pub const MINUTE_MS: u64 = 60_000;

/// Boot these nodes with an engine and a scanner, with bucket requests all answered.
pub fn start(c: &mut Cluster, nodes: &[u64]) -> Result {
    start_with(c, nodes, ExecTuning::default())
}
pub fn start_with(c: &mut Cluster, nodes: &[u64], tuning: ExecTuning) -> Result {
    c.step(Step::UseEngine(ExecTuning {
        scanner: true,
        ..tuning
    }))?;
    for node in nodes {
        c.step(Step::Boot(*node))?;
        settle(c)?;
    }
    Ok(())
}

/// Boot these nodes with an engine, a scanner and a router, so that wakes find their own way.
pub fn start_routed(c: &mut Cluster, nodes: &[u64], tuning: ExecTuning) -> Result {
    c.step(Step::UseRouter(Some(MessagingTuning::default())))?;
    start_with(c, nodes, tuning)
}

/// Every step that moves work along on the nodes that are up. Only nodes with a router have a network.
fn moving_steps(c: &Cluster) -> Vec<Step> {
    let mut steps = c.io_steps();
    steps.extend(c.net_steps());
    for node in c.nodes.keys().copied().collect::<Vec<_>>() {
        steps.extend(c.executor_steps(node));
    }
    steps.extend(c.net_steps());
    steps
}
fn admits(c: &Cluster, node: u64) -> bool {
    c.engine(node).is_some_and(|e| e.execution().admitting())
}
/// A stopped or missing node comes back, as an operator would see to. A storm that leaves stopped nodes
/// up has no operator for one: nothing in the runtime ends its process, its connections stay open and a
/// wake can still reach it. Some node has to be left to run things, though.
fn sparing_stopped_nodes(c: &Cluster, leave_stopped: bool, mut steps: Vec<Step>) -> Vec<Step> {
    if leave_stopped && c.nodes.keys().any(|n| !c.paused(*n) && admits(c, *n)) {
        steps.retain(
            |step| !matches!(step, Step::Crash(n) | Step::PowerLoss(n, _) if c.stopped(*n)),
        );
    }
    steps
}
/// The wake goes to the node holding the actor, or to a node that can load it.
fn route_wake(c: &Cluster) -> Option<Step> {
    let (actor, entry) = c.wakes.first()?.clone();
    let holders: Vec<u64> = c
        .nodes
        .keys()
        .copied()
        .filter(|n| c.activation(*n, &actor).is_some() && !c.paused(*n) && admits(c, *n))
        .collect();
    // Ownership named a node for this actor, so that is where the wake goes.
    let named = c
        .wake_routes
        .get(&actor)
        .copied()
        .filter(|n| c.booted(*n) && !c.paused(*n) && admits(c, *n));
    let node = holders.first().copied().or(named).or_else(|| {
        c.nodes
            .keys()
            .copied()
            .find(|n| !c.paused(*n) && admits(c, *n))
    });
    Some(match node {
        Some(node) => Step::DeliverWake { node, actor, entry },
        None => Step::LoseWake { actor, entry },
    })
}
/// Run everything that can run without time moving, oldest first.
pub fn settle(c: &mut Cluster) -> Result {
    settle_with(c, |_, _| true)
}
/// As `settle`, leaving out what `allowed` refuses.
pub fn settle_with(c: &mut Cluster, allowed: impl Fn(&Cluster, &Step) -> bool) -> Result {
    for _ in 0..SETTLE_STEPS {
        let step = moving_steps(c)
            .into_iter()
            .find(|s| allowed(c, s))
            .or_else(|| route_wake(c).filter(|s| allowed(c, s)));
        let Some(step) = step else {
            return Ok(());
        };
        c.step(step)?;
    }
    Err("the cluster did not settle".into())
}
/// As `settle`, with a capture coming only when nothing else can run, so that one file holds many
/// commits as it does on a busy actor. The audit rebuilds each epoch at each file.
pub fn settle_batching(c: &mut Cluster) -> Result {
    for _ in 0..SETTLE_STEPS * 10 {
        let steps = moving_steps(c);
        let capture = |c: &Cluster, s: &Step| matches!(s, Step::Work(n, w) if c.job_kind(*n, *w) == Some(JobKind::Capture));
        let Some(step) = steps
            .iter()
            .find(|s| !capture(c, s))
            .or_else(|| steps.first())
            .cloned()
        else {
            return Ok(());
        };
        c.step(step)?;
    }
    Err("the cluster did not settle".into())
}
/// Time passes in small steps with every timer run, so that leases keep renewing.
pub fn pass(c: &mut Cluster, ms: u64) -> Result {
    pass_with(c, ms, |_, _| true)
}
/// As `pass`, leaving out what `allowed` refuses.
pub fn pass_with(
    c: &mut Cluster,
    ms: u64,
    allowed: impl Fn(&Cluster, &Step) -> bool + Copy,
) -> Result {
    let mut left = ms;
    while left > 0 {
        let by = left.min(TICK_MS);
        c.step(Step::Advance(by))?;
        left -= by;
        for node in c.nodes.keys().copied().collect::<Vec<_>>() {
            if !c.paused(node) {
                c.step(Step::Timer(node))?;
            }
        }
        settle_with(c, allowed)?;
    }
    Ok(())
}
/// Code on this node sends a message with this program, through its router.
pub fn send_routed(c: &mut Cluster, node: u64, actor: &str, id: u64, program: Vec<Op>) -> Result {
    c.step(Step::Send {
        node,
        actor: actor.to_owned(),
        id,
        program,
        limit_ms: None,
        wait_ms: None,
        has_caller: true,
        retry_ms: None,
    })
}
/// A message with this program reaches this node.
pub fn send(c: &mut Cluster, node: u64, actor: &str, id: u64, program: Vec<Op>) -> Result {
    c.step(Step::Receive {
        node,
        actor: actor.to_owned(),
        id,
        program,
        limit_ms: None,
    })
}
#[must_use]
pub fn set_timer(name: &str, deadline_ms: u64, retries: u32, setting: u64) -> Op {
    Op::SetTimer {
        name: name.to_owned(),
        deadline_ms,
        retries,
        setting,
        fail: 0,
        then: vec![],
    }
}
/// Every wake entry PUT out right now, on this node.
#[must_use]
pub fn entry_puts(c: &Cluster, node: u64) -> Vec<IoId> {
    c.operations()
        .filter(|(id, op, _)| {
            matches!(id, IoId::Timers(r) if r.process.node == node)
                && matches!(op, Operation::Put { key, .. } if !key.ends_with("scanner.json"))
        })
        .map(|(id, _, _)| id)
        .collect()
}
/// An entry's PUT on its way or its answer, which a schedule may want to hold back.
#[must_use]
pub fn is_entry_io(c: &Cluster, step: &Step) -> bool {
    let id = match step {
        Step::Apply(id) | Step::Deliver(id) => *id,
        _ => return false,
    };
    matches!(id, IoId::Timers(_))
        && c.operations().any(|(i, op, _)| {
            i == id && matches!(op, Operation::Put { key, .. } if !key.ends_with("scanner.json"))
        })
}
/// A library run's disk work, which a schedule may want to hold back.
#[must_use]
pub fn is_library_job(c: &Cluster, step: &Step) -> bool {
    matches!(step, Step::Work(n, work) if c.job_kind(*n, *work) == Some(JobKind::Library))
}
/// Every file upload still on its way never reaches the bucket.
pub fn drop_file_uploads(c: &mut Cluster) -> Result {
    let files: Vec<IoId> = c
        .operations()
        .filter(|(id, op, done)| {
            matches!(id, IoId::Storage(_)) && matches!(op, Operation::Put { .. }) && !done
        })
        .map(|(id, _, _)| id)
        .collect();
    for id in files {
        c.step(Step::Drop(id))?;
    }
    Ok(())
}
/// A file upload, or an ownership check, which a schedule may want to hold back.
#[must_use]
pub fn is_file_io(c: &Cluster, step: &Step) -> bool {
    let id = match step {
        Step::Apply(id) | Step::Deliver(id) => *id,
        _ => return false,
    };
    matches!(id, IoId::Storage(_))
        && c.operations()
            .any(|(i, op, _)| i == id && matches!(op, Operation::Put { .. }))
}
/// The ownership check of this node, on this actor.
#[must_use]
pub fn is_owner_read(c: &Cluster, step: &Step) -> bool {
    let id = match step {
        Step::Apply(id) | Step::Deliver(id) => *id,
        _ => return false,
    };
    matches!(id, IoId::Core(_))
        && c.operations().any(|(i, op, _)| {
            i == id && matches!(op, Operation::Get { key } if key.ends_with("owner.json"))
        })
}

/// One node's scanner stops reaching its record, and another node's clock runs ahead, so for a
/// while both believe they are the elected scanner. The first scanner is node 1.
pub fn two_scanners(c: &mut Cluster) -> Result {
    // More than the 20 s between reads, so that some read lands inside the overlap. Node 1's
    // clock falls behind, so it believes in its record for that long past its expiry.
    pass(c, 30_000)?;
    c.step(Step::SkewWall(1, -25_000))?;
    let scanner_of_one = |c: &Cluster, id: IoId| {
        id.process().node == 1
            && matches!(id, IoId::Timers(_))
            && c.operations()
                .any(|(i, op, _)| i == id && op.key() == temperd_timers::names::SCANNER_KEY)
    };
    for _ in 0..90 {
        c.step(Step::Advance(TICK_MS))?;
        c.step(Step::Timer(1))?;
        c.step(Step::Timer(2))?;
        for _ in 0..SETTLE_STEPS {
            let lost = c
                .operations()
                .map(|(id, _, done)| (id, done))
                .find(|(id, done)| !done && scanner_of_one(c, *id));
            if let Some((id, _)) = lost {
                c.step(Step::Drop(id))?;
                continue;
            }
            let Some(step) = moving_steps(c).into_iter().next() else {
                break;
            };
            c.step(step)?;
        }
        if c.coverage.contains("two scanners at once") {
            break;
        }
    }
    Ok(())
}

// ---- Storms ----

/// Their hooks fail for good once told to, so a timer on one stays until its actor can load.
const ACTORS: [&str; 6] = [
    "account/42",
    "account/43",
    "account/44",
    "account/45",
    "account/46",
    "account/47",
];
const POISON: (&str, HookMode) = ("poison/timer", HookMode::Fail);
/// No client asks for this one, so only a wake can load it, and a message's refusal cannot take a route
/// away before a wake meets it.
const WOKEN_ONLY: &str = "woken/only";
/// Every actor a recovery waits for.
const OWED: [&str; 7] = [
    ACTORS[0], ACTORS[1], ACTORS[2], ACTORS[3], ACTORS[4], ACTORS[5], WOKEN_ONLY,
];
const MAX_CALLS: u64 = 160;
const NAMES: [&str; 3] = ["a", "b", "c"];
/// More than the wakes and messages a storm can have waiting on one peer at once.
const WAKE_BURST: usize = 64;

/// The limits a seed's timer storm runs under.
#[must_use]
pub fn tuning(seed: u64) -> ExecTuning {
    let mut rng = Schedule::stream(seed, "limits");
    let pick = |rng: &mut Schedule, options: &[u64]| options[rng.choose(options.len())];
    let limit = |v: u64| usize::try_from(v).unwrap_or(usize::MAX);
    ExecTuning {
        mailbox_limit: limit(pick(&mut rng, &[2, 4, 1000])),
        loaded_limit: limit(pick(&mut rng, &[2, 3, 10_000])),
        loading_limit: limit(pick(&mut rng, &[1, 2, 64])),
        room_wait_ms: pick(&mut rng, &[200, 1_000, 5_000]),
        room_waiters: limit(pick(&mut rng, &[1, 2, 1_024])),
        idle_ms: pick(&mut rng, &[300, 2_000, 30_000]),
        close_retry_ms: 1_000,
        hook_limit_ms: 30_000,
        log_limit_frames: pick(&mut rng, &[32, 128, 4_096]),
        scanner: true,
        wake_limit: Some(limit(pick(&mut rng, &[1, 2, 1_000]))),
        scan_ms: None,
        seam: false,
        start_after_snapshot: false,
        waits_for_its_lease: false,
    }
}

struct Client {
    next_id: u64,
    next_setting: u64,
}
impl Client {
    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
    fn setting(&mut self) -> u64 {
        self.next_setting += 1;
        self.next_setting
    }
    /// A deadline soon, in this minute or the next few, so that entries move.
    fn deadline(c: &Cluster, rng: &mut Schedule) -> u64 {
        let from = c.wall_now();
        from + match rng.choose(10) {
            0..=3 => rng.choose(3_000) as u64,
            4..=7 => rng.choose(30_000) as u64,
            _ => rng.choose(120_000) as u64,
        }
    }
    fn timer_op(&mut self, c: &Cluster, rng: &mut Schedule, depth: u32) -> Op {
        let name = NAMES[rng.choose(NAMES.len())];
        let mut then = vec![];
        if rng.choose(3) == 0 {
            then.push(Op::Await);
        }
        if depth > 0 && rng.choose(4) == 0 {
            then.push(self.timer_op(c, rng, depth - 1));
        }
        if rng.choose(12) == 0 {
            then.push(Op::Panic);
        }
        let retries = rng.choose(3) as u32;
        Op::SetTimer {
            name: name.to_owned(),
            deadline_ms: Self::deadline(c, rng),
            retries,
            setting: self.setting(),
            fail: if rng.choose(3) == 0 {
                rng.choose(4) as u32
            } else {
                0
            },
            then,
        }
    }
    fn program(&mut self, c: &Cluster, rng: &mut Schedule) -> Vec<Op> {
        let mut ops = vec![];
        if rng.choose(5) == 0 {
            ops.push(Op::Await);
        }
        for _ in 0..1 + rng.choose(2) {
            match rng.choose(10) {
                0..=5 => ops.push(self.timer_op(c, rng, 1)),
                6..=7 => ops.push(Op::CancelTimer {
                    name: NAMES[rng.choose(NAMES.len())].to_owned(),
                }),
                // The log holds one row for each message.
                _ if !ops.contains(&Op::Write) => ops.push(Op::Write),
                _ => {}
            }
        }
        match rng.choose(20) {
            0 => ops.push(Op::Error),
            1 => ops.push(Op::Panic),
            _ => {}
        }
        ops
    }
    fn receive(&mut self, c: &Cluster, rng: &mut Schedule) -> Vec<Step> {
        if self.next_id > MAX_CALLS {
            return vec![];
        }
        let actor = if rng.choose(16) == 0 {
            POISON.0
        } else {
            ACTORS[rng.choose(ACTORS.len())]
        };
        let mut program = self.program(c, rng);
        if actor == POISON.0 && rng.choose(4) == 0 {
            program.push(Op::SetHook(POISON.1));
        }
        let up = up_nodes(c);
        let holders: Vec<u64> = up
            .iter()
            .copied()
            .filter(|n| c.activation(*n, actor).is_some())
            .collect();
        let nodes = if !holders.is_empty() && rng.choose(4) != 0 {
            holders
        } else {
            up
        };
        let id = self.id();
        // A short limit can end a run while it waits for its entry.
        let limit_ms = (rng.choose(4) == 0).then(|| 50 + rng.choose(3_000) as u64);
        nodes
            .into_iter()
            .map(|node| Step::Receive {
                node,
                actor: actor.to_owned(),
                id,
                program: program.clone(),
                limit_ms,
            })
            .collect()
    }
}
impl Client {
    /// One message from any node that is up, through its router.
    fn send(&mut self, c: &Cluster, rng: &mut Schedule) -> Vec<Step> {
        if self.next_id > MAX_CALLS {
            return vec![];
        }
        let actor = if rng.choose(16) == 0 {
            POISON.0
        } else {
            ACTORS[rng.choose(ACTORS.len())]
        };
        let mut program = self.program(c, rng);
        if actor == POISON.0 && rng.choose(4) == 0 {
            program.push(Op::SetHook(POISON.1));
        }
        let up = up_nodes(c);
        if up.is_empty() {
            return vec![];
        }
        let node = up[rng.choose(up.len())];
        let id = self.id();
        let limit_ms = (rng.choose(4) == 0).then(|| 50 + rng.choose(3_000) as u64);
        // Mostly with a budget, so that a message outlives a lost lease and sets its timer.
        let (has_caller, retry_ms) = match rng.choose(10) {
            0..=2 => (true, None),
            3..=6 => (true, Some([2_000, 20_000][rng.choose(2)])),
            _ => (false, None),
        };
        vec![Step::Send {
            node,
            actor: actor.to_owned(),
            id,
            program,
            limit_ms,
            wait_ms: None,
            has_caller,
            retry_ms,
        }]
    }
}
/// Hand out a wake, to any node that is up, or lose it.
fn wake_steps(c: &Cluster, rng: &mut Schedule) -> Vec<Step> {
    let Some((actor, entry)) = c.wakes.get(rng.choose(c.wakes.len().max(1))).cloned() else {
        return vec![];
    };
    if rng.choose(12) == 0 {
        return vec![Step::LoseWake { actor, entry }];
    }
    if let Some(node) = c
        .wake_routes
        .get(&actor)
        .copied()
        .filter(|n| c.booted(*n) && !c.paused(*n))
        && rng.choose(4) != 0
    {
        return vec![Step::DeliverWake { node, actor, entry }];
    }
    up_nodes(c)
        .into_iter()
        .map(|node| Step::DeliverWake {
            node,
            actor: actor.clone(),
            entry: entry.clone(),
        })
        .collect()
}
fn up_nodes(c: &Cluster) -> Vec<u64> {
    c.nodes
        .keys()
        .copied()
        .filter(|n| c.booted(*n) && !c.paused(*n))
        .collect()
}

/// Every fault on, with handlers, timers, wakes and scans all in a seeded order.
pub fn storm(c: &mut Cluster, seed: u64, steps: usize) -> Result<StormResult> {
    let swarm = Swarm::timers(seed);
    storm_part(c, seed, steps, &swarm, None, false)?;
    recover(c, seed, &swarm, false)
}
/// As `storm`, on nodes that run Messaging, so that a wake takes the path it takes in production and
/// no step stands in for it.
pub fn storm_over_messaging(c: &mut Cluster, seed: u64, steps: usize) -> Result<StormResult> {
    let mut swarm = Swarm::timers(seed);
    // With every fault on, few wakes live long enough to reach a route that has gone out of date. So
    // one storm in two turns off what kills a node, as `Swarm::messaging` does.
    if seed % 2 == 1 {
        swarm.pauses = false;
        swarm.crashes = false;
        swarm.power_loss = false;
    }
    // A wake needs a third node to meet a route that has gone out of date, and that node is one the
    // storm looks after like the others, or one left shutting down would own its actors for good.
    if !swarm.nodes.contains(&THIRD_NODE) {
        swarm.nodes.push(THIRD_NODE);
    }
    // One storm in four leaves a node that stopped up for good, so that a wake's route can reach it.
    // Half of those start with one, and nothing here may end it or its connections before recovery.
    let leave_stopped = seed.is_multiple_of(4);
    if seed.is_multiple_of(8) {
        swarm.pauses = false;
        swarm.crashes = false;
        swarm.power_loss = false;
    }
    // A storm that starts with a written schedule needs its first message to fit, and a lookup that
    // fails or a full queue would refuse a wake and so hide what these look for.
    let messaging = if matches!(seed % 8, 0 | 7) {
        MessagingTuning::default()
    } else {
        messaging_tuning_for(seed)
    };
    storm_part(c, seed, steps, &swarm, Some(messaging), leave_stopped)?;
    recover(c, seed, &swarm, leave_stopped)
}
/// The longest idle time a seed can draw, and a little over.
const IDLE_AT_MOST_MS: u64 = 32_000;
/// Long enough for the setting up below, whatever a seed's lease and idle time.
const DUE_AFTER_SETTING_UP_MS: u64 = 4 * MINUTE_MS;
/// The node each of these starts with, and the one whose route is out of date when the timer comes due.
const THIRD_NODE: u64 = 3;
const FIRST_OWNER: u64 = 1;
const NEXT_OWNER: u64 = 2;
const ROUTE_ON: u64 = THIRD_NODE;

/// Random schedules almost never leave a scanner a route that is out of date with both nodes up, so
/// some storms start with one. Node 1 owns an actor with a timer on it, and node 3 knows the way there.
/// `meanwhile` takes the actor from node 1, or stops it, with no connection or route broken. Then the
/// minute comes, and node 3 scans. Returns with the wake on its way and the storm ready to go on.
fn a_route_out_of_date(
    c: &mut Cluster,
    client: &mut Client,
    lease_ms: u64,
    meanwhile: impl Fn(&mut Cluster, &mut Client, u64) -> Result,
) -> Result {
    let deadline_ms = c.wall_now() + DUE_AFTER_SETTING_UP_MS;
    let set = Op::SetTimer {
        name: NAMES[0].to_owned(),
        deadline_ms,
        retries: 8,
        setting: client.setting(),
        fail: 0,
        then: vec![],
    };
    let id = client.id();
    c.step(request(FIRST_OWNER, WOKEN_ONLY, id, vec![set]))?;
    settle(c)?;
    knows_the_way(c, client, ROUTE_ON)?;
    meanwhile(c, client, lease_ms)?;
    let minute = deadline_ms / MINUTE_MS * MINUTE_MS;
    pass(c, minute.saturating_sub(1).saturating_sub(c.wall_now()))?;
    c.step(Step::Advance(1))?;
    c.step(Step::Scan(ROUTE_ON))
}
fn knows_the_way(c: &mut Cluster, client: &mut Client, node: u64) -> Result {
    let id = client.id();
    c.step(request(node, WOKEN_ONLY, id, vec![]))?;
    settle(c)
}
/// Node 2's clock creeps ahead a little at each renewal, so it keeps its own lease and comes to read
/// node 1's as lapsed, and it takes the actor once it has unloaded. Node 1 goes on serving.
fn taken_from_a_live_owner(c: &mut Cluster, client: &mut Client, lease_ms: u64) -> Result {
    pass(c, IDLE_AT_MOST_MS)?;
    for creeps in 1..=12 {
        pass(c, lease_ms / 3 + 1)?;
        c.step(Step::ClockAhead(NEXT_OWNER, creeps * lease_ms / 4))?;
    }
    pass(c, lease_ms / 3 + 1)?;
    knows_the_way(c, client, NEXT_OWNER)?;
    c.step(Step::ClockAhead(NEXT_OWNER, 0))
}
/// Node 1 stalls past its lease, wakes and stops, with its process up and its connections open. Node
/// 2 knows the way there too, so what later scans find does not hang on the election.
fn owner_stops_and_stays_up(c: &mut Cluster, client: &mut Client, lease_ms: u64) -> Result {
    knows_the_way(c, client, NEXT_OWNER)?;
    pass(c, IDLE_AT_MOST_MS)?;
    c.step(Step::Pause(FIRST_OWNER))?;
    pass(c, 2 * lease_ms)?;
    c.step(Step::Resume(FIRST_OWNER))?;
    c.step(Step::Timer(FIRST_OWNER))?;
    settle(c)
}
/// A client's message to this node, through its router.
fn request(node: u64, actor: &str, id: u64, program: Vec<Op>) -> Step {
    over_messaging(Step::Receive {
        node,
        actor: actor.to_owned(),
        id,
        program,
        limit_ms: None,
    })
}
/// On a node with a router, a message goes through it.
fn over_messaging(step: Step) -> Step {
    match step {
        Step::Receive {
            node,
            actor,
            id,
            program,
            limit_ms,
        } => Step::Send {
            node,
            actor,
            id,
            program,
            limit_ms,
            wait_ms: None,
            has_caller: true,
            retry_ms: None,
        },
        step => step,
    }
}
fn storm_part(
    c: &mut Cluster,
    seed: u64,
    steps: usize,
    swarm: &Swarm<TimerKind>,
    messaging: Option<MessagingTuning>,
    leave_stopped: bool,
) -> Result {
    let mut class = Schedule::stream(seed, "class");
    let mut pick = Schedule::stream(seed, "pick");
    let mut work = Schedule::stream(seed, "work");
    let mut fault = Schedule::stream(seed, "fault");
    c.step(Step::Configure(Tuning {
        timing: swarm.timing,
        disk_seed: Some(stream_seed(seed, "disk")),
        peers_look_dead: seed % 4 == 1,
        ..tuning_for(seed)
    }))?;
    c.step(Step::UseEngine(tuning(seed)))?;
    if messaging.is_some() {
        c.step(Step::UseRouter(messaging))?;
        c.step(Step::Boot(THIRD_NODE))?;
    }
    c.step(Step::Boot(1))?;
    c.step(Step::Boot(2))?;
    c.drain(&mut pick)?;
    let mut client = Client {
        next_id: 0,
        next_setting: 0,
    };
    // Random schedules almost never line these up, so some storms start with one.
    if seed % 8 == 3 {
        two_scanners(c)?;
    }
    if messaging.is_some() {
        let lease_ms = swarm.timing.lease_ms;
        match seed % 8 {
            7 => a_route_out_of_date(c, &mut client, lease_ms, taken_from_a_live_owner)?,
            0 => a_route_out_of_date(c, &mut client, lease_ms, owner_stops_and_stays_up)?,
            _ => {}
        }
    }
    for _ in 0..steps {
        let options = match swarm.kind(&mut class) {
            TimerKind::Executor => executor_steps(c),
            TimerKind::Io if messaging.is_some() => {
                let mut steps = c.io_steps();
                steps.extend(c.net_steps());
                steps
            }
            TimerKind::Io => c.io_steps(),
            // Nothing may end a stopped node's connections, fail its lookups or stop every other node
            // and so force a restart, before recovery.
            TimerKind::Loss | TimerKind::LeaseJump | TimerKind::Shutdown | TimerKind::Skew
                if messaging.is_some() && seed.is_multiple_of(8) =>
            {
                vec![]
            }
            TimerKind::Loss if messaging.is_some() => {
                let mut steps = c.loss_steps();
                steps.extend(c.net_fault_steps());
                steps
            }
            TimerKind::Loss => c.loss_steps(),
            TimerKind::Damage => damage_steps(c),
            TimerKind::Hiding => hiding_steps(c, &mut work),
            TimerKind::Receive if messaging.is_some() => {
                let steps = client.receive(c, &mut work);
                steps.into_iter().map(over_messaging).collect()
            }
            TimerKind::Receive => client.receive(c, &mut work),
            TimerKind::Timer => timer_steps(c),
            TimerKind::Wake if messaging.is_some() => c.net_steps(),
            TimerKind::Wake => wake_steps(c, &mut work),
            TimerKind::Scan => up_nodes(c).into_iter().map(Step::Scan).collect(),
            TimerKind::Advance => vec![Step::Advance(50 + fault.choose(2_000) as u64)],
            TimerKind::LeaseJump => vec![Step::Advance(swarm.timing.lease_ms + 1)],
            TimerKind::MinuteJump => vec![Step::Advance(MINUTE_MS)],
            TimerKind::Node => {
                sparing_stopped_nodes(c, leave_stopped, node_steps(c, swarm, &mut fault))
            }
            TimerKind::Revive => sparing_stopped_nodes(c, leave_stopped, revive_steps(c, swarm)),
            TimerKind::Skew => skew_steps(c, swarm, &mut fault),
            TimerKind::Block => block_steps(c),
            TimerKind::DiskError => disk_error_steps(c),
            TimerKind::Shutdown => up_nodes(c).into_iter().map(Step::Shutdown).collect(),
        };
        if options.is_empty() {
            continue;
        }
        c.step(options[pick.choose(options.len())].clone())?;
    }
    Ok(())
}

/// Every fault on, with wakes crossing a simulated network through each node's router. No step
/// hands a wake to a node, so a timer that fires here got there by itself.
pub fn routed_storm(c: &mut Cluster, seed: u64, steps: usize) -> Result<StormResult> {
    let swarm = Swarm::wakes(seed);
    routed_storm_part(c, seed, steps, &swarm)?;
    let result = recover(c, seed, &swarm, false)?;
    if !c.wakes.is_empty() {
        return Err(format!(
            "{} wakes reached no router: {:?}",
            c.wakes.len(),
            c.wakes
        ));
    }
    Ok(result)
}
/// What each running node's router still holds, as (node, sends, arrivals). A wake has nobody to
/// wait for it, so this is what shows one that never ended.
fn routers_holding<K>(c: &Cluster, swarm: &Swarm<K>) -> Vec<(u64, usize, usize)> {
    swarm
        .nodes
        .iter()
        .filter(|n| c.booted(**n) && c.live(**n))
        .filter_map(|n| {
            let m = c.router(*n)?.messaging();
            let held = (*n, m.sends_in_progress(), m.arrivals_in_progress());
            (held.1 > 0 || held.2 > 0).then_some(held)
        })
        .collect()
}
fn routed_storm_part(c: &mut Cluster, seed: u64, steps: usize, swarm: &Swarm<WakeKind>) -> Result {
    let mut class = Schedule::stream(seed, "class");
    let mut pick = Schedule::stream(seed, "pick");
    let mut work = Schedule::stream(seed, "work");
    let mut fault = Schedule::stream(seed, "fault");
    c.step(Step::Configure(Tuning {
        timing: swarm.timing,
        disk_seed: Some(stream_seed(seed, "disk")),
        peers_look_dead: seed.is_multiple_of(3),
        ..tuning_for(seed)
    }))?;
    // The bodies here all fit, and the size limit has storms of its own. A scan sends its wakes in
    // key order, so with room for only one waiting wake the first entry takes that room on every
    // scan and a later one starves. Production's limits are far above a scan's burst, so these are
    // kept above this storm's, and a core test covers a wake at the limit.
    let limits = messaging_tuning_for(seed);
    c.step(Step::UseRouter(Some(MessagingTuning {
        max_message_bytes: MessagingTuning::default().max_message_bytes,
        peer_waiting_limit: limits.peer_waiting_limit.max(WAKE_BURST),
        arrival_limit: limits.arrival_limit.max(WAKE_BURST),
        ..limits
    })))?;
    c.step(Step::UseEngine(tuning(seed)))?;
    c.step(Step::Boot(1))?;
    c.step(Step::Boot(2))?;
    c.drain(&mut pick)?;
    let mut client = Client {
        next_id: 0,
        next_setting: 0,
    };
    for _ in 0..steps {
        let options = match swarm.kind(&mut class) {
            WakeKind::Executor => executor_steps(c),
            WakeKind::Io => c.io_steps(),
            WakeKind::Net => c.net_steps(),
            WakeKind::NetFault => c.net_fault_steps(),
            WakeKind::Loss => c.loss_steps(),
            WakeKind::Damage => damage_steps(c),
            WakeKind::Hiding => hiding_steps(c, &mut work),
            WakeKind::Send => client.send(c, &mut work),
            WakeKind::Timer => timer_steps(c),
            WakeKind::Scan => up_nodes(c).into_iter().map(Step::Scan).collect(),
            WakeKind::Advance => vec![Step::Advance(50 + fault.choose(500) as u64)],
            WakeKind::LeaseJump => vec![Step::Advance(swarm.timing.lease_ms + 1)],
            WakeKind::MinuteJump => vec![Step::Advance(MINUTE_MS)],
            WakeKind::Node => node_steps(c, swarm, &mut fault),
            WakeKind::Revive => revive_steps(c, swarm),
            WakeKind::Skew => skew_steps(c, swarm, &mut fault),
            WakeKind::Block => block_steps(c),
            WakeKind::DiskError => disk_error_steps(c),
            WakeKind::Shutdown => up_nodes(c).into_iter().map(Step::Shutdown).collect(),
        };
        if options.is_empty() {
            continue;
        }
        c.step(options[pick.choose(options.len())].clone())?;
    }
    Ok(())
}

/// What the recovery phase measured.
#[derive(Clone, Copy, Debug, Default)]
pub struct StormResult {
    /// Simulated time from the faults stopping to the last timer firing.
    pub recovery_ms: u64,
}

/// A wake lost, a scanner replaced or an entry backing off all wait for a later scan. These cover
/// the longest wait: a dead scanner, a scan, and the longest backoff a new scan can inherit.
const RECOVERY_LIMIT_MS: u64 = 40 * MINUTE_MS;

/// The faults stop. Every stored timer must fire or give up, and every message must end.
fn recover<K>(
    c: &mut Cluster,
    seed: u64,
    swarm: &Swarm<K>,
    leave_stopped: bool,
) -> Result<StormResult> {
    let mut rng = Schedule::stream(seed, "recover");
    let nodes = swarm.nodes.clone();
    for &node in &nodes {
        if c.paused(node) {
            c.step(Step::Resume(node))?;
        }
    }
    // A poison actor's timer can never run while its hook fails, so nothing waits for it.
    let begin = c.wall_now();
    for _ in 0..4_000_000 {
        let mut options = moving_steps(c);
        options.extend(sparing_stopped_nodes(
            c,
            leave_stopped,
            revive_steps(c, swarm),
        ));
        if let Some(step) = route_wake(c) {
            options.push(step);
        }
        if options.is_empty() {
            if !still_owed_healthy(c)
                && c.audit.unfinished().is_empty()
                && c.sends.unfinished().is_empty()
                && routers_holding(c, swarm).is_empty()
            {
                break;
            }
            // A node that shut down has finished, so its process ends.
            if let Some(node) = nodes
                .iter()
                .copied()
                .find(|n| c.booted(*n) && c.live(*n) && !admits(c, *n))
            {
                c.step(Step::Crash(node))?;
                continue;
            }
            if c.wall_now() - begin > RECOVERY_LIMIT_MS {
                let owed: Vec<_> = OWED
                    .iter()
                    .filter_map(|a| c.restorable_timers(a).map(|t| (*a, t.rows.len())))
                    .collect();
                let current: Vec<_> = OWED
                    .iter()
                    .filter_map(|a| c.restorable_timers(a).map(|t| (*a, t.current.clone())))
                    .collect();
                return Err(format!(
                    "recovery took over {RECOVERY_LIMIT_MS} ms: timers left {owed:?}, messages {:?}, \
                     routers holding {:?}, now {}, entries {:?}, current {current:?}, nodes {:?}, {:?}",
                    c.audit.unfinished(),
                    routers_holding(c, swarm),
                    c.wall_now(),
                    c.wake_entries(),
                    nodes
                        .iter()
                        .map(|&n| (n, c.booted(n), c.live(n), c.scanner_view(n)))
                        .collect::<Vec<_>>(),
                    owed.iter()
                        .filter(|(_, rows)| *rows > 0)
                        .flat_map(|(a, _)| nodes.iter().map(|&n| c.timer_debug(n, a)))
                        .collect::<Vec<_>>()
                ));
            }
            options = timer_steps(c);
            if options.is_empty() {
                options = vec![Step::Advance(TICK_MS)];
            }
            // Time moves in small steps, so that leases renew on the way.
            if let Some(Step::Advance(ms)) = options.first() {
                options = vec![Step::Advance((*ms).min(TICK_MS))];
            }
        }
        c.step(options[rng.choose(options.len())].clone())?;
    }
    if still_owed_healthy(c) {
        return Err("timers left after recovery".into());
    }
    let recovery_ms = c.last_fired_at().saturating_sub(begin);
    c.timers_settled(&OWED)?;
    c.coverage.insert("every timer ended after recovery");
    Ok(StormResult { recovery_ms })
}
fn still_owed_healthy(c: &Cluster) -> bool {
    OWED.iter()
        .any(|a| c.restorable_timers(a).is_some_and(|t| !t.rows.is_empty()))
}

/// Used only by the written tests, to name a state.
#[must_use]
pub fn stage(c: &Cluster, node: u64, actor: &str) -> Option<Stage> {
    c.engine(node)?.execution().view(actor).map(|v| v.stage)
}
/// The disk work of this kind on this node.
#[must_use]
pub fn job_of(c: &Cluster, node: u64, kind: JobKind) -> Option<u64> {
    c.outstanding(node)
        .jobs
        .into_iter()
        .find(|w| c.job_kind(node, *w) == Some(kind))
}
