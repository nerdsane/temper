//! Seeded storms in which starts of one node race for its boot number against the simulated bucket, with faults drawn
//! from the seed.
//!
//! [`Raise`] is what `System` runs at every start: a read and a conditional write of `boots/<node>.json`, read again
//! after any answer it can't trust. `System`'s part is only to carry each request to the bucket and its answer back, so
//! the storm carries them, in an order the seed draws, and draws these faults on the way, as `System` hears them:
//!
//! - a request the bucket refused before it landed, which its start hears as a failure;
//! - an answer lost after its request landed, which its start hears as a failure;
//! - a request its start stopped waiting for, which its start hears as a failure, and which lands later or never.
//!
//! After every step, no two starts hold one number, no start holds a number above the counter the bucket keeps, and a
//! start that gave up did so only after its tries. Each seed runs twice and must take the same steps. Not drawn: S3's
//! 409 (`Response::Contended`), which `MemoryBucket` never answers; `Raise` treats it as a conflict.
use std::collections::BTreeMap;
use temperd_dst::{MemoryBucket, Schedule};
use temperd_ownership::boot::{Next, RAISE_TRIES, Raise, boot_key};
use temperd_ownership::store::{Operation, Response};

const SEEDS: u64 = 2_000;
const NODE: u64 = 6;
/// Paths the storms must reach, or their passing invariants are vacuous.
const REACHED: [&str; 7] = [
    "a start took a number",
    "a start heard that another wrote the counter first",
    "a start gave up after its tries",
    "a request was refused before it landed",
    "an answer was lost after its request landed",
    "a request landed after its start stopped waiting",
    "a start began on a counter an earlier run left",
];

#[derive(Debug)]
enum State {
    /// Not started yet.
    Waiting,
    /// Its request is on its way to the bucket.
    Sent(Operation),
    /// The bucket answered, and the answer is on its way back.
    Answered(Response),
    Took(u64),
    GaveUp(String),
}

#[derive(Debug)]
enum Action {
    Begin(usize),
    Land(usize),
    Hear(usize),
    LandLate(usize),
}

#[derive(Debug)]
struct Run {
    bucket: MemoryBucket,
    raises: Vec<Raise>,
    states: Vec<State>,
    /// Requests whose starts stopped waiting for them, which may still land.
    late: Vec<Operation>,
    order: Schedule,
    faults: Schedule,
    /// Out of 100, how often each fault is drawn on this seed.
    refuse: usize,
    lose: usize,
    abandon: usize,
    steps: Vec<String>,
    reached: BTreeMap<&'static str, u64>,
}

impl Run {
    fn new(seed: u64) -> Self {
        let mut order = Schedule::stream(seed, "boot order");
        let mut faults = Schedule::stream(seed, "boot faults");
        let mut bucket = MemoryBucket::default();
        let mut reached = BTreeMap::new();
        if order.choose(2) == 0 {
            let boot = order.choose(5);
            bucket.preload(&boot_key(NODE), format!("{{\"boot\":{boot}}}").as_bytes());
            reached.insert("a start began on a counter an earlier run left", 1);
        }
        let starts = 2 + order.choose(3);
        let rate = |faults: &mut Schedule| faults.choose(4) * 10;
        Self {
            bucket,
            raises: (0..starts).map(|_| Raise::new(NODE)).collect(),
            states: (0..starts).map(|_| State::Waiting).collect(),
            late: vec![],
            refuse: rate(&mut faults),
            lose: rate(&mut faults),
            abandon: rate(&mut faults),
            order,
            faults,
            steps: vec![],
            reached,
        }
    }

    fn reach(&mut self, path: &'static str) {
        *self.reached.entry(path).or_default() += 1;
    }

    fn drawn(&mut self, rate: usize) -> bool {
        self.faults.choose(100) < rate
    }

    fn actions(&self) -> Vec<Action> {
        let mut actions: Vec<Action> = self
            .states
            .iter()
            .enumerate()
            .filter_map(|(i, state)| match state {
                State::Waiting => Some(Action::Begin(i)),
                State::Sent(_) => Some(Action::Land(i)),
                State::Answered(_) => Some(Action::Hear(i)),
                State::Took(_) | State::GaveUp(_) => None,
            })
            .collect();
        actions.extend((0..self.late.len()).map(Action::LandLate));
        actions
    }

