//! Make a real cluster follow `models/actor_requests_mbt.qnt`, and compare every field after each step, on the pattern of
//! `crates/dst/src/execution_mbt.rs`. Rust does some things by itself in one step, where the model takes one for each, so the two
//! are compared only at states where the model has nothing forced left to do.
use super::{Real, Rig, SLOT_MS, Seen};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::sync::atomic::Ordering;

type Result<T = ()> = std::result::Result<T, String>;

#[derive(Deserialize, Debug, Clone)]
struct Driver {
    name: String,
    t: u64,
    origin: u64,
    kind: String,
    forced: bool,
}
#[derive(Deserialize, Debug)]
struct Frame {
    driver: Driver,
    s: State,
}
#[derive(Deserialize, Debug)]
struct ModelOne {
    balance: i64,
    pending: BTreeSet<u64>,
    timers: BTreeSet<u64>,
}
#[derive(Deserialize, Debug)]
struct ModelTwo {
    balance: i64,
    applied: BTreeSet<u64>,
}
#[derive(Deserialize, Debug)]
struct ModelWork {
    kind: String,
    t: u64,
    #[serde(default)]
    origin: u64,
}
#[derive(Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ModelSent {
    t: u64,
    origin: u64,
}
#[derive(Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ModelAnswer {
    label: u64,
    origin: u64,
    kind: String,
}
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct State {
    saved1: ModelOne,
    local1: ModelOne,
    held1: Vec<ModelWork>,
    saved2: ModelTwo,
    local2: ModelTwo,
    held2: Vec<ModelWork>,
    wire: BTreeSet<ModelSent>,
    answers: BTreeSet<ModelAnswer>,
    run1: u64,
    dead: BTreeSet<u64>,
    client: BTreeMap<u64, String>,
    attempt: BTreeMap<u64, bool>,
    retries_left: BTreeMap<u64, u32>,
    stranded: BTreeSet<u64>,
    debits: BTreeMap<u64, u64>,
    credits: BTreeMap<u64, u64>,
    resends: BTreeMap<u64, u64>,
    repeats: u64,
    saw_kinds: BTreeSet<String>,
}

/// What a run of traces did.
#[derive(Debug, Default)]
pub struct Totals {
    /// Traces followed.
    pub traces: u64,
    /// Model steps that ran.
    pub steps: u64,
    /// States compared.
    pub states: u64,
    /// Single facts compared.
    pub facts: u64,
    /// Times each transition ran.
    pub reached: BTreeMap<String, u64>,
}

struct Compare<'a> {
    facts: &'a mut u64,
}

impl Compare<'_> {
    fn equal<T: Debug + PartialEq>(&mut self, what: &str, real: T, model: T) -> Result {
        *self.facts += 1;
        if real == model {
            Ok(())
        } else {
            Err(format!("{what}: model says {model:?}, real says {real:?}"))
        }
    }
    fn zero_or(map: &BTreeMap<u64, u64>, t: u64) -> u64 {
        map.get(&t).copied().unwrap_or(0)
    }
    fn one(&mut self, name: &str, real: &Seen, m: &ModelOne) -> Result {
        self.equal(&format!("{name}.balance"), real.balance, m.balance)?;
        self.equal(&format!("{name}.pending"), &real.pending, &m.pending)?;
        self.equal(&format!("{name}.timers"), &real.timers, &m.timers)
    }
    fn two(&mut self, name: &str, real: &Seen, m: &ModelTwo) -> Result {
        self.equal(&format!("{name}.balance"), real.balance, m.balance)?;
        self.equal(&format!("{name}.applied"), &real.applied, &m.applied)
    }
}

fn compare(rig: &Rig, real: &Real, m: &State, facts: &mut u64) -> Result {
    let mut c = Compare { facts };
    c.one("saved1", &real.saved1, &m.saved1)?;
    c.one("local1", &real.local1, &m.local1)?;
    c.two("saved2", &real.saved2, &m.saved2)?;
    c.two("local2", &real.local2, &m.local2)?;
    let held = |list: &[super::Held]| -> Vec<(String, u64, u64)> {
        list.iter()
            .map(|w| (w.kind.to_owned(), w.t, w.origin))
            .collect()
    };
    let model_held = |list: &[ModelWork]| -> Vec<(String, u64, u64)> {
        list.iter()
            .map(|w| (w.kind.clone(), w.t, w.origin))
            .collect()
    };
    c.equal("held1", held(&rig.held1), model_held(&m.held1))?;
    c.equal("held2", held(&rig.held2), model_held(&m.held2))?;
    // What the gate really holds. A firing's work has no message, and a handler that wrote nothing can sit behind the first account's
    // work, so there this is a floor.
    let tickets = |node, address| {
        rig.c
            .sim()
            .engine(node)
            .and_then(|e| e.execution().view(address))
            .map_or(0, |v| v.tickets.len())
    };
    let messages = m.held1.iter().filter(|w| w.kind != "resend").count();
    c.equal(
        "account 1's gate holds its messages",
        tickets(rig.home, super::ONE) >= messages,
        true,
    )?;
    c.equal(
        "account 2's gate",
        tickets(super::TWO_NODE, super::TWO),
        m.held2.len(),
    )?;
    let wire: BTreeSet<(u64, u64)> = m.wire.iter().map(|x| (x.t, x.origin)).collect();
    c.equal("wire", &real.wire, &wire)?;
    let answers: BTreeSet<(u64, u64, String)> = m
        .answers
        .iter()
        .map(|x| (x.label, x.origin, x.kind.clone()))
        .collect();
    c.equal("answers", &real.answers, &answers)?;
    c.equal("run", rig.run, m.run1)?;
    c.equal("dead runs", &rig.dead, &m.dead)?;
    let here = rig.c.sim().process_on(rig.home);
    c.equal("the run's process", here, rig.runs.get(&m.run1).copied())?;
    c.equal(
        "account 1's node",
        rig.c.sim().activation(rig.home, super::ONE).is_some(),
        true,
    )?;
    c.equal("client", &real.client, &m.client)?;
    let attempts: BTreeSet<u64> = m
        .attempt
        .iter()
        .filter(|(_, on)| **on)
        .map(|(t, _)| *t)
        .collect();
    c.equal("attempts", &real.attempts, &attempts)?;
    for t in [1, 2] {
        c.equal(
            &format!("debits of {t}"),
            Compare::zero_or(&real.debits, t),
            Compare::zero_or(&m.debits, t),
        )?;
        c.equal(
            &format!("credits of {t}"),
            Compare::zero_or(&real.credits, t),
            Compare::zero_or(&m.credits, t),
        )?;
        c.equal(
            &format!("resends of {t}"),
            Compare::zero_or(&real.resends, t),
            Compare::zero_or(&m.resends, t),
        )?;
        if let Some(left) = real.retries.get(&t) {
            c.equal(
                &format!("retries left of {t}"),
                *left,
                m.retries_left.get(&t).copied().unwrap_or(0),
            )?;
        }
        c.equal(
            &format!("stranded {t}"),
            real.saved1.pending.contains(&t) && !real.saved1.timers.contains(&t),
            m.stranded.contains(&t) && m.saved1.pending.contains(&t),
        )?;
    }
    c.equal("repeats", rig.repeats, m.repeats)?;
    c.equal("kinds heard", &rig.heard, &m.saw_kinds)
}

