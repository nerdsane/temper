//! What each backend really heard, from real runs of the simulator with every fault on. The binary
//! `assertion-report` prints this, and `checks/45-assertion-backends` reads it.
//!
//! Both backends hear one run through the library. Hyp's end of the socket is a buffer here, so what
//! it heard can be read back and held against what the simulator evaluated.
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};

use super::properties::what_breaks_each;
use super::simulator::{show_event, show_world};
use super::{Hyp, Library, Sighting, Simulator, registered};
use crate::{Event, Failure, FaultKind, Options, Request, Scenario, Schedule, Sim, World};

/// Seeds to run. Every one must boot and keep every property.
const SEEDS: u64 = 64;
/// The actors the seeds write to.
const ACTORS: [&str; 3] = ["a", "b", "c"];
/// How long after its run a request's timer comes due.
const TIMER_DUE_IN_MS: u64 = 1_000;

/// Every fault a run takes unless it asks for fewer: damage to a disk has scenarios of its own.
fn every_fault_of_a_run() -> impl Iterator<Item = FaultKind> {
    FaultKind::ALL
        .into_iter()
        .filter(|kind| *kind != FaultKind::DiskCorrupted)
}

/// An actor with a little to do, on every node a seed sends it to: each request commits a write, its
/// pair and a timer.
#[derive(Debug, Default)]
struct WritesAndTimers;
impl ActorMachine for WritesAndTimers {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let id = String::from_utf8_lossy(request);
        txn.put(format!("row/{id}").as_bytes(), b"1")?;
        txn.put(format!("pair/{id}").as_bytes(), b"1")?;
        txn.set_timer(&id, txn.now() + TIMER_DUE_IN_MS, b"", 0)?;
        Ok(Vec::new())
    }
    fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}

/// A seed's writes, with hyp's backend listening to the same run.
struct GuestListening {
    requests: u64,
    hyp: Library<Hyp<Vec<u8>>>,
}
impl GuestListening {
    fn new() -> Self {
        Self {
            requests: 0,
            hyp: Library::ready(Hyp::over(Vec::new())),
        }
    }
}
impl Scenario for GuestListening {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.requests += 1;
        Some(Request {
            actor: ACTORS[rng.choose(ACTORS.len())].to_owned(),
            body: self.requests.to_string().into_bytes(),
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        show_event(&mut self.hyp, event, world);
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        show_world(&mut self.hyp, world);
        Ok(())
    }
}

/// What the runs showed. `broken` empty means the two backends agree and the library is whole.
#[derive(Debug, Default)]
pub struct Report {
    /// One `property <id> simulator=<n> hyp=<n>` for each property on the list.
    pub lines: Vec<String>,
    pub broken: Vec<String>,
}

type Counts = BTreeMap<String, u64>;

/// What hyp's end of the socket holds.
#[derive(Default)]
struct Frames {
    /// How many frames it heard for each property.
    heard: Counts,
    /// The properties it heard broken.
    broken: BTreeSet<String>,
}

/// What hyp heard, and what about it is wrong.
fn read_frames(socket: &[u8], broken: &mut Vec<String>) -> Frames {
    let text = String::from_utf8_lossy(socket);
    let mut lines = text.lines();
    if lines.next() != Some("rig_ready") {
        broken.push("hyp's first frame was not rig_ready".to_owned());
    }
    let mut frames = Frames::default();
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        match words[..] {
            ["assert", property, "held"] => *frames.heard.entry(property.to_owned()).or_default() += 1,
            ["assert", property, "broken", ..] => {
                *frames.heard.entry(property.to_owned()).or_default() += 1;
                frames.broken.insert(property.to_owned());
            }
            _ => broken.push(format!("hyp heard a frame no property gave: {line}")),
        }
    }
    frames
}

/// Runs the simulator on every seed, and holds what hyp heard against what the simulator evaluated.
#[must_use]
pub fn run() -> Report {
    let mut report = Report::default();
    let mut evaluated = Counts::new();
    let mut heard = Counts::new();
    let mut landed: BTreeMap<FaultKind, u64> = BTreeMap::new();
    for seed in 0..SEEDS {
        let mut guest = GuestListening::new();
        match run_seed(seed, &[], &mut guest) {
            Ok(sim) => {
                for (property, count) in sim.assertions.backend().evaluated() {
                    *evaluated.entry((*property).to_owned()).or_default() += count;
                }
                for (kind, count) in sim.fired() {
                    *landed.entry(kind).or_default() += count;
                }
            }
            Err(failure) => {
                let at = failure.transition;
                report
                    .broken
                    .push(format!("seed {seed} transition {at}: {}", failure.message));
            }
        }
        let frames = read_frames(guest.hyp.backend().socket(), &mut report.broken);
        for (property, count) in frames.heard {
            *heard.entry(property).or_default() += count;
        }
    }
    hold_against_the_list(&evaluated, &heard, &mut report);
    the_runs_met_every_fault(&landed, &mut report);
    every_property_can_say_broken(&mut report);
    a_broken_property_fails_a_run_only_in_the_simulator(&mut report);
    report
}

