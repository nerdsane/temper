//! Execution's storms: real handler futures under every fault, then a recovery phase in
//! which every accepted message must end with exactly one outcome.
use super::*;

pub(super) const EXEC_ACTORS: [&str; 3] = ["account/42", "account/43", "account/44"];
/// Their hooks fail for good once told to, so they stay out of the final check.
pub(super) const POISON_ACTORS: [(&str, HookMode); 3] = [
    ("poison/fails", HookMode::Fail),
    ("poison/panics", HookMode::Panic),
    ("poison/hangs", HookMode::Hang),
];
pub(super) const EXEC_MAX_CALLS: u64 = 160;
/// Limits small enough for a storm to hit them. Each seed mixes its own.
pub(super) fn exec_tuning_for(seed: u64) -> ExecTuning {
    let mut rng = Schedule::stream(seed, "limits");
    let pick = |rng: &mut Schedule, options: &[u64]| options[rng.choose(options.len())];
    let limit = |v: u64| usize::try_from(v).unwrap_or(usize::MAX);
    ExecTuning {
        mailbox_limit: limit(pick(&mut rng, &[2, 4, 8, 1000])),
        loaded_limit: limit(pick(&mut rng, &[1, 2, 3, 10_000])),
        loading_limit: limit(pick(&mut rng, &[1, 2, 64])),
        room_wait_ms: pick(&mut rng, &[200, 1_000, 5_000]),
        room_waiters: limit(pick(&mut rng, &[1, 2, 1_024])),
        idle_ms: pick(&mut rng, &[300, 2_000, 300_000]),
        close_retry_ms: pick(&mut rng, &[100, 1_000]),
        hook_limit_ms: pick(&mut rng, &[500, 3_000, 30_000]),
        log_limit_frames: pick(&mut rng, &[8, 32, 128, 4_096]),
        scanner: false,
        wake_limit: None,
        scan_ms: None,
        entry_limit_ms: None,
        seam: false,
        start_after_snapshot: false,
        waits_for_its_lease: false,
        tell_commits: false,
    }
}

/// What a storm's client sends.
pub(super) struct ExecClient {
    pub(super) next_id: u64,
    pub(super) poison: bool,
}
impl ExecClient {
    pub(super) fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    /// A program the test actor runs, with a limit that can end it.
    pub(super) fn program(&mut self, actor: &str, rng: &mut Schedule) -> (Vec<Op>, Option<u64>) {
        let mut ops = vec![];
        if rng.choose(4) == 0 {
            ops.push(Op::Await);
        }
        match rng.choose(100) {
            0..=59 => ops.push(Op::Write),
            60..=69 => {
                ops.push(Op::WriteBlob);
                ops.push(Op::Await);
                ops.push(Op::WriteLog);
            }
            70..=79 => ops.push(Op::Read),
            80..=87 => {
                ops.push(Op::Spill);
                ops.push(Op::Write);
            }
            _ => {}
        }
        if rng.choose(5) == 0 {
            let to = EXEC_ACTORS[rng.choose(EXEC_ACTORS.len())].to_owned();
            let id = self.take_id();
            ops.push(Op::Send { to, id });
        }
        if rng.choose(6) == 0 {
            ops.push(Op::Await);
        }
        let mut limit_ms = None;
        match rng.choose(100) {
            0..=4 => ops.push(Op::Error),
            5..=8 => ops.push(Op::Panic),
            9..=10 => ops.push(Op::PanicInCall),
            11..=14 => {
                ops.push(Op::Hang);
                limit_ms = Some(100 + rng.choose(2_000) as u64);
            }
            _ => {}
        }
        if limit_ms.is_none() && rng.choose(3) == 0 {
            limit_ms = Some(50 + rng.choose(3_000) as u64);
        }
        if let Some((_, mode)) = POISON_ACTORS.iter().find(|(name, _)| *name == actor) {
            // The first message that runs breaks the hook. The next failure rebuilds with it.
            ops = match rng.choose(5) {
                0 => vec![Op::Write, Op::SetHook(*mode)],
                1 => vec![Op::Write, Op::Error],
                _ => vec![Op::Read],
            };
        }
        (ops, limit_ms)
    }
    fn receive(&mut self, c: &Cluster, rng: &mut Schedule) -> Vec<Step> {
        let mut actors: Vec<&str> = EXEC_ACTORS.to_vec();
        if self.poison {
            actors.extend(POISON_ACTORS.iter().map(|(name, _)| *name));
            actors.extend(POISON_ACTORS.iter().map(|(name, _)| *name));
        }
        if self.next_id > EXEC_MAX_CALLS {
            return vec![];
        }
        // Work a fence left behind makes a reload wait, so mail for it is worth sending.
        let behind = NODES.into_iter().find_map(|n| {
            let core = c.engine(n)?.execution();
            let actor = core.actors().find(|a| {
                core.view(a)
                    .is_some_and(|v| v.stage == Stage::Waiting && v.in_flight > 0)
            })?;
            (admitting(c, n) && rng.choose(2) == 0).then(|| (n, actor.to_owned()))
        });
        let (nodes, actor) = match behind {
            Some((node, actor)) => (vec![node], actor),
            None => {
                let actor = actors[rng.choose(actors.len())];
                (exec_targets(c, actor, rng), actor.to_owned())
            }
        };
        let (program, limit_ms) = self.program(&actor, rng);
        let id = self.take_id();
        nodes
            .into_iter()
            .map(|node| Step::Receive {
                node,
                actor: actor.clone(),
                id,
                program: program.clone(),
                limit_ms,
            })
            .collect()
    }
    /// A message a handler sent reaches its target, and runs a program of its own.
    fn delivered(&mut self, c: &Cluster, rng: &mut Schedule) -> Vec<Step> {
        let Some((_, message)) = c.outbox.first() else {
            return vec![];
        };
        let (id, actor) = (message.id, message.to.clone());
        let (program, limit_ms) = self.program(&actor, rng);
        exec_targets(c, &actor, rng)
            .into_iter()
            .map(|node| Step::Receive {
                node,
                actor: actor.clone(),
                id,
                program: program.clone(),
                limit_ms,
            })
            .collect()
    }
}

