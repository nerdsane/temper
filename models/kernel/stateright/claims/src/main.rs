//! claims-model check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim|replay] [--sym]
//!   [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
//!   [--replay=FILE]
//!
//! Prints each property's result, the states explored, each witness reached or not and the
//! label, and appends one line to the file named by env SM_LOG (UTC time, env SM_CMD, the
//! result per property, states, seconds, label). Sizes are listed in README.md.

mod fair;
mod model;
mod props;

use model::*;
use stateright::{Checker, Model};
use std::time::{Duration, Instant};

fn size(name: &str) -> Cfg {
    use Actor::*;
    use ReqOp::*;
    let mut c = Cfg {
        size: name.into(), nodes: 2, actors: vec![G, B, Reg], uses: 0,
        work: vec![(G, 1, Create(true)), (B, 1, Create(true))], open: false, held: true,
        window: None, skew: 0, max_time: 0, max: [1, 1, 1, 0, 0, 1, 0], max_log: 6, max_sends: 4,
        unique: UniqueKey::KernelRegistryActor, retry: ClientRetry::KeyedRepeatGetsFirstReceipt,
        msg_send: MsgSend::KernelRedeliversFromCommit, takeover: Takeover::WhenOwnerLost, design: LogDesign::PerNodeLogSealed,
        adopt: AdoptRule::AsWritten, seen: SeenReading::Unexpired, fix: Fix::Off, grant: GrantRule::AsWritten,
        attempt: AttemptTaken::On, claim_id: ClaimId::Slot, rounds: 1, check: Check::Safety,
    };
    match name {
        "slice" => {}
        "v3" => {
            c.nodes = 3;
            c.work.push((G, 2, Close));
            c.max = [1, 2, 1, 0, 1, 1, 0];
        }
        "vagain" => { c.actors = vec![B, Reg]; c.work = vec![(B, 1, Create(true)), (B, 2, Create(true))] }
        "gonly" => { c.actors = vec![G, Reg]; c.work = vec![(G, 1, Create(true))] }
        "gclose" => { c.actors = vec![G, Reg]; c.work = vec![(G, 1, Create(true)), (G, 2, Close)] }
        "uslice" => { c.actors = vec![G, B, C]; c.uses = 1; c.open = true; c.work = vec![(G, 1, Spend(0)), (B, 1, Spend(0))] }
        "u3" => {
            c.nodes = 3;
            c.actors = vec![G, B, C];
            c.uses = 2;
            c.open = true;
            c.work = vec![(G, 1, Spend(0)), (B, 1, Spend(0)), (B, 2, Spend(1))];
            c.max = [1, 2, 1, 0, 1, 1, 0];
        }
        "f10" => { // one key sent with two operations: Verus finding F10's case
            c.actors = vec![G, B, C];
            c.uses = 2;
            c.open = true;
            c.work = vec![(G, 1, Spend(0)), (B, 1, Spend(0)), (B, 1, Spend(1))];
            c.max = [1, 0, 0, 0, 0, 1, 0];
        }
        "usame" => { c.actors = vec![B, C]; c.uses = 1; c.open = true; c.work = vec![(B, 1, Spend(0)), (B, 2, Spend(0))] }
        "w" => {
            c.actors = vec![B, C];
            c.uses = 1;
            c.work = vec![(B, 1, Create(false)), (B, 1, Spend(0))];
            c.window = Some(6); // S2's WINDOW and SKEW, which 2.1's limits allow (MSG_BOUND 3)
            c.skew = 1;
            c.max_time = 12; // twice past the window
            c.max[SKEWS] = 1;
        }
        _ => panic!("unknown size {name}: slice, v3, vagain, gonly, gclose, uslice, u3, usame, w, f10"),
    }
    c
}

