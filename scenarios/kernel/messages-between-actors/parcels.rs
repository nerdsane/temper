//! What the scenarios of work after the commit share (S-WORK-09, S-WORK-15): a small real app, the real machine
//! serving it, and each node's view of each actor's log, read on its own terms and not through the machine's fold.
//!
//! An order is an actor of its own and a depot is another, which an order reaches only by a message. `Ship` is one
//! move that leaves one of each follow-on: a timer, an intent and a message whose outcome has a declared path each
//! way. A depot's `Doom` makes one no message can apply on, since `Swallow` arms a timer past the year 9999, which
//! the real host refuses inside the real commit, as a failed disk would: the handler fails and nothing commits.
//! That is a failure and no refusal, until `Mend` lets it through.
//!
//! The rule on every view of every log: no key commits twice, and an outcome names a message its log holds, once.
//! What each scenario adds is that every follow-on ended, which it can only say when it has given it the time.
//!
//! A node's door names the actor of a record `<Set>-<id>` and asks it that way, and every message goes to the actor the
//! door names for its receiver's type and id (DST-FINDINGS 110). So a script here asks each record as the door does, by
//! its type and id, and reads each log under the name the door gives its actor.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::WAKE_SCAN_EVERY;
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{
    CommitCause, CommitRecord, KernelCause, MachineFrom, MessageEnded, MoveReply, MoveRequest, MoveTable, Serving,
};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};
use temper_step::{Planned, TransitionTable};

use crate::Ending;

/// The depot `Ship` tells, which a script stocks.
pub const READY_DEPOT: &str = "d-ready";
/// The depot `ShipToClosed` tells, which a script stocks and closes.
pub const CLOSED_DEPOT: &str = "d-closed";
/// The depot `ShipToNowhere` tells, which nothing ever makes.
pub const NO_DEPOT: &str = "d-nowhere";
/// The depot `ShipToBroken` tells, which a script dooms.
pub const BROKEN_DEPOT: &str = "d-broken";
/// The id an order and a depot share: `ShipToTwin` tells the depot of the id its own order has.
pub const TWIN: &str = "twin";
/// How many depots one `Spread` tells: past the 8 where v1's limit dropped spawns with a warning (L2-077).
pub const SPREAD: usize = 12;
/// How long after `Ship` an order's `reminder` comes due.
pub const REMINDER_MS: u64 = 30_000;
/// From a commit to all its follow-ons but a timer ending, with no fault and nothing asking: a dead scanner's lease,
/// the scans it missed and a load, as from due to fired.
pub const SOON_MS: u64 = 5 * 60_000;
/// Long past any resend, through many scans and their backoff, with nothing asking: twenty of the elected scanner's
/// periods (`WAKE_SCAN_EVERY`, which a run's nodes scan by).
pub const WATCHED_MS: u64 = 20 * WAKE_SCAN_EVERY.value().0;
/// How long an actor stays loaded with nothing to do, in a run that wants actors to sleep between its follow-ons.
pub const IDLE_MS: u64 = 5_000;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
pub const NODES: [u64; 3] = [1, 2, 3];
/// From any time a run reaches, past the year 9999, where the host refuses to set a timer.
const PAST_THE_LAST_DEADLINE_MS: i128 = 253_402_300_800_000;
/// One jump of a span of days, an hour. Each is what a suspended cluster sees on waking.
const JUMP_MS: u64 = 3_600_000;
/// How many times a scenario asks to see a log, once the faults have ended.
const LOOKS: usize = 5;
/// How many runs with no faults a roll under way may take to finish.
const SETTLING_RUNS: usize = 5;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

/// The actor a node's door names for the record of this type and id, `<Set>-<id>`: the one it asks, and the one every
/// message to that record reaches.
pub fn at_the_door(record: &str, id: &str) -> String {
    name_at_the_door(&name(record), id)
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn to_status(variant: &str) -> Vec<Effect> {
    vec![set("status", status(variant))]
}

fn now() -> Expr {
    Expr::Context(Context::Now)
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|one| name(one)).collect())
}

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record(called: &str, statuses: &[&str], time_field: &str) -> Record {
    let sum = Type::Sum(statuses.iter().map(|one| (name(one), None)).collect());
    Record {
        name: name(called),
        fields: vec![field("status", sum), field(time_field, Type::Time)],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    }
}

