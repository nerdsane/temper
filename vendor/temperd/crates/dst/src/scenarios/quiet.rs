//! The quiet phase that ends a `storm`'s faults. The nodes left running must finish what
//! they started and serve every actor again, with no live node restarted. A wedged node
//! that is still up fails here, before `recover` kills every node and hides it.
use super::{ACTORS, Call, Cluster, Schedule, Step, StormKind, Swarm, timer_steps};
use std::cell::Cell;

/// The most steps one wait may take, whatever its time budget allows.
const QUIET_STEPS: usize = 20_000;

/// Paused nodes resume and the faults stop. Then every reply handled on an activation that
/// still runs is released, and each actor takes a write, each within 12 leases plus twice
/// the widest skew.
pub(super) fn quiet(
    c: &mut Cluster,
    swarm: &Swarm<StormKind>,
    rng: &mut Schedule,
    next_call: &mut u64,
) -> Result<(), String> {
    for &n in &swarm.nodes {
        if c.paused(n) {
            c.step(Step::Resume(n))?;
        }
    }
    let budget = 12 * swarm.timing.lease_ms + 2 * swarm.max_skew_ms;
    drive_until(
        c,
        budget,
        |c| unreleased(c).is_empty() && c.io_steps().is_empty(),
        |c| format!("replies {:?} were not released", unreleased(c)),
        |c| quiet_step(c, swarm, rng, vec![]),
    )?;
    c.coverage
        .insert("every handled reply left after the faults stopped");
    for actor in ACTORS {
        serve(c, swarm, rng, actor, next_call, budget)?;
    }
    c.coverage
        .insert("every actor served after the faults stopped");
    Ok(())
}

/// Take `step` until `done` holds. If the time budget or the step limit runs out first,
/// fail with what `missing` says is still missing.
fn drive_until(
    c: &mut Cluster,
    budget: u64,
    done: impl Fn(&Cluster) -> bool,
    missing: impl Fn(&Cluster) -> String,
    mut step: impl FnMut(&mut Cluster) -> Result<(), String>,
) -> Result<(), String> {
    let deadline = c.elapsed_ms() + budget;
    for _ in 0..QUIET_STEPS {
        if done(c) {
            return Ok(());
        }
        if c.elapsed_ms() > deadline {
            return Err(format!(
                "{} within {budget} ms after the faults stopped",
                missing(c)
            ));
        }
        step(c)?;
    }
    if done(c) {
        return Ok(());
    }
    Err(format!("{} within {QUIET_STEPS} quiet steps", missing(c)))
}

/// Replies handled on an activation that still runs on a live node, and not yet released.
fn unreleased(c: &Cluster) -> Vec<u64> {
    c.audit
        .calls
        .iter()
        .filter(|(_, call)| call.reply().is_none())
        .filter_map(|(id, call)| {
            let (a, _) = call.handled_view()?;
            let current = c.live(a.holder.node) && c.activation(a.holder.node, &a.actor) == Some(a);
            current.then_some(*id)
        })
        .collect()
}

/// One write to `actor`, acknowledged by whichever running node serves it. A node claims
/// it when nobody does. A write whose node loses the actor is sent again under a new id.
fn serve(
    c: &mut Cluster,
    swarm: &Swarm<StormKind>,
    rng: &mut Schedule,
    actor: &str,
    next_call: &mut u64,
    budget: u64,
) -> Result<(), String> {
    let sent: Cell<Option<u64>> = Cell::new(None);
    drive_until(
        c,
        budget,
        |c| {
            let Some(id) = sent.get() else { return false };
            if c.audit.call(id).and_then(Call::reply).is_some() {
                return true;
            }
            if c.audit.call(id).is_some_and(|call| lost(c, actor, call)) {
                sent.set(None);
            }
            false
        },
        |_| format!("{actor} took no write"),
        |c| {
            if sent.get().is_some() {
                return quiet_step(c, swarm, rng, vec![]);
            }
            let server = swarm
                .nodes
                .iter()
                .copied()
                .find(|n| !c.paused(*n) && c.view(*n, actor).is_some());
            if let Some(node) = server {
                let id = *next_call;
                *next_call += 1;
                sent.set(Some(id));
                return c.step(Step::Invoke {
                    node,
                    actor: actor.into(),
                    id,
                    write: true,
                });
            }
            let claims = swarm
                .nodes
                .iter()
                .filter(|n| c.live(**n) && !c.paused(**n) && c.activation(**n, actor).is_none())
                .map(|n| Step::Claim(*n, actor.into()))
                .collect();
            quiet_step(c, swarm, rng, claims)
        },
    )
}

/// The node a write went to no longer holds the activation that would answer it.
fn lost(c: &Cluster, actor: &str, call: &Call) -> bool {
    match call.handled_view() {
        None => c.view(call.node, actor).is_none() && !c.paused(call.node),
        Some((a, _)) => c.activation(a.holder.node, actor) != Some(a),
    }
}

/// One step with no faults: I/O, a handler, or a restart of a node that is down or stopped.
/// With none of those, a due timer, time moving to the next wakeup, or one of `extra`, which
/// are a client's retries: offered only then, so that time moves while a retry is refused.
fn quiet_step<K>(
    c: &mut Cluster,
    swarm: &Swarm<K>,
    rng: &mut Schedule,
    extra: Vec<Step>,
) -> Result<(), String> {
    let mut options = c.io_steps();
    for (id, call) in &c.audit.calls {
        let here = !c.paused(call.node) && c.view(call.node, &call.actor).is_some();
        let free = c.running(call.node, &call.actor).is_none_or(|r| r == *id);
        if call.pending() && here && free {
            options.push(Step::Handle(*id));
        }
    }
    for &n in &swarm.nodes {
        if !c.booted(n) {
            options.push(Step::Boot(n));
        } else if c.stopped(n) {
            options.push(Step::Crash(n));
        } else if !c.paused(n) {
            // A close whose final snapshot is stored finishes, as Execution would finish it.
            for actor in ACTORS.into_iter().filter(|a| c.closed(n, a)) {
                options.push(Step::Evict(n, actor.into()));
                options.push(Step::Handoff(n, actor.into()));
            }
        }
    }
    if options.is_empty() {
        options = timer_steps(c);
        if options.is_empty() {
            options.push(Step::Advance(100));
        }
        options.extend(extra);
    }
    c.step(options[rng.choose(options.len())].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test, because a `Cluster` owns SQLite's process-wide state.
    #[test]
    fn a_wait_fails_when_its_steps_or_its_time_run_out_and_passes_when_done() {
        let mut c = Cluster::new();
        let never = |_: &Cluster| false;
        let what = |_: &Cluster| "nothing".to_owned();
        let still = |c: &mut Cluster| c.step(Step::Advance(0));
        let err = drive_until(&mut c, 1_000, never, what, still).unwrap_err();
        assert_eq!(err, format!("nothing within {QUIET_STEPS} quiet steps"));

        let tick = |c: &mut Cluster| c.step(Step::Advance(100));
        let err = drive_until(&mut c, 1_000, never, what, tick).unwrap_err();
        assert_eq!(err, "nothing within 1000 ms after the faults stopped");

        let start = c.elapsed_ms();
        let done = move |c: &Cluster| c.elapsed_ms() >= start + 300;
        drive_until(&mut c, 1_000, done, what, tick).unwrap();
        assert_eq!(c.elapsed_ms(), start + 300);
    }
}
