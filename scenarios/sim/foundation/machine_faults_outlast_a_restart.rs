//! covers = ["C-09"]
//! route = "dst"
//!
//! A fault of the machine stays when its process goes, or a restart would end it, as faults switched off
//! before a restart do. Node 1's wall clock is skewed and jumps ahead, and its disk starts to lose its
//! syncs. It crashes and comes back, and its clock must read as far from node 2's as before. It writes
//! enough to sync, and loses power, and what it synced must be lost. It comes back and does so again, for a
//! power loss ends this no more than a crash does. Then it is lost with its disk, and the machine that
//! comes up in its place must have a clock that agrees and a disk that keeps what it syncs.
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, FaultKind, JobKind, Options, Scenario, Sim, Step, World, node_of};

const ON_NODE_1: &str = "on-1";
const ON_NODE_2: &str = "on-2";
const SKEW_MS: i64 = 3_000;
const AHEAD_MS: u64 = 500;
/// Enough pairs to bring on a checkpoint, which syncs.
const PAIRS: u64 = 40;
const KEPT_SECTORS: u64 = 5;
/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;

#[derive(Default)]
struct Watch {
    now_on_1: Option<i128>,
    now_on_2: Option<i128>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { actor, body, reply, .. } = event
            && body == b"now"
        {
            let now = String::from_utf8_lossy(reply).parse().ok();
            if actor == ON_NODE_1 {
                self.now_on_1 = now;
            } else {
                self.now_on_2 = now;
            }
        }
        Ok(())
    }
}

fn all_done(sim: &mut Sim<Sample>, checks: &mut Watch) -> Result<(), Failure> {
    sim.drive(checks, |_| true, |_| false).map(|_| ())
}

/// How far node 1's clock reads from node 2's, by what each actor's run says with no time passing.
fn clocks_apart(sim: &mut Sim<Sample>, checks: &mut Watch) -> Result<Option<i128>, Failure> {
    *checks = Watch::default();
    sim.send(1, ON_NODE_1, b"now", checks)?;
    sim.send(2, ON_NODE_2, b"now", checks)?;
    all_done(sim, checks)?;
    Ok(checks.now_on_1.zip(checks.now_on_2).map(|(on_1, on_2)| on_1 - on_2))
}

/// Node 1 writes until it checkpoints, and so syncs, and then loses power.
fn syncs_then_loses_power(sim: &mut Sim<Sample>, first: u64, checks: &mut Watch) -> Result<(), Failure> {
    sim.send(1, ON_NODE_1, format!("bulk {first} {PAIRS}").as_bytes(), checks)?;
    let on_node_1 = |step: &Step| node_of(step).is_none_or(|node| node == 1);
    sim.drive(checks, on_node_1, |world| {
        world.job_waiting(1, JobKind::Checkpoint).is_some()
    })?;
    all_done(sim, checks)?;
    sim.apply(Step::PowerLoss(1, KEPT_SECTORS), checks)?;
    sim.apply(Step::Boot(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[1, 2, 3], checks)
}

fn syncs_lost(sim: &Sim<Sample>) -> u64 {
    sim.landed()
        .get(&FaultKind::LostFsync)
        .map_or(0, |landings| landings.times)
}

struct Findings {
    apart_before: Option<i128>,
    apart_after_a_crash: Option<i128>,
    apart_on_a_new_machine: Option<i128>,
    lost_after_a_crash: u64,
    lost_after_a_power_loss: u64,
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<(Sim<Sample>, Findings), Failure> {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    sim.send(1, ON_NODE_1, &request("add", 1), checks)?;
    sim.send(2, ON_NODE_2, &request("add", 1), checks)?;
    all_done(&mut sim, checks)?;
    sim.apply(Step::SkewWall(1, SKEW_MS), checks)?;
    sim.apply(Step::ClockAhead(1, AHEAD_MS), checks)?;
    let apart_before = clocks_apart(&mut sim, checks)?;
    sim.apply(Step::LoseSyncs(1, true), checks)?;
    sim.apply(Step::Crash(1), checks)?;
    sim.apply(Step::Boot(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[1, 2, 3], checks)?;
    let apart_after_a_crash = clocks_apart(&mut sim, checks)?;
    syncs_then_loses_power(&mut sim, 100, checks)?;
    let lost_after_a_crash = syncs_lost(&sim);
    syncs_then_loses_power(&mut sim, 200, checks)?;
    let lost_after_a_power_loss = syncs_lost(&sim) - lost_after_a_crash;
    sim.apply(Step::LoseNode(1), checks)?;
    sim.apply(Step::Boot(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[1, 2, 3], checks)?;
    let apart_on_a_new_machine = clocks_apart(&mut sim, checks)?;
    let findings = Findings {
        apart_before,
        apart_after_a_crash,
        apart_on_a_new_machine,
        lost_after_a_crash,
        lost_after_a_power_loss,
    };
    Ok((sim, findings))
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let (sim, found) = match scripted(seed, &mut checks) {
        Ok(done) => done,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let apart = i128::from(SKEW_MS) + i128::from(AHEAD_MS);
    let last = if found.apart_before != Some(apart) {
        Err(format!(
            "node 1's clock was to read {apart} ms from node 2's, and read {:?}",
            found.apart_before
        ))
    } else if found.apart_after_a_crash != Some(apart) {
        Err(format!(
            "a crash took node 1's clock from {apart} ms apart to {:?}",
            found.apart_after_a_crash
        ))
    } else if found.lost_after_a_crash == 0 {
        Err("a crash ended a disk's losing its syncs".to_owned())
    } else if found.lost_after_a_power_loss == 0 {
        Err("a power loss ended a disk's losing its syncs".to_owned())
    } else if found.apart_on_a_new_machine != Some(0) {
        Err(format!(
            "the machine that replaced a lost one has a clock {:?} ms from the others'",
            found.apart_on_a_new_machine
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
