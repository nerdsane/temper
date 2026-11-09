//! claims-model check [--size=<name>] [--set NAME=Value ...] [--mode=bfs|dfs|sim|replay] [--sym]
//!   [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
//!   [--replay=FILE] [--until-failure]
//!
//! Prints each property's result, the states explored, each witness reached or not and the
//! label, and appends one line to the file named by env SM_LOG (UTC time, env SM_CMD, the
//! result per property, states, seconds, label). Sizes are listed in README.md.
//!
//! claims-model many LIST FOLDER runs the "name | arguments" lines of LIST one after another in one
//! slot of run.sh, for 13 minutes at most, each with its printout in FOLDER (batch.sh uses it).

mod bookkeeping;
mod fair;
mod model;
mod props;
mod search;
mod state;

use bookkeeping::step_witness_was_reached;
use model::{ClaimsModel, Step};
use state::*;
use stateright::{Checker, Expectation, HasDiscoveries, Model};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ sizes and --set

/// The size a run with no --size checks: the main case, one claimer with every fault.
const DEFAULT_SIZE: &str = "reply-gonly";

fn config_of_size(name: &str) -> Config {
    use Actor::*;
    use ClientOp::*;
    if let Some(same_size) = name.strip_prefix("reply-") { // the main case: FENCE's second value at any size
        let mut config = config_of_size(same_size);
        config.size = name.into();
        config.fence = Fence::RecheckOwnerBeforeReply;
        return config;
    }
    let mut config = Config {
        size: name.into(),
        nodes: 2,
        actors: vec![G, B, Registry],
        grant_uses: 0,
        values: 1,
        workload: vec![(G, 1, Create(Some(0))), (B, 1, Create(Some(0)))],
        records_start_open: false,
        start_held: true,
        window: None,
        skew: 0,
        max_time: 0,
        bounded_step_limits: [1, 1, 1, 0, 0, 1, 0],
        max_log: 6,
        max_sends: 4,
        unique_key: UniqueKey::KernelRegistryActor,
        client_retry: ClientRetry::KeyedRepeatGetsFirstReceipt,
        msg_send: MsgSend::KernelRedeliversFromCommit,
        takeover: Takeover::WhenOwnerLost,
        log_design: LogDesign::PerNodeLogSealed,
        fence: Fence::AtAppend,
        recheck: RecheckRule::On,
        adopt: AdoptRule::F4Default,
        gotclaim_seen: SeenReading::Unexpired,
        fix: GotClaimFix::FreshRepeat,
        grant: GrantRule::AsWritten,
        attempt_taken: AttemptTaken::On,
        claim_id: ClaimIdForm::Slot,
        rounds: 1,
        check: CheckKind::Safety,
    };
    match name {
        "slice" => {}
        "v3" => {
            config.nodes = 3;
            config.workload.push((G, 2, Close));
            config.bounded_step_limits = [1, 2, 1, 0, 1, 1, 0];
        }
        "vagain" => { config.actors = vec![B, Registry]; config.workload = vec![(B, 1, Create(Some(0))), (B, 2, Create(Some(0)))] }
        "gonly" => { config.actors = vec![G, Registry]; config.workload = vec![(G, 1, Create(Some(0)))] }
        "gclose" => { config.actors = vec![G, Registry]; config.workload = vec![(G, 1, Create(Some(0))), (G, 2, Close)] }
        "uslice" => {
            config.actors = vec![G, B, Control];
            config.grant_uses = 1;
            config.records_start_open = true;
            config.workload = vec![(G, 1, Spend(0)), (B, 1, Spend(0))]
        }
        "u3" => {
            config.nodes = 3;
            config.actors = vec![G, B, Control];
            config.grant_uses = 2;
            config.records_start_open = true;
            config.workload = vec![(G, 1, Spend(0)), (B, 1, Spend(0)), (B, 2, Spend(1))];
            config.bounded_step_limits = [1, 2, 1, 0, 1, 1, 0];
        }
        "f10" => { // one key sent with two operations: Verus finding F10's case
            config.actors = vec![G, B, Control];
            config.grant_uses = 2;
            config.records_start_open = true;
            config.workload = vec![(G, 1, Spend(0)), (B, 1, Spend(0)), (B, 1, Spend(1))];
            config.bounded_step_limits = [1, 0, 0, 0, 0, 1, 0];
        }
        "f10v" => { // one key sent with two values: F10's case for a unique key
            config.values = 2;
            config.workload = vec![(G, 1, Create(Some(0))), (B, 1, Create(Some(0))), (B, 1, Create(Some(1)))];
            config.bounded_step_limits = [1, 0, 0, 0, 0, 1, 0];
        }
        "usame" => {
            config.actors = vec![B, Control];
            config.grant_uses = 1;
            config.records_start_open = true;
            config.workload = vec![(B, 1, Spend(0)), (B, 2, Spend(0))]
        }
        "w" => {
            config.actors = vec![B, Control];
            config.grant_uses = 1;
            config.workload = vec![(B, 1, Create(None)), (B, 1, Spend(0))];
            config.window = Some(6); // S2's WINDOW and SKEW, which 2.1's limits allow (MSG_BOUND 3)
            config.skew = 1;
            config.max_time = 12; // twice past the window
            config.bounded_step_limits[SKEWS] = 1;
        }
        _ => panic!("unknown size {name}: slice, v3, vagain, gonly, gclose, uslice, u3, usame, w, f10, f10v, or any of them as reply-<size>"),
    }
    config
}

