//! covers = ["S-COMMIT-05"]
//! route = "dst"
//!
//! Replay under a workload from the seed and the seed's faults, recovery included, with the second bundle deployed at a
//! point the seed picks, through the app's control actor, each step of it one of the workload's requests, so that some
//! holders rebuild under a newer bundle what an older one stored, and timers armed under one fire under the other. Each
//! restore and each node's view keeps [`Truth`]'s rules: a fire takes who it acts as and what it carries from the
//! commit that armed it, under a cause of its own that names that commit, and what a read found is what the commits of
//! every later restore stored, up to the position it names, with what none of them stored read as its declared default,
//! one way, whichever bundle served it (L2-080, L2-081, L2-089). Once the faults end, a deploy they left short of
//! moving the pointer goes on until it has, and each order is rebuilt twice more, so what the second bundle's machine
//! read is held to a restore. Whether every node then serves the second bundle is the barrier's answer, which the
//! workload asks for and counts, and this doesn't require: on a cluster whose actors sit on other nodes `AnswerOf`
//! says `Waiting` for good until `cluster-and-barrier` (docs/NOT-WIRED.md), so S-COMMIT-05 is held here on the pointer
//! that moved, not on that answer.
//!
//! Before the faults, one order arms a timer, so that a fire comes whatever the workload manages, and one is opened,
//! shipped and left alone, so that what the first bundle stored meets the second bundle's machine with nothing written
//! since, and the second bundle would end that move elsewhere.
use super::shipping::both_bundles;
use super::truth::{Run, Tally, Truth, over_runs, under_faults, write};
use crate::Ending;
use temper_sim::{Failure, Options, Schedule};

/// A few runs, so that one seed's quiet does not leave a fire or a rebuild untried.
const RUNS: u64 = 4;
const STEPS: usize = 2_500;
/// How many draws go by, at least and at most past that, before the second bundle is deployed.
const DRAWS_FIRST: u64 = 5;
const DRAWS_PAST_THAT: usize = 40;
const TIMED: &str = "timed";
const KEPT: &str = "kept";

fn drive(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.committed(1, TIMED, &write("Open", TIMED, 1))?;
    run.committed(1, TIMED, &write("Arm", TIMED, 2))?;
    run.committed(1, KEPT, &write("Open", KEPT, 3))?;
    run.committed(1, KEPT, &write("Ship", KEPT, 4))?;
    run.checks.draws_on_the_orders_too();
    run.checks.leaves_alone(KEPT);
    run.under_the_seeds_faults(STEPS)?;
    run.deploy_goes_on()?;
    run.last_look()?;
    run.rebuilt_twice()
}

fn enough(told: &Tally) -> Result<(), String> {
    let missing = if told.deployed == 0 {
        "no deploy of the second bundle moved the app's pointer"
    } else if told.fires_applied + told.fires_refused == 0 {
        "no fire came"
    } else if told.folds_checked == 0 {
        "no restore held a read to what its commits stored"
    } else if told.defaults_read == 0 {
        "no read gave a default no commit stored"
    } else {
        return Ok(());
    };
    Err(missing.to_owned())
}

fn deploying(seed: u64) -> Truth {
    let drawn = Schedule::stream(seed, "second bundle").choose(DRAWS_PAST_THAT);
    Truth::deploying_after(DRAWS_FIRST + u64::try_from(drawn).unwrap_or(0))
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS,
        bundle: Some(both_bundles()),
        ..under_faults()
    };
    over_runs(seed, RUNS, &options, deploying, drive, enough)
}
