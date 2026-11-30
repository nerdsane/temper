//! isolation-model check [MOVES] [THREADS]: searches every state with every rule in place. Each promise must
//! hold and each witness be reached. It then walks one longer run, past that search, step by step.
//!
//! isolation-model races [MOVES] [RULE]: removes one rule at a time. Its promise must fail, and the
//! shortest run that breaks it is printed.

mod model;
mod props;
mod truth;

use model::*;
use stateright::{Checker, Expectation, Model};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

fn check(moves: u8, threads: usize) -> bool {
    let started = Instant::now();
    let model = Isolation::new(moves, None);
    let properties = model.properties();
    let checker = model.checker().threads(threads).spawn_bfs().join();
    let mut passed = true;
    for p in &properties {
        let found = checker.discovery(p.name);
        let (good, word) = match p.expectation {
            Expectation::Always => (found.is_none(), if found.is_none() { "holds" } else { "FAILS" }),
            _ => (found.is_some(), if found.is_some() { "reached" } else { "NOT REACHED" }),
        };
        println!("  {:<70} {word}", p.name);
        passed &= good;
    }
    println!(
        "{moves} moves: {} unique states, {} generated, depth {}, {:.1} s on {threads} threads, exhaustive: {}",
        checker.unique_state_count(),
        checker.state_count(),
        checker.max_depth(),
        started.elapsed().as_secs_f64(),
        if passed { "PASSED" } else { "NOT PASSED" }
    );
    passed && a_re_pointed_alias_takes_a_message_to_a_same_numbered_order()
}

/// Five moves, past the exhaustive run, so walked here one step at a time. Each promise is read after each step. A
/// person makes T0.C, which names T0.B and holds its own Order 1. T0.B's next version points its alias at T0.C, and
/// T0.B's Order 1 reaches T0.C's. This model has no foreign ids: a message's id is its sender's own number, so this
/// shows a message following a re-pointed alias, and not a stored id doing so.
fn a_re_pointed_alias_takes_a_message_to_a_same_numbered_order() -> bool {
    let (b, c) = (App::new(0, 1), App::new(0, 2));
    let bob = Who::Person { tenant: 0, person: BOB };
    let call = |app, op| Step::Call {
        who: bob,
        token: None,
        app,
        op,
    };
    let run = [
        Step::CreateApp {
            who: bob,
            token: None,
            tenant: 0,
            named_person: None,
        },
        call(c, Op::Deploy { target: Some(b) }),
        call(c, Op::Create { id: 1, code: 0 }),
        call(b, Op::Deploy { target: Some(c) }),
        call(
            b,
            Op::Send {
                id: 1,
                published: true,
                to: c,
            },
        ),
        Step::Deliver(Message {
            from: b,
            id: 1,
            seq: 0,
            to: c,
            published: true,
            behind: BOB,
        }),
    ];
    let m = Isolation::new(5, None);
    let always = m
        .properties()
        .into_iter()
        .filter(|p| p.expectation == Expectation::Always)
        .collect::<Vec<_>>();
    let mut s = m.init_states().remove(0);
    let mut passed = true;
    for step in run {
        s = m.next_state(&s, step).expect("each step of this run commits");
        passed &= always.iter().all(|p| (p.condition)(&m, &s));
    }
    let landed = s.truth.app(c).orders[0].is_some_and(|o| o.last_by == Who::App { app: b, behind: BOB });
    let word = if passed && landed { "reached" } else { "NOT REACHED" };
    println!(
        "  {:<70} {word}",
        "a_re_pointed_alias_reaches_a_same_numbered_order_in_another_app (walked)"
    );
    passed && landed
}

/// A breadth-first search that stops at the first state where the promise fails, so its run is a shortest one.
/// Stateright's own search goes on to the end of its block and may report a longer run.
fn shortest_run(m: &Isolation, must_fail: &str) -> (usize, Option<Vec<Step>>) {
    let property = m
        .properties()
        .into_iter()
        .find(|p| p.name == must_fail)
        .expect("a promise");
    let print = |s: &State| {
        let mut h = DefaultHasher::new();
        s.hash(&mut h);
        h.finish()
    };
    let start = m.init_states().remove(0);
    if !(property.condition)(m, &start) {
        return (1, Some(vec![]));
    }
    let mut parent: HashMap<u64, Option<(u64, Step)>> = HashMap::from([(print(&start), None)]);
    let mut queue = VecDeque::from([start]);
    let mut steps = vec![];
    while let Some(s) = queue.pop_front() {
        let here = print(&s);
        steps.clear();
        m.actions(&s, &mut steps);
        for &step in &steps {
            let Some(t) = m.next_state(&s, step) else { continue };
            if !(property.condition)(m, &t) {
                let (mut run, mut at) = (vec![step], here);
                while let Some(Some((before, step))) = parent.get(&at) {
                    run.push(*step);
                    at = *before;
                }
                run.reverse();
                return (parent.len(), Some(run));
            }
            if let Entry::Vacant(e) = parent.entry(print(&t)) {
                e.insert(Some((here, step)));
                queue.push_back(t);
            }
        }
    }
    (parent.len(), None)
}

fn races(moves: u8, only: Option<&String>) -> bool {
    let chosen = props::RACES
        .iter()
        .filter(|(r, ..)| only.is_none_or(|o| format!("{r:?}") == *o));
    let (mut tried, mut broke) = (0, 0);
    for &(rule, spec, must_fail) in chosen {
        let (states, run) = shortest_run(&Isolation::new(moves, Some(rule)), must_fail);
        let word = if run.is_some() { "breaks" } else { "DID NOT BREAK" };
        println!("{rule:?} ({spec}): {word} {must_fail}, {states} states");
        tried += 1;
        broke += run.is_some() as usize;
        for (i, step) in run.into_iter().flatten().enumerate() {
            println!("    {:>2}. {step:?}", i + 1);
        }
    }
    println!("{broke} of {tried} rules, each removed, broke their promise");
    broke == tried
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let moves = args.get(1).map_or(4, |a| a.parse().expect("MOVES"));
    let passed = match args.first().map(String::as_str) {
        Some("check") => check(moves, args.get(2).map_or(8, |a| a.parse().expect("THREADS"))),
        Some("races") => races(moves, args.get(2)),
        _ => {
            eprintln!("usage: isolation-model check [MOVES] [THREADS] | races [MOVES] [RULE]");
            std::process::exit(2);
        }
    };
    std::process::exit(if passed { 0 } else { 1 });
}