/// One --set NAME=Value.
fn apply_setting(config: &mut Config, setting: &str) {
    let (name, value) = setting.split_once('=').expect("--set NAME=Value");
    let number = || value.parse::<u8>().expect("a number");
    let switched_on = || value == "on" || value == "true";
    match name {
        "NODES" => config.nodes = number(),
        "CRASHES" => config.bounded_step_limits[CRASHES] = number(),
        "STEALS" => config.bounded_step_limits[STEALS] = number(),
        "DROPS" => config.bounded_step_limits[DROPS] = number(),
        "LAPSES" => config.bounded_step_limits[LAPSES] = number(),
        "ADOPTS" => config.bounded_step_limits[ADOPTS] = number(),
        "RELOADS" => config.bounded_step_limits[RELOADS] = number(),
        "SKEWS" => config.bounded_step_limits[SKEWS] = number(),
        "MAX_LOG" => config.max_log = number(),
        "WINDOW" => config.window = if value == "none" { None } else { Some(value.parse().unwrap()) },
        "SKEW" => config.skew = value.parse().unwrap(),
        "MAX_TIME" => config.max_time = number(),
        "USES" => config.grant_uses = number(),
        "VALUES" => config.values = number(),
        "OPEN" => config.records_start_open = switched_on(),
        "START_HELD" => config.start_held = switched_on(),
        "SENDS" => config.max_sends = number(),
        "UNIQUE_KEY" => config.unique_key = match value { "KernelRegistryActor" => UniqueKey::KernelRegistryActor, "NotEnforced" => UniqueKey::NotEnforced, _ => panic!("{value}") },
        "CLIENT_RETRY" => config.client_retry = match value { "KeyedRepeatGetsFirstReceipt" => ClientRetry::KeyedRepeatGetsFirstReceipt, "UnkeyedErrorMayHaveApplied" => ClientRetry::UnkeyedErrorMayHaveApplied, _ => panic!("{value}") },
        "MSG_SEND" => config.msg_send = match value { "KernelRedeliversFromCommit" => MsgSend::KernelRedeliversFromCommit, "AtMostOnce" => MsgSend::AtMostOnce, _ => panic!("{value}") },
        "ADOPT" => config.adopt = match value { "AsWritten" => AdoptRule::AsWritten, "F4Default" => AdoptRule::F4Default, _ => panic!("{value}") },
        "GOTCLAIM_SEEN" => config.gotclaim_seen = match value { "Unexpired" => SeenReading::Unexpired, "ExpiredOrNot" => SeenReading::ExpiredOrNot, _ => panic!("{value}") },
        "FIX" => config.fix = match value { "Off" => GotClaimFix::Off, "Fresh" => GotClaimFix::Fresh, "FreshRepeat" => GotClaimFix::FreshRepeat, _ => panic!("{value}") },
        "GRANT" => config.grant = match value { "AsWritten" => GrantRule::AsWritten, "WaitWhileClaimed" => GrantRule::WaitWhileClaimed, _ => panic!("{value}") },
        "ATTEMPT_TAKEN" => config.attempt_taken = match value { "on" => AttemptTaken::On, "off" => AttemptTaken::Off, _ => panic!("{value}") },
        "CLAIM_ID" => config.claim_id = match value { "Slot" => ClaimIdForm::Slot, "NoSlot" => ClaimIdForm::NoSlot, _ => panic!("{value}") },
        "ROUNDS" => { config.rounds = number(); assert!((1..=2).contains(&config.rounds), "ROUNDS is 1 or 2") }
        "TAKEOVER" => config.takeover = match value { "WhenOwnerLost" => Takeover::WhenOwnerLost, "WhenNextNeeded" => Takeover::WhenNextNeeded, _ => panic!("{value}") },
        "LOG_DESIGN" => config.log_design = match value { "PerNodeLogSealed" => LogDesign::PerNodeLogSealed, "ZoneFollowers" => LogDesign::ZoneFollowers, "Raft" => LogDesign::Raft, _ => panic!("{value}") },
        "FENCE" => config.fence = match value { "AtAppend" => Fence::AtAppend, "RecheckOwnerBeforeReply" => Fence::RecheckOwnerBeforeReply, _ => panic!("{value}") },
        "RECHECK" => config.recheck = match value { "on" => RecheckRule::On, "off" => RecheckRule::Off, _ => panic!("{value}") },
        _ => panic!("unknown constant {name}"),
    }
}

// ------------------------------------------------------------------ the label each result carries (section 6)

fn actor_name(actor: Actor) -> &'static str {
    match actor { Actor::G => "g", Actor::B => "b", Actor::Registry => "reg", Actor::Control => "c" }
}
fn op_text(actor: Actor, op: ClientOp) -> String {
    let record = if actor == Actor::G { "P" } else { "B" };
    match op {
        ClientOp::Create(Some(0)) => format!("Create({record}, u)"),
        ClientOp::Create(Some(value)) => format!("Create({record}, u{})", value + 1),
        ClientOp::Create(None) => format!("Create({record})"),
        ClientOp::Close => format!("Close({record})"),
        ClientOp::Spend(use_index) => format!("Spend({record}, use {})", use_index + 1),
    }
}

