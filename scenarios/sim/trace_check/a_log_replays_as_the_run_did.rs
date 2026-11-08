//! covers = ["C-11"]
//! route = "dst"
//!
//! C-11 asks for the logs QA runs write on a live cluster to be checked as the simulator's traces are.
//! No live cluster writes one yet. This holds the way in to it: a real run's steps, as lines of text,
//! must replay through a fresh copy of the protocol to the same counts, and the same log with one fact
//! taken out or put in must be refused, so a log that passes has been judged and not just read.
use crate::Ending;
use crate::trace_check::real_run_with_log;
use std::collections::BTreeMap;
use temper_sim::protocol_log::{Refused, replay};

/// A line that names no step, and a line with what no run ever does in it.
const UNREADABLE: &str = "NoSuchStep";
const ILLEGAL: &str = "Acquire hold=9.9.9.no-such-actor";

/// The same log with its first line starting this way taken out.
fn without(log: &str, start: &str) -> Option<String> {
    let at = log.lines().position(|line| line.starts_with(start))?;
    let kept: Vec<&str> = log
        .lines()
        .enumerate()
        .filter(|(line, _)| *line != at)
        .map(|(_, text)| text)
        .collect();
    Some(kept.join("\n"))
}
/// The hold the first line starting this way names.
fn hold_named(log: &str, start: &str) -> Option<String> {
    let line = log.lines().find(|line| line.starts_with(start))?;
    let hold = line.split(' ').find(|word| word.starts_with("hold="))?;
    Some(hold.to_owned())
}
/// The first load, with the claim it rests on taken out.
fn load_with_no_claim(log: &str) -> Option<String> {
    without(log, &format!("Acquire {}", hold_named(log, "Recover ")?))
}
/// The first file the program said the store holds, taken out of the store. It looks for that word of
/// the program's and not for a check that passed, because that word is what refuses this log, and a run
/// can pass no check at all when faults take each holder before its read comes back.
fn durable_with_no_file(log: &str) -> Option<String> {
    without(log, &format!("StoreReceive {} file=1 ", hold_named(log, "Durable ")?))
}

fn must_be_refused(what: &str, log: Option<String>) -> Result<(), String> {
    let log = log.ok_or_else(|| format!("{what}: the run had no such line"))?;
    match replay(&log) {
        Err(Refused::Illegal { .. }) => Ok(()),
        Err(other) => Err(format!("{what}: refused, but not for what it does: {other:?}")),
        Ok(_) => Err(format!("{what}: the log was accepted")),
    }
}

pub fn run(seed: u64) -> Ending {
    let (sim, failure, log) = real_run_with_log(seed);
    let trace = sim.trace_hash();
    if let Some(failure) = failure {
        return Ending::failed(trace, format!("transition {}: {}", failure.transition, failure.message));
    }
    let run_counts: BTreeMap<&str, u64> = sim.protocol_steps();
    let last = match replay(&log) {
        Err(refused) => Err(format!("a real run's log was refused: {refused:?}")),
        Ok(counts) if counts != run_counts => Err(format!(
            "the log replayed to other counts than the run's: {counts:?} and {run_counts:?}"
        )),
        Ok(_) => must_be_refused("a claim the store never took", without(&log, "EpochWritten "))
            .and_then(|()| must_be_refused("a load no one claimed", load_with_no_claim(&log)))
            .and_then(|()| must_be_refused("a file the store never took", durable_with_no_file(&log)))
            .and_then(|()| must_be_refused("a line nothing allows", Some(format!("{log}\n{ILLEGAL}"))))
            .and_then(|()| match replay(&format!("{log}\n{UNREADABLE}")) {
                Err(Refused::Unreadable { .. }) => Ok(()),
                other => Err(format!("a line that is no step: {other:?}")),
            }),
    };
    match last {
        Ok(()) => Ending::passed(trace),
        Err(message) => Ending::failed(trace, message),
    }
}