    /// Hand a start what it heard, as `System`'s executor does, and take what it asks next.
    fn hear(&mut self, start: usize, response: Response) {
        if matches!(response, Response::Conflict) {
            self.reach("a start heard that another wrote the counter first");
        }
        self.states[start] = match self.raises[start].step(response) {
            Next::Send(operation) => State::Sent(operation),
            Next::Boot(boot) => {
                self.reach("a start took a number");
                State::Took(boot)
            }
            Next::Failed(why) => {
                self.reach("a start gave up after its tries");
                State::GaveUp(why)
            }
        };
    }

    fn take(&mut self, action: Action) {
        match action {
            Action::Begin(i) => {
                self.states[i] = State::Sent(self.raises[i].read());
                self.steps.push(format!("start {i} begins"));
            }
            Action::Land(i) => {
                let State::Sent(operation) = std::mem::replace(&mut self.states[i], State::Waiting)
                else {
                    unreachable!("only a sent request lands")
                };
                if self.drawn(self.refuse) {
                    self.reach("a request was refused before it landed");
                    self.steps.push(format!("start {i}: {operation:?} refused"));
                    self.hear(i, Response::Failed("refused before it landed".into()));
                } else if self.drawn(self.abandon) {
                    self.steps
                        .push(format!("start {i}: {operation:?} not answered in time"));
                    self.late.push(operation);
                    self.hear(i, Response::Failed("no answer in time".into()));
                } else {
                    let response = self.bucket.execute(&operation);
                    self.steps
                        .push(format!("start {i}: {operation:?} landed: {response:?}"));
                    self.states[i] = State::Answered(response);
                }
            }
            Action::Hear(i) => {
                let State::Answered(response) =
                    std::mem::replace(&mut self.states[i], State::Waiting)
                else {
                    unreachable!("only an answer is heard")
                };
                if self.drawn(self.lose) {
                    self.reach("an answer was lost after its request landed");
                    self.steps
                        .push(format!("start {i}: the answer {response:?} was lost"));
                    self.hear(i, Response::Failed("the answer was lost".into()));
                } else {
                    self.steps.push(format!("start {i} hears {response:?}"));
                    self.hear(i, response);
                }
            }
            Action::LandLate(j) => {
                let operation = self.late.remove(j);
                let response = self.bucket.execute(&operation);
                self.reach("a request landed after its start stopped waiting");
                self.steps
                    .push(format!("late: {operation:?} landed: {response:?}"));
            }
        }
    }

    fn check(&self) -> Result<(), String> {
        let counter = self
            .bucket
            .peek::<serde_json::Value>(&boot_key(NODE))
            .and_then(|counter| counter["boot"].as_u64())
            .unwrap_or(0);
        let mut holders = BTreeMap::new();
        for (i, state) in self.states.iter().enumerate() {
            match state {
                State::Took(boot) => {
                    if let Some(other) = holders.insert(*boot, i) {
                        return Err(format!("starts {other} and {i} both hold boot {boot}"));
                    }
                    if *boot > counter {
                        return Err(format!(
                            "start {i} holds boot {boot}, above the counter's {counter}"
                        ));
                    }
                }
                State::GaveUp(why) if !why.contains(&format!("after {RAISE_TRIES} tries")) => {
                    return Err(format!("start {i} gave up before its tries: {why}"));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// One storm: the steps it took, and the paths it reached.
fn run(seed: u64) -> Result<(Vec<String>, BTreeMap<&'static str, u64>), String> {
    let mut run = Run::new(seed);
    loop {
        let mut actions = run.actions();
        if actions.is_empty() {
            return Ok((run.steps, run.reached));
        }
        let action = actions.swap_remove(run.order.choose(actions.len()));
        run.take(action);
        run.check().map_err(|why| {
            format!(
                "seed {seed}, step {}: {why}\n{}",
                run.steps.len(),
                run.steps.join("\n")
            )
        })?;
    }
}

#[test]
fn starts_that_race_never_hold_one_number() {
    let mut reached = BTreeMap::new();
    for seed in 0..SEEDS {
        let (steps, paths) = run(seed).unwrap_or_else(|why| panic!("{why}"));
        let again = run(seed).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(
            steps, again.0,
            "seed {seed} took other steps on its second run"
        );
        for (path, count) in paths {
            *reached.entry(path).or_insert(0) += count;
        }
    }
    let missed: Vec<_> = REACHED
        .iter()
        .filter(|path| !reached.contains_key(*path))
        .collect();
    assert!(
        missed.is_empty(),
        "no seed reached {missed:?}; reached {reached:?}"
    );
}
