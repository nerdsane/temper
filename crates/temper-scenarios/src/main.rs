//! `temper-scenarios --list`, and `temper-scenarios --run <name> --seed <n>`, which prints
//! `trace <hash>` and exits nonzero if the scenario's assertions fail.
//! `temper-scenarios --known-failing` lists scenarios that fail on the pinned runtime, by fact.
//! `temper-scenarios --coverage <name> --seed <n>` runs as `--run` does, and each run says its fault coverage on
//! stderr.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[path = "../../../scenarios/auth/agent-kind/mod.rs"]
mod auth_agent_kind;
#[path = "../../../scenarios/auth/caller-identity/mod.rs"]
mod auth_caller_identity;
mod client;
#[path = "../../../scenarios/door/declared-destinations/mod.rs"]
mod door_declared_destinations;
mod grants;
mod heavy;
#[path = "../../../scenarios/host/conformance/mod.rs"]
mod host_conformance;
#[path = "../../../scenarios/host/host-conformance-kit/mod.rs"]
mod host_conformance_kit;
#[path = "../../../scenarios/kernel/app-input/mod.rs"]
mod kernel_app_input;
#[path = "../../../scenarios/kernel/commit-core/mod.rs"]
mod kernel_commit_core;
#[path = "../../../scenarios/kernel/confirmed-outcomes/mod.rs"]
mod kernel_confirmed_outcomes;
#[path = "../../../scenarios/kernel/deploy-one-node/mod.rs"]
mod kernel_deploy_one_node;
#[path = "../../../scenarios/kernel/idempotent-retries/mod.rs"]
mod kernel_idempotent_retries;
#[path = "../../../scenarios/kernel/log-chain/mod.rs"]
mod kernel_log_chain;
#[path = "../../../scenarios/kernel/messages-between-actors/mod.rs"]
mod kernel_messages_between_actors;
#[path = "../../../scenarios/kernel/module-node/mod.rs"]
mod kernel_module_node;
#[path = "../../../scenarios/kernel/outside-effects/mod.rs"]
mod kernel_outside_effects;
#[path = "../../../scenarios/kernel/quint-apps/mod.rs"]
mod kernel_quint_apps;
#[path = "../../../scenarios/kernel/start-path/mod.rs"]
mod kernel_start_path;
#[path = "../../../scenarios/kernel/timers/mod.rs"]
mod kernel_timers;
#[path = "../../../scenarios/kernel/typed-status/mod.rs"]
mod kernel_typed_status;
#[path = "../../../scenarios/kernel/unique-key-claims/mod.rs"]
mod kernel_unique_key_claims;
mod known;
#[path = "../../../scenarios/policy/authorized-door/mod.rs"]
mod policy_authorized_door;
#[path = "../../../scenarios/policy/policy-engine/mod.rs"]
mod policy_policy_engine;
#[path = "../../../scenarios/policy/policy-first/mod.rs"]
mod policy_policy_first;
#[path = "../../../scenarios/policy/typed-refusals/mod.rs"]
mod policy_typed_refusals;
#[path = "../../../scenarios/read/api-and-install/mod.rs"]
mod read_api_and_install;
#[path = "../../../scenarios/read/first-path/mod.rs"]
mod read_first_path;
#[path = "../../../scenarios/read/history-reads/mod.rs"]
mod read_history_reads;
#[path = "../../../scenarios/read/read-door/mod.rs"]
mod read_read_door;
#[path = "../../../scenarios/read/real-app-inputs/mod.rs"]
mod read_real_app_inputs;
mod sample;
#[path = "../../../scenarios/sim/foundation/mod.rs"]
mod sim_foundation;
#[path = "../../../scenarios/sim/trace_check/mod.rs"]
mod sim_trace_check;
#[path = "../../../scenarios/tenant/platform-logs-and-apps/mod.rs"]
mod tenant_platform_logs_and_apps;
mod trace_check;
#[path = "../../../scenarios/verify/one-meaning-cross-checks/mod.rs"]
mod verify_one_meaning;
mod workload;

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
    sim_foundation::SCENARIOS
        .iter()
        .chain(host_conformance::SCENARIOS)
        .chain(host_conformance_kit::SCENARIOS)
        .chain(sim_trace_check::SCENARIOS)
        .chain(tenant_platform_logs_and_apps::SCENARIOS)
        .chain(door_declared_destinations::SCENARIOS)
        .chain(policy_policy_engine::SCENARIOS)
        .chain(policy_typed_refusals::SCENARIOS)
        .chain(policy_policy_first::SCENARIOS)
        .chain(read_read_door::SCENARIOS)
        .chain(read_history_reads::SCENARIOS)
        .chain(kernel_app_input::SCENARIOS)
        .chain(kernel_commit_core::SCENARIOS)
        .chain(verify_one_meaning::SCENARIOS)
        .chain(kernel_confirmed_outcomes::SCENARIOS)
        .chain(kernel_deploy_one_node::SCENARIOS)
        .chain(auth_caller_identity::SCENARIOS)
        .chain(kernel_idempotent_retries::SCENARIOS)
        .chain(kernel_outside_effects::SCENARIOS)
        .chain(kernel_module_node::SCENARIOS)
        .chain(kernel_timers::SCENARIOS)
        .chain(policy_authorized_door::SCENARIOS)
        .chain(kernel_messages_between_actors::SCENARIOS)
        .chain(kernel_log_chain::SCENARIOS)
        .chain(kernel_unique_key_claims::SCENARIOS)
        .chain(kernel_typed_status::SCENARIOS)
        .chain(read_first_path::SCENARIOS)
        .chain(read_real_app_inputs::SCENARIOS)
        .chain(read_api_and_install::SCENARIOS)
        .chain(kernel_start_path::SCENARIOS)
        .chain(auth_agent_kind::SCENARIOS)
        .chain(kernel_quint_apps::SCENARIOS)
}

