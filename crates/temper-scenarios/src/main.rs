//! `temper-scenarios --list`, and `temper-scenarios --run <name> --seed <n>`, which prints
//! `trace <hash>` and exits nonzero if the scenario's assertions fail.
//! `temper-scenarios --invariants` lists the suite storm's invariants, each with the IDs its `covers()` names.
//! `temper-scenarios --coverage <name> --seed <n>` runs as `--run` does, and each run says its fault coverage on
//! stderr.
//! For replay, each of these runs as `--run` does, ends the same, and prints after its `trace <hash>` line what the run
//! kept of its steps (`temper_sim::KeptSteps`): `--digests <name> --seed <n>` its trace hash every 1,024 transitions and
//! at its end, `at <transition> <hash>`; `--faults <name> --seed <n>` each fault the seed drew, `fault <transition>
//! <step>`; and `--steps <name> --seed <n> <from> <to>` each step of those transitions, `step <transition> <hash before
//! it> <step>`. A scenario may run more than one simulation; each one's lines come under `run <n> seed <seed>`, in the
//! order they ended.
#![forbid(unsafe_code)]

use std::process::ExitCode;

mod client;
#[path = "../../../scenarios/draws/mod.rs"]
mod draws;
#[path = "../../../scenarios/files/mod.rs"]
mod files;
#[path = "../../../scenarios/hooks/mod.rs"]
mod hooks;
#[path = "../../../scenarios/hotpath/mod.rs"]
mod hotpath;
#[path = "../../../scenarios/lists/mod.rs"]
mod lists;
#[path = "../../../scenarios/migrate/mod.rs"]
mod migrate;
#[path = "../../../scenarios/status/mod.rs"]
mod status;
#[path = "../../../scenarios/suite/mod.rs"]
mod suite;
#[path = "../../../scenarios/taken_up/mod.rs"]
mod taken_up;
#[path = "../../../scenarios/timers/mod.rs"]
mod timers;

/// A scenario's ending: its trace hash, and what failed if something did.
pub struct Ending {
    pub trace: String,
    pub failed: Option<String>,
}
impl Ending {
    pub fn passed(trace: String) -> Self {
        Self { trace, failed: None }
    }
    pub fn failed(trace: String, message: impl Into<String>) -> Self {
        Self {
            trace,
            failed: Some(message.into()),
        }
    }
}

/// One runnable scenario.
pub struct Entry {
    pub name: &'static str,
    pub run: fn(u64) -> Ending,
}

fn every_scenario() -> impl Iterator<Item = &'static Entry> {
    suite::SCENARIOS
        .iter()
        .chain(lists::SCENARIOS)
        .chain(files::SCENARIOS)
        .chain(hotpath::SCENARIOS)
        .chain(status::SCENARIOS)
        .chain(draws::SCENARIOS)
        .chain(timers::SCENARIOS)
        .chain(migrate::SCENARIOS)
        .chain(taken_up::SCENARIOS)
        .chain(hooks::SCENARIOS)
}

fn run(name: &str, seed: u64) -> ExitCode {
    let Some(scenario) = every_scenario().find(|e| e.name == name).map(|e| e.run) else {
        eprintln!("no scenario named {name}");
        return ExitCode::from(2);
    };
    let ending = scenario(seed);
    println!("trace {}", ending.trace);
    match ending.failed {
        None => ExitCode::SUCCESS,
        Some(message) => {
            eprintln!("{name} seed {seed}: {message}");
            ExitCode::FAILURE
        }
    }
}

/// As [`run`], and then what each run kept of its steps, one line each, after the trace line.
fn kept(name: &str, seed: &str, kept: temper_sim::KeptSteps) -> ExitCode {
    let Ok(seed) = seed.parse() else {
        eprintln!("a seed is a number: {seed}");
        return ExitCode::from(2);
    };
    temper_sim::keep_steps(kept);
    let ended = run(name, seed);
    for line in temper_sim::take_step_lines() {
        println!("{line}");
    }
    ended
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--list"] => {
            for entry in every_scenario() {
                println!("{}", entry.name);
            }
            ExitCode::SUCCESS
        }
        // What `temper-v2 dst` holds each suite invariant's covers line to: its name and its `covers()`.
        ["--invariants"] => {
            for invariant in (suite::INVARIANTS)() {
                println!("{} {}", invariant.name(), invariant.covers().join(","));
            }
            ExitCode::SUCCESS
        }
        ["--run", name, "--seed", seed] => match seed.parse() {
            Ok(seed) => run(name, seed),
            Err(_) => {
                eprintln!("a seed is a number: {seed}");
                ExitCode::from(2)
            }
        },
        // As --run, and each run the scenario made also says on stderr which fault kinds did harm, which it had on and
        // never landed, and every path the production code and the harness recorded taking (`Sim::fault_coverage`).
        ["--coverage", name, "--seed", seed] => match seed.parse() {
            Ok(seed) => {
                temper_sim::keep_fault_coverage();
                let ended = run(name, seed);
                for line in temper_sim::take_fault_coverage() {
                    eprintln!("{line}");
                }
                ended
            }
            Err(_) => {
                eprintln!("a seed is a number: {seed}");
                ExitCode::from(2)
            }
        },
        ["--digests", name, "--seed", seed] => kept(name, seed, temper_sim::KeptSteps::Digests),
        ["--faults", name, "--seed", seed] => kept(name, seed, temper_sim::KeptSteps::Faults),
        ["--steps", name, "--seed", seed, from, to] => match (from.parse(), to.parse()) {
            (Ok(from), Ok(to)) => kept(name, seed, temper_sim::KeptSteps::Steps { from, to }),
            _ => {
                eprintln!("transitions are numbers: {from} {to}");
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!(
                "usage: temper-scenarios --list | --run <name> --seed <n> | --digests|--faults <name> --seed <n> | \
                 --steps <name> --seed <n> <from> <to>"
            );
            ExitCode::from(2)
        }
    }
}