fn action(called: &str, of: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: Default::default(),
    }
}

fn intent(called: &str) -> FollowOn {
    FollowOn::Intent {
        action: name(called),
        on: Target::This,
        input: Default::default(),
    }
}

/// This message to this depot, with a declared path for each way it can end.
fn tell(called: &str, depot: &str) -> FollowOn {
    FollowOn::Message {
        record: name("Depot"),
        action: name(called),
        to: Expr::Literal(Value::Id {
            record: name("Depot"),
            id: OpaqueId::new(depot.to_owned()),
        }),
        input: Default::default(),
        paths: OutcomePaths {
            applied: Some(name("Received")),
            failed: None,
            unknown: Some(name("Lost")),
            refused: Some(name("Bounced")),
        },
    }
}

fn millis(ms: i128) -> Expr {
    Expr::Literal(Value::Milliseconds(Int::from_i128(ms)))
}

fn timer(called: &str, of: &str, after: Expr, fires: &str) -> Timer {
    Timer {
        name: name(called),
        record: name(of),
        when: TimerWhen::Wait { after },
        fires: name(fires),
    }
}

/// How long `beyond` waits: longer than the host will take while the depot is doomed, and a minute once it is mended.
fn until_beyond() -> Expr {
    let its_status = Expr::Field {
        of: Box::new(Expr::This),
        record: name("Depot"),
        field: name("status"),
    };
    Expr::If {
        condition: Box::new(Expr::Binary(
            BinaryOp::Equal,
            Box::new(its_status),
            Box::new(status("Doomed")),
        )),
        then: Box::new(millis(PAST_THE_LAST_DEADLINE_MS)),
        otherwise: Box::new(millis(60_000)),
    }
}

/// The name of the depot this place in a `Spread` tells.
pub fn spread_depot(at: usize) -> String {
    format!("d-spread-{at}")
}

/// Everyone a move here can run as may make every move, so that no refusal here is a refusal by policy.
fn everyone_moves(actions: &[Action]) -> Policy {
    let statement = |who: CallerKind, of: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name(of)),
            actions: actions
                .iter()
                .filter(|one| one.record == name(of))
                .map(|one| ActionRef(one.name.clone()))
                .collect(),
        },
        condition: None,
    };
    let kinds = [
        CallerKind::Person,
        CallerKind::AgentForPerson,
        CallerKind::App,
        CallerKind::Platform,
    ];
    Policy {
        groups: vec![],
        roles: vec![],
        statements: kinds
            .into_iter()
            .flat_map(|who| ["Order", "Depot"].map(|of| statement(who, of)))
            .collect(),
    }
}

