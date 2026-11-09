//! covers = ["S-CLUSTER-03"]
//! route = "dst"
//!
//! Ready means recovered, per actor. v1's health check said 200 while every call got 401 (L2-182) and while the actor
//! was stopped. Orders are held with a timer armed, and every node dies, some seeds past when the timers fall due. A
//! read comes the moment the nodes are back, before anything has recovered, and then the seed's faults go on with a
//! workload.
//!
//! On every transition, a caller's request runs only on a holder its node reports ready, and an actor is reported
//! ready only with its first snapshot stored and every arming its log leaves live loaded. A read that came early waits
//! for the ready actor's answer and sees everything answered before the nodes died. A fire runs as the principal that
//! armed it.
use super::starting::{
    EXPIRY_MS, Heard, IDLE_MS, NODES, PAST_ANY_LEASE_MS, Run, commits_in, move_of, name, read_of, scripted, the_agent,
    the_table,
};
use crate::Ending;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::outcome::ReadOutcome;
use temper_sim::{Event, Failure, Options, Request, Schedule, Step};
use temper_step::TransitionTable;

#[derive(Debug)]
pub struct StartsApp;
impl MoveTable for StartsApp {
    fn table() -> TransitionTable {
        the_table()
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-orders".to_owned(),
            control_position: 1,
        }
    }
}
type Orders = MachineFrom<StartsApp>;
type Script = Run<Orders>;

const HELD: [&str; 3] = ["r1", "r2", "r3"];
/// How long every node stays down: from before anything is due to after everything is.
const DOWN_MS: [u64; 2] = [1_000, 90_000];
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 40;
/// Past any due time here, through a scan and its backoff.
const WATCHED_MS: u64 = 20 * 60_000;

fn script(run: &mut Script) -> Result<(), Failure> {
    let mut last_answered = Vec::new();
    for (from, order) in NODES.into_iter().zip(HELD) {
        run.committed(from, order, "Hold")?;
        last_answered.push(run.committed(from, order, "Note")?);
    }
    for node in NODES {
        run.sim.apply(Step::Crash(node), &mut run.heard)?;
    }
    let down = DOWN_MS[Schedule::stream(run.seed, "down").choose(DOWN_MS.len())];
    run.sim.pass(down, &[], &mut run.heard)?;
    for node in NODES {
        run.sim.apply(Step::Boot(node), &mut run.heard)?;
    }
    for (order, position) in HELD.into_iter().zip(&last_answered) {
        let outcome = run.read(NODES[0], order)?;
        let reflects = match &outcome {
            ReadOutcome::Found { reflects, .. } => reflects.position,
            other => return run.fail(format!("{order} was read as the nodes came back and told {other:?}")),
        };
        if reflects < Some(*position) {
            return run.fail(format!(
                "{order} answered {position} before the nodes died, and a read as they came back reflects {reflects:?}"
            ));
        }
    }
    for order in HELD {
        if !run.is_ready(order) {
            return run.fail(format!(
                "{order} answered a read and no node reports it ready: {:?}",
                run.statuses(order)
            ));
        }
    }

    for at in 0..WORKLOAD {
        let order = HELD[at % HELD.len()];
        run.heard.sends(Request {
            actor: order.to_owned(),
            body: move_of("Note", order, &format!("work-{at}")),
        });
    }
    run.sim.run(&mut run.heard)?;
    run.sim.quiet(&mut run.heard)?;
    if run.heard.ready_seen() < HELD.len() {
        return run.fail(format!("{} starts were seen ready: nothing tested", run.heard.ready_seen()));
    }

    run.pass(WATCHED_MS)?;
    for order in HELD {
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
            return run.fail(format!("{order} fired as {:?}, and was armed by the agent", fire.principal));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: PAST_ANY_LEASE_MS.max(IDLE_MS),
        ..Options::default()
    };
    scripted::<Orders>(seed, options, Heard::holding_ready_to_its_word(), script)
}
