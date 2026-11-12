//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A Quint timer that can never fire still ends in a journaled outcome. A fuse is lit with a length past any deadline a
//! host will set, so its spark's move arms a timer no host takes, and every delivery of the spark fails, inside the real
//! commit, until the host has spent its retries. Its log must then hold a give-up, with no request asking for it, and
//! the fuse has not moved: the move a delivery kept failing never committed. Then the seed's workload runs under faults.
use super::running::{COMMITS_IN_A_RUN, Run, STEPS, ask, committed, committed_at_least, ended, started, stopped};
use super::table_workload::scripted;
use super::texts::FUSES;
use crate::Ending;
use temper_ir::limits::WAKE_SCAN_EVERY;
use temper_ir::values::{Int, Value};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Sim};

const FUSE: &str = "scripted-fuse";
/// Past the year 9999, the furthest a host will set a timer.
const PAST_ANY_DEADLINE_MS: i128 = 400_000_000_000_000;
/// How many of the elected scanner's periods the host may go on with its retries for, at a worst backoff of two minutes.
/// The wait looks once a period (`WAKE_SCAN_EVERY`, which a run's nodes scan by): the host's backoff paces the retries
/// themselves, inside it.
const MOST_MINUTES: u64 = 180;

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let length = Value::Milliseconds(Int::from_i128(PAST_ANY_DEADLINE_MS));
    let light = scripted(
        FUSE,
        "Fuse",
        "light",
        vec![("length".to_owned(), length)],
        "script-light",
    );
    let reply = ask(sim, run, seed, &light)?;
    committed(sim, seed, "light", &reply)?;
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    for _ in 0..MOST_MINUTES {
        if run.checks.seen.give_ups > 0 {
            return Ok(());
        }
        sim.pass(WAKE_SCAN_EVERY.value().0, &up, run)?;
    }
    Err(stopped(
        sim,
        seed,
        format!(
            "a spark no delivery can fire had {} fires and no give-up after {MOST_MINUTES} minutes",
            run.checks.seen.fires
        ),
    ))
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started(seed, FUSES, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed).and_then(|()| sim.run(&mut run));
    ended(&sim, went.err(), committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