fn set(c: &mut Cfg, kv: &str) {
    let (k, v) = kv.split_once('=').expect("--set NAME=Value");
    let n = || v.parse::<u8>().expect("a number");
    let on = || v == "on" || v == "true";
    match k {
        "NODES" => c.nodes = n(),
        "CRASHES" => c.max[CRASHES] = n(),
        "STEALS" => c.max[STEALS] = n(),
        "DROPS" => c.max[DROPS] = n(),
        "LAPSES" => c.max[LAPSES] = n(),
        "ADOPTS" => c.max[ADOPTS] = n(),
        "RELOADS" => c.max[RELOADS] = n(),
        "SKEWS" => c.max[SKEWS] = n(),
        "MAX_LOG" => c.max_log = n(),
        "WINDOW" => c.window = if v == "none" { None } else { Some(v.parse().unwrap()) },
        "SKEW" => c.skew = v.parse().unwrap(),
        "MAX_TIME" => c.max_time = n(),
        "USES" => c.uses = n(),
        "OPEN" => c.open = on(),
        "START_HELD" => c.held = on(),
        "SENDS" => c.max_sends = n(),
        "UNIQUE_KEY" => c.unique = match v { "KernelRegistryActor" => UniqueKey::KernelRegistryActor, "NotEnforced" => UniqueKey::NotEnforced, _ => panic!("{v}") },
        "CLIENT_RETRY" => c.retry = match v { "KeyedRepeatGetsFirstReceipt" => ClientRetry::KeyedRepeatGetsFirstReceipt, "UnkeyedErrorMayHaveApplied" => ClientRetry::UnkeyedErrorMayHaveApplied, _ => panic!("{v}") },
        "MSG_SEND" => c.msg_send = match v { "KernelRedeliversFromCommit" => MsgSend::KernelRedeliversFromCommit, "AtMostOnce" => MsgSend::AtMostOnce, _ => panic!("{v}") },
        "ADOPT" => c.adopt = match v { "AsWritten" => AdoptRule::AsWritten, "F4Default" => AdoptRule::F4Default, _ => panic!("{v}") },
        "GOTCLAIM_SEEN" => c.seen = match v { "Unexpired" => SeenReading::Unexpired, "ExpiredOrNot" => SeenReading::ExpiredOrNot, _ => panic!("{v}") },
        "FIX" => c.fix = match v { "Off" => Fix::Off, "Fresh" => Fix::Fresh, "FreshRepeat" => Fix::FreshRepeat, _ => panic!("{v}") },
        "GRANT" => c.grant = match v { "AsWritten" => GrantRule::AsWritten, "WaitWhileClaimed" => GrantRule::WaitWhileClaimed, _ => panic!("{v}") },
        "ATTEMPT_TAKEN" => c.attempt = match v { "on" => AttemptTaken::On, "off" => AttemptTaken::Off, _ => panic!("{v}") },
        "CLAIM_ID" => c.claim_id = match v { "Slot" => ClaimId::Slot, "NoSlot" => ClaimId::NoSlot, _ => panic!("{v}") },
        "ROUNDS" => { c.rounds = n(); assert!((1..=2).contains(&c.rounds), "ROUNDS is 1 or 2") }
        "TAKEOVER" => c.takeover = match v { "WhenOwnerLost" => Takeover::WhenOwnerLost, "WhenNextNeeded" => Takeover::WhenNextNeeded, _ => panic!("{v}") },
        "LOG_DESIGN" => c.design = match v { "PerNodeLogSealed" => LogDesign::PerNodeLogSealed, "ZoneFollowers" => LogDesign::ZoneFollowers, "Raft" => LogDesign::Raft, _ => panic!("{v}") },
        _ => panic!("unknown constant {k}"),
    }
}
fn an(a: Actor) -> &'static str { match a { Actor::G => "g", Actor::B => "b", Actor::Reg => "reg", Actor::C => "c" } }
fn op_text(a: Actor, op: ReqOp) -> String {
    let x = if a == Actor::G { "P" } else { "B" };
    match op {
        ReqOp::Create(true) => format!("Create({x}, u)"),
        ReqOp::Create(false) => format!("Create({x})"),
        ReqOp::Close => format!("Close({x})"),
        ReqOp::Spend(s) => format!("Spend({x}, use {})", s + 1),
    }
}

