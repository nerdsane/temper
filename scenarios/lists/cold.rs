//! A list asked right after a restart is answered in time (S-READ-04, t-v2-cold-listing). On a production node, 28 November, the
//! Forum's filtered list of its few hundred posts went unanswered past the proxy's 20 s for the first ~2 minutes after
//! each node start, and answered in under half a second after.
//!
//! The waits app is installed by the storm's own setup with the seed's faults held, which then begin
//! (`Run::start_set_up_before_the_faults`, decision 207), and the faults stop at once (`Sim::quiet`): how long a list
//! takes is what it costs when every ask is answered. `RECORDS` waits are opened and settled, so no timer of theirs
//! moves them, and none has been passed over by the index since it moved. The store is made slow (`Step::SlowStore`,
//! 170 to 300 ms an upload), and every node is stopped and booted again, as a deploy restarts them. Then a filtered,
//! ordered list of the waits is asked at one node's front, once, every `EVERY_MS` on the run's clock for `WATCH_MS`:
//! past the start's first index pass, which asks every one of the waits for its rows. The break: a list that took more
//! than `BOUND_MS` on the run's clock, answered or not. Each list's time is said.
//!
//! check = "a_list_after_a_restart_is_answered_in_time"
//! covers = ["S-READ-04"]
//! route = "dst"

use super::starting::restarted;
use super::{WAIT_SET, Waits, failure_of, moved, waits_of};
use crate::Ending;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use temper_sim::{Failure, Step};

/// How many waits the app holds when its nodes restart: the Forum's few hundred posts.
const RECORDS: usize = 200;
/// The time between two lists, on the run's clock.
const EVERY_MS: u64 = 2_000;
/// How long after the restart lists are asked: past the start's first index pass and its batches.
const WATCH_MS: u64 = 150_000;
/// The longest a list may take: the proxy in front of a node gives its caller up at 20 s.
const BOUND_MS: u64 = 20_000;

pub fn a_list_after_a_restart_is_answered_in_time(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = in_time(&mut run, seed);
    run.ended(judged.err())
}

fn in_time(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for at in 0..RECORDS {
        let id = format!("cl-{seed}-{at}");
        moved(run, &waits, (&id, "open"), &format!("{id}-open"))?;
        moved(run, &waits, (&id, "settle"), &format!("{id}-settle"))?;
    }
    run.drain()?;
    run.apply(Step::SlowStore(seed))?;
    restarted(run)?;
    let Some(node) = run.sim.world().nodes().first().map(temper_sim::NodeView::id) else {
        return Err(failure_of(run, "nothing tested: the run has no node".to_owned()));
    };
    let path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=status%20eq%20'Settled'&$orderby=id%20desc&$top=6",
        waits.app
    );
    let began = run.sim.world().elapsed_ms();
    let (mut took, mut over) = (vec![], vec![]);
    while run.sim.world().elapsed_ms().saturating_sub(began) < WATCH_MS {
        let at = run.sim.world().elapsed_ms();
        let from_step = run.sim.took(|_| true);
        let answer = run.once_at_a_front(node, signed(&waits, &path, at))?;
        let ms = run.sim.world().elapsed_ms().saturating_sub(at);
        let status = answer.map(|answer| answer.status);
        let loaded: Vec<(u64, usize)> = run.sim.loaded_on_each_node();
        let said = run.sim.node_said().len();
        let probes: Vec<&str> = [
            "execution: handler held back by a full log",
            "execution: loads held at the loading limit",
            "execution: node full, loads wait for room",
            "execution: load waited behind leftover work",
            "execution: log became resettable",
        ]
        .into_iter()
        .filter(|path| run.sim.reached(path))
        .collect();
        eprintln!("note: seed {seed}: probes so far {probes:?}");
        eprintln!("note: seed {seed}: list at +{} ms took {ms} ms, {status:?}; loaded {loaded:?}; {said} lines said", at.saturating_sub(began));
        if ms > 1_500 {
            eprintln!("note: seed {seed}: steps of the list at +{}: {}", at.saturating_sub(began), steps_since(run, from_step));
        }
        took.push((at.saturating_sub(began), ms, status));
        if ms > BOUND_MS || status != Some(200) {
            over.push((at.saturating_sub(began), ms, status));
        }
        let every = run.swarm.nodes.clone();
        let left = EVERY_MS.saturating_sub(ms);
        run.sim.pass(left, &every, &mut run.judge)?;
    }
    for (on, line) in run.sim.node_said().iter().filter(|(_, line)| line.contains("index") || line.contains("pointers")) {
        eprintln!("note: seed {seed}: node {on} said {line}");
    }
    eprintln!("note: seed {seed}: lists at node {node} after the restart, (ms after it, ms taken, status): {took:?}");
    if took.iter().all(|(_, _, status)| *status != Some(200)) {
        return Err(failure_of(
            run,
            format!("nothing tested: no list was answered in {WATCH_MS} ms after the restart: {took:?}"),
        ));
    }
    let late: Vec<_> = over.iter().filter(|(_, ms, _)| *ms > BOUND_MS).collect();
    if late.is_empty() {
        return Ok(());
    }
    Err(failure_of(
        run,
        format!(
            "{} of {} lists after a restart took more than {BOUND_MS} ms (ms after it, ms taken, status): {late:?}",
            late.len(),
            took.len()
        ),
    ))
}

/// A GET of this path by the tenant's first person, signed now.
fn signed(waits: &Waits, path: &str, now_ms: u64) -> temper_api::ApiRequest {
    let subject = person_of(0, &waits.made.tenant);
    let credential = waits.made.issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
    front::get(path, Some(&credential))
}

/// What the run's steps since this one were, by kind, with the time they let pass and the actors' captures named.
fn steps_since(run: &Run, from: usize) -> String {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    let (at, kinds, seq) = (Cell::new(0_usize), RefCell::new(BTreeMap::<String, u64>::new()), RefCell::new(vec![]));
    let mut advanced = 0_u64;
    let steps = RefCell::new(vec![]);
    run.sim.took(|step| {
        let n = at.get();
        at.set(n + 1);
        if n >= from {
            steps.borrow_mut().push(step.clone());
        }
        false
    });
    for step in steps.into_inner() {
        let line = format!("{step:?}");
        let kind = line.split(['(', ' ', '{']).next().unwrap_or_default().to_owned();
        *kinds.borrow_mut().entry(kind.clone()).or_default() += 1;
        match &step {
            Step::Advance(ms) => advanced += ms,
            Step::Capture(..) | Step::Checkpoint(..) | Step::Close(..) | Step::Timer(..) | Step::Claim(..) => {
                let short: String = line.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect();
                seq.borrow_mut().push(format!("{advanced}:{short}"));
            }
            _ => {}
        }
    }
    let seq = seq.into_inner();
    let head: Vec<&String> = seq.iter().take(80).collect();
    format!("advanced {advanced} ms, kinds {:?}, seq {head:?}", kinds.into_inner())
}
