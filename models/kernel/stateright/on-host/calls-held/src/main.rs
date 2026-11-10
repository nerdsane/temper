//! calls-held-model batch --list=<file>     (one run slot for several short checks)
//! calls-held-model check [--size=<name>] [--set NAME=Value ...] [--mode=bfs|dfs|sim|shortest] [--stop=ID] [--sym]
//!     [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair|all]
//!
//! Prints each property's result, the states explored, each witness reached or not, and
//! the label (protocol section 6), and appends one line to the file named by SM_LOG.

mod calling_module;
mod fairness;
mod model;
mod properties;
mod search_machinery;

use calling_module::MOST_CALLS;
use model::*;
use stateright::{Checker, Model};
use std::io::Write;
use std::time::{Duration, Instant};

const DEST_WITH_STATUS_QUERY: Destination = Destination { name: "d", honours_keys: true, has_status_query: true, at_most_once: false };
const DEST_KEYS_ONLY: Destination = Destination { name: "d", honours_keys: true, has_status_query: false, at_most_once: false };
const DEST_AT_MOST_ONCE: Destination = Destination { name: "d1", honours_keys: false, has_status_query: false, at_most_once: true };
const DEST_QUERY_AND_AT_MOST_ONCE: Destination = Destination { name: "d2", honours_keys: true, has_status_query: true, at_most_once: true };

/// The size a run with no --size checks: the fence at the reply, a complete search in about a minute.
const DEFAULT_SIZE: &str = "reply-d";

/// The sizes, named in RESULTS.md. `slice` is protocol 4.10's CALL slice with the S2
/// constants b uses; `slice-s1` the same with S1's. `module-d` and `module-d1` are one calling
/// module's run in place of one call. `two-calls` and `run-and-call` are two effects on one
/// record, at one try each: `two-calls` with a crash and a steal, `run-and-call` with a steal,
/// and no drop or lapse. Every size named `reply-<size>` is <size> with the fence at the reply,
/// leaving out `slice-`: the main case, and the set the default size belongs to. `reply-d` is
/// `slice-d` at CALL_TRIES 2, so that its complete search stays near a minute; CALL_TRIES 2 reaches
/// every witness `slice-d` reaches, since the last attempt's unknown goes to the query.
fn config_of_size(whole_name: &str) -> Result<Config, String> {
    let (name, fence) = match whole_name.strip_prefix("reply-") {
        Some("s1") => ("slice-s1", Fence::RecheckOwnerBeforeReply),
        Some("d") => ("slice-d", Fence::RecheckOwnerBeforeReply),
        Some("d1") => ("slice-d1", Fence::RecheckOwnerBeforeReply),
        Some("d2") => ("slice-d2", Fence::RecheckOwnerBeforeReply),
        Some("t2") => ("slice-t2", Fence::RecheckOwnerBeforeReply),
        Some(name) => (name, Fence::RecheckOwnerBeforeReply),
        None => (whole_name, Fence::AtAppend),
    };
    use ClientMove::{Call, Run};
    let mut config = Config {
        size: whole_name.into(),
        nodes: 2,
        destinations: vec![DEST_WITH_STATUS_QUERY, DEST_AT_MOST_ONCE, DEST_QUERY_AND_AT_MOST_ONCE],
        workload: vec![Call(0), Call(1)],
        call_tries: 3,
        max_crashes: 1,
        max_steals: 1,
        max_fences: 0,
        max_drops: 1,
        max_lapses: 1,
        max_hangs: 0,
        start_empty: false,
        outside_call: OutsideCall::default(),
        call_unknown: CallUnknown::default(),
        takeover: Takeover::default(),
        fence,
        log_design: LogDesign::default(),
        check: CheckKind::Safety,
    };
    let three_calls = vec![Call(0), Call(0), Call(1)];
    match name {
        "slice" => {}
        "slice-s1" => (config.destinations, config.workload, config.call_tries) = (vec![DEST_KEYS_ONLY], vec![Call(0)], 2),
        "slice-d" => config.workload = vec![Call(0)],
        "slice-d1" => config.workload = vec![Call(1)],
        "slice-d2" => config.workload = vec![Call(2)],
        "slice-t2" => config.call_tries = 2,
        "n3-d" => (config.nodes, config.workload) = (3, vec![Call(0)]),
        "n3-d1" => (config.nodes, config.workload) = (3, vec![Call(1)]),
        "e4-d" => (config.nodes, config.workload, config.max_crashes, config.max_drops) = (3, vec![Call(0)], 2, 2),
        "e4-d1" => (config.nodes, config.workload, config.max_crashes, config.max_drops) = (3, vec![Call(1)], 2, 2),
        "e4-s1" => (config.destinations, config.workload, config.call_tries, config.max_crashes) = (vec![DEST_KEYS_ONLY], vec![Call(0)], 2, 2),
        "e4-n2" => (config.workload, config.max_crashes, config.max_lapses) = (vec![Call(0)], 2, 0),
        "e3" => config.workload = three_calls,
        "target" => (config.nodes, config.workload, config.max_crashes, config.max_drops) = (3, three_calls, 2, 2),
        "module-d" => (config.workload, config.call_tries) = (vec![Run(0)], 1),
        "module-d1" => (config.workload, config.call_tries) = (vec![Run(1)], 1),
        "two-calls" => (config.call_tries, config.max_drops, config.max_lapses) = (1, 0, 0),
        "run-and-call" => (config.workload, config.call_tries, config.max_crashes, config.max_drops, config.max_lapses) = (vec![Run(0), Call(1)], 1, 0, 0, 0),
        // calls-held (K-4): reply-d's call with a drop and a steal, as the second plant round ran
        // QueryTimeout's removal, and a status query that may stop answering for good.
        "d-hang" => (config.workload, config.call_tries, config.max_crashes, config.max_lapses, config.max_hangs) = (vec![Call(0)], 2, 0, 0, 1),
        _ => return Err(format!("unknown size {whole_name}")),
    }
    if whole_name == "reply-d" { config.call_tries = 2 }
    Ok(config)
}