#[must_use]
pub fn admitting<A: SimActor>(c: &Cluster<A>, node: u64) -> bool {
    !c.paused(node) && c.engine(node).is_some_and(|e| e.execution().admitting())
}
/// Which nodes a message may go to: usually the actor's owner, as a route cache would
/// choose, and now and then any node that is up.
fn exec_targets(c: &Cluster, actor: &str, rng: &mut Schedule) -> Vec<u64> {
    let up = |n: &u64| c.booted(*n) && !c.paused(*n);
    if rng.choose(10) == 0 {
        return NODES.into_iter().filter(up).collect();
    }
    let owners: Vec<u64> = NODES
        .into_iter()
        .filter(|n| admitting(c, *n) && c.activation(*n, actor).is_some())
        .collect();
    if !owners.is_empty() && rng.choose(4) != 0 {
        return owners;
    }
    NODES.into_iter().filter(|n| admitting(c, *n)).collect()
}
/// Bring a node back: one that is down, or one that stopped and has nothing left to do.
#[must_use]
pub fn revive_steps<K, A: SimActor>(c: &Cluster<A>, swarm: &Swarm<K>) -> Vec<Step> {
    let mut steps = vec![];
    for &node in &swarm.nodes {
        if !c.booted(node) {
            steps.push(Step::Boot(node));
        } else if !c.paused(node) && !admitting(c, node) && c.stopped(node) {
            steps.push(Step::Crash(node));
        }
    }
    steps
}

