//! Sizes, one search, and its report: what each property did, what each witness reached.
//! Only a search that finished says "checked to". A stopped search is no result.

mod model;
mod props;

use model::*;
use stateright::{Checker, Expectation, Model, Property};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A size is words joined by `-`. Each word changes `slice`, the default.
fn size(name: &str) -> Config {
    let mut config = Config {
        size: name.to_string(),
        nodes: 2,
        spares: 0,
        actors: 2,
        changes: 1,
        change_tries: 2,
        moves: 1,
        reads: 1,
        steals: 2,
        crashes: 1,
        handoffs: 1,
        design: Design::AcksOrTakeover,
        drop_old_rules_tail: false,
        settle_fenced_writes: false,
        slow_reply: false,
        plant: None,
    };
    for word in name.split('-') {
        match word {
            "slice" => {}
            // One steal: about an eighth of the states, for comparing candidates and running plants.
            "small" => config.steals = 1,
            // One node: a pointer swap with a drain. Its restart is a new life, so two ids.
            "one" => {
                config.nodes = 2;
                config.spares = 1;
                config.steals = 0;
                config.handoffs = 0;
            }
            "n3" => config.nodes = 3,
            "spare" => {
                config.nodes += 1;
                config.spares = 1;
            }
            "g" => config.actors = 3,
            "two" => {
                config.changes = 2;
                config.change_tries = 3;
            }
            "m2" => config.moves = 2,
            "r2" => config.reads = 2,
            "slow" => config.slow_reply = true,
            other => panic!("unknown size word {other}"),
        }
    }
    config
}

fn is_on(value: &str) -> bool {
    matches!(value, "on" | "true" | "1")
}

fn set(config: &mut Config, name_and_value: &str) {
    let (name, value) = name_and_value.split_once('=').expect("--set NAME=Value");
    let number = || value.parse::<u8>().expect("a number");
    match name {
        "DESIGN" => {
            config.design = match value {
                "AcksOrTakeover" => Design::AcksOrTakeover,
                "AcksOrLeaseLapse" => Design::AcksOrLeaseLapse,
                "AcksOrRevocationFlag" => Design::AcksOrRevocationFlag,
                "VersionAtReply" => Design::VersionAtReply,
                _ => panic!("unknown DESIGN {value}"),
            }
        }
        "PLANT" => {
            config.plant = Some(match value {
                "AdoptStoredChange" => Plant::AdoptStoredChange,
                "PublishBeforeCheck" => Plant::PublishBeforeCheck,
                "AckWithoutDrain" => Plant::AckWithoutDrain,
                "ServeWithoutReadingPointer" => Plant::ServeWithoutReadingPointer,
                "CountWithoutSnapshot" => Plant::CountWithoutSnapshot,
                "CountOwnerWithoutAck" => Plant::CountOwnerWithoutAck,
                "ReplyWithoutOwnerCheck" => Plant::ReplyWithoutOwnerCheck,
                "ReplyBeforeStored" => Plant::ReplyBeforeStored,
                "ReadJoinsPassedCheck" => {
                    config.slow_reply = true;
                    Plant::ReadJoinsPassedCheck
                }
                "HandOffWithWriteOnTheWay" => Plant::HandOffWithWriteOnTheWay,
                "AnswerBeforePublish" => Plant::AnswerBeforePublish,
                _ => panic!("unknown PLANT {value}"),
            })
        }
        "DROP_OLD_RULES_TAIL" => config.drop_old_rules_tail = is_on(value),
        "SETTLE_FENCED_WRITES" => config.settle_fenced_writes = is_on(value),
        "MOVES" => config.moves = number(),
        "READS" => config.reads = number(),
        "STEALS" => config.steals = number(),
        "CRASHES" => config.crashes = number(),
        "HANDOFFS" => config.handoffs = number(),
        _ => panic!("unknown constant {name}"),
    }
}

fn label(config: &Config) -> String {
    let mut text = format!(
        "{} ({} nodes, {} spare, {} actors, {} change, {} tries, {} moves, {} reads, {} steals, {} crashes, {} handoffs), {:?}",
        config.size,
        config.nodes,
        config.spares,
        config.actors,
        config.changes,
        config.change_tries,
        config.moves,
        config.reads,
        config.steals,
        config.crashes,
        config.handoffs,
        config.design
    );
    if config.drop_old_rules_tail {
        text += ", DROP_OLD_RULES_TAIL";
    }
    if config.settle_fenced_writes {
        text += ", SETTLE_FENCED_WRITES";
    }
    if config.slow_reply {
        text += ", slow reply";
    }
    if let Some(plant) = config.plant {
        text += &format!(", PLANT={plant:?}");
    }
    text
}

fn utc_now() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, rest) = (seconds.div_euclid(86400), seconds.rem_euclid(86400));
    let shifted = days + 719468;
    let era = shifted.div_euclid(146097);
    let day_of_era = shifted - era * 146097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// One line per step of a run, then what the bucket and the nodes hold after it. In a restore,
