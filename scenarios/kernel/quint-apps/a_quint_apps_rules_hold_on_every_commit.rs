//! covers = ["S-VERIFY-06"]
//! route = "dst"
//!
//! A Quint app's own rules, as its table generates a check from each, hold of every commit a log shows, read again
//! from what the log folds to and not from what the move computed. First a script makes each rule the thing that
//! refuses: a weight the guard lets through is refused by the rule on one record, and a count of attempts the guard
//! lets through is refused by the rule across moves, each naming its rule. Then the seed's workload runs under faults.
use super::running::{COMMITS_IN_A_RUN, Run, STEPS, ask, committed, committed_at_least, ended, started, stopped};
use super::table_workload::scripted;
use super::texts::PARCELS;
use crate::Ending;
use temper_ir::values::{Int, Value};
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

const PARCEL: &str = "scripted-parcel";

fn number(key: &str, value: i128) -> Vec<(String, Value)> {
    vec![(key.to_owned(), Value::Int(Int::from_i128(value)))]
}

fn must_be_broken(sim: &Sim<ServedMachine>, seed: u64, reply: &MoveReply, rule: &str) -> Result<(), Failure> {
    match reply {
        MoveReply::Refused {
            reason: RefusedFor::RuleBroken { rule: broke, .. },
        } if broke.as_str() == rule => Ok(()),
        other => Err(stopped(
            sim,
            seed,
            format!("the rule {rule} should have refused this, and it answered {other:?}"),
        )),
    }
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let booked = vec![
        ("weight".to_owned(), Value::Int(Int::from_i128(5))),
        ("note".to_owned(), Value::Text("fragile".into())),
        ("insured".to_owned(), Value::Bool(false)),
    ];
    let book = scripted(PARCEL, "Parcel", "book", booked, "script-book");
    let reply = ask(sim, run, seed, &book)?;
    committed(sim, seed, "book", &reply)?;

    let weigh = scripted(PARCEL, "Parcel", "reweigh", number("weight", -1), "script-weigh");
    let reply = ask(sim, run, seed, &weigh)?;
    must_be_broken(sim, seed, &reply, "weight_is_positive")?;

    let raise = scripted(PARCEL, "Parcel", "revise", number("attempts", 3), "script-raise");
    let reply = ask(sim, run, seed, &raise)?;
    committed(sim, seed, "a higher count of attempts", &reply)?;

    let lower = scripted(PARCEL, "Parcel", "revise", number("attempts", 1), "script-lower");
    let reply = ask(sim, run, seed, &lower)?;
    must_be_broken(sim, seed, &reply, "attempts_never_fall")?;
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
