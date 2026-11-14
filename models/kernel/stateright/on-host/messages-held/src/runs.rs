//! The four ways to run the model, and what each prints and logs: the exhaustive Stateright
//! search, the fair-cycle search, random walks, and the shortest-trace search.

use crate::config::*;
use crate::fairness;
use crate::properties::{self, SAFETY_PROPERTIES, WITNESSES};
use crate::search::representative;
use crate::state::KernelState;
use crate::steps::Step;
use stateright::{Checker, Model};
use std::io::Write;
use std::time::{Duration, Instant};

pub struct RunOptions {
    pub mode: String,
    pub symmetry: bool,
    pub depth: Option<usize>,
    pub walks: u64,
    pub seed: u64,
    pub threads: usize,
    pub time_limit: u64,
    pub show: Option<String>, // --show=<witness id>: print the path that reached it
}

pub struct RunReport {
    pub results: Vec<(String, String)>,
    pub states: String,
    pub seconds: f64,
    pub label: String,
}

// ------------------------------------------------------------ the label's text

fn number_or_none_text(value: Option<Time>) -> String {
    value.map_or("none".into(), |number| number.to_string())
}

fn workload_text(config: &Config) -> String {
    let operations: Vec<String> = config
        .workload
        .iter()
        .enumerate()
        .map(|(key, work)| {
            let operation = match work {
                Work::SendC => "Send(C,Arm(C,1)) on b",
                Work::SendO => "Send(O,Ping) on b",
                Work::SendB => "Send(B,Arm(B,1)) on b",
                Work::Spawn => "Spawn(1) on g",
                Work::CreateB => "Create(B) on b",
            };
            format!("k{} {operation}", key + 1)
        })
        .collect();
    format!("{}{}", operations.join(", "), if config.has_change { ", Change on c" } else { "" })
}

pub fn size_text(model: &MessagesModel) -> String {
    let config = &model.config;
    let actors: Vec<String> = model.actors.iter().map(|actor| format!("{actor:?}").to_lowercase()).collect();
    format!(
        "messages {} ({} nodes; actors {}{}; workload {}; SKEW {}, WINDOW {}, MSG_BOUND {}, MAX_TIME {} (Tick to {}), {} crash, {} steal, {} drop, {} skew step, {} DeployOther{})",
        config.size_name,
        config.nodes,
        actors.join(", "),
        if config.has_change { ", c reduced to its version" } else { "" },
        workload_text(config),
        config.skew,
        number_or_none_text(config.window),
        number_or_none_text(config.message_bound),
        config.max_time,
        match config.tick_to {
            _ if !config.reads_clocks() => "no step reads time: one Tick past it, in liveness checks only".to_string(),
            TickTo::AsWritten => format!("{} and on while a pending message waits on a clock, as 2.1", model.last_tick_time(&model.initial_states()[0])),
            TickTo::FirstBoundOnly => format!("{}, the first bound of 2.1 alone", model.last_tick_time(&model.initial_states()[0])),
        },
        config.max_crashes,
        config.max_steals,
        config.max_drops,
        config.max_skews,
        config.max_deploys,
        if config.snapshots { "; snapshots and compaction of the receivers" } else { "" }
    )
}

