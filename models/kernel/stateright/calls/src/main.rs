//! calls-model check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim|shortest] [--stop=ID] [--sym]
//!     [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
//!
//! Prints each property's result, the states explored, each witness reached or not, and
//! the label (protocol section 6), and appends one line to the file named by SM_LOG.

mod fair;
mod model;
mod props;

use model::*;
use stateright::{Checker, Model};
use std::io::Write;
use std::time::{Duration, Instant};

const D: Decl = Decl { name: "d", keys: true, query: true, amo: false };
const D_S1: Decl = Decl { name: "d", keys: true, query: false, amo: false };
const D1: Decl = Decl { name: "d1", keys: false, query: false, amo: true };

/// The sizes, named in RESULTS.md. `slice` is protocol 4.10's CALL slice with the S2
/// constants b uses; `slice-s1` the same with S1's.
fn size(name: &str) -> Result<Cfg, String> {
    let mut c = Cfg {
        size: name.into(),
        nodes: 2,
        dests: vec![D, D1],
        calls: vec![0, 1],
        call_tries: 3,
        max_crashes: 1,
        max_steals: 1,
        max_fences: 0,
        max_drops: 1,
        max_lapses: 1,
        start_empty: false,
        outside_call: OutsideCall::default(),
        call_unknown: CallUnknown::default(),
        takeover: Takeover::default(),
        log_design: LogDesign::default(),
        check: Check::Safety,
    };
    let d3 = vec![0, 0, 1];
    match name {
        "slice" => {}
        "slice-s1" => (c.dests, c.calls, c.call_tries) = (vec![D_S1], vec![0], 2),
        "slice-d" => c.calls = vec![0],
        "slice-d1" => c.calls = vec![1],
        "slice-t2" => c.call_tries = 2,
        "n3-d" => (c.nodes, c.calls) = (3, vec![0]),
        "n3-d1" => (c.nodes, c.calls) = (3, vec![1]),
        "e4-d" => (c.nodes, c.calls, c.max_crashes, c.max_drops) = (3, vec![0], 2, 2),
        "e4-d1" => (c.nodes, c.calls, c.max_crashes, c.max_drops) = (3, vec![1], 2, 2),
        "e4-s1" => (c.dests, c.calls, c.call_tries, c.max_crashes) = (vec![D_S1], vec![0], 2, 2),
        "e4-n2" => (c.calls, c.max_crashes, c.max_lapses) = (vec![0], 2, 0),
        "e3" => c.calls = d3,
        "target" => (c.nodes, c.calls, c.max_crashes, c.max_drops) = (3, d3, 2, 2),
        _ => return Err(format!("unknown size {name}")),
    }
    Ok(c)
}

fn set(c: &mut Cfg, kv: &str) -> Result<(), String> {
    let (k, v) = kv.split_once('=').ok_or(format!("--set {kv}: NAME=Value"))?;
    let n = || v.parse::<u8>().map_err(|_| format!("{k}: {v} is not a number"));
    let bad = || format!("{k}: unknown value {v}");
    match k {
        "OUTSIDE_CALL" => c.outside_call = match v { "KernelAfterConfirm" => OutsideCall::KernelAfterConfirm, "FromHandlerCode" => OutsideCall::FromHandlerCode, _ => return Err(bad()) },
        "CALL_UNKNOWN" => c.call_unknown = match v { "StaysUnknown" => CallUnknown::StaysUnknown, "FailureAtTimeout" => CallUnknown::FailureAtTimeout, _ => return Err(bad()) },
        "TAKEOVER" => c.takeover = match v { "WhenOwnerLost" => Takeover::WhenOwnerLost, "WhenNextNeeded" => Takeover::WhenNextNeeded, _ => return Err(bad()) },
        "LOG_DESIGN" => c.log_design = match v { "PerNodeLogSealed" => LogDesign::PerNodeLogSealed, "ZoneFollowers" => LogDesign::ZoneFollowers, "Raft" => LogDesign::Raft, _ => return Err(bad()) },
        "NODES" => c.nodes = n()?,
        "CALL_TRIES" => c.call_tries = n()?,
        "MAX_CRASHES" => c.max_crashes = n()?,
        "MAX_STEALS" => c.max_steals = n()?,
        "MAX_FENCES" => c.max_fences = n()?,
        "MAX_DROPS" => c.max_drops = n()?,
        "MAX_LAPSES" => c.max_lapses = n()?,
        "START" => c.start_empty = match v { "Empty" => true, "Holder" => false, _ => return Err(bad()) },
        "CALLS" => {
            c.calls = v.split(',').map(|x| c.dests.iter().position(|d| d.name == x).map(|i| i as u8).ok_or(bad())).collect::<Result<_, _>>()?
        }
        _ => return Err(format!("unknown name {k}")),
    }
    c.size = format!("{} + {kv}", c.size);
    Ok(())
}

