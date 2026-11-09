//! What the models beside the kernel's share: one command line, one search and one line of results, so each
//! model holds only its state, its steps, its rules and its properties.
//!
//! ```text
//! <model> check [--size=NAME] [--set NAME=N ...] [--without=RULE] [--mode=bfs|dfs] [--threads=N] [--time=S] [--stop=NAME]
//! <model> races [--race=RULE]
//! <model> rules
//! ```
//!
//! `check` searches a size to the end, and appends one line to the file `SM_LOG` names:
//! `<time> | <SM_CMD> | name=word ... | states <unique> unique | <seconds> s | <label>`. The word is `holds` or `FAILS` for a
//! property and `reached` or `not-reached` for a witness, and a search a limit stopped says `no-result`.
//!
//! `races` takes each rule out in turn, looks for the shortest run that breaks what the rule is said to keep, and prints it.
//! A rule whose removal breaks nothing it names is not as required, and the run says so. Each is one thread, so its run is
//! the same each time.

use stateright::{Checker, Expectation, Model, Property};
use std::collections::{HashMap, VecDeque};
use std::fmt::Debug;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::time::{Duration, Instant};

/// One rule of a model: what it says, where SPEC says it, what must fail without it, and at which size that shows.
pub struct Rule {
    pub name: &'static str,
    pub entry: &'static str,
    pub says: &'static str,
    /// The properties of which at least one must fail with this rule gone.
    pub breaks: &'static [&'static str],
    pub size: &'static str,
}

/// A model, as this crate runs it.
pub trait Small: Model + Clone + Send + Sync + 'static
where
    Self::State: Clone + Debug + Hash + PartialEq + Send + Sync + 'static,
    Self::Action: Clone + Debug + PartialEq + Send + Sync + 'static,
{
    /// The model's name, as `SM_LOG`'s line and its usage say it.
    fn title() -> &'static str;
    /// Its rules, each removable.
    fn rules() -> &'static [Rule];
    /// The model at this named size, with these numbers set and without this rule, or `None` if no such size.
    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self>;
    /// What this size holds, for the label: every bound the result rests on.
    fn describe(&self) -> String;
}

fn name_of<M: Model>(property: &Property<M>) -> &'static str {
    property.name.split_whitespace().next().unwrap_or(property.name)
}

fn utc_now() -> String {
    let out = std::process::Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output();
    out.ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default().trim().to_string()
}

