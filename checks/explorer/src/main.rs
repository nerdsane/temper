//! The program behind `checks/48-explorer-search` and `checks/48-explorer-follow-ons`.
//!
//! `search <scratch>` holds S-VERIFY-04 and `follow-ons <scratch>` holds S-WORK-12, each on small step
//! functions of its own, checked against Stateright and TLC on the same instance. `instructions <scratch>`
//! is B-04's comparison alone, for a machine with a hardware counter to judge what `search` can't where
//! there is none. `lean-agreement <scratch>` is what `search` asks of the explorer against Lean, alone. Each
//! exits 1 when a promise fails and 2 when it can't tell, such as when TLC does not finish or there is no
//! counter.

mod budget;
mod compare;
mod fixtures;
mod follow_ons;
mod lean_agreement;
mod reference;
mod search_checks;
mod tlc;

use std::path::PathBuf;
use std::process::ExitCode;

use compare::Log;
use tlc::Tlc;

#[global_allocator]
static ALLOCATOR: budget::CountingAllocator = budget::CountingAllocator;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut log = Log::default();
    let tools = |scratch: &str| Tlc {
        modules: PathBuf::from("checks/explorer/tla"),
        scratch: PathBuf::from(scratch),
    };
    let outcome = match args[..] {
        ["search", scratch] => search_checks::run(&tools(scratch), &mut log),
        ["follow-ons", scratch] => follow_ons::run(&tools(scratch), &mut log),
        ["instructions", _] => budget::compare_instructions(&mut log),
        ["lean-agreement", _] => lean_agreement::run(&mut log),
        _ => Err("usage: explorer-check <search|follow-ons|instructions|lean-agreement> <scratch>".to_string()),
    };
    match outcome {
        Err(why) => {
            eprintln!("explorer-check: {why}");
            ExitCode::from(2)
        }
        Ok(()) if log.failures.is_empty() => ExitCode::SUCCESS,
        Ok(()) => {
            // The gate shows only the end of what a check prints.
            println!("{} failed:", log.failures.len());
            for failure in &log.failures {
                println!("FAILED: {failure}");
            }
            ExitCode::from(1)
        }
    }
}
