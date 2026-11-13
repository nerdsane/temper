//! `temper-seeds`: the seed checks of the install gate (S-VERIFY-10), a program of its own that admission runs as it runs
//! its solvers, so the simulator is linked into no kernel binary and a crash in it is a refusal, not admission's.
//!
//! ```text
//! temper-seeds < input                    every seed of the fixed set, as admission runs it
//! temper-seeds --seed <n> < input         that one seed again, as anyone can replay a failing run
//! temper-seeds --built-from               what it was built from (C-13)
//! ```
//!
//! Its input is what admission hands it (`temper_ir::seed_answer::SeedInput`): the bundle's hash, the app the one
//! loader made of it as the IR's canonical bytes, and what admission compiled of each of its modules, so it links no
//! loader and reads nothing else of the machine. Its nodes load those modules as a node loads a verdict's.
//! `checks/vacuity-and-seeds/seed_input.rs` writes that input from a bundle and the verdict journaled on it, for anyone
//! replaying a run. It prints the answer
//! `temper_ir::seed_answer::SeedAnswer` decodes on its first line, then the same in words, one line each, and exits 0 when every seed passed, 1 when one failed, and
//! 2 when it could not run. The checks each run holds are compiled here from scenarios/suite/seeds/, their one copy, which
//! decision 204 (a) moved there unchanged from the old quint-apps scenarios.
#![forbid(unsafe_code)]

#[allow(dead_code, clippy::type_complexity)]
#[path = "../../../../scenarios/suite/seeds/table_workload.rs"]
mod table_workload;
#[allow(dead_code)]
#[path = "../../../../scenarios/suite/seeds/watching.rs"]
mod watching;

use temper_io::{ExitCode, arguments, read_text, say};
use temper_ir::built_from;
use temper_ir::seed_answer::{SeedAnswer, SeedInput, seed_set};
use temper_sim::admission_seeds::{CLIENTS, every_move_permitted, held, landed_over, modules_of, outside_of, run_seed};
use temper_sim::clients::Clients;
use temper_step::interpret::reads_and_writes::calls_out;

use table_workload::{Seen, TableAsks};
use watching::Watching;

/// Its input, which only a pipe gives it.
const INPUT: &str = "/dev/stdin";

fn main() -> ExitCode {
    let args = arguments();
    let seeds: Vec<u64> = match args.as_slice() {
        [] => seed_set(),
        [flag, seed] if flag == "--seed" => match seed.parse() {
            Ok(seed) => vec![seed],
            Err(_) => return will_not_run("--seed takes a number"),
        },
        [flag] if flag == "--built-from" => {
            say(&format!("temper-seeds: {}", built_from::said()));
            return ExitCode::SUCCESS;
        }
        _ => return will_not_run("usage: temper-seeds [--seed <n>] < its input"),
    };
    let text = match read_text(INPUT) {
        Ok(text) => text,
        Err(failure) => return will_not_run(&format!("its input: {} ({})", failure.doing, failure.kind)),
    };
    let (hash, app, compiled) = match SeedInput::read(&text) {
        Ok((hash, app, compiled)) => (hash, every_move_permitted(app), compiled),
        Err(why) => return will_not_run(&why.to_string()),
    };
    let mut answer = SeedAnswer {
        bundle: hash.clone(),
        ..SeedAnswer::default()
    };
    let mut landed = Vec::new();
    let mut outside_faults = 0_u64;
    for seed in seeds {
        let seen = Seen::default();
        let asks = TableAsks::over(app.clone(), seen.clone());
        let mut run = Clients::new(CLIENTS, asks, Watching::over(app.clone(), seen));
        let (outside, modules) = (outside_of(&app, seed), modules_of(&app, &compiled));
        let held = (held(app.clone(), &hash), modules);
        let (ran, faults, failed_outside) = run_seed(seed, held, outside, &mut run, |checks| checks.seen.commits);
        answer.runs.push(ran);
        landed.push(faults);
        outside_faults = outside_faults.saturating_add(failed_outside);
    }
    answer.landed = landed_over(&landed, calls_out(&app).then_some(outside_faults));
    // The first line is the answer admission reads, through the IR's one decoder; the rest is the same, for a person.
    let Some(encoded) = answer.encoded() else {
        return will_not_run("its answer has no canonical form");
    };
    say(&encoded);
    for line in answer.lines() {
        say(&line);
    }
    if answer.runs.iter().all(|run| run.failed.is_none()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn will_not_run(why: &str) -> ExitCode {
    say(&format!("temper-seeds: will not run: {why}"));
    ExitCode::from(2)
}