#[must_use]
pub fn executor_steps<A: SimActor>(c: &Cluster<A>) -> Vec<Step> {
    NODES
        .into_iter()
        .flat_map(|n| c.executor_steps(n))
        .collect()
}
/// A handler holds its thread.
#[must_use]
pub fn block_steps<A: SimActor>(c: &Cluster<A>) -> Vec<Step> {
    let mut steps = vec![];
    for node in NODES.into_iter().filter(|n| c.booted(*n) && !c.paused(*n)) {
        for work in c.outstanding(node).tasks {
            if !c.task_blocked(node, work) {
                steps.push(Step::Block(node, work));
            }
        }
    }
    steps
}
/// A capture or a checkpoint gets an error from the disk.
#[must_use]
pub fn disk_error_steps<A: SimActor>(c: &Cluster<A>) -> Vec<Step> {
    let mut steps = vec![];
    for node in NODES.into_iter().filter(|n| c.booted(*n) && !c.paused(*n)) {
        steps.extend(
            c.disk_jobs(node)
                .into_iter()
                .map(|w| Step::FailDisk(node, w)),
        );
    }
    steps
}
/// A rival takes an actor while disk work of this kind is out, so a new message's load has
/// to wait for that work. Node 1 holds one reply whose check or upload is in flight, then
/// runs its own steps until the work appears, and only then hears that it lost the actor.
fn reload_behind(c: &mut Cluster, kind: JobKind, client: &mut ExecClient) -> Result<(), String> {
    let (node, rival, actor) = (1, 2, EXEC_ACTORS[0]);
    let mut send = |c: &mut Cluster, node: u64, program: Vec<Op>| {
        let id = client.take_id();
        c.step(Step::Receive {
            node,
            actor: actor.to_owned(),
            id,
            program,
            limit_ms: None,
        })
    };
    let run_executor = |c: &mut Cluster, stop: &dyn Fn(&Cluster) -> bool| -> Result<(), String> {
        for _ in 0..500 {
            if stop(c) {
                return Ok(());
            }
            let Some(step) = c.executor_steps(node).into_iter().next() else {
                break;
            };
            c.step(step)?;
        }
        if stop(c) {
            Ok(())
        } else {
            Err(format!("{kind:?} never appeared"))
        }
    };
    let found = move |c: &Cluster| {
        c.outstanding(node)
            .jobs
            .iter()
            .any(|work| c.job_kind(node, *work) == Some(kind))
    };
    // The load comes first, and it needs the bucket.
    send(c, node, vec![Op::Read])?;
    for _ in 0..500 {
        let view = c.engine(node).and_then(|e| e.execution().view(actor));
        if view.is_none_or(|v| v.running.is_some() || v.stage == Stage::Ready) {
            break;
        }
        let mut steps = c.io_steps();
        steps.extend(c.executor_steps(node));
        let Some(step) = steps.into_iter().next() else {
            break;
        };
        c.step(step)?;
    }
    // The read's ticket waits on a check that stays in flight, and the write follows, with
    // enough frames for a checkpoint to come after the capture.
    let program = match kind {
        JobKind::Checkpoint => vec![Op::Spill, Op::Write],
        // A handler that fails leaves a rollback out.
        JobKind::Rollback => vec![Op::Write, Op::Error],
        _ => vec![Op::Write],
    };
    send(c, node, program)?;
    run_executor(c, &found)?;
    c.step(Step::Pause(node))?;
    // The rival claims and finds nothing in the way. Node 1 is paused, so it hears nothing,
    // and its requests wait until the claim has landed, so that its check fails after it.
    send(c, rival, vec![Op::Read])?;
    for _ in 0..2_000 {
        let mut steps: Vec<Step> = c
            .io_steps()
            .into_iter()
            .filter(
                |s| matches!(s, Step::Apply(id) | Step::Deliver(id) if id.process().node == rival),
            )
            .collect();
        steps.extend(c.executor_steps(rival));
        let Some(step) = steps.into_iter().next() else {
            break;
        };
        c.step(step)?;
    }
    c.step(Step::Resume(node))?;
    // Only the bucket's answers reach node 1, so its work stays out.
    for _ in 0..200 {
        let view = c.engine(node).and_then(|e| e.execution().view(actor));
        if view.is_none_or(|v| v.stage == Stage::Waiting) {
            break;
        }
        let Some(step) = c.io_steps().into_iter().next() else {
            break;
        };
        c.step(step)?;
    }
    send(c, node, vec![Op::Read])
}

/// An actor comes to rest with a checkpoint still out, and its idle time runs out, so the
/// close has to wait for the capturer.
fn close_beside_checkpoint(
    c: &mut Cluster,
    idle_ms: u64,
    client: &mut ExecClient,
) -> Result<(), String> {
    let (node, actor) = (1, EXEC_ACTORS[1]);
    let id = client.take_id();
    c.step(Step::Receive {
        node,
        actor: actor.to_owned(),
        id,
        program: vec![Op::Spill, Op::Write],
        limit_ms: None,
    })?;
    for _ in 0..2_000 {
        let mut steps = c.io_steps();
        steps.extend(c.executor_steps(node).into_iter().filter(|s| {
            !matches!(s, Step::Work(_, work) if c.job_kind(node, *work) == Some(JobKind::Checkpoint))
        }));
        let Some(step) = steps.into_iter().next() else {
            break;
        };
        c.step(step)?;
    }
    c.step(Step::Advance(idle_ms))?;
    c.step(Step::Timer(node))
}

