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

#[path = "../../../scenarios/agent_cap/mod.rs"]
mod agent_cap;
#[path = "../../../scenarios/app_scope/mod.rs"]
mod app_scope;
#[path = "../../../scenarios/armed_timer_upgrade/mod.rs"]
mod armed_timer_upgrade;
#[path = "../../../scenarios/at_cap/mod.rs"]
mod at_cap;
#[path = "../../../scenarios/authorize_turns/mod.rs"]
mod authorize_turns;
#[path = "../../../scenarios/bad_input/mod.rs"]
mod bad_input;
#[path = "../../../scenarios/cap_follow_on/mod.rs"]
mod cap_follow_on;
#[path = "../../../scenarios/cap_marks/mod.rs"]
mod cap_marks;
#[path = "../../../scenarios/cap_turns/mod.rs"]
mod cap_turns;
mod client;
#[path = "../../../scenarios/clock/mod.rs"]
mod clock;
#[path = "../../../scenarios/converters/mod.rs"]
mod converters;
#[path = "../../../scenarios/draws/mod.rs"]
mod draws;
#[path = "../../../scenarios/files/mod.rs"]
mod files;
#[path = "../../../scenarios/hooks/mod.rs"]
mod hooks;
#[path = "../../../scenarios/hotpath/mod.rs"]
mod hotpath;
#[path = "../../../scenarios/issuers/mod.rs"]
mod issuers;
#[path = "../../../scenarios/keys/mod.rs"]
mod keys;
#[path = "../../../scenarios/leases/mod.rs"]
mod leases;
#[path = "../../../scenarios/lists/mod.rs"]
mod lists;
#[path = "../../../scenarios/migrate/mod.rs"]
mod migrate;
#[path = "../../../scenarios/one_trace/mod.rs"]
mod one_trace;
#[path = "../../../scenarios/policy_input/mod.rs"]
mod policy_input;
#[path = "../../../scenarios/roles_bound_pass/mod.rs"]
mod roles_bound_pass;
#[path = "../../../scenarios/roles_crash/mod.rs"]
mod roles_crash;
#[path = "../../../scenarios/roles_from_records/mod.rs"]
mod roles_from_records;
#[path = "../../../scenarios/roles_in_order/mod.rs"]
mod roles_in_order;
#[path = "../../../scenarios/roles_refused/mod.rs"]
mod roles_refused;
#[path = "../../../scenarios/simulate/mod.rs"]
mod simulate;
#[path = "../../../scenarios/status/mod.rs"]
mod status;
#[path = "../../../scenarios/suite/mod.rs"]
mod suite;
#[path = "../../../scenarios/supervise/mod.rs"]
mod supervise;
#[path = "../../../scenarios/taken_up/mod.rs"]
mod taken_up;
#[path = "../../../scenarios/telemetry/mod.rs"]
mod telemetry;
#[path = "../../../scenarios/timers/mod.rs"]
mod timers;
#[path = "../../../scenarios/upgrade/mod.rs"]
mod upgrade;
#[path = "../../../scenarios/upgrade_standing/mod.rs"]
mod upgrade_standing;
#[path = "../../../scenarios/wake_once/mod.rs"]
mod wake_once;

/// A scenario's ending: its trace hash, and what failed if something did. Its trace is never empty: an ending whose run
/// kept no trace of its own, as one that fails before its simulation starts or runs none, has the hash of what it says
/// ([`trace_of`]), since a seed's line is `<scenario> seed <n> trace <hash>` and the comparison of a push's seeds with
/// its base's drops a line with no hash, failed or not (review rv-b6ae8fde55).
pub struct Ending {
    pub trace: String,
    pub failed: Option<String>,
}
impl Ending {
    pub fn passed(trace: String) -> Self {
        Self {
            trace: or_the_hash_of(trace, ""),
            failed: None,
        }
    }
    pub fn failed(trace: String, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            trace: or_the_hash_of(trace, &message),
            failed: Some(message),
        }
    }
}

/// A trace hash of this text, the same on every run and machine: 64-bit FNV-1a, in 16 hex digits as a simulation's.
pub fn trace_of(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// This trace, or the hash of what the ending says when the run kept none.
fn or_the_hash_of(trace: String, said: &str) -> String {
    if trace.is_empty() { trace_of(said) } else { trace }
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
        .chain(leases::SCENARIOS)
        .chain(supervise::SCENARIOS)
        .chain(clock::SCENARIOS)
        .chain(timers::SCENARIOS)
        .chain(migrate::SCENARIOS)
        .chain(upgrade::SCENARIOS)
        .chain(taken_up::SCENARIOS)
        .chain(hooks::SCENARIOS)
        .chain(issuers::SCENARIOS)
        .chain(keys::SCENARIOS)
        .chain(telemetry::SCENARIOS)
        .chain(app_scope::SCENARIOS)
        .chain(one_trace::SCENARIOS)
        .chain(converters::SCENARIOS)
        .chain(simulate::SCENARIOS)
        .chain(wake_once::SCENARIOS)
        .chain(authorize_turns::SCENARIOS)
        .chain(bad_input::SCENARIOS)
        .chain(policy_input::SCENARIOS)
        .chain(roles_from_records::SCENARIOS)
        .chain(roles_crash::SCENARIOS)
        .chain(armed_timer_upgrade::SCENARIOS)
        .chain(agent_cap::SCENARIOS)
        .chain(cap_follow_on::SCENARIOS)
        .chain(roles_bound_pass::SCENARIOS)
        .chain(roles_refused::SCENARIOS)
        .chain(roles_in_order::SCENARIOS)
        .chain(upgrade_standing::SCENARIOS)
        .chain(at_cap::SCENARIOS)
        .chain(cap_marks::SCENARIOS)
        .chain(cap_turns::SCENARIOS)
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
