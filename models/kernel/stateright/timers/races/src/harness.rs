//! Runs one race model: a complete Stateright search with its rule in place, and another with
//! its rule removed, then a breadth-first search for the shortest run to each failure. With the
//! rule in place every property must hold and every witness be reached. With it removed some
//! property must fail. A search the time limit stops is no result, never a pass.

use stateright::{Checker, Expectation, Model};
use std::collections::{HashMap, VecDeque};
use std::fmt::Debug;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

pub struct Failure {
    pub property: &'static str,
    pub run: Vec<String>,
    pub last_state: String,
}

pub struct Outcome {
    pub states: usize,
    pub stopped: bool,
    pub failures: Vec<Failure>,
    pub witnesses_missed: Vec<&'static str>,
    pub secs: f64,
}

fn fingerprint<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// The shortest run to a state where the property's condition is false.
fn shortest_run<M>(model: &M, condition: fn(&M, &M::State) -> bool) -> Option<(Vec<M::Action>, M::State)>
where
    M: Model,
    M::State: Hash + Clone,
    M::Action: Clone,
{
    let mut parent: HashMap<u64, Option<(u64, M::Action)>> = HashMap::new();
    let mut queue = VecDeque::new();
    for start in model.init_states() {
        parent.insert(fingerprint(&start), None);
        queue.push_back(start);
    }
    while let Some(state) = queue.pop_front() {
        let here = fingerprint(&state);
        if !condition(model, &state) {
            let (mut run, mut at) = (vec![], here);
            while let Some(Some((before, step))) = parent.get(&at) {
                run.push(step.clone());
                at = *before;
            }
            run.reverse();
            return Some((run, state));
        }
        let mut steps = vec![];
        model.actions(&state, &mut steps);
        for step in steps {
            if let Some(next) = model.next_state(&state, step.clone()) {
                let key = fingerprint(&next);
                if !parent.contains_key(&key) {
                    parent.insert(key, Some((here, step)));
                    queue.push_back(next);
                }
            }
        }
    }
    None
}

/// True when no step can change the state: quiescence (5.3), for the rules about liveness.
pub fn at_rest<M>(model: &M, state: &M::State) -> bool
where
    M: Model,
    M::State: PartialEq,
{
    let mut steps = vec![];
    model.actions(state, &mut steps);
    steps.into_iter().all(|step| model.next_state(state, step).is_none_or(|next| next == *state))
}

pub fn check<M>(make: impl Fn() -> M, threads: usize, time: u64) -> Outcome
where
    M: Model + Send + Sync + 'static,
    M::State: Hash + Clone + Debug + PartialEq + Send + Sync + 'static,
    M::Action: Clone + Debug + PartialEq + Send + Sync + 'static,
{
    let started = Instant::now();
    let model = make();
    let properties = model.properties();
    let mut checker = make().checker().threads(threads).timeout(Duration::from_secs(time)).spawn_bfs();
    while !checker.is_done() {
        std::thread::sleep(Duration::from_millis(10));
    }
    for handle in checker.handles() {
        handle.join().expect("checker thread");
    }
    let secs = started.elapsed().as_secs_f64();
    let mut failures = vec![];
    let mut witnesses_missed = vec![];
    for p in &properties {
        let found = checker.discovery(p.name).is_some();
        match p.expectation {
            Expectation::Always if found => {
                let (run, last) = shortest_run(&model, p.condition).expect("the checker found a failure");
                failures.push(Failure {
                    property: p.name,
                    run: run.iter().map(|step| format!("{step:?}")).collect(),
                    last_state: format!("{last:?}"),
                });
            }
            Expectation::Sometimes if !found => witnesses_missed.push(p.name),
            _ => {}
        }
    }
    Outcome {
        states: checker.unique_state_count(),
        stopped: secs + 1.0 >= time as f64,
        failures,
        witnesses_missed,
        secs,
    }
}
