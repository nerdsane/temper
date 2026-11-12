//! What the scenarios of confirmed outcomes share: how a caller asks the real machine, hosted on the real
//! runtime, and hears what the kernel says it knows; and [`Truth`], the rules every such answer keeps
//! against what the logs hold, on every transition, whatever the seed's faults do.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::Stamp;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::Row;
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MoveRequest, RefusedFor};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, ReadRequest, Receipt, Reflects, WriteOutcome};
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};
use temper_step::Planned;

use super::shipping::{
    FAR_REACH_MS, FIRST_BUNDLE, PRIORITY, SECOND_BUNDLE, Shipping, both_bundles, declared_by_the_second_alone, name_of,
};
use crate::Ending;
use crate::workload::folded;

/// The orders a workload moves and reads.
pub const ORDERS: [&str; 3] = ["o0", "o1", "o2"];
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// What a workload's moves count from, far above any number a script uses.
const FIRST_DRAWN: i128 = 1_000_000;
/// How many times a read goes around the nodes up once the faults have ended.
const LOOK_AROUND_ASKS: usize = 4;
/// How long a script waits for a deploy's answer, a little at a time.
const DEPLOY_WAITS: usize = 240;
const DEPLOY_WAIT_MS: u64 = 1_000;
/// How many draws a workload's step of a deploy waits for its answer, or a deploy's answer that is not ready waits,
/// before that step is asked again.
const DEPLOY_ASK_AGAIN_DRAWS: u64 = 8;
/// How long a timer due soon may take to fire, in waits of this length.
const FIRE_WAITS: usize = 30;
const FIRE_WAIT_MS: u64 = 5_000;
/// A run under the seed's faults, after a script.
const STEPS_UNDER_FAULTS: usize = 1_500;
/// The most steps of the second bundle's deploy asked once the faults have ended: the three of the attempt the faults
/// left (propose, end the admission, deploy), and three more if that admission ended unknown, which a holder of the
/// control actor lost before the faults ended can leave once (S-VERIFY-01, S-WORK-07). Once they have ended no holder
/// is lost, so no second admission ends unknown.
const DEPLOY_STEPS_ONCE_THE_FAULTS_END: usize = 6;
/// How many transitions, at most, pass before a handler's reads may go wrong again.
const READS_GO_WRONG_WITHIN: usize = 200;
/// How long a note must be for what reads it to go to the disk every time, past SQLite's page cache.
const NOTE_THAT_FILLS_THE_CACHE: usize = 512 * 1024;
/// The pause that has `far` come due twenty seconds on, which the seam can hold.
pub const PAUSE_THAT_FITS_MS: i128 = FAR_REACH_MS / 20_000;

/// One step of the second bundle's deploy, each one request of the app's control actor: the proposal, the end of its
/// admission with the verdict admission's tools wrote of it, made beforehand and read as a store holds it, the move
/// of the pointer, and the ask for the deploy's answer. Each may be asked again as it was: a proposal and a deploy go
/// by their keys, an admission that has ended says how, and an ask for an answer writes nothing. An admission whose start
/// has no end ends unknown, which refuses its proposal (S-VERIFY-01), and only a new holder of the control actor finds
/// such a start and journals it so (S-WORK-07): a deploy under the seed's faults then proposes again, under a key of that
/// attempt's, once for each new holder of the control actor since that proposal was sent ([`Truth::proposes_again`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeployStep {
    Propose { attempt: u64 },
    EndAdmission { attempt: u64, proposal: u64 },
    Deploy { attempt: u64, proposal: u64 },
    AnswerOf { deploy: u64 },
}

/// The key a step of this attempt goes by: the first attempt's is the name alone.
fn key_of_attempt(name: &str, attempt: u64) -> String {
    if attempt == 0 {
        name.to_owned()
    } else {
        format!("{name}-{attempt}")
    }
}

/// What one step's answer comes to.
#[derive(Debug, PartialEq, Eq)]
enum DeployHeard {
    Next(DeployStep),
    Answered,
    /// The pointer has moved and the deploy is not answered yet, so its answer is asked for again.
    Waiting,
    /// The admission of this attempt's proposal ended unknown, which refuses that proposal.
    Unknown {
        attempt: u64,
    },
    /// No deploy of an admitted bundle answers so.
    Wrong(String),
}

impl DeployStep {
    fn deployer() -> Principal {
        Principal::verified(
            CallerKind::Person,
            OpaqueId::new("deployer".to_owned()),
            Some(OpaqueId::new("deployer".to_owned())),
        )
    }

    pub fn request(self) -> ControlRequest {
        match self {
            Self::Propose { attempt } => ControlRequest::Propose {
                bundle: SECOND_BUNDLE.to_owned(),
                parent: FIRST_BUNDLE.to_owned(),
                principal: Self::deployer(),
                key: key_of_attempt("propose-the-second", attempt),
            },
            Self::EndAdmission { proposal, .. } => {
                let versions = THIS_RELEASE;
                let bundle = SECOND_BUNDLE;
                let verdict = format!(
                    "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
                    versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
                );
                ControlRequest::EndAdmission { proposal, verdict }
            }
            Self::Deploy { attempt, proposal } => ControlRequest::Deploy {
                proposal,
                principal: Self::deployer(),
                key: key_of_attempt("deploy-the-second", attempt),
            },
            Self::AnswerOf { deploy } => ControlRequest::AnswerOf { deploy },
        }
    }

    fn heard(self, reply: &ControlReply) -> DeployHeard {
        match (self, reply) {
            (Self::Propose { attempt }, ControlReply::Proposed { position }) => DeployHeard::Next(Self::EndAdmission {
                attempt,
                proposal: *position,
            }),
            (
                Self::EndAdmission { attempt, proposal },
                ControlReply::Admission {
                    outcome: AdmissionOutcome::Admitted,
                },
            ) => DeployHeard::Next(Self::Deploy { attempt, proposal }),
            (
                Self::EndAdmission { attempt, .. },
                ControlReply::Admission {
                    outcome: AdmissionOutcome::Unknown,
                },
            ) => DeployHeard::Unknown { attempt },
            (Self::Deploy { .. }, ControlReply::Committed { position }) => {
                DeployHeard::Next(Self::AnswerOf { deploy: *position })
            }
            (Self::AnswerOf { .. }, ControlReply::Answered { .. }) => DeployHeard::Answered,
            (Self::AnswerOf { .. }, ControlReply::Waiting { .. }) => DeployHeard::Waiting,
            (step, other) => DeployHeard::Wrong(format!(
                "{step:?} of the second bundle was asked of the app's control actor, and it answered {other:?}"
            )),
        }
    }
}

/// Whether this event is of the app's control actor, whose log is the app's and no order's.
fn of_the_control_actor(event: &Event) -> bool {
    match event {
        Event::Called { actor, .. }
        | Event::Started { actor, .. }
        | Event::Finished { actor, .. }
        | Event::Restored { actor, .. }
        | Event::Answered { actor, .. }
        | Event::NotAnswered { actor, .. } => actor == CONTROL_ACTOR,
        _ => false,
    }
}

pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

pub fn a_person() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("person-2".to_owned()), None)
}

fn int(value: i128) -> Value {
    Value::Int(temper_ir::values::Int::from_i128(value))
}

/// An integer as a number, to compare and to say in a failure.
pub fn number(value: &Value) -> Option<i128> {
    let Value::Int(int) = value else { return None };
    let magnitude = int.magnitude().iter();
    let held = magnitude.fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    Some(if int.is_negative() { -held } else { held })
}

