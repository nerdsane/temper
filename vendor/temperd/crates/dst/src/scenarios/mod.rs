//! Reusable schedules: written ones, seeded takeovers and seeded storms.
use super::exec::{ExecTuning, HookMode, JobKind, Op, SimActor};
use super::{Call, Cluster, Ended, IoId, Operation, Schedule, Step, Tuning, stream_seed};
use temperd_execution::core::Stage;
use temperd_ownership::{LEASE_MS, OwnerLookup, lease_key, owner_key};
use temperd_storage::names::parse_key;

mod execution;
mod messaging;
mod quiet;
mod swarm;
mod tours;
pub use execution::{
    admitting, block_steps, disk_error_steps, exec_recover, exec_storm, exec_storm_part,
    executor_steps, revive_steps,
};
pub use messaging::{
    messaging_recover, messaging_storm, messaging_storm_part, messaging_tuning_for,
};
pub use swarm::{ExecKind, Kind, MessagingKind, StormKind, Swarm, TimerKind, WakeKind};
pub use tours::{
    evict_and_reuse, listing_gap, pipeline_tour, read_during_check, restart_after_eviction,
    spill_onto_a_reset_log, startup_foreign, startup_recovers, startup_refused, superseded_owner,
    tour,
};

/// Claim `actor` on `node` and run all I/O to completion.
pub fn activate(
    cluster: &mut Cluster,
    node: u64,
    actor: &str,
    rng: &mut Schedule,
) -> Result<(), String> {
    cluster.step(Step::Claim(node, actor.into()))?;
    cluster.drain(rng)?;
    if cluster.view(node, actor).is_none() {
        return Err(format!("node {node} failed to activate {actor}"));
    }
    Ok(())
}

/// Build and store the final snapshot, then give the owner record up.
pub fn leave(
    cluster: &mut Cluster,
    node: u64,
    actor: &str,
    rng: &mut Schedule,
) -> Result<(), String> {
    cluster.step(Step::Close(node, actor.into()))?;
    cluster.drain(rng)?;
    cluster.step(Step::Handoff(node, actor.into()))?;
    cluster.drain(rng)
}

pub fn call(
    cluster: &mut Cluster,
    node: u64,
    actor: &str,
    id: u64,
    write: bool,
) -> Result<(), String> {
    cluster.step(Step::Invoke {
        node,
        actor: actor.into(),
        id,
        write,
    })?;
    cluster.step(Step::Handle(id))
}

/// Two competing scripts plus independent apply and delivery choices. The old
/// replica keeps running, pauses and resumes, or crashes with I/O in flight.
pub fn takeover(c: &mut Cluster, seed: u64) -> Result<(), String> {
    let mut rng = Schedule::seeded(seed);
    let actor = "account-42";
    c.step(Step::Boot(1))?;
    c.drain(&mut rng)?;
    activate(c, 1, actor, &mut rng)?;
    call(c, 1, actor, 1, seed.is_multiple_of(2))?;
    // Vary which part of the old upload and check happened before the fault.
    for _ in 0..rng.choose(7) {
        let opts = c.io_steps();
        if opts.is_empty() {
            break;
        }
        c.step(opts[rng.choose(opts.len())].clone())?;
    }
    let paused = seed % 3 == 1;
    let crashed = seed % 3 == 2;
    if paused {
        c.step(Step::Pause(1))?;
    }
    if crashed {
        c.step(Step::Crash(1))?;
    }
    c.step(Step::Advance(LEASE_MS + 1))?;
    c.step(Step::Boot(2))?;
    let mut claimed = false;
    let mut resumed = !paused;
    let mut late_read = false;
    for _ in 0..300 {
        let mut opts = c.io_steps();
        if !claimed && c.live(2) {
            opts.push(Step::Claim(2, actor.into()));
        }
        if c.view(2, actor).is_some() && c.audit.call(2).is_none() {
            opts.push(Step::Invoke {
                node: 2,
                actor: actor.into(),
                id: 2,
                write: !seed.is_multiple_of(2),
            });
        } else if c.audit.call(2).is_some_and(Call::pending) {
            opts.push(Step::Handle(2));
        }
        if c.audit.call(2).and_then(Call::reply).is_some() {
            if !resumed {
                opts.push(Step::Resume(1));
            }
            if resumed && !crashed && c.view(1, actor).is_some() {
                if !late_read {
                    opts.push(Step::Invoke {
                        node: 1,
                        actor: actor.into(),
                        id: 3,
                        write: false,
                    });
                } else if c.audit.call(3).is_some_and(Call::pending) {
                    opts.push(Step::Handle(3));
                }
            }
        }
        if opts.is_empty() {
            break;
        }
        let s = opts.swap_remove(rng.choose(opts.len()));
        match s {
            Step::Claim(..) => claimed = true,
            Step::Resume(1) => resumed = true,
            Step::Invoke { id: 3, .. } => late_read = true,
            _ => {}
        }
        c.step(s)?;
    }
    if c.audit.call(2).and_then(Call::reply).is_none() {
        return Err("new owner did not deliver its reply".into());
    }
    if c.audit.call(3).and_then(Call::reply).is_some() {
        return Err("old owner released a post-takeover read".into());
    }
    Ok(())
}