fn second_values(c: &Cfg) -> String {
    let mut v = vec![];
    if c.unique == UniqueKey::NotEnforced { v.push("UNIQUE_KEY=NotEnforced") }
    if c.retry == ClientRetry::UnkeyedErrorMayHaveApplied { v.push("CLIENT_RETRY=UnkeyedErrorMayHaveApplied") }
    if c.msg_send == MsgSend::AtMostOnce { v.push("MSG_SEND=AtMostOnce") }
    if c.takeover == Takeover::WhenNextNeeded { v.push("TAKEOVER=WhenNextNeeded") }
    if v.is_empty() { "none (v2's design)".into() } else { v.join(", ") }
}
/// The readings of 4.4 and 4.5 a label names. FIX and ATTEMPT_TAKEN are always named: their defaults
/// are of two texts (FIX=Off is 31 October's GotClaim, ATTEMPT_TAKEN=on is R-21 of 1 November).
fn switches(c: &Cfg) -> String {
    let mut v = vec![];
    if c.adopt == AdoptRule::F4Default { v.push("ADOPT=F4Default (Verus finding F4's default for 4.5 Adopt, the protocol's since 1 November)") }
    if c.seen == SeenReading::ExpiredOrNot { v.push("GOTCLAIM_SEEN=ExpiredOrNot (not the protocol: the literal reading of GotClaim's key test)") }
    v.push(match c.fix {
        Fix::Off => "FIX=Off (GotClaim's taken branch as before 1 November)",
        Fix::Fresh => "FIX=Fresh (not the protocol: G-FRESH alone before GotClaim's taken answer)",
        Fix::FreshRepeat => "FIX=FreshRepeat (G-FRESH, then a repeat answered as Request would, before GotClaim's taken answer: Claims 1, the protocol's since 1 November)",
    });
    v.push(match c.attempt {
        AttemptTaken::On => "ATTEMPT_TAKEN=on (R-21: GotClaim takes only its own attempt's taken answer, the protocol's since the 1 November review)",
        AttemptTaken::Off => "ATTEMPT_TAKEN=off (no attempt number: the text before the 1 November review)",
    });
    if c.grant == GrantRule::WaitWhileClaimed { v.push("GRANT=WaitWhileClaimed (not the protocol: taken only for a bound slot)") }
    if c.claim_id == ClaimId::NoSlot { v.push("CLAIM_ID=NoSlot (a claim id without its slot: the text before 1 November)") }
    format!("; readings: {}", v.join(", "))
}
fn design_text(c: &Cfg) -> String { format!("LOG_DESIGN={:?}; second values: {}{}", c.design, second_values(c), switches(c)) }
fn size_text(c: &Cfg) -> String {
    let work: Vec<String> = c.work.iter().map(|&(a, k, op)| format!("k{k} {} on {}", op_text(a, op), an(a))).collect();
    format!(
        "claims {} ({} nodes; actors {}; GRANT_USES {}; workload {}{}; WINDOW {}; SKEW {}{}; {} crash, {} steal, {} drop, {} lapse, {} Adopt clear, {} reload{}{}{}; cuts: {}MAX_BATCH 1 with stage sending its own Append (4.10))",
        c.size, c.nodes,
        c.actors.iter().map(|&a| an(a)).collect::<Vec<_>>().join(", "),
        c.uses, work.join(", "),
        if c.open { "; P and B open at the start" } else { "" },
        c.window.map_or("none".into(), |w| w.to_string()), c.skew,
        if c.window.is_some() { format!(", MAX_TIME {}, {} skew step", c.max_time, c.max[SKEWS]) } else { String::new() },
        c.max[CRASHES], c.max[STEALS], c.max[DROPS], c.max[LAPSES], c.max[ADOPTS], c.max[RELOADS],
        if c.rounds > 1 && c.check != Check::Safety { ", 2 rounds of retries (a client answered with no receipt may send its request again once, as a new round)" } else { "" },
        if c.retry == ClientRetry::UnkeyedErrorMayHaveApplied { format!(", {} sends per request", c.max_sends) } else { String::new() },
        if c.check == Check::Safety { format!(", MAX_LOG {} (most records in one actor's log)", c.max_log) } else { String::new() },
        if c.held { "every actor starts held at epoch 1, by any node (README, reduction 12); " } else { "" },
    )
}

struct Opts { mode: String, sym: bool, depth: Option<usize>, runs: u64, seed: u64, time: u64, threads: usize, replay: Option<String> }

