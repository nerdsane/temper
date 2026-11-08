//! log-model check [--size=NAME] [--set NAME=N ...] [--mode=bfs|dfs|shortest] [--stop=ID]
//!     [--time=S] [--threads=N]
//!
//! Prints each property's result, the states explored, each witness reached or not and the
//! label (protocol section 6), and appends one line to the file named by SM_LOG.

mod model;
mod props;

use model::*;
use stateright::{Checker, Expectation, Model};
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::time::{Duration, Instant};

/// The sizes, named in RESULTS.md. `two-nodes` is protocol 4.10's LOG slice for one actor: two
/// nodes, two client keys, one crash, one steal and one drop. `default` adds a third node, so a
/// takeover can race a second takeover.
fn size(name: &str) -> Option<Size> {
    let base = Size { name: name.into(), nodes: 3, keys: 2, max_crashes: 1, max_steals: 1, max_drops: 1, max_reads: 1, max_unloads: 1 };
    Some(match name {
        "default" => base,
        "two-nodes" => Size { nodes: 2, ..base },
        "small" => Size { nodes: 2, keys: 1, max_drops: 0, max_unloads: 0, ..base },
        "two-crashes" => Size { nodes: 2, max_crashes: 2, ..base },
        "two-steals" => Size { nodes: 2, max_steals: 2, max_crashes: 0, ..base },
        "three-keys" => Size { nodes: 2, keys: 3, ..base },
        _ => return None,
    })
}

fn set(c: &mut Size, kv: &str) -> Result<(), String> {
    let (k, v) = kv.split_once('=').ok_or(format!("--set {kv}: NAME=N"))?;
    let v: u8 = v.parse().map_err(|_| format!("{k}: {v} is not a number"))?;
    match k {
        "NODES" => c.nodes = v,
        "KEYS" => c.keys = v,
        "MAX_CRASHES" => c.max_crashes = v,
        "MAX_STEALS" => c.max_steals = v,
        "MAX_DROPS" => c.max_drops = v,
        "MAX_READS" => c.max_reads = v,
        "MAX_UNLOADS" => c.max_unloads = v,
        _ => return Err(format!("unknown name {k}")),
    }
    c.name = format!("{} + {kv}", c.name);
    Ok(())
}

fn size_text(c: &Size) -> String {
    format!(
        "one actor, size {} (NODES {}, KEYS {}, MAX_CRASHES {}, MAX_STEALS {}, MAX_DROPS {}, MAX_READS {}, MAX_UNLOADS {}, WINDOW none, no clock read; fence at the reply, a Snap before the first reply, one write in flight)",
        c.name, c.nodes, c.keys, c.max_crashes, c.max_steals, c.max_drops, c.max_reads, c.max_unloads
    )
}

fn show_run(steps: &[Step], last: &State) {
    for (i, step) in steps.iter().enumerate() {
        println!("    {:>3}. {step:?}", i + 1);
    }
    println!("  store: epoch {} owner {:?}", last.store.epoch, last.store.owner);
    for (e, area) in last.store.areas.iter().enumerate() {
        println!("    area {e}: snap {:?} writes {:?}", area.snap, area.writes);
    }
    println!("  restore: {:?}", last.store.restore());
    println!("  receipts: {:?}  reads: {:?}", last.receipts, last.read_answers);
}

/// A breadth-first search on one thread that keeps each state's parent and stops at the first
/// state where the named property fails, or the named witness is reached, so its run is a shortest one.
fn shortest_run(m: &LogModel, stop: &str) -> (usize, Option<(Vec<Step>, State)>) {
    let property = m.properties().into_iter().find(|p| p.name.starts_with(stop)).expect("--stop names a property");
    let print = |s: &State| {
        let mut h = DefaultHasher::new();
        s.hash(&mut h);
        h.finish()
    };
    let start = m.init_states().remove(0);
    let mut parent: HashMap<u64, Option<(u64, Step)>> = [(print(&start), None)].into();
    let mut queue = VecDeque::from([start]);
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

fn run_search(m: LogModel, mode: &str, threads: usize, time: u64) {
    let started = Instant::now();
    let text = size_text(&m.size);
    let properties = m.properties();
    let builder = LogModel { size: m.size.clone() }.checker().threads(threads).timeout(Duration::from_secs(time));
    let mut checker: Box<dyn Checker<LogModel>> =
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
    let mut results = vec![];
    let mut vacuous = false;
    println!("properties:");
    for p in properties.iter().filter(|p| p.expectation == Expectation::Always) {
        let id = p.name.split_whitespace().next().unwrap_or(p.name);
        let verdict = match checker.discovery(p.name) {
            Some(path) => {
                println!("  {:<72} FAILS{}", p.name, if props::EXPECTED_TO_FAIL.contains(&p.name) { " (a check of the seam's words, not a protocol property)" } else { "" });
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
    let label = format!("{head} {text} ({} with no symmetry reduction)", mode.to_uppercase());
    println!("label: {label}");
    log_run(&results.join(" "), &format!("{states} unique"), secs, &label);
}

fn run_shortest(m: LogModel, stop: &str) {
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

fn main() {
    let usage = "usage: log-model check [--size=default|two-nodes|small|two-crashes|two-steals|three-keys] [--set NAME=N ...] [--mode=bfs|dfs|shortest] [--stop=ID] [--time=S] [--threads=N]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let (mut size_name, mut sets, mut mode, mut stop, mut time, mut threads) = ("default".to_string(), vec![], "bfs".to_string(), String::new(), 1200, 4);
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
    println!("log-model check | {}", size_text(&chosen));
    let m = LogModel { size: chosen };
    match mode.as_str() {
        "shortest" => run_shortest(m, &stop),
        "bfs" | "dfs" => run_search(m, &mode, threads, time),
        _ => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    }
}
