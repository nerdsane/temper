//! messages-model check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym]
//!   [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
//!
//! Prints each property's result, the states explored, each witness reached or not and
//! the label, and appends one line to the file named by env SM_LOG (UTC time, the command
//! in env SM_CMD, the result per property, states, seconds, label). README.md lists the
//! sizes and every --set name.

mod fair;
mod model;
mod props;

use model::*;
use stateright::{Checker, Model, Property};
use std::io::Write;
use std::time::{Duration, Instant};

impl Model for MM {
    type State = St;
    type Action = Action;
    fn init_states(&self) -> Vec<St> {
        self.init()
    }
    fn actions(&self, s: &St, out: &mut Vec<Action>) {
        MM::actions(self, s, out)
    }
    fn next_state(&self, s: &St, a: Action) -> Option<St> {
        MM::next_state(self, s, a)
    }
    fn properties(&self) -> Vec<Property<Self>> {
        let mut v = vec![];
        if self.c.check == Check::Safety {
            for p in props::PROPS.iter().filter(|p| (p.applies)(self)) {
                v.push(Property::always(p.id, p.f));
            }
            for w in props::WITS.iter().filter(|w| (w.applies)(self)) {
                v.push(Property::sometimes(w.id, w.f));
            }
        } else {
            v.push(Property::always("L-4 MessageEnds", |m: &MM, s: &St| !m.is_terminal(s) || props::l4_goal(m, s)));
            v.push(Property::sometimes("W-L4", |m: &MM, s: &St| m.is_terminal(s) && props::l4_wit(m, s)));
        }
        v
    }
}

// ------------------------------------------------------------ sizes

fn parse_work(v: &str) -> Result<Vec<Work>, String> {
    v.split(',')
        .map(|x| match x.trim() {
            "SendC" => Ok(Work::SendC),
            "SendO" => Ok(Work::SendO),
            "SendB" => Ok(Work::SendB),
            "Spawn" => Ok(Work::Spawn),
            "CreateB" => Ok(Work::CreateB),
            o => Err(format!("unknown workload op {o}")),
        })
        .collect()
}

/// The named sizes (README, "Sizes").
fn size(name: &str) -> Result<Cfg, String> {
    let mut c = Cfg {
        size: name.into(),
        nodes: 2,
        work: vec![Work::SendC, Work::SendC],
        change: true,
        skew: 0,
        window: None,
        bound: None,
        poll: 1,
        max_time: 2,
        tick_to: TickTo::Auto,
        max_crashes: 1,
        max_steals: 1,
        max_drops: 1,
        max_skews: 0,
        max_deploys: 0,
        snapshots: false,
        start_held: false,
        retry: 0,
        app_send: false,
        exact: false,
        epochs: false,
        ch: Choices::default(),
        check: Check::Safety,
    };
    let window = |c: &mut Cfg| {
        c.skew = 1;
        c.window = Some(6);
        c.bound = Some(3);
        c.max_skews = 1;
    };
    // Every size past the slice starts with n1 Holder of every actor (4.10's cut).
    match name {
        "slice" => {} // 4.10's MSG slice at its own size
        "w0" => window(&mut c), // the slice for MSG's window check (4.10)
        "snap" => c.snapshots = true,
        "s1" => {
            c.work.push(Work::Spawn);
            c.start_held = true;
        }
        "w1" => {
            c.work.push(Work::Spawn);
            c.start_held = true;
            window(&mut c);
        }
        "o1" => {
            c.work = vec![Work::SendC, Work::SendO, Work::Spawn];
            c.max_deploys = 1;
            c.start_held = true;
            window(&mut c);
        }
        "o0" => {
            c.work = vec![Work::SendC, Work::SendO, Work::Spawn];
            c.max_deploys = 1;
            c.start_held = true;
        }
        "m3" => {
            c.work = vec![Work::SendC, Work::SendC, Work::SendO, Work::Spawn];
            c.max_deploys = 1;
            c.start_held = true;
        }
        "self" => {
            c.work = vec![Work::CreateB, Work::SendB, Work::SendC];
            c.start_held = true;
        }
        "n3" => {
            c.nodes = 3;
            c.work.push(Work::Spawn);
            c.start_held = true;
        }
        "e4" => {
            c.work.push(Work::Spawn);
            c.max_steals = 2;
            c.start_held = true;
            c.epochs = true; // W-E4 needs the real epoch counts in state identity
        }
        "full" => {
            c.nodes = 3;
            c.work = vec![Work::SendC, Work::SendC, Work::SendO, Work::Spawn];
            c.max_steals = 2;
            c.max_drops = 2;
            c.max_deploys = 1;
            c.snapshots = true;
            window(&mut c);
        }
        _ => return Err(format!("unknown size {name}")),
    }
    Ok(c)
}