pub fn show(m: &CM, s: &St) -> String {
    let mut o = format!("    now {}  counts {:?}  bad {}\n", s.now, s.counts, s.bad);
    for &a in &m.c.actors {
        let x = &s.st[a.i()];
        o += &format!("    {}: epoch {} owner {:?} log [", an(a), x.epoch, x.owner);
        for (j, r) in x.log.iter().enumerate() {
            o += &format!("{}{j}:{:?} e{}", if j > 0 { ", " } else { "" }, r.op, r.epoch);
        }
        o += "]\n";
    }
    for (n, x) in s.nodes.iter().enumerate() {
        o += &format!("    n{n}: {}{}", if x.up { "up" } else { "DOWN" }, if x.leased { "" } else { " (lease out)" });
        for &a in &m.c.actors {
            let y = x.a[a.i()];
            if y.role != Role::Follower { o += &format!("  {}:{:?} e{} len {} inflight {:?} pend {:?}", an(a), y.role, y.epoch, y.len, y.inflight.map(|(p, r)| (p, r.op)), y.pend) }
        }
        o += "\n";
    }
    o += &format!("    wire {:?}\n    answers {:?}\n", s.wire.0, s.answers.0);
    o
}
fn replay(m: &CM, init: &St, acts: &[Action]) -> Option<St> {
    let mut s = init.clone();
    for &a in acts { s = m.next(&s, a)? }
    Some(s)
}
/// Removes steps while the run still ends in a bad state, so the printed run is short.
fn minimize(m: &CM, init: &St, mut p: Vec<Action>, bad: &dyn Fn(&St) -> bool) -> Vec<Action> {
    let ok = |q: &[Action]| replay(m, init, q).is_some_and(|s| bad(&s));
    loop {
        let mut changed = false;
        for k in [8usize, 4, 2, 1] { // drop a run of k steps
            let mut i = 0;
            while i + k <= p.len() {
                let q: Vec<Action> = p[..i].iter().chain(&p[i + k..]).copied().collect();
                if ok(&q) { p = q; changed = true } else { i += 1 }
            }
        }
        'pairs: for i in 0..p.len() { // drop two steps apart
            for j in i + 1..p.len() {
                let q: Vec<Action> = p.iter().enumerate().filter(|&(x, _)| x != i && x != j).map(|(_, a)| *a).collect();
                if ok(&q) { p = q; changed = true; break 'pairs }
            }
        }
        if !changed { return p }
    }
}
fn bad_of<'a>(m: &'a CM, id: &str) -> Option<Box<dyn Fn(&St) -> bool + 'a>> {
    if let Some(p) = props::PROPS.iter().chain(props::DIAGS).find(|p| p.id == id) { return Some(Box::new(move |s| !(p.f)(m, s))) }
    if m.c.check == Check::Quiescence && let Some(l) = props::LIVE.iter().find(|l| l.id == id) {
        return Some(Box::new(move |s| !(l.goal)(m, s) && m.terminal(s)));
    }
    None
}
fn trace(m: &CM, id: &str, init: &St, path: Vec<Action>) {
    let path = match bad_of(m, id) { Some(bad) => minimize(m, init, path, &*bad), None => path };
    let last = replay(m, init, &path).expect("replay");
    println!("    run of {} steps, from: {}", path.len(), show(m, init).trim_start());
    for (i, a) in path.iter().enumerate() { println!("    {:>2}. {a:?}", i + 1) }
    print!("{}", show(m, &last));
}
type Fail = Option<(St, Vec<Action>)>;

struct Outcome { results: Vec<(String, String)>, states: String, secs: f64, label: String }

fn verdict(failed: bool, wits: &[&str], reached: &dyn Fn(&str) -> bool, how: &str, sz: &str, clocks: bool) -> String {
    if failed { return format!("FAILS at {sz}") }
    let missing: Vec<&str> = wits.iter().copied().filter(|w| !reached(w)).collect();
    if !missing.is_empty() { return format!("vacuous at {sz} (witness {} not reached)", missing.join(", ")) }
    format!("checked to {sz}{how}{}", if clocks { ", assumes every clock within SKEW" } else { "" })
}
fn word(v: &str) -> String {
    let v = if v.starts_with('[') { v.split_once("] ").map_or(v, |x| x.1) } else { v };
    if v.starts_with("FAILS") { "FAILS".into() } else if v.starts_with("vacuous") { "vacuous".into() } else if v.starts_with("incomplete") { "incomplete".into() } else { "checked".into() }
}

