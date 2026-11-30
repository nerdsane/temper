//! messages-model check [--size=<name>] [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym]
//!   [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
//!
//! Prints each property's result, the states explored, each witness reached or not and
//! the label, and appends one line to the file named by env SM_LOG (UTC time, the command
//! in env SM_CMD, the result per property, states, seconds, label). README.md lists the
//! sizes and every --set name.
//!
//! The files, in reading order: config.rs (section 2's constants and choices, the sizes),
//! records.rs (3.2's records and fold), state.rs (3.3 to 3.5), steps.rs (section 4),
//! properties.rs (sections 5 and 6). What only serves the search is apart: search.rs
//! (pruning, state identity, ghost bookkeeping), fairness.rs (the fair-cycle search) and
//! runs.rs (the run modes and what they print).

mod config;
mod fairness;
mod properties;
mod records;
mod runs;
mod search;
mod state;
mod steps;

use config::*;
use runs::RunOptions;
use state::KernelState;
use stateright::{Model, Property};
use steps::Step;

impl Model for MessagesModel {
    type State = KernelState;
    type Action = Step;
    fn init_states(&self) -> Vec<KernelState> {
        self.initial_states()
    }
    fn actions(&self, state: &KernelState, steps: &mut Vec<Step>) {
        self.candidate_steps(state, steps)
    }
    fn next_state(&self, state: &KernelState, step: Step) -> Option<KernelState> {
        MessagesModel::next_state(self, state, step)
    }
    fn properties(&self) -> Vec<Property<Self>> {
        let mut checked = vec![];
        if self.config.check == CheckKind::Safety {
            for property in properties::SAFETY_PROPERTIES.iter().filter(|property| (property.applies)(self)) {
                checked.push(Property::always(property.id, property.holds));
            }
            for witness in properties::WITNESSES.iter().filter(|witness| (witness.can_occur)(self)) {
                checked.push(Property::sometimes(witness.id, witness.reached));
            }
        } else {
            checked.push(Property::always("L-4 MessageEnds", |model: &MessagesModel, state: &KernelState| {
                !model.no_step_enabled(state) || properties::every_committed_message_has_an_outcome(model, state)
            }));
            checked.push(Property::sometimes("W-L4", |model: &MessagesModel, state: &KernelState| {
                model.no_step_enabled(state) && properties::every_message_ended_after_a_crash_or_steal(model, state)
            }));
        }
        checked
    }
}

fn exit_with(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: messages-model check [--size=<name>] [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym] [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]";
    if args.first().map(String::as_str) != Some("check") {
        exit_with(usage);
    }
    let mut options = RunOptions { mode: "bfs".into(), symmetry: false, depth: None, walks: 100_000, seed: 1, threads: 4, time_limit: 1140, show: None };
    let (mut size_name, mut sets, mut check) = (None, vec![], CheckKind::Safety);
    let mut remaining = args[1..].iter();
    while let Some(arg) = remaining.next() {
        let (name, value) = arg.split_once('=').unwrap_or((arg.as_str(), ""));
        match name {
            "--size" => size_name = Some(value.to_string()),
            "--set" => sets.push(if value.is_empty() { remaining.next().cloned().unwrap_or_default() } else { value.to_string() }),
            "--mode" => options.mode = value.into(),
            "--sym" => options.symmetry = true,
            "--depth" => options.depth = value.parse().ok(),
            "--runs" => options.walks = value.parse().unwrap_or(options.walks),
            "--seed" => options.seed = value.parse().unwrap_or(options.seed),
            "--time" => options.time_limit = value.parse().unwrap_or(options.time_limit),
            "--threads" => options.threads = value.parse().unwrap_or(options.threads),
            "--show" => options.show = Some(value.to_string()),
            "--check" => {
                check = match value {
                    "safety" => CheckKind::Safety,
                    "quiescence" => CheckKind::Quiescence,
                    "fair" => CheckKind::Fair,
                    _ => exit_with(usage),
                }
            }
            _ => exit_with(&format!("unknown argument {arg}\n{usage}")),
        }
    }
    let mut config = named_size(size_name.as_deref().unwrap_or("reply-slice")).unwrap_or_else(|error| exit_with(&error));
    for name_and_value in &sets {
        if let Err(error) = apply_set(&mut config, name_and_value) {
            exit_with(&error)
        }
    }
    if !sets.is_empty() {
        config.size_name = format!("{} + {}", config.size_name, sets.join(" "));
    }
    if !config.choices.dedup_memory.is_v2() {
        config.window = None; // DEDUP_MEMORY = KeptForever: WINDOW and MSG_BOUND are none
        config.message_bound = None;
    }
    config.check = check;
    let model = MessagesModel::new(config);
    println!("messages-model | check {:?} | mode {} | {}", model.config.check, options.mode, runs::size_text(&model));
    println!("  {}", runs::design_text(&model.config));
    println!("  {}", runs::cuts_text(&model.config));
    let report = match (check, options.mode.as_str()) {
        (CheckKind::Fair, _) => runs::run_fair_cycle_search(model),
        (_, "sim") => runs::run_random_walks(model, &options),
        (_, "shortest") => runs::run_shortest_trace_search(model, &options),
        _ => runs::run_exhaustive_search(model, &options),
    };
    println!("label: {}", report.label);
    runs::log_run(&report);
}