/// The known-failing facts of folders past host/conformance, each list kept in its own folder.
fn known_elsewhere() -> impl Iterator<Item = &'static known::KnownFailing> {
    read_real_app_inputs::KNOWN_FAILING
        .iter()
        .chain(read_api_and_install::KNOWN_FAILING)
        .chain(kernel_unique_key_claims::KNOWN_FAILING)
        .chain(kernel_idempotent_retries::KNOWN_FAILING)
        .chain(kernel_outside_effects::KNOWN_FAILING)
        .chain(kernel_log_chain::KNOWN_FAILING)
}

fn run(name: &str, seed: u64) -> ExitCode {
    let listed = every_scenario().find(|e| e.name == name).map(|e| e.run);
    let listed = listed.or_else(|| known_elsewhere().find(|k| k.scenario == name).map(|k| k.run));
    let known = host_conformance::KNOWN_FAILING.iter().find(|k| k.scenario == name);
    let Some(scenario) = listed.or_else(|| known.map(|k| k.run)) else {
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
        ["--known-failing"] => {
            for known in host_conformance::KNOWN_FAILING {
                println!(
                    "{}\t{}\t{}\t{}",
                    known.scenario, known.fact, known.seed, known.description
                );
            }
            for known in known_elsewhere() {
                let seeds = if known.every_seed { "every seed" } else { "its seed" };
                println!(
                    "{}\t{}\t{}\t{}\t{seeds}\t{}",
                    known.scenario,
                    known.fact,
                    known.seed,
                    known.description,
                    known.fails_with.join(" | ")
                );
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
        // never landed, and every path the real code and the harness recorded taking (`Sim::fault_coverage`).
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
        _ => {
            eprintln!("usage: temper-scenarios --list | --known-failing | --run <name> --seed <n>");
            ExitCode::from(2)
        }
    }
}
