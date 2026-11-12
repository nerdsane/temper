//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A Quint timer fires with nothing else happening. Loading a parcel arms its attempt, time passes with no request,
//! and the move only the attempt's own time can make commits, a guard that a request can't pass having let it through.
//! It arms the next attempt, so each fire goes on to the next. Then the seed's workload runs under faults with those
//! timers live, each fire held to the step on the records before it.
use super::running::{COMMITS_IN_A_RUN, Run, STEPS, ask, committed, committed_at_least, ended, started, stopped};
use super::table_workload::scripted;
use super::texts::PARCELS;
use crate::Ending;
use temper_ir::values::{Int, Value};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Sim};

const PARCEL: &str = "timed-parcel";
/// Past two of its attempts, which are due 40 seconds apart.
const WATCHED_MS: u64 = 90_000;

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let booked = vec![
        ("weight".to_owned(), Value::Int(Int::from_i128(5))),
        ("note".to_owned(), Value::Text("fragile".into())),
        ("insured".to_owned(), Value::Bool(false)),
    ];
    let book = scripted(PARCEL, "Parcel", "book", booked, "script-book");
    let reply = ask(sim, run, seed, &book)?;
    committed(sim, seed, "book", &reply)?;
    let load = scripted(PARCEL, "Parcel", "load", vec![], "script-load");
    let reply = ask(sim, run, seed, &load)?;
    committed(sim, seed, "load", &reply)?;
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    sim.pass(WATCHED_MS, &up, run)?;
    if run.checks.seen.fires < 2 {
        return Err(stopped(
            sim,
            seed,
            format!("two attempts were due and {} fired", run.checks.seen.fires),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started(seed, PARCELS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed).and_then(|()| sim.run(&mut run));
    ended(&sim, went.err(), committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
