//! covers = ["S-CLUSTER-03"]
//! route = "dst"
//!
//! Ready means recovered, per actor. v1's health check said 200 while every call got 401 (L2-182) and while the actor
//! was stopped. Orders are held with a timer armed, and every node dies, some seeds past when the timers fall due. A
//! read comes the moment the nodes are back, before anything has recovered, and the seed's faults and a workload run
//! from there, through the recovery and past it, on nodes with the seam on.
//!
//! On every transition, a caller's request runs only on a holder its node reports ready, and an actor is reported
//! ready only with its first snapshot stored, every arming its log leaves live loaded and a read through the read door
//! that answered found, which is what these orders' logs hold. A start that fails says so as a fault can: a disk
//! that fails is no corrupt record. A read that came early waits for the ready actor's answer or its typed failure, and
//! sees everything answered before the nodes died. A fire runs as the principal that armed it.
use super::starting::{
    EXPIRY_MS, Heard, NODES, Orders, Run, an_order, commits_in, move_of, name, orders_on_the_seam, read_of, scripted,
    the_agent,
};
use crate::Ending;
use temper_kernel::outcome::ReadOutcome;
use temper_kernel::start::ReadAnswer;
use temper_sim::{Event, Failure, Request, Schedule};

type Script = Run<Orders>;

const HELD: [&str; 3] = ["r1", "r2", "r3"];
/// How long every node stays down: from before anything is due to after everything is.
const DOWN_MS: [u64; 2] = [1_000, 90_000];
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 40;
/// Past any due time here, through a scan and its backoff.
const WATCHED_MS: u64 = 20 * 60_000;

fn script(run: &mut Script) -> Result<(), Failure> {
    let held = HELD.map(an_order);
    let mut last_answered = Vec::new();
    for (from, order) in NODES.into_iter().zip(&held) {
        run.committed(from, order, "Hold")?;
        last_answered.push(run.committed(from, order, "Note")?);
    }
    run.every_node_dies()?;
    for (order, position) in held.iter().zip(&last_answered) {
        run.heard.reads_as(order, ReadAnswer::Found);
        run.heard.answered(order, *position);
    }
    let down = DOWN_MS[Schedule::stream(run.seed, "down").choose(DOWN_MS.len())];
    run.every_node_boots_after(down)?;
    for order in &held {
        run.send_now(NODES[0], order, &read_of(order))?;
    }
    for at in 0..WORKLOAD {
        let order = &held[at % held.len()];
        run.heard.sends(Request {
            actor: order.clone(),
            body: move_of("Note", order, &format!("work-{at}")),
        });
    }
    run.under_the_seeds_faults()?;

    for (order, position) in held.iter().zip(&last_answered) {
        let outcome = run.read(NODES[0], order)?;
        let reflects = match &outcome {
            ReadOutcome::Found { reflects, .. } => reflects.position,
            other => return run.fail(format!("{order} was read once the faults ended and told {other:?}")),
        };
        if reflects < Some(*position) {
            return run.fail(format!(
                "{order} answered {position} before the nodes died, and a read since reflects {reflects:?}"
            ));
        }
        if !run.is_ready_on(order, ReadAnswer::Found) {
            return run.fail(format!(
                "{order} answered a read and no node reports it ready on a read that found it: {:?}",
                run.statuses(order)
            ));
        }
    }
    if run.heard.ready_seen() < held.len() {
        return run.fail(format!(
            "{} starts were seen ready: nothing tested",
            run.heard.ready_seen()
        ));
    }

    run.pass(WATCHED_MS)?;
    for order in &held {
        let ended = run.ask(NODES[0], order, &read_of(order))?;
        if !matches!(ended, Event::Answered { .. }) {
            return run.fail(format!("{order} was read after the faults and ended as {ended:?}"));
        }
        let rows = run.rows_of(order)?;
        let commits = commits_in(&rows).or_else(|why| run.fail(why))?;
        let expired = commits.iter().find(|commit| commit.action == name("Expire"));
        let Some(fire) = expired else {
            return run.fail(format!(
                "{order} was due {EXPIRY_MS} ms after it was armed, and {} ms in it has not fired",
                run.sim.world().elapsed_ms()
            ));
        };
        if fire.principal != the_agent() {
            return run.fail(format!(
                "{order} fired as {:?}, and was armed by the agent",
                fire.principal
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<Orders>(seed, orders_on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