/// One `--set NAME=Value`.
fn apply_set_option(config: &mut Config, name_and_value: &str) -> Result<(), String> {
    let (name, value) = name_and_value.split_once('=').ok_or(format!("--set {name_and_value}: NAME=Value"))?;
    let number = || value.parse::<u8>().map_err(|_| format!("{name}: {value} is not a number"));
    let unknown_value = || format!("{name}: unknown value {value}");
    match name {
        "OUTSIDE_CALL" => config.outside_call = match value { "KernelAfterConfirm" => OutsideCall::KernelAfterConfirm, "FromHandlerCode" => OutsideCall::FromHandlerCode, _ => return Err(unknown_value()) },
        "CALL_UNKNOWN" => config.call_unknown = match value { "StaysUnknown" => CallUnknown::StaysUnknown, "FailureAtTimeout" => CallUnknown::FailureAtTimeout, _ => return Err(unknown_value()) },
        "TAKEOVER" => config.takeover = match value { "WhenOwnerLost" => Takeover::WhenOwnerLost, "WhenNextNeeded" => Takeover::WhenNextNeeded, _ => return Err(unknown_value()) },
        "FENCE" => config.fence = match value { "AtAppend" => Fence::AtAppend, "RecheckOwnerBeforeReply" => Fence::RecheckOwnerBeforeReply, _ => return Err(unknown_value()) },
        "LOG_DESIGN" => config.log_design = match value { "PerNodeLogSealed" => LogDesign::PerNodeLogSealed, "ZoneFollowers" => LogDesign::ZoneFollowers, "Raft" => LogDesign::Raft, _ => return Err(unknown_value()) },
        "NODES" => config.nodes = number()?,
        "CALL_TRIES" => config.call_tries = number()?,
        "MAX_CRASHES" => config.max_crashes = number()?,
        "MAX_STEALS" => config.max_steals = number()?,
        "MAX_FENCES" => config.max_fences = number()?,
        "MAX_DROPS" => config.max_drops = number()?,
        "MAX_LAPSES" => config.max_lapses = number()?,
        "MAX_HANGS" => config.max_hangs = number()?,
        "START" => config.start_empty = match value { "Empty" => true, "Holder" => false, _ => return Err(unknown_value()) },
        "CALLS" => {
            let destination_named = |wanted: &str| config.destinations.iter().position(|destination| destination.name == wanted).map(|index| index as u8).ok_or(unknown_value());
            config.workload = value.split(',')
                .map(|wanted| match wanted.strip_prefix("run:") {
                    Some(destination) => destination_named(destination).map(ClientMove::Run),
                    None => destination_named(wanted).map(ClientMove::Call),
                })
                .collect::<Result<_, _>>()?
        }
        _ => return Err(format!("unknown name {name}")),
    }
    config.size = format!("{} + {name_and_value}", config.size);
    Ok(())
}