/// A message breaks an actor's hook and the actor unloads. Two loads then fail in a row.
fn fail_to_load_twice(
    c: &mut Cluster,
    idle_ms: u64,
    client: &mut ExecClient,
) -> Result<(), String> {
    let node = 1;
    let (actor, mode) = POISON_ACTORS[0];
    let settle = |c: &mut Cluster| -> Result<(), String> {
        for _ in 0..2_000 {
            let mut steps = c.io_steps();
            steps.extend(c.executor_steps(node));
            let Some(step) = steps.into_iter().next() else {
                break;
            };
            c.step(step)?;
        }
        Ok(())
    };
    let mut send = |c: &mut Cluster, program: Vec<Op>| {
        let id = client.take_id();
        c.step(Step::Receive {
            node,
            actor: actor.to_owned(),
            id,
            program,
            limit_ms: None,
        })
    };
    send(c, vec![Op::Write, Op::SetHook(mode)])?;
    settle(c)?;
    // A close can be refused while the capturer catches up, so this may take more than one try.
    for _ in 0..8 {
        let view = c.engine(node).and_then(|e| e.execution().view(actor));
        if view.is_none_or(|v| v.stage == Stage::Waiting) {
            break;
        }
        c.step(Step::Advance(idle_ms))?;
        c.step(Step::Timer(node))?;
        settle(c)?;
    }
    for _ in 0..2 {
        send(c, vec![Op::Read])?;
        settle(c)?;
    }
    Ok(())
}

