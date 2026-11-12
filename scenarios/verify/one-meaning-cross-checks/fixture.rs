//! What the scenarios of one meaning share: the fixture app through the one loader, the real machine serving it
//! with S-VERIFY-05's invariant listening to its every move, a workload drawn from the seed, and the key.
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_check::one_meaning::{Disagreement, compare_message_move, compare_move};
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::STAMP_NAMES;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::commit::{MachineFrom, MoveReply, MoveRequest, MoveTable, MoveWatch, RefusedFor, Serving};
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable};

use super::fixture_key::KEY;
use crate::Ending;

pub use super::fixture_app::SPEC;

/// The bounds its guards hold a counter to.
pub const LOWEST: i128 = -2;
pub const HIGHEST: i128 = 3;
/// How much of each a run asks of its workload before it may end.
const ENOUGH: u64 = 20;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in the fixture is a name")
}

pub fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

/// The one IR of a spec, through the one loader.
pub fn app_of(spec: &str) -> App {
    let files = [BundleFile {
        path: "fixture.qnt".to_owned(),
        text: spec.to_owned(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    match load(&files, &ceilings) {
        Ok(admitted) => admitted.ir,
        Err(refusal) => panic!("the fixture does not load: {refusal:?}"),
    }
}

pub fn someone() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_owned()), None)
}

pub fn without_stamps(fields: &BTreeMap<Name, Value>) -> BTreeMap<Name, Value> {
    let mut left = fields.clone();
    left.retain(|field, _| !STAMP_NAMES.contains(&field.as_str()));
    left
}

// ---- the invariant ----

/// How many moves the invariant has compared in this run. Machines come and go as a host makes them, and one thread
/// runs them all.
static COMPARED: AtomicU64 = AtomicU64::new(0);
/// How the two readings first parted in this run, and 0 while they have not.
static PARTED: AtomicU8 = AtomicU8::new(0);

/// A new run counts from nothing.
pub fn start_counting() {
    COMPARED.store(0, Ordering::Relaxed);
    PARTED.store(0, Ordering::Relaxed);
}

pub fn compared() -> u64 {
    COMPARED.load(Ordering::Relaxed)
}

/// How the step over solver terms and the machine's step over values first parted.
pub fn parted() -> Option<&'static str> {
    match PARTED.load(Ordering::Relaxed) {
        0 => None,
        1 => Some("no answer over solver terms"),
        2 => Some("a decision"),
        _ => Some("a next record"),
    }
}

/// Reads each move as the spec is written, over solver terms, against what the machine's step over values did.
#[derive(Debug)]
struct BothReadings {
    as_written: TransitionTable,
}
impl MoveWatch for BothReadings {
    fn decided(&mut self, before: &ActorRecords, (one, sender): (&Move, Option<&Value>), outcome: &StepOutcome) {
        COMPARED.fetch_add(1, Ordering::Relaxed);
        let compared = match sender {
            Some(sender) => compare_message_move(&self.as_written, before, (one, sender), outcome),
            None => compare_move(&self.as_written, before, one, outcome),
        };
        if let Err(parted) = compared
            && PARTED.load(Ordering::Relaxed) == 0
        {
            let how = match parted {
                Disagreement::NoAnswer => 1,
                Disagreement::Decision { .. } => 2,
                _ => 3,
            };
            PARTED.store(how, Ordering::Relaxed);
        }
    }
}

/// What the fixture's machines run under.
pub fn serving() -> Serving {
    Serving {
        bundle: "the-fixture".to_owned(),
        control_position: 0,
    }
}

/// The invariant, listening to a machine's moves.
pub fn both_readings() -> Option<Box<dyn MoveWatch>> {
    Some(Box::new(BothReadings {
        as_written: TransitionTable::new(app_of(SPEC)),
    }))
}

/// The fixture as it is written.
#[derive(Debug)]
pub struct AsWritten;
impl MoveTable for AsWritten {
    fn table() -> TransitionTable {
        TransitionTable::new(app_of(SPEC))
    }
    fn serving() -> Serving {
        serving()
    }
    fn watch() -> Option<Box<dyn MoveWatch>> {
        both_readings()
    }
}

/// One seed of the real machine serving this app, to its end. A seed that cannot even boot its nodes is a crash of
/// the simulator, not a failed assertion.
pub fn run_app<T: MoveTable + Debug>(
    seed: u64,
    options: Options,
    scenario: &mut impl Scenario,
) -> (Sim<MachineFrom<T>>, Option<Failure>) {
    let mut sim = match Sim::<MachineFrom<T>>::start(seed, options, scenario) {
        Ok(sim) => sim,
        Err(failure) => panic!("seed {seed} did not boot: {}", failure.message),
    };
    let failure = sim.run(scenario).err();
    (sim, failure)
}

/// What a scenario made of a run: a failure in it, else what it still has to assert.
pub fn ending_of<T: MoveTable + Debug>(
    sim: &Sim<MachineFrom<T>>,
    failure: Option<Failure>,
    last: Result<(), String>,
) -> Ending {
    match (failure, last) {
        (Some(failure), _) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        (None, Err(message)) => Ending::failed(sim.trace_hash(), message),
        (None, Ok(())) => Ending::passed(sim.trace_hash()),
    }
}

