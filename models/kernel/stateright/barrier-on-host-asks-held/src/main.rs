//! The barrier on a host that fences at the reply, with what it asks of the runtime as steps: the node list and a node
//! joining, a handler running across its node's adoption, and a node-local task's replies (S-CLUSTER-01, S-POLICY-04,
//! S-EVOLVE-03, S-CLUSTER-05's barrier clause). `../small` gives it `check`, `races` and `rules`. `cycles` is its own:
//! `each_change_is_eventually_answered` is exact only where no state reaches itself, and this shows that.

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

/// Depth first, on one thread, it looks for a state that reaches itself. It returns the states searched, and whether
/// one did.
fn some_state_reaches_itself(model: &model::Barrier) -> (usize, bool) {
    let steps_from = |state: &model::State| {
        let mut steps = Vec::new();
        model.actions(state, &mut steps);
        steps
    };
    let start = model.init_states().remove(0);
    let mut finished = HashSet::new();
    let mut on_path = HashSet::from([print_of(&start)]);
    let first = steps_from(&start);
    let mut path = vec![(start, first)];
    while let Some(top) = path.len().checked_sub(1) {
        let Some(step) = path[top].1.pop() else {
            let print = print_of(&path[top].0);
            on_path.remove(&print);
            finished.insert(print);
            path.pop();
            continue;
        };
        let Some(next) = model.next_state(&path[top].0, step) else {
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
    (finished.len(), false)
}

/// `cycles [--size=NAME]`: one line to `SM_LOG`, in `../small`'s form, with one word, `every_run_ends`.
fn cycles(args: &[String]) {
    let size = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--size="))
        .unwrap_or("default");
    let Some(model) = model::Barrier::at(size, &[], None) else {
        eprintln!("no such size as {size}");
        std::process::exit(2);
    };
    let text = model.describe();
    println!("{} cycles | {text}", model::Barrier::title());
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
        cycles(&args);
        return;
    }
    small::run::<model::Barrier>();
}
