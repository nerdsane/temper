//! `temper-seeds`: the seed checks of the install gate (S-VERIFY-10), a program of its own that admission runs as it runs
//! its solvers, so the simulator is linked into no kernel binary and a crash in it is a refusal, not admission's.
//!
//! ```text
//! temper-seeds < input                    every seed of the fixed set, as admission runs it
//! temper-seeds --seed <n> < input         that one seed again, as anyone can replay a failing run
//! temper-seeds --built-from               what it was built from (C-13)
//! ```
//!
//! Its input is what admission hands it (`temper_ir::seed_answer::SeedInput`): the bundle's hash, and the app the one
//! loader made of it as the IR's canonical bytes, so it links no loader and reads nothing else of the machine.
//! `checks/vacuity-and-seeds/seed_input.rs` writes that input from a bundle, for anyone replaying a run. It prints the answer
//! `temper_ir::seed_answer::SeedAnswer` decodes on its first line, then the same in words, one line each, and exits 0 when every seed passed, 1 when one failed, and
//! 2 when it could not run. The checks each run holds are the quint-apps scenarios', compiled here from their own files,
//! so there is one copy of them.
#![forbid(unsafe_code)]

#[allow(dead_code, clippy::type_complexity)]
#[path = "../../../../scenarios/kernel/quint-apps/table_workload.rs"]
mod table_workload;
#[allow(dead_code)]
#[path = "../../../../scenarios/kernel/quint-apps/watching.rs"]
mod watching;

use temper_io::{ExitCode, arguments, read_text, say};
use temper_ir::built_from;
use temper_ir::kinds::action::FollowOn;
use temper_ir::seed_answer::{SeedAnswer, SeedInput, seed_set};
use temper_sim::admission_seeds::{CLIENTS, every_move_permitted, held, landed_over, outside_of, run_seed};
use temper_sim::clients::Clients;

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
    let (hash, app) = match SeedInput::read(&text) {
        Ok((hash, app)) => (hash, every_move_permitted(app)),
        Err(why) => return will_not_run(&format!("its input is no bundle's hash and app: {why}")),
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
        let outside = outside_of(&app, seed);
        let (ran, faults, failed_outside) = run_seed(seed, held(app.clone(), &hash), outside, &mut run, |checks| {
            checks.seen.commits
        });
        answer.runs.push(ran);
        landed.push(faults);
        outside_faults = outside_faults.saturating_add(failed_outside);
    }
    let calls_out = |follow_on: &FollowOn| matches!(follow_on, FollowOn::OutsideCall { .. });
    let any_call = app.actions.iter().any(|action| action.follow_ons.iter().any(calls_out));
    answer.landed = landed_over(&landed, any_call.then_some(outside_faults));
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
