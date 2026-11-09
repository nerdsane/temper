//! What the scenarios of confirmed outcomes share: how a caller asks the real machine, hosted on the real
//! runtime, and hears what the kernel says it knows; and [`Truth`], the rules every such answer keeps
//! against what the logs hold, on every transition, whatever the seed's faults do.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::Row;
use temper_kernel::commit::{CommitRecord, MoveRequest};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, ReadRequest, Receipt, Reflects, WriteOutcome};
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, World};

use super::shipping::{FIRST_BUNDLE, SECOND_BUNDLE, Shipping, name_of};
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
/// How long a timer due soon may take to fire, in waits of this length.
const FIRE_WAITS: usize = 30;
const FIRE_WAIT_MS: u64 = 5_000;
/// A run under the seed's faults, after a script.
const STEPS_UNDER_FAULTS: usize = 1_500;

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

/// The number a commit's move came with, which it wrote on its order.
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
pub trait Hears: Scenario {
    fn calls(&mut self) -> &mut Vec<Event>;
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

    /// One request of the app's control actor, and what it answered.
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

    /// The deploy of the second bundle, through the app's control actor as far as its answer. The verdict is what admission's
    /// tools wrote of it, made beforehand and read as a store holds it.
    pub fn deploys_the_second_bundle(&mut self, from: u64) -> Result<(), Failure> {
        let person = || {
            Principal::verified(
                CallerKind::Person,
                OpaqueId::new("deployer".to_owned()),
                Some(OpaqueId::new("deployer".to_owned())),
            )
        };
        let versions = THIS_RELEASE;
        let propose = ControlRequest::Propose {
            bundle: SECOND_BUNDLE.to_owned(),
            parent: FIRST_BUNDLE.to_owned(),
            principal: person(),
            key: "propose-the-second".to_owned(),
        };
        let ControlReply::Proposed { position: proposal } = self.of_control(from, &propose)? else {
            return self.fail("a proposal of the second bundle was not journaled");
        };
        let bundle = SECOND_BUNDLE;
        let verdict = format!(
            "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
            versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
        );
        let end = ControlRequest::EndAdmission { proposal, verdict };
        if !matches!(
            self.of_control(from, &end)?,
            ControlReply::Admission {
                outcome: AdmissionOutcome::Admitted
            }
        ) {
            return self.fail("a verdict that admits the second bundle did not end its admission Admitted");
        }
        let deploy = ControlRequest::Deploy {
            proposal,
            principal: person(),
            key: "deploy-the-second".to_owned(),
        };
        let ControlReply::Committed { position } = self.of_control(from, &deploy)? else {
            return self.fail("a deploy of an admitted bundle did not commit");
        };
        for _ in 0..DEPLOY_WAITS {
            match self.of_control(from, &ControlRequest::AnswerOf { deploy: position })? {
                ControlReply::Answered { .. } => return Ok(()),
                ControlReply::Waiting { .. } => {
                    let up = self.up();
                    self.pass(DEPLOY_WAIT_MS, &up)?;
                }
                other => return self.fail(format!("a deploy's answer was asked for, and it answered {other:?}")),
            }
        }
        self.fail("the deploy of the second bundle was never answered")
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
    match script(&mut run) {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// The seed's faults, but a frame arriving twice, which runs its move twice until a move's key dedups it
/// (S-COMMIT-03): the second run's refusal or second commit would then be an answer no rule here can hold.
pub fn under_faults() -> Options {
    let defaults = Options::default();
    Options {
        faults: defaults
            .faults
            .iter()
            .copied()
            .filter(|kind| *kind != FaultKind::MessageDuplicated)
            .collect(),
        ..defaults
    }
}

/// A script on one run under [`Truth`], and then a workload under the seed's faults, and a last look. The
/// script itself draws no fault, so what it sets out to test is always there.
pub fn script_then_faults(seed: u64, script: fn(&mut Run<Truth>) -> Result<(), Failure>) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        ..under_faults()
    };
    let mut run = match Run::start(seed, options, Truth::working()) {
        Ok(run) => run,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut run)
        .and_then(|()| run.sim.run(&mut run.checks))
        .and_then(|()| run.last_look());
    match went {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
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
    }
}

/// A read the caller heard as found: what it said, and the epoch it ran under.
#[derive(Debug)]
struct AnsweredRead {
    actor: String,
    order: String,
    position: u64,
    last: Option<i128>,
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
///   said of an order that began it with a receipt.
#[derive(Debug, Default)]
pub struct Truth {
    calls: Vec<Event>,
    pub told: Tally,
    /// Draw a workload, or leave the moves to a script.
    working: bool,
    next_value: i128,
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
    /// Each read a handler has begun and no caller has heard of, with the last receipt of its actor then, and
    /// whether the order it reads had one.
    reads_begun: BTreeMap<Vec<u8>, (Option<u64>, bool)>,
    /// Actors whose holder was lost with its disk, and no restore has looked since.
    lost_holders_of: BTreeSet<String>,
    unread: BTreeSet<(u64, String)>,
}

impl Hears for Truth {
    fn calls(&mut self) -> &mut Vec<Event> {
        &mut self.calls
    }
}

impl Truth {
    pub fn working() -> Self {
        Self {
            working: true,
            next_value: FIRST_DRAWN,
            ..Self::default()
        }
    }