fn apply_set(c: &mut Cfg, kv: &str) -> Result<(), String> {
    let (k, v) = kv.split_once('=').ok_or(format!("--set {kv}: want NAME=Value"))?;
    let num = || v.parse::<T>().map_err(|e| format!("{k}: {e}"));
    let opt = || if v == "none" { Ok(None) } else { num().map(Some) };
    let bad = || format!("{k}: unknown value {v}");
    let ch = &mut c.ch;
    match k {
        "NODES" => c.nodes = num()? as u8,
        "WORK" => c.work = parse_work(v)?,
        "CHANGE" => c.change = v == "1",
        "SKEW" => c.skew = num()?,
        "WINDOW" => c.window = opt()?,
        "MSG_BOUND" => c.bound = opt()?,
        "POLL" => c.poll = num()?,
        "MAX_TIME" => c.max_time = num()?,
        "TICK_TO" => {
            c.tick_to = match v {
                "auto" => TickTo::Auto,
                "protocol" => TickTo::Protocol,
                _ => return Err(bad()),
            }
        }
        "MAX_CRASHES" => c.max_crashes = num()? as u8,
        "MAX_STEALS" => c.max_steals = num()? as u8,
        "MAX_DROPS" => c.max_drops = num()? as u8,
        "MAX_SKEWS" => c.max_skews = num()? as u8,
        "MAX_DEPLOYS" => c.max_deploys = num()? as u8,
        "SNAPSHOTS" => c.snapshots = v == "1",
        "START" => c.start_held = v == "held",
        "RETRY" => c.retry = num()? as u8,
        "APP_SEND" => c.app_send = v == "app",
        "WITNESS" => (c.exact, c.epochs) = (v == "exact", v == "epochs" || (v != "merged" && c.epochs)),
        "MSG_SEND" => ch.msg_send = MsgSend::parse(v).ok_or_else(bad)?,
        "MSG_ORDER" => ch.msg_order = MsgOrder::parse(v).ok_or_else(bad)?,
        "DEDUP_MEMORY" => ch.dedup_memory = DedupMemory::parse(v).ok_or_else(bad)?,
        "REJECTION" => ch.rejection = Rejection::parse(v).ok_or_else(bad)?,
        "MSG_REFUSAL" => ch.msg_refusal = MsgRefusal::parse(v).ok_or_else(bad)?,
        "CHANGE_TAKES_EFFECT" => ch.cte = ChangeTakesEffect::parse(v).ok_or_else(bad)?,
        "TAKEOVER" => ch.takeover = Takeover::parse(v).ok_or_else(bad)?,
        "LOG_DESIGN" => {
            ch.design = match v {
                "PerNodeLogSealed" => LogDesign::PerNodeLogSealed,
                "ZoneFollowers" => LogDesign::ZoneFollowers,
                "Raft" => LogDesign::Raft,
                _ => return Err(bad()),
            }
        }
        "F5" => {
            ch.f5 = match v {
                "KindInIndex" => F5::KindInIndex,
                "ProtocolText" => F5::ProtocolText,
                _ => return Err(bad()),
            }
        }
        _ => return Err(format!("unknown --set name {k}")),
    }
    Ok(())
}

fn opt_t(v: Option<T>) -> String {
    v.map_or("none".into(), |x| x.to_string())
}

fn work_text(c: &Cfg) -> String {
    let w: Vec<String> = c
        .work
        .iter()
        .enumerate()
        .map(|(k, w)| {
            let op = match w {
                Work::SendC => "Send(C,Arm(C,1)) on b",
                Work::SendO => "Send(O,Ping) on b",
                Work::SendB => "Send(B,Arm(B,1)) on b",
                Work::Spawn => "Spawn(1) on g",
                Work::CreateB => "Create(B) on b",
            };
            format!("k{} {op}", k + 1)
        })
        .collect();
    format!("{}{}", w.join(", "), if c.change { ", Change on c" } else { "" })
}