fn second_values_text(config: &Config) -> String {
    let mut named = vec![];
    if config.unique_key == UniqueKey::NotEnforced { named.push("UNIQUE_KEY=NotEnforced") }
    if config.client_retry == ClientRetry::UnkeyedErrorMayHaveApplied { named.push("CLIENT_RETRY=UnkeyedErrorMayHaveApplied") }
    if config.msg_send == MsgSend::AtMostOnce { named.push("MSG_SEND=AtMostOnce") }
    if config.takeover == Takeover::WhenNextNeeded { named.push("TAKEOVER=WhenNextNeeded") }
    if config.fence == Fence::RecheckOwnerBeforeReply { named.push("FENCE=RecheckOwnerBeforeReply with NEW_OWNER_SNAPSHOT=BeforeFirstReply (the main case)") }
    if named.is_empty() { "none".into() } else { named.join(", ") }
}
/// The readings of 4.4 and 4.5 a label names: each switch that is not at the protocol's text.
fn readings_text(config: &Config) -> String {
    let mut named = vec![];
    if config.adopt == AdoptRule::AsWritten { named.push("ADOPT=AsWritten (Adopt clears any slot it drops a part for: the text before 1 November)") }
    if config.gotclaim_seen == SeenReading::ExpiredOrNot { named.push("GOTCLAIM_SEEN=ExpiredOrNot (not the protocol: the literal reading of GotClaim's key test)") }
    if config.fix == GotClaimFix::Off { named.push("FIX=Off (GotClaim's taken branch as before 1 November)") }
    if config.fix == GotClaimFix::Fresh { named.push("FIX=Fresh (not the protocol: G-FRESH alone before GotClaim's taken answer)") }
    if config.attempt_taken == AttemptTaken::Off { named.push("ATTEMPT_TAKEN=off (no attempt number: the text before the 1 November review)") }
    if config.grant == GrantRule::WaitWhileClaimed { named.push("GRANT=WaitWhileClaimed (not the protocol: taken only for a bound slot)") }
    if config.claim_id == ClaimIdForm::NoSlot { named.push("CLAIM_ID=NoSlot (a claim id without its slot: the text before 1 November)") }
    if config.recheck == RecheckRule::Off && config.fence == Fence::RecheckOwnerBeforeReply { named.push("RECHECK=off (not the protocol: no read of the epoch record before a reply or send)") }
    if named.is_empty() { "; readings: the protocol as written".into() } else { format!("; readings: {}", named.join(", ")) }
}
fn design_text(config: &Config) -> String {
    let design = if config.fence == Fence::RecheckOwnerBeforeReply { "LOG_DESIGN does not apply".to_string() } else { format!("LOG_DESIGN={:?}", config.log_design) };
    format!("{design}; second values: {}{}", second_values_text(config), readings_text(config))
}
fn size_text(config: &Config) -> String {
    let workload: Vec<String> = config.workload.iter().map(|&(actor, key, op)| format!("k{key} {} on {}", op_text(actor, op), actor_name(actor))).collect();
    let limits = &config.bounded_step_limits;
    format!(
        "claims {} ({} nodes; actors {}; VALUES {}; GRANT_USES {}; workload {}{}; WINDOW {}; SKEW {}{}; {} crash, {} steal, {} drop, {} lapse, {} Adopt clear, {} reload{}{}{}; cuts: {}{}MAX_BATCH 1 with stage sending its own Append (4.10))",
        config.size, config.nodes,
        config.actors.iter().map(|&actor| actor_name(actor)).collect::<Vec<_>>().join(", "),
        config.values, config.grant_uses, workload.join(", "),
        if config.records_start_open { "; P and B open at the start" } else { "" },
        config.window.map_or("none".into(), |window| window.to_string()), config.skew,
        if config.window.is_some() { format!(", MAX_TIME {}, {} skew step", config.max_time, limits[SKEWS]) } else { String::new() },
        limits[CRASHES], limits[STEALS], limits[DROPS], limits[LAPSES], limits[ADOPTS], limits[RELOADS],
        if config.rounds > 1 && config.check != CheckKind::Safety { ", 2 rounds of retries (a client answered with no receipt may send its request again once, as a new round)" } else { "" },
        if config.client_retry == ClientRetry::UnkeyedErrorMayHaveApplied { format!(", {} sends per request", config.max_sends) } else { String::new() },
        if config.check == CheckKind::Safety { format!(", MAX_LOG {} (most records in one actor's log)", config.max_log) } else { String::new() },
        if config.start_held { "every actor starts held at epoch 1, by any node (README, reduction 12); " } else { "" },
        if config.fence == Fence::RecheckOwnerBeforeReply { "one write at a time per actor, its slot taken until its Recheck (README, reduction 16); " } else { "" },
    )
}

// ------------------------------------------------------------------ printing a state and a failing run

/// The command line, beyond the size and the settings.
struct Options { mode: String, symmetry: bool, depth: Option<usize>, runs: u64, seed: u64, time: u64, threads: usize, replay: Option<String>, until_failure: bool }