/// The app. `Doubt` leaves an intent and a timer that are refused unless the order has bounced. `Received`, `Bounced`
/// and `Lost` are the paths of a message's outcome.
pub fn app() -> App {
    const ORDER: &[&str] = &["Open", "Shipped", "Received", "Bounced", "Lost"];
    const DEPOT: &[&str] = &["Ready", "Closed", "Doomed", "Mended"];
    let shipped = || to_status("Shipped");
    let spread = (0..SPREAD).map(|at| tell("Arrive", &spread_depot(at))).collect();
    let actions = vec![
        action("Open", "Order", Sources::Absent, to_status("Open"), vec![]),
        action(
            "Ship",
            "Order",
            from(ORDER),
            shipped(),
            vec![arm("reminder"), intent("Settle"), tell("Receive", READY_DEPOT)],
        ),
        action(
            "ShipToClosed",
            "Order",
            from(ORDER),
            shipped(),
            vec![tell("Receive", CLOSED_DEPOT)],
        ),
        action(
            "ShipToNowhere",
            "Order",
            from(ORDER),
            shipped(),
            vec![tell("Receive", NO_DEPOT)],
        ),
        action(
            "ShipToBroken",
            "Order",
            from(ORDER),
            shipped(),
            vec![tell("Swallow", BROKEN_DEPOT)],
        ),
        action(
            "ShipToTwin",
            "Order",
            from(ORDER),
            shipped(),
            vec![tell("Receive", TWIN)],
        ),
        action("Spread", "Order", from(ORDER), shipped(), spread),
        action(
            "Doubt",
            "Order",
            from(ORDER),
            vec![],
            vec![intent("WhenBounced"), arm("doubt")],
        ),
        action("Settle", "Order", from(ORDER), vec![set("settled", now())], vec![]),
        action(
            "WhenBounced",
            "Order",
            from(&["Bounced"]),
            vec![set("settled", now())],
            vec![],
        ),
        action("Reminded", "Order", from(ORDER), vec![], vec![]),
        action("Received", "Order", from(ORDER), to_status("Received"), vec![]),
        action("Bounced", "Order", from(ORDER), to_status("Bounced"), vec![]),
        action("Lost", "Order", from(ORDER), to_status("Lost"), vec![]),
        action("Stock", "Depot", Sources::Absent, to_status("Ready"), vec![]),
        action("Close", "Depot", from(&["Ready"]), to_status("Closed"), vec![]),
        action("Receive", "Depot", from(&["Ready"]), vec![set("last", now())], vec![]),
        action("Arrive", "Depot", Sources::Absent, to_status("Ready"), vec![]),
        action("Doom", "Depot", Sources::Absent, to_status("Doomed"), vec![]),
        action("Mend", "Depot", from(&["Doomed"]), to_status("Mended"), vec![]),
        action(
            "Swallow",
            "Depot",
            from(&["Doomed", "Mended"]),
            vec![],
            vec![arm("beyond")],
        ),
        action("Passed", "Depot", from(DEPOT), vec![], vec![]),
    ];
    let reminder_ms = i128::from(REMINDER_MS);
    App {
        records: vec![record("Order", ORDER, "settled"), record("Depot", DEPOT, "last")],
        policy: everyone_moves(&actions),
        actions,
        rules: vec![],
        timers: vec![
            timer("reminder", "Order", millis(reminder_ms), "Reminded"),
            timer("doubt", "Order", millis(reminder_ms), "WhenBounced"),
            timer("beyond", "Depot", until_beyond(), "Passed"),
        ],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What the actors serve: this app's table, under this bundle and control position.
#[derive(Debug)]
pub struct ParcelsApp;
impl MoveTable for ParcelsApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-parcels".to_owned(),
            control_position: 1,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Parcels = MachineFrom<ParcelsApp>;

pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

/// The record type of this app's one action of this name, which a move of it names.
pub fn set_of(app: &App, action: &str) -> Option<Name> {
    app.actions
        .iter()
        .find(|one| one.name == name(action))
        .map(|one| one.record.clone())
}

/// This move on this actor, under this key.
pub fn move_of(called: &str, actor: &str, key: &str) -> Vec<u8> {
    let set = set_of(&app(), called).expect("a move here is of this app's action");
    move_of_type(set.as_str(), called, actor, key)
}

/// This move of this record type's action on this actor, under this key.
pub fn move_of_type(set: &str, called: &str, actor: &str, key: &str) -> Vec<u8> {
    let request = MoveRequest {
        set: name(set),
        action: name(called),
        record: OpaqueId::new(actor.to_owned()),
        input: vec![],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// A time as a number, to add to and compare.
pub fn time_ms(time: &Time) -> i128 {
    let magnitude = time.0.magnitude().iter();
    let value = magnitude.fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    if time.0.is_negative() { -value } else { value }
}

/// The actor a message is going to: the one the door names for its receiver's type and id, as on a node.
pub fn receiver_of(to: &Value) -> Option<String> {
    match to {
        Value::Id { record, id } => Some(name_at_the_door(record, id.as_str())),
        _ => None,
    }
}

/// The commits of this log that journal how the message at this step of the commit at this position ended.
pub fn outcomes_of(log: &[CommitRecord], position: u64, step: u64) -> Vec<&CommitRecord> {
    let of_it = |commit: &&CommitRecord| {
        let outcome = commit.message_outcome.as_ref();
        outcome.is_some_and(|outcome| outcome.sent_at == position && outcome.step == step)
    };
    log.iter().filter(of_it).collect()
}

/// A receiver's commits that decide a message: each applies it or holds its refusal.
pub fn decisions_of(log: &[CommitRecord]) -> Vec<&CommitRecord> {
    let decides =
        |commit: &&CommitRecord| commit.cause == CommitCause::Move(Cause::Message) && commit.message_outcome.is_none();
    log.iter().filter(decides).collect()
}

/// A message's place among its commit's follow-ons.
fn step_of(at: usize) -> u64 {
    u64::try_from(at).unwrap_or(u64::MAX)
}

/// The rule on every view of every log, however far it got: no key commits twice, a refused decision holds its key
/// and nothing else, and an outcome names a message an earlier commit of this log holds, once.
fn holds_on_every_view(place: &str, log: &[CommitRecord]) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    let mut ended = BTreeSet::new();
    for commit in log {
        let here = || format!("{place}, {} at position {}", commit.action.as_str(), commit.position);
        if !keys.insert(&commit.key) {
            return Err(format!("{}: its key {:?} has committed already", here(), commit.key));
        }
        let is_decision = commit.cause == CommitCause::Move(Cause::Message) && commit.message_outcome.is_none();
        if is_decision && commit.refused.is_some() && (!commit.written.is_empty() || !commit.follow_ons.is_empty()) {
            return Err(format!(
                "{}: a refused message holds its key and nothing else, and this wrote {:?}",
                here(),
                commit.written
            ));
        }
        let Some(outcome) = &commit.message_outcome else {
            continue;
        };
        let sent = log.iter().find(|one| one.position == outcome.sent_at);
        let step = usize::try_from(outcome.step).ok();
        let follow_on = sent.and_then(|one| step.and_then(|step| one.follow_ons.get(step)));
        let is_message = matches!(follow_on, Some(Planned::Message { .. }));
        if !is_message || outcome.sent_at >= commit.position {
            return Err(format!(
                "{}: its outcome names no message before it: {outcome:?}",
                here()
            ));
        }
        if !ended.insert((outcome.sent_at, outcome.step)) {
            return Err(format!("{}: a second outcome of one message: {outcome:?}", here()));
        }
    }
    Ok(())
}

/// One message that a commit holds, and what its log says of its end.
fn message_ended(
    actor: &str,
    log: &[CommitRecord],
    commit: &CommitRecord,
    step: u64,
    to: &Value,
) -> Result<(), String> {
    let outcomes = outcomes_of(log, commit.position, step).len();
    if outcomes != 1 {
        return Err(format!(
            "{actor}'s commit at {} sent a message to {to:?}, and its log holds {outcomes} outcomes of it: it holds {:?}",
            commit.position,
            actions_of(log)
        ));
    }
    Ok(())
}

/// One intent that a commit holds, carried out once under the key that commit stored for it, naming that commit.
fn intent_ended(actor: &str, log: &[CommitRecord], commit: &CommitRecord, at: usize) -> Result<(), String> {
    let Some(key) = commit.follow_on_keys.get(at) else {
        return Err(format!(
            "{actor}'s commit at {} keeps no key for its intent",
            commit.position
        ));
    };
    let carried: Vec<&CommitRecord> = log.iter().filter(|one| one.key == *key).collect();
    let [one] = carried[..] else {
        return Err(format!(
            "{actor}'s commit at {} left an intent, and its log holds {} moves under its key: it holds {:?}",
            commit.position,
            carried.len(),
            actions_of(log)
        ));
    };
    if one.cause != CommitCause::Move(Cause::IntentDelivery) || one.caused_by != Some(commit.position) {
        return Err(format!(
            "{actor}'s intent from {} moved under the cause {:?}, caused by {:?}",
            commit.position, one.cause, one.caused_by
        ));
    }
    Ok(())
}

/// One arming a commit holds, once anything it armed is past due: one fire or give-up, unless a later commit
/// cancelled or replaced it, and never two.
fn arming_ended(actor: &str, log: &[CommitRecord], commit: &CommitRecord, timer: &Name) -> Result<(), String> {
    let fires = log
        .iter()
        .filter(|one| one.fired.as_ref() == Some(timer) && one.caused_by == Some(commit.position))
        .count();
    let changes_it = |one: &Planned<Value>| match one {
        Planned::ArmTimer { timer: named, .. } | Planned::CancelTimer { timer: named } => named == timer,
        _ => false,
    };
    let replaced = log
        .iter()
        .any(|one| one.position > commit.position && one.follow_ons.iter().any(changes_it));
    let given_up = log.iter().any(
        |one| matches!(one.cause, CommitCause::Kernel(KernelCause::GiveUp { arming }) if arming == commit.position),
    );
    if fires > 1 || (fires == 0 && !replaced && !given_up) {
        return Err(format!(
            "{actor}'s commit at {} armed {}, and its log holds {fires} fires of that arming",
            commit.position,
            timer.as_str()
        ));
    }
    Ok(())
}

/// What a log holds, to say in a failure.
pub fn actions_of(log: &[CommitRecord]) -> Vec<String> {
    log.iter().map(|commit| commit.action.as_str().to_owned()).collect()
}

/// Every follow-on this log's commits hold has ended, once. A scenario says so when it has given them the time.
pub fn every_follow_on_ended_once(actor: &str, log: &[CommitRecord]) -> Result<(), String> {
    for commit in log {
        for (at, follow_on) in commit.follow_ons.iter().enumerate() {
            match follow_on {
                Planned::Message { to, .. } => message_ended(actor, log, commit, step_of(at), to)?,
                Planned::Intent { .. } => intent_ended(actor, log, commit, at)?,
                Planned::ArmTimer { timer, .. } => arming_ended(actor, log, commit, timer)?,
                _ => {}
            }
        }
    }
    Ok(())
}

/// One message's outcome is what its receiver's log holds under the key its commit stored for it. Unknown says nothing
/// of a decision.
fn outcome_is_true(ended: Option<&MessageEnded>, decision: Option<&&CommitRecord>, to: &str) -> Result<(), String> {
    let refused = decision.map(|one| one.refused.as_ref());
    let true_of_it = match ended {
        Some(MessageEnded::Applied) => matches!(refused, Some(None)),
        Some(MessageEnded::Refused { reason }) => matches!(refused, Some(Some(said)) if said == reason),
        Some(MessageEnded::Unknown) | None => true,
    };
    if !true_of_it {
        return Err(format!(
            "a sender journaled {ended:?} of a message to {to}, and {to}'s log says {refused:?} under its key"
        ));
    }
    Ok(())
}

/// What the senders' logs say of their messages is what their receivers' logs hold, and a receiver decides only what a
/// sender's commit sent. These logs must hold every sender.
pub fn outcomes_are_true(logs: &BTreeMap<String, Vec<CommitRecord>>) -> Result<(), String> {
    let no_log = &[][..];
    let mut sent = BTreeSet::new();
    for log in logs.values() {
        for commit in log {
            for (at, follow_on) in commit.follow_ons.iter().enumerate() {
                let Planned::Message { to, .. } = follow_on else {
                    continue;
                };
                let Some(key) = commit.follow_on_keys.get(at) else {
                    return Err(format!("a commit at {} keeps no key for its message", commit.position));
                };
                sent.insert(key);
                let receiver = receiver_of(to).unwrap_or_default();
                let decisions = decisions_of(logs.get(&receiver).map_or(no_log, Vec::as_slice));
                let decision = decisions.iter().find(|one| one.key == *key);
                let outcomes = outcomes_of(log, commit.position, step_of(at));
                let ended = outcomes.first().and_then(|one| one.message_outcome.as_ref());
                outcome_is_true(ended.map(|one| &one.ended), decision, &receiver)?;
            }
        }
    }
    for (receiver, log) in logs {
        for decision in decisions_of(log) {
            if !sent.contains(&decision.key) {
                return Err(format!(
                    "{receiver} decided a message at {} under a key no sender's commit holds: {:?}",
                    decision.position, decision.key
                ));
            }
        }
    }
    Ok(())
}

/// The moves of a seed's workload: these actions on the records of this type with these ids, each asked of the actor
/// the door names for it, and now and then one it asked before, as a caller that heard nothing asks again.
#[derive(Debug)]
pub struct Work {
    /// The type of the records the workload moves.
    pub of: &'static str,
    pub orders: &'static [&'static str],
    pub actions: &'static [&'static str],
    pub left: u64,
    pub asked: Vec<Request>,
}

/// A scenario's eyes: the rule on every view of every log, and what it saw go by.
#[derive(Debug, Default)]
pub struct Watching {
    pub work: Option<Work>,
    /// The longest log each actor's views have held, the latest among equals.
    pub longest: BTreeMap<String, Vec<CommitRecord>>,
    /// When each message left, in simulated ms, and from and to whom.
    pub sends: Vec<(u64, String, String)>,
    /// How many handlers have begun on each actor.
    pub runs: BTreeMap<String, u64>,
    /// Every request sent by a script, so a key is never used twice by accident.
    pub keys: u64,
    unread: BTreeSet<(u64, String)>,
    answered: BTreeMap<Vec<u8>, Vec<u8>>,
    not_answered: BTreeMap<Vec<u8>, String>,
    /// The node whose handler last took a message for this actor.
    ran_on: BTreeMap<String, u64>,
}
impl Watching {
    pub fn with_work(work: Work) -> Self {
        Self {
            work: Some(work),
            ..Self::default()
        }
    }

    pub fn next_key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    /// The longest log any view of this actor has held, with nothing asking to see it.
    pub fn seen(&self, actor: &str) -> &[CommitRecord] {
        self.longest.get(actor).map_or(&[], Vec::as_slice)
    }

    fn read(&mut self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        let place = format!("{actor} on node {}", node.id());
        let log = read_rows(&place, &rows)?;
        holds_on_every_view(&place, &log)?;
        let longest = self.longest.entry(actor.to_owned()).or_default();
        if log.len() >= longest.len() {
            *longest = log;
        }
        Ok(true)
    }
}
impl Scenario for Watching {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let work = self.work.as_mut()?;
        work.left = work.left.checked_sub(1)?;
        if !work.asked.is_empty() && rng.choose(4) == 0 {
            return Some(work.asked[rng.choose(work.asked.len())].clone());
        }
        let order = work.orders[rng.choose(work.orders.len())];
        let action = work.actions[rng.choose(work.actions.len())];
        let key = format!("work-{}", work.left);
        let request = Request {
            actor: at_the_door(work.of, order),
            body: move_of_type(work.of, action, order, &key),
        };
        work.asked.push(request.clone());
        Some(request)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Started { node, actor, .. } => {
                self.ran_on.insert(actor.clone(), *node);
                *self.runs.entry(actor.clone()).or_default() += 1;
            }
            Event::TimerStarted { actor, .. } => {
                *self.runs.entry(actor.clone()).or_default() += 1;
            }
            Event::Answered { body, reply, .. } => {
                self.answered.insert(body.clone(), reply.clone());
            }
            Event::NotAnswered { body, error, .. } => {
                self.not_answered.insert(body.clone(), error.clone());
            }
            Event::SendLeft { from, to, .. } => self.sends.push((world.elapsed_ms(), from.clone(), to.clone())),
            _ => {}
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for node in world.nodes() {
            let here: Vec<String> = self
                .unread
                .iter()
                .filter(|(id, _)| *id == node.id())
                .map(|(_, actor)| actor.clone())
                .collect();
            for actor in here {
                if self.read(&node, &actor)? {
                    self.unread.remove(&(node.id(), actor));
                }
            }
        }
        Ok(())
    }
}