/// `3:0!` is record 3, decided under change 0, and `!` marks it as landed late.
fn show_run(model: &BarrierOnHost, states: &[State], steps: &[Step]) {
    for (index, step) in steps.iter().enumerate() {
        let what = match *step {
            Step::StoreReceive { upload } | Step::LoseUpload { upload } => format!(" {:?}", states[index].wire[upload]),
            _ => String::new(),
        };
        println!("    {:>2}. {step:?}{what}", index + 1);
        let after = &states[index + 1];
        let actors: Vec<String> = (0..model.config.actors)
            .map(|actor| {
                let list: Vec<String> = model
                    .restore(after, actor, 0)
                    .iter()
                    .map(|record| format!("{}:{}{}", record.id, record.rules, if record.late { "!" } else { "" }))
                    .collect();
                let bucket = &after.actors[actor];
                format!("a{actor} owner {:?} epoch {} restore [{}]", bucket.owner, bucket.epoch, list.join(" "))
            })
            .collect();
        let nodes: Vec<String> = after
            .nodes
            .iter()
            .map(|node| format!("{}{}/{}", if node.up { "" } else { "down " }, node.adopted, node.acked))
            .collect();
        println!(
            "        {}; pointer {}; answered {}; adopted/acked {}",
            actors.join("; "),
            after.pointer,
            after.answered,
            nodes.join(" ")
        );
    }
}

/// Stateright keeps the last failing state it meets, so its runs are long. This searches again,
/// breadth first on one thread, and stops at the first state that fails, or that reaches a
/// witness: a shortest run. It keeps fingerprints, not states, so the search fits in memory.
fn shortest_run(model: &BarrierOnHost, id: &str) -> (Vec<State>, Vec<Step>) {
    let property = model.properties().into_iter().find(|property| property.name == id).expect("a property");
    let stop_when = !matches!(property.expectation, Expectation::Always);
    let init = model.init_states().remove(0);
    let mut came_from: HashMap<u64, Option<(u64, Step)>> = HashMap::from([(fingerprint(&init), None)]);
    let mut queue = VecDeque::from([init.clone()]);
    while let Some(state) = queue.pop_front() {
        let print = fingerprint(&state);
        if (property.condition)(model, &state) == stop_when {
            let mut steps = vec![];
            let mut at = print;
            while let Some((before, step)) = came_from[&at] {
                steps.push(step);
                at = before;
            }
            steps.reverse();
            let mut states = vec![init];
            for step in &steps {
                let next = model.next_state(states.last().expect("a state"), *step).expect("the step runs");
                states.push(next);
            }
            return (states, steps);
        }
        for step in steps_from(model, &state) {
            if let Some(next) = model.next_state(&state, step) {
                let next_print = fingerprint(&next);
                if !came_from.contains_key(&next_print) {
                    came_from.insert(next_print, Some((print, step)));
                    queue.push_back(next);
                }
            }
        }
    }
    panic!("no run reaches {id}");
}

fn fingerprint(state: &State) -> u64 {
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    hasher.finish()
}

fn steps_from(model: &BarrierOnHost, state: &State) -> Vec<Step> {
    let mut steps = Vec::new();
    model.actions(state, &mut steps);
    steps
}

/// L-7 reads "every run ends" from this: depth first, it looks for a state that reaches itself.
/// It returns the states searched, and whether one did. One thread, fingerprints only.
fn some_state_reaches_itself(model: &BarrierOnHost) -> (usize, bool) {
    let init = model.init_states().remove(0);
    let mut finished = HashSet::new();
    let mut on_path = HashSet::from([fingerprint(&init)]);
    let first_steps = steps_from(model, &init);
    let mut path = vec![(init, first_steps)];
    while let Some(top) = path.len().checked_sub(1) {
        let Some(step) = path[top].1.pop() else {
            let print = fingerprint(&path[top].0);
            on_path.remove(&print);
            finished.insert(print);
            path.pop();
            continue;
        };
        let Some(next) = model.next_state(&path[top].0, step) else { continue };
        let print = fingerprint(&next);
        if on_path.contains(&print) {
            return (finished.len(), true);
        }
        if !finished.contains(&print) {
            on_path.insert(print);
            let steps = steps_from(model, &next);
            path.push((next, steps));
        }
    }
    (finished.len(), false)
}

/// One line for runs.log, which `run.sh` names.
fn log_line(args: &[String], results: &str, states: usize, seconds: f64, label: &str) {
    let Ok(path) = std::env::var("SM_LOG") else { return };
    let command = std::env::var("SM_CMD").unwrap_or_else(|_| args.join(" "));
    let line = format!("{} | {command} | {results} | states {states} | {seconds:.1} s | {label}\n", utc_now());
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("SM_LOG");
    file.write_all(line.as_bytes()).expect("SM_LOG write");
}

