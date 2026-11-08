//! What the scenarios of one meaning share: the fixture app through the one loader, the real machine serving it
//! with S-VERIFY-05's invariant listening to its every move, a workload drawn from the seed, and the key.
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::{Mutex, MutexGuard, PoisonError};

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_check::one_meaning::compare_move;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::STAMP_NAMES;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest, MoveWatch, RefusedFor, Serving};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Event, Request, Scenario, Schedule, World};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable};

/// The fixture as authored, its marked part generated.
pub const SPEC: &str = include_str!("fixture.qnt");
const KEY: &str = include_str!("fixture.key");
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

/// What the invariant has heard in this run. The machines come and go by `Default`, and one thread runs them all.
struct Tally {
    compared: u64,
    parted: Option<String>,
}
static TALLY: Mutex<Tally> = Mutex::new(Tally {
    compared: 0,
    parted: None,
});

fn tally() -> MutexGuard<'static, Tally> {
    TALLY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A new run counts from nothing.
pub fn start_counting() {
    let mut tally = tally();
    tally.compared = 0;
    tally.parted = None;
}

pub fn compared() -> u64 {
    tally().compared
}

/// The first move on which the step over solver terms and the machine's step over values parted.
pub fn parted() -> Option<String> {
    tally().parted.clone()
}

/// Reads each move as the spec is written, over solver terms, against what the machine's step over values did.
#[derive(Debug)]
struct BothReadings {
    as_written: TransitionTable,
}
impl MoveWatch for BothReadings {
    fn decided(&mut self, before: &ActorRecords, one: &Move, outcome: &StepOutcome) {
        let compared = compare_move(&self.as_written, before, one, outcome);
        let mut tally = tally();
        tally.compared += 1;
        if let Err(parted) = compared {
            let said = format!("{} on {}: {parted:?}", one.action.as_str(), one.record.as_str());
            tally.parted.get_or_insert(said);
        }
    }
}

/// The spec a machine runs.
pub trait Meaning: std::fmt::Debug + Send + 'static {
    fn spec() -> String;
}

#[derive(Debug)]
pub struct AsWritten;
impl Meaning for AsWritten {
    fn spec() -> String {
        SPEC.to_owned()
    }
}

/// The real machine as a host makes one, by `Default`, with the invariant listening.
#[derive(Debug)]
pub struct Watched<M> {
    machine: MoveMachine,
    meaning: PhantomData<M>,
}
impl<M: Meaning> Default for Watched<M> {
    fn default() -> Self {
        let serving = Serving {
            bundle: "the-fixture".to_owned(),
            control_position: 0,
        };
        let watch = BothReadings {
            as_written: TransitionTable::new(app_of(SPEC)),
        };
        let machine = MoveMachine::new(TransitionTable::new(app_of(&M::spec())), serving).watched_by(Box::new(watch));
        Self {
            machine,
            meaning: PhantomData,
        }
    }
}
impl<M: Meaning> ActorMachine for Watched<M> {
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.machine.start(txn)
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.machine.handle(request, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.machine.on_timer(timer, txn)
    }
}

/// A request's bytes. Its record is its actor, and its key is new.
pub fn body_of(action: &str, record: &str, input: Vec<(String, Value)>, key: String) -> Vec<u8> {
    let request = MoveRequest {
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
        let mut amount = |key: &str, values: usize, least: i128| {
            let drawn = i128::try_from(rng.choose(values)).expect("a small number");
            vec![(key.to_owned(), int(least + drawn))]
        };
        let (action, input) = match amount("pick", 8, 0)[0].1.clone() {
            Value::Int(pick) if pick == Int::from_i128(0) => ("create", amount("start", 8, LOWEST - 1)),
            Value::Int(pick) if pick == Int::from_i128(1) => ("increment", amount("by", 4, 0)),
            Value::Int(pick) if pick == Int::from_i128(2) => ("decrement", amount("by", 4, 0)),
            Value::Int(pick) if pick == Int::from_i128(3) => ("toggle", vec![]),
            Value::Int(pick) if pick == Int::from_i128(4) => ("push", amount("item", 8, 0)),
            Value::Int(pick) if pick == Int::from_i128(5) => ("close", vec![]),
            Value::Int(pick) if pick == Int::from_i128(6) => ("reset", vec![]),
            _ => ("explode", vec![]),
        };
        Some(Request {
            actor: actor.to_owned(),
            body: body_of(action, actor, input, format!("work-{}", self.next_key)),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { reply, .. } = event {
            match MoveReply::from_bytes(reply).map_err(|why| format!("a reply does not read: {why:?}"))? {
                MoveReply::Applied { .. } => {
                    self.applied += 1;
                    self.reached += 1;
                }
                MoveReply::Refused {
                    reason: RefusedFor::UndeclaredAction | RefusedFor::BadInput { .. },
                } => {}
                MoveReply::Refused { .. } => {
                    self.refused += 1;
                    self.reached += 1;
                }
            }
        }
        Ok(())
    }
    fn across_nodes(&mut self, _: &World<'_>) -> Result<(), String> {
        if let Some(parted) = parted() {
            return Err(format!("the two readings parted at {parted}"));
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
                let value = value.parse().map_or_else(|_| Value::Text(value.to_owned()), int);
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