fn read_rows(place: &str, rows: &[temper_kernel::Row]) -> Result<Vec<CommitRecord>, String> {
    let read = |(_, row): &temper_kernel::Row| {
        CommitRecord::from_row(row).map_err(|why| format!("{place}: a row of its log does not read: {why:?}"))
    };
    rows.iter().map(read).collect()
}

/// A script stopped on this.
pub fn stopped(sim: &Sim<Parcels>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

pub fn up_nodes(sim: &Sim<Parcels>) -> Vec<u64> {
    sim.world().nodes().iter().map(NodeView::id).collect()
}

/// A request, with no faults drawn and no time passing unless the work needs it, and its answer or what was said in
/// place of one. An `Err` outside is a rule broken on the way.
fn answer_to(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    (from, actor): (u64, &str),
    body: &[u8],
) -> Result<Result<Vec<u8>, String>, Failure> {
    checks.answered.remove(body);
    checks.not_answered.remove(body);
    sim.send(from, actor, body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if !checks.answered.contains_key(body) && !checks.not_answered.contains_key(body) {
        let up = up_nodes(sim);
        sim.pass(PAST_ANY_LEASE_MS, &up, checks)?;
    }
    if let Some(reply) = checks.answered.remove(body) {
        return Ok(Ok(reply));
    }
    let said = checks.not_answered.remove(body).unwrap_or_else(|| "nothing".to_owned());
    Ok(Err(format!("{actor} was asked from node {from} and said {said}")))
}

/// A request a script needs answered.
pub fn ask(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    seed: u64,
    to: (u64, &str),
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    answer_to(sim, checks, to, body)?.map_err(|said| stopped(sim, seed, said))
}

/// A request safe to send twice, once the faults have ended. A node that stopped since or is on its way out may turn
/// it away, so it goes again, from another, with stopped nodes brought back.
pub fn ask_again(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    seed: u64,
    actor: &str,
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    let mut said = String::new();
    for look in 0..LOOKS {
        sim.quiet(checks)?;
        let up = up_nodes(sim);
        let Some(from) = up.get(look % up.len().max(1)).copied() else {
            return Err(stopped(sim, seed, "no node is up".to_owned()));
        };
        match answer_to(sim, checks, (from, actor), body)? {
            Ok(reply) => return Ok(reply),
            Err(why) => said = why,
        }
    }
    Err(stopped(sim, seed, format!("after {LOOKS} tries: {said}")))
}

/// The position a move's reply says it committed at. A move a script needs must commit.
pub fn committed_at(sim: &Sim<Parcels>, seed: u64, what: &str, reply: &[u8]) -> Result<u64, Failure> {
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Applied { position, .. }) => Ok(position),
        other => Err(stopped(
            sim,
            seed,
            format!("{what} did not commit: it answered {other:?}"),
        )),
    }
}

