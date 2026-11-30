//! timers-held-model check [--size=NAME] [--set NAME=N ...] [--mode=bfs|dfs|shortest] [--stop=ID]
//!     [--check=safety|fair] [--time=S] [--threads=N]
//!
//! Prints each property's result, the states explored, each witness reached or not and the
//! label (protocol section 6), and appends one line to the file named by SM_LOG.

mod fair;
mod model;
mod props;

use model::*;
use stateright::{Checker, Expectation, Model};
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::time::{Duration, Instant};

const ARM_1: Move = Move::Arm { due: 1 };
const ARM_2: Move = Move::Arm { due: 2 };
const CANCEL_FIRST: Move = Move::Cancel { arming: 0 };
const CANCEL_SECOND: Move = Move::Cancel { arming: 1 };
const REPLACE_FIRST: Move = Move::Replace { arming: 0, due: 2 };

/// The sizes, named in RESULTS.md. Each is protocol 4.10's LOG slice for one actor, with one crash,
/// one steal, one unload and one failed delivery. `default` has two nodes, one clock ahead of the
/// other, and a workload that reaches two live armings, a cancel, a replace and a give-up.
fn size(name: &str) -> Option<Size> {
    let base = Size {
        name: name.into(),
        offsets: vec![1, 0],
        requests: vec![ARM_1, ARM_2, REPLACE_FIRST, CANCEL_SECOND],
        max_crashes: 1,
        max_steals: 1,
        max_unloads: 1,
        max_failures: 1,
        last_time: 2,
        clients_stop_before_the_last_tick: true,
        when_next_needed: false,
    };
    let wide = vec![1, -1];
    let three = vec![1, 0, -1];
    Some(match name {
        "default" => base,
        "small" => Size { requests: vec![ARM_1], max_failures: 0, ..base },
        // The second plant round's sizes (../../plant-round-2/plants/on-host-timers.py), kept here so
        // that its plants of two armings, a replace and a cancel across a takeover run in seconds.
        "small-two" => Size { requests: vec![ARM_1, ARM_2], max_failures: 0, max_unloads: 0, ..base },
        "small-replace" => Size { requests: vec![ARM_1, REPLACE_FIRST], max_failures: 0, max_unloads: 0, ..base },
        "small-cancel" => Size { requests: vec![ARM_1, ARM_2, CANCEL_FIRST], max_failures: 0, max_unloads: 0, ..base },
        "two-armings" => Size { requests: vec![ARM_1, ARM_2], ..base },
        "wide-clocks" => Size { offsets: wide, requests: vec![ARM_1, ARM_2], last_time: 3, ..base },
        "wide-clocks-replace" => Size { offsets: wide, requests: vec![ARM_1, ARM_2, REPLACE_FIRST], last_time: 3, ..base },
        "wide-clocks-cancel" => Size { offsets: wide, requests: vec![ARM_1, ARM_2, CANCEL_FIRST], last_time: 3, ..base },
        "wide-clocks-all" => Size { offsets: wide, last_time: 3, ..base },
        "three-nodes" => Size { offsets: three, requests: vec![ARM_1, REPLACE_FIRST, CANCEL_SECOND], last_time: 3, ..base },
        "two-crashes" => Size { offsets: three, requests: vec![ARM_1, REPLACE_FIRST], max_crashes: 2, last_time: 3, ..base },
        "two-steals" => Size { max_steals: 2, requests: vec![ARM_1, REPLACE_FIRST, CANCEL_SECOND], ..base },
        _ => return None,
    })
}