/// A request's bytes. Its record is its actor, and its key is new.
pub fn body_of(action: &str, record: &str, input: Vec<(String, Value)>, key: String) -> Vec<u8> {
    let request = MoveRequest {
        set: name("Counter"),
        action: name(action),
        record: OpaqueId::new(record.to_owned()),
        input,
        principal: someone(),
        key,
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a fixture's request has a form")
}

// ---- a workload from the seed, and every move it reaches the step with compared ----

/// One key of an input, drawn from `values` numbers from `least` on.
fn drawn(rng: &mut Schedule, key: &str, values: usize, least: i128) -> Vec<(String, Value)> {
    let above = i128::try_from(rng.choose(values)).expect("a small number");
    vec![(key.to_owned(), int(least + above))]
}

/// Moves of every action, and of none, on a few counters, with inputs in and past the guards' bounds.
pub struct EveryMoveCompared {
    next_key: u64,
    /// Answered requests that reached the step: refused by its schema or naming no action, a request does not.
    reached: u64,
    applied: u64,
    refused: u64,
}
impl EveryMoveCompared {
    pub fn new() -> Self {
        Self {
            next_key: 0,
            reached: 0,
            applied: 0,
            refused: 0,
        }
    }
    /// What the run must have driven.
    pub fn exercised(&self) -> Result<(), String> {
        if self.applied < ENOUGH || self.refused < ENOUGH {
            return Err(format!(
                "the run drove too little: {} applied and {} refused, of {ENOUGH} each",
                self.applied, self.refused
            ));
        }
        Ok(())
    }
}
impl Scenario for EveryMoveCompared {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let actor = ["counter-a", "counter-b", "counter-c"][rng.choose(3)];
        let (action, input) = match rng.choose(8) {
            0 => ("create", drawn(rng, "start", 8, LOWEST - 1)),
            1 => ("increment", drawn(rng, "by", 4, 0)),
            2 => ("decrement", drawn(rng, "by", 4, 0)),
            3 => ("toggle", vec![]),
            4 => ("push", drawn(rng, "item", 8, 0)),
            5 => ("close", vec![]),
            6 => ("reset", vec![]),
            _ => ("explode", vec![]),
        };
        Some(Request {
            actor: actor.to_owned(),
            body: body_of(action, actor, input, format!("work-{}", self.next_key)),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { reply, .. } = event {
            let reply = MoveReply::from_bytes(reply).map_err(|why| format!("a reply does not read: {why:?}"))?;
            let never_reached = MoveReply::Refused {
                reason: RefusedFor::UndeclaredAction,
            } == reply
                || matches!(
                    reply,
                    MoveReply::Refused {
                        reason: RefusedFor::BadInput { .. }
                    }
                );
            if matches!(reply, MoveReply::Applied { .. }) {
                self.applied += 1;
            } else if !never_reached {
                self.refused += 1;
            }
            self.reached += u64::from(!never_reached);
        }
        Ok(())
    }
    fn across_nodes(&mut self, _: &World<'_>) -> Result<(), String> {
        if let Some(parted) = parted() {
            return Err(format!("the two readings parted on {parted}"));
        }
        let compared = compared();
        if compared < self.reached {
            return Err(format!(
                "the machine answered {} moves that reached the step, and the invariant compared {compared}",
                self.reached
            ));
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.exercised().is_ok()
    }
}

// ---- the key ----

/// One line of the key.
#[derive(Clone, Debug)]
pub struct Line {
    pub action: String,
    pub input: Vec<(String, Value)>,
    /// The next record's fields if it applies, and nothing if it is refused.
    pub next: Option<BTreeMap<Name, Value>>,
}

fn next_record(words: &[&str]) -> BTreeMap<Name, Value> {
    let [phase, count, flag, items] = words else {
        panic!("a next record in the key is four words: {words:?}");
    };
    let number = |text: &str| int(text.parse().expect("a number in the key"));
    let items = items.trim_start_matches('[').trim_end_matches(']');
    let items = items.split(',').filter(|item| !item.is_empty()).map(number).collect();
    BTreeMap::from([
        (
            name("phase"),
            Value::Sum {
                variant: name(phase),
                payload: None,
            },
        ),
        (name("count"), number(count)),
        (name("flag"), Value::Bool(*flag == "true")),
        (name("items"), Value::List(items)),
    ])
}

/// The key's lines, in order.
pub fn the_key() -> Vec<Line> {
    let lines = KEY.lines().filter(|line| !line.starts_with('#'));
    lines
        .map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [action, input, decision, rest @ ..] = words.as_slice() else {
                panic!("a line of the key is too short: {line}");
            };
            let input = input.split_once('=').map_or_else(Vec::new, |(key, value)| {
                let value = value.parse().map_or_else(|_| Value::Text(value.into()), int);
                vec![(key.to_owned(), value)]
            });
            Line {
                action: (*action).to_owned(),
                input,
                next: (*decision == "applied").then(|| next_record(rest)),
            }
        })
        .collect()
}
