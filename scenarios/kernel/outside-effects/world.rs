//! What the scenarios of outside effects share (S-WORK-07, S-DOOR-12): a small real app whose moves ask for
//! outside calls, the real machine serving it on real nodes, the simulator's outside world as the far side, and
//! the rules every log and every request heard must keep, on every transition.
//!
//! A payment is an actor of its own. Each destination below is one declared way out, with what it declares
//! of its target, and a stand-in at an address of its own. The stand-in's script is what it does with each
//! request. What it heard, and what the logs hold, are all a scenario looks at, so nothing here says how a
//! node carries an effect out.
use core::net::{IpAddr, Ipv4Addr};
use std::collections::{BTreeMap, BTreeSet};

use temper_egress::effects::KEY_HEADER;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::door::{Destination, Door, Endpoint, Reach, Scheme, StatusQuery};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Time, Type, Value};
use temper_kernel::commit::{CommitCause, CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::effects::{AskedEffect, AttemptEnd, EffectEntry, EffectOutcome};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::ReadRequest;
use temper_sim::outside::{Answer, Dial, Heard, Outside, Turn};
use temper_sim::{Event, Failure, NodeView, Options, OutsideWork, Request, Scenario, Schedule, Sim, Step, World};
use temper_step::{Planned, TransitionTable};

use crate::Ending;

/// A plain destination: it honours keys and declares nothing else.
pub const KEYED: &str = "keyed";
/// It honours keys and declares a status query.
pub const QUERIED: &str = "queried";
/// It does not honour keys, so its effects may repeat.
pub const BARE: &str = "bare";
/// It declares at most once, and a status query too, which at most once beats.
pub const ONCE: &str = "once";
/// It honours keys and keeps them for [`KEEPS_KEYS_MS`].
pub const BRIEF: &str = "brief";
/// It declares a deadline of [`SHORT_MS`].
pub const SHORT: &str = "short";
/// It declares a deadline of [`LONG_MS`].
pub const LONG: &str = "long";
/// A second plain destination, for what a slow one must not delay.
pub const OTHER: &str = "other";
/// Its name answers a loopback address, so the door refuses every call to it.
pub const INNER: &str = "inner";
pub const REFUSED_FOR_ITS_ADDRESS: &str = "private_address";

pub const DEADLINE_MS: u64 = 120_000;
pub const SHORT_MS: u64 = 30_000;
pub const LONG_MS: u64 = 600_000;
pub const KEEPS_KEYS_MS: u64 = 3_600_000;
const ONE_MINUTE_MS: u64 = 60_000;
const ONE_HOUR_MS: u64 = 3_600_000;
/// How far a wait lets time pass before it looks again.
const TICK_MS: u64 = 1_000;
/// How long a wait looks every tick. Past this it looks every [`LONG_WAIT_MS`].
const FINE_FOR_MS: u64 = 600_000;
const LONG_WAIT_MS: u64 = 600_000;
/// Long enough for any retry bound inside the 30-day window to have run out.
pub const THIRTY_ONE_DAYS_MS: u64 = 31 * 24 * ONE_HOUR_MS;
const PREFIX: &str = "/v1/";
const CHARGE: &str = "charge";
const STATUS_PATH: &str = "status";
/// How long a move on an actor may stay unanswered with no faults on.
const ANSWERED_WITHIN_MS: u64 = 60_000;
/// How many times a script sends a move again, if no one answered it.
const TRIES: usize = 4;
/// How long an effect may take to reach its far side with no faults on and nothing in its way.
pub const REACHES_WITHIN_MS: u64 = 60_000;

const STATUSES: &[&str] = &["Asked", "Paid", "Failed", "Unknown", "Refused"];
const PAID: &str = "paid";
const PAY_FAILED: &str = "pay_failed";
const PAY_UNKNOWN: &str = "pay_unknown";
const PAY_REFUSED: &str = "pay_refused";
/// The moves that take no outside call and that ask one, on a record made already, for the scenarios that
/// need the actor loaded before they cut a commit short.
pub const OPEN: &str = "open";
pub const PAY_TWO: &str = "pay_two";
pub const PAY_THIRD: &str = "pay_third";
pub const PAY_SIBLING: &str = "pay_sibling";
pub const FIRST: &str = "first";
pub const SECOND: &str = "second";
pub const THIRD: &str = "third";
pub const SIBLING: &str = "sibling";

/// The answers of each case an effect's answer can be, each at a path of its own below [`KEYED`].
pub const CASES: &[&str] = &[
    "toomany",
    "busy",
    "broke",
    "badgateway",
    "dropped",
    "timedout",
    "missing",
    "badrequest",
    "garbled",
    "wrongtype",
    "toolong",
];

struct Declaring {
    name: &'static str,
    deadline_ms: u64,
    honours_keys: bool,
    keeps_keys_ms: Option<u64>,
    query: bool,
    at_most_once: bool,
}

const fn plain(name: &'static str) -> Declaring {
    Declaring {
        name,
        deadline_ms: DEADLINE_MS,
        honours_keys: true,
        keeps_keys_ms: None,
        query: false,
        at_most_once: false,
    }
}

const DECLARED: [Declaring; 9] = [
    plain(KEYED),
    Declaring {
        query: true,
        ..plain(QUERIED)
    },
    Declaring {
        honours_keys: false,
        ..plain(BARE)
    },
    Declaring {
        query: true,
        at_most_once: true,
        ..plain(ONCE)
    },
    Declaring {
        keeps_keys_ms: Some(KEEPS_KEYS_MS),
        ..plain(BRIEF)
    },
    Declaring {
        deadline_ms: SHORT_MS,
        ..plain(SHORT)
    },
    Declaring {
        deadline_ms: LONG_MS,
        ..plain(LONG)
    },
    plain(OTHER),
    plain(INNER),
];

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

/// A destination's stand-in, each at a public address of its own, but [`INNER`], which is loopback.
pub fn address_of(destination: &str) -> IpAddr {
    let place = DECLARED.iter().position(|one| one.name == destination);
    let place = place
        .and_then(|at| u8::try_from(at).ok())
        .expect("a declared destination");
    if destination == INNER {
        return IpAddr::V4(Ipv4Addr::LOCALHOST);
    }
    IpAddr::V4(Ipv4Addr::new(93, 184, 216, 40 + place))
}

fn host_of(destination: &str) -> String {
    format!("{destination}.declared.example")
}

/// What a request for this path below a destination's prefix reaches there.
pub fn target_of(path: &str) -> String {
    format!("{PREFIX}{path}")
}

pub fn charge_target() -> String {
    target_of(CHARGE)
}

pub fn status_target() -> String {
    target_of(STATUS_PATH)
}

pub fn doors() -> Vec<Door> {
    let each = DECLARED.iter().map(|one| {
        Door::Destination(Destination {
            name: name(one.name),
            deadline: Milliseconds(one.deadline_ms),
            honours_keys: one.honours_keys,
            may_carry_personal_data: false,
            keeps_keys_for: one.keeps_keys_ms.map(Milliseconds),
            status_query: one.query.then(|| StatusQuery {
                path: format!("/{STATUS_PATH}").into(),
            }),
            at_most_once: one.at_most_once,
            reach: Reach::Endpoint(Endpoint {
                scheme: Scheme::Http,
                host: host_of(one.name).into(),
                port: 80,
                path_prefix: PREFIX.into(),
                streamed: None,
            }),
        })
    });
    each.collect()
}

fn declared(destination: &Name) -> Option<&'static Declaring> {
    DECLARED.iter().find(|one| one.name == destination.as_str())
}