fn report(m: &CM, failed: &dyn Fn(&str) -> Fail, reached: &dyn Fn(&str) -> bool, how: &str, incomplete: bool) -> Vec<(String, String)> {
    let c = &m.c;
    let sz = format!("claims {}", c.size);
    let mut results = vec![];
    let mut line = |id: &str, v: String, f: Fail| {
        let v = if incomplete && f.is_none() && !v.starts_with("vacuous") { format!("incomplete: the search stopped before it covered {sz}") } else { v };
        println!("  {:<44} {}", id, v);
        if let Some((i, p)) = f { trace(m, id, &i, p) }
        results.push((id.split(' ').next().unwrap().to_string(), word(&v)));
    };
    if c.check == Check::Safety {
        println!("properties:");
        for p in props::PROPS.iter().filter(|p| (p.on)(m)) {
            let f = failed(p.id);
            let mut v = verdict(f.is_some(), p.wits, reached, how, &sz, false);
            if p.id.starts_with("M-3") && !v.starts_with("FAILS") { v += &format!("; its refused half (an Outcome(m, refused) that applies Bounced) is vacuous at {sz}: GiveUp is never refused") }
            line(p.id, v, f);
        }
        println!("diagnostics (not section 5 properties):");
        for p in props::DIAGS.iter().filter(|p| (p.on)(m)) {
            let f = failed(p.id);
            let fails = f.is_some();
            println!("  {:<44} {}", p.id, if fails { "fails" } else { "holds" });
            if let Some((i, q)) = f { trace(m, p.id, &i, q) }
            results.push((p.id.split(' ').next().unwrap().to_string(), if fails { "fails".into() } else { "holds".into() }));
        }
        println!("witnesses:");
        for w in props::WITS.iter().filter(|w| (w.on)(m)) {
            let r = reached(w.id);
            println!("  {:<14} {:<12} {}", w.id, if r { "reached" } else { "NOT REACHED" }, w.text);
            results.push((w.id.into(), if r { "reached".into() } else { "not-reached".into() }));
        }
    } else {
        let kind = if c.check == Check::Fair { "under fairness" } else { "checked as quiescence" };
        println!("properties (liveness, {kind}):");
        for (i, l) in props::LIVE.iter().enumerate().filter(|(_, l)| (l.on)(m)) {
            if c.check == Check::Fair && i == props::QUIET { continue }
            let f = failed(l.id);
            let how2 = if c.check == Check::Fair { format!("{how}, assumes {}", l.assumes) } else { format!("{how}, checked as quiescence") };
            let mut v = verdict(f.is_some(), &[props::WIT_L[i]], reached, &how2, &sz, false);
            if i == 0 && c.takeover == Takeover::WhenNextNeeded { v = format!("[the replaced L-1 of 2.2's TAKEOVER row: work for an actor leads to its being served] {v}") }
            line(l.id, v, f);
        }
        for (i, l) in props::LIVE.iter().enumerate().filter(|(_, l)| (l.on)(m)) {
            if c.check == Check::Fair && i == props::QUIET { continue }
            let r = reached(props::WIT_L[i]);
            println!("  {:<14} {:<12} a run with a crash or a steal that ends with {} reached", props::WIT_L[i], if r { "reached" } else { "NOT REACHED" }, l.id);
            results.push((props::WIT_L[i].into(), if r { "reached".into() } else { "not-reached".into() }));
        }
    }
    results
}

fn run_stateright(m: CM, o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let dfs = o.mode == "dfs";
    let mut b = m.c.clone();
    b.size = m.c.size.clone();
    let km = CM { c: b };
    let mut cb = m.checker().threads(o.threads).timeout(Duration::from_secs(o.time));
    if o.sym && dfs { cb = cb.symmetry_fn(model_representative) }
    if let Some(d) = o.depth { cb = cb.target_max_depth(d) }
    let mut ch: Box<dyn Checker<CM>> = if dfs { Box::new(cb.spawn_dfs()) } else { Box::new(cb.spawn_bfs()) };
    let mut last = 0;
    while !ch.is_done() {
        std::thread::sleep(Duration::from_millis(200));
        let e = t0.elapsed().as_secs();
        if e >= last + 30 { last = e; eprintln!("  .. {e} s: {} unique states", ch.unique_state_count()) }
    }
    for h in ch.handles() { h.join().expect("checker thread") }
    let secs = t0.elapsed().as_secs_f64();
    let timed_out = secs + 1.0 >= o.time as f64;
    let mut search = (if dfs { "DFS" } else { "BFS" }).to_string();
    if o.sym && dfs { search += " with symmetry reduction over nodes" }
    if o.sym && !dfs { search += " (--sym ignored: Stateright applies symmetry in DFS only)" }
    if let Some(d) = o.depth { search += &format!(", depth-bounded: every run of at most {} steps", d.saturating_sub(2)) } else if !timed_out { search += ", exhaustive" }
    if timed_out { search += &format!(", STOPPED at the {} s limit: incomplete", o.time) }
    println!("states: {} unique, {} generated, max depth {}; {:.1} s; threads {}; {}", ch.unique_state_count(), ch.state_count(), ch.max_depth(), secs, o.threads, search);
    let how = format!(" ({search}), {}", design_text(&km.c));
    let failed = |id: &str| -> Fail {
        ch.discovery(stat(id)?).map(|p| { let v = p.into_vec(); (v[0].0.clone(), v.into_iter().filter_map(|x| x.1).collect()) })
    };
    let reached = |w: &str| flagged(w) || stat(w).is_some_and(|w| ch.discovery(w).is_some());
    let results = report(&km, &failed, &reached, &how, timed_out || o.depth.is_some());
    Outcome { results, states: format!("{} unique", ch.unique_state_count()), secs, label: format!("{}{how}", size_text(&km.c)) }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
}