pub fn describe_state(model: &ClaimsModel, state: &KernelState) -> String {
    let mut text = format!("    now {}  counts {:?}  bad {}\n", state.now, state.bounded_steps_taken, state.broken_conditions);
    for &actor in &model.config.actors {
        let in_store = state.store_of(actor);
        text += &format!("    {}: epoch {} owner {:?} log [", actor_name(actor), in_store.epoch, in_store.owner);
        for (position, record) in in_store.log.iter().enumerate() {
            text += &format!("{}{position}:{:?} e{}", if position > 0 { ", " } else { "" }, record.op, record.epoch);
        }
        text += "]\n";
        for area in &in_store.areas {
            let records: Vec<RecordOp> = area.records.iter().map(|record| record.op).collect();
            text += &format!("      area of epoch {}: {records:?}\n", area.epoch);
        }
    }
    for (node_name, node) in state.nodes.iter().enumerate() {
        text += &format!("    n{node_name}: {}{}", if node.up { "up" } else { "DOWN" }, if node.leased { "" } else { " (lease out)" });
        for &actor in &model.config.actors {
            let node_actor = node.actors[actor.index()];
            if node_actor.role != Role::Follower {
                let inflight = node_actor.inflight.map(|inflight| (inflight.position, inflight.record.op));
                text += &format!("  {}:{:?} e{} len {} of area {} inflight {:?} pend {:?}", actor_name(actor), node_actor.role, node_actor.epoch, node_actor.view_len, node_actor.view_area, inflight, node_actor.pending_claim)
            }
        }
        text += "\n";
    }
    text += &format!("    wire {:?}\n    answers {:?}\n", state.wire.0, state.answers.0);
    text
}
fn state_at_end_of(model: &ClaimsModel, start: &KernelState, steps: &[Step]) -> Option<KernelState> {
    let mut state = start.clone();
    for &step in steps { state = model.state_after(&state, step)? }
    Some(state)
}
/// Removes steps while the run still ends in a bad state, so the printed run is short.
fn shorten_failing_run(model: &ClaimsModel, start: &KernelState, mut path: Vec<Step>, is_bad: &dyn Fn(&KernelState) -> bool) -> Vec<Step> {
    let still_fails = |steps: &[Step]| state_at_end_of(model, start, steps).is_some_and(|state| is_bad(&state));
    loop {
        let mut changed = false;
        for run_length in [8usize, 4, 2, 1] { // drop a run of this many steps
            let mut place = 0;
            while place + run_length <= path.len() {
                let shorter: Vec<Step> = path[..place].iter().chain(&path[place + run_length..]).copied().collect();
                if still_fails(&shorter) { path = shorter; changed = true } else { place += 1 }
            }
        }
        'pairs: for first in 0..path.len() { // drop two steps apart
            for second in first + 1..path.len() {
                let shorter: Vec<Step> = path.iter().enumerate().filter(|&(place, _)| place != first && place != second).map(|(_, step)| *step).collect();
                if still_fails(&shorter) { path = shorter; changed = true; break 'pairs }
            }
        }
        if !changed { return path }
    }
}
/// The test that a state breaks this property, for shortening its failing run.
fn test_for_failure_of<'a>(model: &'a ClaimsModel, id: &str) -> Option<Box<dyn Fn(&KernelState) -> bool + 'a>> {
    if let Some(property) = props::PROPERTIES.iter().chain(props::DIAGNOSTICS).find(|property| property.id == id) {
        return Some(Box::new(move |state| !(property.holds)(model, state)))
    }
    if model.config.check == CheckKind::Quiescence && let Some(goal) = props::GOALS.iter().find(|goal| goal.id == id) {
        return Some(Box::new(move |state| !(goal.goal)(model, state) && model.run_ends_at(state)));
    }
    None
}
fn print_failing_run(model: &ClaimsModel, id: &str, start: &KernelState, path: Vec<Step>) {
    let path = match test_for_failure_of(model, id) { Some(is_bad) => shorten_failing_run(model, start, path, &*is_bad), None => path };
    let last = state_at_end_of(model, start, &path).expect("replay");
    println!("    run of {} steps, from: {}", path.len(), describe_state(model, start).trim_start());
    for (place, step) in path.iter().enumerate() { println!("    {:>2}. {step:?}", place + 1) }
    print!("{}", describe_state(model, &last));
}
type FailingRun = Option<(KernelState, Vec<Step>)>;

// ------------------------------------------------------------------ the result of each property

struct RunOutcome { results: Vec<(String, String)>, states: String, secs: f64, label: String }

fn verdict(failed: bool, witnesses: &[&str], reached: &dyn Fn(&str) -> bool, how: &str, size: &str, clocks: bool) -> String {
    if failed { return format!("FAILS at {size}") }
    let missing: Vec<&str> = witnesses.iter().copied().filter(|witness| !reached(witness)).collect();
    if !missing.is_empty() { return format!("vacuous at {size} (witness {} not reached)", missing.join(", ")) }
    format!("checked to {size}{how}{}", if clocks { ", assumes every clock within SKEW" } else { "" })
}
/// A verdict's first word, for the log line and the result line.
fn verdict_word(verdict: &str) -> String {
    let verdict = if verdict.starts_with('[') { verdict.split_once("] ").map_or(verdict, |parts| parts.1) } else { verdict };
    if verdict.starts_with("FAILS") {
        "FAILS".into()
    } else if verdict.starts_with("vacuous") {
        "vacuous".into()
    } else if verdict.starts_with("incomplete") {
        "incomplete".into()
    } else {
        "checked".into()
    }
}

