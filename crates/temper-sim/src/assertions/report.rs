//! What each backend really heard, from real runs of the simulator with every fault on. The binary
//! `assertion-report` prints this, and `checks/45-assertion-backends` reads it.
//!
//! Both backends hear one run through the library. Hyp's end of the socket is a buffer here, so what
//! it heard can be read back and held against what the simulator evaluated.
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};

use super::simulator::{show_event, show_world};
use super::{Asserted, Hyp, Library, Sighting, registered};
use crate::{Event, Failure, Options, Request, Scenario, Schedule, Sim, World};

/// Seeds to run. Every one must boot and keep every property.
const SEEDS: u64 = 64;
/// The actors the seeds write to.
const ACTORS: [&str; 3] = ["a", "b", "c"];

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
            actor: ACTORS[rng.choose(ACTORS.len())].to_owned(),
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
        let mut asserted = Asserted::new(GuestListening {
            requests: 0,
            hyp: Library::ready(Hyp::over(Vec::new())),
        });
        if let Err(failure) = run_seed(seed, &mut asserted) {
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
    a_broken_property_fails_a_run_only_in_the_simulator(&mut report);
    report
}

/// One seed's whole run, from boot on: a scenario hears the boot too, so it can end there.
fn run_seed(seed: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
    let mut sim = Sim::<OneRowPerRequest>::start(seed, Options::default(), scenario)?;
    sim.run(scenario)
}

/// Clean runs never reach a broken property, so each backend is told of an owner record no run can
/// reach, and the real records then go back from it. With hyp listening alone, it must hear what is
/// broken and the run must go on to its end. A backend returns nothing, so a panic is the one way it
/// could end a run, and that counts as ending it. With the simulator listening too, the run must end on
/// what is broken.
fn a_broken_property_fails_a_run_only_in_the_simulator(report: &mut Report) {
    let ahead = ACTORS.map(|actor| Sighting::OwnerRecord { actor, epoch: u64::MAX });
    let told_of_the_records_ahead = || {
        let mut hyp = Library::ready(Hyp::over(Vec::new()));
        for sighting in &ahead {
            hyp.see(sighting);
        }
        GuestListening { requests: 0, hyp }
    };

    let mut alone = told_of_the_records_ahead();
    let run = catch_unwind(AssertUnwindSafe(|| run_seed(0, &mut alone)));
    if !matches!(run, Ok(Ok(()))) {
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

    let mut asserted = Asserted::new(told_of_the_records_ahead());
    for sighting in &ahead {
        asserted.show(sighting);
    }
    match run_seed(0, &mut asserted) {
        Err(failure) if failure.message.contains("owner_epoch_never_goes_back") => {}
        Err(failure) => report.broken.push(format!(
            "a run with a broken property failed on something else: {}",
            failure.message
        )),
        Ok(()) => report
            .broken
            .push("a broken property did not fail a run of the simulator".to_owned()),
    }
    if !heard_a_broken_property(asserted.scenario()) {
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
