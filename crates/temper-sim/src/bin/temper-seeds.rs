//! `temper-seeds`: the seed checks of the install gate (S-VERIFY-10), a program of its own that admission runs as it runs
//! its solvers, so the simulator is linked into no kernel binary and a crash in it is a refusal, not admission's.
//!
//! ```text
//! temper-seeds < spec.qnt                 every seed of the fixed set, as admission runs it
//! temper-seeds --seed <n> < spec.qnt      that one seed again, as anyone can replay a failing run
//! temper-seeds --built-from               what it was built from (C-13)
//! ```
//!
//! It reads the bundle from its input, through the one loader, and nothing else of the machine. It prints the answer
//! `temper_check::vacuity::SeedAnswer` reads, one line each, and exits 0 when every seed passed, 1 when one failed, and
//! 2 when it could not run. The checks each run holds are the quint-apps scenarios', compiled here from their own files,
//! so there is one copy of them.
#![forbid(unsafe_code)]

#[allow(dead_code, clippy::type_complexity)]
#[path = "../../../../scenarios/kernel/quint-apps/table_workload.rs"]
mod table_workload;
#[allow(dead_code)]
#[path = "../../../../scenarios/kernel/quint-apps/watching.rs"]
mod watching;

use std::cell::RefCell;
use std::rc::Rc;

use temper_check::gate::{bundle_hash, load_bytes};
use temper_check::vacuity::{SEED_SET, SeedAnswer};
use temper_io::{ExitCode, arguments, read_text, say};
use temper_ir::built_from;
use temper_sim::admission_seeds::{
    CLIENTS, Deploying, Redeploying, WatchingTheDeploy, every_move_permitted, held, landed_over, run_seed,
};
use temper_sim::clients::Clients;

use table_workload::{Seen, TableAsks};
use watching::Watching;

/// Its input, which only a pipe gives it.
const INPUT: &str = "/dev/stdin";

fn main() -> ExitCode {
    let args = arguments();
    let seeds: Vec<u64> = match args.as_slice() {
        [] => SEED_SET.to_vec(),
        [flag, seed] if flag == "--seed" => match seed.parse() {
            Ok(seed) => vec![seed],
            Err(_) => return will_not_run("--seed takes a number"),
        },
        [flag] if flag == "--built-from" => {
            say(&format!("temper-seeds: {}", built_from::said()));
            return ExitCode::SUCCESS;
        }
        _ => return will_not_run("usage: temper-seeds [--seed <n>] < spec.qnt"),
    };
    let text = match read_text(INPUT) {
        Ok(text) => text,
        Err(failure) => return will_not_run(&format!("its input: {} ({})", failure.doing, failure.kind)),
    };
    let hash = bundle_hash(text.as_bytes());
    let app = match load_bytes(&text) {
        Ok(admitted) => every_move_permitted(admitted.ir),
        Err(refusal) => return will_not_run(&format!("the one loader refused the bundle: {refusal:?}")),
    };
    let mut answer = SeedAnswer {
        bundle: hash.clone(),
        ..SeedAnswer::default()
    };
    let mut landed = Vec::new();
    let mut adopted_apart = 0_u64;
    for seed in seeds {
        let seen = Seen::default();
        let deploying = Rc::new(RefCell::new(Deploying::default()));
        let asks = Redeploying::over(TableAsks::over(app.clone(), seen.clone()), &hash, Rc::clone(&deploying));
        let checks = WatchingTheDeploy::over(Watching::over(app.clone(), seen), Rc::clone(&deploying));
        let mut run = Clients::new(CLIENTS, asks, checks);
        let (ran, faults) = run_seed(seed, held(app.clone(), &hash), &mut run, |checks| checks.checks.seen.commits);
        answer.runs.push(ran);
        landed.push(faults);
        adopted_apart = adopted_apart.saturating_add(deploying.borrow().adopted_apart());
        if let Some(why) = deploying.borrow().stopped() {
            answer.notes.push(format!("seed {seed}: the redeploy stopped: {why}"));
        }
    }
    answer.landed = landed_over(&landed, adopted_apart);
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
