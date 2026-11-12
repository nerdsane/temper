//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! A guard that reads a child's table by the id `child_id` gives means what Quint says it means. `child_id` starts from
//! its parent's id and a child's table is keyed by its own type's ids, and they are the same id. So printing a label
//! under a part it has already is refused by the guard, in the guard's own sentence, and not by the spawn that would
//! have gone on to write over it. A label under a new part still prints. Then the seed's workload runs under faults.
use super::running::{COMMITS_IN_A_RUN, Run, STEPS, ask, committed, committed_at_least, ended, started, stopped};
use super::table_workload::scripted;
use super::texts::PARCELS;
use crate::Ending;
use temper_ir::values::{Int, Value};
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

const PARCEL: &str = "labelled-parcel";
const NEW_LABEL: &str = "It is a new label.";

fn part(part: &str) -> Vec<(String, Value)> {
    vec![("part".to_owned(), Value::Text(part.into()))]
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
    let first = scripted(PARCEL, "Parcel", "print_label", part("first"), "script-first");
    let reply = ask(sim, run, seed, &first)?;
    committed(sim, seed, "a first label", &reply)?;
    let again = scripted(PARCEL, "Parcel", "print_label", part("first"), "script-again");
    match ask(sim, run, seed, &again)? {
        MoveReply::Refused {
            reason: RefusedFor::Guard { sentence },
        } if sentence.0 == NEW_LABEL.into() => {}
        other => {
            return Err(stopped(
                sim,
                seed,
                format!("a label under a part it has should be refused by \"{NEW_LABEL}\", and it answered {other:?}"),
            ));
        }
    }
    let second = scripted(PARCEL, "Parcel", "print_label", part("second"), "script-second");
    let reply = ask(sim, run, seed, &second)?;
    committed(sim, seed, "a label under another part", &reply)?;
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