fn report(model: &ClaimsModel, failed: &dyn Fn(&str) -> FailingRun, reached: &dyn Fn(&str) -> bool, how: &str, incomplete: bool) -> Vec<(String, String)> {
    let config = &model.config;
    let size = format!("claims {}", config.size);
    let mut results = vec![];
    let mut print_result = |id: &str, verdict: String, failing_run: FailingRun| {
        let verdict = if incomplete && failing_run.is_none() && !verdict.starts_with("vacuous") {
            format!("incomplete: the search stopped before it covered {size}")
        } else {
            verdict
        };
        println!("  {:<44} {}", id, verdict);
        if let Some((start, path)) = failing_run { print_failing_run(model, id, &start, path) }
        results.push((id.split(' ').next().unwrap().to_string(), verdict_word(&verdict)));
    };
    if config.check == CheckKind::Safety {
        println!("properties:");
        for property in props::PROPERTIES.iter().filter(|property| (property.applies)(model)) {
            let failing_run = failed(property.id);
            let mut text = verdict(failing_run.is_some(), property.witnesses, reached, how, &size, false);
            if property.id.starts_with("M-3") && !text.starts_with("FAILS") {
                text += &format!("; its refused half (an Outcome(m, refused) that applies Bounced) is vacuous at {size}: GiveUp is never refused")
            }
            print_result(property.id, text, failing_run);
        }
        println!("diagnostics (not section 5 properties):");
        for property in props::DIAGNOSTICS.iter().filter(|property| (property.applies)(model)) {
            let failing_run = failed(property.id);
            let fails = failing_run.is_some();
            println!("  {:<44} {}", property.id, if fails { "fails" } else { "holds" });
            if let Some((start, path)) = failing_run { print_failing_run(model, property.id, &start, path) }
            results.push((property.id.split(' ').next().unwrap().to_string(), if fails { "fails".into() } else { "holds".into() }));
        }
        println!("witnesses:");
        for witness in props::WITNESSES.iter().filter(|witness| (witness.applies)(model)) {
            let was_reached = reached(witness.id);
            println!("  {:<14} {:<12} {}", witness.id, if was_reached { "reached" } else { "NOT REACHED" }, witness.text);
            results.push((witness.id.into(), if was_reached { "reached".into() } else { "not-reached".into() }));
        }
    } else {
        let kind = if config.check == CheckKind::Fair { "under fairness" } else { "checked as quiescence" };
        println!("properties (liveness, {kind}):");
        for (index, goal) in props::GOALS.iter().enumerate().filter(|(_, goal)| (goal.applies)(model)) {
            if config.check == CheckKind::Fair && index == props::QUIESCENCE_GOAL { continue }
            let failing_run = failed(goal.id);
            let how_goal = if config.check == CheckKind::Fair { format!("{how}, assumes {}", goal.assumes) } else { format!("{how}, checked as quiescence") };
            let mut text = verdict(failing_run.is_some(), &[props::GOAL_WITNESS_IDS[index]], reached, &how_goal, &size, false);
            if index == 0 && config.takeover == Takeover::WhenNextNeeded {
                text = format!("[the replaced L-1 of 2.2's TAKEOVER row: work for an actor leads to its being served] {text}")
            }
            print_result(goal.id, text, failing_run);
        }
        for (index, goal) in props::GOALS.iter().enumerate().filter(|(_, goal)| (goal.applies)(model)) {
            if config.check == CheckKind::Fair && index == props::QUIESCENCE_GOAL { continue }
            let witness_id = props::GOAL_WITNESS_IDS[index];
            let was_reached = reached(witness_id);
            println!("  {:<14} {:<12} a run with a crash or a steal that ends with {} reached", witness_id, if was_reached { "reached" } else { "NOT REACHED" }, goal.id);
            results.push((witness_id.into(), if was_reached { "reached".into() } else { "not-reached".into() }));
        }
    }
    results
}

// ------------------------------------------------------------------ the four ways to run: search, simulation, fair cycles, replay

fn run_stateright(model: ClaimsModel, options: &Options) -> RunOutcome {
    let started = Instant::now();
    let depth_first = options.mode == "dfs";
    let model_for_report = ClaimsModel { config: model.config.clone() };
    let mut builder = model.checker().threads(options.threads).timeout(Duration::from_secs(options.time));
    if options.symmetry && depth_first { builder = builder.symmetry_fn(search::representative) }
    if let Some(depth) = options.depth { builder = builder.target_max_depth(depth) }
    if options.until_failure { builder = builder.finish_when(HasDiscoveries::AnyFailures) }
    let mut checker: Box<dyn Checker<ClaimsModel>> = if depth_first { Box::new(builder.spawn_dfs()) } else { Box::new(builder.spawn_bfs()) };
    let mut last_progress = 0;
    while !checker.is_done() {
        std::thread::sleep(Duration::from_millis(200));
        let elapsed = started.elapsed().as_secs();
        if elapsed >= last_progress + 30 {
            last_progress = elapsed;
            eprintln!("  .. {elapsed} s: {} unique states", checker.unique_state_count())
        }
    }
    for handle in checker.handles() { handle.join().expect("checker thread") }
    let secs = started.elapsed().as_secs_f64();
    let timed_out = secs + 1.0 >= options.time as f64;
    let some_property_failed = model_for_report.properties().iter().any(|property| matches!(property.expectation, Expectation::Always) && checker.discovery(property.name).is_some());
    let stopped_at_a_failure = options.until_failure && some_property_failed;
    let mut search = (if depth_first { "DFS" } else { "BFS" }).to_string();
    if options.symmetry && depth_first { search += " with symmetry reduction over nodes" }
    if options.symmetry && !depth_first { search += " (--sym ignored: Stateright applies symmetry in DFS only)" }
    if let Some(depth) = options.depth {
        search += &format!(", depth-bounded: every run of at most {} steps", depth.saturating_sub(2))
    } else if stopped_at_a_failure {
        search += ", ended at its first failure"
    } else if !timed_out {
        search += ", exhaustive"
    }
    if timed_out { search += &format!(", STOPPED at the {} s limit: incomplete", options.time) }
    println!("states: {} unique, {} generated, max depth {}; {:.1} s; threads {}; {}", checker.unique_state_count(), checker.state_count(), checker.max_depth(), secs, options.threads, search);
    let how = format!(" ({search}), {}", design_text(&model_for_report.config));
    let failed = |id: &str| -> FailingRun {
        checker.discovery(static_id(id)?).map(|path| {
            let path = path.into_vec();
            (path[0].0.clone(), path.into_iter().filter_map(|(_, step)| step).collect())
        })
    };
    let reached = |id: &str| step_witness_was_reached(id) || static_id(id).is_some_and(|id| checker.discovery(id).is_some());
    let results = report(&model_for_report, &failed, &reached, &how, timed_out || stopped_at_a_failure || options.depth.is_some());
    RunOutcome {
        results,
        states: format!("{} unique", checker.unique_state_count()),
        secs,
        label: format!("{}{how}", size_text(&model_for_report.config)),
    }
}

/// A small random number generator (xorshift), so a simulation repeats from its seed.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, limit: usize) -> usize { (self.next() % limit as u64) as usize }
}

