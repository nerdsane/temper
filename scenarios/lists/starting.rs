//! What the lists scenarios that restart every node share: every node stopped and booted again as a deploy restarts
//! them, a list or a read asked until one is answered, and the run's clock taken past a start's index passes.

use super::{WAIT_SET, Waits, failure_of, got, read_one};
use crate::suite::front;
use crate::suite::storm::Run;
use temper_ir::limits::{INDEX_PASS_AFTER_START, INDEX_PASS_EVERY};
use temper_sim::{Failure, Step};

/// How long on the run's clock past a start a pass may take to list the store and ask what it found behind.
pub(super) const A_PASS_MS: u64 = 60_000;
/// How many steps of the run go by between looks at its clock.
pub(super) const BETWEEN_LOOKS: usize = 60;
/// How many looks in a row the run's clock may stand still before a scenario says the run stopped: a take-up of the
/// waits and a node's turns over them can take one look's steps with no time, and the clock goes on after.
pub(super) const STILL_LOOKS: usize = 20;
/// How many tries a read or a list gets after a start before a scenario says no node answered it.
pub(super) const TRIES: usize = 20;

/// Every node stopped and booted again, one after another, as a deploy restarts them, each stop as sudden as the
/// simulator's own restart's (`Sim::restart_holding_open_files`).
pub(super) fn restarted(run: &mut Run) -> Result<(), Failure> {
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    for node in nodes {
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
    }
    run.drain()
}

/// One single read of this wait answered, which takes it up under a new epoch if no node holds it.
pub(super) fn read(run: &mut Run, waits: &Waits, id: &str, start: usize) -> Result<(), Failure> {
    for _ in 0..TRIES {
        if read_one(run, waits, id)?.is_some() {
            return Ok(());
        }
        run.steps(BETWEEN_LOOKS)?;
    }
    Err(failure_of(
        run,
        format!("after start {start}, a read of {id} was not answered in {TRIES} tries"),
    ))
}

/// One list of the waits answered, as many of them as `top` asks for, and its answer's body.
pub(super) fn listed(run: &mut Run, waits: &Waits, top: usize, start: usize) -> Result<String, Failure> {
    let path = format!("/apps/{}/tdata/{WAIT_SET}?$top={top}", waits.app);
    for _ in 0..TRIES {
        if let Some(answer) = got(run, waits, &path)?.filter(front::done) {
            return Ok(String::from_utf8_lossy(&answer.body).into_owned());
        }
        run.steps(BETWEEN_LOOKS)?;
    }
    Err(failure_of(
        run,
        format!("after start {start}, no list was answered in {TRIES} tries"),
    ))
}

/// The run's clock past this start's first pass and one whole period of them, with time for each to end.
pub(super) fn past_its_passes(run: &mut Run, start: usize) -> Result<(), Failure> {
    let wait = INDEX_PASS_AFTER_START
        .value()
        .0
        .saturating_add(INDEX_PASS_EVERY.value().0)
        .saturating_add(A_PASS_MS);
    let until = run.sim.world().elapsed_ms().saturating_add(wait);
    let mut still = 0;
    while run.sim.world().elapsed_ms() < until {
        let before = run.sim.world().elapsed_ms();
        run.steps(BETWEEN_LOOKS)?;
        still = if run.sim.world().elapsed_ms() == before {
            still + 1
        } else {
            0
        };
        if still >= STILL_LOOKS {
            return Err(failure_of(
                run,
                format!("the run's clock stood still for {still} looks after start {start}"),
            ));
        }
    }
    run.drain()
}
