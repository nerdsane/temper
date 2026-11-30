//! Run a real cluster against `models/actor_requests.qnt`, in either direction.
//!
//!     temperd-requests drive [--plant BUG] TRACE...   follow traces of `actor_requests_mbt.qnt`, comparing every field
//!     temperd-requests names                          the written runs
//!     temperd-requests written NAME SEED OUT          write a written run's journal
//!     temperd-requests tour SEED STEPS OUT [BUG]      write the journal of a seeded walk, under a planted bug if named
use std::process::ExitCode;
use temperd_testing::model::{
    drive::{Totals, follow},
    journal,
};

const USAGE: &str = "usage: temperd-requests drive [--plant BUG] TRACE... | names | written NAME SEED OUT | tour SEED STEPS OUT [BUG]";

fn drive(mut paths: &[String]) -> Result<(), String> {
    let mut plant = None;
    if let [flag, bug, rest @ ..] = paths
        && flag == "--plant"
    {
        plant = Some(bug.as_str());
        paths = rest;
    }
    let mut totals = Totals::default();
    for path in paths {
        let data = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        follow(&data, &mut totals, plant).map_err(|e| format!("{path}: {e}"))?;
    }
    let reached = serde_json::to_string(&totals.reached).map_err(|e| e.to_string())?;
    println!(
        "{} traces, {} steps, {} states compared, {} facts compared. Steps: {reached}",
        totals.traces, totals.steps, totals.states, totals.facts
    );
    Ok(())
}

fn write(journal: &journal::Journal, path: &str) -> Result<(), String> {
    let text = serde_json::to_string_pretty(journal).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("{path}: {e}"))
}

fn number(text: &str) -> Result<u64, String> {
    text.parse().map_err(|_| USAGE.to_owned())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        ["drive", ..] => drive(&args[1..]),
        ["names"] => {
            for (name, _) in journal::curated() {
                println!("{name}");
            }
            Ok(())
        }
        ["written", name, seed, out] => number(seed)
            .and_then(|seed| journal::curated_run(name, seed))
            .and_then(|j| write(&j, out)),
        ["tour", seed, steps, out, plant @ ..] => number(seed)
            .and_then(|seed| {
                let steps = usize::try_from(number(steps)?).map_err(|e| e.to_string())?;
                journal::tour(seed, steps, plant.first().copied())
            })
            .and_then(|j| write(&j, out)),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
