//! barrier-model check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym]
//!     [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
//! barrier-model replay --size=<name> [--set NAME=Value ...] --script=<file>
//! barrier-model batch --list=<file>      (one run slot for several short checks)
//!
//! Prints each property's result and label, the states explored and each witness, and appends
//! one line to the file named by env SM_LOG (UTC time, env SM_CMD, results, states, seconds,
//! label). Env SM_TRACE=full also prints the state after every step of a reported trace. A
//! replay takes a written run, one step per line, and reports every property after each step.

mod fair;
mod model;
mod props;

use model::*;
use stateright::{Checker, Model};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn size(name: &str) -> Cfg {
    let mut c = Cfg {
        size: name.to_string(),
        nodes: 2,
        actors: 2,
        changes: 1,
        keys: 0,
        moves: 1,
        max_batch: 1,
        flush: false,
        skew: 0,
        lease: 1,
        poll: 1,
        max_time: 2,
        max_crashes: 1,
        max_steals: 1,
        max_drops: 1,
        max_skews: 1,
        held: false,
        off0: false,
        offs: None,
        check: Check::Safety,
        design: LogDesign::PerNodeLogSealed,
        cte: ChangeTakesEffect::BarrierBeforeAnswer,
        fence: Fence::AtAppend,
        nos: NewOwnerSnapshot::OffAnswerPath,
        batch: Batch::ManyActorsPerWrite,
        retry: ClientRetry::KeyedRepeatGetsFirstReceipt,
        takeover: Takeover::WhenOwnerLost,
        slot: AdoptSlot::OnlyDroppedPart,
        clocks: true,
        fix_record: false,
        fix_decide: false,
        fix_reads: false,
        fix_stable: false,
        eager: false,
    };
    // Named sizes. "slice" is 4.10's BARRIER slice size; the others push past it.
    let words: Vec<&str> = name.split('-').collect();
    for w in &words {
        match *w {
            "slice" => {}
            "read" => c.skew = 1,
            "held" => c.held = true,
            "batch" => {
                c.max_batch = 2;
                c.flush = true;
            }
            "g" => c.actors = 3,
            "reg" => c.actors = 4,
            "two" => {
                c.changes = 2;
                c.moves = 2;
            }
            "n3" => c.nodes = 3,
            "e4" => {
                c.max_steals = 2;
                c.max_crashes = 1;
            }
            "big" => {
                c.nodes = 3;
                c.actors = 3;
                c.changes = 2;
                c.moves = 2;
                c.max_batch = 2;
                c.flush = true;
                c.max_steals = 2;
            }
            _ => panic!("unknown size word {w} (slice, read, held, batch, g, reg, two, n3, e4, big)"),
        }
    }
    c
}

fn on(v: &str) -> bool {
    match v {
        "on" | "true" | "1" => true,
        "off" | "false" | "0" => false,
        _ => panic!("expected on or off, got {v}"),
    }
}