/// The size, as the label names it.
fn size_text(config: &Config) -> String {
    let destinations: Vec<String> = config.destinations.iter().map(|destination| {
        let mut declared = vec![];
        if destination.honours_keys { declared.push("honours keys") }
        if destination.has_status_query { declared.push("has a status query") }
        if destination.at_most_once { declared.push("at most once") }
        format!("{}: {}", destination.name, if declared.is_empty() { "declares nothing".into() } else { declared.join(", ") })
    }).collect();
    let mut keys = vec!["k0 Create(B)".to_string()];
    keys.extend(config.workload.iter().enumerate().map(|(index, client_move)| match *client_move {
        ClientMove::Call(destination) => format!("k{} Call(B, {})", index + 1, config.destinations[destination as usize].name),
        ClientMove::Run(destination) => format!("k{} Run(B, paging module on {}, most calls {MOST_CALLS})", index + 1, config.destinations[destination as usize].name),
        ClientMove::Create => format!("k{} Create(B)", index + 1),
    }));
    let at_append = config.fence == Fence::AtAppend;
    let fences = if at_append && config.log_design == LogDesign::PerNodeLogSealed { format!(", MAX_FENCES {}", config.max_fences) } else { String::new() };
    let start = if config.start_empty { "start at 3.9 with k0 a request" } else { "start with n0 Holder of b at epoch 1, loaded and leased, k0 committed" };
    let reply_cuts = if at_append { "" } else { "; the Snap one store call with its listing; one record per holder until its Recheck" };
    format!(
        "the CALL slice (b and DESTS), size {} (NODES {}, DESTS {{{}}}, KEYS {{{}}}, CALL_TRIES {}, MAX_CRASHES {}, MAX_STEALS {}{fences}, MAX_DROPS {}, MAX_LAPSES {}, MAX_HANGS {}, WINDOW none, no clock read but the lease; cuts: {start}; MAX_BATCH 1 with stage sending its own Append{reply_cuts})",
        config.size, config.nodes, destinations.join("; "), keys.join(", "), config.call_tries, config.max_crashes, config.max_steals, config.max_drops, config.max_lapses, config.max_hangs,
    )
}

/// The design and the switched choices, as the label names them.
fn design_text(config: &Config) -> String {
    let mut switched = vec![];
    if config.outside_call != OutsideCall::default() { switched.push(format!("OUTSIDE_CALL={:?}", config.outside_call)) }
    if config.call_unknown != CallUnknown::default() { switched.push(format!("CALL_UNKNOWN={:?}", config.call_unknown)) }
    if config.takeover != Takeover::default() { switched.push(format!("TAKEOVER={:?}", config.takeover)) }
    let store = match config.fence {
        Fence::AtAppend => format!("FENCE=AtAppend, LOG_DESIGN={:?}", config.log_design),
        Fence::RecheckOwnerBeforeReply => "FENCE=RecheckOwnerBeforeReply, NEW_OWNER_SNAPSHOT=BeforeFirstReply, no LOG_DESIGN".to_string(),
    };
    format!("{store}, {}", if switched.is_empty() { "v2's design".into() } else { format!("switched: {}", switched.join(", ")) })
}

fn switched_choices(config: &Config) -> String {
    let design = design_text(config);
    design.split_once("switched: ").map_or("none".into(), |parts| parts.1.to_string())
}

fn describe_state(state: &KernelState) -> String {
    let mut text = format!("  store: epoch {} owner {:?} highest Snap {}  log [", state.epoch, state.owner, state.highest_snap_epoch);
    for (position, record) in state.log.iter().enumerate() {
        text += &format!("{}{position}:{:?}@e{} by n{}", if position > 0 { ", " } else { "" }, record.op, record.epoch, record.by);
    }
    text += "]\n";
    for (index, node) in state.nodes.iter().enumerate() {
        text += &format!(
            "  n{index}: {:?} epoch {} view {} inflight {:?} leased {} began {:?} called {:?} queried {:?}\n",
            node.role, node.epoch, node.view_length, node.inflight.map(|(position, record)| (position, record.op, record.epoch)), node.leased, node.began, node.called, node.queried
        );
    }
    text += &format!("  wire {:?}\n  done {:?}  receipts {:?}  failed property bits {:#b}\n", state.wire, state.done, state.ghost.receipts, state.ghost.failed_properties);
    text
}

