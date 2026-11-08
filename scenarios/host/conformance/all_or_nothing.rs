//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "all-or-nothing"
//!
//! A request writes two rows, or writes two rows and sets a timer, or fails after writing them, setting
//! a timer and sending a message. On every transition, inside each node, a committed state holds both
//! rows of a write or neither, a row with a timer and that timer together until the timer has run, and
//! nothing of a failed run. A crash inside a commit is among the faults. This runs under the seed's faults,
//! and then on a script in which each kind of request surely ends as it should, or this says nothing.
use super::scripted::{ACTOR, held_by_node_1};
use crate::Ending;
use crate::sample::{DOOMED_ACTOR, DOOMED_TIMER, Sample, TIMED, ids, request, request_id, timed_timer};
use crate::workload::{Writes, ending, folded, run_seed};
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

/// Past when a timed write's timer comes due, however a clock runs.
const PAST_THE_TIMER_MS: u64 = 10_000;

struct AllOrNothing {
    writes: Writes,
    failed: BTreeSet<u64>,
    /// How many failed runs a caller heard of, and how many writes were answered.
    failures_heard: u64,
    answered: u64,
    /// Times the hook looked at a row with a timer, and timers it saw run.
    timed_checked: u64,
    timers_ran: u64,
}
impl Scenario for AllOrNothing {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { actor, .. } if actor == DOOMED_ACTOR => {
                return Err("a message sent by a failed run reached its actor".to_owned());
            }
            Event::Answered { body, .. } if !body.starts_with(b"fail") => self.answered += 1,
            Event::NotAnswered { body, may_have_run, .. } if body.starts_with(b"fail") => {
                self.failed.extend(request_id(body));
                self.failures_heard += u64::from(!*may_have_run);
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            let (Some(rows), Some(pairs)) = (node.rows(&actor, b"row/")?, node.rows(&actor, b"pair/")?) else {
                continue;
            };
            let (rows, pairs) = (ids(&rows), ids(&pairs));
            if rows != pairs {
                return Err(format!(
                    "{actor} on node {} holds rows {rows:?} and pairs {pairs:?}",
                    node.id()
                ));
            }
            if let Some(id) = rows.iter().find(|id| self.failed.contains(id)) {
                return Err(format!("{actor} on node {} holds the failed write {id}", node.id()));
            }
            let fired = node.rows(&actor, format!("fired/{DOOMED_TIMER}").as_bytes())?;
            if fired.is_some_and(|rows| !rows.is_empty()) {
                return Err(format!("{actor} on node {} ran a timer set by a failed run", node.id()));
            }
            self.timers_stay_with_their_rows(node, &actor)?;
        }
        Ok(())
    }
}
impl AllOrNothing {
    /// A row that says a timer was set with it has that timer, or that timer has run. A timer named
    /// for a write has that write's row.
    fn timers_stay_with_their_rows(&mut self, node: &NodeView<'_>, actor: &str) -> Result<(), String> {
        let (Some(rows), Some(timers), Some(fired)) = (
            node.rows(actor, b"row/")?,
            node.timers(actor)?,
            node.rows(actor, b"fired/")?,
        ) else {
            return Ok(());
        };
        if timers.iter().any(|name| name == DOOMED_TIMER) {
            return Err(format!(
                "{actor} on node {} holds a timer set by a failed run",
                node.id()
            ));
        }
        let ran = |name: &str| {
            let key = format!("fired/{name}").into_bytes();
            fired.iter().any(|(fired, _)| *fired == key)
        };
        for (key, value) in rows.iter().filter(|(_, value)| value == TIMED) {
            let id = ids(std::slice::from_ref(&(key.clone(), value.clone())));
            for name in id.iter().copied().map(timed_timer) {
                self.timed_checked += 1;
                self.timers_ran += u64::from(ran(&name));
                if !timers.contains(&name) && !ran(&name) {
                    return Err(format!(
                        "{actor} on node {} holds the row of a write with no timer {name}, set in its run",
                        node.id()
                    ));
                }
            }
        }
        let timed: Vec<String> = ids(&rows).into_iter().map(timed_timer).collect();
        if let Some(name) = timers
            .iter()
            .find(|name| name.starts_with('w') && !timed.contains(name))
        {
            return Err(format!(
                "{actor} on node {} holds timer {name} with no row of its write",
                node.id()
            ));
        }
        Ok(())
    }
}

impl AllOrNothing {
    fn new() -> Self {
        Self {
            writes: Writes::of(&["add", "fail", "timed"]),
            failed: BTreeSet::new(),
            failures_heard: 0,
            answered: 0,
            timed_checked: 0,
            timers_ran: 0,
        }
    }
}

fn scripted(seed: u64, checks: &mut AllOrNothing) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    for body in [request("fail", 2), request("timed", 3)] {
        sim.send(1, ACTOR, &body, checks)?;
        sim.drive(checks, |_| true, |_| false)?;
    }
    sim.pass(PAST_THE_TIMER_MS, &[1, 2, 3], checks)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: 8_000,
        ..Options::default()
    };
    let mut checks = AllOrNothing::new();
    let (sim, failure) = run_seed::<Sample>(seed, options, &mut checks);
    let under_faults = ending(&sim, failure, Ok(()));
    if under_faults.failed.is_some() {
        return under_faults;
    }
    drop(sim);
    let mut checks = AllOrNothing::new();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(folded(&[under_faults.trace, failure.trace]), failure.message),
    };
    let last = if checks.failures_heard == 0 || checks.answered == 0 {
        Err(format!(
            "{} failures heard and {} writes answered: nothing tested",
            checks.failures_heard, checks.answered
        ))
    } else if checks.timed_checked == 0 || checks.timers_ran == 0 {
        Err(format!(
            "{} looks at a row with a timer, and {} at one whose timer ran: nothing tested",
            checks.timed_checked, checks.timers_ran
        ))
    } else {
        Ok(())
    };
    let mut end = ending(&sim, None, last);
    end.trace = folded(&[under_faults.trace, end.trace]);
    end
}
