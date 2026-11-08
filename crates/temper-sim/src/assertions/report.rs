//! What each backend really heard, from real runs of the simulator with every fault on. The binary
//! `assertion-report` prints this, and `checks/45-assertion-backends` reads it.
//!
//! Both backends hear one run through the library. Hyp's end of the socket is a buffer here, so what
//! it heard can be read back and held against what the simulator evaluated.
use std::collections::{BTreeMap, BTreeSet};

use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};

use super::simulator::{show_event, show_world};
use super::{Asserted, Hyp, Library, Sighting, Simulator, registered};
use crate::{Event, Options, Request, Scenario, Schedule, Sim, World};

/// Seeds to run. Every one must boot and keep every property.
const SEEDS: u64 = 64;

/// An actor with a little to do, so that handlers run, on every node a seed sends them to.
#[derive(Debug, Default)]
struct OneRowPerRequest;
impl ActorMachine for OneRowPerRequest {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        txn.put(request, b"1")?;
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
impl Scenario for GuestListening {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.requests += 1;
        Some(Request {
            actor: ["a", "b", "c"][rng.choose(3)].to_owned(),
            body: format!("row/{}", self.requests).into_bytes(),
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

/// How many frames hyp heard for each property, and what about them is wrong.
fn read_frames(socket: &[u8], broken: &mut Vec<String>) -> Counts {
    let text = String::from_utf8_lossy(socket);
    let mut lines = text.lines();
    if lines.next() != Some("rig_ready") {
        broken.push("hyp's first frame was not rig_ready".to_owned());
    }
    let mut heard = Counts::new();
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        match words[..] {
            ["assert", property, "held"] => *heard.entry(property.to_owned()).or_default() += 1,
            ["assert", property, "broken", ..] => *heard.entry(property.to_owned()).or_default() += 1,
            _ => broken.push(format!("hyp heard a frame no property gave: {line}")),
        }
    }
    heard
}

/// Runs the simulator on every seed, and holds what hyp heard against what the simulator evaluated.
#[must_use]
pub fn run() -> Report {
    let mut report = Report::default();
    let mut evaluated = Counts::new();
    let mut heard = Counts::new();
    for seed in 0..SEEDS {
        let mut sim = match Sim::<OneRowPerRequest>::start(seed, Options::default()) {
            Ok(sim) => sim,
            Err(failure) => panic!("seed {seed} did not boot: {}", failure.message),
        };
        let mut asserted = Asserted::new(GuestListening {
            requests: 0,
            hyp: Library::ready(Hyp::over(Vec::new())),
        });
        if let Err(failure) = sim.run(&mut asserted) {
            let at = failure.transition;
            report
                .broken
                .push(format!("seed {seed} transition {at}: {}", failure.message));
        }
        for (property, count) in asserted.simulator().evaluated() {
            *evaluated.entry((*property).to_owned()).or_default() += count;
        }
        let hyp = asserted.scenario().hyp.backend();
        for (property, count) in read_frames(hyp.socket(), &mut report.broken) {
            *heard.entry(property).or_default() += count;
        }
    }
    hold_against_the_list(&evaluated, &heard, &mut report);
    a_broken_property_gates_only_in_the_simulator(&mut report);
    report
}

/// Clean runs never reach this, so it is shown one: the simulator must fail on what is broken, and hyp
/// must hear the same outcome and do nothing more than hear it.
fn a_broken_property_gates_only_in_the_simulator(report: &mut Report) {
    let going_back = [
        Sighting::OwnerRecord { actor: "a", epoch: 2 },
        Sighting::OwnerRecord { actor: "a", epoch: 1 },
    ];
    let mut simulator = Library::ready(Simulator::default());
    let mut hyp = Library::ready(Hyp::over(Vec::new()));
    for sighting in &going_back {
        simulator.see(sighting);
        hyp.see(sighting);
    }
    if simulator.backend().verdict().is_ok() {
        report
            .broken
            .push("a broken property does not fail the simulator".to_owned());
    }
    if !String::from_utf8_lossy(hyp.backend().socket()).contains(" broken ") {
        report.broken.push("hyp did not hear a broken property".to_owned());
    }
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