    /// What a read of this order on its own actor may say: the last receipt of the actor, and of the order.
    fn owed_to_a_read(&self, order: &str) -> (Option<u64>, Option<u64>) {
        let key = (order.to_owned(), order.to_owned());
        (self.last_receipt(order), self.orders_with_receipts.get(&key).copied())
    }

    fn draw(&mut self, rng: &mut Schedule) -> Vec<u8> {
        self.next_value += 1;
        let value = self.next_value;
        let order = ORDERS[rng.choose(ORDERS.len())];
        match rng.choose(16) {
            0..=2 => write("Open", order, value),
            3..=7 => note(order, value, "a note"),
            8 => write("Ship", order, value),
            9 => write("Close", order, value),
            _ => read_by(value, order),
        }
    }

    fn told_write(&mut self, actor: &str, body: &[u8], event: &Event) -> Result<(), String> {
        let (value, order) = (value_of(body), order_moved(body));
        let outcome = event.write_outcome();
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

    /// The position of this actor's last receipt so far.
    fn last_receipt(&self, actor: &str) -> Option<u64> {
        let of_it = self.receipts.values().filter(|receipt| receipt.actor == actor);
        of_it.map(|receipt| receipt.position).max()
    }

    fn told_read(&mut self, actor: &str, body: &[u8], event: &Event) -> Result<(), String> {
        let outcome = event.read_outcome();
        let said = said_of_read(&outcome);
        let (began_after, its_order_had_one) = self.reads_begun.remove(body).unwrap_or((None, false));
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
                self.answered_reads.push(AnsweredRead {
                    actor: actor.to_owned(),
                    order: order_read(body).unwrap_or_default(),
                    position,
                    last: number_of(fields, "last"),
                    epoch: self.read_epochs.get(actor).copied().unwrap_or(0),
                });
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

    /// What this view of a log holds, against what callers were told.
    fn hold_to_a_view(&mut self, actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
        for commit in commits {
            let Some(value) = value_in(commit) else { continue };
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
            if held.and_then(value_in) != Some(*value) {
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
            if !held || answered.last != last_on(commits, &answered.order, answered.position) {
                return Err(format!(
                    "{actor} restored at epoch {epoch} without what a read said of position {}: {:?}",
                    answered.position, answered.last
                ));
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
        if !self.working {
            return None;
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
        match event {
            Event::Started { actor, body, .. } if ReadRequest::from_bytes(body).is_ok() => {
                let last = self.last_receipt(actor);
                let its_order_had_one = order_read(body)
                    .is_some_and(|order| self.orders_with_receipts.contains_key(&(actor.clone(), order)));
                self.reads_begun
                    .entry(body.clone())
                    .or_insert((last, its_order_had_one));
            }
            Event::Finished {
                node,
                actor,
                epoch,
                body,
                replaced,
            } => {
                self.unread.insert((*node, actor.clone()));
                if !replaced && let Some(body) = body {
                    if ReadRequest::from_bytes(body).is_ok() {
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
                let commits = commits_in(rows).map_err(|why| format!("a row {actor} restored does not read: {why}"))?;
                self.hold_to_a_view(actor, &commits)?;
                self.hold_to_a_restore(actor, *epoch, &commits)?;
            }
            Event::NodeLost { holding, .. } => {
                let has_a_receipt = |actor: &&String| self.receipts.values().any(|receipt| receipt.actor == **actor);
                let holders: Vec<String> = holding.iter().filter(has_a_receipt).cloned().collect();
                self.told.holders_lost += u64::try_from(holders.len()).unwrap_or(0);
                self.lost_holders_of.extend(holders);
            }
            Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. } => {
                self.calls.push(event.clone());
                if ReadRequest::from_bytes(body).is_ok() {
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
}

impl Run<Truth> {
    /// The faults end and each order is read: a caller hears what its log holds, at or after each receipt.
    pub fn last_look(&mut self) -> Result<(), Failure> {
        self.sim.quiet(&mut self.checks)?;
        self.checks.working = false;
        for order in ORDERS {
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