/// A move a script needs, asked as a node's door asks it: of the actor the door names for the record its action is on
/// and this id, with the id in the request. It must commit, from this node. Returns its position.
pub fn moved_at_the_door(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    seed: u64,
    (from, id): (u64, &str),
    action: &str,
) -> Result<u64, Failure> {
    let app = app();
    let Some(declared) = set_of(&app, action).and_then(|set| app.action(&set, &name(action))) else {
        return Err(stopped(sim, seed, format!("{action} is not this app's action")));
    };
    let actor = at_the_door(declared.record.as_str(), id);
    let key = checks.next_key();
    let reply = ask(sim, checks, seed, (from, &actor), &move_of(action, id, &key))?;
    committed_at(sim, seed, &format!("{action} on {actor}"), &reply)
}

/// A move a script needs, which must commit, from this node. Returns its position.
pub fn moved(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    seed: u64,
    (from, actor): (u64, &str),
    action: &str,
) -> Result<u64, Failure> {
    let key = checks.next_key();
    let reply = ask(sim, checks, seed, (from, actor), &move_of(action, actor, &key))?;
    committed_at(sim, seed, &format!("{action} on {actor}"), &reply)
}

/// How many rows this node's view of this actor's log holds now, if it can say.
pub fn rows_on(world: &World<'_>, node: u64, actor: &str) -> Option<usize> {
    let nodes = world.nodes();
    let view = nodes.iter().find(|view| view.id() == node)?;
    let rows = view.rows(actor, LOG_PREFIX).ok()??;
    Some(rows.len())
}