fn set(c: &mut Cfg, kv: &str) {
    let (k, v) = kv.split_once('=').expect("NAME=Value");
    let n = || v.parse::<u8>().unwrap_or_else(|_| panic!("{k}: a number"));
    match k {
        "NODES" => c.nodes = n() as usize,
        "ACTORS" => c.actors = n() as usize,
        "CHANGES" => c.changes = n(),
        "MOVES" => c.moves = n(),
        "KEYS" => c.keys = n(),
        "MAX_BATCH" => c.max_batch = n() as usize,
        "FLUSH" => c.flush = on(v),
        "SKEW" => c.skew = n() as i8,
        "LEASE" => c.lease = n() as i8,
        "POLL" => c.poll = n() as i8,
        "MAX_TIME" => c.max_time = n(),
        "MAX_CRASHES" => c.max_crashes = n(),
        "MAX_STEALS" => c.max_steals = n(),
        "MAX_DROPS" => c.max_drops = n(),
        "MAX_SKEWS" => c.max_skews = n(),
        "HELD" => c.held = on(v),
        "OFF0" => c.off0 = on(v),
        "OFFSETS" => c.offs = Some(v.split(':').map(|x| x.parse::<i8>().expect("OFFSETS: offsets joined by ':'")).collect()),
        "LOG_DESIGN" => {
            c.design = match v {
                "PerNodeLogSealed" => LogDesign::PerNodeLogSealed,
                "ZoneFollowers" => LogDesign::ZoneFollowers,
                "Raft" => LogDesign::Raft,
                _ => panic!("LOG_DESIGN: PerNodeLogSealed | ZoneFollowers | Raft"),
            }
        }
        "CHANGE_TAKES_EFFECT" => {
            c.cte = match v {
                "BarrierBeforeAnswer" => ChangeTakesEffect::BarrierBeforeAnswer,
                "WithinPollPeriod" => ChangeTakesEffect::WithinPollPeriod,
                _ => panic!("CHANGE_TAKES_EFFECT: BarrierBeforeAnswer | WithinPollPeriod"),
            }
        }
        "FENCE" => {
            c.fence = match v {
                "AtAppend" => Fence::AtAppend,
                "RecheckOwnerBeforeReply" => Fence::RecheckOwnerBeforeReply,
                _ => panic!("FENCE: AtAppend | RecheckOwnerBeforeReply"),
            }
        }
        "NEW_OWNER_SNAPSHOT" => {
            c.nos = match v {
                "OffAnswerPath" => NewOwnerSnapshot::OffAnswerPath,
                "BeforeFirstReply" => NewOwnerSnapshot::BeforeFirstReply,
                _ => panic!("NEW_OWNER_SNAPSHOT: OffAnswerPath | BeforeFirstReply"),
            }
        }
        "BATCH" => {
            c.batch = match v {
                "ManyActorsPerWrite" => Batch::ManyActorsPerWrite,
                "OneActorPerWrite" => Batch::OneActorPerWrite,
                _ => panic!("BATCH: ManyActorsPerWrite | OneActorPerWrite"),
            }
        }
        "CLIENT_RETRY" => {
            c.retry = match v {
                "KeyedRepeatGetsFirstReceipt" => ClientRetry::KeyedRepeatGetsFirstReceipt,
                "UnkeyedErrorMayHaveApplied" => ClientRetry::UnkeyedErrorMayHaveApplied,
                _ => panic!("CLIENT_RETRY: KeyedRepeatGetsFirstReceipt | UnkeyedErrorMayHaveApplied"),
            }
        }
        "TAKEOVER" => {
            c.takeover = match v {
                "WhenOwnerLost" => Takeover::WhenOwnerLost,
                "WhenNextNeeded" => Takeover::WhenNextNeeded,
                _ => panic!("TAKEOVER: WhenOwnerLost | WhenNextNeeded"),
            }
        }
        "ADOPT_SLOT" => {
            c.slot = match v {
                "OnlyDroppedPart" => AdoptSlot::OnlyDroppedPart,
                "AsWritten" => AdoptSlot::AsWritten,
                _ => panic!("ADOPT_SLOT: OnlyDroppedPart | AsWritten"),
            }
        }
        "CLOCKS" => {
            c.clocks = match v {
                "exact" => true,
                "free" => false,
                _ => panic!("CLOCKS: exact | free"),
            }
        }
        "FIX_LEASE_RECORD" => c.fix_record = on(v),
        "FIX_DECIDE_LEASE" => c.fix_decide = on(v),
        "FIX_ADOPT_READS" => c.fix_reads = on(v),
        "FIX_STABLE_VERSION" => c.fix_stable = on(v),
        "EAGER" => c.eager = on(v),
        _ => panic!("unknown NAME {k}"),
    }
    c.size = format!("{} + {kv}", c.size);
}

fn check_cfg(c: &mut Cfg) {
    assert!((1..=3).contains(&c.nodes), "NODES is 1 to 3");
    assert!((2..=NA).contains(&c.actors), "ACTORS is 2 to 4 (c, b, g, reg)");
    assert!((1..=2).contains(&c.changes), "CHANGES is 1 or 2");
    if c.keys == 0 {
        c.keys = c.changes; // the default workload: one key per change
    }
    assert!((c.changes..=3).contains(&c.keys), "KEYS is CHANGES to 3");
    assert!((1..=2).contains(&c.max_batch), "MAX_BATCH is 1 or 2");
    if let Some(o) = &c.offs {
        assert!(o.len() == c.nodes && o.iter().all(|x| x.abs() <= c.skew), "OFFSETS: one offset per node, each within SKEW");
    }
    assert!(c.max_batch == 1 || c.flush, "MAX_BATCH 2 needs Flush (FLUSH=on)");
    assert!(
        c.fence == Fence::AtAppend || c.nos == NewOwnerSnapshot::BeforeFirstReply,
        "FENCE=RecheckOwnerBeforeReply needs NEW_OWNER_SNAPSHOT=BeforeFirstReply (2.2)"
    );
}