fn size_text(c: &Cfg) -> String {
    let dests: Vec<String> = c.dests.iter().map(|d| {
        let mut v = vec![];
        if d.keys { v.push("honours keys") }
        if d.query { v.push("has a status query") }
        if d.amo { v.push("at most once") }
        format!("{}: {}", d.name, if v.is_empty() { "declares nothing".into() } else { v.join(", ") })
    }).collect();
    let mut keys = vec!["k0 Create(B)".to_string()];
    keys.extend(c.calls.iter().enumerate().map(|(i, &d)| format!("k{} Call(B, {})", i + 1, c.dests[d as usize].name)));
    let fences = if c.log_design == LogDesign::PerNodeLogSealed { format!(", MAX_FENCES {}", c.max_fences) } else { String::new() };
    let start = if c.start_empty { "start at 3.9 with k0 a request" } else { "start with n0 Holder of b at epoch 1, loaded and leased, k0 committed" };
    format!(
        "the CALL slice (b and DESTS), size {} (NODES {}, DESTS {{{}}}, KEYS {{{}}}, CALL_TRIES {}, MAX_CRASHES {}, MAX_STEALS {}{fences}, MAX_DROPS {}, MAX_LAPSES {}, WINDOW none, no clock read but the lease; cuts: {start}; MAX_BATCH 1 with stage sending its own Append)",
        c.size, c.nodes, dests.join("; "), keys.join(", "), c.call_tries, c.max_crashes, c.max_steals, c.max_drops, c.max_lapses,
    )
}

fn design_text(c: &Cfg) -> String {
    let mut sw = vec![];
    if c.outside_call != OutsideCall::default() { sw.push(format!("OUTSIDE_CALL={:?}", c.outside_call)) }
    if c.call_unknown != CallUnknown::default() { sw.push(format!("CALL_UNKNOWN={:?}", c.call_unknown)) }
    if c.takeover != Takeover::default() { sw.push(format!("TAKEOVER={:?}", c.takeover)) }
    format!("LOG_DESIGN={:?}, {}", c.log_design, if sw.is_empty() { "v2's design".into() } else { format!("switched: {}", sw.join(", ")) })
}

fn switched(c: &Cfg) -> String {
    let t = design_text(c);
    t.split_once("switched: ").map_or("none".into(), |x| x.1.to_string())
}

fn show(s: &St) -> String {
    let mut o = format!("  store: epoch {} owner {:?}  log [", s.epoch, s.owner);
    for (j, r) in s.log.iter().enumerate() {
        o += &format!("{}{j}:{:?}@e{} by n{}", if j > 0 { ", " } else { "" }, r.op, r.epoch, r.by);
    }
    o += "]\n";
    for (n, x) in s.nodes.iter().enumerate() {
        o += &format!(
            "  n{n}: {:?} epoch {} view {} inflight {:?} leased {} began {:?} called {:?} queried {:?}\n",
            x.role, x.epoch, x.view, x.inflight.map(|(p, r)| (p, r.op, r.epoch)), x.leased, x.began, x.called, x.queried
        );
    }
    o += &format!("  wire {:?}\n  done {:?}  receipts {:?}  failed property bits {:#b}\n", s.wire, s.done, s.receipts, s.bad);
    o
}