/// The log of the actor the door names for the record of this type and id, as its holder has it, asked for so that it
/// is the holder's, and no replaced holder's tail: a request that writes nothing wakes it if it sleeps, and the reply
/// says its holder serves it. A scenario asks only once it has looked at what happened with nothing asking.
pub fn log_when_asked(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    seed: u64,
    (record, id): (&str, &str),
) -> Result<Vec<CommitRecord>, Failure> {
    let actor = at_the_door(record, id);
    let actor = actor.as_str();
    let key = checks.next_key();
    ask_again(sim, checks, seed, actor, &move_of_type(record, "Look", id, &key))?;
    let Some(node) = checks.ran_on.get(actor).copied() else {
        return Err(stopped(sim, seed, format!("{actor} answered and no handler ran it")));
    };
    for _ in 0..LOOKS {
        let read = {
            let world = sim.world();
            let nodes = world.nodes();
            let view = nodes.iter().find(|view| view.id() == node);
            view.map(|view| view.rows(actor, LOG_PREFIX))
        };
        if let Some(Ok(Some(rows))) = read {
            return read_rows(actor, &rows).map_err(|why| stopped(sim, seed, why));
        }
        sim.pass(PAST_ANY_LEASE_MS, &NODES, checks)?;
    }
    Err(stopped(sim, seed, format!("node {node} has no log of {actor} to read")))
}

