//! Schedules small enough for the storage models to follow step by step: seeded tours whose
//! journals go through the models, and written runs of the rare sequences.
use super::swarm::Weighted;
use super::*;

/// How often each kind of step is offered. Faults are rare enough that an actor gets
/// real work done between them, and common enough that a run sees several.
const PROGRESS: u32 = 30;
const WORK: u32 = 20;
const CAPTURER: u32 = 5;
const CLOSING: u32 = 2;
const FAULT: u32 = 1;
const TOUR_ACTOR: &str = "account-42";
const TOUR_EPOCHS: u64 = 4;
const TOUR_TXIDS: u64 = 4;
const TOUR_OPS: u64 = 3;
const TOUR_STEPS: usize = 300;

fn is_file(op: &Operation) -> bool {
    matches!(op, Operation::Put { key, .. } if parse_key(TOUR_ACTOR, key).is_some())
}

/// A seeded schedule for `models/storage_observations.qnt`. The storm covers far more
/// ground with the audit as its only judge. This one's journal goes through the model.
pub fn tour(c: &mut Cluster, seed: u64) -> Result<(), String> {
    const A: &str = TOUR_ACTOR;
    let mut rng = Schedule::seeded(seed);
    c.step(Step::Configure(Tuning::MODEL))?;
    for n in 1..=3 {
        c.step(Step::Boot(n))?;
    }
    c.drain(&mut rng)?;
    let (mut claims, mut next_op) = (0, 1);
    for _ in 0..TOUR_STEPS {
        let mut o = Weighted::default();
        for (&id, f) in &c.io {
            let current = c.is_current(id);
            let paused = !c.deliverable(id);
            let file = is_file(&f.op);
            let check = match id {
                IoId::Core(req) if current => c.nodes.get(&id.process().node).is_some_and(|h| {
                    matches!(
                        h.node.ownership().owner_lookup(req),
                        Some(OwnerLookup::Check(..))
                    )
                }),
                _ => false,
            };
            if f.result.is_some() {
                if current && !paused {
                    o.add(PROGRESS, Step::Deliver(id));
                    if file {
                        o.add(FAULT, Step::Lose(id));
                    }
                }
                continue;
            }
            // Only a file or a check can land on its own while its sender is stopped.
            if file || check || (current && !paused) {
                o.add(PROGRESS, Step::Apply(id));
            }
            if paused || !matches!(id, IoId::Storage(_)) {
                continue;
            }
            o.add(CLOSING, Step::Drop(id));
            if c.awaited(id) {
                o.add(FAULT, Step::Timeout(id));
            }
            if file {
                o.add(FAULT, Step::Corrupt(id));
            }
        }
        for n in 1..=3 {
            let Some(h) = c.nodes.get(&n) else {
                o.add(WORK, Step::Boot(n));
                continue;
            };
            o.add(FAULT, Step::Crash(n));
            o.add(FAULT, Step::PowerLoss(n, next_op % 3));
            if h.paused {
                o.add(CAPTURER, Step::Resume(n));
                continue;
            }
            o.add(FAULT, Step::Pause(n));
            let waiting =
                c.io.keys()
                    .any(|id| matches!(id, IoId::Core(_)) && id.process() == h.node.process());
            let Some(a) = h.node.activation(A) else {
                if claims < TOUR_EPOCHS && h.node.ownership().is_live() && !waiting {
                    o.add(WORK, Step::Claim(n, A.into()));
                }
                continue;
            };
            let status = h.node.status(A);
            let room = status.built_txid < TOUR_TXIDS;
            if status.retry_due {
                o.add(PROGRESS, Step::Timer(n));
            }
            if h.wants_capture(A) && room {
                o.add(PROGRESS, Step::Capture(n, A.into(), false));
            }
            if h.node.may_finish_closing(a) && !waiting {
                o.add(WORK, Step::Evict(n, A.into()));
                o.add(WORK, Step::Handoff(n, A.into()));
            }
            if !h.node.may_handle(a) {
                continue;
            }
            // A tour is short and has few TXIDs, so closing is common here.
            if room && h.node.may_close(a) && !h.local.in_handler(A) {
                o.add(WORK, Step::Close(n, A.into()));
            }
            if room && status.active && status.sending == 0 {
                o.add(CLOSING, Step::Capture(n, A.into(), true));
            }
            if next_op <= TOUR_OPS {
                o.add(
                    WORK,
                    Step::Invoke {
                        node: n,
                        actor: A.into(),
                        id: next_op,
                        write: rng.choose(4) != 0,
                    },
                );
            }
            for (&id, call) in &c.audit.calls {
                if call.node == n && call.pending() {
                    o.add(WORK, Step::Handle(id));
                }
            }
        }
        let Some(step) = o.pick(&mut rng).cloned() else {
            break;
        };
        match &step {
            Step::Invoke { .. } => next_op += 1,
            Step::Claim(..) => claims += 1,
            _ => {}
        }
        c.step(step)?;
    }
    Ok(())
}