fn run_simulation(model: ClaimsModel, options: &Options) -> RunOutcome {
    use std::collections::{BTreeMap, BTreeSet};
    let started = Instant::now();
    let depth = options.depth.unwrap_or(400);
    let model = std::sync::Arc::new(model);
    let runs_per_thread = options.runs.div_ceil(options.threads as u64);
    let deadline = started + Duration::from_secs(options.time);
    /// What one thread found: runs, states visited, runs ended, failing runs, witnesses seen, longest log.
    type ThreadFindings = (u64, u64, u64, BTreeMap<String, (KernelState, Vec<Step>)>, BTreeSet<String>, usize);
    let threads: Vec<_> = (0..options.threads).map(|thread_index| {
        let model = model.clone();
        let seed = options.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(thread_index as u64 * 0x1000_0001) | 1;
        std::thread::spawn(move || -> ThreadFindings {
            let (mut runs, mut states_visited, mut runs_ended, mut failures, mut witnesses_seen, mut longest_log) = (0, 0, 0, BTreeMap::new(), BTreeSet::new(), 0);
            let mut random = Random(seed);
            let starts = model.start_states();
            let mut possible = Vec::new();
            for _ in 0..runs_per_thread {
                if Instant::now() > deadline { break }
                runs += 1;
                let mut state = starts[random.below(starts.len())].clone();
                let start = state.clone();
                let mut path = vec![];
                for _ in 0..depth {
                    states_visited += 1;
                    longest_log = longest_log.max(state.store.iter().map(|in_store| in_store.log.len()).max().unwrap_or(0));
                    if model.config.check == CheckKind::Safety {
                        for property in props::PROPERTIES.iter().chain(props::DIAGNOSTICS).filter(|property| (property.applies)(&model)) {
                            if !failures.contains_key(property.id) && !(property.holds)(&model, &state) {
                                failures.insert(property.id.to_string(), (start.clone(), path.clone()));
                            }
                        }
                        for witness in props::WITNESSES.iter() {
                            if let Some(reached_at) = witness.reached_at && reached_at(&model, &state) { witnesses_seen.insert(witness.id.to_string()); }
                        }
                    }
                    possible.clear();
                    model.possible_steps(&state, &mut possible);
                    let mut enabled: Vec<(Step, KernelState)> = possible.drain(..).filter_map(|step| model.state_after(&state, step).map(|after| (step, after))).collect();
                    if enabled.is_empty() {
                        runs_ended += 1;
                        if model.config.check != CheckKind::Safety {
                            for (index, goal) in props::GOALS.iter().enumerate().filter(|(_, goal)| (goal.applies)(&model)) {
                                if !(goal.goal)(&model, &state) {
                                    failures.entry(goal.id.to_string()).or_insert((start.clone(), path.clone()));
                                } else if props::run_had_a_crash_or_steal(&state) && (goal.ending)(&model, &state) {
                                    witnesses_seen.insert(props::GOAL_WITNESS_IDS[index].to_string());
                                }
                            }
                        }
                        break;
                    }
                    let (step, after) = enabled.swap_remove(random.below(enabled.len()));
                    path.push(step);
                    state = after;
                }
            }
            (runs, states_visited, runs_ended, failures, witnesses_seen, longest_log)
        })
    }).collect();
    let (mut runs, mut states_visited, mut runs_ended, mut failures, mut witnesses_seen, mut longest_log) = (0, 0, 0, BTreeMap::new(), BTreeSet::new(), 0);
    for thread in threads {
        let (thread_runs, thread_states, thread_ended, thread_failures, thread_witnesses, thread_longest) = thread.join().expect("simulation thread");
        runs += thread_runs;
        states_visited += thread_states;
        runs_ended += thread_ended;
        longest_log = longest_log.max(thread_longest);
        for (id, failing_run) in thread_failures { failures.entry(id).or_insert(failing_run); }
        witnesses_seen.extend(thread_witnesses);
    }
    let secs = started.elapsed().as_secs_f64();
    println!("simulation: {runs} runs, {states_visited} states visited, {runs_ended} runs ended with no step enabled; depth bound {depth}; {secs:.1} s; threads {}; seed {}; longest log {longest_log} records", options.threads, options.seed);
    let how = format!(" (random simulation: {runs} runs of up to {depth} states each, seed {}), {}", options.seed, design_text(&model.config));
    let failed = |id: &str| failures.get(id).cloned();
    let reached = |id: &str| step_witness_was_reached(id) || witnesses_seen.contains(id);
    let results = report(&model, &failed, &reached, &how, false);
    RunOutcome { results, states: format!("{states_visited} visited in {runs} runs"), secs, label: format!("{}{how}", size_text(&model.config)) }
}

fn run_fair_cycle_search(model: ClaimsModel, options: &Options) -> RunOutcome {
    let started = Instant::now();
    let graph = fair::build_graph(&model, started + Duration::from_secs(options.time));
    println!("graph: {} states, {} transitions; built in {:.1} s (one thread){}", graph.state_count(), graph.transitions, started.elapsed().as_secs_f64(),
        if graph.complete { "" } else { "; STOPPED at the time limit: incomplete, no result" });
    if !graph.complete {
        let label = format!("{} (fair-cycle search stopped at the {} s limit: incomplete), {}", size_text(&model.config), options.time, design_text(&model.config));
        return RunOutcome { results: vec![("all".into(), "incomplete".into())], states: format!("> {} unique", graph.state_count()), secs: started.elapsed().as_secs_f64(), label };
    }
    let how = format!(" (fair-cycle search over the whole state graph, exhaustive), {}", design_text(&model.config));
    let mut failures = std::collections::BTreeMap::new();
    let mut witnesses_seen = std::collections::BTreeSet::new();
    for (index, goal) in props::GOALS.iter().enumerate().filter(|(index, goal)| (goal.applies)(&model) && *index != props::QUIESCENCE_GOAL) {
        if graph.goal_witness_reached(index) { witnesses_seen.insert(props::GOAL_WITNESS_IDS[index].to_string()); }
        if let Some(violation) = graph.find_violation(&model, index) {
            println!("  {}: fair set of {} states; its steps that stay in it: {:?}", goal.id, violation.size, violation.loop_steps);
            failures.insert(goal.id.to_string(), (violation.start, violation.path));
        } else {
            println!("  {}: goal false in {} states, none in a fair cycle", goal.id, graph.states_with_goal_false(index));
        }
    }
    let failed = |id: &str| failures.get(id).cloned();
    let reached = |id: &str| witnesses_seen.contains(id);
    let results = report(&model, &failed, &reached, &how, false);
    RunOutcome { results, states: format!("{} unique", graph.state_count()), secs: started.elapsed().as_secs_f64(), label: format!("{}{how}", size_text(&model.config)) }
}