/// The logs of the actors the door names for these records, each from its holder, under the name the door gives it.
pub fn logs_when_asked(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    seed: u64,
    records: &[(&str, &str)],
) -> Result<BTreeMap<String, Vec<CommitRecord>>, Failure> {
    let mut logs = BTreeMap::new();
    for &(record, id) in records {
        let log = log_when_asked(sim, checks, seed, (record, id))?;
        logs.insert(at_the_door(record, id), log);
    }
    Ok(logs)
}

/// The faults end, and what they left is over. Only the scheduler's own moves take a version roll under way to its
/// end, and a node it left draining would turn requests away for good.
pub fn settle(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    sim.quiet(checks)?;
    for _ in 0..SETTLING_RUNS {
        if sim.watch().rolls.iter().all(|roll| roll.finished_ms.is_some()) {
            return Ok(());
        }
        sim.run(checks)?;
        sim.quiet(checks)?;
    }
    Err(stopped(
        sim,
        seed,
        format!("a roll had not finished after {SETTLING_RUNS} runs with no faults"),
    ))
}

/// Time passes with nothing asking and no more faults, with nodes kept running as a supervisor would, a scanner's period
/// (`WAKE_SCAN_EVERY`) at a time.
pub fn watch(sim: &mut Sim<Parcels>, checks: &mut Watching, ms: u64) -> Result<(), Failure> {
    let mut left = ms;
    while left > 0 {
        let by = left.min(WAKE_SCAN_EVERY.value().0);
        left -= by;
        sim.pass(by, &NODES, checks)?;
        sim.quiet(checks)?;
    }
    Ok(())
}