/// Lose the winning claim response after its conditional write reached the store.
/// Only a later owner-record read can establish the local activation.
pub fn lost_claim(c: &mut Cluster) -> Result<(), String> {
    let actor = "account-42";
    let key = owner_key(actor);
    let mut rng = Schedule::seeded(1);
    c.step(Step::Boot(1))?;
    c.drain(&mut rng)?;
    c.step(Step::Claim(1, actor.into()))?;
    loop {
        let step = c
            .io_steps()
            .into_iter()
            .next()
            .ok_or("claim did not issue a CAS")?;
        if let Step::Deliver(id) = &step
            && c.operations().any(|(i, op, _)| {
                i == *id && matches!(op, Operation::Put { key: k, .. } if k == &key)
            })
        {
            c.step(Step::Lose(*id))?;
            break;
        }
        c.step(step)?;
    }
    c.drain(&mut rng)?;
    call(c, 1, actor, 1, true)?;
    c.drain(&mut rng)?;
    if c.audit.call(1).and_then(Call::reply) != Some(&[1]) {
        return Err("claim readback did not recover the actor".into());
    }
    Ok(())
}

/// Node 1 holds a passing check while it pauses. Node 2 takes over and
/// acknowledges an append. A read then arrives at node 1 with the same local
/// view as the passing check, and must not ride on it.
pub fn late_read(c: &mut Cluster) -> Result<(), String> {
    let actor = "account-42";
    let mut rng = Schedule::seeded(2);
    c.step(Step::Boot(1))?;
    c.drain(&mut rng)?;
    activate(c, 1, actor, &mut rng)?;
    call(c, 1, actor, 1, false)?;
    let old = c
        .io_steps()
        .into_iter()
        .find_map(|s| match s {
            Step::Apply(id) => Some(id),
            _ => None,
        })
        .ok_or("the read did not start a check")?;
    c.step(Step::Apply(old))?;
    c.step(Step::Pause(1))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    c.step(Step::Boot(2))?;
    c.drain(&mut rng)?;
    activate(c, 2, actor, &mut rng)?;
    call(c, 2, actor, 2, true)?;
    c.drain(&mut rng)?;
    if c.audit.call(2).and_then(Call::reply) != Some(&[2]) {
        return Err("the new owner did not acknowledge its append".into());
    }
    c.step(Step::Resume(1))?;
    call(c, 1, actor, 3, false)?;
    c.step(Step::Deliver(old))?;
    if c.audit.call(1).and_then(Call::reply) != Some(&[]) {
        return Err("the passing check did not release its own read".into());
    }
    c.drain(&mut rng)?;
    if c.view(1, actor).is_some() {
        return Err("the second check did not fence the old owner".into());
    }
    if c.audit.call(3).and_then(Call::reply).is_some() {
        return Err("the late read was released".into());
    }
    Ok(())
}

