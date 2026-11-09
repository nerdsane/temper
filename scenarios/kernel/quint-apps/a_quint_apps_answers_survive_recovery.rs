//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! An answer never claims more than the kernel knows: a commit a Quint move was answered with is in every later
//! restore of its actor, on whichever holder and whatever the seed's faults did. Each restore is read as it happens.
//! At the end of the run every node dies, and with the faults still on each client asks all over again what it asked,
//! under the key it had, so that each actor comes back on a fresh holder and each commit an answer named gets its
//! first receipt from what that holder restored. The faults then end, and the clients must settle.
use super::running::{COMMITS_IN_A_RUN, Run, STEPS, committed_at_least, ended, started};
use super::texts::PARCELS;
use crate::Ending;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Sim, Step};

fn every_node_dies_and_comes_back(sim: &mut Sim<ServedMachine>, run: &mut Run) -> Result<(), Failure> {
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    for node in up {
        sim.apply(Step::Crash(node), run)?;
    }
    run.checks.restored.clear();
    let asked = run.asked().to_vec();
    run.ask_again(asked);
    run.finish();
    sim.run(run)?;
    sim.faults_end();
    sim.run(run)
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started(seed, PARCELS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = sim
        .run(&mut run)
        .and_then(|()| every_node_dies_and_comes_back(&mut sim, &mut run));
    let last = committed_at_least(&run.checks, COMMITS_IN_A_RUN).and_then(|()| {
        if !run.settled() {
            Err(format!(
                "the faults ended, and the clients never settled: {:?}",
                run.tally()
            ))
        } else if !run.checks.all_back() {
            Err("after every node died, an actor an answer named never came back on a fresh holder".to_owned())
        } else {
            Ok(())
        }
    });
    ended(&sim, went.err(), last)
}