fn run_sim(m: CM, o: &Opts) -> Outcome {
    use std::collections::{BTreeMap, BTreeSet};
    let t0 = Instant::now();
    let depth = o.depth.unwrap_or(400);
    let m = std::sync::Arc::new(m);
    let per = o.runs.div_ceil(o.threads as u64);
    let deadline = t0 + Duration::from_secs(o.time);
    type Acc = (u64, u64, u64, BTreeMap<String, (St, Vec<Action>)>, BTreeSet<String>, usize);
    let hs: Vec<_> = (0..o.threads).map(|t| {
        let m = m.clone();
        let seed = o.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(t as u64 * 0x1000_0001) | 1;
        std::thread::spawn(move || -> Acc {
            let (mut runs, mut steps, mut ends, mut fails, mut seen, mut longest) = (0, 0, 0, BTreeMap::new(), BTreeSet::new(), 0);
            let mut rng = Rng(seed);
            let inits = m.init();
            let mut acts = Vec::new();
            for _ in 0..per {
                if Instant::now() > deadline { break }
                runs += 1;
                let mut s = inits[rng.below(inits.len())].clone();
                let s0 = s.clone();
                let mut path = vec![];
                for _ in 0..depth {
                    steps += 1;
                    longest = longest.max(s.st.iter().map(|x| x.log.len()).max().unwrap_or(0));
                    if m.c.check == Check::Safety {
                        for p in props::PROPS.iter().chain(props::DIAGS).filter(|p| (p.on)(&m)) {
                            if !fails.contains_key(p.id) && !(p.f)(&m, &s) { fails.insert(p.id.to_string(), (s0.clone(), path.clone())); }
                        }
                        for w in props::WITS.iter() { if let Some(f) = w.f && f(&m, &s) { seen.insert(w.id.to_string()); } }
                    }
                    acts.clear();
                    m.actions(&s, &mut acts);
                    let mut next: Vec<(Action, St)> = acts.drain(..).filter_map(|a| m.next(&s, a).map(|t| (a, t))).collect();
                    if next.is_empty() {
                        ends += 1;
                        if m.c.check != Check::Safety {
                            for (i, l) in props::LIVE.iter().enumerate().filter(|(_, l)| (l.on)(&m)) {
                                if !(l.goal)(&m, &s) { fails.entry(l.id.to_string()).or_insert((s0.clone(), path.clone())); }
                                else if props::faults(&s) && (l.ending)(&m, &s) { seen.insert(props::WIT_L[i].to_string()); }
                            }
                        }
                        break;
                    }
                    let (a, t) = next.swap_remove(rng.below(next.len()));
                    path.push(a);
                    s = t;
                }
            }
            (runs, steps, ends, fails, seen, longest)
        })
    }).collect();
    let (mut runs, mut steps, mut ends, mut fails, mut seen, mut longest) = (0, 0, 0, BTreeMap::new(), BTreeSet::new(), 0);
    for h in hs {
        let (r, s, e, f, w, l) = h.join().expect("simulation thread");
        runs += r; steps += s; ends += e; longest = longest.max(l);
        for (k, v) in f { fails.entry(k).or_insert(v); }
        seen.extend(w);
    }
    let secs = t0.elapsed().as_secs_f64();
    println!("simulation: {runs} runs, {steps} states visited, {ends} runs ended with no step enabled; depth bound {depth}; {secs:.1} s; threads {}; seed {}; longest log {longest} records", o.threads, o.seed);
    let how = format!(" (random simulation: {runs} runs of up to {depth} states each, seed {}), {}", o.seed, design_text(&m.c));
    let failed = |id: &str| fails.get(id).cloned();
    let reached = |w: &str| flagged(w) || seen.contains(w);
    let results = report(&m, &failed, &reached, &how, false);
    Outcome { results, states: format!("{steps} visited in {runs} runs"), secs, label: format!("{}{how}", size_text(&m.c)) }
}