/// An owner crashes with an upload in flight. The upload lands in the old epoch
/// after the new owner has restored, and the new owner must not serve it.
pub fn late_upload(c: &mut Cluster) -> Result<(), String> {
    let actor = "account-42";
    let mut rng = Schedule::seeded(1);
    c.step(Step::Boot(1))?;
    c.drain(&mut rng)?;
    activate(c, 1, actor, &mut rng)?;
    call(c, 1, actor, 1, true)?;
    c.drain(&mut rng)?;
    call(c, 1, actor, 2, true)?;
    c.step(Step::Capture(1, actor.into(), false))?;
    let late = c
        .operations()
        .next()
        .ok_or("the append did not start an upload")?
        .0;
    c.step(Step::Crash(1))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    c.step(Step::Boot(2))?;
    run_node(c, 2)?;
    c.step(Step::Claim(2, actor.into()))?;
    run_node(c, 2)?;
    if c.view(2, actor) != Some(&[1]) {
        return Err("the new owner did not restore the acknowledged append".into());
    }
    c.step(Step::Apply(late))?;
    c.step(Step::Deliver(late))?;
    call(c, 2, actor, 3, false)?;
    c.drain(&mut rng)?;
    if c.audit.call(3).and_then(Call::reply) != Some(&[1]) {
        return Err("the new owner served the abandoned append".into());
    }
    Ok(())
}

/// Run one node's outstanding I/O, leaving every other node's in flight.
fn run_node(c: &mut Cluster, node: u64) -> Result<(), String> {
    while let Some(step) = c
        .io_steps()
        .into_iter()
        .find(|s| matches!(s, Step::Apply(id) | Step::Deliver(id) if id.process().node == node))
    {
        c.step(step)?;
    }
    Ok(())
}

/// After a planned handoff both nodes claim at once. One wins at the next epoch,
/// with no lease wait. The other is forwarded to it.
pub fn race(c: &mut Cluster, seed: u64) -> Result<(), String> {
    let actor = "account-42";
    let mut rng = Schedule::seeded(seed);
    for n in [1, 2] {
        c.step(Step::Boot(n))?;
    }
    c.drain(&mut rng)?;
    activate(c, 1, actor, &mut rng)?;
    call(c, 1, actor, 1, true)?;
    c.drain(&mut rng)?;
    leave(c, 1, actor, &mut rng)?;
    let first = 1 + rng.choose(2) as u64;
    c.step(Step::Claim(first, actor.into()))?;
    c.step(Step::Claim(3 - first, actor.into()))?;
    c.drain(&mut rng)?;
    let winner = match (c.view(1, actor).is_some(), c.view(2, actor).is_some()) {
        (true, false) => 1,
        (false, true) => 2,
        (a, b) => return Err(format!("expected exactly one owner, saw {a} and {b}")),
    };
    call(c, winner, actor, 2, false)?;
    c.drain(&mut rng)?;
    if c.audit.call(2).and_then(Call::reply) != Some(&[1]) {
        return Err("the winner did not serve the handed-off history".into());
    }
    Ok(())
}

/// Every node a storm may use. Each seed's [`Swarm`] boots some of them.
const NODES: [u64; 4] = [1, 2, 3, 4];
const ACTORS: [&str; 2] = ["account/42", "account/43"];
/// A node with an empty disk, for the recovery at the end of a storm.
const LAST_NODE: u64 = 9;
const MAX_CALLS: u64 = 120;

/// Snapshots and checkpoints come much sooner than in production, so that a short run
/// crosses those boundaries.
#[must_use]
pub const fn tuning_for(seed: u64) -> Tuning {
    Tuning {
        snapshot_files: 2 + seed % 4,
        snapshot_bytes: 64 << 10,
        checkpoint_pages: if seed.is_multiple_of(2) { 16 } else { 1000 },
        instant_retries: false,
        peers_look_dead: false,
        ..Tuning::MODEL
    }
}