/// Every fault on: the bucket, the disk, clocks, nodes and handlers, in a seeded order.
pub fn exec_storm(c: &mut Cluster, seed: u64, steps: usize) -> Result<(), String> {
    exec_storm_part(c, seed, steps)?;
    exec_recover(c, seed)
}
/// The fault phase alone.
pub fn exec_storm_part(c: &mut Cluster, seed: u64, steps: usize) -> Result<(), String> {
    let swarm = Swarm::execution(seed);
    let mut class = Schedule::stream(seed, "class");
    let mut rng = Schedule::stream(seed, "pick");
    let mut work = Schedule::stream(seed, "work");
    let mut fault = Schedule::stream(seed, "fault");
    // With peers' leases reading as absent, a live node can lose an actor at any time.
    let tuning = tuning_for(seed);
    c.step(Step::Configure(Tuning {
        timing: swarm.timing,
        disk_seed: Some(stream_seed(seed, "disk")),
        draw_seed: Some(stream_seed(seed, "draws")),
        peers_look_dead: seed.is_multiple_of(3),
        checkpoint_pages: if seed % 6 == 3 || seed % 6 == 1 {
            16
        } else {
            tuning.checkpoint_pages
        },
        ..tuning
    }))?;
    let mut limits = exec_tuning_for(seed);
    if seed % 6 == 1 || seed % 12 == 4 {
        limits.idle_ms = 300;
    }
    c.step(Step::UseEngine(limits))?;
    c.step(Step::Boot(1))?;
    c.step(Step::Boot(2))?;
    c.drain(&mut rng)?;
    let mut client = ExecClient {
        next_id: 1,
        poison: seed.is_multiple_of(4),
    };
    // Random schedules almost never line these up, so some storms start with one.
    if seed % 6 == 3 {
        let kind = match seed / 6 % 4 {
            0 => JobKind::Commit,
            1 => JobKind::Capture,
            2 => JobKind::Rollback,
            _ => JobKind::Checkpoint,
        };
        reload_behind(c, kind, &mut client)?;
    }
    if seed % 6 == 1 {
        close_beside_checkpoint(c, limits.idle_ms, &mut client)?;
    }
    if seed % 12 == 4 {
        fail_to_load_twice(c, limits.idle_ms, &mut client)?;
    }
    for _ in 0..steps {
        let options = match swarm.kind(&mut class) {
            ExecKind::Executor => executor_steps(c),
            ExecKind::Io => c.io_steps(),
            ExecKind::Loss => c.loss_steps(),
            ExecKind::Damage => damage_steps(c),
            ExecKind::Hiding => hiding_steps(c, &mut work),
            ExecKind::Receive => client.receive(c, &mut work),
            ExecKind::Delivered => client.delivered(c, &mut work),
            ExecKind::Timer => timer_steps(c),
            ExecKind::Advance => vec![Step::Advance(50 + fault.choose(300) as u64)],
            ExecKind::LeaseJump => vec![Step::Advance(swarm.timing.lease_ms + 1)],
            ExecKind::Node => node_steps(c, &swarm, &mut fault),
            ExecKind::Revive => revive_steps(c, &swarm),
            ExecKind::Skew => skew_steps(c, &swarm, &mut fault),
            ExecKind::Block => block_steps(c),
            ExecKind::DiskError => disk_error_steps(c),
            ExecKind::Shutdown => NODES
                .into_iter()
                .filter(|n| c.booted(*n) && !c.paused(*n))
                .map(Step::Shutdown)
                .collect(),
        };
        if options.is_empty() {
            continue;
        }
        c.step(options[rng.choose(options.len())].clone())?;
    }
    Ok(())
}
/// The faults stop. Every accepted message must end with one outcome. Then every node dies,
/// and a fresh node must load each actor and hold what it acknowledged.
pub fn exec_recover(c: &mut Cluster, seed: u64) -> Result<(), String> {
    let mut rng = Schedule::stream(seed, "recover");
    settle_after_storm(c, &mut rng)?;
    holds_what_it_acknowledged(c, &mut rng)
}
/// The faults stop, and everything in flight must end.
pub(super) fn settle_after_storm(c: &mut Cluster, rng: &mut Schedule) -> Result<(), String> {
    for node in NODES {
        if c.paused(node) {
            c.step(Step::Resume(node))?;
        }
    }
    let mut quiet = 0;
    for _ in 0..200_000 {
        let mut options = c.io_steps();
        options.extend(executor_steps(c));
        options.extend(c.net_steps());
        let work_left = !options.is_empty();
        if c.audit.unfinished().is_empty() && c.sends.unfinished().is_empty() && !work_left {
            quiet += 1;
            if quiet > 3 {
                break;
            }
        }
        // Time moves often enough to reach a deadline, whatever a hung handler is doing.
        if options.is_empty() || rng.choose(8) == 0 {
            options = timer_steps(c);
            if options.is_empty() {
                options = vec![Step::Advance(100)];
            }
        }
        c.step(options[rng.choose(options.len())].clone())?;
    }
    let unfinished = c.audit.unfinished();
    if !unfinished.is_empty() {
        return Err(format!("messages with no outcome: {unfinished:?}"));
    }
    let unfinished = c.sends.unfinished();
    if !unfinished.is_empty() {
        return Err(format!("sends that never ended: {unfinished:?}"));
    }
    let left: Vec<_> = NODES
        .into_iter()
        .flat_map(|n| c.executor_steps(n))
        .chain(c.io_steps())
        .chain(c.net_steps())
        .collect();
    if !left.is_empty() {
        return Err(format!("work left after recovery: {left:?}"));
    }
    c.coverage.insert("every message ended after recovery");
    Ok(())
}
/// Late writes land and every node dies. A fresh node must load each actor and hold what it
/// acknowledged.
pub(super) fn holds_what_it_acknowledged(
    c: &mut Cluster,
    rng: &mut Schedule,
) -> Result<(), String> {
    for node in NODES {
        if c.booted(node) {
            c.step(Step::Crash(node))?;
        }
    }
    c.drain(rng)?;
    c.step(Step::UseRouter(None))?;
    c.step(Step::UseEngine(ExecTuning::default()))?;
    c.step(Step::Boot(LAST_NODE))?;
    c.drain(rng)?;
    let mut id = c.audit.calls.keys().next_back().map_or(1, |last| last + 1);
    for actor in EXEC_ACTORS {
        let mut tries = 0;
        loop {
            tries += 1;
            if tries > 20 {
                return Err(format!("{actor} did not take an append after recovery"));
            }
            if !c.live(LAST_NODE) {
                c.step(Step::Crash(LAST_NODE))?;
                c.step(Step::Boot(LAST_NODE))?;
                c.drain(rng)?;
            }
            // A skewed clock can leave a dead peer's lease looking live for a while. Small
            // steps let this node renew its own lease meanwhile.
            if tries > 1 {
                for _ in 0..10 {
                    c.step(Step::Advance(c.timing().lease_ms / 10))?;
                    c.step(Step::Timer(LAST_NODE))?;
                    c.drain(rng)?;
                }
            }
            let message = id;
            id += 1;
            c.step(Step::Receive {
                node: LAST_NODE,
                actor: actor.to_owned(),
                id: message,
                program: vec![Op::Write],
                limit_ms: None,
            })?;
            for _ in 0..2_000 {
                if c.audit.call(message).is_some_and(|m| m.ended().is_some()) {
                    break;
                }
                let mut options = c.io_steps();
                options.extend(c.executor_steps(LAST_NODE));
                if options.is_empty() {
                    options = timer_steps(c);
                }
                if options.is_empty() {
                    break;
                }
                c.step(options[rng.choose(options.len())].clone())?;
            }
            if c.audit.call(message).and_then(Call::ended) == Some(Ended::Reply) {
                break;
            }
        }
    }
    Ok(())
}