fn run_fair(m: CM, o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let g = fair::build(&m, t0 + Duration::from_secs(o.time));
    println!("graph: {} states, {} transitions; built in {:.1} s (one thread){}", g.len(), g.transitions, t0.elapsed().as_secs_f64(),
        if g.complete { "" } else { "; STOPPED at the time limit: incomplete, no result" });
    if !g.complete {
        let label = format!("{} (fair-cycle search stopped at the {} s limit: incomplete), {}", size_text(&m.c), o.time, design_text(&m.c));
        return Outcome { results: vec![("all".into(), "incomplete".into())], states: format!("> {} unique", g.len()), secs: t0.elapsed().as_secs_f64(), label };
    }
    let how = format!(" (fair-cycle search over the whole state graph, exhaustive), {}", design_text(&m.c));
    let mut fails = std::collections::BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for (i, l) in props::LIVE.iter().enumerate().filter(|(i, l)| (l.on)(&m) && *i != props::QUIET) {
        if g.witnessed(i) { seen.insert(props::WIT_L[i].to_string()); }
        if let Some(v) = g.check(&m, i) {
            println!("  {}: fair set of {} states; its steps that stay in it: {:?}", l.id, v.size, v.loop_steps);
            fails.insert(l.id.to_string(), (v.init, v.path));
        } else {
            println!("  {}: goal false in {} states, none in a fair cycle", l.id, g.open(i));
        }
    }
    let failed = |id: &str| fails.get(id).cloned();
    let reached = |w: &str| seen.contains(w);
    let results = report(&m, &failed, &reached, &how, false);
    Outcome { results, states: format!("{} unique", g.len()), secs: t0.elapsed().as_secs_f64(), label: format!("{}{how}", size_text(&m.c)) }
}

/// --mode=replay --replay=FILE: takes the steps FILE lists, one per line as a trace prints them (an
/// action's `{:?}`; `#` starts a comment), from each start state in turn. Not a search: it says only
/// whether the model can take that run, and what each property says along it.
fn run_replay(m: CM, o: &Opts) -> Outcome {
    let t0 = Instant::now();
    let file = o.replay.clone().expect("--replay=FILE");
    let text = std::fs::read_to_string(&file).expect("replay file");
    let want: Vec<String> = text.lines().map(|l| l.split('#').next().unwrap().trim().to_string()).filter(|l| !l.is_empty()).collect();
    let mut best: Option<(usize, St, Vec<(Action, St)>)> = None;
    let mut acts = Vec::new();
    for (j, s0) in m.init().into_iter().enumerate() {
        let (mut s, mut path) = (s0.clone(), vec![]);
        for w in &want {
            acts.clear();
            m.actions(&s, &mut acts);
            let Some((a, t)) = acts.iter().find_map(|&a| (format!("{a:?}") == *w).then(|| m.next(&s, a).map(|t| (a, t))).flatten()) else { break };
            path.push((a, t.clone()));
            s = t;
        }
        if best.as_ref().is_none_or(|b| path.len() > b.2.len()) { best = Some((j, s0, path)) }
        if best.as_ref().unwrap().2.len() == want.len() { break }
    }
    let (j, s0, path) = best.expect("a start state");
    let done = path.len() == want.len();
    println!("replay: {file}: {} steps listed; from start state {j} the model takes {}", want.len(), path.len());
    println!("    from: {}", show(&m, &s0).trim_start());
    let mut fails: Vec<(String, usize)> = vec![];
    let bad_now = |s: &St, fails: &mut Vec<(String, usize)>, k: usize| {
        let ps: Vec<&props::P> = props::PROPS.iter().chain(props::DIAGS).filter(|p| (p.on)(&m)).collect();
        for p in ps { if !(p.f)(&m, s) && !fails.iter().any(|f| f.0 == p.id) { fails.push((p.id.to_string(), k)) } }
    };
    bad_now(&s0, &mut fails, 0);
    for (k, (a, t)) in path.iter().enumerate() {
        println!("    {:>2}. {a:?}", k + 1);
        bad_now(t, &mut fails, k + 1);
    }
    let last = path.last().map_or(s0.clone(), |x| x.1.clone());
    print!("{}", show(&m, &last));
    if !done {
        acts.clear();
        m.actions(&last, &mut acts);
        println!("    step {} not enabled: {}", path.len() + 1, want[path.len()]);
        for a in acts.iter().filter(|&&a| m.next(&last, a).is_some()) { println!("      enabled: {a:?}") }
    }
    let end = m.terminal(&last);
    println!("    the last state {} (no step but a client's second round enabled)", if end { "ends the run" } else { "does not end the run" });
    println!("    pending {:#b}, excused {:#b}, again {:?}", last.pending, last.excused, last.again);
    let mut results = vec![("replay".to_string(), if done { "complete".to_string() } else { format!("stopped-at-step-{}", path.len() + 1) })];
    println!("properties along the run (safety and diagnostics at every state; liveness goals at the last state):");
    for p in props::PROPS.iter().chain(props::DIAGS).filter(|p| (p.on)(&m)) {
        let f = fails.iter().find(|f| f.0 == p.id);
        println!("  {:<44} {}", p.id, f.map_or("holds along the run".to_string(), |f| format!("false from step {}", f.1)));
        results.push((p.id.split(' ').next().unwrap().to_string(), if f.is_some() { "false".into() } else { "true".into() }));
    }
    if m.live() {
        for l in props::LIVE.iter().filter(|l| (l.on)(&m)) {
            let g = (l.goal)(&m, &last);
            println!("  {:<44} goal {} at the last state{}", l.id, if g { "true" } else { "false" }, if end { ", which ends the run" } else { "" });
            results.push((l.id.split(' ').next().unwrap().to_string(), format!("{}{}", if g { "true" } else { "false" }, if end { "-at-end" } else { "-not-ended" })));
        }
    }
    let how = format!(" (replay of {file}, {} of {} steps taken: a single run, not a search), {}", path.len(), want.len(), design_text(&m.c));
    Outcome { results, states: format!("{} steps replayed", path.len()), secs: t0.elapsed().as_secs_f64(), label: format!("{}{how}", size_text(&m.c)) }
}