fn size_text(m: &MM) -> String {
    let c = &m.c;
    let actors: Vec<String> = m.actors.iter().map(|a| format!("{a:?}").to_lowercase()).collect();
    format!(
        "messages {} ({} nodes; actors {}{}; workload {}; SKEW {}, WINDOW {}, MSG_BOUND {}, MAX_TIME {} (Tick to {}), {} crash, {} steal, {} drop, {} skew step, {} DeployOther{})",
        c.size,
        c.nodes,
        actors.join(", "),
        if c.change { ", c reduced to its version" } else { "" },
        work_text(c),
        c.skew,
        opt_t(c.window),
        opt_t(c.bound),
        c.max_time,
        match c.tick_to {
            _ if !c.timed() => "no step reads time: one Tick past it, in liveness checks only".to_string(),
            TickTo::Auto => format!("{} and on while a stored message waits on a clock", m.tick_to(&m.init()[0])),
            TickTo::Protocol => format!("{}, the formula of 2.1", m.tick_to(&m.init()[0])),
        },
        c.max_crashes,
        c.max_steals,
        c.max_drops,
        c.max_skews,
        c.max_deploys,
        if c.snapshots { "; snapshots and compaction of the receivers" } else { "" }
    )
}

fn design_text(c: &Cfg) -> String {
    let ch = &c.ch;
    let mut sw = vec![];
    if !ch.msg_send.v2() {
        sw.push(format!("{}={:?}", MsgSend::NAME, ch.msg_send));
    }
    if !ch.msg_order.v2() {
        sw.push(format!("{}={:?}", MsgOrder::NAME, ch.msg_order));
    }
    if !ch.dedup_memory.v2() {
        sw.push(format!("{}={:?}", DedupMemory::NAME, ch.dedup_memory));
    }
    if !ch.rejection.v2() {
        sw.push(format!("{}={:?}", Rejection::NAME, ch.rejection));
    }
    if !ch.msg_refusal.v2() {
        sw.push(format!("{}={:?}", MsgRefusal::NAME, ch.msg_refusal));
    }
    if !ch.cte.v2() {
        sw.push(format!("{}={:?}", ChangeTakesEffect::NAME, ch.cte));
    }
    if !ch.takeover.v2() {
        sw.push(format!("{}={:?}", Takeover::NAME, ch.takeover));
    }
    format!(
        "LOG_DESIGN={:?}; second values: {}; F5 reading {:?}",
        ch.design,
        if sw.is_empty() { "none (v2's design)".into() } else { sw.join(", ") },
        ch.f5
    )
}

fn cuts_text(c: &Cfg) -> String {
    let mut v = vec!["stage sends its Append itself, with no Flush (MAX_BATCH 1)".to_string()];
    if c.start_held {
        v.push("n1 starts as Holder of every actor".into());
    }
    match c.retry {
        1 => v.push("clients retry past MAX_TIME until their key commits".into()),
        2 => v.push("requests arrive at any time, also after their key committed".into()),
        _ => {}
    }
    if c.app_send {
        v.push("Send under the app's own rule v < 1".into());
    }
    if c.exact {
        v.push("witness ghost kept in state identity".into());
    } else if c.epochs {
        v.push("real epoch counts kept in state identity".into());
    }
    if c.check != Check::Safety {
        v.push("from now > MAX_TIME, Snapshot and Compact are off".into());
    }
    format!("cuts: {}; reductions R1 to R17 (RESULTS.md)", v.join("; "))
}

// ------------------------------------------------------------ output

fn show(m: &MM, s: &St) -> String {
    let mut o = format!("  now {}  ver {}  ver2 {}\n", s.now, s.ver, s.ver2);
    for &a in &m.actors {
        let sa = &s.st[a as usize];
        let recs: Vec<String> = sa.log.iter().enumerate().map(|(j, r)| format!("{j}:{:?}/{:?} at {} cp {}", r.op, r.key, r.at, r.cp)).collect();
        o += &format!("  {:?}: epoch {} (raw {}) owner {:?} snap {} base {} log [{}]\n", a, sa.epoch, s.w.raw[a as usize], sa.owner, sa.snap, sa.base, recs.join(", "));
    }
    for (n, x) in s.nodes.iter().enumerate() {
        let acts: Vec<String> = m
            .actors
            .iter()
            .map(|&a| {
                let y = x.acts[a as usize];
                format!("{a:?} {:?} e{} view {}..{} inflight {:?}", y.role, y.epoch, y.j0, y.len, y.inflight.map(|(p, r)| (p, r.op)))
            })
            .collect();
        o += &format!("  n{n}: {} off {} adopted {} | {}\n", if x.up { "up" } else { "DOWN" }, x.off, x.adopted, acts.join(" | "));
    }
    o += &format!("  wire {:?}\n", s.wire);
    o
}