/// The label of section 6, without the "checked to" verb.
fn label(c: &Cfg) -> String {
    let actors: Vec<&str> = ACTOR[..c.actors].to_vec();
    let mut second = vec![];
    if c.cte != ChangeTakesEffect::BarrierBeforeAnswer {
        second.push(format!("CHANGE_TAKES_EFFECT={:?} (POLL {})", c.cte, c.poll));
    }
    if c.fence != Fence::AtAppend {
        second.push(format!("FENCE={:?}", c.fence));
    }
    if c.nos != NewOwnerSnapshot::OffAnswerPath {
        second.push(format!("NEW_OWNER_SNAPSHOT={:?}", c.nos));
    }
    if c.batch != Batch::ManyActorsPerWrite {
        second.push(format!("BATCH={:?}", c.batch));
    }
    if c.retry != ClientRetry::KeyedRepeatGetsFirstReceipt {
        second.push(format!("CLIENT_RETRY={:?}", c.retry));
    }
    if c.takeover != Takeover::WhenOwnerLost {
        second.push(format!("TAKEOVER={:?}", c.takeover));
    }
    let mut cuts = vec![];
    if !c.flush {
        cuts.push("stage sends its Append itself, with no Flush (4.10, MAX_BATCH 1)".to_string());
    }
    if c.held {
        cuts.push("n0 starts as Holder of every actor, loaded and with a lease (4.10's cut, which 4.10 licenses only for a slice not about failover; it only removes runs)".to_string());
    }
    if c.off0 {
        cuts.push("n0's clock starts at offset 0 (a cut of the initial states: n0's other starting offsets are not checked)".to_string());
    }
    if let Some(o) = &c.offs {
        cuts.push(format!("every clock starts at the offsets {o:?}, n0 first (a cut of the initial states: no other starting offsets are checked)"));
    }
    if c.check == Check::Quiescence {
        cuts.push("after MAX_TIME, Renew of a valid lease is off (5.3)".to_string());
    }
    if c.eager && c.check == Check::Safety {
        cuts.push("EAGER: BarrierScan, Ack and ReadDecide taken as soon as enabled (a partial-order reduction)".to_string());
    }
    if !c.clocks {
        cuts.push("CLOCKS=free, the clock-free over-approximation: G-LEASE always passes and G-BARRIER's read half always holds; no time, Skew, lease, renewal, lapse or read".to_string());
    }
    // The protocol of 1 November takes F4 option A, G-LATER and G-LEASE in ReadDecide as its text
    // (its section 9); the model keeps them as switches, so a label names which were on.
    let mut text = vec![];
    if c.slot == AdoptSlot::OnlyDroppedPart {
        text.push("ADOPT_SLOT=OnlyDroppedPart (F4 option A: Adopt clears the slot only when it holds the dropped part)");
    }
    if c.fix_record {
        text.push("FIX_LEASE_RECORD (G-LATER: StoreRenew keeps the later time)");
    }
    if c.fix_decide {
        text.push("FIX_DECIDE_LEASE (G-LEASE in ReadDecide)");
    }
    let mut fixes = vec![];
    if c.fix_reads {
        fixes.push("FIX_ADOPT_READS (Adopt drops reads decided under an older position)");
    }
    if c.fix_stable {
        fixes.push("FIX_STABLE_VERSION (FENCE's second value: the control version is read only from a restore no pending Snap can cut)");
    }
    let keys: Vec<String> = (1..=c.keys).map(|k| format!("k{k}")).collect();
    let tmax = c.max_time as i8 + c.lease + 4 * c.skew;
    format!(
        "barrier model {} = NODES {} actors {{{}}} CHANGES {} MAX_BATCH {} SKEW {} LEASE {} MAX_TIME {} (Tick to {}) \
         MAX_CRASHES {} MAX_STEALS {} MAX_DROPS {} MAX_SKEWS {} GRANT_USES 0; workload: Change requests with keys {}, at most {} other stagings (none at c), reads of any actor; \
         LOG_DESIGN={:?}; second values: {}; Adopt: {}; F6: the barrier's receipt from the control holder's view; \
         protocol text since 1 November, each a switch here: {}; candidate fixes not protocol text: {}; cuts: {}",
        c.size,
        c.nodes,
        actors.join(", "),
        c.changes,
        c.max_batch,
        c.skew,
        c.lease,
        c.max_time,
        tmax,
        c.max_crashes,
        c.max_steals,
        c.max_drops,
        c.max_skews,
        keys.join(", "),
        c.moves,
        c.design,
        if second.is_empty() { "none (v2's values)".to_string() } else { second.join(", ") },
        if c.slot == AdoptSlot::AsWritten { "as the protocol text wrote it before 1 November (ADOPT_SLOT=AsWritten)" } else { "F4 option A (ADOPT_SLOT=OnlyDroppedPart), the protocol text since 1 November" },
        if text.is_empty() { "none".to_string() } else { text.join(", ") },
        if fixes.is_empty() { "none".to_string() } else { fixes.join(", ") },
        if cuts.is_empty() { "none".to_string() } else { cuts.join("; ") },
    )
}