fn step(rig: &mut Rig, d: &Driver, at_ms: u64) -> Result {
    let (t, o) = (d.t, d.origin);
    match d.name.as_str() {
        "init" => Ok(()),
        "send" => rig.send(t),
        "refuse" => rig.refuse(t),
        "clientBreak" => rig.client_break(t),
        "handleTransfer" => rig.handle_transfer(t),
        "save1" => rig.save1().map(drop),
        "crash1" => rig.crash1(),
        "move1" => rig.move1(),
        "fence1" => rig.fence1(),
        "fire" => rig.pass_to(at_ms).and_then(|()| rig.fire(t)),
        "fireFails" => rig.pass_to(at_ms).and_then(|()| rig.fire_fails(t)),
        "arrive" => rig.arrive(t, o),
        "save2" => rig.save2().map(drop),
        "crash2" => rig.crash2(),
        "creditFails" => rig.credit_fails(t, o),
        "creditRefused" => rig.credit_refused(t, o),
        "breakLost" => rig.break_lost(t, o),
        "breakStillRuns" => rig.break_still_runs(t, o),
        "breakReply" => rig.break_reply(o),
        "response" => rig.response(t, o, &d.kind).map(drop),
        "responseLost" => rig.response_lost(t, o, &d.kind),
        // The model's reply for a connection that broke, which Rust never had.
        "ghostReply" => Ok(()),
        other => Err(format!("unsupported model step {other}")),
    }
}

const fn slot(start: u64, at: usize) -> u64 {
    start + (at as u64 + 1) * SLOT_MS
}

/// When each timer has to come due: each firing in this trace, in its own slot of time.
fn plan(frames: &[Frame], start: u64) -> BTreeMap<u64, Vec<u64>> {
    let mut fires: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (at, frame) in frames.iter().enumerate() {
        if matches!(frame.driver.name.as_str(), "fire" | "fireFails") {
            fires
                .entry(frame.driver.t)
                .or_default()
                .push(slot(start, at));
        }
    }
    fires
}

/// Follow one trace of `models/actor_requests_mbt.qnt` on a fresh cluster.
///
/// # Errors
/// A step failed or a field differs. The message names the state, the step and the field.
pub fn follow(data: &str, totals: &mut Totals, plant: Option<&str>) -> Result {
    let trace: itf::Trace<Frame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    let frames: Vec<Frame> = trace.states.into_iter().map(|s| s.value).collect();
    if frames.first().is_none_or(|f| f.driver.name != "init") {
        return Err("expected a trace of actor_requests_mbt.qnt".to_owned());
    }
    let mut rig = Rig::start(7, BTreeMap::new())?;
    let start = rig.now_ms();
    rig.script.set_fires(plan(&frames, start));
    match plant {
        Some("error-clears") => rig.script.error_clears.store(true, Ordering::Relaxed),
        Some("no-dedup") => rig.script.no_dedup.store(true, Ordering::Relaxed),
        Some(other) => return Err(format!("no planted bug is called {other}")),
        None => {}
    }
    for (i, frame) in frames.iter().enumerate() {
        rig.script.set_floor(slot(start, i));
        step(&mut rig, &frame.driver, slot(start, i))
            .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
        totals.steps += 1;
        *totals.reached.entry(frame.driver.name.clone()).or_default() += 1;
        // A forced step comes next, so Rust has already done what the model has not. The last state may have one due too, with
        // no way to tell.
        let settled = frames.get(i + 1).is_some_and(|next| !next.driver.forced);
        if settled {
            let real = rig
                .real()
                .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
            compare(&rig, &real, &frame.s, &mut totals.facts)
                .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
            totals.states += 1;
        }
    }
    totals.traces += 1;
    Ok(())
}