/// `batch --list=<file> --out=<folder>`: one run slot for several checks. Each line of the file is
/// a name and a check's arguments; each check runs as its own process, its output in <name>.txt.
fn batch(args: &[String]) {
    let option = |name: &str| args.iter().find_map(|arg| arg.strip_prefix(&format!("--{name}=")).map(str::to_string));
    let list = std::fs::read_to_string(option("list").expect("--list")).expect("the list");
    let out = option("out").expect("--out");
    for line in list.lines().filter(|line| !line.trim().is_empty()) {
        let mut words = line.split_whitespace();
        let name = words.next().expect("a name");
        let check: Vec<&str> = words.collect();
        let file = std::fs::File::create(format!("{out}/{name}.txt")).expect("an output file");
        let status = std::process::Command::new(std::env::current_exe().expect("this program"))
            .arg("check")
            .args(&check)
            .env("SM_CMD", format!("batch {name}: {}", check.join(" ")))
            .stdout(file.try_clone().expect("an output file"))
            .stderr(file)
            .status()
            .expect("the check runs");
        println!("{name}: {status}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("batch") {
        batch(&args);
        return;
    }
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("usage: barrier-on-host-model check --size=<words> [--set NAME=Value ...] [--mode=bfs|dfs] [--check=cycles] [--show=<property or witness>] [--time=S] [--threads=N]");
        std::process::exit(2);
    }
    let option = |name: &str| args.iter().find_map(|arg| arg.strip_prefix(&format!("--{name}=")).map(str::to_string));
    let mut config = size(&option("size").unwrap_or_else(|| "slice".into()));
    for index in 0..args.len() {
        if args[index] == "--set" {
            set(&mut config, &args[index + 1]);
        }
    }
    let mode = option("mode").unwrap_or_else(|| "bfs".into());
    let time_limit = option("time").map_or(1100, |value| value.parse::<u64>().expect("--time"));
    let threads = option("threads").map_or(4, |value| value.parse::<usize>().expect("--threads"));
    let label = label(&config);
    println!("barrier-on-host-model check | mode {mode} | {label}");

    let start = Instant::now();
    let report_model = BarrierOnHost { config: config.clone() };
    if option("check").as_deref() == Some("cycles") {
        let (states, reaches_itself) = some_state_reaches_itself(&report_model);
        let verdict = if reaches_itself { "a state reaches itself" } else { "no state reaches itself" };
        let seconds = start.elapsed().as_secs_f64();
        println!("{verdict}: {states} states searched in {seconds:.1} s, one thread; every run ends: {}", !reaches_itself);
        log_line(&args, verdict, states, seconds, &label);
        return;
    }
    if let Some(id) = option("show") {
        let (states_on_run, steps) = shortest_run(&report_model, &id);
        println!("  {id}: a shortest run, {} steps:", steps.len());
        show_run(&report_model, &states_on_run, &steps);
        return;
    }
    let builder = BarrierOnHost { config: config.clone() }.checker().threads(threads).timeout(Duration::from_secs(time_limit));
    let mut checker: Box<dyn Checker<BarrierOnHost>> =
        if mode == "dfs" { Box::new(builder.spawn_dfs()) } else { Box::new(builder.spawn_bfs()) };
    let mut last_note = 0;
    while !checker.is_done() {
        std::thread::sleep(Duration::from_millis(100));
        let elapsed = start.elapsed().as_secs();
        if elapsed >= last_note + 60 {
            last_note = elapsed;
            eprintln!("  .. {elapsed} s: {} unique states", checker.unique_state_count());
        }
    }
    for handle in checker.handles() {
        handle.join().expect("checker thread");
    }
    let seconds = start.elapsed().as_secs_f64();
    let finished = seconds < time_limit as f64 - 0.5;
    let states = checker.unique_state_count();
    println!(
        "states: {states} unique; {seconds:.1} s; threads {threads}; max depth {}{}",
        checker.max_depth(),
        if finished { "" } else { "; STOPPED at the time limit: no result" }
    );

    let properties = report_model.properties();
    let discovered: HashSet<&str> =
        properties.iter().map(|property| property.name).filter(|name| checker.discovery(name).is_some()).collect();
    drop(checker);

    let mut results = vec![];
    println!("properties:");
    let is_promise = |property: &&Property<BarrierOnHost>| matches!(property.expectation, Expectation::Always);
    for id in properties.iter().filter(is_promise).map(|property| property.name) {
        if discovered.contains(id) {
            let (states_on_run, steps) = shortest_run(&report_model, id);
            println!("  {id}: FAILS at {}; a shortest run, {} steps:", config.size, steps.len());
            show_run(&report_model, &states_on_run, &steps);
            results.push(format!("{id}=FAILS({})", steps.len()));
        } else if !finished {
            println!("  {id}: no result, the search stopped");
            results.push(format!("{id}=stopped"));
        } else {
            println!("  {id}: checked to {label}");
            results.push(format!("{id}=checked"));
        }
    }
    println!("witnesses:");
    for witness in properties.iter().filter(|property| !is_promise(property)).map(|property| property.name) {
        let reached = discovered.contains(witness);
        println!("  {} {witness}", if reached { "reached    " } else { "NOT REACHED" });
        results.push(format!("{witness}={}", if reached { "reached" } else { "unreached" }));
    }
    println!("total {seconds:.1} s");
    log_line(&args, &results.join(" "), states, seconds, &label);
}