pub fn show(m: &BarrierModel, s: &St) -> String {
    let mut o = format!("    now {}  answered {:#04b}  broken {:#07b}\n", s.now, s.answered, s.broken);
    for a in 0..m.c.actors {
        let st = &s.store[a];
        let h = m.hist(s, a);
        let recs: Vec<String> = h
            .iter()
            .enumerate()
            .map(|(j, x)| format!("{j}:{:?} e{} cp{}{}", x.r.kind, x.r.epoch, x.r.cp, if x.late != 0 { format!(" late{:#04b}", x.late) } else { String::new() }))
            .collect();
        let owner = st.owner.map_or("none".to_string(), |o| format!("n{o}"));
        o += &format!("    {}: epoch {} owner {} log [{}]", ACTOR[a], st.epoch, owner, recs.join(", "));
        if m.recheck() {
            let areas: Vec<String> = st.areas.iter().map(|x| format!("e{}:{}", x.e, x.recs.len())).collect();
            o += &format!(" areas [{}]", areas.join(" "));
        }
        o += "\n";
    }
    for (n, x) in s.nodes.iter().enumerate() {
        let acts: Vec<String> = (0..m.c.actors)
            .map(|a| {
                let y = x.acts[a];
                let f = y.inflight.map_or(String::new(), |(p, r)| format!(" inflight p{p} {:?} cp{}", r.kind, r.cp));
                format!("{} {:?} e{} view {:?}{}", ACTOR[a], y.role, y.epoch, y.view, f)
            })
            .collect();
        o += &format!(
            "    n{n}: {} off {} clock {} adopted {} lease ({}, {}) store lease ({}, {}) renewing {:?} | {}\n",
            if x.up { "up" } else { "DOWN" },
            x.off,
            m.clock(s, n),
            x.adopted,
            x.lease.0,
            if x.lease.1 { "current" } else { "old" },
            s.lease[n].0,
            if s.lease[n].1 { "ver 0" } else { "ver > 0" },
            x.renewing,
            acts.join(" | ")
        );
        if !x.outbox.is_empty() || x.counted != [0; 2] || x.lapsed != [0; 2] || !x.reads.is_empty() {
            o += &format!("        outbox {:?} counted {:?} lapsed {:?} reads (w, answered) {:?}\n", x.outbox, x.counted, x.lapsed, x.reads);
        }
    }
    o += &format!("    wire {:?}\n", s.wire);
    o
}

fn trace(m: &BarrierModel, init: &St, actions: &[Action]) -> String {
    let full = std::env::var("SM_TRACE").is_ok_and(|v| v == "full");
    let mut o = String::new();
    let mut s = init.clone();
    if full {
        o += &show(m, &s);
    }
    for (i, a) in actions.iter().enumerate() {
        o += &format!("      {:>2}. {a:?}\n", i + 1);
        let eager = m.eager_after(&s, *a);
        if !eager.is_empty() {
            o += &format!("          then, by EAGER: {eager:?}\n");
        }
        s = m.next_state(&s, *a).expect("trace replays");
        if full {
            o += &show(m, &s);
        }
    }
    if !full {
        o += &show(m, &s);
    }
    o
}

/// Shortens a failing run: removes blocks of steps (8, 4, 2, then 1 long), from the end, while
/// the run still replays and still ends where the property fails, until no block can be removed.
fn minimize(m: &BarrierModel, init: &St, path: &[Action], f: props::F) -> Vec<Action> {
    let replay = |p: &[Action]| -> Option<St> {
        let mut s = init.clone();
        for a in p {
            s = m.next_state(&s, *a)?;
        }
        Some(s)
    };
    let mut cur = path.to_vec();
    loop {
        let mut changed = false;
        for k in [8, 4, 2, 1] {
            let mut i = cur.len();
            while i >= k {
                i -= 1;
                let lo = i + 1 - k;
                let mut cand = cur.clone();
                cand.drain(lo..=i);
                if replay(&cand).is_some_and(|s| !f(m, &s)) {
                    cur = cand;
                    changed = true;
                    i = lo.min(cur.len());
                }
            }
        }
        if !changed {
            return cur;
        }
    }
}