fn log_run(results: &str, states: usize, secs: f64, label: &str) {
    let command = std::env::var("SM_CMD").unwrap_or_else(|_| std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let line = format!("{} | {command} | {results} | states {states} unique | {secs:.1} s | {label}\n", utc_now());
    if let Ok(path) = std::env::var("SM_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

fn print_of<S: Hash>(state: &S) -> u64 {
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    hasher.finish()
}

/// The shortest run to where this property fails or this witness is reached, and how many states it took.
pub fn shortest_run<M>(model: &M, stop: &str) -> Option<(usize, Option<(Vec<M::Action>, M::State)>)>
where
    M: Model,
    M::State: Clone + Debug + Hash + PartialEq,
    M::Action: Clone + Debug,
{
    let property = model.properties().into_iter().find(|p| name_of(p) == stop)?;
    let mut parent: HashMap<u64, Option<(u64, M::Action)>> = HashMap::new();
    let mut queue = VecDeque::new();
    for start in model.init_states() {
        parent.insert(print_of(&start), None);
        queue.push_back(start);
    }
    let mut steps = vec![];
    while let Some(state) = queue.pop_front() {
        if (property.condition)(model, &state) == (property.expectation == Expectation::Sometimes) {
            let (mut run, mut at) = (vec![], print_of(&state));
            while let Some(Some((before, step))) = parent.get(&at) {
                run.push(step.clone());
                at = *before;
            }
            run.reverse();
            return Some((parent.len(), Some((run, state))));
        }
        steps.clear();
        model.actions(&state, &mut steps);
        for step in steps.drain(..) {
            if let Some(next) = model.next_state(&state, step.clone()) {
                let key = print_of(&next);
                if let std::collections::hash_map::Entry::Vacant(free) = parent.entry(key) {
                    free.insert(Some((print_of(&state), step)));
                    queue.push_back(next);
                }
            }
        }
    }
    Some((parent.len(), None))
}

fn show_run<M>(run: &[M::Action], last: &M::State)
where
    M: Model,
    M::State: Debug,
    M::Action: Debug,
{
    for (i, step) in run.iter().enumerate() {
        println!("    {:>3}. {step:?}", i + 1);
    }
    println!("    ends at: {last:?}");
}

fn search<M>(model: M, mode: &str, threads: usize, time: u64)
where
    M: Small,
    M::State: Clone + Debug + Hash + PartialEq + Send + Sync + 'static,
    M::Action: Clone + Debug + PartialEq + Send + Sync + 'static,
{
    let started = Instant::now();
    let text = model.describe();
    let properties = model.properties();
    let builder = model.checker().threads(threads).timeout(Duration::from_secs(time));
    let mut checker: Box<dyn Checker<M>> =
        if mode == "dfs" { Box::new(builder.spawn_dfs()) } else { Box::new(builder.spawn_bfs()) };
    let mut noted = 0;
    while !checker.is_done() {
        std::thread::sleep(Duration::from_millis(20));
        let seconds = started.elapsed().as_secs();
        if seconds >= noted + 30 {
            noted = seconds;
            eprintln!("  .. {seconds} s: {} unique states", checker.unique_state_count());
        }
    }
    for handle in checker.handles() {
        let _ = handle.join();
    }
    let secs = started.elapsed().as_secs_f64();
    let stopped = secs + 1.0 >= time as f64;
    let states = checker.unique_state_count();
    println!(
        "states: {states} unique, {} generated, max depth {}; {secs:.1} s; threads {threads}; {}{}",
        checker.state_count(),
        checker.max_depth(),
        mode.to_uppercase(),
        if stopped { format!(", STOPPED at the {time} s limit: no result") } else { ", exhaustive".into() }
    );
    let mut results = vec![];
    let mut vacuous = false;
    println!("properties:");
    for property in properties.iter().filter(|p| p.expectation == Expectation::Always) {
        let name = name_of(property);
        let word = match checker.discovery(property.name) {
            Some(path) => {
                println!("  {name:<72} FAILS");
                let last = path.last_state().clone();
                show_run::<M>(&path.into_actions(), &last);
                "FAILS"
            }
            None if stopped => {
                println!("  {name:<72} no result: the search stopped");
                "no-result"
            }
            None => {
                println!("  {name:<72} holds");
                "holds"
            }
        };
        results.push(format!("{name}={word}"));
    }
    println!("witnesses:");
    for property in properties.iter().filter(|p| p.expectation == Expectation::Sometimes) {
        let name = name_of(property);
        let reached = checker.discovery(property.name).is_some();
        vacuous |= !reached && !stopped;
        println!("  {name:<72} {}", if reached { "reached" } else { "NOT REACHED" });
        results.push(format!("{name}={}", if reached { "reached" } else { "not-reached" }));
    }
    let failed = results.iter().any(|r| r.ends_with("=FAILS"));
    let head = if stopped {
        "stopped, no result, at"
    } else if failed {
        "results per property (not all checked) at"
    } else if vacuous {
        "checked, with a witness not reached (vacuous there), to"
    } else {
        "checked to"
    };
    let label = format!("{head} {text} ({})", mode.to_uppercase());
    println!("label: {label}");
    log_run(&results.join(" "), states, secs, &label);
}

fn stop_at<M>(model: M, stop: &str)
where
    M: Small,
    M::State: Clone + Debug + Hash + PartialEq + Send + Sync + 'static,
    M::Action: Clone + Debug + PartialEq + Send + Sync + 'static,
{
    let started = Instant::now();
    let text = model.describe();
    let Some((states, found)) = shortest_run(&model, stop) else {
        eprintln!("--stop={stop}: no such property or witness");
        std::process::exit(2);
    };
    let secs = started.elapsed().as_secs_f64();
    let result = match &found {
        Some((run, last)) => {
            println!("{stop}: shortest run, {} steps; {states} states; {secs:.1} s", run.len());
            show_run::<M>(run, last);
            format!("{stop}=found-in-{}-steps", run.len())
        }
        None => {
            println!("{stop}: not found in {states} states; {secs:.1} s");
            format!("{stop}=not-found")
        }
    };
    let label = format!("shortest run to {stop} at {text} (BFS, one thread)");
    println!("label: {label}");
    log_run(&result, states, secs, &label);
}

fn races<M>(only: Option<&str>) -> i32
where
    M: Small,
    M::State: Clone + Debug + Hash + PartialEq + Send + Sync + 'static,
    M::Action: Clone + Debug + PartialEq + Send + Sync + 'static,
{
    let (mut ran, mut wrong) = (0, 0);
    for rule in M::rules().iter().filter(|rule| only.is_none_or(|name| name == rule.name)) {
        ran += 1;
        println!("{} ({}): {}", rule.name, rule.entry, rule.says);
        let Some(model) = M::at(rule.size, &[], Some(rule.name)) else {
            println!("  no such size as {}", rule.size);
            println!("  NOT AS REQUIRED");
            wrong += 1;
            continue;
        };
        let mut caught = false;
        for broken in rule.breaks {
            match shortest_run(&model, broken) {
                None => println!("  {broken}: no such property"),
                Some((states, Some((run, last)))) => {
                    println!("  without it at size {}: {broken} FAILS in {} steps, {states} states", rule.size, run.len());
                    show_run::<M>(&run, &last);
                    caught = true;
                    break;
                }
                Some((states, None)) => {
                    println!("  without it at size {}: {broken} holds over {states} states", rule.size);
                }
            }
        }
        if caught {
            println!("  as required");
        } else {
            println!("  NOT AS REQUIRED");
            wrong += 1;
        }
    }
    println!("{ran} races, {wrong} races not as required");
    i32::from(wrong != 0)
}

/// The whole command line of a model.
pub fn run<M>()
where
    M: Small,
    M::State: Clone + Debug + Hash + PartialEq + Send + Sync + 'static,
    M::Action: Clone + Debug + PartialEq + Send + Sync + 'static,
{
    let usage = format!(
        "usage: {0} check [--size=NAME] [--set NAME=N ...] [--without=RULE] [--mode=bfs|dfs] [--threads=N] [--time=S] [--stop=NAME]\n       {0} races [--race=RULE]\n       {0} rules",
        M::title()
    );
    let refuse = |words: &str| -> ! {
        eprintln!("{words}\n{usage}");
        std::process::exit(2);
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(what) = args.first() else { refuse("no command") };
    let (mut size, mut sets, mut without, mut mode, mut threads, mut time, mut stop, mut race) =
        ("default".to_string(), vec![], None, "bfs".to_string(), 4usize, 1200u64, None, None);
    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        if let Some(value) = arg.strip_prefix("--size=") {
            size = value.to_string();
        } else if arg == "--set" {
            let pair = rest.next().cloned().unwrap_or_default();
            let Some((name, number)) = pair.split_once('=') else { refuse("--set NAME=N") };
            let Ok(number) = number.parse() else { refuse("--set NAME=N") };
            sets.push((name.to_string(), number));
        } else if let Some(value) = arg.strip_prefix("--without=") {
            let Some(rule) = M::rules().iter().find(|rule| rule.name == value) else { refuse("no such rule") };
            without = Some(rule.name);
        } else if let Some(value) = arg.strip_prefix("--mode=") {
            mode = value.to_string();
        } else if let Some(value) = arg.strip_prefix("--threads=") {
            threads = value.parse().unwrap_or(threads);
        } else if let Some(value) = arg.strip_prefix("--time=") {
            time = value.parse().unwrap_or(time);
        } else if let Some(value) = arg.strip_prefix("--stop=") {
            stop = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--race=") {
            race = Some(value.to_string());
        } else {
            refuse(&format!("unknown argument {arg}"));
        }
    }
    match what.as_str() {
        "check" => {
            let Some(model) = M::at(&size, &sets, without) else { refuse(&format!("no such size or number at {size}")) };
            println!("{} check | {}", M::title(), model.describe());
            match stop {
                Some(stop) => stop_at(model, &stop),
                None => search(model, &mode, threads, time),
            }
        }
        "races" => std::process::exit(races::<M>(race.as_deref())),
        "rules" => {
            for rule in M::rules() {
                println!("{} | {} | {} | breaks {} at {}", rule.name, rule.entry, rule.says, rule.breaks.join(", "), rule.size);
            }
        }
        _ => refuse("no such command"),
    }
}
