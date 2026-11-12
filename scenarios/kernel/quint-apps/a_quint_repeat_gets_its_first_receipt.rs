//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A repeat of a Quint move gets its first receipt. A script commits a first move and a later one, repeats each under
//! its key and is told the first position each time, with nothing more in the log. Then the seed's workload repeats
//! what it sent under the seed's faults, each one under the same key and with the same body, and on every transition
//! a key sits in one commit of a log and is never answered with two positions. A key refused has committed nothing,
//! so it may still commit, and once one has committed it is never refused again.
use super::running::{COMMITS_IN_A_RUN, Run, STEPS, ask, committed, committed_at_least, ended, started, stopped};
use super::table_workload::scripted;
use super::texts::PARCELS;
use crate::Ending;
use temper_ir::values::{Int, Value};
use temper_kernel::commit::MoveReply;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

const PARCEL: &str = "repeated-parcel";

fn twice(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    (action, input, key): (&str, Vec<(String, Value)>, &str),
) -> Result<(), Failure> {
    let asked = scripted(PARCEL, "Parcel", action, input, key);
    let first = ask(sim, run, seed, &asked)?;
    let position = committed(sim, seed, action, &first)?;
    let again = ask(sim, run, seed, &asked)?;
    if again != (MoveReply::Replayed { position }) {
        return Err(stopped(
            sim,
            seed,
            format!("{action} committed at {position} and its repeat answered {again:?}"),
        ));
    }
    Ok(())
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let booked = vec![
        ("weight".to_owned(), Value::Int(Int::from_i128(5))),
        ("note".to_owned(), Value::Text("fragile".into())),
        ("insured".to_owned(), Value::Bool(false)),
    ];
    twice(sim, run, seed, ("book", booked, "script-book"))?;
    let weighed = vec![("weight".to_owned(), Value::Int(Int::from_i128(7)))];
    twice(sim, run, seed, ("reweigh", weighed, "script-weigh"))
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started(seed, PARCELS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed).and_then(|()| sim.run(&mut run));
    ended(&sim, went.err(), committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