/// --mode=replay --replay=FILE: takes the steps FILE lists, one per line as a trace prints them (a
/// step's `{:?}`; `#` starts a comment), from each start state in turn. Not a search: it says only
/// whether the model can take that run, and what each property says along it.
fn run_replay(model: ClaimsModel, options: &Options) -> RunOutcome {
    let started = Instant::now();
    let file = options.replay.clone().expect("--replay=FILE");
    let text = std::fs::read_to_string(&file).expect("replay file");
    let listed: Vec<String> = text.lines().map(|line| line.split('#').next().unwrap().trim().to_string()).filter(|line| !line.is_empty()).collect();
    let mut longest: Option<(usize, KernelState, Vec<(Step, KernelState)>)> = None;
    let mut possible = Vec::new();
    for (start_index, start) in model.start_states().into_iter().enumerate() {
        let (mut state, mut path) = (start.clone(), vec![]);
        for wanted in &listed {
            possible.clear();
            model.possible_steps(&state, &mut possible);
            let Some((step, after)) = possible.iter().find_map(|&step| (format!("{step:?}") == *wanted).then(|| model.state_after(&state, step).map(|after| (step, after))).flatten()) else { break };
            path.push((step, after.clone()));
            state = after;
        }
        if longest.as_ref().is_none_or(|best| path.len() > best.2.len()) { longest = Some((start_index, start, path)) }
        if longest.as_ref().unwrap().2.len() == listed.len() { break }
    }
    let (start_index, start, path) = longest.expect("a start state");
    let took_every_step = path.len() == listed.len();
    println!("replay: {file}: {} steps listed; from start state {start_index} the model takes {}", listed.len(), path.len());
    println!("    from: {}", describe_state(&model, &start).trim_start());
    let mut failures: Vec<(String, usize)> = vec![];
    let note_failures = |state: &KernelState, failures: &mut Vec<(String, usize)>, place: usize| {
        for property in props::PROPERTIES.iter().chain(props::DIAGNOSTICS).filter(|property| (property.applies)(&model)) {
            if !(property.holds)(&model, state) && !failures.iter().any(|failure| failure.0 == property.id) {
                failures.push((property.id.to_string(), place))
            }
        }
    };
    note_failures(&start, &mut failures, 0);
    for (place, (step, after)) in path.iter().enumerate() {
        println!("    {:>2}. {step:?}", place + 1);
        note_failures(after, &mut failures, place + 1);
    }
    let last = path.last().map_or(start.clone(), |(_, after)| after.clone());
    print!("{}", describe_state(&model, &last));
    if !took_every_step {
        possible.clear();
        model.possible_steps(&last, &mut possible);
        println!("    step {} not enabled: {}", path.len() + 1, listed[path.len()]);
        for step in possible.iter().filter(|&&step| model.state_after(&last, step).is_some()) { println!("      enabled: {step:?}") }
    }
    let run_ended = model.run_ends_at(&last);
    println!("    the last state {} (no step but a client's second round enabled)", if run_ended { "ends the run" } else { "does not end the run" });
    println!("    pending {:#b}, excused {:#b}, again {:?}", last.still_retried, last.excused, last.second_round_from);
    let mut results = vec![("replay".to_string(), if took_every_step { "complete".to_string() } else { format!("stopped-at-step-{}", path.len() + 1) })];
    println!("properties along the run (safety and diagnostics at every state; liveness goals at the last state):");
    for property in props::PROPERTIES.iter().chain(props::DIAGNOSTICS).filter(|property| (property.applies)(&model)) {
        let failure = failures.iter().find(|failure| failure.0 == property.id);
        println!("  {:<44} {}", property.id, failure.map_or("holds along the run".to_string(), |failure| format!("false from step {}", failure.1)));
        results.push((property.id.split(' ').next().unwrap().to_string(), if failure.is_some() { "false".into() } else { "true".into() }));
    }
    if model.checks_liveness() {
        for goal in props::GOALS.iter().filter(|goal| (goal.applies)(&model)) {
            let goal_holds = (goal.goal)(&model, &last);
            println!("  {:<44} goal {} at the last state{}", goal.id, if goal_holds { "true" } else { "false" }, if run_ended { ", which ends the run" } else { "" });
            results.push((goal.id.split(' ').next().unwrap().to_string(), format!("{}{}", if goal_holds { "true" } else { "false" }, if run_ended { "-at-end" } else { "-not-ended" })));
        }
    }
    let how = format!(" (replay of {file}, {} of {} steps taken: a single run, not a search), {}", path.len(), listed.len(), design_text(&model.config));
    RunOutcome { results, states: format!("{} steps replayed", path.len()), secs: started.elapsed().as_secs_f64(), label: format!("{}{how}", size_text(&model.config)) }
}

// ------------------------------------------------------------------ the command line, and the log line

/// The static name Stateright knows a property or witness by.
fn static_id(id: &str) -> Option<&'static str> {
    props::PROPERTIES.iter().chain(props::DIAGNOSTICS).map(|property| property.id)
        .chain(props::WITNESSES.iter().map(|witness| witness.id))
        .chain(props::GOALS.iter().map(|goal| goal.id))
        .chain(props::GOAL_WITNESS_IDS)
        .find(|&known| known == id)
}