pub fn design_text(config: &Config) -> String {
    let choices = &config.choices;
    let mut second_values = vec![];
    if !choices.msg_send.is_v2() {
        second_values.push(format!("{}={:?}", MsgSend::NAME, choices.msg_send));
    }
    if !choices.msg_order.is_v2() {
        second_values.push(format!("{}={:?}", MsgOrder::NAME, choices.msg_order));
    }
    if !choices.dedup_memory.is_v2() {
        second_values.push(format!("{}={:?}", DedupMemory::NAME, choices.dedup_memory));
    }
    if !choices.rejection.is_v2() {
        second_values.push(format!("{}={:?}", Rejection::NAME, choices.rejection));
    }
    if !choices.msg_refusal.is_v2() {
        second_values.push(format!("{}={:?}", MsgRefusal::NAME, choices.msg_refusal));
    }
    if !choices.change_takes_effect.is_v2() {
        second_values.push(format!("{}={:?}", ChangeTakesEffect::NAME, choices.change_takes_effect));
    }
    if !choices.takeover.is_v2() {
        second_values.push(format!("{}={:?}", Takeover::NAME, choices.takeover));
    }
    let fence_or_design = if config.holder_rechecks_before_reply() {
        format!("{}={:?} and NEW_OWNER_SNAPSHOT=BeforeFirstReply, the host's way; LOG_DESIGN does not apply; {}={:?}", Fence::NAME, choices.fence, ReplyCheck::NAME, choices.reply_check)
    } else {
        format!("LOG_DESIGN={:?}", choices.log_design)
    };
    format!(
        "{fence_or_design}; other second values: {}; a repeat's answer {:?}",
        if second_values.is_empty() { "none".into() } else { second_values.join(", ") },
        choices.repeat_answer
    )
}

pub fn cuts_text(config: &Config) -> String {
    let mut cuts = vec!["stage sends its Append itself, with no Flush (MAX_BATCH 1)".to_string()];
    if config.start_held {
        cuts.push("n1 starts as Holder of every actor".into());
    }
    if config.witness_ghost_in_identity {
        cuts.push("witness ghost kept in state identity".into());
    } else if config.real_epochs_in_identity {
        cuts.push("actual epoch counts kept in state identity".into());
    }
    if config.check != CheckKind::Safety {
        cuts.push("from now > MAX_TIME, Snapshot and Compact are off".into());
    }
    format!("cuts: {}; reductions R1 to R19 (RESULTS.md)", cuts.join("; "))
}

// ------------------------------------------------------------ output

fn state_text(model: &MessagesModel, state: &KernelState) -> String {
    let mut text = format!("  now {}  ver {}  ver2 {}\n", state.now, state.control_version, state.other_app_version);
    for &actor in &model.actors {
        let store = state.store(actor);
        let records: Vec<String> = store
            .history()
            .iter()
            .enumerate()
            .map(|(position, record)| format!("{position}:{:?}/{:?} at {} cp {}", record.operation, record.key, record.at, record.control_position))
            .collect();
        let areas: Vec<String> = store.areas.iter().map(|area| format!("e{}:{}", area.epoch, area.records.len())).collect();
        text += &format!(
            "  {:?}: epoch {} (raw {}) owner {:?} snap {} base {} areas [{}] history [{}]\n",
            actor,
            store.epoch,
            state.witness.real_epochs[actor as usize],
            store.owner,
            store.snapshot_position,
            store.base,
            areas.join(" "),
            records.join(", ")
        );
    }
    for (node_index, node) in state.nodes.iter().enumerate() {
        let actors: Vec<String> = model
            .actors
            .iter()
            .map(|&actor| {
                let local = node.actors[actor as usize];
                format!(
                    "{actor:?} {:?} e{} view e{}:{}..{} inflight {:?}",
                    local.role,
                    local.epoch,
                    local.view.area_epoch,
                    local.snapshot_position,
                    local.view.length,
                    local.in_flight.map(|part| (part.position, part.record.operation))
                )
            })
            .collect();
        text += &format!(
            "  n{node_index}: {} off {} adopted {} | {}\n",
            if node.up { "up" } else { "DOWN" },
            node.clock_offset,
            node.adopted_version,
            actors.join(" | ")
        );
    }
    text += &format!("  wire {:?}\n", state.wire);
    text
}

fn print_trace(model: &MessagesModel, steps: &[Step], last: &KernelState) {
    for (i, step) in steps.iter().enumerate() {
        println!("    {:>3}. {step:?}", i + 1);
    }
    print!("{}", state_text(model, last));
}