fn print_trace(actions: &[Action], last_state: &KernelState) {
    for (index, action) in actions.iter().enumerate() {
        println!("    {:>3}. {action:?}", index + 1);
    }
    print!("{}", describe_state(last_state));
}

/// The time now, as text. Civil-from-days date arithmetic, so the binary needs no date library.
fn utc_now() -> String {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, seconds_today) = (seconds.div_euclid(86400), seconds.rem_euclid(86400));
    let days_from_era_zero = days + 719468;
    let era = days_from_era_zero.div_euclid(146097);
    let day_of_era = days_from_era_zero - era * 146097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = year_of_era + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", seconds_today / 3600, seconds_today % 3600 / 60, seconds_today % 60)
}

/// The search options on the command line.
struct SearchOptions {
    mode: String,
    rename_nodes: bool,
    depth: Option<usize>,
    runs: u64,
    seed: u64,
    threads: usize,
    time: u64,
    stop: String,
}

/// What a run found.
struct RunOutcome {
    results: Vec<(String, String)>,
    states: String,
    seconds: f64,
    label: String,
}

/// A property's id without its name: "E-1 CallAfterConfirm" is "E-1".
fn short_id(id: &str) -> String { id.split_whitespace().next().unwrap_or(id).to_string() }

/// Prints and collects each property's verdict and each witness, given how each was found.
fn report(
    model: &CallsModel,
    how: &str,
    failure_of: &dyn Fn(&str) -> Option<(Vec<Action>, KernelState)>,
    witness_reached: &dyn Fn(&str) -> bool,
    incomplete: bool,
) -> Vec<(String, String)> {
    let checked = properties::checked_in_this_run(model);
    let mut results = vec![];
    println!("properties:");
    for property in &checked {
        let verdict = if let Some((path, last_state)) = failure_of(property.id) {
            println!("  {:<34} FAILS at {}", property.id, model.config.size);
            print_trace(&path, &last_state);
            "FAILS".to_string()
        } else if incomplete {
            println!("  {:<34} incomplete: no failure found before the search stopped", property.id);
            "incomplete".into()
        } else if let Some(witness) = property.witnesses.iter().find(|witness| !witness_reached(witness)) {
            println!("  {:<34} vacuous at {} (witness {witness} not reached)", property.id, model.config.size);
            "vacuous".into()
        } else {
            println!("  {:<34} {}{how}", property.id, if property.witnesses.is_empty() { "holds (no witness in protocol section 6): checked to " } else { "checked to " });
            "checked".into()
        };
        results.push((short_id(property.id), verdict));
    }
    println!("witnesses:");
    for witness in properties::witnesses_reported(model, &checked) {
        let reached = witness_reached(witness.id);
        println!("  {:<13} {:<12} {}", witness.id, if reached { "reached" } else { "NOT REACHED" }, witness.text);
        results.push((witness.id.into(), if reached { "reached".into() } else { "not-reached".into() }));
    }
    results
}

/// The run's label (section 6): "checked to" only when every property was checked; otherwise
/// each property carries its own result and label, as printed and logged.
fn run_label(results: &[(String, String)], how: &str, incomplete: bool) -> String {
    let all_checked = results.iter().filter(|(id, _)| !id.starts_with("W-") && !id.starts_with("Z-")).all(|(_, result)| result == "checked");
    let head = if incomplete { "incomplete at" } else if all_checked { "checked to" } else { "results per property (not all checked) at" };
    format!("{head} the calls model at {how}")
}

fn search_text(model: &CallsModel, options: &SearchOptions) -> String {
    let mut text = format!("{}{}", options.mode.to_uppercase(), if options.rename_nodes { " with symmetry reduction over nodes" } else { "" });
    if let Some(depth) = options.depth {
        text += &format!(", depth-bounded: runs of at most {} steps", depth.saturating_sub(2));
    } else {
        text += ", exhaustive";
    }
    if matches!(model.config.check, CheckKind::Quiescence | CheckKind::SafetyAndQuiescence) { text += ", liveness checked as quiescence" }
    text
}