/// Random faults across three nodes and two actors. At the end every node dies, and one
/// with an empty disk must rebuild each actor from the bucket and keep serving it.
pub fn storm(c: &mut Cluster, seed: u64, steps: usize) -> Result<(), String> {
    let swarm = Swarm::storm(seed);
    // One stream per concern: which kind of step, which option, the workload's values
    // and the faults' values.
    let mut class = Schedule::stream(seed, "class");
    let mut pick = Schedule::stream(seed, "pick");
    let mut work = Schedule::stream(seed, "work");
    let mut fault = Schedule::stream(seed, "fault");
    c.step(Step::Configure(Tuning {
        timing: swarm.timing,
        disk_seed: Some(stream_seed(seed, "disk")),
        draw_seed: Some(stream_seed(seed, "draws")),
        ..tuning_for(seed)
    }))?;
    let mut next_call = 1;
    // Random schedules almost never line this up, so some storms start with it.
    if seed % 16 == 5 {
        gap_in_listing(c, ACTORS[1], &mut pick)?;
        next_call = 3;
    }
    for _ in 0..steps {
        let options = match swarm.kind(&mut class) {
            StormKind::Io => c.io_steps(),
            StormKind::Loss => c.loss_steps(),
            StormKind::Damage => damage_steps(c),
            StormKind::Hiding => hiding_steps(c, &mut work),
            StormKind::Client => client_steps(c, next_call, &mut work),
            StormKind::Capturer => capturer_steps(c, &mut work),
            // Small steps let running nodes renew while a paused one falls behind.
            StormKind::Timer => timer_steps(c),
            StormKind::Advance => vec![Step::Advance(100 + fault.choose(1_000) as u64)],
            StormKind::LeaseJump => vec![Step::Advance(swarm.timing.lease_ms + 1)],
            StormKind::Node => node_steps(c, &swarm, &mut fault),
            StormKind::Skew => skew_steps(c, &swarm, &mut fault),
            StormKind::Handoff => handoff_steps(c),
        };
        if options.is_empty() {
            continue;
        }
        let step = options[pick.choose(options.len())].clone();
        if matches!(step, Step::Invoke { .. }) {
            next_call += 1;
        }
        c.step(step)?;
    }
    let mut calm = Schedule::stream(seed, "quiet");
    quiet::quiet(c, &swarm, &mut calm, &mut next_call)?;
    recover(c, &mut Schedule::stream(seed, "recover"), next_call)
}

/// Node 2's listing is out while a paused node 1 wakes and stores two more files. The
/// first lands behind the listing's position and the second ahead of it, so that the
/// listing shows a later TXID without an earlier one. Calls 1 and 2 are used here.
fn gap_in_listing(c: &mut Cluster, actor: &str, rng: &mut Schedule) -> Result<(), String> {
    c.step(Step::Boot(1))?;
    c.drain(rng)?;
    activate(c, 1, actor, rng)?;
    c.step(Step::Pause(1))?;
    c.step(Step::Advance(c.timing().lease_ms + 1))?;
    c.step(Step::Boot(2))?;
    run_node(c, 2)?;
    c.step(Step::Claim(2, actor.into()))?;
    let listing = loop {
        let list = c
            .operations()
            .find(|(id, op, _)| id.process().node == 2 && matches!(op, Operation::List { .. }));
        if let Some((id, _, _)) = list {
            break id;
        }
        let step = c
            .io_steps()
            .into_iter()
            .find(|s| matches!(s, Step::Apply(i) | Step::Deliver(i) if i.process().node == 2))
            .ok_or("the claim stalled")?;
        c.step(step)?;
    };
    c.step(Step::Resume(1))?;
    for id in 1..=2 {
        call(c, 1, actor, id, true)?;
        c.step(Step::Capture(1, actor.into(), false))?;
        let upload = c
            .operations()
            .find(|(id, op, applied)| {
                !applied
                    && id.process().node == 1
                    && matches!(
                        op,
                        Operation::Put {
                            checksum: Some(_),
                            ..
                        }
                    )
            })
            .ok_or("no upload to land")?
            .0;
        c.step(Step::Apply(upload))?;
        c.step(Step::Deliver(upload))?;
    }
    let behind = c.hideable(listing).into_iter().take(1).collect();
    c.step(Step::ApplyHiding(listing, behind))?;
    c.step(Step::Deliver(listing))
}

