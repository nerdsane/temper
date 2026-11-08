//! covers = ["C-11"]
//! route = "dst"
//!
//! The program taken on purpose through what a load reaches too rarely to count on: a node that closes
//! an actor and reopens its own copy, a planned handoff, a node that finds it has lost an actor, a late
//! file from a replaced holder, one actor's check beside a sibling far ahead of it at one epoch, and a
//! caller on another node whose frame arrives twice.
//! The trace check must find nothing illegal, and must have heard each of them. So a real bug on one of
//! these paths reaches a rule, on every seed, and a recording that stops hearing one fails here.
use crate::Ending;
use crate::sample::{Sample, request};
use crate::trace_check::{every_kind_heard, not_on, passed_a_lease, upload_from};
use std::cell::Cell;
use temper_sim::protocol::FACTS_OF_THE_SCRIPT;
use temper_sim::{Failure, Options, Scenario, Sim, Step, World};

const ACTOR: &str = "a";
const SIBLING: &str = "b";
const LATE: &str = "c";
const TARGET: &str = "target";
/// How long a node leaves an idle actor loaded here, and how long past that time is passed.
const IDLE_MS: u64 = 1_000;
const CLOSING_MS: u64 = 5_000;
/// How long the others' clocks run ahead of a clock that is thrown back: past the longest lease.
const LEASE_SPENT_MS: u64 = 25_000;
/// A clock thrown back to the start of time, and how long its node takes to renew by then.
const BACK_TO_THE_START_MS: i64 = 1 << 40;
const RENEWED_MS: u64 = 7_000;

/// Nothing to check: the trace check sits under every scenario.
struct Nothing;
impl Scenario for Nothing {}

fn settled(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    sim.drive(&mut Nothing, |_| true, |_| false).map(|_| ())
}
fn add(sim: &mut Sim<Sample>, node: u64, actor: &str, id: u64) -> Result<(), Failure> {
    sim.send(node, actor, &request("add", id), &mut Nothing)?;
    settled(sim)
}
/// Time passes on every node until nothing has held an idle actor open.
fn idle(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    sim.pass(CLOSING_MS, &[1, 2, 3], &mut Nothing)?;
    settled(sim)
}

/// Node 1 holds two actors at one epoch, one files ahead of the other, and checks the one behind.
fn beside_a_sibling_far_ahead(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    for id in 1..=20 {
        add(sim, 1, SIBLING, id)?;
    }
    add(sim, 1, ACTOR, 1)
}
/// A caller on node 2 sends node 1's actor a relay, and its frame arrives twice, so the relay runs twice
/// and each run sends its own copy. The caller hears over the network, and each copy leaves with a
/// passed check of its own run.
fn a_frame_arrives_twice(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    sim.send(2, SIBLING, format!("relay 21 {TARGET}").as_bytes(), &mut Nothing)?;
    let frame = Cell::new(None);
    let not_yet_carried = |step: &Step| {
        if let Step::NetCarry(on_its_way) = step {
            frame.set(Some(*on_its_way));
        }
        !matches!(step, Step::NetCarry(_))
    };
    sim.drive(&mut Nothing, not_yet_carried, |_| frame.get().is_some())?;
    if let Some(frame) = frame.get() {
        sim.apply(Step::NetCopy(frame), &mut Nothing)?;
    }
    settled(sim)
}
/// Node 1 closes the actor and reopens its own copy, under the next epoch.
fn closes_and_reopens(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    idle(sim)?;
    add(sim, 1, ACTOR, 2)
}
/// Node 1 closes the actor. Its wall clock jumps back, so the lease it next writes looks spent to the
/// others while it still holds it. Node 2 takes the actor and hands it off. When node 1 claims it again,
/// its own copy is behind another's work.
fn reopens_past_another_claim(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    idle(sim)?;
    sim.pass(LEASE_SPENT_MS, &[1, 2, 3], &mut Nothing)?;
    sim.apply(Step::SkewWall(1, -BACK_TO_THE_START_MS), &mut Nothing)?;
    sim.pass(RENEWED_MS, &[1, 2, 3], &mut Nothing)?;
    add(sim, 2, ACTOR, 3)?;
    sim.apply(Step::Shutdown(2), &mut Nothing)?;
    settled(sim)?;
    add(sim, 1, ACTOR, 4)
}
/// Node 1 stalls with a run open on one actor and a file on its way for another, and is replaced on
/// both. The file lands late, and when it wakes its check finds it has lost the actor.
fn replaced_with_work_out(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    let upload = upload_from(1);
    add(sim, 1, LATE, 5)?;
    sim.send(1, LATE, &request("add", 9), &mut Nothing)?;
    sim.drive(&mut Nothing, |step| !upload(step), |_| false)?;
    sim.send(1, ACTOR, format!("relay 6 {TARGET}").as_bytes(), &mut Nothing)?;
    let open = |world: &World<'_>| world.nodes().iter().any(|n| n.run_open(ACTOR));
    sim.drive(&mut Nothing, |step| !upload(step), open)?;
    sim.apply(Step::Pause(1), &mut Nothing)?;
    passed_a_lease(sim, &[3], &mut Nothing)?;
    sim.send(3, ACTOR, &request("add", 7), &mut Nothing)?;
    sim.send(3, LATE, &request("add", 8), &mut Nothing)?;
    sim.drive(&mut Nothing, not_on(1), |_| false)?;
    sim.drive(&mut Nothing, upload_from(1), |_| false)?;
    sim.apply(Step::Resume(1), &mut Nothing)?;
    settled(sim)
}

fn script(sim: &mut Sim<Sample>) -> Result<(), Failure> {
    beside_a_sibling_far_ahead(sim)?;
    a_frame_arrives_twice(sim)?;
    closes_and_reopens(sim)?;
    reopens_past_another_claim(sim)?;
    replaced_with_work_out(sim)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut sim = match Sim::<Sample>::start(seed, options, &mut Nothing) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    if let Err(failure) = script(&mut sim) {
        let message = format!("transition {}: {}", failure.transition, failure.message);
        return Ending::failed(failure.trace, message);
    }
    match every_kind_heard(&sim, &FACTS_OF_THE_SCRIPT) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(message) => Ending::failed(sim.trace_hash(), message),
    }
}