fn trace(m: &MM, actions: &[Action], last: &St) {
    for (i, a) in actions.iter().enumerate() {
        println!("    {:>3}. {a:?}", i + 1);
    }
    print!("{}", show(m, last));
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

struct Outcome {
    results: Vec<(String, String)>,
    states: String,
    secs: f64,
    label: String,
}

fn log_run(o: &Outcome) {
    let cmd = std::env::var("SM_CMD").unwrap_or_else(|_| std::env::args().collect::<Vec<_>>().join(" "));
    let res = o.results.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
    let line = format!("{} | {} | {} | states {} | {:.1} s | {}\n", utc_now(), cmd, res, o.states, o.secs, o.label);
    if let Ok(path) = std::env::var("SM_LOG")
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

struct Opts {
    mode: String,
    sym: bool,
    depth: Option<usize>,
    runs: u64,
    seed: u64,
    threads: usize,
    time: u64,
    show: Option<String>, // --show=<witness id>: print the path that reached it
}

/// The label word and text for one property (section 6). A needed witness that cannot occur
/// at the size, or was not reached, leaves the property vacuous there.
fn verdict(m: &MM, fails: bool, wits: &[(&str, fn(&MM) -> bool)], reached: &dyn Fn(&str) -> bool, how: &str, clocks: bool, incomplete: bool) -> (String, String) {
    if fails {
        return ("FAILS".into(), format!("FAILS at {}", m.c.size));
    }
    if incomplete {
        return ("incomplete".into(), "incomplete: the search stopped before it covered the size".into());
    }
    let missing: Vec<String> = wits
        .iter()
        .filter(|(w, need)| need(m) && !reached(w))
        .map(|(w, _)| if props::wit_applies(m, w) { format!("{w} not reached") } else { format!("{w} cannot occur at this size") })
        .collect();
    if !missing.is_empty() {
        return ("vacuous".into(), format!("vacuous at {} ({})", m.c.size, missing.join(", ")));
    }
    (
        if clocks { "checked(assumes-SKEW)" } else { "checked" }.into(),
        format!("checked to messages {}{how}{}", m.c.size, if clocks { ", assumes every clock within SKEW" } else { "" }),
    )
}

fn liveness_how(c: &Cfg) -> &'static str {
    match c.check {
        Check::Fair => "under A-1, A-2, A-3",
        _ => "checked as quiescence",
    }
}

fn run_stateright(m: MM, o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let props_sr = m.properties();
    let cfg = m.c.clone();
    let dfs = o.mode == "dfs";
    let mut b = m.checker().threads(o.threads).timeout(Duration::from_secs(o.time));
    if let Some(d) = o.depth {
        b = b.target_max_depth(d);
    }
    if o.sym {
        b = b.symmetry_fn(representative);
    }
    let ch: Box<dyn Checker<MM>> = if dfs { Box::new(b.spawn_dfs()) } else { Box::new(b.spawn_bfs()) };
    let mut last = 0;
    while !ch.is_done() {
        std::thread::sleep(Duration::from_millis(200));
        let e = t0.elapsed().as_secs();
        if e >= last + 60 {
            last = e;
            eprintln!("  .. {e} s: {} unique states", ch.unique_state_count());
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    let timed_out = secs + 1.0 >= o.time as f64;
    let mut search = format!("{}{}", if dfs { "DFS" } else { "BFS" }, if o.sym { " with symmetry reduction over nodes" } else { "" });
    if let Some(d) = o.depth {
        search += &format!(", depth-bounded: every run of at most {} steps", d.saturating_sub(2));
    } else if !timed_out {
        search += ", exhaustive";
    }
    if timed_out {
        search += &format!(", STOPPED at the {} s limit", o.time);
    }
    println!("states: {} unique, {} generated, max depth {}; {:.1} s; threads {}; {}", ch.unique_state_count(), ch.state_count(), ch.max_depth(), secs, o.threads, search);
    let m = model(cfg.clone());
    let reached = |w: &str| ch.discovery(props_sr.iter().find(|p| p.name == w).map(|p| p.name).unwrap_or("?")).is_some();
    let incomplete = timed_out || o.depth.is_some();
    let how = format!(" ({search}), {}", design_text(&cfg));
    let mut results = vec![];
    if cfg.check == Check::Safety {
        println!("properties:");
        for p in props::PROPS.iter().filter(|p| (p.applies)(&m)) {
            let found = ch.discovery(p.id);
            let (w, v) = verdict(&m, found.is_some(), p.wits, &reached, &how, (p.clocks)(&m), incomplete);
            println!("  {:<30} {v}", p.id);
            if let Some(path) = found {
                let last = path.last_state().clone();
                trace(&m, &path.into_actions(), &last);
            }
            results.push((p.id.split(' ').next().unwrap().to_string(), w));
        }
        println!("witnesses:");
        for wd in props::WITS.iter().filter(|w| (w.applies)(&m)) {
            let r = reached(wd.id);
            println!("  {:<7} {:<12} {}{}", wd.id, if r { "reached" } else { "NOT REACHED" }, if wd.info { "(informational) " } else { "" }, wd.text);
            results.push((wd.id.to_string(), if r { "reached".into() } else { "not-reached".into() }));
            if o.show.as_deref() == Some(wd.id)
                && let Some(path) = ch.discovery(wd.id)
            {
                let last = path.last_state().clone();
                trace(&m, &path.into_actions(), &last);
            }
        }
    } else {
        let found = ch.discovery("L-4 MessageEnds");
        let how = format!("{how}, {}", liveness_how(&cfg));
        let (w, v) = verdict(&m, found.is_some(), &[], &reached, &how, false, incomplete);
        let wr = reached("W-L4");
        let (w, v) = if !found.is_some() && !incomplete && !wr { ("vacuous".to_string(), format!("vacuous at {} (W-L4 not reached)", cfg.size)) } else { (w, v) };
        println!("  L-4 MessageEnds  {v}");
        if let Some(path) = found {
            let last = path.last_state().clone();
            trace(&m, &path.into_actions(), &last);
        }
        println!("  W-L4    {:<12} a run with a crash or a steal that ends with every message's outcome journaled", if wr { "reached" } else { "NOT REACHED" });
        results.push(("L-4".into(), w));
        results.push(("W-L4".into(), if wr { "reached".into() } else { "not-reached".into() }));
    }
    let head = if incomplete { "incomplete at" } else { "checked to" };
    let label = format!("{head} {} ({search}), {}; {}", size_text(&m), design_text(&cfg), cuts_text(&cfg));
    Outcome { results, states: format!("{} unique", ch.unique_state_count()), secs, label }
}

fn run_fair(m: MM, _o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let g = fair::build(&m);
    println!("graph: {} states, {} transitions; built in {:.1} s (one thread)", g.len(), g.transitions, t0.elapsed().as_secs_f64());
    let wr = g.witnessed();
    let (w, v) = match g.check(&m) {
        None if !wr => ("vacuous".to_string(), format!("vacuous at {} (W-L4 not reached)", m.c.size)),
        None => ("checked".to_string(), format!("checked to messages {} (exhaustive fair-cycle search), {}, under A-1, A-2, A-3; goal false in {} states", m.c.size, design_text(&m.c), g.open())),
        Some(v) => {
            println!("  L-4 MessageEnds  FAILS (fair set of {} states); path to a state of it where the goal is false:", v.size);
            trace(&m, &v.path, &v.bad);
            println!("    its steps that stay in the fair set (none: the run stutters there): {:?}", v.loop_steps);
            ("FAILS".to_string(), format!("FAILS at {}", m.c.size))
        }
    };
    println!("  L-4 MessageEnds  {v}");
    println!("  W-L4    {:<12} a run with a crash or a steal that ends with every message's outcome journaled", if wr { "reached" } else { "NOT REACHED" });
    let secs = t0.elapsed().as_secs_f64();
    let label = format!("checked to {} (exhaustive fair-cycle search, under A-1, A-2, A-3), {}; {}", size_text(&m), design_text(&m.c), cuts_text(&m.c));
    let results = vec![("L-4".into(), w), ("W-L4".into(), if wr { "reached".into() } else { "not-reached".into() })];
    Outcome { results, states: format!("{} (graph)", g.len()), secs, label }
}

/// A small deterministic generator (splitmix64), so a run is repeatable from its seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[derive(Default)]
struct SimAcc {
    runs: u64,
    steps: u64,
    ends: u64,
    fails: std::collections::BTreeMap<String, (Vec<Action>, St)>,
    reached: std::collections::BTreeSet<String>,
}

/// Random simulation: walks from a random initial state, each step chosen uniformly among
/// the enabled transitions, to a state with no step or to the depth bound. Safety
/// properties and witnesses are checked at every state; under --check=quiescence, L-4 is
/// checked where a walk ends with no step enabled.
fn run_sim(m: MM, o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let depth = o.depth.unwrap_or(300);
    let m = std::sync::Arc::new(m);
    let per = o.runs.div_ceil(o.threads as u64);
    let deadline = t0 + Duration::from_secs(o.time);
    let handles: Vec<_> = (0..o.threads)
        .map(|th| {
            let m = m.clone();
            let seed = o.seed.wrapping_add(th as u64 * 0x1000_0000);
            std::thread::spawn(move || {
                let mut acc = SimAcc::default();
                let mut rng = Rng(seed);
                let inits = m.init();
                let ps: Vec<&props::Prop> = props::PROPS.iter().filter(|p| (p.applies)(&m)).collect();
                let ws: Vec<&props::Wd> = props::WITS.iter().filter(|w| (w.applies)(&m)).collect();
                let mut acts = Vec::new();
                for _ in 0..per {
                    if Instant::now() > deadline {
                        break;
                    }
                    acc.runs += 1;
                    let mut s = inits[rng.below(inits.len())].clone();
                    let mut path: Vec<Action> = vec![];
                    for _ in 0..depth {
                        acc.steps += 1;
                        if m.c.check == Check::Safety {
                            for p in &ps {
                                if !acc.fails.contains_key(p.id) && !(p.f)(&m, &s) {
                                    acc.fails.insert(p.id.to_string(), (path.clone(), s.clone()));
                                }
                            }
                            for w in &ws {
                                if !acc.reached.contains(w.id) && (w.f)(&m, &s) {
                                    acc.reached.insert(w.id.to_string());
                                }
                            }
                        }
                        acts.clear();
                        m.actions(&s, &mut acts);
                        let mut next: Vec<(Action, St)> = acts.drain(..).filter_map(|a| m.next_state(&s, a).map(|t| (a, t))).collect();
                        if next.is_empty() {
                            acc.ends += 1;
                            if m.c.check != Check::Safety {
                                if !props::l4_goal(&m, &s) && !acc.fails.contains_key("L-4") {
                                    acc.fails.insert("L-4".into(), (path.clone(), s.clone()));
                                }
                                if props::l4_wit(&m, &s) {
                                    acc.reached.insert("W-L4".into());
                                }
                            }
                            break;
                        }
                        let (a, t) = next.swap_remove(rng.below(next.len()));
                        path.push(a);
                        s = t;
                    }
                }
                acc
            })
        })
        .collect();
    let mut all = SimAcc::default();
    for h in handles {
        let acc = h.join().expect("simulation thread");
        all.steps += acc.steps;
        all.ends += acc.ends;
        all.runs += acc.runs;
        for (k, v) in acc.fails {
            all.fails.entry(k).or_insert(v);
        }
        all.reached.extend(acc.reached);
    }
    let secs = t0.elapsed().as_secs_f64();
    let m = std::sync::Arc::try_unwrap(m).ok().expect("one owner");
    let cfg = m.c.clone();
    println!(
        "simulation: {} runs, {} states visited, {} runs ended with no step enabled; depth bound {depth}; {:.1} s; threads {}; seed {}",
        all.runs, all.steps, all.ends, secs, o.threads, o.seed
    );
    let how = format!(" (random simulation: {} walks of up to {depth} steps, seed {}), {}", all.runs, o.seed, design_text(&cfg));
    let reached = |w: &str| all.reached.contains(w);
    let mut results = vec![];
    if cfg.check == Check::Safety {
        println!("properties:");
        for p in props::PROPS.iter().filter(|p| (p.applies)(&m)) {
            let f = all.fails.get(p.id);
            let (w, v) = verdict(&m, f.is_some(), p.wits, &reached, &how, (p.clocks)(&m), false);
            println!("  {:<30} {v}", p.id);
            if let Some((path, last)) = f {
                trace(&m, path, last);
            }
            results.push((p.id.split(' ').next().unwrap().to_string(), w));
        }
        println!("witnesses:");
        for wd in props::WITS.iter().filter(|w| (w.applies)(&m)) {
            let r = reached(wd.id);
            println!("  {:<7} {:<12} {}{}", wd.id, if r { "reached" } else { "NOT REACHED" }, if wd.info { "(informational) " } else { "" }, wd.text);
            results.push((wd.id.to_string(), if r { "reached".into() } else { "not-reached".into() }));
        }
    } else {
        let f = all.fails.get("L-4");
        let how = format!("{how}, checked as quiescence where a walk ends");
        let (w, v) = verdict(&m, f.is_some(), &[], &reached, &how, false, false);
        let wr = reached("W-L4");
        let (w, v) = if f.is_none() && !wr { ("vacuous".into(), format!("vacuous at {} (W-L4 not reached)", cfg.size)) } else { (w, v) };
        println!("  L-4 MessageEnds  {v}");
        if let Some((path, last)) = f {
            trace(&m, path, last);
        }
        println!("  W-L4    {:<12} a run with a crash or a steal that ends with every message's outcome journaled", if wr { "reached" } else { "NOT REACHED" });
        results.push(("L-4".into(), w));
        results.push(("W-L4".into(), if wr { "reached".into() } else { "not-reached".into() }));
    }
    let label = format!("checked to {}{how}; {}", size_text(&m), cuts_text(&cfg));
    Outcome { results, states: format!("{} visited in {} walks", all.steps, all.runs), secs, label }
}

/// --mode=shortest --show=<id>: a breadth-first search on one thread that stops at the first
/// state where property <id> fails (L-4: a state with no enabled step and a pending message)
/// or witness <id> holds, and prints the path to it: a shortest such run of the model.
fn run_shortest(m: MM, o: &Opts) -> Outcome {
    use std::collections::{HashMap, VecDeque};
    use std::hash::{DefaultHasher, Hash, Hasher};
    let t0 = Instant::now();
    let id = o.show.clone().unwrap_or_default();
    let target: Box<dyn Fn(&MM, &St) -> bool> = if id == "L-4" {
        Box::new(|m: &MM, s: &St| m.is_terminal(s) && !props::l4_goal(m, s))
    } else if let Some(p) = props::PROPS.iter().find(|p| p.id.split(' ').next() == Some(id.as_str())) {
        Box::new(move |m: &MM, s: &St| !(p.f)(m, s))
    } else if let Some(w) = props::WITS.iter().find(|w| w.id == id) {
        Box::new(move |m: &MM, s: &St| (w.f)(m, s))
    } else {
        eprintln!("--mode=shortest needs --show=<a property or witness id>");
        std::process::exit(2)
    };
    let fp = |s: &St| {
        let mut h = DefaultHasher::new();
        s.hash(&mut h);
        h.finish()
    };
    let inits = m.init();
    let mut parent: HashMap<u64, (u64, u32)> = HashMap::new(); // state -> (parent, index of the step in actions())
    let mut queue: VecDeque<(St, u32)> = VecDeque::new();
    for (i, s) in inits.iter().enumerate() {
        if parent.insert(fp(s), (u64::MAX, i as u32)).is_none() {
            queue.push_back((s.clone(), 0));
        }
    }
    let (mut found, mut acts) = (None, Vec::new());
    let deadline = t0 + Duration::from_secs(o.time);
    while let Some((s, d)) = queue.pop_front() {
        if target(&m, &s) {
            found = Some(s);
            break;
        }
        if o.depth.is_some_and(|b| d as usize >= b) || Instant::now() > deadline {
            continue;
        }
        m.actions(&s, &mut acts);
        let f = fp(&s);
        for (ai, a) in acts.drain(..).enumerate() {
            if let Some(t) = m.next_state(&s, a) {
                let k = fp(&t);
                if let std::collections::hash_map::Entry::Vacant(e) = parent.entry(k) {
                    e.insert((f, ai as u32));
                    queue.push_back((t, d + 1));
                }
            }
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    let states = parent.len();
    let mut results = vec![];
    match found {
        Some(last) => {
            let mut steps = vec![];
            let mut k = fp(&last);
            loop {
                let (p, ai) = parent[&k];
                if p == u64::MAX {
                    steps.push(ai);
                    break;
                }
                steps.push(ai);
                k = p;
            }
            steps.reverse();
            let mut s = inits[steps[0] as usize].clone();
            let mut path = vec![];
            for &ai in &steps[1..] {
                m.actions(&s, &mut acts);
                let a = acts[ai as usize];
                acts.clear();
                s = m.next_state(&s, a).expect("replay");
                path.push(a);
            }
            println!("shortest: {} steps to the first state where {id} {}; {states} states, {secs:.1} s, one thread", path.len(), if id.starts_with("W-") { "holds" } else { "fails" });
            trace(&m, &path, &s);
            results.push((id.clone(), format!("{}-in-{}-steps", if id.starts_with("W-") { "reached" } else { "FAILS" }, path.len())));
        }
        None => {
            println!("shortest: no state where {id} {} within the search; {states} states, {secs:.1} s", if id.starts_with("W-") { "holds" } else { "fails" });
            results.push((id.clone(), "none-found".into()));
        }
    }
    let label = format!("shortest-trace search (BFS, one thread) at {}, {}; {}", size_text(&m), design_text(&m.c), cuts_text(&m.c));
    Outcome { results, states: format!("{states} unique"), secs, label }
}

/// The model, with the check of the wire properties run inside each step (MM::ghost).
fn model(c: Cfg) -> MM {
    let mut m = MM::new(c);
    m.ghost = props::wire_bad;
    m
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: messages-model check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym] [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]";
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let mut o = Opts { mode: "bfs".into(), sym: false, depth: None, runs: 100_000, seed: 1, threads: 4, time: 1140, show: None };
    let (mut sz, mut sets, mut check) = (None, vec![], Check::Safety);
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        let (k, v) = a.split_once('=').unwrap_or((a.as_str(), ""));
        match k {
            "--size" => sz = Some(v.to_string()),
            "--set" => sets.push(if v.is_empty() { it.next().cloned().unwrap_or_default() } else { v.to_string() }),
            "--mode" => o.mode = v.into(),
            "--sym" => o.sym = true,
            "--depth" => o.depth = v.parse().ok(),
            "--runs" => o.runs = v.parse().unwrap_or(o.runs),
            "--seed" => o.seed = v.parse().unwrap_or(o.seed),
            "--time" => o.time = v.parse().unwrap_or(o.time),
            "--threads" => o.threads = v.parse().unwrap_or(o.threads),
            "--show" => o.show = Some(v.to_string()),
            "--check" => {
                check = match v {
                    "safety" => Check::Safety,
                    "quiescence" => Check::Quiescence,
                    "fair" => Check::Fair,
                    _ => {
                        eprintln!("{usage}");
                        std::process::exit(2)
                    }
                }
            }
            _ => {
                eprintln!("unknown argument {a}\n{usage}");
                std::process::exit(2)
            }
        }
    }
    let mut c = match size(sz.as_deref().unwrap_or("slice")) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    };
    for kv in &sets {
        if let Err(e) = apply_set(&mut c, kv) {
            eprintln!("{e}");
            std::process::exit(2)
        }
    }
    if !sets.is_empty() {
        c.size = format!("{} + {}", c.size, sets.join(" "));
    }
    if !c.ch.dedup_memory.v2() {
        c.window = None; // DEDUP_MEMORY = KeptForever: WINDOW and MSG_BOUND are none
        c.bound = None;
    }
    c.check = check;
    let m = model(c);
    println!("messages-model | check {:?} | mode {} | {}", m.c.check, o.mode, size_text(&m));
    println!("  {}", design_text(&m.c));
    println!("  {}", cuts_text(&m.c));
    let out = match (check, o.mode.as_str()) {
        (Check::Fair, _) => run_fair(m, &o),
        (_, "sim") => run_sim(m, &o),
        (_, "shortest") => run_shortest(m, &o),
        _ => run_stateright(m, &o),
    };
    println!("label: {}", out.label);
    log_run(&out);
}
