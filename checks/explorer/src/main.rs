//! The program behind `checks/48-explorer-search`, `checks/48-explorer-follow-ons` and
//! `checks/82-proof-budget`.
//!
//! `search <scratch>` holds S-VERIFY-04 and `follow-ons <solvers> <scratch>` holds S-WORK-12, each on small step
//! functions of its own and on small apps through the one step, checked against Stateright and TLC on the
//! same instance. `proof-budget <solvers>
//! <scratch>` holds B-04, and `calibrate <solvers> <scratch>` prints what B-04's numbers were worked out
//! from, by the clock, which is for its one calibration and turns nothing red. `instructions <scratch>` is
//! B-04's comparison alone, for a machine with a hardware counter to judge what `search` and `proof-budget`
//! can't where there is none. `lean-agreement <scratch>` is what `search` asks of the explorer against Lean,
//! alone. Each exits 1 when a promise fails and 2 when it can't tell, such as when TLC does not finish or
//! there is no counter. `gate-times` measures the install checks' second step on users' apps, and judges nothing.

mod apps;
mod b04;
mod bar;
mod budget;
mod compare;
mod fixtures;
mod follow_ons;
mod gate_checks;
mod gate_times;
mod lean_agreement;
mod on_the_step;
mod proof_bar;
mod reference;
mod same_states;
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
        ["follow-ons", solvers, scratch] => follow_ons::run(&tools(scratch), solvers, scratch, &mut log),
        ["instructions", _] => budget::compare_instructions(&mut log),
        ["one-side-of-the-count", side] => budget::one_side_of_the_count(side),
        ["instructions-by-valgrind", scratch] => budget::compare_by_valgrind(scratch, &mut log),
        ["proof-budget", solvers, scratch] => b04::run(solvers, scratch, &mut log),
        ["calibrate", solvers, scratch] => b04::calibrate(solvers, scratch),
        ["lean-agreement", _] => lean_agreement::run(&mut log),
        ["gate-times", solvers, out, how, ref apps @ ..] => gate_times::run(solvers, out, how, apps),
        ["bar", shape, rule, tool, threads] => threads
            .parse()
            .map_err(|_| "a number of threads".to_string())
            .and_then(|threads| bar::run(shape, rule, tool, threads)),
        ["bar-cfg", shape, rule] => bar::run(shape, rule, "cfg", 1),
        ["bar-phases", shape, rule, how] => bar::phases(shape, rule, how == "renaming"),
        ["bar-app", path, most] => most
            .parse()
            .map_err(|_| "a number of moves".to_string())
            .and_then(|most| bar::app_rules(path, most)),
        ["proof-bar", solvers, scratch, out, ref paths @ ..] => proof_bar::run(solvers, scratch, out, paths),
        _ => Err(
            "usage: explorer-check <search|instructions|lean-agreement> <scratch> | \
             <follow-ons|proof-budget|calibrate> <solvers> <scratch> | gate-times <solvers> <out> <names|counts> <app>.."
                .to_string(),
        ),
    };
    match outcome {
        // A part that stopped this run is no finding, but one that failed before it still is: findings first.
        Err(why) if log.failures.is_empty() => {
            eprintln!("explorer-check: {why}");
            ExitCode::from(2)
        }
        Err(why) => {
            eprintln!("explorer-check: {why}");
            println!("{} failed before this run stopped:", log.failures.len());
            for failure in &log.failures {
                println!("FAILED: {failure}");
            }
            ExitCode::from(1)
        }
        Ok(()) if log.failures.is_empty() && log.unrun.is_empty() => ExitCode::SUCCESS,
        Ok(()) if log.failures.is_empty() => {
            println!("{} could not run here, so this check tested less than it says:", log.unrun.len());
            for part in &log.unrun {
                println!("COULD NOT RUN: {part}");
            }
            ExitCode::from(2)
        }
        Ok(()) => {
            // The checks show only the end of what a check prints.
            println!("{} failed:", log.failures.len());
            for failure in &log.failures {
                println!("FAILED: {failure}");
            }
            ExitCode::from(1)
        }
    }
}
