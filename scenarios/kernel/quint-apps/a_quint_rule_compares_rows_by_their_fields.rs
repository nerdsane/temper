//! covers = ["S-VERIFY-06"]
//! route = "dst"
//!
//! Two rows compared whole in a guard or a rule mean what Quint says they mean: equal in what their type declares. A row
//! in the kernel also holds the two times the kernel keeps on it, and a move sets one of them, so a rule across moves
//! that says retiring changes nothing else has to hold of a move that changes that time too. Time passes before the
//! move, so the times do differ. A rule that really is broken still refuses: a label that changes nothing is refused
//! by the guard that compares the two rows. Then the seed's workload runs under faults.
use super::running::{COMMITS_IN_A_RUN, Run, STEPS, ask, committed, committed_at_least, ended, started, stopped};
use super::table_workload::scripted;
use super::texts::SHELVES;
use crate::Ending;
use temper_ir::values::{Int, Value};
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Sim};

const SHELF: &str = "scripted-shelf";
const SAME_LABEL: &str = "A new label changes something.";
/// Long enough that a commit's time is not its last's.
const A_WHILE_MS: u64 = 5_000;

fn label(text: &str) -> Vec<(String, Value)> {
    vec![("label".to_owned(), Value::Text(text.into()))]
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let mut made = label("top");
    made.push(("slots".to_owned(), Value::Int(Int::from_i128(3))));
    let put_up = scripted(SHELF, "Shelf", "put_up", made, "script-put-up");
    let reply = ask(sim, run, seed, &put_up)?;
    committed(sim, seed, "put_up", &reply)?;

    let same = scripted(SHELF, "Shelf", "relabel", label("top"), "script-same");
    match ask(sim, run, seed, &same)? {
        MoveReply::Refused {
            reason: RefusedFor::Guard { sentence },
        } if sentence.0 == SAME_LABEL.into() => {}
        other => {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "a label that changes nothing should be refused by \"{SAME_LABEL}\", and it answered {other:?}"
                ),
            ));
        }
    }
    let another = scripted(SHELF, "Shelf", "relabel", label("bottom"), "script-another");
    let reply = ask(sim, run, seed, &another)?;
    committed(sim, seed, "a label that changes something", &reply)?;

    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    sim.pass(A_WHILE_MS, &up, run)?;
    let retire = scripted(SHELF, "Shelf", "retire", vec![], "script-retire");
    let reply = ask(sim, run, seed, &retire)?;
    committed(sim, seed, "retire, a while after the last commit", &reply)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started(seed, SHELVES, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed).and_then(|()| sim.run(&mut run));
    ended(&sim, went.err(), committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