/// A span of days goes by in jumps with a lease of ordinary time after each, so that it costs a few thousand
/// transitions, and whatever else it takes to get through it is real work. A jump outlasts every lease, which stops
/// every node, so each is brought back after it, or no timer would run for the rest of the span.
pub fn pass_days(sim: &mut Sim<Parcels>, checks: &mut Watching, ms: u64) -> Result<(), Failure> {
    let mut left = ms;
    while left > 0 {
        let by = left.min(JUMP_MS);
        left -= by;
        sim.apply(Step::Advance(by), checks)?;
        sim.quiet(checks)?;
        sim.pass(PAST_ANY_LEASE_MS, &NODES, checks)?;
    }
    Ok(())
}

/// The seed's faults, but for a full disk. A due timer on a full disk fails its run and then its retry's own write,
/// spends no retry and runs again at once, with no time passing, so that a drive through it never ends. That is news
/// for whoever owns the pinned runtime, and a timer is what a pending message wakes by.
pub fn faults_here() -> Vec<FaultKind> {
    let on = Options::default().faults.into_iter();
    on.filter(|kind| *kind != FaultKind::DiskFull).collect()
}

/// What a run came to, for a machine `MachineFrom` makes, the failure in it if there was one.
fn ended<M: MakesMachine>(sim: &Sim<M>, failure: Option<Failure>) -> Ending {
    match failure {
        Some(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        None => Ending::passed(sim.trace_hash()),
    }
}

/// A seed's script from its first boot.
pub fn scripted(
    seed: u64,
    options: Options,
    mut checks: Watching,
    script: fn(&mut Sim<Parcels>, &mut Watching, u64) -> Result<(), Failure>,
) -> Ending {
    let mut sim = match Sim::<Parcels>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed);
    ended(&sim, went.err())
}

/// A run with no faults.
pub fn no_faults() -> Options {
    Options {
        faults: vec![],
        ..Options::default()
    }
}