fn field(called: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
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

fn request_to(path: &str) -> Expr {
    let text = |value: &str| Value::Text(value.into());
    Expr::Literal(Value::Record(
        BTreeMap::from([
            (name("method"), text("POST")),
            (name("path"), text(path)),
            (name("body"), text("{}")),
        ])
        .into(),
    ))
}

fn paths() -> OutcomePaths {
    OutcomePaths {
        applied: Some(name(PAID)),
        failed: Some(name(PAY_FAILED)),
        unknown: Some(name(PAY_UNKNOWN)),
        refused: Some(name(PAY_REFUSED)),
    }
}

fn call(destination: &str, path: &str) -> FollowOn {
    FollowOn::OutsideCall {
        destination: name(destination),
        request: request_to(path),
        paths: paths(),
    }
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name("Payment"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn any_status() -> Sources {
    Sources::Statuses(STATUSES.iter().map(|one| name(one)).collect())
}

fn asked() -> Vec<Effect> {
    vec![set("status", status("Asked"))]
}

fn taking(keys: &[(&str, Type)]) -> InputSchema {
    let each = keys.iter().map(|(key, ty)| InputKey {
        name: name(key),
        ty: ty.clone(),
        source: InputSource::Caller,
    });
    InputSchema { keys: each.collect() }
}

/// The action that makes a payment and asks this destination.
pub fn pay(destination: &str) -> String {
    format!("pay_{destination}")
}

/// The action that asks this destination of a payment made already.
pub fn more(destination: &str) -> String {
    format!("more_{destination}")
}

/// The action that makes a payment and asks one case of [`CASES`].
pub fn case(word: &str) -> String {
    format!("case_{word}")
}

/// What a case's far side answers at.
pub fn case_target(word: &str) -> String {
    target_of(&format!("case-{word}"))
}

fn outcome_moves() -> Vec<Action> {
    let mut paid = action(
        PAID,
        any_status(),
        vec![
            set("status", status("Paid")),
            set("receipt", Expr::Input(name("receipt"))),
        ],
        vec![],
    );
    paid.input = taking(&[("receipt", Type::Text)]);
    let mut refused = action(
        PAY_REFUSED,
        any_status(),
        vec![
            set("status", status("Refused")),
            set("cause", Expr::Input(name("cause"))),
        ],
        vec![],
    );
    refused.input = taking(&[("cause", Type::Text), ("hop", Type::Int)]);
    vec![
        paid,
        refused,
        action(PAY_FAILED, any_status(), vec![set("status", status("Failed"))], vec![]),
        action(
            PAY_UNKNOWN,
            any_status(),
            vec![set("status", status("Unknown"))],
            vec![],
        ),
    ]
}

fn moves() -> Vec<Action> {
    let mut all = outcome_moves();
    all.push(action(OPEN, Sources::Absent, asked(), vec![]));
    all.push(action(
        PAY_TWO,
        Sources::Absent,
        asked(),
        vec![call(KEYED, FIRST), call(KEYED, SECOND)],
    ));
    all.push(action(PAY_THIRD, any_status(), vec![], vec![call(KEYED, THIRD)]));
    all.push(action(
        PAY_SIBLING,
        Sources::Absent,
        asked(),
        vec![call(KEYED, SIBLING)],
    ));
    for one in &DECLARED {
        let asking = || vec![call(one.name, CHARGE)];
        all.push(action(&pay(one.name), Sources::Absent, asked(), asking()));
        all.push(action(&more(one.name), any_status(), vec![], asking()));
    }
    for word in CASES {
        let path = format!("case-{word}");
        all.push(action(&case(word), Sources::Absent, asked(), vec![call(KEYED, &path)]));
    }
    all
}

fn everyone_moves(actions: &[Action]) -> Policy {
    let statement = |who: CallerKind| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Payment")),
            actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
        },
        condition: None,
    };
    let kinds = [CallerKind::Person, CallerKind::AgentForPerson, CallerKind::App];
    Policy {
        groups: vec![],
        roles: vec![],
        statements: kinds.into_iter().map(statement).collect(),
    }
}

pub fn app() -> App {
    let statuses = STATUSES.iter().map(|one| (name(one), None)).collect();
    let actions = moves();
    App {
        records: vec![Record {
            name: name("Payment"),
            fields: vec![
                field("status", Type::Sum(statuses), None),
                field("receipt", Type::Text, Some(Value::Text(String::new().into()))),
                field("cause", Type::Text, Some(Value::Text(String::new().into()))),
            ],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: everyone_moves(&actions),
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: doors(),
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What these actors serve: this app's table, under this bundle and control position.
#[derive(Debug)]
pub struct PaymentsApp;
impl MoveTable for PaymentsApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-payments".to_owned(),
            control_position: 1,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Payments = MachineFrom<PaymentsApp>;

/// What a stand-in answers an effect it took, which decodes into `paid`'s input.
pub fn done_answer() -> Answer {
    Answer::plain(200, r#"{"receipt":"r-1"}"#)
}

pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

fn move_of(called: &str, record: &str, key: &str) -> MoveRequest {
    MoveRequest {
        action: name(called),
        record: OpaqueId::new(record.to_owned()),
        input: vec![],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: trace_of(key),
        platform_positions: vec![],
    }
}

/// A time as a number, to compare and subtract.
pub fn millis(time: &Time) -> i128 {
    let magnitude = time.0.magnitude().iter();
    let value = magnitude.fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    if time.0.is_negative() { -value } else { value }
}

/// What the commits of one log say of one effect its log asks for, in log order, each with its commit's time.
#[derive(Clone, Debug)]
pub struct Fold {
    pub asked: AskedEffect,
    pub started: Vec<(u32, i128)>,
    pub ended: Vec<(u32, AttemptEnd, i128)>,
    pub queried: Vec<(u32, bool)>,
    pub outcome: Option<EffectOutcome>,
    pub asked_at: i128,
}

impl Fold {
    pub fn ends(&self) -> Vec<AttemptEnd> {
        self.ended.iter().map(|(_, end, _)| *end).collect()
    }
    fn done_said(&self) -> bool {
        self.queried.iter().any(|(_, done)| *done)
    }
}

fn path_of(outcome: EffectOutcome) -> &'static str {
    match outcome {
        EffectOutcome::Answered => PAID,
        EffectOutcome::Failed => PAY_FAILED,
        EffectOutcome::Refused => PAY_REFUSED,
        EffectOutcome::Unknown => PAY_UNKNOWN,
    }
}

/// One log's effects, with the rules that hold of any prefix of it. An effect waits for every effect asked
/// before it, so one is in flight per record, in log order (S-WORK-07). A log's attempts count up, one at a time,
/// each ending before the next. No attempt begins once a done answer or an outcome is journaled, and none
/// after an unknown until the query its destination declares has ended, and none more than once where a
/// destination declares at most once (S-DOOR-12). An outcome commits with the declared move it feeds. An
/// effect's label says what its destination declares.
pub fn fold_effects(actor: &str, log: &[CommitRecord]) -> Result<Vec<Fold>, String> {
    let mut folds: Vec<Fold> = vec![];
    let mut keys = BTreeSet::new();
    for commit in log {
        let at = commit.position;
        for asked in commit.effects_asked() {
            let Some(door) = declared(&asked.destination) else {
                return Err(format!(
                    "{actor} at {at} asks {} of a destination no one declares",
                    asked.key
                ));
            };
            if asked.may_repeat == door.honours_keys {
                return Err(format!(
                    "{actor} at {at} asks {} of {}, which says it honours keys: {}, with the label may repeat: {}",
                    asked.key,
                    asked.destination.as_str(),
                    door.honours_keys,
                    asked.may_repeat
                ));
            }
            if !keys.insert(asked.key.clone()) {
                return Err(format!("{actor} at {at} asks a second effect under {}", asked.key));
            }
            folds.push(Fold {
                asked,
                started: vec![],
                ended: vec![],
                queried: vec![],
                outcome: None,
                asked_at: millis(&commit.commit_time),
            });
        }
        for entry in commit.effect_entries() {
            journal(actor, commit, &entry, &mut folds)?;
        }
    }
    Ok(folds)
}

fn journal(actor: &str, commit: &CommitRecord, entry: &EffectEntry, folds: &mut [Fold]) -> Result<(), String> {
    let at = commit.position;
    let time = millis(&commit.commit_time);
    let key = match entry {
        EffectEntry::Started { key, .. }
        | EffectEntry::Ended { key, .. }
        | EffectEntry::Queried { key, .. }
        | EffectEntry::Outcome { key, .. } => key,
    };
    let Some(place) = folds.iter().position(|fold| fold.asked.key == *key) else {
        return Err(format!(
            "{actor} at {at} journals {entry:?}, which no commit before it asks"
        ));
    };
    if !folds[..place].iter().all(|before| before.outcome.is_some()) {
        return Err(format!(
            "{actor} at {at} journals {entry:?} while an effect asked before it has no outcome, so two are in flight on one record"
        ));
    }
    let fold = &mut folds[place];
    let door = declared(&fold.asked.destination).expect("its asking commit named a declared destination");
    let said = |why: &str| Err(format!("{actor} at {at} journals {entry:?}: {why}"));
    match entry {
        EffectEntry::Started { attempt, .. } => {
            if fold.outcome.is_some() || fold.done_said() {
                return said("its outcome is already journaled, so no attempt begins");
            }
            if door.at_most_once && !fold.started.is_empty() {
                return said("its destination declares at most once");
            }
            let open = fold.started.len() > fold.ended.len();
            let next = fold.started.len() + 1;
            if open || usize::try_from(*attempt).ok() != Some(next) {
                return said("attempts count up, each ending before the next");
            }
            let unknown_last = fold.ended.last().is_some_and(|(_, end, _)| *end == AttemptEnd::Unknown);
            let queried_last = fold
                .queried
                .last()
                .is_some_and(|(of, _)| Some(of) == fold.started.last().map(|(one, _)| one));
            if door.query && unknown_last && !queried_last {
                return said("the last attempt's unknown had to go to its destination's status query first");
            }
            fold.started.push((*attempt, time));
        }
        EffectEntry::Ended { attempt, end, .. } => {
            if fold.started.last().map(|(one, _)| one) != Some(attempt) || fold.started.len() == fold.ended.len() {
                return said("an attempt ends once, after it starts");
            }
            fold.ended.push((*attempt, *end, time));
        }
        EffectEntry::Queried { attempt, done, .. } => {
            if !door.query || door.at_most_once {
                return said("its destination has no status query to ask");
            }
            let ended_unknown = fold
                .ended
                .last()
                .is_some_and(|(of, end, _)| of == attempt && *end == AttemptEnd::Unknown);
            if !ended_unknown {
                return said("a status query settles an attempt that ended unknown");
            }
            fold.queried.push((*attempt, *done));
        }
        EffectEntry::Outcome { outcome, .. } => {
            if fold.outcome.is_some() {
                return said("an effect has one outcome");
            }
            if commit.cause != CommitCause::Move(Cause::EffectAnswer) || commit.action.as_str() != path_of(*outcome) {
                return said(&format!(
                    "it commits as {} under {:?}, and not the declared move it feeds",
                    commit.action.as_str(),
                    commit.cause
                ));
            }
            fold.outcome = Some(*outcome);
        }
    }
    Ok(())
}

/// One node's view of one log.
#[derive(Debug)]
struct View {
    epoch: u64,
    commits: Vec<CommitRecord>,
}

/// The rules that run on every transition, and how a run's moves reach its schedule.
pub struct Ledger {
    outside: Outside,
    unread: BTreeSet<(u64, String)>,
    /// The epoch each node's holder of each actor last ran under, which a view takes when it is read.
    epochs: BTreeMap<(u64, String), u64>,
    views: BTreeMap<(u64, String), View>,
    /// What each request's body was answered with, or, as `None`, that it was not.
    replies: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    /// The body of each run that has ended on a holder, its outcome behind the ownership check.
    finished: BTreeSet<Vec<u8>>,
    touched: BTreeSet<String>,
    workload: Option<Workload>,
    /// Each key any view of any log has asked, with the most attempts any such view has started. A view of a
    /// tail that was lost counts too, and so does one whose node is gone: a send can't be judged by what a later
    /// holder knows.
    most_started: BTreeMap<String, usize>,
}

/// A seed's moves under faults, each on a record of its own.
struct Workload {
    left: u32,
    next: u32,
}

const WORK_DESTINATIONS: [&str; 4] = [KEYED, QUERIED, BARE, ONCE];
/// How many ordinary moves one workload move takes, on average.
const WORK_ODDS: usize = 4;

impl Ledger {
    fn new(outside: &Outside) -> Self {
        Self {
            outside: outside.clone(),
            unread: BTreeSet::new(),
            epochs: BTreeMap::new(),
            views: BTreeMap::new(),
            replies: BTreeMap::new(),
            finished: BTreeSet::new(),
            touched: BTreeSet::new(),
            workload: None,
            most_started: BTreeMap::new(),
        }
    }

    fn read(&self, node: &NodeView<'_>, actor: &str) -> Result<Option<Vec<CommitRecord>>, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(None);
        };
        let each = rows.iter().map(|(_, row)| {
            CommitRecord::from_row(row).map_err(|why| format!("a row of {actor}'s log does not read: {why:?}"))
        });
        each.collect::<Result<Vec<_>, _>>().map(Some)
    }

    /// Each log's view on the node with the highest epoch, which a takeover has not left behind.
    fn newest(&self, actor: &str) -> Option<(u64, &View)> {
        let each = self.views.iter().filter(|((_, of), _)| of == actor);
        let view = each.max_by_key(|((node, _), view)| (view.epoch, *node));
        view.map(|((node, _), view)| (*node, view))
    }

    /// Only the holder that journaled a start sends its attempt, once, with its stored key, and only after that
    /// start is journaled (S-WORK-07). A query goes only where its destination declares one and not at most once
    /// (S-DOOR-12).
    fn every_request_heard_had_its_start(&self) -> Result<(), String> {
        let heard = self.outside.heard();
        let most = &self.most_started;
        let mut sent: BTreeMap<&str, usize> = BTreeMap::new();
        for one in &heard {
            let Some(door) = DECLARED.iter().find(|door| address_of(door.name) == one.reached.ip()) else {
                return Err(format!("{} heard a request no destination names", one.reached));
            };
            let keys = one.header(KEY_HEADER);
            let [key] = keys.as_slice() else {
                return Err(format!("{} heard {} keys on {}", door.name, keys.len(), one.target));
            };
            if !most.contains_key(*key) {
                return Err(format!(
                    "{} heard {} under {key}, which no log asks",
                    door.name, one.target
                ));
            }
            if one.target == status_target() {
                if !door.query || door.at_most_once {
                    return Err(format!("{} was asked a status query it must not be asked", door.name));
                }
            } else {
                *sent.entry(key).or_insert(0) += 1;
            }
        }
        for (key, times) in sent {
            let started = most.get(key).copied().unwrap_or(0);
            if times > started {
                return Err(format!("{key} went out {times} times, with {started} starts journaled"));
            }
        }
        Ok(())
    }

    /// The effects this log asks for so far, on its newest view.
    pub fn effects(&self, actor: &str) -> Result<Vec<Fold>, String> {
        self.newest(actor)
            .map_or_else(|| Ok(vec![]), |(_, view)| fold_effects(actor, &view.commits))
    }

    /// The log as its newest view has it.
    pub fn log(&self, actor: &str) -> &[CommitRecord] {
        self.newest(actor).map_or(&[], |(_, view)| view.commits.as_slice())
    }

    pub fn holder(&self, actor: &str) -> Option<u64> {
        self.newest(actor).map(|(node, _)| node)
    }
}

impl Scenario for Ledger {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let work = self.workload.as_mut()?;
        if work.left == 0 || rng.choose(WORK_ODDS) != 0 {
            return None;
        }
        work.left -= 1;
        work.next += 1;
        let record = format!("w{}", work.next);
        let destination = WORK_DESTINATIONS[rng.choose(WORK_DESTINATIONS.len())];
        let asked = move_of(&pay(destination), &record, &format!("work-{}", work.next));
        let body = asked.to_bytes().ok()?;
        self.touched.insert(record.clone());
        Some(Request { actor: record, body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished {
                node,
                actor,
                epoch,
                body,
                ..
            } => {
                self.unread.insert((*node, actor.clone()));
                self.epochs.insert((*node, actor.clone()), *epoch);
                self.finished.extend(body.clone());
            }
            Event::Restored { node, actor, epoch, .. } => {
                self.unread.insert((*node, actor.clone()));
                self.epochs.insert((*node, actor.clone()), *epoch);
            }
            Event::NodeLost { node, .. } => {
                self.views.retain(|(on, _), _| on != node);
                self.epochs.retain(|(on, _), _| on != node);
                self.unread.retain(|(on, _)| on != node);
            }
            Event::Answered { body, reply, .. } => {
                self.replies.insert(body.clone(), Some(reply.clone()));
            }
            Event::NotAnswered { body, .. } => {
                self.replies.entry(body.clone()).or_insert(None);
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            let at = (node.id(), actor.clone());
            if !self.unread.contains(&at) {
                continue;
            }
            if let Some(commits) = self.read(node, &actor)? {
                for fold in fold_effects(&actor, &commits)? {
                    let started = self.most_started.entry(fold.asked.key).or_insert(0);
                    *started = fold.started.len().max(*started);
                }
                let epoch = self.epochs.get(&at).copied().unwrap_or(0);
                self.unread.remove(&at);
                self.views.insert(at, View { epoch, commits });
            }
        }
        Ok(())
    }

    fn across_nodes(&mut self, _: &World<'_>) -> Result<(), String> {
        if self.unread.is_empty() {
            self.every_request_heard_had_its_start()?;
        }
        Ok(())
    }
}

/// Why a script stopped: the simulator's own checks, or what it was there to see.
pub enum Stop {
    Sim(Failure),
    Said(String),
}
impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Sim(failure)
    }
}
impl From<String> for Stop {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}
pub type Going<T> = Result<T, Stop>;

/// Stops a script with this, if it does not hold.
pub fn holds(holds: bool, said: impl FnOnce() -> String) -> Going<()> {
    if holds { Ok(()) } else { Err(Stop::Said(said())) }
}

/// One seed's run: real nodes, and the outside world as its far side.
pub struct Run {
    pub sim: Sim<Payments>,
    pub ledger: Ledger,
    pub outside: Outside,
    next_key: u64,
}

impl Run {
    /// A run with no faults drawn, whose far side does only what a script says.
    pub fn scripted(seed: u64) -> Result<Self, Ending> {
        let outside = Outside::new(seed);
        outside.end_seeded_faults();
        Self::with(
            seed,
            &outside,
            Options {
                faults: vec![],
                ..Options::default()
            },
        )
    }

    /// A run under the seed's faults, with this many moves in its workload. Its far side's faults stay on.
    pub fn under_faults(seed: u64, moves: u32, steps: usize) -> Result<Self, Ending> {
        let outside = Outside::new(seed);
        let options = Options {
            steps,
            ..Options::default()
        };
        let mut run = Self::with(seed, &outside, options)?;
        run.ledger.workload = Some(Workload { left: moves, next: 0 });
        Ok(run)
    }

    fn with(seed: u64, outside: &Outside, options: Options) -> Result<Self, Ending> {
        for one in &DECLARED {
            outside.name(&host_of(one.name), vec![vec![address_of(one.name)]]);
            outside.turns(
                address_of(one.name),
                &charge_target(),
                vec![Turn::Answer(done_answer())],
            );
            outside.turns(
                address_of(one.name),
                &status_target(),
                vec![Turn::Answer(Answer::plain(404, ""))],
            );
        }
        let keyed = address_of(KEYED);
        for path in [FIRST, SECOND, THIRD, SIBLING] {
            outside.turns(keyed, &target_of(path), vec![Turn::Answer(done_answer())]);
        }
        let mut ledger = Ledger::new(outside);
        let options = Options {
            outside: Some(OutsideWork {
                world: outside.clone(),
                doors: doors(),
            }),
            ..options
        };
        match Sim::<Payments>::start(seed, options, &mut ledger) {
            Ok(sim) => Ok(Self {
                sim,
                ledger,
                outside: outside.clone(),
                next_key: 0,
            }),
            Err(failure) => Err(Ending::failed(failure.trace, failure.message)),
        }
    }

    /// This destination's stand-in does these with the requests for this target, from now on.
    pub fn script(&self, destination: &str, target: &str, turns: Vec<Turn>) {
        self.outside.turns(address_of(destination), target, turns);
    }

    pub fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    fn up_first(&self) -> u64 {
        self.up().first().copied().unwrap_or(1)
    }

    /// Time passes until this holds, a second at a time and past [`FINE_FOR_MS`] by long jumps, or stops the
    /// script with what it was waiting for.
    pub fn pass_until(
        &mut self,
        most_ms: u64,
        waiting_for: impl Fn() -> String,
        holds: impl Fn(&Self) -> bool,
    ) -> Going<()> {
        let mut left = most_ms;
        loop {
            if holds(self) {
                return Ok(());
            }
            if left == 0 {
                return Err(Stop::Said(format!("after {most_ms} ms: {}", waiting_for())));
            }
            let waited = most_ms - left;
            if waited >= FINE_FOR_MS && left >= LONG_WAIT_MS {
                left -= LONG_WAIT_MS;
                self.jump(LONG_WAIT_MS, LONG_WAIT_MS)?;
                continue;
            }
            let by = left.min(TICK_MS);
            left -= by;
            let up = self.up();
            self.sim.pass(by, &up, &mut self.ledger)?;
        }
    }

    /// Time passes, with nothing to wait for.
    pub fn pass(&mut self, ms: u64) -> Going<()> {
        let up = self.up();
        self.sim.pass(ms, &up, &mut self.ledger)?;
        Ok(())
    }

    /// A long stretch of simulated time, a jump of `by` at a time, with half a minute's work done after each.
    pub fn jump(&mut self, whole_ms: u64, by: u64) -> Going<()> {
        let mut left = whole_ms;
        while left > 0 {
            let this = left.min(by);
            left -= this;
            self.sim.apply(Step::Advance(this), &mut self.ledger)?;
            self.pass(ONE_MINUTE_MS / 2)?;
        }
        Ok(())
    }

    /// A move on its record's actor, under a key of its own, which must commit. Comes back with its position.
    pub fn ask(&mut self, action: &str, record: &str) -> Going<u64> {
        self.next_key += 1;
        let key = format!("{action}-{}", self.next_key);
        self.ask_under(action, record, &key)
    }

    /// The same, under this key.
    pub fn ask_under(&mut self, action: &str, record: &str, key: &str) -> Going<u64> {
        let asked = move_of(action, record, key);
        let body = asked.to_bytes().map_err(|why| Stop::Said(why.0))?;
        self.ledger.touched.insert(record.to_owned());
        for _ in 0..TRIES {
            self.ledger.replies.remove(&body);
            let from = self.up_first();
            self.sim.send(from, record, &body, &mut self.ledger)?;
            let wanted = body.clone();
            let said = || format!("{action} on {record} was never answered");
            self.pass_until(ANSWERED_WITHIN_MS, said, move |run| {
                run.ledger.replies.contains_key(&wanted)
            })?;
            let reply = self.ledger.replies.get(&body).cloned().flatten();
            let Some(reply) = reply else {
                continue;
            };
            return match MoveReply::from_bytes(&reply) {
                Ok(MoveReply::Applied { position }) => Ok(position),
                other => Err(Stop::Said(format!("{action} on {record} answered {other:?}"))),
            };
        }
        Err(Stop::Said(format!("{action} on {record}: no answer in {TRIES} tries")))
    }

    /// Sends a move and takes no time: what becomes of it is the script's to say.
    pub fn send_only(&mut self, action: &str, record: &str, key: &str) -> Going<Vec<u8>> {
        let body = move_of(action, record, key)
            .to_bytes()
            .map_err(|why| Stop::Said(why.0))?;
        self.ledger.touched.insert(record.to_owned());
        let from = self.ledger.holder(record).unwrap_or_else(|| self.up_first());
        self.sim.send(from, record, &body, &mut self.ledger)?;
        Ok(body)
    }

    /// A run with this body has ended its transaction on a holder.
    pub fn has_finished(&self, body: &[u8]) -> bool {
        self.ledger.finished.contains(body)
    }

    /// Every transition can move a node's outside work along, so this gives it turns with no time passing.
    pub fn give_turns(&mut self, turns: usize) -> Going<()> {
        for _ in 0..turns {
            self.sim.apply(Step::Advance(1), &mut self.ledger)?;
        }
        Ok(())
    }

    /// The node holding this actor, whose machine is gone, disk and all, and comes back blank.
    pub fn lose_holder(&mut self, actor: &str) -> Going<u64> {
        let Some(node) = self.ledger.holder(actor) else {
            return Err(Stop::Said(format!("no node holds {actor} to lose")));
        };
        self.sim.apply(Step::LoseNode(node), &mut self.ledger)?;
        self.sim.apply(Step::Boot(node), &mut self.ledger)?;
        Ok(node)
    }

    /// Every node stops and starts.
    pub fn restart_every_node(&mut self) -> Going<()> {
        let all = self.up();
        for node in &all {
            self.sim.apply(Step::Crash(*node), &mut self.ledger)?;
        }
        for node in &all {
            self.sim.apply(Step::Boot(*node), &mut self.ledger)?;
        }
        Ok(())
    }

    /// What this destination's stand-in has heard for this target.
    pub fn heard(&self, destination: &str, target: &str) -> Vec<Heard> {
        let heard = self.outside.heard().into_iter();
        heard
            .filter(|one| one.reached.ip() == address_of(destination) && one.target == target)
            .collect()
    }

    /// What this destination's stand-in has heard, whatever for, in order.
    pub fn heard_at(&self, destination: &str) -> Vec<Heard> {
        let heard = self.outside.heard().into_iter();
        heard
            .filter(|one| one.reached.ip() == address_of(destination))
            .collect()
    }

    /// Every dial made for this destination, reached or not.
    pub fn dials_to(&self, destination: &str) -> Vec<Dial> {
        let dials = self.outside.dials().into_iter();
        dials
            .filter(|one| one.address.ip() == address_of(destination))
            .collect()
    }

    /// What this log says of its effects, in the order it asks them.
    pub fn effects(&self, actor: &str) -> Going<Vec<Fold>> {
        Ok(self.ledger.effects(actor)?)
    }

    /// The first effect this log asks, or nothing yet.
    pub fn effect(&self, actor: &str) -> Option<Fold> {
        self.ledger.effects(actor).ok()?.into_iter().next()
    }

    /// Waits for this actor's first effect to reach an outcome, and comes back with what it came to.
    pub fn until_outcome(&mut self, actor: &str, most_ms: u64) -> Going<Fold> {
        let owned = actor.to_owned();
        let said = {
            let owned = owned.clone();
            move || format!("the effect {owned} asked has journaled no outcome")
        };
        self.pass_until(most_ms, said, move |run| {
            run.effect(&owned).is_some_and(|fold| fold.outcome.is_some())
        })?;
        self.effect(actor)
            .ok_or_else(|| Stop::Said(format!("{actor} asks no effect")))
    }

    /// Waits for a destination's stand-in to have heard at least this many requests.
    pub fn until_heard(&mut self, destination: &'static str, times: usize, most_ms: u64) -> Going<()> {
        let said = move || format!("{destination}'s stand-in did not hear {times} requests for a move that committed");
        self.pass_until(most_ms, said, move |run| run.heard_at(destination).len() >= times)
    }

    /// Asks this actor for a read, so a holder has it loaded, and its newest view is its log as that holder has it.
    pub fn log_read_through(&mut self, actor: &str) -> Going<()> {
        let read = ReadRequest {
            record: name("Payment"),
            id: OpaqueId::new(actor.to_owned()),
            principal: the_agent(),
        };
        let body = read.to_bytes().map_err(|why| Stop::Said(why.0))?;
        for _ in 0..TRIES {
            self.ledger.replies.remove(&body);
            let from = self.up_first();
            self.sim.send(from, actor, &body, &mut self.ledger)?;
            let wanted = body.clone();
            let said = || format!("a read of {actor} was never answered");
            self.pass_until(ANSWERED_WITHIN_MS, said, move |run| {
                run.ledger.replies.contains_key(&wanted)
            })?;
            if self.ledger.replies.get(&body).is_some_and(Option::is_some) {
                return Ok(());
            }
        }
        Err(Stop::Said(format!("no read of {actor} was answered in {TRIES} tries")))
    }

    /// Every outside call a commit's follow-ons name is an effect it stores a key for, and every effect has an
    /// outcome. What is heard is judged by the log that lasted: no call for a move that never happened, and no
    /// attempt with no start, whatever a holder's own view once held (S-WORK-07).
    fn holds_at_the_end(&self) -> Going<()> {
        let mut lasted: BTreeMap<String, usize> = BTreeMap::new();
        for actor in &self.ledger.touched {
            for commit in self.ledger.log(actor) {
                let named = commit.follow_ons.iter();
                let calls = named.filter(|one| matches!(one, Planned::OutsideCall { .. })).count();
                let stored = commit.effects_asked().len();
                holds(calls == stored, || {
                    format!(
                        "{actor} at {} asks {calls} outside calls and stores {stored} keys",
                        commit.position
                    )
                })?;
            }
            for fold in self.ledger.effects(actor)? {
                holds(fold.outcome.is_some(), || {
                    format!("{actor}'s effect {} reached no outcome", fold.asked.key)
                })?;
                lasted.insert(fold.asked.key.clone(), fold.started.len());
            }
        }
        let mut sent: BTreeMap<String, usize> = BTreeMap::new();
        for one in self.outside.heard() {
            let Some(key) = one.header(KEY_HEADER).first().map(|key| (*key).to_owned()) else {
                continue;
            };
            holds(lasted.contains_key(&key), || {
                format!("{} heard {key}, an outside call for a move no log kept", one.reached)
            })?;
            if one.target != status_target() {
                *sent.entry(key).or_insert(0) += 1;
            }
        }
        for (key, times) in sent {
            let started = lasted.get(&key).copied().unwrap_or(0);
            holds(times <= started, || {
                format!("{key} went out {times} times, with {started} starts in the log that lasted")
            })?;
        }
        Ok(())
    }

    /// The faults end, and every effect a kept commit asked for comes to its outcome, however long its retries
    /// take: never past the window they must end inside.
    fn settle(&mut self) -> Going<()> {
        self.sim.quiet(&mut self.ledger)?;
        let mut waited = 0;
        let touched: Vec<String> = self.ledger.touched.iter().cloned().collect();
        loop {
            for actor in &touched {
                self.log_read_through(actor)?;
            }
            let pending = |actor: &String| {
                let folds = self.ledger.effects(actor).unwrap_or_default();
                folds.iter().any(|fold| fold.outcome.is_none())
            };
            if !touched.iter().any(pending) {
                return self.holds_at_the_end();
            }
            if waited >= THIRTY_ONE_DAYS_MS {
                return self.holds_at_the_end();
            }
            waited += ONE_HOUR_MS;
            self.jump(ONE_HOUR_MS, ONE_HOUR_MS)?;
        }
    }

    /// What this run came to.
    pub fn finish(mut self, went: Going<()>) -> Ending {
        let went = went.and_then(|()| self.settle());
        let trace = format!("{}{}", self.sim.trace_hash(), self.outside.trace());
        match went {
            Ok(()) => Ending::passed(trace),
            Err(Stop::Sim(failure)) => Ending::failed(
                failure.trace,
                format!("transition {}: {}", failure.transition, failure.message),
            ),
            Err(Stop::Said(said)) => Ending::failed(trace, said),
        }
    }
}

/// Runs a script on a run with no faults, and then holds what every run ends on.
pub fn scripted(seed: u64, script: fn(&mut Run) -> Going<()>) -> Ending {
    let mut run = match Run::scripted(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = script(&mut run);
    run.finish(went)
}

/// A W3C trace context for this key: a request's is one of these, or none.
fn trace_of(key: &str) -> Vec<u8> {
    let digest = temper_ir::hash::sha256(key.as_bytes()).hex();
    format!("00-{}-{}-01", &digest[..32], &digest[32..48]).into_bytes()
}