/// A move of this action on this order, as this principal, with these keys besides its number.
pub fn write_as(principal: Principal, action: &str, order: &str, value: i128, more: Vec<(&str, Value)>) -> Vec<u8> {
    let mut input = vec![("value".to_owned(), int(value))];
    input.extend(more.into_iter().map(|(key, value)| (key.to_owned(), value)));
    let request = MoveRequest {
        set: name_of("Order"),
        action: name_of(action),
        record: OpaqueId::new(order.to_owned()),
        input,
        principal,
        key: format!("{order}-{value}"),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a move of this app has a form")
}

/// A move of this action on this order, by the agent.
pub fn write(action: &str, order: &str, value: i128) -> Vec<u8> {
    write_as(the_agent(), action, order, value, vec![])
}

/// A `Note` with this text.
pub fn note(order: &str, value: i128, text: &str) -> Vec<u8> {
    let text = ("text", Value::Text(text.into()));
    write_as(the_agent(), "Note", order, value, vec![text])
}

/// A `Tally` with this divisor, which a set of `ratio` divides by.
pub fn tally(order: &str, value: i128, divisor: i128) -> Vec<u8> {
    write_as(the_agent(), "Tally", order, value, vec![("divisor", int(divisor))])
}

/// A `SpawnScaled` with this divisor, which a spawned label's `scale` divides by.
pub fn spawn_scaled(order: &str, value: i128, divisor: i128) -> Vec<u8> {
    write_as(
        the_agent(),
        "SpawnScaled",
        order,
        value,
        vec![("divisor", int(divisor))],
    )
}

/// An `ArmScaled` with this divisor, which the argument of a timer divides by.
pub fn arm_scaled(order: &str, value: i128, divisor: i128) -> Vec<u8> {
    write_as(the_agent(), "ArmScaled", order, value, vec![("divisor", int(divisor))])
}

/// A `Postpone` with this pause, which the wait of a timer divides by.
pub fn postpone(order: &str, value: i128, pause_ms: i128) -> Vec<u8> {
    let pause = Value::Milliseconds(temper_ir::values::Int::from_i128(pause_ms));
    write_as(the_agent(), "Postpone", order, value, vec![("pause", pause)])
}

/// A `Note` long enough that every handler after it on this order reads from the disk, past SQLite's cache.
pub fn long_note(order: &str, value: i128) -> Vec<u8> {
    note(order, value, &"x".repeat(NOTE_THAT_FILLS_THE_CACHE))
}

/// A read of this order.
pub fn read(order: &str) -> Vec<u8> {
    read_of("Order", order)
}

/// A read of a record of this type under this id.
pub fn read_of(record: &str, id: &str) -> Vec<u8> {
    read_as(the_agent(), record, id)
}

fn read_as(principal: Principal, record: &str, id: &str) -> Vec<u8> {
    let request = ReadRequest {
        record: name_of(record),
        id: OpaqueId::new(id.to_owned()),
        principal,
    };
    request.to_bytes().expect("a read of this app has a form")
}

/// A read of this order by a reader of its own, so that no two reads of a workload have one body.
fn read_by(reader: i128, order: &str) -> Vec<u8> {
    let principal = Principal::verified(CallerKind::Person, OpaqueId::new(format!("reader-{reader}")), None);
    read_as(principal, "Order", order)
}

/// The number a move's request came with.
fn value_of(body: &[u8]) -> Option<i128> {
    let request = MoveRequest::from_bytes(body).ok()?;
    let (_, value) = request.input.iter().find(|(key, _)| key == "value")?;
    number(value)
}

/// Whether this commit is a timer's fire.
fn is_a_fire(commit: &CommitRecord) -> bool {
    commit.action == name_of("Expired")
}

/// The number a commit's move came with, which it wrote on its order. A fire came with none, and what it leaves in
/// `last` is the number of the move before it, so [`Truth`] reads a fire by rules of its own before it reads this.
pub fn value_in(commit: &CommitRecord) -> Option<i128> {
    let order = commit.written.iter().find(|one| one.record == name_of("Order"))?;
    number(order.fields.get(&name_of("last"))?)
}

/// What a field holds, as a number.
pub fn number_of(fields: &BTreeMap<Name, Value>, field: &str) -> Option<i128> {
    number(fields.get(&name_of(field))?)
}

/// Whether a record's status is this one.
pub fn status_is(fields: &BTreeMap<Name, Value>, status: &str) -> bool {
    matches!(fields.get(&name_of("status")), Some(Value::Sum { variant, .. }) if *variant == name_of(status))
}

/// An answer to a read, said short, for what a record may hold is no use in a failure's one line.
pub fn said_of_read(outcome: &Option<ReadOutcome>) -> String {
    match outcome {
        Some(ReadOutcome::Found { fields, reflects }) => {
            format!("found, last {:?}, reflecting {reflects:?}", number_of(fields, "last"))
        }
        other => format!("{other:?}"),
    }
}

/// The commits among these rows, in order.
pub fn commits_in(rows: &[Row]) -> Result<Vec<CommitRecord>, String> {
    let of_the_log = rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
    let read = of_the_log.map(|(_, row)| CommitRecord::from_row(row).map_err(|why| format!("{why:?}")));
    read.collect()
}

/// A scenario that keeps what callers heard, until a script asks for it.
pub trait Hears: Scenario + Sized {
    fn calls(&mut self) -> &mut Vec<Event>;
    /// What a run goes on to do once its script has ended.
    fn after_script(_run: &mut Run<Self>) -> Result<(), Failure> {
        Ok(())
    }
}

/// The body a call was made with, if this is a call ending.
fn body_of(event: &Event) -> Option<&[u8]> {
    match event {
        Event::Answered { body, .. } | Event::NotAnswered { body, .. } => Some(body),
        _ => None,
    }
}

/// A scenario with no rules of its own, for a run that breaks what [`Truth`] holds on purpose.
#[derive(Debug, Default)]
pub struct Caller {
    calls: Vec<Event>,
}
impl Hears for Caller {
    fn calls(&mut self) -> &mut Vec<Event> {
        &mut self.calls
    }
}
impl Scenario for Caller {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if body_of(event).is_some() {
            self.calls.push(event.clone());
        }
        Ok(())
    }
}

/// What a script does to a run.
pub type Script<S> = fn(&mut Run<S>) -> Result<(), Failure>;

/// One run of the app, as a script drives it.
#[derive(Debug)]
pub struct Run<S> {
    pub sim: Sim<Shipping>,
    pub checks: S,
    pub seed: u64,
}

impl<S: Hears> Run<S> {
    pub fn start(seed: u64, options: Options, mut checks: S) -> Result<Self, Failure> {
        let sim = Sim::<Shipping>::start(seed, options, &mut checks)?;
        Ok(Self { sim, checks, seed })
    }

    /// A script's assertion failed.
    pub fn fail<T>(&self, message: impl Into<String>) -> Result<T, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    /// One request of the app's control actor, and what it answered. It is asked once, with no fault drawn, so a call
    /// that ends with no answer fails the run.
    fn of_control(&mut self, from: u64, request: &ControlRequest) -> Result<ControlReply, Failure> {
        let Ok(body) = request.to_bytes() else {
            return self.fail("a control request has no form");
        };
        match self.ask(from, CONTROL_ACTOR, &body)? {
            Event::Answered { reply, .. } => match ControlReply::from_bytes(&reply) {
                Ok(reply) => Ok(reply),
                Err(why) => self.fail(format!("a control actor's reply does not read: {why:?}")),
            },
            other => self.fail(format!("{request:?} was asked and came to {other:?}")),
        }
    }

    /// The deploy of the second bundle, through the app's control actor as far as its answer, each step asked once from
    /// this node and the answer waited for a little at a time. A script draws no fault, so no holder of the control
    /// actor is lost and no admission's start goes without an end: one that ends unknown fails the run (S-VERIFY-01).
    pub fn deploys_the_second_bundle(&mut self, from: u64) -> Result<(), Failure> {
        let mut step = DeployStep::Propose { attempt: 0 };
        let mut waits = 0;
        loop {
            let reply = self.of_control(from, &step.request())?;
            match step.heard(&reply) {
                DeployHeard::Next(next) => step = next,
                DeployHeard::Answered => return Ok(()),
                // Asked this many times at most, a wait after each, as main's script asked.
                DeployHeard::Waiting => {
                    waits += 1;
                    let up = self.up();
                    self.pass(DEPLOY_WAIT_MS, &up)?;
                    if waits >= DEPLOY_WAITS {
                        return self.fail("the deploy of the second bundle was never answered");
                    }
                }
                DeployHeard::Unknown { .. } => {
                    return self.fail("a verdict that admits the second bundle did not end its admission Admitted");
                }
                DeployHeard::Wrong(said) => return self.fail(said),
            }
        }
    }

    pub fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    /// All the work there is, with no time passing and no fault drawn.
    pub fn settle(&mut self) -> Result<(), Failure> {
        self.sim.drive(&mut self.checks, |_| true, |_| false).map(|_| ())
    }

    pub fn pass(&mut self, ms: u64, nodes: &[u64]) -> Result<(), Failure> {
        self.sim.pass(ms, nodes, &mut self.checks)
    }