fn set(c: &mut Size, kv: &str) -> Result<(), String> {
    let (k, v) = kv.split_once('=').ok_or(format!("--set {kv}: NAME=N"))?;
    if k == "TAKEOVER" {
        c.when_next_needed = v == "WhenNextNeeded";
        c.name = format!("{} + {kv}", c.name);
        return Ok(());
    }
    let v: u8 = v.parse().map_err(|_| format!("{k}: {v} is not a number"))?;
    match k {
        "MAX_CRASHES" => c.max_crashes = v,
        "MAX_STEALS" => c.max_steals = v,
        "MAX_UNLOADS" => c.max_unloads = v,
        "MAX_FAILURES" => c.max_failures = v,
        "LAST_TIME" => c.last_time = v as Time,
        "CLIENTS_STOP" => c.clients_stop_before_the_last_tick = v != 0,
        _ => return Err(format!("unknown name {k}")),
    }
    c.name = format!("{} + {kv}", c.name);
    Ok(())
}

fn size_text(c: &Size) -> String {
    format!(
        "one actor, size {} (node offsets {:?}, requests {:?}, MAX_CRASHES {}, MAX_STEALS {}, MAX_UNLOADS {}, MAX_FAILURES {}, time up to {}, client moves {}, TAKEOVER {}; fence at the reply, a Snap before the first reply, one write in flight, one timer row per actor, no Drop, no Restart, no Skew)",
        c.name, c.offsets, c.requests, c.max_crashes, c.max_steals, c.max_unloads, c.max_failures, c.last_time, if c.clients_stop_before_the_last_tick { "stop before the last tick" } else { "at any time" }, if c.when_next_needed { "WhenNextNeeded" } else { "WhenOwnerLost" }
    )
}

fn show_run(steps: &[Step], last: &State) {
    for (i, step) in steps.iter().enumerate() {
        println!("    {:>3}. {step:?}", i + 1);
    }
    println!("  now {} store: epoch {} owner {:?}", last.now, last.store.epoch, last.store.owner);
    for (e, area) in last.store.areas.iter().enumerate() {
        println!("    area {e}: snap {:?} writes {:?}", area.snap, area.writes);
    }
    println!("  restore: {:?}", last.store.restore());
    for (n, x) in last.nodes.iter().enumerate() {
        println!("  n{n}: {:?} epoch {} up {} timer {:?} offset {} in flight {:?}", x.role, x.epoch, x.up, x.timer, x.offset, x.in_flight);
    }
}

/// A breadth-first search on one thread that keeps each state's parent and stops at the first
/// state where the named property fails, or the named witness is reached, so its run is a shortest one.
fn shortest_run(m: &TimersModel, stop: &str) -> (usize, Option<(Vec<Step>, State)>) {
    let property = m.properties().into_iter().find(|p| p.name.starts_with(stop)).expect("--stop names a property");
    let print = |s: &State| {
        let mut h = DefaultHasher::new();
        s.hash(&mut h);
        h.finish()
    };
    let mut parent: HashMap<u64, Option<(u64, Step)>> = HashMap::new();
    let mut queue = VecDeque::new();
    for start in m.init_states() {
        parent.insert(print(&start), None);
        queue.push_back(start);
    }
    let mut steps = vec![];
    while let Some(s) = queue.pop_front() {
        if (property.condition)(m, &s) == (property.expectation == Expectation::Sometimes) {
            let (mut run, mut at) = (vec![], print(&s));
            while let Some(Some((before, step))) = parent.get(&at) {
                run.push(*step);
                at = *before;
            }
            run.reverse();
            return (parent.len(), Some((run, s)));
        }
        steps.clear();
        m.actions(&s, &mut steps);
        for &step in &steps {
            if let Some(t) = m.next_state(&s, step) {
                let key = print(&t);
                if let std::collections::hash_map::Entry::Vacant(e) = parent.entry(key) {
                    e.insert(Some((print(&s), step)));
                    queue.push_back(t);
                }
            }
        }
    }
    (parent.len(), None)
}

fn utc_now() -> String {
    let out = std::process::Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output();
    out.ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default().trim().to_string()
}