/// A search by Stateright's own checker, breadth first or depth first.
fn run_exhaustive_search(model: CallsModel, options: &SearchOptions) -> RunOutcome {
    let started = Instant::now();
    let config = model.config.clone();
    let rename_nodes = model.rename_nodes;
    let mut builder = model.checker().threads(options.threads).timeout(Duration::from_secs(options.time));
    if let Some(depth) = options.depth {
        builder = builder.target_max_depth(depth);
    }
    let mut checker: Box<dyn Checker<CallsModel>> = if options.mode == "dfs" { Box::new(builder.spawn_dfs()) } else { Box::new(builder.spawn_bfs()) };
    let mut last_progress = 0;
    while !checker.is_done() {
        std::thread::sleep(Duration::from_millis(200));
        let elapsed = started.elapsed().as_secs();
        if elapsed >= last_progress + 30 {
            last_progress = elapsed;
            eprintln!("  .. {elapsed} s: {} unique states", checker.unique_state_count());
        }
    }
    for handle in checker.handles() {
        handle.join().expect("checker thread");
    }
    let seconds = started.elapsed().as_secs_f64();
    let timed_out = seconds + 1.0 >= options.time as f64;
    let model = CallsModel::new(config.clone(), rename_nodes);
    let mut search = search_text(&model, options);
    if timed_out {
        search += &format!(", STOPPED at the {} s limit", options.time);
    }
    println!("states: {} unique, {} generated, max depth {}; {:.1} s; threads {}; {search}", checker.unique_state_count(), checker.state_count(), checker.max_depth(), seconds, options.threads);
    let how = format!("{} ({search}), {}", size_text(&config), design_text(&config));
    let failure_of = |id: &str| {
        let static_id = properties::SAFETY_PROPERTIES.iter().chain(properties::LIVENESS_PROPERTIES).find(|property| property.id == id).map(|property| property.id).unwrap_or("?");
        checker.discovery(static_id).map(|path| {
            let last_state = path.last_state().clone();
            (path.into_actions(), last_state)
        })
    };
    let witness_reached = |id: &str| checker.discovery(properties::witness_named(id).id).is_some();
    let incomplete = timed_out || options.depth.is_some();
    let results = report(&model, &how, &failure_of, &witness_reached, incomplete);
    let label = run_label(&results, &how, incomplete);
    RunOutcome { results, states: format!("{} unique", checker.unique_state_count()), seconds, label }
}

/// A small deterministic generator (splitmix64), so a run repeats from its seed.
struct SplitMix64(u64);
impl SplitMix64 {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((mixed ^ (mixed >> 31)) % limit as u64) as usize
    }
}

/// Random simulation: walks from the initial state, each step chosen uniformly among the
/// enabled transitions, to a state with no step or to the depth bound. Safety properties
/// and witnesses are checked at every state; quiescence where a walk ends.
fn run_simulation(model: CallsModel, options: &SearchOptions) -> RunOutcome {
    use std::collections::{BTreeMap, BTreeSet};
    let started = Instant::now();
    let depth = options.depth.unwrap_or(200);
    let model = std::sync::Arc::new(model);
    let walks_per_thread = options.runs.div_ceil(options.threads as u64);
    let deadline = started + Duration::from_secs(options.time);
    type Findings = (u64, u64, BTreeMap<&'static str, (Vec<Action>, KernelState)>, BTreeSet<&'static str>);
    let handles: Vec<_> = (0..options.threads).map(|thread| {
        let model = model.clone();
        let seed = options.seed.wrapping_add(thread as u64 * 0x1000_0000);
        std::thread::spawn(move || {
            let (mut walks, mut steps, mut failures, mut reached): Findings = (0, 0, BTreeMap::new(), BTreeSet::new());
            let mut random = SplitMix64(seed);
            let checked = properties::checked_in_this_run(&model);
            let witnesses = properties::witnesses_reported(&model, &checked);
            let mut actions = Vec::new();
            for _ in 0..walks_per_thread {
                if Instant::now() > deadline {
                    break;
                }
                walks += 1;
                let mut state = model.init_states().remove(0);
                let mut path = vec![];
                let mut look_at = |state: &KernelState, path: &Vec<Action>| {
                    for property in &checked {
                        if !failures.contains_key(property.id) && !(property.holds)(&model, state) {
                            failures.insert(property.id, (path.clone(), state.clone()));
                        }
                    }
                    for witness in &witnesses {
                        if !reached.contains(witness.id) && (witness.reached_at)(&model, state) {
                            reached.insert(witness.id);
                        }
                    }
                };
                for _ in 0..depth {
                    steps += 1;
                    look_at(&state, &path);
                    actions.clear();
                    model.actions(&state, &mut actions);
                    let mut enabled: Vec<(Action, KernelState)> = actions.drain(..).filter_map(|action| model.next_state(&state, action).map(|next| (action, next))).collect();
                    if enabled.is_empty() {
                        break;
                    }
                    let (action, next) = enabled.swap_remove(random.below(enabled.len()));
                    path.push(action);
                    state = next;
                }
                look_at(&state, &path); // the walk's last state, also at the depth bound
            }
            (walks, steps, failures, reached)
        })
    }).collect();
    let (mut walks, mut steps, mut failures, mut reached): Findings = (0, 0, BTreeMap::new(), BTreeSet::new());
    for handle in handles {
        let (thread_walks, thread_steps, thread_failures, thread_reached) = handle.join().expect("simulation thread");
        walks += thread_walks;
        steps += thread_steps;
        for (id, failure) in thread_failures {
            failures.entry(id).or_insert(failure);
        }
        reached.extend(thread_reached);
    }
    let seconds = started.elapsed().as_secs_f64();
    let config = model.config.clone();
    let search = format!("random simulation: {walks} walks of at most {depth} states, seed {}{}", options.seed,
        if matches!(config.check, CheckKind::Quiescence | CheckKind::SafetyAndQuiescence) { ", liveness checked as quiescence where a walk ends" } else { "" });
    println!("simulation: {walks} walks, {steps} states visited; {seconds:.1} s; threads {}; {search}", options.threads);
    let how = format!("{} ({search}), {}", size_text(&config), design_text(&config));
    let results = report(&model, &how, &|id| failures.get(id).cloned(), &|id| reached.contains(id), false);
    let label = run_label(&results, &how, false);
    RunOutcome { results, states: format!("{steps} visited in {walks} walks"), seconds, label }
}