fn model_representative(s: &St) -> St { model::representative(s) }

/// The static name Stateright knows a property or witness by.
fn stat(id: &str) -> Option<&'static str> {
    props::PROPS.iter().chain(props::DIAGS).map(|p| p.id).chain(props::WITS.iter().map(|w| w.id))
        .chain(props::LIVE.iter().map(|l| l.id)).chain(props::WIT_L).find(|&x| x == id)
}

/// A 64-bit FNV-1a hash of this binary, so each log line names the model version it ran.
fn binary_hash() -> String {
    let bytes = std::env::current_exe().and_then(std::fs::read).unwrap_or_default();
    let h = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    format!("{h:016x}")
}

fn utc() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, sod) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (mo <= 2) as i64;
    format!("{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z", sod / 3600, sod % 3600 / 60, sod % 60)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("usage: claims-model check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym] [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]");
        std::process::exit(2);
    }
    let mut c: Option<Cfg> = None;
    let mut sets = vec![];
    let mut o = Opts { mode: "bfs".into(), sym: false, depth: None, runs: 100_000, seed: 1, time: 600, threads: 4, replay: None };
    let mut check = Check::Safety;
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        let (k, v) = a.split_once('=').map(|(k, v)| (k, v.to_string())).unwrap_or((a.as_str(), String::new()));
        match k {
            "--size" => c = Some(size(&v)),
            "--set" => sets.push(if v.is_empty() { it.next().expect("--set NAME=Value").clone() } else { v }),
            "--mode" => o.mode = v,
            "--sym" => o.sym = true,
            "--depth" => o.depth = Some(v.parse().unwrap()),
            "--runs" => o.runs = v.parse().unwrap(),
            "--seed" => o.seed = v.parse().unwrap(),
            "--time" => o.time = v.parse().unwrap(),
            "--threads" => o.threads = v.parse().unwrap(),
            "--replay" => o.replay = Some(v),
            "--check" => check = match v.as_str() { "safety" => Check::Safety, "quiescence" => Check::Quiescence, "fair" => Check::Fair, _ => panic!("--check={v}") },
            _ => panic!("unknown argument {a}"),
        }
    }
    let mut c = c.expect("--size=<name>");
    for kv in &sets { set(&mut c, kv) }
    c.check = check;
    let m = CM { c };
    let bin = binary_hash();
    println!("claims-model check | {} | {} | check {:?} | mode {} | binary {bin}", size_text(&m.c), design_text(&m.c), check, o.mode);
    let out = if check == Check::Fair { run_fair(m, &o) } else if o.mode == "sim" { run_sim(m, &o) } else if o.mode == "replay" { run_replay(m, &o) } else { run_stateright(m, &o) };
    let res: Vec<String> = out.results.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let bad = out.results.iter().any(|(_, v)| v == "FAILS");
    let inc = out.results.iter().any(|(_, v)| v == "incomplete");
    println!("result: {}", if bad { "SOME PROPERTY FAILS" } else if inc { "incomplete: no property fails in the part covered" } else { "no property fails" });
    println!("label: {}", out.label);
    if let Ok(path) = std::env::var("SM_LOG") {
        let line = format!("{} | {} | {} | states {} | {:.1} s | {} | binary {bin}\n", utc(), std::env::var("SM_CMD").unwrap_or_default(), res.join(" "), out.states, out.secs, out.label);
        use std::io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| f.write_all(line.as_bytes())).expect("SM_LOG");
    }
}