/// One seed's whole run, from boot on, with the simulator's library told this once the nodes are up.
fn run_seed(seed: u64, told: &[Sighting<'_>], scenario: &mut impl Scenario) -> Result<Sim<WritesAndTimers>, Failure> {
    let mut sim = Sim::start(seed, Options::default(), scenario)?;
    for sighting in told {
        sim.assertions.see(sighting);
    }
    sim.run(scenario)?;
    Ok(sim)
}

/// What the runs evaluated counts only if they were runs with faults on: every kind must really have
/// landed, as the harness saw it, on some seed.
fn the_runs_met_every_fault(landed: &BTreeMap<FaultKind, u64>, report: &mut Report) {
    for kind in every_fault_of_a_run() {
        let count = landed.get(&kind).copied().unwrap_or(0);
        report.lines.push(format!("fault {kind:?} landed={count}"));
        if count == 0 {
            report
                .broken
                .push(format!("no run here met a fault of the kind {kind:?}"));
        }
    }
}

/// A property no run can reach still has to be able to fail: each is shown what it must call broken,
/// through each backend. The simulator's run ends on that property and no other, and hyp hears it.
fn every_property_can_say_broken(report: &mut Report) {
    for (property, sightings) in what_breaks_each() {
        let mut simulator = Library::ready(Simulator::default());
        let mut hyp = Library::ready(Hyp::over(Vec::new()));
        for sighting in sightings {
            simulator.see(sighting);
            hyp.see(sighting);
        }
        let verdict = simulator.backend().verdict();
        if !verdict
            .as_ref()
            .is_err_and(|why| why.starts_with(&format!("{property} ")))
        {
            report.broken.push(format!(
                "{property} was shown what breaks it, and the simulator made of it: {verdict:?}"
            ));
        }
        if !read_frames(hyp.backend().socket(), &mut report.broken)
            .broken
            .contains(property)
        {
            report.broken.push(format!(
                "{property} was shown what breaks it, and hyp did not hear it broken"
            ));
        }
    }
}

/// Clean runs never reach a broken property, so each backend is told of an owner record no run can
/// reach, and the real records then go back from it. With hyp listening alone, it must hear what is
/// broken and the run must go on to its end. A backend returns nothing, so a panic is the one way it
/// could end a run, and that counts as ending it. With the simulator told too, the run must end on
/// what is broken.
fn a_broken_property_fails_a_run_only_in_the_simulator(report: &mut Report) {
    let ahead = ACTORS.map(|actor| Sighting::OwnerRecord { actor, epoch: u64::MAX });
    let told_of_the_records_ahead = || {
        let mut guest = GuestListening::new();
        for sighting in &ahead {
            guest.hyp.see(sighting);
        }
        guest
    };

    let mut alone = told_of_the_records_ahead();
    // One simulator at a time, so this run's is gone before the next.
    let went_to_its_end = matches!(
        catch_unwind(AssertUnwindSafe(|| run_seed(0, &[], &mut alone))),
        Ok(Ok(_))
    );
    if !went_to_its_end {
        report
            .broken
            .push("a broken property only hyp heard ended a run".to_owned());
        // The next run has hyp listening as well, so it would end the same way.
        return;
    }
    if !heard_a_broken_property(&alone) {
        report
            .broken
            .push("hyp alone did not hear a broken property".to_owned());
    }

    let mut both = told_of_the_records_ahead();
    match run_seed(0, &ahead, &mut both) {
        Err(failure) if failure.message.contains("owner_epoch_never_goes_back") => {}
        Err(failure) => report.broken.push(format!(
            "a run with a broken property failed on something else: {}",
            failure.message
        )),
        Ok(_) => report
            .broken
            .push("a broken property did not fail a run of the simulator".to_owned()),
    }
    if !heard_a_broken_property(&both) {
        report.broken.push("hyp did not hear a broken property".to_owned());
    }
}

fn heard_a_broken_property(guest: &GuestListening) -> bool {
    String::from_utf8_lossy(guest.hyp.backend().socket()).contains(" broken ")
}

/// Every property on the list is evaluated by the simulator, once each is written, and hyp hears
/// nothing the simulator did not.
fn hold_against_the_list(evaluated: &Counts, heard: &Counts, report: &mut Report) {
    let list: Vec<&str> = registered().collect();
    if list.is_empty() {
        report.broken.push("no property is registered".to_owned());
    }
    let unique: BTreeSet<&str> = list.iter().copied().collect();
    if unique.len() != list.len() {
        report.broken.push("a property is registered twice".to_owned());
    }
    for property in &list {
        let by_simulator = evaluated.get(*property).copied().unwrap_or(0);
        let by_hyp = heard.get(*property).copied().unwrap_or(0);
        report
            .lines
            .push(format!("property {property} simulator={by_simulator} hyp={by_hyp}"));
        if by_simulator == 0 {
            report
                .broken
                .push(format!("{property} is registered and the simulator never evaluated it"));
        }
    }
    for (property, count) in heard {
        let by_simulator = evaluated.get(property).copied().unwrap_or(0);
        if *count != by_simulator {
            report.broken.push(format!(
                "hyp heard {property} {count} times, and the simulator evaluated it {by_simulator} times"
            ));
        }
        if !unique.contains(property.as_str()) {
            report
                .broken
                .push(format!("hyp heard {property}, which is not registered"));
        }
    }
    for property in evaluated.keys().filter(|p| !unique.contains(p.as_str())) {
        report
            .broken
            .push(format!("the simulator evaluated {property}, which is not registered"));
    }
}