fn log_run(results: &str, states: &str, secs: f64, label: &str) {
    let cmd = std::env::var("SM_CMD").unwrap_or_else(|_| std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let line = format!("{} | {cmd} | {results} | states {states} | {secs:.1} s | {label}\n", utc_now());
    if let Ok(path) = std::env::var("SM_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

fn run_search(m: TimersModel, mode: &str, threads: usize, time: u64) {
    let started = Instant::now();
    let text = size_text(&m.size);
    let properties = m.properties();
    let builder = TimersModel { size: m.size.clone() }.checker().threads(threads).timeout(Duration::from_secs(time));
    let mut checker: Box<dyn Checker<TimersModel>> =
        if mode == "dfs" { Box::new(builder.spawn_dfs()) } else { Box::new(builder.spawn_bfs()) };
    let mut noted = 0;
    while !checker.is_done() {
        std::thread::sleep(Duration::from_millis(100));
        let seconds = started.elapsed().as_secs();
        if seconds >= noted + 30 {
            noted = seconds;
            eprintln!("  .. {seconds} s: {} unique states", checker.unique_state_count());
        }
    }
    for handle in checker.handles() {
        handle.join().expect("checker thread");
    }
    let secs = started.elapsed().as_secs_f64();
    let stopped = secs + 1.0 >= time as f64;
    let states = checker.unique_state_count();
    println!("states: {states} unique, {} generated, max depth {}; {secs:.1} s; threads {threads}; {}{}", checker.state_count(), checker.max_depth(), mode.to_uppercase(), if stopped { format!(", STOPPED at the {time} s limit: no result") } else { ", exhaustive".into() });
    let (mut results, mut vacuous) = (vec![], false);
    println!("properties:");
    for p in properties.iter().filter(|p| p.expectation == Expectation::Always) {
        let id = p.name.split_whitespace().next().unwrap_or(p.name);
        let verdict = match checker.discovery(p.name) {
            Some(path) => {
                println!("  {:<72} FAILS", p.name);
                let last = path.last_state().clone();
                show_run(&path.into_actions(), &last);
                "FAILS"
            }
            None if stopped => {
                println!("  {:<72} no result: the search stopped", p.name);
                "no-result"
            }
            None => {
                println!("  {:<72} holds", p.name);
                "holds"
            }
        };
        results.push(format!("{id}={verdict}"));
    }
    println!("witnesses:");
    for p in properties.iter().filter(|p| p.expectation == Expectation::Sometimes) {
        let reached = checker.discovery(p.name).is_some();
        vacuous |= !reached && !stopped;
        println!("  {:<72} {}", p.name, if reached { "reached" } else { "NOT REACHED" });
        results.push(format!("{}={}", p.name.split_whitespace().next().unwrap_or(p.name), if reached { "reached" } else { "not-reached" }));
    }
    let failed = results.iter().any(|r| r.ends_with("=FAILS"));
    let head = if stopped { "stopped, no result, at" } else if failed { "results per property (not all checked) at" } else if vacuous { "checked, with a witness not reached (vacuous there), to" } else { "checked to" };
    let label = format!("{head} {text} ({} with no symmetry reduction; L-3 as quiescence)", mode.to_uppercase());
    println!("label: {label}");
    log_run(&results.join(" "), &format!("{states} unique"), secs, &label);
}

fn run_shortest(m: TimersModel, stop: &str) {
    let started = Instant::now();
    let (states, found) = shortest_run(&m, stop);
    let secs = started.elapsed().as_secs_f64();
    let result = match &found {
        Some((run, last)) => {
            let word = if stop.starts_with("W-") { "reached" } else { "FAILS" };
            println!("{stop} {word}: shortest run, {} steps; {states} states; {secs:.1} s", run.len());
            show_run(run, last);
            format!("{stop}={word}-in-{}-steps", run.len())
        }
        None => {
            println!("{stop}: not found in {states} states; {secs:.1} s");
            format!("{stop}=not-found")
        }
    };
    let label = format!("shortest run to {stop} at {} (BFS, one thread)", size_text(&m.size));
    println!("label: {label}");
    log_run(&result, &format!("{states} unique"), secs, &label);
}

fn run_fair(m: TimersModel) {
    let started = Instant::now();
    let limit = 60_000_000;
    let how = format!("{} (exhaustive fair-cycle search, under A-1, A-2 and A-3)", size_text(&m.size));
    let graph = match fair::build(&m, limit) {
        Ok(graph) => graph,
        Err(n) => {
            println!("graph: stopped after {n} states (limit {limit}): no result");
            log_run("L-3=no-result", &format!("> {n}"), started.elapsed().as_secs_f64(), &format!("stopped, no result, at {how}"));
            return;
        }
    };
    println!("graph: {} states, {} transitions; built in {:.1} s", graph.len(), graph.transitions, started.elapsed().as_secs_f64());
    let verdict = match graph.check(&m) {
        None => {
            let reached = graph.reached_the_witness();
            println!("  L-3 a due arming eventually ends: {} ({} states have a live arming)", if reached { "holds" } else { "vacuous: witness not reached" }, graph.states_with_a_live_arming());
            println!("  W-L3 a run with a crash or a steal whose arming fires: {}", if reached { "reached" } else { "NOT REACHED" });
            if reached { "holds" } else { "vacuous" }
        }
        Some(found) => {
            println!("  L-3 FAILS under A-1, A-2, A-3 (fair set of {} states); a run to a state of it:", found.fair_set_size);
            show_run(&found.run, &found.state);
            "FAILS"
        }
    };
    let head = if verdict == "holds" { "checked to" } else { "results per property at" };
    let label = format!("{head} {how}");
    println!("label: {label}");
    log_run(&format!("L-3={verdict}"), &format!("{} (graph)", graph.len()), started.elapsed().as_secs_f64(), &label);
}

fn main() {
    let usage = "usage: timers-held-model check [--size=default|small|small-two|small-replace|small-cancel|two-armings|wide-clocks|wide-clocks-replace|wide-clocks-cancel|wide-clocks-all|three-nodes|two-crashes|two-steals] [--set NAME=N ...] [--mode=bfs|dfs|shortest] [--stop=ID] [--check=safety|fair] [--time=S] [--threads=N]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let (mut size_name, mut sets, mut mode, mut stop, mut check, mut time, mut threads) = ("default".to_string(), vec![], "bfs".to_string(), String::new(), "safety".to_string(), 1200, 4);
    let mut rest = args[1..].iter();
    while let Some(a) = rest.next() {
        let value = |prefix: &str| a.strip_prefix(prefix).map(str::to_string);
        if let Some(v) = value("--size=") {
            size_name = v;
        } else if a == "--set" {
            sets.push(rest.next().cloned().unwrap_or_default());
        } else if let Some(v) = value("--mode=") {
            mode = v;
        } else if let Some(v) = value("--stop=") {
            stop = v;
        } else if let Some(v) = value("--check=") {
            check = v;
        } else if let Some(v) = value("--time=") {
            time = v.parse().unwrap_or(time);
        } else if let Some(v) = value("--threads=") {
            threads = v.parse().unwrap_or(threads);
        } else {
            eprintln!("unknown argument {a}\n{usage}");
            std::process::exit(2);
        }
    }
    let Some(mut chosen) = size(&size_name) else {
        eprintln!("unknown size {size_name}\n{usage}");
        std::process::exit(2);
    };
    for kv in &sets {
        if let Err(e) = set(&mut chosen, kv) {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
    println!("timers-held-model check | {}", size_text(&chosen));
    let m = TimersModel { size: chosen };
    match (check.as_str(), mode.as_str()) {
        ("fair", _) => run_fair(m),
        (_, "shortest") => run_shortest(m, &stop),
        (_, "bfs" | "dfs") => run_search(m, &mode, threads, time),
        _ => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    }
}
