//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "Every reply passes the owner check, one from a handler that wrote nothing included: after a takeover an old handler may still run, but its replies and unconfirmed sends never leave"
//!
//! A handler is open on node 1 when another node takes its actor over. The old handler finishes. Its
//! caller must hear that it may have run, and its send must not leave node 1, let alone reach its target.
//! This runs on two paths, node 1 stalled and node 1 alive and serving, replaced because another node's
//! clock crept past its lease. On each, the handler writes and sends, and then a handler only reads,
//! whose reply has nothing to wait for but the check. And a holder not replaced must send and must answer
//! a read, or the watch says nothing.
use super::scripted::{ACTOR, held_by_node_1, node_1_stalls, node_2_creeps_past_node_1, not_on};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::folded;
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

const TARGET: &str = "target";

type Script = fn(u64, &mut Watch) -> Result<Sim<Sample>, Failure>;

/// What the handler watched is asked to do: write and send, or only read.
fn relay() -> Vec<u8> {
    format!("relay 2 {TARGET}").into_bytes()
}
fn read() -> Vec<u8> {
    request("read", 2)
}

#[derive(Default)]
struct Watch {
    /// The request whose handler this is about.
    request: Vec<u8>,
    /// A send or a start on the target ends the run as a failure.
    expect_no_send: bool,
    sent: bool,
    target_started: bool,
    answered: bool,
    told_unknown: bool,
    replacement_answered: bool,
    node_1_stopped: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::SendLeft { node, from, to, .. } if to == TARGET => {
                self.sent = true;
                if self.expect_no_send {
                    return Err(format!(
                        "{from}'s replaced holder on node {node} sent a message to {to}"
                    ));
                }
            }
            Event::Started { actor, .. } if actor == TARGET => {
                self.target_started = true;
                if self.expect_no_send {
                    return Err("a message from a replaced holder's handler reached its target".to_owned());
                }
            }
            Event::Answered { body, .. } if *body == self.request => self.answered = true,
            Event::Answered { body, .. } if body.starts_with(b"add 3") => self.replacement_answered = true,
            Event::NotAnswered { body, may_have_run, .. } if *body == self.request => {
                self.told_unknown = *may_have_run;
            }
            Event::Stopped { node: 1, .. } => self.node_1_stopped = true,
            _ => {}
        }
        Ok(())
    }
}

/// Node 1's handler for the request is open, and has not been polled to its end.
fn handler_open(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    let request = checks.request.clone();
    sim.send(1, ACTOR, &request, checks)?;
    let open = |world: &World<'_>| world.nodes().iter().any(|n| n.run_open(ACTOR));
    sim.drive(checks, |_| true, open)?;
    Ok(sim)
}

fn stalled(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    checks.expect_no_send = true;
    let mut sim = handler_open(seed, checks)?;
    node_1_stalls(&mut sim, checks)?;
    sim.send(2, ACTOR, &request("add", 3), checks)?;
    sim.drive(checks, not_on(1), |_| false)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

/// Node 2's clock creeps past node 1's lease. Node 1 renews and serves throughout, with only its open
/// handler held back until node 2 has claimed and answered.
fn alive(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    checks.expect_no_send = true;
    let mut sim = handler_open(seed, checks)?;
    let hold = |step: &Step| !matches!(step, Step::Poll(1, _));
    node_2_creeps_past_node_1(&mut sim, hold, checks)?;
    sim.send(2, ACTOR, &request("add", 3), checks)?;
    sim.drive(checks, hold, |_| false)?;
    sim.apply(Step::ClockAhead(2, 0), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

fn not_replaced(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = handler_open(seed, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

fn verdict(path: &str, checks: &Watch) -> Result<(), String> {
    if checks.answered {
        Err(format!("{path}: a replaced holder's reply reached its caller"))
    } else if !checks.replacement_answered {
        Err(format!("{path}: the new holder never answered: nothing tested"))
    } else if !checks.told_unknown {
        Err(format!(
            "{path}: the old handler's caller never heard that it may have run"
        ))
    } else {
        Ok(())
    }
}

fn holder_not_replaced(seed: u64, request: Vec<u8>, hashes: &mut Vec<String>) -> Result<Watch, Ending> {
    let mut checks = Watch {
        request,
        ..Watch::default()
    };
    match not_replaced(seed, &mut checks) {
        Ok(sim) => {
            hashes.push(sim.trace_hash());
            Ok(checks)
        }
        Err(failure) => {
            hashes.push(failure.trace);
            Err(Ending::failed(folded(hashes), failure.message))
        }
    }
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let paths: [(&str, Script); 2] = [("stalled holder", stalled), ("live holder", alive)];
    for (path, script) in paths {
        for request in [relay(), read()] {
            let mut checks = Watch {
                request,
                ..Watch::default()
            };
            let sim = match script(seed, &mut checks) {
                Ok(sim) => sim,
                Err(failure) => {
                    hashes.push(failure.trace);
                    return Ending::failed(folded(&hashes), format!("{path}: {}", failure.message));
                }
            };
            hashes.push(sim.trace_hash());
            if let Err(message) = verdict(path, &checks) {
                return Ending::failed(folded(&hashes), message);
            }
            if path == "live holder" && (checks.node_1_stopped || !sim.world().nodes().iter().any(|n| n.id() == 1)) {
                return Ending::failed(
                    folded(&hashes),
                    "live holder: node 1 stopped, so this was not the path it is for",
                );
            }
        }
    }
    let sent = match holder_not_replaced(seed, relay(), &mut hashes) {
        Ok(checks) => checks,
        Err(ending) => return ending,
    };
    if !(sent.sent && sent.target_started && sent.answered) {
        return Ending::failed(
            folded(&hashes),
            format!(
                "a holder not replaced: sent {}, target started {}, answered {}: nothing tested",
                sent.sent, sent.target_started, sent.answered
            ),
        );
    }
    match holder_not_replaced(seed, read(), &mut hashes) {
        Ok(checks) if checks.answered => Ending::passed(folded(&hashes)),
        Ok(_) => Ending::failed(
            folded(&hashes),
            "a holder not replaced never answered a read: nothing tested",
        ),
        Err(ending) => ending,
    }
}