/// The shortest run to a state where property `--stop` fails: a breadth-first search on one
/// thread that keeps each state's parent and stops at the first such state. Stateright's own
/// search keeps the last failing state it checks, so its paths need not be shortest.
fn run_shortest_failure(model: CallsModel, options: &SearchOptions) -> RunOutcome {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let started = Instant::now();
    let checked = properties::checked_in_this_run(&model);
    let witnesses = properties::witnesses_reported(&model, &checked);
    let property = checked.iter().find(|property| property.id.starts_with(&options.stop)).copied();
    let witness = witnesses.iter().find(|witness| witness.id == options.stop).copied();
    let goal_id = property.map(|property| property.id).or(witness.map(|witness| witness.id)).expect("--stop names a property or a witness of this run");
    let goal_is_met = |state: &KernelState| match (property, witness) {
        (Some(property), _) => !(property.holds)(&model, state),
        (_, Some(witness)) => (witness.reached_at)(&model, state),
        _ => false,
    };
    let fingerprint = |state: &KernelState| {
        let mut hasher = DefaultHasher::new();
        state.hash(&mut hasher);
        hasher.finish()
    };
    let initial_state = model.init_states().remove(0);
    let mut parent: std::collections::HashMap<u64, Option<(u64, Action)>> = [(fingerprint(&initial_state), None)].into();
    let (mut queue, mut actions, mut failing_state) = (std::collections::VecDeque::from([initial_state]), Vec::new(), None);
    while let Some(state) = queue.pop_front() {
        if goal_is_met(&state) {
            failing_state = Some(state);
            break;
        }
        actions.clear();
        model.actions(&state, &mut actions);
        for &action in &actions {
            if let Some(next) = model.next_state(&state, action) {
                if let std::collections::hash_map::Entry::Vacant(entry) = parent.entry(fingerprint(&next)) {
                    entry.insert(Some((fingerprint(&state), action)));
                    queue.push_back(next);
                }
            }
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    let size = size_text(&model.config);
    let label = format!("shortest run to {} at the calls model at {size} (BFS, one thread; witnesses not evaluated), {}", goal_id, design_text(&model.config));
    let (found, not_found) = if property.is_some() { ("FAILS", "no failure") } else { ("REACHED", "not reached") };
    let Some(last_state) = failing_state else {
        println!("{goal_id}: {not_found} in {} states; {seconds:.1} s", parent.len());
        return RunOutcome { results: vec![(short_id(goal_id), not_found.replace(' ', "-"))], states: format!("{} unique", parent.len()), seconds, label };
    };
    let mut path = vec![];
    let mut current = fingerprint(&last_state);
    while let Some(Some((previous, action))) = parent.get(&current) {
        path.push(*action);
        current = *previous;
    }
    path.reverse();
    println!("{goal_id} {found}: shortest run, {} steps; {} states; {seconds:.1} s; witnesses not evaluated", path.len(), parent.len());
    print_trace(&path, &last_state);
    RunOutcome { results: vec![(short_id(goal_id), format!("{found}-in-{}-steps", path.len()))], states: format!("{} unique", parent.len()), seconds, label }
}

/// L-5, or H-1b under FromHandlerCode, under A-1, A-2 and A-3: see fairness.rs.
fn run_fair_cycle_check(model: CallsModel, _options: &SearchOptions) -> RunOutcome {
    let started = Instant::now();
    let (id, goal, witness): (&str, fn(&CallsModel, &KernelState) -> bool, &str) = if model.calls_go_through_the_door() {
        ("L-5", properties::every_call_has_ended, "W-L5")
    } else {
        ("H-1b", |_, state| properties::every_committed_call_reached_its_destination(state), "W-H1b")
    };
    let limit = 60_000_000;
    let how = format!("{} (exhaustive fair-cycle search), {}, under A-1, A-2, A-3", size_text(&model.config), design_text(&model.config));
    let graph = match fairness::build_state_graph(&model, goal, limit) {
        Ok(graph) => graph,
        Err(states) => {
            println!("graph: stopped after {states} states (limit {limit}): too large for the fair-cycle check");
            return RunOutcome { results: vec![(id.into(), "too-large".into())], states: format!("> {states}"), seconds: started.elapsed().as_secs_f64(), label: format!("not checked: graph larger than {limit} states at {}", model.config.size) };
        }
    };
    println!("graph: {} states, {} transitions; built in {:.1} s (one thread, exhaustive)", graph.state_count(), graph.transitions, started.elapsed().as_secs_f64());
    let mut witnesses = vec![(witness, graph.goal_reached_after_a_fault(), "a state after a crash or a steal, with a committed call, where the goal holds")];
    if model.calls_go_through_the_door() {
        witnesses.push(("W-L5b", graph.goal_reached_after_a_retry(), "a state with a call answered after a retry, where the goal holds"));
    }
    let not_reached: Vec<&str> = witnesses.iter().filter(|witness| !witness.1).map(|witness| witness.0).collect();
    let mut results = vec![];
    match graph.find_violation(&model) {
        None => {
            let verdict = if not_reached.is_empty() { format!("checked to {how}") } else { format!("vacuous at {} (witness {} not reached)", model.config.size, not_reached.join(", ")) };
            println!("  {id:<10} {verdict}  (goal false in {} states)", graph.states_where_goal_is_false());
            results.push((id.into(), if not_reached.is_empty() { "checked".into() } else { "vacuous".into() }));
        }
        Some(violation) => {
            println!("  {id:<10} FAILS at {} under A-1, A-2, A-3 (fair set of {} states)", model.config.size, violation.fair_set_size);
            println!("    path to a state of the fair set where the goal is false:");
            print_trace(&violation.path, &violation.state_where_goal_fails);
            println!("    its steps that stay in the fair set (none: the run stutters there): {:?}", violation.steps_that_stay);
            results.push((id.into(), "FAILS".into()));
        }
    }
    for (witness, reached, text) in witnesses {
        println!("  {witness:<10} {:<12} {text}", if reached { "reached" } else { "NOT REACHED" });
        results.push((witness.into(), if reached { "reached".into() } else { "not-reached".into() }));
    }
    let label = run_label(&results, &how, false);
    RunOutcome { results, states: format!("{} (graph)", graph.state_count()), seconds: started.elapsed().as_secs_f64(), label }
}

/// Appends one line to the file named by SM_LOG.
fn append_to_run_log(outcome: &RunOutcome) {
    let command = std::env::var("SM_CMD").unwrap_or_else(|_| std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let results = outcome.results.iter().map(|(id, result)| format!("{id}={result}")).collect::<Vec<_>>().join(" ");
    let line = format!("{} | {} | {} | states {} | {:.1} s | {}\n", utc_now(), command, results, outcome.states, outcome.seconds, outcome.label);
    if let Ok(path) = std::env::var("SM_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

/// One run slot for several short checks: each line of the list is one check's arguments, run in
/// turn by this same binary, which appends its own line to the run log. run.sh's 20 minutes cover
/// the whole list, and a check its stop cuts short is no result.
fn run_batch(args: &[String]) {
    let list = args.iter().find_map(|arg| arg.strip_prefix("--list=")).expect("--list=<file>");
    let this_binary = std::env::current_exe().expect("this binary");
    for line in std::fs::read_to_string(list).expect("the list").lines().filter(|line| !line.trim().is_empty()) {
        let arguments: Vec<&str> = line.split_whitespace().collect();
        println!("=== {line}");
        let status = std::process::Command::new(&this_binary)
            .arg("check")
            .args(&arguments)
            .env("SM_CMD", format!("run.sh calls check {line} --threads=4 (in batch)"))
            .status()
            .expect("a check");
        println!("=== exit {}", status.code().unwrap_or(-1));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("batch") {
        return run_batch(&args);
    }
    let usage = "usage: calls-held-model check --size=<slice|slice-s1|slice-d|slice-d1|slice-d2|slice-t2|n3-d|n3-d1|e4-d|e4-d1|e4-s1|e4-n2|e3|target|module-d|module-d1|two-calls|run-and-call|reply-slice|reply-s1|reply-d|reply-d1|reply-d2|reply-t2|reply-n3-d|reply-n3-d1|reply-e4-d|reply-e4-d1|reply-e4-s1|reply-e4-n2|reply-e3|reply-target|reply-module-d|reply-module-d1|reply-two-calls|reply-run-and-call|reply-d-hang> [--set NAME=Value ...] [--mode=bfs|dfs|sim|shortest] [--stop=ID] [--sym] [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair|all]";
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let mut options = SearchOptions { mode: "bfs".into(), rename_nodes: false, depth: None, runs: 10_000, seed: 1, threads: 4, time: 1200, stop: String::new() };
    let (mut size, mut set_options, mut check) = (None, vec![], CheckKind::Safety);
    let mut remaining = args[1..].iter();
    while let Some(arg) = remaining.next() {
        let value_of = |prefix: &str| arg.strip_prefix(prefix).map(str::to_string);
        if let Some(value) = value_of("--size=") {
            size = Some(value);
        } else if arg == "--set" {
            set_options.push(remaining.next().cloned().unwrap_or_default());
        } else if let Some(value) = value_of("--set=") {
            set_options.push(value);
        } else if let Some(value) = value_of("--mode=") {
            options.mode = value;
        } else if arg == "--sym" {
            options.rename_nodes = true;
        } else if let Some(value) = value_of("--depth=") {
            options.depth = value.parse().ok();
        } else if let Some(value) = value_of("--runs=") {
            options.runs = value.parse().unwrap_or(options.runs);
        } else if let Some(value) = value_of("--seed=") {
            options.seed = value.parse().unwrap_or(options.seed);
        } else if let Some(value) = value_of("--time=") {
            options.time = value.parse().unwrap_or(options.time);
        } else if let Some(value) = value_of("--stop=") {
            options.stop = value;
        } else if let Some(value) = value_of("--threads=") {
            options.threads = value.parse().unwrap_or(options.threads);
        } else if let Some(value) = value_of("--check=") {
            check = match value.as_str() {
                "safety" => CheckKind::Safety,
                "quiescence" => CheckKind::Quiescence,
                "fair" => CheckKind::Fair,
                "all" => CheckKind::SafetyAndQuiescence,
                _ => {
                    eprintln!("{usage}");
                    std::process::exit(2)
                }
            };
        } else {
            eprintln!("unknown argument {arg}\n{usage}");
            std::process::exit(2);
        }
    }
    let mut config = match config_of_size(size.as_deref().unwrap_or(DEFAULT_SIZE)) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}\n{usage}");
            std::process::exit(2)
        }
    };
    for name_and_value in &set_options {
        if let Err(error) = apply_set_option(&mut config, name_and_value) {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
    config.check = check;
    if check == CheckKind::Fair && options.rename_nodes {
        eprintln!("--sym is not sound with per-node fairness classes; run the fair check without it");
        std::process::exit(2);
    }
    println!("calls-held-model check | {} | {} | switched: {}", size_text(&config), design_text(&config), switched_choices(&config));
    let model = CallsModel::new(config, options.rename_nodes);
    let outcome = match (check, options.mode.as_str()) {
        (CheckKind::Fair, _) => run_fair_cycle_check(model, &options),
        (_, "sim") => run_simulation(model, &options),
        (_, "shortest") => run_shortest_failure(model, &options),
        (_, "bfs" | "dfs") => run_exhaustive_search(model, &options),
        _ => {
            eprintln!("{usage}");
            std::process::exit(2)
        }
    };
    println!("label: {}", outcome.label);
    append_to_run_log(&outcome);
}
