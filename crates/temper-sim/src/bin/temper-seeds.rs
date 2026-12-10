//! `temper-seeds`: the install checks' seed checks (S-VERIFY-10), a program of its own that admission runs as it runs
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
//! 2 when it could not run. Before the set it runs the steady-input check (`temper_simulate::steady`), and if that
//! does not pass its one line begins `temper-seeds: steady: ` with why, and it exits 1 having run no seed.
//! The checks each run holds are compiled here from scenarios/suite/seeds/, their one copy, which
//! decision 204 (a) moved there unchanged from the old quint-apps scenarios.
#![forbid(unsafe_code)]

#[allow(dead_code, clippy::type_complexity)]
#[path = "../../../../scenarios/suite/seeds/table_workload.rs"]
mod table_workload;
#[allow(dead_code)]
#[path = "../../../../scenarios/suite/seeds/watching.rs"]
mod watching;

use temper_io::{ExitCode, arguments, at_once, read_text, run_with_input, say};
use temper_ir::built_from;
use temper_ir::seed_answer::{STEADY_SAID, SeedAnswer, SeedInput, seed_set};
use temper_ir::values::Name;
use temper_kernel::module_call::{EgressReply, EgressRequest};
use temper_load::loader::load_verified_source;
use temper_sim::admission_seeds::{
    CLIENTS, every_move_permitted, held, landed_over, modules_of, outside_of, run_seed, second_bundle_hash,
    seed_verdict_text,
};
use temper_sim::clients::Clients;
use temper_simulate::steady::steady_of;
use temper_simulate::world::{CallAt, EgressReplies};
use temper_step::interpret::reads_and_writes::calls_out;

use table_workload::{Seen, TableAsks};
use watching::Watching;

/// Its input, which only a pipe gives it.
const INPUT: &str = "/dev/stdin";

/// Every outside answer the steady-input check hears: a plain 200 with nothing in it, as the seeds' outside world answers.
struct HeldTheSame;

impl EgressReplies for HeldTheSame {
    fn module_call(&mut self, _place: u32, _request: &EgressRequest, _at: &CallAt<'_>) -> EgressReply {
        plain_ok()
    }

    fn outside_call(&mut self, _destination: &Name) -> EgressReply {
        plain_ok()
    }
}

fn plain_ok() -> EgressReply {
    EgressReply::Answered {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    }
}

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
    let (hash, app, compiled) = match SeedInput::read_bundle(&text) {
        Ok(Some(input)) => match load_verified_source(&input.bundle, &input.bytes) {
            Ok(app) => (input.bundle, every_move_permitted(app), input.modules),
            Err(why) => return will_not_run(&format!("bundle source did not load: {why:?}")),
        },
        Ok(None) => match SeedInput::read(&text) {
            Ok((hash, app, compiled)) => (hash, every_move_permitted(app), compiled),
            Err(why) => return will_not_run(&why.to_string()),
        },
        Err(why) => return will_not_run(&why.to_string()),
    };
    // The steady-input check first, as admission runs the set: its timers fired again and again on the starts admission's
    // explorer gives, every outside answer held the same, and its real modules run (t-temper-v2-steady-input-dst).
    let artefacts: Vec<_> = modules_of(&app, &compiled)
        .into_iter()
        .flat_map(|of| of.artefacts)
        .collect();
    let starts = match SeedInput::steady_starts(&text) {
        Ok(starts) => starts,
        Err(why) => return will_not_run(&why.to_string()),
    };
    if args.is_empty()
        && let Err(why) = steady_of(&app, &artefacts, &starts, || HeldTheSame)
    {
        say(&format!("{STEADY_SAID}{why}"));
        return ExitCode::FAILURE;
    }
    // The simulator holds one run per process (SQLite's random generator is the process's: temperd-simdisk's
    // begin_run), and each run seeds that generator afresh, so a seed's run is the same in any process. The set runs as
    // one process of this program per seed, all at once, taken in seed order; if any of them gives no answer, the set
    // runs here one after another, as it always did.
    if args.is_empty()
        && let Some(apart) = each_apart(&seeds, &text, &hash)
    {
        return said(&apart);
    }
    let mut answer = SeedAnswer {
        bundle: hash.clone(),
        ..SeedAnswer::default()
    };
    let mut landed = Vec::new();
    let mut outside_faults = 0_u64;
    let mut second_version_commits = 0_u64;
    let v2_hash = second_bundle_hash(&hash);
    let v2_verdict = seed_verdict_text(&v2_hash, &hash);
    for &seed in &seeds {
        let seen = Seen::default();
        let asks = TableAsks::over(app.clone(), seen.clone());
        let watching = Watching::over_versions(
            (hash.clone(), app.clone()),
            (v2_hash.clone(), app.clone(), v2_verdict.clone()),
            seen,
        );
        let mut run = Clients::new(CLIENTS, asks, watching);
        let (outside, modules) = (outside_of(&app, seed), modules_of(&app, &compiled));
        let held = (held(app.clone(), &hash), modules);
        let (ran, faults, failed_outside) = run_seed(seed, held, Some((&v2_hash, &app)), outside, &mut run, |checks| {
            checks.seen.commits
        });
        second_version_commits = second_version_commits.saturating_add(run.checks.seen.v2_commits);
        answer.runs.push(ran);
        landed.push(faults);
        outside_faults = outside_faults.saturating_add(failed_outside);
    }
    answer.landed = landed_over(
        &landed,
        calls_out(&app).then_some(outside_faults),
        second_version_commits,
    );
    said(&answer)
}

/// The set, one process of this program per seed (`--seed <n>`), all at once, joined in seed order: the runs one after
/// another and each fault kind's landings summed, as one process running them would say. `None` when any of them gave
/// no answer of its one seed on this bundle.
fn each_apart(seeds: &[u64], input: &str, hash: &str) -> Option<SeedAnswer> {
    let own = std::env::current_exe().ok()?;
    let own = own.to_str()?;
    let answers = at_once(seeds, |&seed| {
        let ran = run_with_input(own, &["--seed".to_string(), seed.to_string()], input).ok()?;
        let answer = SeedAnswer::decoded(ran.output.lines().next()?).ok()?;
        let one = answer.runs.len() == 1 && answer.runs.first().is_some_and(|run| run.seed == seed);
        (matches!(ran.code, Some(0 | 1)) && one && answer.bundle == hash).then_some(answer)
    });
    let mut answers = answers.into_iter();
    let mut whole = answers.next()??;
    for answer in answers {
        let answer = answer?;
        let kinds = |of: &SeedAnswer| of.landed.iter().map(|(kind, _)| kind.clone()).collect::<Vec<_>>();
        if kinds(&answer) != kinds(&whole) {
            return None;
        }
        for ((_, times), (_, more)) in whole.landed.iter_mut().zip(answer.landed) {
            *times = times.saturating_add(more);
        }
        whole.runs.extend(answer.runs);
    }
    Some(whole)
}

/// The answer said: its first line is what admission reads, through the IR's one decoder; the rest is the same, for a
/// person.
fn said(answer: &SeedAnswer) -> ExitCode {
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