    pub fn send(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<(), Failure> {
        self.sim.send(from, actor, body, &mut self.checks)
    }

    /// What the caller of this body has heard, if it has, and its call is off the list.
    pub fn heard_of(&mut self, body: &[u8]) -> Option<Event> {
        let calls = self.checks.calls();
        let at = calls.iter().position(|call| body_of(call) == Some(body))?;
        Some(calls.remove(at))
    }

    /// Ask, and wait for what the caller hears, as long as a lease if the work needs it.
    pub fn ask(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Event, Failure> {
        self.checks.calls().retain(|call| body_of(call) != Some(body));
        self.send(from, actor, body)?;
        self.settle()?;
        if let Some(heard) = self.heard_of(body) {
            return Ok(heard);
        }
        let up = self.up();
        self.pass(PAST_ANY_LEASE_MS, &up)?;
        match self.heard_of(body) {
            Some(heard) => Ok(heard),
            None => self.fail(format!(
                "{actor} was asked from node {from} and its caller heard nothing"
            )),
        }
    }

    pub fn write(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Option<WriteOutcome>, Failure> {
        Ok(self.ask(from, actor, body)?.write_outcome())
    }

    pub fn read(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Option<ReadOutcome>, Failure> {
        Ok(self.ask(from, actor, body)?.read_outcome())
    }

    /// A move a script needs: it must commit, and its receipt comes back.
    pub fn committed(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Receipt, Failure> {
        match self.write(from, actor, body)? {
            Some(WriteOutcome::Committed { receipt }) => Ok(receipt),
            other => self.fail(format!("a move on {actor} that commits was told {other:?}")),
        }
    }

    /// A read a script needs: the record must be found.
    pub fn found(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<(BTreeMap<Name, Value>, Reflects), Failure> {
        match self.read(from, actor, body)? {
            Some(ReadOutcome::Found { fields, reflects }) => Ok((fields, reflects)),
            other => self.fail(format!(
                "a read of a record on {actor} was told {}",
                said_of_read(&other)
            )),
        }
    }

    /// Once the faults have ended, a read asked of each node up. Between rounds the cluster runs on, so that a
    /// node that has stopped is replaced and ownership settles. Comes back with the node that answered, and
    /// what it was told.
    pub fn read_around(&mut self, actor: &str, body: &[u8]) -> Result<(u64, Option<ReadOutcome>), Failure> {
        let mut told = (0, None);
        for _ in 0..LOOK_AROUND_ASKS {
            let up = self.up();
            for from in &up {
                let outcome = self.read(*from, actor, body)?;
                let settled = !matches!(outcome, Some(ReadOutcome::Failed { .. }));
                told = (*from, outcome);
                if settled {
                    return Ok(told);
                }
            }
            self.sim.run(&mut self.checks)?;
        }
        Ok(told)
    }

    /// The log of this actor as this node has it now. A script reads it when no handler is open.
    pub fn log_on(&self, node: u64, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
        let world = self.sim.world();
        let nodes = world.nodes();
        let view = nodes.iter().find(|view| view.id() == node);
        let rows = view.map(|view| view.rows(actor, LOG_PREFIX));
        let Some(Ok(Some(rows))) = rows else {
            return self.fail(format!("node {node} has no log of {actor} to read: {rows:?}"));
        };
        match commits_in(&rows) {
            Ok(commits) => Ok(commits),
            Err(why) => self.fail(format!("a row of {actor}'s log does not read: {why}")),
        }
    }
}

/// Time passes until this actor's timer has fired and this node's log holds its fire, and that log comes back.
pub fn until_it_fires<S: Hears>(run: &mut Run<S>, node: u64, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
    for _ in 0..FIRE_WAITS {
        let log = run.log_on(node, actor)?;
        if log.iter().any(|commit| commit.action == name_of("Expired")) {
            return Ok(log);
        }
        let up = run.up();
        run.pass(FIRE_WAIT_MS, &up)?;
    }
    run.fail(format!(
        "{actor}'s timer was due and no fire reached node {node}'s log in {} ms",
        u64::try_from(FIRE_WAITS).unwrap_or(0) * FIRE_WAIT_MS
    ))
}

/// A script on one run. A failure names the transition it came on.
pub fn scripted<S: Hears>(seed: u64, options: Options, checks: S, script: Script<S>) -> Ending {
    let mut run = match Run::start(seed, options, checks) {
        Ok(run) => run,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut run).and_then(|()| S::after_script(&mut run)) {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// The seed's faults, every one `Options::default` draws, a frame arriving twice among them. A copy of a frame its
/// node has read runs nothing (DST findings 20 and 32), so a caller told refused can rely on it, and these rules hold
/// of what a copy does too.
pub fn under_faults() -> Options {
    Options::default()
}

/// How a script goes on once it has ended, under [`Truth`]: the seed's faults, for this long.
pub fn after_a_script() -> Options {
    Options {
        steps: STEPS_UNDER_FAULTS,
        ..under_faults()
    }
}

/// A script on one run under [`Truth`], and then a workload on what it asked of, under the seed's faults, and a
/// last look at the same. The script itself draws no fault, so what it sets out to test is always there.
pub fn script_then_faults(seed: u64, script: Script<Truth>) -> Ending {
    scripted(seed, after_a_script(), Truth::working(), script)
}

/// The same, on nodes that hold both bundles and serve the first until a script deploys the second through the
/// app's control actor.
pub fn script_then_faults_on_both_bundles(seed: u64, script: Script<Truth>) -> Ending {
    let options = Options {
        bundle: Some(both_bundles()),
        ..after_a_script()
    };
    scripted(seed, options, Truth::working(), script)
}

/// Several runs under [`Truth`], each driven this way, and what callers heard over all of them must be enough to
/// say the rules were met.
pub fn over_runs(
    seed: u64,
    runs: u64,
    options: &Options,
    truth: impl Fn(u64) -> Truth,
    drive: Script<Truth>,
    enough: fn(&Tally) -> Result<(), String>,
) -> Ending {
    let mut hashes = vec![];
    let mut told = Tally::default();
    for one in seed..seed.saturating_add(runs) {
        let mut run = match Run::start(one, options.clone(), truth(one)) {
            Ok(run) => run,
            Err(failure) => {
                hashes.push(failure.trace);
                return Ending::failed(folded(&hashes), format!("seed {one} did not boot: {}", failure.message));
            }
        };
        let went = drive(&mut run);
        hashes.push(run.sim.trace_hash());
        if let Err(failure) = went {
            return Ending::failed(
                folded(&hashes),
                format!("seed {one}, transition {}: {}", failure.transition, failure.message),
            );
        }
        told.absorb(run.checks.told);
    }
    match enough(&told) {
        Ok(()) => Ending::passed(folded(&hashes)),
        Err(message) => Ending::failed(folded(&hashes), format!("over {runs} runs {message}: {told:?}")),
    }
}

/// Each of these scripts on a run of its own, under one trace.
pub fn each_path<S: Hears + Default>(seed: u64, options: &Options, paths: &[(&str, Script<S>)]) -> Ending {
    let mut hashes = vec![];
    for (path, script) in paths {
        let ending = scripted(seed, options.clone(), S::default(), *script);
        hashes.push(ending.trace);
        if let Some(message) = ending.failed {
            return Ending::failed(folded(&hashes), format!("{path}: {message}"));
        }
    }
    Ending::passed(folded(&hashes))
}

/// How many of each answer a run heard.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    pub committed: u64,
    pub refused: u64,
    pub failed: u64,
    pub unknown: u64,
    pub found: u64,
    pub absent: u64,
    /// Restores that had a receipt or an answered read to hold, and held it.
    pub restores_checked: u64,
    /// Of those, restores after a node holding the actor was lost with its disk.
    pub restores_after_a_loss: u64,
    /// Nodes lost with their disks while they held an actor with a receipt on it.
    pub holders_lost: u64,
    /// Fires seen in a log that applied, and that were refused.
    pub fires_applied: u64,
    pub fires_refused: u64,
    /// Reads found, each held to what a later restore's commits stored.
    pub folds_checked: u64,
    /// Of what those reads said, the values no commit stored and a bundle's declared default gave.
    pub defaults_read: u64,
    /// Deploys of the second bundle whose pointer moved, through the app's control actor.
    pub deployed: u64,
    /// Of those, the deploys whose answer came: every node serves what the pointer names.
    pub deploys_answered: u64,
    /// Times reads of a disk went wrong under a handler.
    pub reads_gone_wrong: u64,
}
impl Tally {
    pub const fn absorb(&mut self, other: Self) {
        self.committed += other.committed;
        self.refused += other.refused;
        self.failed += other.failed;
        self.unknown += other.unknown;
        self.found += other.found;
        self.absent += other.absent;
        self.restores_checked += other.restores_checked;
        self.restores_after_a_loss += other.restores_after_a_loss;
        self.holders_lost += other.holders_lost;
        self.fires_applied += other.fires_applied;
        self.fires_refused += other.fires_refused;
        self.folds_checked += other.folds_checked;
        self.defaults_read += other.defaults_read;
        self.deployed += other.deployed;
        self.deploys_answered += other.deploys_answered;
        self.reads_gone_wrong += other.reads_gone_wrong;
    }
}

/// A read the caller heard as found: what it said, and the epoch it ran under.
#[derive(Debug)]
struct AnsweredRead {
    actor: String,
    order: String,
    position: u64,
    fields: BTreeMap<Name, Value>,
    epoch: u64,
}

/// The number the last move on this order left it with, in a log up to this position.
fn last_on(commits: &[CommitRecord], order: &str, position: u64) -> Option<i128> {
    let up_to = commits.iter().filter(|commit| commit.position <= position);
    let written = up_to.flat_map(|commit| &commit.written);
    let mut of_it = written.filter(|one| one.record == name_of("Order") && one.id.as_str() == order);
    of_it.next_back().and_then(|one| number_of(&one.fields, "last"))
}

/// A read's id, if it reads an order.
fn order_read(body: &[u8]) -> Option<String> {
    let read = ReadRequest::from_bytes(body).ok()?;
    (read.record == name_of("Order")).then(|| read.id.as_str().to_owned())
}

/// The order a move is on.
fn order_moved(body: &[u8]) -> Option<String> {
    Some(MoveRequest::from_bytes(body).ok()?.record.as_str().to_owned())
}

/// The rules every answer keeps, on every transition, whatever the faults:
/// - a caller told refused or failed has no commit of its move in any log, ever;
/// - a caller whose handler may have run is told unknown, and nothing else;
/// - every answer names the actor asked, and a read found or a refusal the position it reflects;
/// - a receipt names the position its move holds, and every restore after it holds that move there;
/// - a read found reflects a confirmed move: every restore after it holds what it said at that position;
/// - a read that began after a receipt reflects that receipt's position or a later one, and absent is never
///   said of an order that began it with a receipt;
/// - a move that began after a receipt on its order is never told not found, and a create on it never commits;
/// - a fire takes who it acts as and what it carries from the commit that armed it, under a cause of its own
///   that names that commit (S-COMMIT-05), writes nothing else of its order than its own action sets, or nothing at
///   all if it was refused, and holds no position a receipt names;
/// - a call of the app's control actor whose handler may have run is told unknown, a reply of it reads, and a
///   proposal or a move of it told at a position holds that position under its key in every view and every later
///   restore of its log;
/// - what a read found is what the commits a later restore holds stored, up to the position it names, and what
///   none of them stored reads as a bundle's declared default, one way, whichever bundle serves it.
///
/// It draws a workload on the actors a script has asked of, or on [`ORDERS`] if none has.
#[derive(Debug, Default)]
pub struct Truth {
    calls: Vec<Event>,
    pub told: Tally,
    /// Leave the moves to a script: the workload is over.
    resting: bool,
    next_value: i128,
    /// The actors a script asked of, before any draw.
    asked_by_a_script: BTreeSet<String>,
    left_alone: BTreeSet<String>,
    drawing: bool,
    /// The workload arms timers.
    arming: bool,
    /// How many draws go by before the second bundle's deploy begins, if a run deploys it.
    deploy_after: Option<u64>,
    /// The step of that deploy now, once it has begun and until it is answered.
    deploying: Option<DeployStep>,
    /// The draw that step was last asked at, while its answer is awaited.
    deploy_asked_at: Option<u64>,
    /// How many restores of the app's control actor callers' runs have seen: each is a holder of it, new or again.
    control_restores: u64,
    /// That count when the proposal of the deploy's attempt now was first sent, while that attempt stands.
    proposal_sent_at: Option<u64>,
    /// Each move of the app's control actor told committed or proposed, by its key: the position its reply named.
    control_receipts: BTreeMap<String, u64>,
    /// The epoch the last run of each move of the control actor ended under on a holder not replaced, by its key.
    control_epochs: BTreeMap<String, u64>,
    drawn: u64,
    /// Stop the seed's schedule from this transition, at the next handler of an order to start, before it reads.
    handler_from: Option<usize>,
    /// The handlers running now, by node and order, while one is looked for.
    open: BTreeSet<(u64, String)>,
    /// The node a handler has just started on.
    just_opened: Option<u64>,
    /// Stop the seed's schedule at each answer that says a move is confirmed, and name who ran it.
    hunting: bool,
    ran_on: BTreeMap<Vec<u8>, u64>,
    answered_by: Option<u64>,
    /// The node whose disk's reads the harness has made go wrong now, under the handlers it runs. Its own look at that
    /// node waits for the harness to set them right, and is then taken at once ([`Run::reads_go_wrong`]).
    reads_wrong_on: Option<u64>,
    /// The orders with a long note committed, whose handlers read from the disk.
    long_noted: BTreeSet<String>,
    /// The fires already counted.
    fires_seen: BTreeSet<(String, u64)>,
    /// Each move told committed, by its number. The simulator can send a move to an actor its order is not
    /// on, so what a read may say of an order goes by the moves on that order.
    receipts: BTreeMap<i128, Receipt>,
    /// The orders of those moves, by actor, with the last position of a move on each.
    orders_with_receipts: BTreeMap<(String, String), u64>,
    /// Each move told refused or failed, by its number, with what it was told.
    told_nothing: BTreeMap<i128, String>,
    /// Where a log has been seen to hold each move.
    in_a_log: BTreeMap<i128, (String, u64)>,
    /// The epoch the last run of each move ended under on a holder not replaced.
    epochs: BTreeMap<i128, u64>,
    /// The epoch the last read of each actor ended under on a holder not replaced.
    read_epochs: BTreeMap<String, u64>,
    answered_reads: Vec<AnsweredRead>,
    /// Each call a handler has begun and no caller has heard of, with the last receipt of its actor then, and
    /// whether the order it is about had one.
    begun: BTreeMap<Vec<u8>, (Option<u64>, bool)>,
    /// Actors whose holder was lost with its disk, and no restore has looked since.
    lost_holders_of: BTreeSet<String>,
    unread: BTreeSet<(u64, String)>,
}

impl Hears for Truth {
    fn calls(&mut self) -> &mut Vec<Event> {
        &mut self.calls
    }
    /// A workload on what the script asked of, under the seed's faults, and a last look at the same.
    fn after_script(run: &mut Run<Self>) -> Result<(), Failure> {
        run.under_the_seeds_faults(STEPS_UNDER_FAULTS)?;
        run.last_look()
    }
}

impl Truth {
    pub fn working() -> Self {
        Self::default()
    }

    /// A workload that arms timers and deploys the second bundle after this many draws.
    pub fn deploying_after(draws: u64) -> Self {
        Self {
            arming: true,
            deploy_after: Some(draws),
            ..Self::default()
        }
    }

    /// The actors this run's workload moves and reads. The app's control actor holds the app's log and no order, so a
    /// script that deployed through it hasn't made it one: its calls and its log are held to the rules for it.
    fn orders(&self) -> Vec<String> {
        let asked: Vec<String> = self
            .asked_by_a_script
            .iter()
            .filter(|actor| *actor != CONTROL_ACTOR)
            .cloned()
            .collect();
        if asked.is_empty() {
            ORDERS.iter().map(|order| (*order).to_owned()).collect()
        } else {
            asked
        }
    }

    /// The workload draws on [`ORDERS`] as well as on what a script asked of.
    pub fn draws_on_the_orders_too(&mut self) {
        self.asked_by_a_script
            .extend(ORDERS.iter().map(|order| (*order).to_owned()));
    }

    /// The workload makes no move on this order and reads it only in a last look, so what its commits stored stays
    /// as a script left it.
    pub fn leaves_alone(&mut self, order: &str) {
        self.left_alone.insert(order.to_owned());
    }

    /// The orders whose handlers read from the disk, or if none does yet, every order.
    fn read_from_the_disk(&self) -> Vec<String> {
        if self.long_noted.is_empty() {
            self.orders()
        } else {
            self.long_noted.iter().cloned().collect()
        }
    }

    /// What a read of this order on its own actor may say: the last receipt of the actor, and of the order.
    fn owed_to_a_read(&self, order: &str) -> (Option<u64>, Option<u64>) {
        let key = (order.to_owned(), order.to_owned());
        (self.last_receipt(order), self.orders_with_receipts.get(&key).copied())
    }

    fn draw(&mut self, rng: &mut Schedule) -> Vec<u8> {
        self.next_value = self.next_value.max(FIRST_DRAWN) + 1;
        let value = self.next_value;
        let mut orders = self.orders();
        orders.retain(|order| !self.left_alone.contains(order));
        let order = orders[rng.choose(orders.len())].as_str();
        let who = if rng.choose(2) == 0 { the_agent() } else { a_person() };
        let divisor = i128::try_from(rng.choose(3)).unwrap_or(0);
        match rng.choose(32) {
            0..=4 => write_as(who, "Open", order, value, vec![]),
            5..=11 => note(order, value, "a note"),
            12 => write_as(who, "Ship", order, value, vec![]),
            13 => write_as(who, "Close", order, value, vec![]),
            14..=15 if self.arming => write_as(who, "Arm", order, value, vec![]),
            16 => tally(order, value, divisor),
            17 => spawn_scaled(order, value, divisor),
            18 if self.arming => arm_scaled(order, value, divisor),
            19 if self.arming => postpone(order, value, [0, 1, PAUSE_THAT_FITS_MS][rng.choose(3)]),
            20 => write_as(who, "UsePriority", order, value, vec![]),
            _ => read_by(value, order),
        }
    }

    /// A fire in this view of a log takes who it acts as and what it carries from the commit that armed it, and writes
    /// nothing of its order but what its action sets: `mark` from what it carries, and under the second bundle `status`
    /// back to `Planned`, with the time the kernel keeps of an update its own commit's. Every other field is as the
    /// commit before it on that order left it, or, for one only the second bundle declares, that field's declared
    /// value. A refused fire writes nothing.
    fn fires_hold(&mut self, actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
        for fire in commits.iter().filter(|commit| is_a_fire(commit)) {
            let at = fire.position;
            let Some(armed_at) = fire.caused_by() else {
                return Err(format!("the fire at {at} of {actor} links to nothing"));
            };
            let Some(arming) = commits.iter().find(|commit| commit.position == armed_at) else {
                return Err(format!(
                    "the fire at {at} of {actor} links to {armed_at}, not in the log"
                ));
            };
            if fire.principal != arming.principal {
                return Err(format!(
                    "the fire at {at} of {actor} ran as {:?}, and the commit that armed it at {armed_at} stored {:?}",
                    fire.principal, arming.principal
                ));
            }
            if fire.cause != CommitCause::Move(Cause::TimerFire) {
                return Err(format!("the fire at {at} of {actor} has the cause {:?}", fire.cause));
            }
            let mut armed = arming.follow_ons.iter().filter_map(|one| match one {
                Planned::ArmTimer { input, .. } => Some(input),
                _ => None,
            });
            let Some(armed) = armed.next() else {
                return Err(format!(
                    "the fire at {at} of {actor} links to the commit at {armed_at}, which arms nothing"
                ));
            };
            let first_time = u64::from(self.fires_seen.insert((actor.to_owned(), at)));
            if fire.refused.is_some() {
                if !fire.written.is_empty() {
                    return Err(format!(
                        "the fire at {at} of {actor} was refused and wrote {} records",
                        fire.written.len()
                    ));
                }
                self.told.fires_refused += first_time;
                continue;
            }
            self.told.fires_applied += first_time;
            let [order] = fire.written.as_slice() else {
                return Err(format!(
                    "the fire at {at} of {actor} wrote {} records, where it writes its order alone",
                    fire.written.len()
                ));
            };
            if order.record != name_of("Order") {
                return Err(format!("the fire at {at} of {actor} wrote a {:?}", order.record));
            }
            let written = order.fields.get(&name_of("mark"));
            if written != armed.get(&name_of("mark")) {
                return Err(format!(
                    "the fire at {at} of {actor} wrote mark {written:?}, and the commit that armed it stored {:?}",
                    armed.get(&name_of("mark"))
                ));
            }
            let before = commits.iter().filter(|commit| commit.position < at);
            let before = before.flat_map(|commit| &commit.written);
            let mut of_it = before.filter(|one| one.record == order.record && one.id == order.id);
            let Some(before) = of_it.next_back() else {
                return Err(format!(
                    "the fire at {at} of {actor} wrote an order no commit before it wrote"
                ));
            };
            let second = fire.bundle == SECOND_BUNDLE;
            let fields: BTreeSet<&Name> = before.fields.keys().chain(order.fields.keys()).collect();
            for field in fields {
                let (was, is) = (before.fields.get(field), order.fields.get(field));
                let kept = if *field == name_of("mark") {
                    true
                } else if *field == Stamp::Updated.name() {
                    is == Some(&Value::Time(fire.commit_time.clone()))
                } else if *field == name_of("status") && second {
                    is.is_some_and(
                        |status| matches!(status, Value::Sum { variant, .. } if *variant == name_of("Planned")),
                    )
                } else if was.is_none() && second {
                    declared_by_the_second_alone(field).is_some_and(|declared| is.and_then(number) == Some(declared))
                } else {
                    is == was
                };
                if !kept {
                    return Err(format!(
                        "the fire at {at} of {actor} left {field:?} at {is:?}, and before it the order held {was:?}"
                    ));
                }
            }
        }
        Ok(())
    }

    /// A read found earlier said what the commits of this restore stored, whichever bundle served it.
    fn folds_hold(&mut self, actor: &str, epoch: u64, commits: &[CommitRecord]) -> Result<(), String> {
        let mut folds = 0;
        let mut defaults = 0;
        for read in self.answered_reads.iter().filter(|read| read.actor == actor) {
            if read.epoch >= epoch || read.order.is_empty() {
                continue;
            }
            let up_to = commits.iter().filter(|commit| commit.position <= read.position);
            let written = up_to.flat_map(|commit| &commit.written);
            let mut of_it = written.filter(|one| one.record == name_of("Order") && one.id.as_str() == read.order);
            let Some(stored) = of_it.next_back() else {
                return Err(format!(
                    "a read of {} on {actor} at {} found what no commit up to it stored",
                    read.order, read.position
                ));
            };
            folds += 1;
            for (field, value) in &stored.fields {
                if read.fields.get(field) != Some(value) {
                    return Err(format!(
                        "a read of {} at {} said {field:?} is {:?}, and its commit stored {value:?}",
                        read.order,
                        read.position,
                        read.fields.get(field)
                    ));
                }
            }
            for (field, value) in &read.fields {
                if stored.fields.contains_key(field) {
                    continue;
                }
                if declared_by_the_second_alone(field).is_none() || number(value) != declared_by_the_second_alone(field)
                {
                    return Err(format!(
                        "a read of {} at {} said {field:?} is {value:?}, and no commit stored it",
                        read.order, read.position
                    ));
                }
                defaults += 1;
            }
        }
        self.told.folds_checked += folds;
        self.told.defaults_read += defaults;
        Ok(())
    }

    /// Where a workload's deploy stands, from what the app's control actor answered, beside the rules every call of it
    /// is held to. A script's own deploy holds its own answers. A workload's deploy goes on to its next step on the
    /// answer to the step it asked, asks that step again when the call ended with no answer, proposes again after an
    /// admission that ended unknown only as [`Self::proposes_again`] allows, and fails on an answer no deploy of an
    /// admitted bundle gives.
    fn deploy_heard(&mut self, event: &Event) -> Result<(), String> {
        let (body, reply) = match event {
            Event::Answered { body, reply, .. } => (body, Some(reply)),
            Event::NotAnswered { body, .. } => (body, None),
            _ => return Ok(()),
        };
        let Some(step) = self.deploying else {
            return Ok(());
        };
        if step.request().to_bytes().ok().as_ref() != Some(body) {
            return Ok(());
        }
        let Some(reply) = reply else {
            self.deploy_asked_at = None;
            return Ok(());
        };
        let reply = ControlReply::from_bytes(reply)
            .map_err(|why| format!("the control actor's answer to {step:?} does not read: {why:?}"))?;
        match step.heard(&reply) {
            DeployHeard::Next(next) => {
                if matches!(next, DeployStep::AnswerOf { .. }) {
                    self.told.deployed += 1;
                }
                self.deploying = Some(next);
                self.deploy_asked_at = None;
            }
            DeployHeard::Answered => {
                self.deploying = None;
                self.deploy_asked_at = None;
                self.told.deploys_answered += 1;
            }
            DeployHeard::Waiting => self.deploy_asked_at = Some(self.drawn),
            DeployHeard::Unknown { attempt } => {
                self.deploying = Some(self.proposes_again(attempt)?);
                self.deploy_asked_at = None;
            }
            DeployHeard::Wrong(said) => return Err(said),
        }
        Ok(())
    }

    /// A view of the app's control actor's log holds each of its moves told at a position at no other position, as a
    /// view of an order's log holds a move with a receipt.
    fn control_holds(&self, actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
        if actor != CONTROL_ACTOR {
            return Ok(());
        }
        for (key, position) in &self.control_receipts {
            let under_it = CommitKey::Caller(key.clone());
            let wrong = commits
                .iter()
                .find(|commit| commit.key == under_it && commit.position != *position);
            if let Some(wrong) = wrong {
                return Err(format!(
                    "{actor}'s move under {key} was told at position {position}, and its log holds {:?} at {}",
                    wrong.key, wrong.position
                ));
            }
        }
        Ok(())
    }

    /// What a caller of the app's control actor was told: if its handler may have run, unknown, as of any write; an
    /// answer that reads as the control actor's; and a proposal or a move told at a position is a receipt that its log
    /// holds it there, which every view and later restore of that log is held to.
    fn told_control(&mut self, actor: &str, body: &[u8], event: &Event) -> Result<(), String> {
        self.begun.remove(body);
        let outcome = event.write_outcome();
        let may_have_run = matches!(event, Event::NotAnswered { may_have_run: true, .. });
        if may_have_run && !matches!(outcome, Some(WriteOutcome::Unknown { .. })) {
            return Err(format!(
                "a handler on {actor} may have run and its caller was told {outcome:?}"
            ));
        }
        let Event::Answered { reply, .. } = event else {
            return Ok(());
        };
        let reply = ControlReply::from_bytes(reply)
            .map_err(|why| format!("{actor} answered what does not read as its reply: {why:?}"))?;
        let key = match ControlRequest::from_bytes(body) {
            Ok(ControlRequest::Propose { key, .. } | ControlRequest::Deploy { key, .. }) => key,
            _ => return Ok(()),
        };
        if let ControlReply::Proposed { position } | ControlReply::Committed { position } = reply {
            let told = self.control_receipts.entry(key.clone()).or_insert(position);
            if *told != position {
                return Err(format!(
                    "{actor}'s move under {key} was told at position {told} and then at {position}"
                ));
            }
        }
        Ok(())
    }

    /// The admission of this attempt's proposal ended unknown, which refuses it. S-VERIFY-01 says that comes only of a
    /// start with no end, and S-WORK-07 that only a new holder of the control actor journals one so. So the deploy
    /// proposes again only if the control actor has been restored since that proposal was first sent, and so at most
    /// once for each holder of it, new or again, that came after: the bound on how often it proposes.
    pub fn proposes_again(&mut self, attempt: u64) -> Result<DeployStep, String> {
        if !self.proposal_sent_at.is_some_and(|at| self.control_restores > at) {
            return Err(format!(
                "the admission of attempt {attempt} to propose the second bundle ended unknown, and no holder of the \
                 app's control actor came after it was proposed"
            ));
        }
        self.proposal_sent_at = None;
        Ok(DeployStep::Propose {
            attempt: attempt.saturating_add(1),
        })
    }

    /// The deploy is about to send this step: a proposal's first send is when its attempt began.
    pub fn sends(&mut self, step: DeployStep) {
        if matches!(step, DeployStep::Propose { .. }) && self.proposal_sent_at.is_none() {
            self.proposal_sent_at = Some(self.control_restores);
        }
    }

    fn told_write(&mut self, actor: &str, body: &[u8], event: &Event) -> Result<(), String> {
        let (value, order) = (value_of(body), order_moved(body));
        let outcome = event.write_outcome();
        let (_, its_order_had_one) = self.begun.remove(body).unwrap_or((None, false));
        match &outcome {
            Some(WriteOutcome::Refused {
                reason: RefusedFor::NoSuchRecord,
                ..
            }) if its_order_had_one => {
                return Err(format!(
                    "a move on {actor} began after a receipt on its order and was told {outcome:?}"
                ));
            }
            Some(WriteOutcome::Committed { .. })
                if its_order_had_one
                    && value.is_some_and(|value| !self.receipts.contains_key(&value))
                    && MoveRequest::from_bytes(body).is_ok_and(|asked| asked.action == name_of("Open")) =>
            {
                return Err(format!(
                    "a create on {actor} began after a receipt on its order and was told {outcome:?}"
                ));
            }
            _ => {}
        }
        let may_have_run = matches!(event, Event::NotAnswered { may_have_run: true, .. });
        if may_have_run && !matches!(outcome, Some(WriteOutcome::Unknown { .. })) {
            return Err(format!(
                "a handler on {actor} may have run and its caller was told {outcome:?}"
            ));
        }
        let wrong_actor = |named: &str| format!("a caller of {actor} was told of {named}: {outcome:?}");
        match &outcome {
            Some(WriteOutcome::Committed { receipt }) => {
                self.told.committed += 1;
                if receipt.actor != actor {
                    return Err(wrong_actor(&receipt.actor));
                }
                if let Some(value) = value {
                    self.receipts.insert(value, receipt.clone());
                }
                if let Some(order) = order {
                    let last = self.orders_with_receipts.entry((actor.to_owned(), order)).or_insert(0);
                    *last = receipt.position.max(*last);
                }
                if body.len() > NOTE_THAT_FILLS_THE_CACHE {
                    self.long_noted.insert(actor.to_owned());
                }
                self.confirmed_by(body);
            }
            Some(WriteOutcome::Refused { reflects, .. } | WriteOutcome::Failed { reflects, .. }) => {
                if matches!(outcome, Some(WriteOutcome::Refused { .. })) {
                    self.told.refused += 1;
                } else {
                    self.told.failed += 1;
                }
                if reflects.actor != actor {
                    return Err(wrong_actor(&reflects.actor));
                }
                if let Some(value) = value {
                    if let Some((holder, position)) = self.in_a_log.get(&value) {
                        return Err(format!(
                            "move {value} was told {outcome:?}, and {holder}'s log holds it at position {position}"
                        ));
                    }
                    self.told_nothing.insert(value, format!("{outcome:?}"));
                }
            }
            Some(WriteOutcome::Unknown { reflects }) => {
                self.told.unknown += 1;
                if reflects.actor != actor {
                    return Err(wrong_actor(&reflects.actor));
                }
            }
            None => return Err(format!("a call to {actor} ended with nothing told")),
        }
        Ok(())
    }

    /// A caller has just heard that this call's move is confirmed.
    fn confirmed_by(&mut self, body: &[u8]) {
        if self.hunting {
            self.answered_by = self.ran_on.get(body).copied();
        }
    }

    /// The position of this actor's last receipt so far.
    fn last_receipt(&self, actor: &str) -> Option<u64> {
        let of_it = self.receipts.values().filter(|receipt| receipt.actor == actor);
        of_it.map(|receipt| receipt.position).max()
    }

    fn told_read(&mut self, actor: &str, body: &[u8], event: &Event) -> Result<(), String> {
        let outcome = event.read_outcome();
        let said = said_of_read(&outcome);
        let (began_after, its_order_had_one) = self.begun.remove(body).unwrap_or((None, false));
        let reflects = match &outcome {
            Some(ReadOutcome::Found { fields, reflects }) => {
                self.told.found += 1;
                let Some(position) = reflects.position else {
                    return Err(format!("a read of {actor} found a record at no position: {said}"));
                };
                if began_after.is_some_and(|receipt| position < receipt) {
                    return Err(format!(
                        "a read of {actor} began after a receipt at {began_after:?} and was told {said}"
                    ));
                }
                let priority = number_of(fields, "priority");
                if priority.is_some_and(|priority| priority != PRIORITY) {
                    return Err(format!(
                        "a read of {actor} found a priority of {priority:?}, which no move sets and is declared {PRIORITY}"
                    ));
                }
                self.answered_reads.push(AnsweredRead {
                    actor: actor.to_owned(),
                    order: order_read(body).unwrap_or_default(),
                    position,
                    fields: fields.clone(),
                    epoch: self.read_epochs.get(actor).copied().unwrap_or(0),
                });
                self.confirmed_by(body);
                reflects
            }
            Some(ReadOutcome::Absent { reflects }) => {
                self.told.absent += 1;
                if its_order_had_one {
                    return Err(format!(
                        "a read of {actor} began after a receipt on its order and was told {said}"
                    ));
                }
                reflects
            }
            Some(ReadOutcome::Failed { reflects, .. }) => reflects,
            None => return Err(format!("a call to {actor} ended with nothing told")),
        };
        if reflects.actor != actor {
            return Err(format!("a caller of {actor} was told of {}: {said}", reflects.actor));
        }
        Ok(())
    }

    /// What this view of a log holds, against what callers were told. Every commit is read: a fire by the rules for a
    /// fire, which is no caller's move, so no receipt names its position, and every other by what its move came with.
    fn hold_to_a_view(&mut self, actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
        self.fires_hold(actor, commits)?;
        self.control_holds(actor, commits)?;
        for commit in commits {
            if is_a_fire(commit) {
                let named = self
                    .receipts
                    .iter()
                    .find(|(_, receipt)| receipt.actor == actor && receipt.position == commit.position);
                if let Some((value, receipt)) = named {
                    return Err(format!(
                        "move {value} has the receipt {receipt:?}, and {actor}'s log holds a fire at that position"
                    ));
                }
                continue;
            }
            let Some(value) = value_in(commit) else { continue };
            if commit.action == name_of("UsePriority") {
                let order = commit.written.iter().find(|one| one.record == name_of("Order"));
                let copied = order.and_then(|one| number_of(&one.fields, "copied"));
                if copied != Some(PRIORITY) {
                    return Err(format!(
                        "move {value} on {actor} copied a priority of {copied:?}, and it is declared {PRIORITY}"
                    ));
                }
            }
            if let Some(told) = self.told_nothing.get(&value) {
                return Err(format!(
                    "move {value} was told {told}, and {actor}'s log holds it at position {}",
                    commit.position
                ));
            }
            self.in_a_log.insert(value, (actor.to_owned(), commit.position));
            if let Some(receipt) = self.receipts.get(&value)
                && (receipt.actor != actor || receipt.position != commit.position)
            {
                return Err(format!(
                    "move {value} has the receipt {receipt:?}, and {actor}'s log holds it at position {}",
                    commit.position
                ));
            }
        }
        Ok(())
    }

    /// A restore holds every receipt and answered read of an earlier epoch.
    fn hold_to_a_restore(&mut self, actor: &str, epoch: u64, commits: &[CommitRecord]) -> Result<(), String> {
        let mut looked = false;
        for (value, receipt) in &self.receipts {
            if receipt.actor != actor || self.epochs.get(value).is_none_or(|run| *run >= epoch) {
                continue;
            }
            looked = true;
            let held = commits.iter().find(|commit| commit.position == receipt.position);
            if held.filter(|commit| !is_a_fire(commit)).and_then(value_in) != Some(*value) {
                return Err(format!(
                    "{actor} restored at epoch {epoch} without move {value}, whose receipt is {receipt:?}"
                ));
            }
        }
        for answered in self.answered_reads.iter().filter(|read| read.actor == actor) {
            if answered.epoch >= epoch {
                continue;
            }
            looked = true;
            let held = commits.iter().any(|commit| commit.position == answered.position);
            let last = number_of(&answered.fields, "last");
            if !held || last != last_on(commits, &answered.order, answered.position) {
                return Err(format!(
                    "{actor} restored at epoch {epoch} without what a read said of position {}: {last:?}",
                    answered.position
                ));
            }
        }
        if actor == CONTROL_ACTOR {
            for (key, position) in &self.control_receipts {
                if self.control_epochs.get(key).is_none_or(|run| *run >= epoch) {
                    continue;
                }
                looked = true;
                let held = commits.iter().find(|commit| commit.position == *position);
                if held.is_none_or(|commit| commit.key != CommitKey::Caller(key.clone())) {
                    return Err(format!(
                        "{actor} restored at epoch {epoch} without its move under {key}, told at position {position}"
                    ));
                }
            }
        }
        if looked {
            self.told.restores_checked += 1;
            if self.lost_holders_of.remove(actor) {
                self.told.restores_after_a_loss += 1;
            }
        }
        Ok(())
    }
}

impl Scenario for Truth {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.resting {
            return None;
        }
        self.drawing = true;
        self.drawn += 1;
        if self.deploy_after.is_some_and(|draws| self.drawn > draws) {
            self.deploy_after = None;
            self.deploying = Some(DeployStep::Propose { attempt: 0 });
        }
        if let Some(step) = self.deploying
            && self
                .deploy_asked_at
                .is_none_or(|at| self.drawn > at.saturating_add(DEPLOY_ASK_AGAIN_DRAWS))
            && let Ok(body) = step.request().to_bytes()
        {
            self.sends(step);
            self.deploy_asked_at = Some(self.drawn);
            return Some(Request {
                actor: CONTROL_ACTOR.to_owned(),
                body,
            });
        }
        let body = self.draw(rng);
        let request = if let Ok(asked) = MoveRequest::from_bytes(&body) {
            asked.record.as_str().to_owned()
        } else {
            let asked = ReadRequest::from_bytes(&body).ok()?;
            asked.id.as_str().to_owned()
        };
        Some(Request { actor: request, body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if of_the_control_actor(event) {
            self.deploy_heard(event)?;
        }
        match event {
            Event::Called { actor, .. } if !self.drawing => {
                self.asked_by_a_script.insert(actor.clone());
            }
            Event::Started { actor, body, .. } => {
                let last = self.last_receipt(actor);
                let its_order_had_one = order_read(body)
                    .or_else(|| order_moved(body))
                    .is_some_and(|order| self.orders_with_receipts.contains_key(&(actor.clone(), order)));
                self.begun.entry(body.clone()).or_insert((last, its_order_had_one));
            }
            Event::Finished {
                node,
                actor,
                epoch,
                body,
                replaced,
            } => {
                self.unread.insert((*node, actor.clone()));
                if self.hunting
                    && let Some(body) = body
                {
                    self.ran_on.insert(body.clone(), *node);
                }
                if !replaced && let Some(body) = body {
                    if actor == CONTROL_ACTOR {
                        if let Ok(ControlRequest::Propose { key, .. } | ControlRequest::Deploy { key, .. }) =
                            ControlRequest::from_bytes(body)
                        {
                            self.control_epochs.insert(key, *epoch);
                        }
                    } else if ReadRequest::from_bytes(body).is_ok() {
                        self.read_epochs.insert(actor.clone(), *epoch);
                    } else if let Some(value) = value_of(body) {
                        self.epochs.insert(value, *epoch);
                    }
                }
            }
            Event::Restored {
                node,
                actor,
                epoch,
                rows,
            } => {
                self.unread.insert((*node, actor.clone()));
                if actor == CONTROL_ACTOR {
                    self.control_restores += 1;
                }
                let commits = commits_in(rows).map_err(|why| format!("a row {actor} restored does not read: {why}"))?;
                self.hold_to_a_view(actor, &commits)?;
                self.hold_to_a_restore(actor, *epoch, &commits)?;
                self.folds_hold(actor, *epoch, &commits)?;
            }
            Event::NodeLost { holding, .. } => {
                let has_a_receipt = |actor: &&String| self.receipts.values().any(|receipt| receipt.actor == **actor);
                let holders: Vec<String> = holding.iter().filter(has_a_receipt).cloned().collect();
                self.told.holders_lost += u64::try_from(holders.len()).unwrap_or(0);
                self.lost_holders_of.extend(holders);
            }
            Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. } => {
                self.calls.push(event.clone());
                if actor == CONTROL_ACTOR {
                    self.told_control(actor, body, event)?;
                } else if ReadRequest::from_bytes(body).is_ok() {
                    self.told_read(actor, body, event)?;
                } else {
                    self.told_write(actor, body, event)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        // The harness makes this node's reads go wrong under the handlers it runs, and runs nothing but that node's own
        // polls meanwhile, with no fault drawn and no time passing: a restore among them is read as it comes. The look
        // at this node's logs waits, and `reads_go_wrong` takes it as soon as the reads are right again, where any
        // error fails the run, as everywhere else.
        if self.reads_wrong_on == Some(node.id()) {
            return Ok(());
        }
        for actor in node.actors() {
            if !self.unread.contains(&(node.id(), actor.clone())) {
                continue;
            }
            if let Some(rows) = node.rows(&actor, LOG_PREFIX)? {
                self.unread.remove(&(node.id(), actor.clone()));
                let commits =
                    commits_in(&rows).map_err(|why| format!("a row of {actor}'s log does not read: {why}"))?;
                self.hold_to_a_view(&actor, &commits)?;
            }
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let Some(from) = self.handler_from else {
            return Ok(());
        };
        let orders = self.read_from_the_disk();
        let mut open = BTreeSet::new();
        for node in world.nodes() {
            let running = orders.iter().filter(|order| node.run_open(order));
            open.extend(running.map(|order| (node.id(), order.clone())));
        }
        if world.transition() >= from {
            self.just_opened = open.difference(&self.open).next().map(|(node, _)| *node);
        }
        self.open = open;
        Ok(())
    }

    fn done(&self, _world: &World<'_>) -> bool {
        self.answered_by.is_some() || self.just_opened.is_some()
    }
}

impl Run<Truth> {
    /// Reads of this node's disk go wrong this way under the handlers it is running, until they have gone as far
    /// as they can. Only their runs see it, as what the runtime does beside them reads no record. Then, with the
    /// reads right again, the rules take their look at that node's logs, which waited.
    pub fn reads_go_wrong(&mut self, node: u64, fault: fn(u64, bool) -> Step) -> Result<(), Failure> {
        let landed = |run: &Self| {
            let landed = run.sim.landed();
            landed.get(&FaultKind::DiskError).map_or(0, |landed| landed.times)
        };
        let before = landed(self);
        self.checks.reads_wrong_on = Some(node);
        self.sim.apply(fault(node, true), &mut self.checks)?;
        let polls = |step: &Step| matches!(step, Step::Poll(on, _) if *on == node);
        self.sim.drive(&mut self.checks, polls, |_| false)?;
        self.sim.apply(fault(node, false), &mut self.checks)?;
        self.checks.reads_wrong_on = None;
        self.checks.told.reads_gone_wrong += landed(self) - before;
        let looked = {
            let world = self.sim.world();
            let nodes = world.nodes();
            match nodes.iter().find(|view| view.id() == node) {
                Some(view) => self.checks.in_node(view),
                None => Ok(()),
            }
        };
        match looked {
            Ok(()) => Ok(()),
            Err(why) => self.fail(format!("once node {node}'s reads were right again: {why}")),
        }
    }

    /// A deploy the workload began and the faults left short of moving the pointer goes on from where it stands until
    /// the pointer moves, from a node up, once the faults have ended and what they held back has come, as its caller
    /// would ask on. Whether every node then serves the second bundle is the barrier's to answer, and the workload asks
    /// for that answer while it runs.
    pub fn deploy_goes_on(&mut self) -> Result<(), Failure> {
        let Some(mut step) = self.checks.deploying.take() else {
            return Ok(());
        };
        self.checks.deploy_asked_at = None;
        self.sim.quiet(&mut self.checks)?;
        let Some(from) = self.up().first().copied() else {
            return self.fail("no node is up to go on with the deploy of the second bundle");
        };
        let mut asked = 0;
        while !matches!(step, DeployStep::AnswerOf { .. }) {
            if asked == DEPLOY_STEPS_ONCE_THE_FAULTS_END {
                return self.fail(format!(
                    "the deploy of the second bundle asked {asked} steps once the faults had ended and stood at {step:?}"
                ));
            }
            asked += 1;
            self.checks.sends(step);
            let reply = self.of_control(from, &step.request())?;
            match step.heard(&reply) {
                DeployHeard::Next(next) => step = next,
                DeployHeard::Unknown { attempt } => match self.checks.proposes_again(attempt) {
                    Ok(next) => step = next,
                    Err(said) => return self.fail(said),
                },
                DeployHeard::Wrong(said) => return self.fail(said),
                heard @ (DeployHeard::Answered | DeployHeard::Waiting) => {
                    return self.fail(format!("{step:?} of the second bundle was answered as {heard:?}"));
                }
            }
        }
        self.checks.told.deployed += 1;
        Ok(())
    }

    /// The seed's schedule, its faults and its workload, for this many of the schedule's own steps, as
    /// `Sim::run_for` counts them. At moments the seed picks, recoveries among them, reads of a holder's disk go wrong
    /// under a handler it is running (L2-001): each such window runs between two of the schedule's steps, on top of
    /// them, and takes none of them.
    pub fn under_the_seeds_faults(&mut self, steps: usize) -> Result<(), Failure> {
        let mut picks = Schedule::stream(self.seed, "reads gone wrong");
        let mut taken = 0;
        let mut window_after = picks.choose(READS_GO_WRONG_WITHIN);
        // Which handlers are open is followed all along, and one that opens is taken once a window is due.
        let following = Some(usize::MAX);
        self.checks.handler_from = following;
        while taken < steps {
            if taken >= window_after && self.checks.handler_from == following {
                self.checks.handler_from = Some(self.sim.world().transition());
            }
            if let Some(node) = self.checks.just_opened.take() {
                self.checks.handler_from = None;
                let fault: fn(u64, bool) -> Step = if picks.choose(2) == 0 {
                    Step::FailReads
                } else {
                    Step::RefuseNextRead
                };
                self.reads_go_wrong(node, fault)?;
                window_after = taken.saturating_add(picks.choose(READS_GO_WRONG_WITHIN));
                self.checks.handler_from = following;
                continue;
            }
            self.one_scheduled_step()?;
            taken += 1;
        }
        self.checks.handler_from = None;
        Ok(())
    }

    /// One of the seed's scheduled steps, faults included. Every stop the rules ask for has been dealt with first, so
    /// the step is taken.
    fn one_scheduled_step(&mut self) -> Result<(), Failure> {
        if self.checks.done(&self.sim.world()) {
            return self.fail("the seed's schedule was asked to stop with nothing left to do there");
        }
        self.sim.run_for(1, &mut self.checks)
    }

    /// The seed's schedule for this many of its own steps, as `Sim::run_for` counts them, and of the moments a caller
    /// hears that a move is confirmed, the seed picks one in `one_in` for the node that ran it to be lost with its
    /// disk, right then, between two of the schedule's steps, whatever is still on its way from it. Another node stays
    /// up. A lost node with nothing on the bucket shows at the next restore, which is where each receipt and answered
    /// read is held to it.
    pub fn losing_holders_as_they_answer(&mut self, steps: usize, one_in: usize) -> Result<(), Failure> {
        let mut picks = Schedule::stream(self.seed, "holders lost");
        self.checks.hunting = true;
        let mut taken = 0;
        while taken < steps {
            if let Some(holder) = self.checks.answered_by.take() {
                let up = self.up();
                if up.len() > 1 && up.contains(&holder) && picks.choose(one_in) == 0 {
                    self.sim.apply(Step::LoseNode(holder), &mut self.checks)?;
                }
                continue;
            }
            self.one_scheduled_step()?;
            taken += 1;
        }
        self.checks.hunting = false;
        self.checks.answered_by = None;
        Ok(())
    }

    /// Twice, every holder of an order dies and a new one rebuilds it, with no fault drawn. So each order is read
    /// under the machine a holder makes now, and that read is held to what the next restore's commits stored.
    pub fn rebuilt_twice(&mut self) -> Result<(), Failure> {
        for _ in 0..2 {
            let orders = self.checks.orders();
            let world = self.sim.world();
            let nodes = world.nodes();
            let holds_one = |node: &&NodeView<'_>| orders.iter().any(|order| node.ready(order));
            let holders: Vec<u64> = nodes.iter().filter(holds_one).map(NodeView::id).collect();
            for holder in holders {
                self.sim.apply(Step::Crash(holder), &mut self.checks)?;
            }
            self.sim.quiet(&mut self.checks)?;
            for order in &orders {
                self.read_around(order, &read(order))?;
            }
        }
        Ok(())
    }

    /// The faults end and each order is read: a caller hears what its log holds, at or after each receipt.
    pub fn last_look(&mut self) -> Result<(), Failure> {
        self.sim.quiet(&mut self.checks)?;
        self.checks.resting = true;
        for order in self.checks.orders() {
            let order = order.as_str();
            let (of_the_actor, of_the_order) = self.checks.owed_to_a_read(order);
            let (_, outcome) = self.read_around(order, &read(order))?;
            match outcome {
                Some(ReadOutcome::Found { reflects, .. })
                    if of_the_actor.is_none_or(|last| reflects.position.is_some_and(|at| at >= last)) => {}
                Some(ReadOutcome::Absent { .. }) if of_the_order.is_none() => {}
                // Nothing is owed to a read of an actor with no receipt, and a failure is an answer.
                Some(ReadOutcome::Failed { .. }) if of_the_actor.is_none() => {}
                other => {
                    return self.fail(format!(
                        "{order}, its last receipt at {of_the_actor:?} and the faults over, read as {}",
                        said_of_read(&other)
                    ));
                }
            }
        }
        Ok(())
    }
}
