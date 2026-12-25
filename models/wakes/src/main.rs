//! A wake: a person's readable changes, sent to the address they gave (S-DOOR-14, S-WORK-07). `../kernel/stateright/small`
//! gives it `check`, `races` and `rules`. `cycles` is its own, as `barrier-on-host-asks-held`'s is: its liveness properties
//! read what holds at rest, which is exact only where every run ends, and this shows that.

mod model;
mod props;

use small::Small;
use stateright::Model;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::time::Instant;

fn print_of(state: &model::State) -> u64 {
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    hasher.finish()
}

/// Depth first, on one thread, from every start, it looks for a state that reaches itself. It returns the states searched,
/// and whether one did.
fn some_state_reaches_itself(model: &model::Wakes) -> (usize, bool) {
    let steps_from = |state: &model::State| {
        let mut steps = Vec::new();
        model.actions(state, &mut steps);
        steps
    };
    let mut finished = HashSet::new();
    for start in model.init_states() {
        if finished.contains(&print_of(&start)) {
            continue;
        }
        let mut on_path = HashSet::from([print_of(&start)]);
        let first = steps_from(&start);
        let mut path = vec![(start, first)];
        while let Some((state, steps)) = path.last_mut() {
            let Some(step) = steps.pop() else {
                let print = print_of(state);
                on_path.remove(&print);
                finished.insert(print);
                path.pop();
                continue;
            };
            let Some(next) = model.next_state(state, step) else {
                continue;
            };
            let print = print_of(&next);
            if on_path.contains(&print) {
                return (finished.len(), true);
            }
            if !finished.contains(&print) {
                on_path.insert(print);
                let steps = steps_from(&next);
                path.push((next, steps));
            }
        }
    }
    (finished.len(), false)
}

/// `cycles [--size=NAME] [--set NAME=N ...]`: one line to `SM_LOG`, in `small`'s form, with one word, `every_run_ends`.
fn cycles(args: &[String]) {
    let size = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--size="))
        .unwrap_or("default");
    let sets: Option<Vec<(String, u32)>> = args
        .iter()
        .filter(|arg| !arg.starts_with("--"))
        .map(|arg| {
            arg.split_once('=')
                .and_then(|(name, number)| Some((name.into(), number.parse().ok()?)))
        })
        .collect();
    let Some(model) = sets.and_then(|sets| model::Wakes::at(size, &sets, None)) else {
        eprintln!("no such size or number at {size}");
        std::process::exit(2);
    };
    let text = model.describe();
    println!("{} cycles | {text}", model::Wakes::title());
    let started = Instant::now();
    let (states, reaches_itself) = some_state_reaches_itself(&model);
    let secs = started.elapsed().as_secs_f64();
    let word = if reaches_itself { "FAILS" } else { "holds" };
    println!("every_run_ends {word}: {states} states searched, {secs:.1} s, one thread");
    let command = std::env::var("SM_CMD").unwrap_or_else(|_| args.join(" "));
    let now = std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output();
    let now = now
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .unwrap_or_default();
    let label = format!("checked to {text} (DFS, one thread)");
    let line = format!(
        "{} | {command} | every_run_ends={word} | states {states} unique | {secs:.1} s | {label}\n",
        now.trim()
    );
    if let Ok(path) = std::env::var("SM_LOG")
        && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("cycles") {
        cycles(&args[1..]);
        return;
    }
    small::run::<model::Wakes>();
}