fn trace(actions: &[Action], last: &St) {
    for (i, a) in actions.iter().enumerate() {
        println!("    {:>3}. {a:?}", i + 1);
    }
    print!("{}", show(last));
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
    let y = yoe + era * 400 + (mth <= 2) as i64;
    format!("{y:04}-{mth:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

struct Opts {
    mode: String,
    sym: bool,
    depth: Option<usize>,
    runs: u64,
    seed: u64,
    threads: usize,
    time: u64,
    stop: String,
}

struct Outcome {
    results: Vec<(String, String)>,
    states: String,
    secs: f64,
    label: String,
}

fn short(id: &str) -> String { id.split_whitespace().next().unwrap_or(id).to_string() }

/// Prints and collects each property's verdict and each witness, given how each was found.
fn report(m: &Calls, how: &str, fails: &dyn Fn(&str) -> Option<(Vec<Action>, St)>, reached: &dyn Fn(&str) -> bool, incomplete: bool) -> Vec<(String, String)> {
    let ps = props::checked(m);
    let mut out = vec![];
    println!("properties:");
    for p in &ps {
        let v = if let Some((path, last)) = fails(p.id) {
            println!("  {:<34} FAILS at {}", p.id, m.c.size);
            trace(&path, &last);
            "FAILS".to_string()
        } else if incomplete {
            println!("  {:<34} incomplete: no failure found before the search stopped", p.id);
            "incomplete".into()
        } else if let Some(w) = p.wits.iter().find(|w| !reached(w)) {
            println!("  {:<34} vacuous at {} (witness {w} not reached)", p.id, m.c.size);
            "vacuous".into()
        } else {
            println!("  {:<34} {}{how}", p.id, if p.wits.is_empty() { "holds (no witness in protocol section 6): checked to " } else { "checked to " });
            "checked".into()
        };
        out.push((short(p.id), v));
    }
    println!("witnesses:");
    for w in props::wits_for(m, &ps) {
        let r = reached(w.id);
        println!("  {:<13} {:<12} {}", w.id, if r { "reached" } else { "NOT REACHED" }, w.text);
        out.push((w.id.into(), if r { "reached".into() } else { "not-reached".into() }));
    }
    out
}

/// The run's label (section 6): "checked to" only when every property was checked; otherwise
/// each property carries its own result and label, as printed and logged.
fn run_label(results: &[(String, String)], how: &str, incomplete: bool) -> String {
    let all = results.iter().filter(|(k, _)| !k.starts_with("W-") && !k.starts_with("Z-")).all(|(_, v)| v == "checked");
    let head = if incomplete { "incomplete at" } else if all { "checked to" } else { "results per property (not all checked) at" };
    format!("{head} the calls model at {how}")
}

fn search_text(m: &Calls, o: &Opts) -> String {
    let mut t = format!("{}{}", o.mode.to_uppercase(), if o.sym { " with symmetry reduction over nodes" } else { "" });
    if let Some(d) = o.depth {
        t += &format!(", depth-bounded: runs of at most {} steps", d.saturating_sub(2));
    } else {
        t += ", exhaustive";
    }
    if m.c.check == Check::Quiescence { t += ", liveness checked as quiescence" }
    t
}

fn run_stateright(m: Calls, o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let cfg = m.c.clone();
    let sym = m.sym;
    let mut b = m.checker().threads(o.threads).timeout(Duration::from_secs(o.time));
    if let Some(d) = o.depth {
        b = b.target_max_depth(d);
    }
    let mut ch: Box<dyn Checker<Calls>> = if o.mode == "dfs" { Box::new(b.spawn_dfs()) } else { Box::new(b.spawn_bfs()) };
    let mut last = 0;
    while !ch.is_done() {
        std::thread::sleep(Duration::from_millis(200));
        let e = t0.elapsed().as_secs();
        if e >= last + 30 {
            last = e;
            eprintln!("  .. {e} s: {} unique states", ch.unique_state_count());
        }
    }
    for h in ch.handles() {
        h.join().expect("checker thread");
    }
    let secs = t0.elapsed().as_secs_f64();
    let timed_out = secs + 1.0 >= o.time as f64;
    let m = Calls::new(cfg.clone(), sym);
    let mut search = search_text(&m, o);
    if timed_out {
        search += &format!(", STOPPED at the {} s limit", o.time);
    }
    println!("states: {} unique, {} generated, max depth {}; {:.1} s; threads {}; {search}", ch.unique_state_count(), ch.state_count(), ch.max_depth(), secs, o.threads);
    let how = format!("{} ({search}), {}", size_text(&cfg), design_text(&cfg));
    let fails = |id: &str| ch.discovery(props::PROPS.iter().chain(props::LIVE).find(|p| p.id == id).map(|p| p.id).unwrap_or("?")).map(|p| {
        let last = p.last_state().clone();
        (p.into_actions(), last)
    });
    let reached = |id: &str| ch.discovery(props::wit(id).id).is_some();
    let results = report(&m, &how, &fails, &reached, timed_out || o.depth.is_some());
    let label = run_label(&results, &how, timed_out || o.depth.is_some());
    Outcome { results, states: format!("{} unique", ch.unique_state_count()), secs, label }
}

/// A small deterministic generator (splitmix64), so a run repeats from its seed.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

/// Random simulation: walks from the initial state, each step chosen uniformly among the
/// enabled transitions, to a state with no step or to the depth bound. Safety properties
/// and witnesses are checked at every state; quiescence where a walk ends.
fn run_sim(m: Calls, o: &Opts) -> Outcome {
    use std::collections::{BTreeMap, BTreeSet};
    let t0 = Instant::now();
    let depth = o.depth.unwrap_or(200);
    let m = std::sync::Arc::new(m);
    let per = o.runs.div_ceil(o.threads as u64);
    let deadline = t0 + Duration::from_secs(o.time);
    type Acc = (u64, u64, BTreeMap<&'static str, (Vec<Action>, St)>, BTreeSet<&'static str>);
    let handles: Vec<_> = (0..o.threads).map(|t| {
        let m = m.clone();
        let seed = o.seed.wrapping_add(t as u64 * 0x1000_0000);
        std::thread::spawn(move || {
            let (mut runs, mut steps, mut fails, mut seen): Acc = (0, 0, BTreeMap::new(), BTreeSet::new());
            let mut rng = Rng(seed);
            let ps = props::checked(&m);
            let ws = props::wits_for(&m, &ps);
            let mut acts = Vec::new();
            for _ in 0..per {
                if Instant::now() > deadline {
                    break;
                }
                runs += 1;
                let mut s = m.init_states().remove(0);
                let mut path = vec![];
                let mut look = |s: &St, path: &Vec<Action>| {
                    for p in &ps {
                        if !fails.contains_key(p.id) && !(props::holds_fn(p))(&m, s) {
                            fails.insert(p.id, (path.clone(), s.clone()));
                        }
                    }
                    for w in &ws {
                        if !seen.contains(w.id) && (w.f)(&m, s) {
                            seen.insert(w.id);
                        }
                    }
                };
                for _ in 0..depth {
                    steps += 1;
                    look(&s, &path);
                    acts.clear();
                    m.actions(&s, &mut acts);
                    let mut next: Vec<(Action, St)> = acts.drain(..).filter_map(|a| m.next_state(&s, a).map(|t| (a, t))).collect();
                    if next.is_empty() {
                        break;
                    }
                    let (a, t) = next.swap_remove(rng.below(next.len()));
                    path.push(a);
                    s = t;
                }
                look(&s, &path); // the walk's last state, also at the depth bound
            }
            (runs, steps, fails, seen)
        })
    }).collect();
    let (mut runs, mut steps, mut fails, mut seen): Acc = (0, 0, BTreeMap::new(), BTreeSet::new());
    for h in handles {
        let (r, st, f, w) = h.join().expect("simulation thread");
        runs += r;
        steps += st;
        for (k, v) in f {
            fails.entry(k).or_insert(v);
        }
        seen.extend(w);
    }
    let secs = t0.elapsed().as_secs_f64();
    let cfg = m.c.clone();
    let search = format!("random simulation: {runs} walks of at most {depth} states, seed {}{}", o.seed,
        if cfg.check == Check::Quiescence { ", liveness checked as quiescence where a walk ends" } else { "" });
    println!("simulation: {runs} walks, {steps} states visited; {secs:.1} s; threads {}; {search}", o.threads);
    let how = format!("{} ({search}), {}", size_text(&cfg), design_text(&cfg));
    let results = report(&m, &how, &|id| fails.get(id).cloned(), &|id| seen.contains(id), false);
    let label = run_label(&results, &how, false);
    Outcome { results, states: format!("{steps} visited in {runs} walks"), secs, label }
}

/// The shortest run to a state where property `--stop` fails: a breadth-first search on one
/// thread that keeps each state's parent and stops at the first such state. Stateright's own
/// search keeps the last failing state it checks, so its paths need not be shortest.
fn run_shortest(m: Calls, o: &Opts) -> Outcome {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let t0 = Instant::now();
    let p = props::checked(&m).into_iter().find(|p| p.id.starts_with(&o.stop)).expect("--stop names a property checked here");
    let holds = props::holds_fn(p);
    let fp = |s: &St| { let mut h = DefaultHasher::new(); s.hash(&mut h); h.finish() };
    let init = m.init_states().remove(0);
    let mut parent: std::collections::HashMap<u64, Option<(u64, Action)>> = [(fp(&init), None)].into();
    let (mut queue, mut acts, mut found) = (std::collections::VecDeque::from([init]), Vec::new(), None);
    while let Some(s) = queue.pop_front() {
        if !holds(&m, &s) { found = Some(s); break; }
        acts.clear();
        m.actions(&s, &mut acts);
        for &a in &acts {
            if let Some(t) = m.next_state(&s, a) {
                if let std::collections::hash_map::Entry::Vacant(e) = parent.entry(fp(&t)) {
                    e.insert(Some((fp(&s), a)));
                    queue.push_back(t);
                }
            }
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    let sz = size_text(&m.c);
    let label = format!("shortest run to a failure of {} at the calls model at {sz} (BFS, one thread; witnesses not evaluated), {}", p.id, design_text(&m.c));
    let Some(last) = found else {
        println!("{}: no failure in {} states; {secs:.1} s", p.id, parent.len());
        return Outcome { results: vec![(short(p.id), "no-failure".into())], states: format!("{} unique", parent.len()), secs, label };
    };
    let mut path = vec![];
    let mut k = fp(&last);
    while let Some(Some((pk, a))) = parent.get(&k) { path.push(*a); k = *pk; }
    path.reverse();
    println!("{} FAILS: shortest run, {} steps; {} states; {secs:.1} s; witnesses not evaluated", p.id, path.len(), parent.len());
    trace(&path, &last);
    Outcome { results: vec![(short(p.id), format!("FAILS-in-{}-steps", path.len()))], states: format!("{} unique", parent.len()), secs, label }
}

fn run_fair(m: Calls, _o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let (id, goal, wit): (&str, fn(&Calls, &St) -> bool, &str) =
        if m.door() { ("L-5", props::all_ended, "W-L5") } else { ("H-1b", |_, s| props::reached(s), "W-H1b") };
    let limit = 60_000_000;
    let how = format!("{} (exhaustive fair-cycle search), {}, under A-1, A-2, A-3", size_text(&m.c), design_text(&m.c));
    let g = match fair::build(&m, goal, limit) {
        Ok(g) => g,
        Err(n) => {
            println!("graph: stopped after {n} states (limit {limit}): too large for the fair-cycle check");
            return Outcome { results: vec![(id.into(), "too-large".into())], states: format!("> {n}"), secs: t0.elapsed().as_secs_f64(), label: format!("not checked: graph larger than {limit} states at {}", m.c.size) };
        }
    };
    println!("graph: {} states, {} transitions; built in {:.1} s (one thread, exhaustive)", g.len(), g.transitions, t0.elapsed().as_secs_f64());
    let mut wits = vec![(wit, g.witnessed(), "a state after a crash or a steal, with a committed call, where the goal holds")];
    if m.door() { wits.push(("W-L5b", g.witnessed_retry(), "a state with a call answered after a retry, where the goal holds")); }
    let missing: Vec<&str> = wits.iter().filter(|w| !w.1).map(|w| w.0).collect();
    let mut results = vec![];
    match g.check(&m) {
        None => {
            let v = if missing.is_empty() { format!("checked to {how}") } else { format!("vacuous at {} (witness {} not reached)", m.c.size, missing.join(", ")) };
            println!("  {id:<10} {v}  (goal false in {} states)", g.open());
            results.push((id.into(), if missing.is_empty() { "checked".into() } else { "vacuous".into() }));
        }
        Some(v) => {
            println!("  {id:<10} FAILS at {} under A-1, A-2, A-3 (fair set of {} states)", m.c.size, v.size);
            println!("    path to a state of the fair set where the goal is false:");
            trace(&v.path, &v.bad);
            println!("    its steps that stay in the fair set (none: the run stutters there): {:?}", v.loop_steps);
            results.push((id.into(), "FAILS".into()));
        }
    }
    for (w, r, text) in wits {
        println!("  {w:<10} {:<12} {text}", if r { "reached" } else { "NOT REACHED" });
        results.push((w.into(), if r { "reached".into() } else { "not-reached".into() }));
    }
    let label = run_label(&results, &how, false);
    Outcome { results, states: format!("{} (graph)", g.len()), secs: t0.elapsed().as_secs_f64(), label }
}

fn log_run(o: &Outcome) {
    let cmd = std::env::var("SM_CMD").unwrap_or_else(|_| std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let res = o.results.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
    let line = format!("{} | {} | {} | states {} | {:.1} s | {}\n", utc_now(), cmd, res, o.states, o.secs, o.label);
    if let Ok(path) = std::env::var("SM_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: calls-model check --size=<slice|slice-s1|slice-d|slice-d1|slice-t2|n3-d|n3-d1|e4-d|e4-d1|e4-s1|e4-n2|e3|target> [--set NAME=Value ...] [--mode=bfs|dfs|sim|shortest] [--stop=ID] [--sym] [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]";
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let mut o = Opts { mode: "bfs".into(), sym: false, depth: None, runs: 10_000, seed: 1, threads: 4, time: 1200, stop: String::new() };
    let (mut sz, mut sets, mut check) = (None, vec![], Check::Safety);
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        let val = |p: &str| a.strip_prefix(p).map(str::to_string);
        if let Some(v) = val("--size=") {
            sz = Some(v);
        } else if a == "--set" {
            sets.push(it.next().cloned().unwrap_or_default());
        } else if let Some(v) = val("--set=") {
            sets.push(v);
        } else if let Some(v) = val("--mode=") {
            o.mode = v;
        } else if a == "--sym" {
            o.sym = true;
        } else if let Some(v) = val("--depth=") {
            o.depth = v.parse().ok();
        } else if let Some(v) = val("--runs=") {
            o.runs = v.parse().unwrap_or(o.runs);
        } else if let Some(v) = val("--seed=") {
            o.seed = v.parse().unwrap_or(o.seed);
        } else if let Some(v) = val("--time=") {
            o.time = v.parse().unwrap_or(o.time);
        } else if let Some(v) = val("--stop=") {
            o.stop = v;
        } else if let Some(v) = val("--threads=") {
            o.threads = v.parse().unwrap_or(o.threads);
        } else if let Some(v) = val("--check=") {
            check = match v.as_str() { "safety" => Check::Safety, "quiescence" => Check::Quiescence, "fair" => Check::Fair, _ => { eprintln!("{usage}"); std::process::exit(2) } };
        } else {
            eprintln!("unknown argument {a}\n{usage}");
            std::process::exit(2);
        }
    }
    let mut c = match size(sz.as_deref().unwrap_or("slice")) {
        Ok(c) => c,
        Err(e) => { eprintln!("{e}\n{usage}"); std::process::exit(2) }
    };
    for kv in &sets {
        if let Err(e) = set(&mut c, kv) {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
    c.check = check;
    if check == Check::Fair && o.sym {
        eprintln!("--sym is not sound with per-node fairness classes; run the fair check without it");
        std::process::exit(2);
    }
    println!("calls-model check | {} | {} | switched: {}", size_text(&c), design_text(&c), switched(&c));
    let m = Calls::new(c, o.sym);
    let out = match (check, o.mode.as_str()) {
        (Check::Fair, _) => run_fair(m, &o),
        (_, "sim") => run_sim(m, &o),
        (_, "shortest") => run_shortest(m, &o),
        (_, "bfs" | "dfs") => run_stateright(m, &o),
        _ => { eprintln!("{usage}"); std::process::exit(2) }
    };
    println!("label: {}", out.label);
    log_run(&out);
}