fn utc_now() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, rem) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if mo <= 2 { 1 } else { 0 };
    format!("{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Full: an exhaustive search; Partial: a depth-bounded one; Sample: random simulation.
#[derive(Clone, Copy, PartialEq)]
enum Search { Full, Partial, Sample }

struct Outcome {
    failed: Vec<(&'static str, St, Vec<Action>)>,
    reached: Vec<&'static str>,
    states: usize,
    complete: bool,
    search: String,
    kind: Search,
}

fn exhaustive(m: BarrierModel, dfs: bool, sym: bool, depth: Option<usize>, time: u64, threads: usize) -> Outcome {
    let t0 = Instant::now();
    let b = m.checker().threads(threads).timeout(Duration::from_secs(time));
    let b = if let Some(d) = depth { b.target_max_depth(d) } else { b };
    let b = if sym { b.symmetry_fn(representative) } else { b };
    let mut ch: Box<dyn Checker<BarrierModel>> = if dfs { Box::new(b.spawn_dfs()) } else { Box::new(b.spawn_bfs()) };
    let mut last = 0;
    while !ch.is_done() {
        std::thread::sleep(Duration::from_millis(250));
        let e = t0.elapsed().as_secs();
        if e >= last + 60 {
            last = e;
            eprintln!("  .. {e} s: {} unique states", ch.unique_state_count());
        }
    }
    for h in ch.handles() {
        h.join().expect("checker thread");
    }
    let complete = t0.elapsed().as_secs_f64() < time as f64 - 0.5;
    let model = ch.model();
    let kind = if depth.is_some() { Search::Partial } else { Search::Full };
    let mut out = Outcome { failed: vec![], reached: vec![], states: ch.unique_state_count(), complete, search: String::new(), kind };
    for p in props::props(&model.c) {
        if let Some(path) = ch.discovery(p.id) {
            let init = path.into_states()[0].clone();
            let path = ch.discovery(p.id).unwrap();
            out.failed.push((p.id, init, path.into_actions()));
        }
    }
    for w in props::wits(&model.c) {
        if ch.discovery(w.id).is_some() {
            out.reached.push(w.id);
        }
    }
    out.search = format!(
        "{}{}{}, max depth {}",
        if dfs { "DFS" } else { "BFS" },
        if sym { " with symmetry reduction over nodes" } else { "" },
        depth.map_or(String::new(), |d| {
            format!(", depth-bounded (--depth={d}): runs of at most {} steps, not all of them (a state first reached by a longer run is not searched again)", d - 1)
        }),
        ch.max_depth()
    );
    out
}

fn simulate(m: &BarrierModel, runs: u64, depth: usize, seed: u64, time: u64, threads: usize) -> Outcome {
    let t0 = Instant::now();
    let props = props::props(&m.c);
    let wits = props::wits(&m.c);
    let init = m.init_states();
    let results: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads as u64)
            .map(|t| {
                let (props, wits, init) = (&props, &wits, &init);
                sc.spawn(move || {
                    let mut rng = seed.wrapping_mul(0x9E3779B97F4A7C15).wrapping_add(t + 1);
                    let mut next = move || {
                        rng = rng.wrapping_add(0x9E3779B97F4A7C15);
                        let mut z = rng;
                        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
                        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
                        z ^ (z >> 31)
                    };
                    let mut failed: Vec<Option<(usize, Vec<Action>)>> = vec![None; props.len()];
                    let mut reached = vec![false; wits.len()];
                    let (mut steps, mut walks) = (0usize, 0u64);
                    let mut acts = vec![];
                    let (mut path_len, mut last) = (0usize, init[0].clone());
                    let sample = std::env::var("SM_SAMPLE").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                    while walks < runs.div_ceil(threads as u64) && t0.elapsed().as_secs() < time {
                        if t == 0 && walks > 0 && walks <= sample {
                            eprintln!("--- sample walk {walks}: {} steps\n{}", path_len, show(m, &last));
                        }
                        walks += 1;
                        let i = (next() % init.len() as u64) as usize;
                        let mut s = init[i].clone();
                        let mut path = vec![];
                        for d in 0..=depth {
                            steps += 1;
                            for (k, p) in props.iter().enumerate() {
                                if !(p.f)(m, &s) && failed[k].as_ref().is_none_or(|(_, q)| q.len() > path.len()) {
                                    failed[k] = Some((i, path.clone()));
                                }
                            }
                            for (k, w) in wits.iter().enumerate() {
                                if !reached[k] && (w.f)(m, &s) {
                                    reached[k] = true;
                                }
                            }
                            if d == depth {
                                break;
                            }
                            acts.clear();
                            m.actions(&s, &mut acts);
                            let succ: Vec<(Action, St)> = acts.iter().filter_map(|&a| m.next_state(&s, a).map(|t| (a, t))).collect();
                            if succ.is_empty() {
                                break;
                            }
                            let (a, t) = succ[(next() % succ.len() as u64) as usize].clone();
                            path.push(a);
                            s = t;
                        }
                        path_len = path.len();
                        last = s.clone();
                    }
                    (failed, reached, steps, walks)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut out = Outcome { failed: vec![], reached: vec![], states: 0, complete: true, search: String::new(), kind: Search::Sample };
    let mut walks = 0;
    let mut best: Vec<Option<(usize, Vec<Action>)>> = vec![None; props.len()];
    for (failed, reached, steps, w) in results {
        out.states += steps;
        walks += w;
        for (k, f) in failed.into_iter().enumerate() {
            if let Some(f) = f {
                if best[k].as_ref().is_none_or(|b| b.1.len() > f.1.len()) {
                    best[k] = Some(f);
                }
            }
        }
        for (k, r) in reached.into_iter().enumerate() {
            if r && !out.reached.contains(&wits[k].id) {
                out.reached.push(wits[k].id);
            }
        }
    }
    for (k, b) in best.into_iter().enumerate() {
        if let Some((i, path)) = b {
            out.failed.push((props[k].id, init[i].clone(), path));
        }
    }
    out.search = format!("random simulation, {walks} walks of at most {depth} steps, seed {seed}");
    out.complete = walks >= runs;
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("batch") {
        batch(&args);
        return;
    }
    let replaying = args.first().map(String::as_str) == Some("replay");
    if args.first().map(String::as_str) != Some("check") && !replaying {
        eprintln!("usage: barrier-model check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym] [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]");
        eprintln!("       barrier-model replay --size=<name> [--set NAME=Value ...] --script=<file>");
        std::process::exit(2);
    }
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("--{k}=")).map(str::to_string));
    let mut c = size(&get("size").unwrap_or_else(|| "slice".into()));
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--set" {
            set(&mut c, &args[i + 1]);
            i += 1;
        } else if let Some(kv) = args[i].strip_prefix("--set=") {
            set(&mut c, kv);
        }
        i += 1;
    }
    c.check = match get("check").as_deref() {
        None | Some("safety") => Check::Safety,
        Some("quiescence") => Check::Quiescence,
        Some("fair") => Check::Fair,
        Some(x) => panic!("--check: safety | quiescence | fair, not {x}"),
    };
    check_cfg(&mut c);
    let mode = get("mode").unwrap_or_else(|| "bfs".into());
    let sym = args.iter().any(|a| a == "--sym");
    let depth = get("depth").map(|v| v.parse::<usize>().unwrap());
    let runs = get("runs").map_or(100_000, |v| v.parse::<u64>().unwrap());
    let seed = get("seed").map_or(1, |v| v.parse::<u64>().unwrap());
    let time = get("time").map_or(1100, |v| v.parse::<u64>().unwrap());
    let threads = get("threads").map_or(4, |v| v.parse::<usize>().unwrap());
    let lbl = label(&c);
    let m = BarrierModel { c: c.clone() };
    if replaying {
        replay(&m, &lbl, &get("script").expect("--script=<file>"), &args);
        return;
    }
    println!("barrier-model check | {:?} | mode {mode}{}", c.check, if sym { " --sym" } else { "" });
    println!("  {lbl}");
    let t0 = Instant::now();
    let mut results: Vec<(String, String)> = vec![];
    let states;

    if c.check == Check::Fair {
        let g = fair::build(&m);
        states = g.len();
        println!("graph: {} states, {} transitions; built in {:.1} s (one thread)", g.len(), g.transitions, t0.elapsed().as_secs_f64());
        let name = "L-7 ChangeAnswered";
        let wit = g.witness();
        match g.check(&m) {
            None => {
                let r = if wit { "checked" } else { "vacuous" };
                let l = if wit { format!("checked to {lbl}, under A-1, A-2") } else { format!("vacuous at {lbl}, under A-1, A-2") };
                println!("  {name:<46} holds: {l} (goal false in {} states)", g.open());
                results.push((name.into(), r.into()));
            }
            Some(v) => {
                println!("  {name:<46} FAILS at {lbl}, under A-1, A-2 (a fair set of {} states)", v.size);
                println!("    path to a state of the fair set where L-7's goal is false:");
                let init = m.init_states();
                let s0 = init.iter().find(|s| {
                    let mut s = (*s).clone();
                    for a in &v.path {
                        match m.next_state(&s, *a) {
                            Some(t) => s = t,
                            None => return false,
                        }
                    }
                    s == v.bad
                });
                print!("{}", trace(&m, s0.expect("an initial state replays the path"), &v.path));
                println!("    its tail steps that stay in the fair set (none: the run stutters there): {:?}", v.loop_steps);
                results.push((name.into(), "FAILS".into()));
            }
        }
        println!("witnesses:\n  W-L7         {}  a run with a crash or a steal in which every confirmed change is answered", if wit { "reached    " } else { "NOT REACHED" });
    } else {
        let out = match mode.as_str() {
            "bfs" => exhaustive(m, false, false, depth, time, threads),
            "dfs" => exhaustive(m, true, sym, depth, time, threads),
            "sim" => simulate(&m, runs, depth.unwrap_or(60), seed, time, threads),
            _ => panic!("--mode: bfs | dfs | sim"),
        };
        let m = BarrierModel { c: c.clone() };
        states = out.states;
        println!(
            "states: {} {}; {:.1} s; threads {threads}; {}{}",
            out.states,
            if mode == "sim" { "visited" } else { "unique" },
            t0.elapsed().as_secs_f64(),
            out.search,
            if out.complete { "" } else { "; STOPPED at the time limit: incomplete" }
        );
        println!("properties:");
        for p in props::props(&c) {
            let short = p.id.split(' ').next().unwrap().to_string();
            let wit = out.reached.contains(&p.witness);
            let clocks = if p.clocks { ", assumes every clock within SKEW" } else { "" };
            let live = if c.check == Check::Quiescence { ", checked as quiescence" } else { "" };
            if let Some((_, init, path)) = out.failed.iter().find(|f| f.0 == p.id) {
                let min = minimize(&m, init, path, p.f);
                println!(
                    "  {:<54} FAILS at {} ({}){clocks}{live}; found as a run of {} steps, shortened to {} (no step can be removed):",
                    p.id,
                    c.size,
                    out.search,
                    path.len(),
                    min.len()
                );
                print!("{}", trace(&m, init, &min));
                results.push((short, "FAILS".into()));
            } else if !out.complete {
                println!("  {:<54} incomplete: the search stopped at its time limit", p.id);
                results.push((short, "incomplete".into()));
            } else if !wit {
                println!("  {:<54} vacuous at {} ({}): its witness {} was not reached{clocks}{live}", p.id, c.size, out.search, p.witness);
                results.push((short, "vacuous".into()));
            } else if out.kind == Search::Sample {
                println!("  {:<54} no failure in a sample, not a check: {} ({}){clocks}{live}", p.id, c.size, out.search);
                results.push((short, "sampled".into()));
            } else if out.kind == Search::Partial {
                println!("  {:<54} no failure in a partial search, not a check: {} ({}){clocks}{live}", p.id, c.size, out.search);
                results.push((short, "partial".into()));
            } else {
                println!("  {:<54} checked to {} ({}){clocks}{live}", p.id, c.size, out.search);
                results.push((short, "checked".into()));
            }
        }
        println!("witnesses:");
        for w in props::wits(&c) {
            println!("  {:<12} {}  {}", w.id, if out.reached.contains(&w.id) { "reached    " } else { "NOT REACHED" }, w.text);
            results.push((w.id.into(), if out.reached.contains(&w.id) { "reached".into() } else { "unreached".into() }));
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    println!("total {secs:.1} s");
    if let Ok(path) = std::env::var("SM_LOG") {
        let cmd = std::env::var("SM_CMD").unwrap_or_else(|_| args.join(" "));
        let res: Vec<String> = results.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let line = format!("{} | {} | {} | states {} | {:.1} s | {}\n", utc_now(), cmd, res.join(" "), states, secs, lbl);
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("SM_LOG");
        f.write_all(line.as_bytes()).expect("SM_LOG write");
    }
}

/// Replays a written run, one step per line, from the initial state with every offset 0 (or with
/// the offsets OFFSETS names), and reports every property after each step. Steps: Tick | Renew n |
/// StoreRenew n [L] | Acquire n a | AcquireAll n | Recover n a | StoreReceive n a | Flush n sel |
/// Change n k | Move n a | Refuse n a | Sync n a | Adopt n v | Ack n | BarrierScan n v a |
/// LapseScan n v m | Barrier n v | ReadDecide n | ReadAnswer n w x | Skew n off | Crash n |
/// Restart n off. An actor is c, b, g or reg; "#" starts a comment. With EAGER=on the steps EAGER
/// takes are printed, not written.
fn replay(m: &BarrierModel, lbl: &str, path: &str, args: &[String]) {
    use Action::*;
    let text = std::fs::read_to_string(path).expect("the script");
    let offs = m.c.offs.clone().unwrap_or(vec![0; m.c.nodes]);
    let mut s = m.init_states().into_iter().find(|x| x.nodes.iter().map(|n| n.off).eq(offs.iter().copied())).expect("the starting offsets");
    println!("barrier-model replay | {path}\n  {lbl}");
    print!("{}", show(m, &s));
    let (mut i, mut ok) = (0, true);
    for line in text.lines() {
        let line = line.split('#').next().unwrap().trim();
        if line.is_empty() {
            continue;
        }
        i += 1;
        let w: Vec<&str> = line.split_whitespace().collect();
        let n = |k: usize| w[k].parse::<usize>().expect("a number");
        let u = |k: usize| w[k].parse::<u8>().expect("a number");
        let a = |k: usize| ACTOR.iter().position(|x| *x == w[k]).expect("an actor");
        let append = |k: usize, act: usize| {
            let f = |x: &&Msg| matches!(x, Msg::Append(j, ps) if *j as usize == k && ps[0].is_some_and(|q| q.a as usize == act));
            StoreReceive(*s.wire.iter().find(f).expect("an Append of that node and actor"), true)
        };
        let act = match w[0] {
            "Tick" => Tick,
            "Renew" => Renew(n(1)),
            "StoreRenew" => {
                let l = w.get(2).map(|x| x.parse::<i8>().expect("a lease time"));
                let f = |x: &&Msg| matches!(x, Msg::RenewReq(k, t) if *k as usize == n(1) && l.is_none_or(|l| *t == l));
                StoreRenew(*s.wire.iter().find(f).expect("a RenewReq"), true)
            }
            "Acquire" => Acquire(n(1), a(2)),
            "AcquireAll" => AcquireAll(n(1)),
            "Recover" => Recover(n(1), a(2), None),
            "StoreReceive" => append(n(1), a(2)),
            "Flush" => Flush(n(1), u(2)),
            "Change" => Change(n(1), u(2)),
            "Move" => Move(n(1), a(2)),
            "Refuse" => Refuse(n(1), a(2)),
            "Sync" => Sync(n(1), a(2)),
            "Adopt" => Adopt(n(1), u(2)),
            "Ack" => Ack(n(1)),
            "BarrierScan" => BarrierScan(n(1), u(2), a(3)),
            "LapseScan" => LapseScan(n(1), u(2), n(3)),
            "Barrier" => Barrier(n(1), u(2)),
            "ReadDecide" => ReadDecide(n(1)),
            "ReadAnswer" => ReadAnswer(n(1), (u(2), u(3))),
            "Skew" => Skew(n(1), w[2].parse::<i8>().expect("an offset")),
            "Crash" => Crash(n(1)),
            "Restart" => Restart(n(1), w[2].parse::<i8>().expect("an offset")),
            x => panic!("unknown step {x}"),
        };
        println!("  {i:>2}. {line}   = {act:?}");
        let Some(t) = m.next_state(&s, act) else {
            println!("      NOT ENABLED: its guard is false (or it changes nothing)");
            ok = false;
            break;
        };
        let eager = m.eager_after(&s, act);
        if !eager.is_empty() {
            println!("      then, by EAGER: {eager:?}");
        }
        s = t;
        print!("{}", show(m, &s));
        let broken: Vec<&str> = props::props(&m.c).into_iter().filter(|p| !(p.f)(m, &s)).map(|p| p.id).collect();
        if !broken.is_empty() {
            println!("      broken after this step: {broken:?}");
        }
    }
    let how = if ok { "every step enabled" } else { "stopped at a step whose guard is false" };
    println!("end of the replayed run ({i} steps, {how}); a replay is one run, not a search:");
    let mut res = vec![];
    for p in props::props(&m.c) {
        let h = (p.f)(m, &s);
        println!("  {:<54} {}", p.id, if h { "holds in the last state" } else { "FAILS in the last state" });
        res.push(format!("{}={}", p.id.split(' ').next().unwrap(), if h { "holds" } else { "FAILS" }));
    }
    if let Ok(log) = std::env::var("SM_LOG") {
        let cmd = std::env::var("SM_CMD").unwrap_or_else(|_| args.join(" "));
        let line = format!("{} | {} | replay of {i} steps ({how}): {} | states {} | 0.0 s | {}\n", utc_now(), cmd, res.join(" "), i + 1, lbl);
        use std::io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(log).expect("SM_LOG").write_all(line.as_bytes()).expect("SM_LOG write");
    }
}

/// Runs each line "<id> check|replay <arguments>" of the list as its own process of this binary,
/// in turn, inside the one run slot and the caps run.sh gave the batch: output to out/<id>.txt,
/// and each process appends its own line to SM_LOG, its command being its own arguments.
fn batch(args: &[String]) {
    let list = args.iter().find_map(|a| a.strip_prefix("--list=")).expect("--list=<file>");
    let exe = std::env::current_exe().expect("this binary");
    for line in std::fs::read_to_string(list).expect("the list").lines().filter(|l| !l.trim().is_empty()) {
        let mut w = line.split_whitespace();
        let id = w.next().unwrap();
        let rest: Vec<&str> = w.collect();
        let out = std::fs::File::create(format!("out/{id}.txt")).expect("out/<id>.txt");
        let t0 = Instant::now();
        let st = std::process::Command::new(&exe)
            .args(&rest)
            .env("SM_TRACE", "full")
            .env("SM_CMD", format!("run.sh barrier {} (in batch {list})", rest.join(" ")))
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .status()
            .expect("a check");
        println!("{id}: exit {} after {:.1} s", st.code().unwrap_or(-1), t0.elapsed().as_secs_f64());
    }
}