/// A 64-bit FNV-1a hash of this binary, so each log line names the model version it ran.
fn binary_hash() -> String {
    let bytes = std::env::current_exe().and_then(std::fs::read).unwrap_or_default();
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| (hash ^ byte as u64).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// The time now in UTC, from the civil-date calendar's arithmetic.
fn utc_now() -> String {
    let unix_secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, sec_of_day) = (unix_secs.div_euclid(86400), unix_secs.rem_euclid(86400));
    let shifted_days = days + 719468;
    let era = shifted_days.div_euclid(146097);
    let day_of_era = shifted_days - era * 146097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", sec_of_day / 3600, sec_of_day % 3600 / 60, sec_of_day % 60)
}

/// `many LIST FOLDER`: each run of LIST not yet printed in FOLDER, one after another, so that a list of
/// small runs waits for a slot of run.sh once. Each run is its own process, under this slot's caps.
fn run_many(list: &str, folder: &str) {
    use std::process::{Command, Stdio};
    let started = Instant::now();
    let this_binary = std::env::current_exe().expect("this binary");
    for line in std::fs::read_to_string(list).expect("the list").lines().filter(|line| !line.starts_with('#')) {
        if started.elapsed() > Duration::from_secs(13 * 60) { break }
        let (name, arguments) = line.split_once(" | ").expect("name | arguments");
        let (printout, unfinished) = (format!("{folder}/{name}.txt"), format!("{folder}/{name}.tmp"));
        if std::path::Path::new(&printout).exists() { continue }
        let output = std::fs::File::create(&unfinished).expect("a printout");
        let status = Command::new(&this_binary).arg("check").args(arguments.split_whitespace())
            .env("SM_CMD", format!("run.sh claims check {arguments}"))
            .stdout(Stdio::from(output.try_clone().expect("a printout"))).stderr(Stdio::from(output)).status().expect("a run");
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(&unfinished).and_then(|mut file| writeln!(file, "exit {}", status.code().unwrap_or(-1))).expect("the printout");
        std::fs::rename(&unfinished, &printout).expect("the printout");
        println!("{name}: exit {}", status.code().unwrap_or(-1));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("many") { return run_many(&args[1], &args[2]) }
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("usage: claims-model check [--size=<name>] [--set NAME=Value ...] [--mode=bfs|dfs|sim|replay] [--sym] [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair] [--replay=FILE] [--until-failure]");
        std::process::exit(2);
    }
    let mut config: Option<Config> = Some(config_of_size(DEFAULT_SIZE));
    let mut settings = vec![];
    let mut options = Options { mode: "bfs".into(), symmetry: false, depth: None, runs: 100_000, seed: 1, time: 600, threads: 4, replay: None, until_failure: false };
    let mut check = CheckKind::Safety;
    let mut remaining = args[1..].iter();
    while let Some(arg) = remaining.next() {
        let (flag, value) = arg.split_once('=').map(|(flag, value)| (flag, value.to_string())).unwrap_or((arg.as_str(), String::new()));
        match flag {
            "--size" => config = Some(config_of_size(&value)),
            "--set" => settings.push(if value.is_empty() { remaining.next().expect("--set NAME=Value").clone() } else { value }),
            "--mode" => options.mode = value,
            "--sym" => options.symmetry = true,
            "--depth" => options.depth = Some(value.parse().unwrap()),
            "--runs" => options.runs = value.parse().unwrap(),
            "--seed" => options.seed = value.parse().unwrap(),
            "--time" => options.time = value.parse().unwrap(),
            "--threads" => options.threads = value.parse().unwrap(),
            "--replay" => options.replay = Some(value),
            "--until-failure" => options.until_failure = true,
            "--check" => check = match value.as_str() { "safety" => CheckKind::Safety, "quiescence" => CheckKind::Quiescence, "fair" => CheckKind::Fair, _ => panic!("--check={value}") },
            _ => panic!("unknown argument {arg}"),
        }
    }
    let mut config = config.expect("a size");
    for setting in &settings { apply_setting(&mut config, setting) }
    assert!(config.fence == Fence::AtAppend || config.log_design == LogDesign::PerNodeLogSealed, "LOG_DESIGN does not apply under FENCE=RecheckOwnerBeforeReply");
    config.check = check;
    let model = ClaimsModel { config };
    let binary = binary_hash();
    println!("claims-model check | {} | {} | check {:?} | mode {} | binary {binary}", size_text(&model.config), design_text(&model.config), check, options.mode);
    let outcome = if check == CheckKind::Fair {
        run_fair_cycle_search(model, &options)
    } else if options.mode == "sim" {
        run_simulation(model, &options)
    } else if options.mode == "replay" {
        run_replay(model, &options)
    } else {
        run_stateright(model, &options)
    };
    let results: Vec<String> = outcome.results.iter().map(|(id, result)| format!("{id}={result}")).collect();
    let some_fails = outcome.results.iter().any(|(_, result)| result == "FAILS");
    let some_incomplete = outcome.results.iter().any(|(_, result)| result == "incomplete");
    println!("result: {}", if some_fails { "SOME PROPERTY FAILS" } else if some_incomplete { "incomplete: no property fails in the part covered" } else { "no property fails" });
    println!("label: {}", outcome.label);
    if let Ok(path) = std::env::var("SM_LOG") {
        let line = format!("{} | {} | {} | states {} | {:.1} s | {} | binary {binary}\n", utc_now(), std::env::var("SM_CMD").unwrap_or_default(), results.join(" "), outcome.states, outcome.secs, outcome.label);
        use std::io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut file| file.write_all(line.as_bytes())).expect("SM_LOG");
    }
}
