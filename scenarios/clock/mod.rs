//! A clock wait ends when it is due (C-09: the simulator injects the faults it draws and names, and nothing else). A
//! node waits on its own clock for its timers, its asks' ends, its program's sleeps during a start and the deadlines of
//! the requests its listener holds, each due at a time on that clock, as a production node's thread waits. An ordinary
//! move of the run's clock that goes past one makes it end late, a slow thread no fault declared: a start, a hold or an
//! ask that should have ended at its time ends up to a move later. A timer passed so held a healthy node's lease past
//! its end (seed 114 of `a_wait_answers_the_move_it_waits_for`, 24 November); the other waits were passed 1,422 times
//! over the dst list's scenarios on seeds 0 to 2 that day, by up to 965 ms. A step of the run's outside world on the
//! wire waits its turns of the scheduler, due a turn from now (`WaitKind::Wire`): a move past it makes a far side's
//! reply take time no fault gave it (seed 2 of `a_file_reads_back_as_it_went_in`, 24 November: a 3,936-byte read off
//! the vault's store took 60 s of the quiet phase in 1-to-64-byte pieces, the clock moving seconds a turn, and its
//! node answered 503 once its 65 s ran out).
//!
//! The suite's cluster goes through a storm of tenants and sign-ins under the seed's faults
//! (`storm::TENANTS_AND_SIGN_IN`), and then its quiet phase: its nodes restart and their programs sleep in their
//! starts, requests wait at a starting node's listener, and asks wait for their ends. No ordinary move of the clock
//! (`Move::Advance`) may go past a node's clock wait (`World::passed_waits`), and a run whose ordinary moves met
//! no such wait tested nothing. The ticks a drive takes (`Sim::pass`) are not ordinary moves, and this does not judge
//! them.
//!
//! check = "a_clock_wait_ends_when_it_is_due"
//! covers = ["C-09"]
//! route = "dst"

use crate::lists::failure_of;
use crate::suite::quiet;
use crate::suite::storm::{self, Run};
use crate::{Ending, Entry};
use temper_sim::Failure;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_clock_wait_ends_when_it_is_due",
    run: a_clock_wait_ends_when_it_is_due,
}];

pub fn a_clock_wait_ends_when_it_is_due(seed: u64) -> Ending {
    let mut run = match Run::start_for_the_storm(seed, &storm::TENANTS_AND_SIGN_IN) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = run
        .storm()
        .and_then(|()| quiet::settle(&mut run))
        .and_then(|()| on_time(&run));
    run.ended(judged.err())
}

fn on_time(run: &Run) -> Result<(), Failure> {
    let world = run.sim.world();
    let Some(passed) = world.passed_waits().first().copied() else {
        if world.waits_met() == 0 {
            return Err(failure_of(
                run,
                "nothing tested: no ordinary move of the clock met a node's clock wait".to_owned(),
            ));
        }
        return Ok(());
    };
    Err(failure_of(
        run,
        format!(
            "an ordinary move of the clock went {} ms at transition {}, past node {}'s {:?} wait, due in {} ms",
            passed.by_ms, passed.transition, passed.node, passed.kind, passed.left_ms
        ),
    ))
}