/// Damage an upload on its way.
pub fn damage_steps<A: SimActor>(c: &Cluster<A>) -> Vec<Step> {
    c.operations()
        .filter(|(_, op, applied)| {
            !applied
                && matches!(
                    op,
                    Operation::Put {
                        checksum: Some(_),
                        ..
                    }
                )
        })
        .map(|(id, _, _)| Step::Corrupt(id))
        .collect()
}

/// Run a listing that has been in flight since before an object landed, without it.
pub fn hiding_steps<A: SimActor>(c: &Cluster<A>, rng: &mut Schedule) -> Vec<Step> {
    c.operations()
        .filter(|(_, _, applied)| !applied)
        .filter_map(|(id, _, _)| {
            let hideable = c.hideable(id);
            let key = hideable.get(rng.choose(hideable.len().max(1)))?;
            Some(Step::ApplyHiding(id, vec![key.clone()]))
        })
        .collect()
}

/// The parts of a capturer pass, with handler steps able to land between them.
fn capturer_steps(c: &Cluster, rng: &mut Schedule) -> Vec<Step> {
    let mut options = vec![];
    for node in NODES.into_iter().filter(|n| !c.paused(*n)) {
        for actor in ACTORS.into_iter().filter(|a| c.view(node, a).is_some()) {
            let name = || actor.to_owned();
            if c.reading(node, actor) {
                options.push(Step::CapturePass(node, name(), rng.choose(8) == 0));
                options.push(Step::CaptureRelease(node, name()));
                options.push(Step::Checkpoint(node, name()));
            } else {
                options.push(Step::CaptureAcquire(node, name()));
            }
        }
    }
    options
}

fn client_steps(c: &Cluster, next_call: u64, rng: &mut Schedule) -> Vec<Step> {
    let mut options = vec![];
    for node in NODES.into_iter().filter(|n| c.live(*n) && !c.paused(*n)) {
        for actor in ACTORS {
            if c.view(node, actor).is_none() {
                options.push(Step::Claim(node, actor.into()));
            } else if next_call <= MAX_CALLS && rng.choose(4) == 0 {
                options.push(Step::Invoke {
                    node,
                    actor: actor.into(),
                    id: next_call,
                    write: rng.choose(3) != 0,
                });
            }
        }
    }
    for (id, call) in &c.audit.calls {
        if !call.pending() || c.paused(call.node) || c.view(call.node, &call.actor).is_none() {
            continue;
        }
        match c.running(call.node, &call.actor) {
            None => {
                options.push(Step::Handle(*id));
                options.push(Step::Begin(*id));
            }
            Some(running) if running == *id => {
                options.push(Step::Handle(*id));
                options.push(Step::Abort(*id));
                if call.write {
                    options.push(Step::Spill(*id));
                }
            }
            Some(_) => {}
        }
    }
    options
}

/// Fire a due timer, or else move time to the earliest wakeup of a running node.
pub fn timer_steps<A: SimActor>(c: &Cluster<A>) -> Vec<Step> {
    let wakeups: Vec<_> = NODES
        .into_iter()
        .filter(|n| c.booted(*n) && !c.paused(*n))
        .filter_map(|n| Some((n, c.next_wakeup_ms(n)?)))
        .collect();
    let due: Vec<_> = wakeups
        .iter()
        .filter(|(_, ms)| *ms == 0)
        .map(|(n, _)| Step::Timer(*n))
        .collect();
    if !due.is_empty() {
        return due;
    }
    wakeups
        .iter()
        .map(|(_, ms)| *ms)
        .min()
        .map(Step::Advance)
        .into_iter()
        .collect()
}