fn utc_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if mth <= 2 { 1 } else { 0 };
    format!("{y:04}-{mth:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Appends one line to the file named by env SM_LOG.
pub fn log_run(report: &RunReport) {
    let command = std::env::var("SM_CMD").unwrap_or_else(|_| std::env::args().collect::<Vec<_>>().join(" "));
    let results = report.results.iter().map(|(name, result)| format!("{name}={result}")).collect::<Vec<_>>().join(" ");
    let line = format!("{} | {} | {} | states {} | {:.1} s | {}\n", utc_now(), command, results, report.states, report.seconds, report.label);
    if let Ok(path) = std::env::var("SM_LOG")
        && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// The label word and text for one property (section 6). A needed witness that cannot occur
/// at the size, or was not reached, leaves the property vacuous there.
fn verdict(
    model: &MessagesModel,
    fails: bool,
    needs: &[(&str, fn(&MessagesModel) -> bool)],
    reached: &dyn Fn(&str) -> bool,
    how: &str,
    assumes_clocks: bool,
    incomplete: bool,
) -> (String, String) {
    if fails {
        return ("FAILS".into(), format!("FAILS at {}", model.config.size_name));
    }
    if incomplete {
        return ("incomplete".into(), "incomplete: the search stopped before it covered the size".into());
    }
    let missing: Vec<String> = needs
        .iter()
        .filter(|(witness, needed_here)| needed_here(model) && !reached(witness))
        .map(|(witness, _)| {
            if properties::witness_can_occur(model, witness) {
                format!("{witness} not reached")
            } else {
                format!("{witness} cannot occur at this size")
            }
        })
        .collect();
    if !missing.is_empty() {
        return ("vacuous".into(), format!("vacuous at {} ({})", model.config.size_name, missing.join(", ")));
    }
    (
        if assumes_clocks { "checked(assumes-SKEW)" } else { "checked" }.into(),
        format!("checked to messages {}{how}{}", model.config.size_name, if assumes_clocks { ", assumes every clock within SKEW" } else { "" }),
    )
}

fn reached_word(reached: bool) -> String {
    if reached { "reached".into() } else { "not-reached".into() }
}

fn print_witness(witness: &properties::Witness, reached: bool) {
    println!(
        "  {:<7} {:<12} {}{}",
        witness.id,
        if reached { "reached" } else { "NOT REACHED" },
        if witness.informational { "(informational) " } else { "" },
        witness.text
    );
}

const L4_WITNESS_TEXT: &str = "a run with a crash or a steal that ends with every message's outcome journaled";

fn print_l4_witness(reached: bool) {
    println!("  W-L4    {:<12} {L4_WITNESS_TEXT}", if reached { "reached" } else { "NOT REACHED" });
}

// ------------------------------------------------------------ the exhaustive search

pub fn run_exhaustive_search(model: MessagesModel, options: &RunOptions) -> RunReport {
    let started = Instant::now();
    let checked_properties = model.properties();
    let config = model.config.clone();
    let depth_first = options.mode == "dfs";
    let mut builder = model.checker().threads(options.threads).timeout(Duration::from_secs(options.time_limit));
    if let Some(depth) = options.depth {
        builder = builder.target_max_depth(depth);
    }
    if options.symmetry {
        builder = builder.symmetry_fn(representative);
    }
    let checker: Box<dyn Checker<MessagesModel>> = if depth_first { Box::new(builder.spawn_dfs()) } else { Box::new(builder.spawn_bfs()) };
    let mut last_progress = 0;
    while !checker.is_done() {
        std::thread::sleep(Duration::from_millis(200));
        let elapsed = started.elapsed().as_secs();
        if elapsed >= last_progress + 60 {
            last_progress = elapsed;
            eprintln!("  .. {elapsed} s: {} unique states", checker.unique_state_count());
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    let timed_out = seconds + 1.0 >= options.time_limit as f64;
    let mut search = format!("{}{}", if depth_first { "DFS" } else { "BFS" }, if options.symmetry { " with symmetry reduction over nodes" } else { "" });
    if let Some(depth) = options.depth {
        search += &format!(", depth-bounded: every run of at most {} steps", depth.saturating_sub(2));
    } else if !timed_out {
        search += ", exhaustive";
    }
    if timed_out {
        search += &format!(", STOPPED at the {} s limit", options.time_limit);
    }
    println!(
        "states: {} unique, {} generated, max depth {}; {:.1} s; threads {}; {}",
        checker.unique_state_count(),
        checker.state_count(),
        checker.max_depth(),
        seconds,
        options.threads,
        search
    );
    let model = MessagesModel::new(config.clone());
    let reached = |witness: &str| {
        checker.discovery(checked_properties.iter().find(|property| property.name == witness).map(|property| property.name).unwrap_or("?")).is_some()
    };
    let incomplete = timed_out || options.depth.is_some();
    let how = format!(" ({search}), {}", design_text(&config));
    let mut results = vec![];
    if config.check == CheckKind::Safety {
        println!("properties:");
        for property in SAFETY_PROPERTIES.iter().filter(|property| (property.applies)(&model)) {
            let found = checker.discovery(property.id);
            let (word, text) = verdict(&model, found.is_some(), property.needs, &reached, &how, (property.assumes_clocks_within_skew)(&model), incomplete);
            println!("  {:<30} {text}", property.id);
            if let Some(path) = found {
                let last = path.last_state().clone();
                print_trace(&model, &path.into_actions(), &last);
            }
            results.push((property.id.split(' ').next().unwrap().to_string(), word));
        }
        println!("witnesses:");
        for witness in WITNESSES.iter().filter(|witness| (witness.can_occur)(&model)) {
            let was_reached = reached(witness.id);
            print_witness(witness, was_reached);
            results.push((witness.id.to_string(), reached_word(was_reached)));
            if options.show.as_deref() == Some(witness.id)
                && let Some(path) = checker.discovery(witness.id)
            {
                let last = path.last_state().clone();
                print_trace(&model, &path.into_actions(), &last);
            }
        }
    } else {
        let found = checker.discovery("L-4 MessageEnds");
        let how = format!("{how}, {}", if config.check == CheckKind::Fair { "under A-1, A-2, A-3" } else { "checked as quiescence" });
        let (word, text) = verdict(&model, found.is_some(), &[], &reached, &how, false, incomplete);
        let witness_reached = reached("W-L4");
        let (word, text) = if !found.is_some() && !incomplete && !witness_reached {
            ("vacuous".to_string(), format!("vacuous at {} (W-L4 not reached)", config.size_name))
        } else {
            (word, text)
        };
        println!("  L-4 MessageEnds  {text}");
        if let Some(path) = found {
            let last = path.last_state().clone();
            print_trace(&model, &path.into_actions(), &last);
        }
        print_l4_witness(witness_reached);
        results.push(("L-4".into(), word));
        results.push(("W-L4".into(), reached_word(witness_reached)));
    }
    let head = if incomplete { "incomplete at" } else { "checked to" };
    let label = format!("{head} {} ({search}), {}; {}", size_text(&model), design_text(&config), cuts_text(&config));
    RunReport { results, states: format!("{} unique", checker.unique_state_count()), seconds, label }
}

// ------------------------------------------------------------ the fair-cycle search

pub fn run_fair_cycle_search(model: MessagesModel) -> RunReport {
    let started = Instant::now();
    let graph = fairness::build_state_graph(&model);
    println!("graph: {} states, {} transitions; built in {:.1} s (one thread)", graph.state_count(), graph.transitions, started.elapsed().as_secs_f64());
    let witness_reached = graph.witness_reached();
    let (word, text) = match graph.find_fair_run_that_never_ends(&model) {
        None if !witness_reached => ("vacuous".to_string(), format!("vacuous at {} (W-L4 not reached)", model.config.size_name)),
        None => (
            "checked".to_string(),
            format!(
                "checked to messages {} (exhaustive fair-cycle search), {}, under A-1, A-2, A-3; goal false in {} states",
                model.config.size_name,
                design_text(&model.config),
                graph.states_where_goal_is_false()
            ),
        ),
        Some(failure) => {
            println!("  L-4 MessageEnds  FAILS (fair set of {} states); path to a state of it where the goal is false:", failure.fair_set_size);
            print_trace(&model, &failure.path, &failure.goal_false_state);
            println!("    its steps that stay in the fair set (none: the run stutters there): {:?}", failure.steps_inside);
            ("FAILS".to_string(), format!("FAILS at {}", model.config.size_name))
        }
    };
    println!("  L-4 MessageEnds  {text}");
    print_l4_witness(witness_reached);
    let seconds = started.elapsed().as_secs_f64();
    let label = format!("checked to {} (exhaustive fair-cycle search, under A-1, A-2, A-3), {}; {}", size_text(&model), design_text(&model.config), cuts_text(&model.config));
    let results = vec![("L-4".into(), word), ("W-L4".into(), reached_word(witness_reached))];
    RunReport { results, states: format!("{} (graph)", graph.state_count()), seconds, label }
}

// ------------------------------------------------------------ random walks

/// A small deterministic generator (splitmix64), so a run is repeatable from its seed.
struct RandomNumbers(u64);
impl RandomNumbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }
}

#[derive(Default)]
struct WalkTally {
    walks: u64,
    states_visited: u64,
    walks_ended: u64,
    failures: std::collections::BTreeMap<String, (Vec<Step>, KernelState)>,
    reached: std::collections::BTreeSet<String>,
}

/// Random simulation: walks from a random initial state, each step chosen uniformly among
/// the enabled transitions, to a state with no step or to the depth bound. Safety
/// properties and witnesses are checked at every state; under --check=quiescence, L-4 is
/// checked where a walk ends with no step enabled.
pub fn run_random_walks(model: MessagesModel, options: &RunOptions) -> RunReport {
    let started = Instant::now();
    let depth = options.depth.unwrap_or(300);
    let model = std::sync::Arc::new(model);
    let walks_per_thread = options.walks.div_ceil(options.threads as u64);
    let deadline = started + Duration::from_secs(options.time_limit);
    let handles: Vec<_> = (0..options.threads)
        .map(|thread| {
            let model = model.clone();
            let seed = options.seed.wrapping_add(thread as u64 * 0x1000_0000);
            std::thread::spawn(move || {
                let mut tally = WalkTally::default();
                let mut random = RandomNumbers(seed);
                let initial_states = model.initial_states();
                let properties: Vec<&properties::SafetyProperty> = SAFETY_PROPERTIES.iter().filter(|property| (property.applies)(&model)).collect();
                let witnesses: Vec<&properties::Witness> = WITNESSES.iter().filter(|witness| (witness.can_occur)(&model)).collect();
                let mut candidates = Vec::new();
                for _ in 0..walks_per_thread {
                    if Instant::now() > deadline {
                        break;
                    }
                    tally.walks += 1;
                    let mut state = initial_states[random.below(initial_states.len())].clone();
                    let mut path: Vec<Step> = vec![];
                    for _ in 0..depth {
                        tally.states_visited += 1;
                        if model.config.check == CheckKind::Safety {
                            for property in &properties {
                                if !tally.failures.contains_key(property.id) && !(property.holds)(&model, &state) {
                                    tally.failures.insert(property.id.to_string(), (path.clone(), state.clone()));
                                }
                            }
                            for witness in &witnesses {
                                if !tally.reached.contains(witness.id) && (witness.reached)(&model, &state) {
                                    tally.reached.insert(witness.id.to_string());
                                }
                            }
                        }
                        candidates.clear();
                        model.candidate_steps(&state, &mut candidates);
                        let mut transitions: Vec<(Step, KernelState)> =
                            candidates.drain(..).filter_map(|step| model.next_state(&state, step).map(|next| (step, next))).collect();
                        if transitions.is_empty() {
                            tally.walks_ended += 1;
                            if model.config.check != CheckKind::Safety {
                                if !properties::every_committed_message_has_an_outcome(&model, &state) && !tally.failures.contains_key("L-4") {
                                    tally.failures.insert("L-4".into(), (path.clone(), state.clone()));
                                }
                                if properties::every_message_ended_after_a_crash_or_steal(&model, &state) {
                                    tally.reached.insert("W-L4".into());
                                }
                            }
                            break;
                        }
                        let (step, next) = transitions.swap_remove(random.below(transitions.len()));
                        path.push(step);
                        state = next;
                    }
                }
                tally
            })
        })
        .collect();
    let mut all = WalkTally::default();
    for handle in handles {
        let tally = handle.join().expect("simulation thread");
        all.states_visited += tally.states_visited;
        all.walks_ended += tally.walks_ended;
        all.walks += tally.walks;
        for (id, failure) in tally.failures {
            all.failures.entry(id).or_insert(failure);
        }
        all.reached.extend(tally.reached);
    }
    let seconds = started.elapsed().as_secs_f64();
    let model = std::sync::Arc::try_unwrap(model).ok().expect("one owner");
    let config = model.config.clone();
    println!(
        "simulation: {} runs, {} states visited, {} runs ended with no step enabled; depth bound {depth}; {:.1} s; threads {}; seed {}",
        all.walks, all.states_visited, all.walks_ended, seconds, options.threads, options.seed
    );
    let how = format!(" (random simulation: {} walks of up to {depth} steps, seed {}), {}", all.walks, options.seed, design_text(&config));
    let reached = |witness: &str| all.reached.contains(witness);
    let mut results = vec![];
    if config.check == CheckKind::Safety {
        println!("properties:");
        for property in SAFETY_PROPERTIES.iter().filter(|property| (property.applies)(&model)) {
            let failure = all.failures.get(property.id);
            let (word, text) = verdict(&model, failure.is_some(), property.needs, &reached, &how, (property.assumes_clocks_within_skew)(&model), false);
            println!("  {:<30} {text}", property.id);
            if let Some((path, last)) = failure {
                print_trace(&model, path, last);
            }
            results.push((property.id.split(' ').next().unwrap().to_string(), word));
        }
        println!("witnesses:");
        for witness in WITNESSES.iter().filter(|witness| (witness.can_occur)(&model)) {
            let was_reached = reached(witness.id);
            print_witness(witness, was_reached);
            results.push((witness.id.to_string(), reached_word(was_reached)));
        }
    } else {
        let failure = all.failures.get("L-4");
        let how = format!("{how}, checked as quiescence where a walk ends");
        let (word, text) = verdict(&model, failure.is_some(), &[], &reached, &how, false, false);
        let witness_reached = reached("W-L4");
        let (word, text) =
            if failure.is_none() && !witness_reached { ("vacuous".into(), format!("vacuous at {} (W-L4 not reached)", config.size_name)) } else { (word, text) };
        println!("  L-4 MessageEnds  {text}");
        if let Some((path, last)) = failure {
            print_trace(&model, path, last);
        }
        print_l4_witness(witness_reached);
        results.push(("L-4".into(), word));
        results.push(("W-L4".into(), reached_word(witness_reached)));
    }
    let label = format!("checked to {}{how}; {}", size_text(&model), cuts_text(&config));
    RunReport { results, states: format!("{} visited in {} walks", all.states_visited, all.walks), seconds, label }
}

// ------------------------------------------------------------ the shortest-trace search

/// --mode=shortest --show=<id>: a breadth-first search on one thread that stops at the first
/// state where property <id> fails (L-4: a state with no enabled step and a pending message)
/// or witness <id> holds, and prints the path to it: a shortest such run of the model.
pub fn run_shortest_trace_search(model: MessagesModel, options: &RunOptions) -> RunReport {
    use std::collections::{HashMap, VecDeque};
    use std::hash::{DefaultHasher, Hash, Hasher};
    let started = Instant::now();
    let id = options.show.clone().unwrap_or_default();
    let is_target: Box<dyn Fn(&MessagesModel, &KernelState) -> bool> = if id == "L-4" {
        Box::new(|model: &MessagesModel, state: &KernelState| model.no_step_enabled(state) && !properties::every_committed_message_has_an_outcome(model, state))
    } else if let Some(property) = SAFETY_PROPERTIES.iter().find(|property| property.id.split(' ').next() == Some(id.as_str())) {
        Box::new(move |model: &MessagesModel, state: &KernelState| !(property.holds)(model, state))
    } else if let Some(witness) = WITNESSES.iter().find(|witness| witness.id == id) {
        Box::new(move |model: &MessagesModel, state: &KernelState| (witness.reached)(model, state))
    } else {
        eprintln!("--mode=shortest needs --show=<a property or witness id>");
        std::process::exit(2)
    };
    let fingerprint = |state: &KernelState| {
        let mut hasher = DefaultHasher::new();
        state.hash(&mut hasher);
        hasher.finish()
    };
    let initial_states = model.initial_states();
    let mut discovered_from: HashMap<u64, (u64, u32)> = HashMap::new(); // state -> (parent, index of the step in candidate_steps)
    let mut queue: VecDeque<(KernelState, u32)> = VecDeque::new();
    for (i, state) in initial_states.iter().enumerate() {
        if discovered_from.insert(fingerprint(state), (u64::MAX, i as u32)).is_none() {
            queue.push_back((state.clone(), 0));
        }
    }
    let (mut found, mut candidates) = (None, Vec::new());
    let deadline = started + Duration::from_secs(options.time_limit);
    while let Some((state, depth)) = queue.pop_front() {
        if is_target(&model, &state) {
            found = Some(state);
            break;
        }
        if options.depth.is_some_and(|bound| depth as usize >= bound) || Instant::now() > deadline {
            continue;
        }
        model.candidate_steps(&state, &mut candidates);
        let parent = fingerprint(&state);
        for (step_index, step) in candidates.drain(..).enumerate() {
            if let Some(next) = model.next_state(&state, step) {
                if let std::collections::hash_map::Entry::Vacant(entry) = discovered_from.entry(fingerprint(&next)) {
                    entry.insert((parent, step_index as u32));
                    queue.push_back((next, depth + 1));
                }
            }
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    let states = discovered_from.len();
    let goal_word = if id.starts_with("W-") { "holds" } else { "fails" };
    let mut results = vec![];
    match found {
        Some(last) => {
            let mut step_indexes = vec![];
            let mut current = fingerprint(&last);
            loop {
                let (parent, step_index) = discovered_from[&current];
                step_indexes.push(step_index);
                if parent == u64::MAX {
                    break;
                }
                current = parent;
            }
            step_indexes.reverse();
            let mut replayed = initial_states[step_indexes[0] as usize].clone();
            let mut path = vec![];
            for &step_index in &step_indexes[1..] {
                model.candidate_steps(&replayed, &mut candidates);
                let step = candidates[step_index as usize];
                candidates.clear();
                replayed = model.next_state(&replayed, step).expect("replay");
                path.push(step);
            }
            println!("shortest: {} steps to the first state where {id} {goal_word}; {states} states, {seconds:.1} s, one thread", path.len());
            print_trace(&model, &path, &replayed);
            results.push((id.clone(), format!("{}-in-{}-steps", if id.starts_with("W-") { "reached" } else { "FAILS" }, path.len())));
        }
        None => {
            println!("shortest: no state where {id} {goal_word} within the search; {states} states, {seconds:.1} s");
            results.push((id.clone(), "none-found".into()));
        }
    }
    let label = format!("shortest-trace search (BFS, one thread) at {}, {}; {}", size_text(&model), design_text(&model.config), cuts_text(&model.config));
    RunReport { results, states: format!("{states} unique"), seconds, label }
}