fn tour_start(c: &mut Cluster, r: &mut Schedule) -> Result<(), String> {
    c.step(Step::Configure(Tuning::MODEL))?;
    for n in [1, 2] {
        c.step(Step::Boot(n))?;
    }
    c.drain(r)?;
    activate(c, 1, TOUR_ACTOR, r)
}

/// An actor is evicted, comes back from its local file, and is then restored by another
/// node. Too rare a sequence for a short random tour to find reliably.
pub fn evict_and_reuse(c: &mut Cluster) -> Result<(), String> {
    const A: &str = TOUR_ACTOR;
    let mut r = Schedule::seeded(1);
    tour_start(c, &mut r)?;
    call(c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    c.step(Step::Close(1, A.into()))?;
    c.drain(&mut r)?;
    c.step(Step::Evict(1, A.into()))?;
    activate(c, 1, A, &mut r)?;
    call(c, 1, A, 2, true)?;
    c.drain(&mut r)?;
    c.step(Step::Crash(1))?;
    activate(c, 2, A, &mut r)?;
    call(c, 2, A, 3, true)?;
    c.drain(&mut r)
}

/// The owner evicts, loses power and claims at the next epoch. It may have lost commits,
/// so it has to restore from the bucket.
pub fn restart_after_eviction(c: &mut Cluster) -> Result<(), String> {
    const A: &str = TOUR_ACTOR;
    let mut r = Schedule::seeded(1);
    tour_start(c, &mut r)?;
    call(c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    c.step(Step::Close(1, A.into()))?;
    c.drain(&mut r)?;
    c.step(Step::Evict(1, A.into()))?;
    c.step(Step::PowerLoss(1, 0))?;
    c.step(Step::Boot(1))?;
    c.drain(&mut r)?;
    activate(c, 1, A, &mut r)?;
    call(c, 1, A, 2, true)?;
    c.drain(&mut r)
}

/// A listing shows TXID 3 but not TXID 2, because of when each landed, and the restore
/// must stop at the gap. The old owner's writes get no reply: its check will fail.
pub fn listing_gap(c: &mut Cluster) -> Result<(), String> {
    const A: &str = TOUR_ACTOR;
    let mut r = Schedule::seeded(1);
    tour_start(c, &mut r)?;
    c.step(Step::Claim(2, A.into()))?;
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
    for id in 1..=2 {
        call(c, 1, A, id, true)?;
        c.step(Step::Capture(1, A.into(), false))?;
        let upload = c
            .operations()
            .find(|(id, op, applied)| !applied && id.process().node == 1 && is_file(op))
            .ok_or("no upload")?
            .0;
        c.step(Step::Apply(upload))?;
        c.step(Step::Deliver(upload))?;
    }
    let behind = c.hideable(listing).into_iter().take(1).collect();
    c.step(Step::ApplyHiding(listing, behind))?;
    c.step(Step::Deliver(listing))?;
    c.drain(&mut r)?;
    if c.view(2, A) != Some(&[]) {
        return Err("the restore did not stop at the gap".into());
    }
    Ok(())
}

/// Node 1 stores a write and sends its ownership check, up to the point where the check
/// has been sent and nothing has answered it.
fn write_until_checking(c: &mut Cluster, r: &mut Schedule) -> Result<(), String> {
    const A: &str = TOUR_ACTOR;
    tour_start(c, r)?;
    call(c, 1, A, 1, true)?;
    c.step(Step::Capture(1, A.into(), false))?;
    let upload = c
        .operations()
        .find(|(id, op, _)| id.process().node == 1 && is_file(op))
        .ok_or("no upload")?
        .0;
    c.step(Step::Apply(upload))?;
    c.step(Step::Deliver(upload))
}

/// Node 2 takes the actor while node 1's check is out, so that check fails.
pub fn superseded_owner(c: &mut Cluster) -> Result<(), String> {
    let mut r = Schedule::seeded(1);
    write_until_checking(c, &mut r)?;
    c.step(Step::Claim(2, TOUR_ACTOR.into()))?;
    run_node(c, 2)?;
    c.drain(&mut r)
}

/// A read arrives while a check is out. It waits for the next check.
pub fn read_during_check(c: &mut Cluster) -> Result<(), String> {
    let mut r = Schedule::seeded(1);
    write_until_checking(c, &mut r)?;
    call(c, 1, TOUR_ACTOR, 2, false)?;
    c.drain(&mut r)
}

/// A checkpoint copies the whole log, and a handler then spills onto it, so SQLite resets it under the open
/// transaction. The capturer reads twice under that handler: each read sees the new log, none of whose frames are
/// committed, while the writer's count is still the old log's from the last commit. Neither read is damage. Storm
/// seed 1499 called the second one damage (t-v2-capture-check-false-alarm-after-log-reset).
pub fn spill_onto_a_reset_log(c: &mut Cluster) -> Result<(), String> {
    const A: &str = TOUR_ACTOR;
    let mut r = Schedule::seeded(1);
    tour_start(c, &mut r)?;
    call(c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    c.step(Step::Capture(1, A.into(), false))?;
    c.drain(&mut r)?;
    c.step(Step::Checkpoint(1, A.into()))?;
    if !c.coverage.contains("checkpoint ran") {
        return Err("the checkpoint did not run, so nothing resets the log".into());
    }
    // The capture's read ends, or SQLite cannot reset the log under it.
    c.step(Step::CaptureRelease(1, A.into()))?;
    c.step(invoke_step(2, true))?;
    c.step(Step::Begin(2))?;
    for _ in 0..2 {
        c.step(Step::Spill(2))?;
        c.step(Step::CaptureAcquire(1, A.into()))?;
        c.step(Step::CaptureRelease(1, A.into()))?;
    }
    c.step(Step::Handle(2))?;
    c.drain(&mut r)?;
    c.step(Step::Capture(1, A.into(), false))?;
    c.drain(&mut r)
}

/// Node `n` boots, and its start's requests are applied and answered in order until one that `this` picks is sent and
/// not yet applied, which is returned for the schedule to answer.
fn start_until(c: &mut Cluster, n: u64, this: impl Fn(&Operation) -> bool) -> Result<IoId, String> {
    c.step(Step::Boot(n))?;
    loop {
        let (id, applied, picked) =
            c.io.iter()
                .find(|(id, _)| matches!(id, IoId::Core(_)) && id.process().node == n)
                .map(|(id, f)| (*id, f.result.is_some(), this(&f.op)))
                .ok_or(format!("node {n}'s start sent nothing more"))?;
        if picked && !applied {
            return Ok(id);
        }
        c.step(if applied {
            Step::Deliver(id)
        } else {
            Step::Apply(id)
        })?;
    }
}

/// Node `n` stopped, saying `said` if given, the run took `probe`, and the node asks the store nothing more.
fn start_stopped(c: &Cluster, n: u64, said: Option<&str>, probe: &str) -> Result<(), String> {
    let stopped = c.notices.iter().any(|(node, e)| {
        *node == n
            && matches!(e, temperd_ownership::Effect::Stopped(r) if said.is_none_or(|s| r.contains(s)))
    });
    if !stopped {
        return Err(format!(
            "node {n} did not stop saying {said:?}: {:?}",
            c.notices
        ));
    }
    if !c.coverage.contains(probe) {
        return Err(format!("node {n} stopped, but not on {probe:?}"));
    }
    if c.io.keys().any(|id| id.process().node == n) {
        return Err(format!("node {n} stopped and still asks the store"));
    }
    Ok(())
}

/// A store that refuses a request of the startup check for good stops the start with what it said, and nothing is
/// asked again: node 1's first probe write and node 2's lease read (t-v2-startup-check-stops-on-one-store-failure).
pub fn startup_refused(c: &mut Cluster) -> Result<(), String> {
    const REFUSED: &str = "ownership: the store refused the startup check for good";
    let id = start_until(c, 1, |op| op.key().starts_with("probes/"))?;
    c.step(Step::Refuse(id))?;
    start_stopped(c, 1, Some("AccessDenied"), REFUSED)?;
    let lease = lease_key(2);
    let id = start_until(
        c,
        2,
        |op| matches!(op, Operation::Get { key } if *key == lease),
    )?;
    c.step(Step::Refuse(id))?;
    start_stopped(c, 2, Some("AccessDenied"), REFUSED)
}

/// A start whose store answers wrongly stops: an object outside the cluster already at node 1's probe key, so its
/// first conditional write is refused without a lost answer to explain it, and bytes that are no lease at node 2's
/// lease key. A failed request is asked again, so these are the startup check's stops.
pub fn startup_foreign(c: &mut Cluster) -> Result<(), String> {
    c.step(Step::Plant(
        "probes/1/1".into(),
        b"another deployment's".to_vec(),
    ))?;
    c.step(Step::Plant(lease_key(2), b"not a lease".to_vec()))?;
    let mut r = Schedule::seeded(1);
    for n in [1, 2] {
        c.step(Step::Boot(n))?;
    }
    c.drain(&mut r)?;
    start_stopped(
        c,
        1,
        Some("probe failed"),
        "ownership: startup probe failed",
    )?;
    start_stopped(c, 2, None, "ownership: lease read failed at startup")
}

/// Node `n`'s start runs on, its due retries fired, until it is live.
fn start_goes_live(c: &mut Cluster, n: u64) -> Result<(), String> {
    for _ in 0..20 {
        run_node(c, n)?;
        if c.live(n) {
            return Ok(());
        }
        let wait = c
            .next_wakeup_ms(n)
            .ok_or(format!("node {n} is not live and waits for nothing"))?;
        c.step(Step::Advance(wait.max(1)))?;
        c.step(Step::Timer(n))?;
    }
    Err(format!("node {n} did not go live: {:?}", c.notices))
}

/// A start whose store fails a request of its check, then works again, goes live: node 1's first probe write lands
/// and its answer is lost, so it reads back its own write; node 2's lease write is never sent, so it reads the lease
/// again and writes from what it finds. Neither stops (t-v2-startup-check-stops-on-one-store-failure).
pub fn startup_recovers(c: &mut Cluster) -> Result<(), String> {
    let id = start_until(c, 1, |op| op.key().starts_with("probes/"))?;
    c.step(Step::Apply(id))?;
    c.step(Step::Lose(id))?;
    start_goes_live(c, 1)?;
    let lease = lease_key(2);
    let id = start_until(
        c,
        2,
        |op| matches!(op, Operation::Put { key, .. } if *key == lease),
    )?;
    c.step(Step::Drop(id))?;
    start_goes_live(c, 2)?;
    for probe in [
        "ownership: a store request of the startup check asked again",
        "ownership: the startup check read back its own lost write",
    ] {
        if !c.coverage.contains(probe) {
            return Err(format!("the starts went live without {probe:?}"));
        }
    }
    if c.notices
        .iter()
        .any(|(_, e)| matches!(e, temperd_ownership::Effect::Stopped(_)))
    {
        return Err(format!("a start stopped: {:?}", c.notices));
    }
    Ok(())
}

/// A seeded schedule for `models/storage_pipeline_observations.qnt`: one owner, its
/// capturer's three parts, spills, rollbacks, checkpoints and every upload failure.
pub fn pipeline_tour(c: &mut Cluster, seed: u64) -> Result<(), String> {
    const A: &str = TOUR_ACTOR;
    const OWNER: u64 = 1;
    /// The model's message that only reads, and its writes, of which 2 is one page.
    const READ: u64 = 4;
    const ONE_PAGE: u64 = 2;
    const WRITES: u64 = 3;
    let mut rng = Schedule::seeded(seed);
    c.step(Step::Configure(Tuning::MODEL))?;
    c.step(Step::Boot(OWNER))?;
    c.drain(&mut rng)?;
    c.step(Step::Claim(OWNER, A.into()))?;
    while !c.status(OWNER, A).active {
        let id =
            c.io.keys()
                .next()
                .copied()
                .ok_or("the activation stalled")?;
        c.step_flight(id)?;
    }
    let (mut next_write, mut spilled, mut read_done) = (1, false, false);
    for _ in 0..TOUR_STEPS {
        let mut o = Weighted::default();
        for (&id, f) in &c.io {
            let current = c.is_current(id);
            let file = is_file(&f.op);
            if !current && !file {
                continue;
            }
            if f.result.is_some() {
                if current {
                    o.add(PROGRESS, Step::Deliver(id));
                    if file {
                        o.add(FAULT, Step::Lose(id));
                    }
                }
                continue;
            }
            o.add(PROGRESS, Step::Apply(id));
            if file {
                o.add(CLOSING, Step::Drop(id));
                o.add(FAULT, Step::Corrupt(id));
                if c.awaited(id) {
                    o.add(FAULT, Step::Timeout(id));
                }
            }
        }
        if c.booted(OWNER) {
            o.add(FAULT, Step::Crash(OWNER));
            let status = c.status(OWNER, A);
            if status.retry_due {
                o.add(PROGRESS, Step::Timer(OWNER));
            }
            if let Some(t) = c.running(OWNER, A) {
                if t != ONE_PAGE && !spilled {
                    o.add(CAPTURER, Step::Spill(t));
                }
                o.add(WORK, Step::Handle(t));
                o.add(CAPTURER, Step::Abort(t));
            } else {
                if next_write <= WRITES {
                    o.add(WORK, Step::Begin(next_write));
                }
                if !read_done {
                    o.add(CLOSING, Step::Handle(READ));
                }
            }
            if c.reading(OWNER, A) {
                o.add(CAPTURER, Step::CaptureRelease(OWNER, A.into()));
                if status.built_txid < TOUR_TXIDS {
                    o.add(WORK, Step::CapturePass(OWNER, A.into(), false));
                    o.add(CLOSING, Step::CapturePass(OWNER, A.into(), true));
                }
                o.add(CAPTURER, Step::Checkpoint(OWNER, A.into()));
            } else {
                o.add(WORK, Step::CaptureAcquire(OWNER, A.into()));
            }
        }
        let Some(step) = o.pick(&mut rng).cloned() else {
            break;
        };
        match &step {
            Step::Begin(t) => {
                c.step(invoke_step(*t, true))?;
                next_write += 1;
                spilled = false;
            }
            Step::Handle(READ) => {
                c.step(invoke_step(READ, false))?;
                read_done = true;
            }
            Step::Spill(_) => spilled = true,
            _ => {}
        }
        c.step(step)?;
    }
    Ok(())
}

fn invoke_step(id: u64, write: bool) -> Step {
    Step::Invoke {
        node: 1,
        actor: TOUR_ACTOR.into(),
        id,
        write,
    }
}