/// A pause usually outlasts the node's lease, so that another node can claim its
/// actors while it still believes it owns them. One node pauses at a time, so
/// that another node is left to claim.
///
/// A process that stopped serving is always restarted, as a supervisor would. Other
/// crashes, power losses and pauses happen only where the seed's swarm turns them on.
pub fn node_steps<K, A: SimActor>(
    c: &Cluster<A>,
    swarm: &Swarm<K>,
    rng: &mut Schedule,
) -> Vec<Step> {
    let any_paused = swarm.nodes.iter().any(|n| c.paused(*n));
    let node = swarm.nodes[rng.choose(swarm.nodes.len())];
    let die = |rng: &mut Schedule| {
        if swarm.power_loss && (!swarm.crashes || rng.choose(3) == 0) {
            Step::PowerLoss(node, rng.choose(1 << 16) as u64)
        } else {
            Step::Crash(node)
        }
    };
    if !c.booted(node) {
        vec![Step::Boot(node)]
    } else if c.paused(node) {
        if rng.choose(3) == 0 {
            vec![Step::Resume(node)]
        } else {
            vec![]
        }
    } else if c.stopped(node) || ((swarm.crashes || swarm.power_loss) && rng.choose(3) == 0) {
        vec![die(rng)]
    } else if any_paused || !swarm.pauses {
        vec![]
    } else {
        vec![Step::Pause(node)]
    }
}

pub fn skew_steps<K, A: SimActor>(
    c: &Cluster<A>,
    swarm: &Swarm<K>,
    rng: &mut Schedule,
) -> Vec<Step> {
    let widest = swarm.max_skew_ms;
    let span = usize::try_from(2 * widest + 1).expect("a skew fits in usize");
    swarm
        .nodes
        .iter()
        .filter(|n| c.booted(**n))
        .map(|&n| {
            let delta = i64::try_from(rng.choose(span)).unwrap_or(0);
            Step::SkewWall(n, delta - i64::try_from(widest).unwrap_or(0))
        })
        .collect()
}

fn handoff_steps(c: &Cluster) -> Vec<Step> {
    let mut options = vec![];
    for node in NODES.into_iter().filter(|n| !c.paused(*n)) {
        for actor in ACTORS {
            if c.settled(node, actor) {
                options.push(Step::Close(node, actor.into()));
            } else if c.closed(node, actor) {
                options.push(Step::Handoff(node, actor.into()));
                options.push(Step::Evict(node, actor.into()));
            }
        }
    }
    options
}

/// Late writes land and every node dies. A node with an empty disk must then win each
/// actor, hold all acknowledged history, and get an append of its own stored.
fn recover(c: &mut Cluster, rng: &mut Schedule, mut next_call: u64) -> Result<(), String> {
    for node in NODES {
        if c.booted(node) {
            c.step(Step::Crash(node))?;
        }
    }
    c.drain(rng)?;
    c.step(Step::Boot(LAST_NODE))?;
    c.drain(rng)?;
    if !c.live(LAST_NODE) {
        return Err("the last node could not join".into());
    }
    for actor in ACTORS {
        let mut tries = 0;
        while c.view(LAST_NODE, actor).is_none() {
            tries += 1;
            if tries > 12 {
                return Err(format!("{actor} never became available"));
            }
            // A skewed clock can leave a dead peer's lease looking live for a while: as long as the farthest skew any
            // machine has had, past the lease itself (t-v2-storm-recover-waits-less-than-skew).
            c.step(Step::Advance(c.timing().lease_ms + c.widest_skew_ms()))?;
            c.step(Step::Timer(LAST_NODE))?;
            c.drain(rng)?;
            if !c.live(LAST_NODE) {
                c.step(Step::Crash(LAST_NODE))?;
                c.step(Step::Boot(LAST_NODE))?;
                c.drain(rng)?;
            }
            c.step(Step::Claim(LAST_NODE, actor.into()))?;
            c.drain(rng)?;
        }
        let id = next_call;
        next_call += 1;
        call(c, LAST_NODE, actor, id, true)?;
        c.drain(rng)?;
        if c.audit.call(id).and_then(Call::reply).is_none() {
            return Err(format!(
                "{actor} did not acknowledge an append after recovery"
            ));
        }
        let status = c.status(LAST_NODE, actor);
        if status.durable_seq != status.committed_seq {
            return Err(format!("{actor} still has commits to store: {status:?}"));
        }
    }
    Ok(())
}
