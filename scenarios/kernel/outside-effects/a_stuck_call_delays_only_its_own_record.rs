//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! At most one effect per record is in flight, and a record's next effect waits behind its first (L2-043), but
//! that slot is the record's and not its actor's: a child of an entity group shares its parent's actor and has a
//! slot of its own (S-WORK-07 and its default), so while the parent's call hangs, the child's call to the same
//! destination goes out and comes to its outcome, and the parent's second effect still waits. The seed's faults,
//! crashes, partitions and clock skew, run while the parent's call hangs, over a workload of parents and
//! children that each ask a call, with the far side's own failures on. On every transition each record has at
//! most one effect in flight and its effects go in log order, and nothing is sent but a journaled start. Once
//! every effect has its outcome, what was heard is judged by the logs that lasted.
use core::net::{IpAddr, Ipv4Addr};
use std::collections::{BTreeMap, BTreeSet};

use temper_egress::effects::KEY_HEADER;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::door::{Destination, Door, Endpoint, Reach, Scheme};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::commit::{CommitCause, CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::effects::{AskedEffect, EffectEntry, EffectOutcome};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::ReadRequest;
use temper_sim::outside::{Outside, Turn};
use temper_sim::{Event, NodeView, Options, OutsideWork, Request, Scenario, Schedule, Sim, Step, World};
use temper_step::{Planned, TransitionTable};

use super::world::{
    DEADLINE_MS, Going, REACHES_WITHIN_MS, Stop, THIRTY_ONE_DAYS_MS, done_answer, holds, name, the_agent,
};
use crate::Ending;

/// The one destination, which honours keys and declares nothing else.
const PARTNER: &str = "partner";
const PREFIX: &str = "/v1/";
/// What the stuck parent asks first, which never answers in time.
const CHARGE: &str = "charge";
/// What the stuck parent asks next, which waits behind it.
const AGAIN: &str = "again";
/// What a workload's parent asks, which answers.
const QUICK: &str = "quick";
/// What a child asks.
const BOOK: &str = "book";
/// A child's own part of its id.
const SHIP: &str = "ship";
/// The parent whose call hangs.
const STUCK: &str = "o1";
const STATUSES: &[&str] = &["Open", "Done", "Failed", "Unknown", "Refused"];
const ORDER: &str = "Order";
const SHIPMENT: &str = "Shipment";
/// A hang no attempt waits out, so every attempt of the stuck call ends at its deadline.
const HANGS_MS: u64 = 2 * THIRTY_ONE_DAYS_MS;
const MOVES: u32 = 16;
const STEPS: usize = 3_000;
const TRIES: usize = 4;
const ANSWERED_WITHIN_MS: u64 = 60_000;
const TICK_MS: u64 = 1_000;
const ONE_HOUR_MS: u64 = 3_600_000;
const HALF_A_MINUTE_MS: u64 = 30_000;

fn partner_address() -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(93, 184, 216, 60))
}

fn partner_host() -> String {
    format!("{PARTNER}.declared.example")
}

fn target_of(path: &str) -> String {
    format!("{PREFIX}{path}")
}

/// A parent's shipment, by the id the step's `ChildId` gives it, the id type's one constructor, so a caller names it
/// as the move that made it did.
fn child_of(parent: &str) -> OpaqueId {
    OpaqueId::new(parent.to_owned())
        .child(SHIP)
        .expect("a parent's id and a part make a child's id")
}

fn doors() -> Vec<Door> {
    vec![Door::Destination(Destination {
        name: name(PARTNER),
        deadline: Milliseconds(DEADLINE_MS),
        honours_keys: true,
        may_carry_personal_data: false,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: false,
        reach: Reach::Endpoint(Endpoint {
            scheme: Scheme::Http,
            host: partner_host().into(),
            port: 80,
            path_prefix: PREFIX.into(),
            streamed: None,
        }),
    })]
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

fn record(called: &str, parent: Option<&str>) -> Record {
    let statuses = STATUSES.iter().map(|one| (name(one), None)).collect();
    let blank = || Some(Value::Text(String::new().into()));
    Record {
        name: name(called),
        fields: vec![
            field("status", Type::Sum(statuses), None),
            field("receipt", Type::Text, blank()),
            field("cause", Type::Text, blank()),
        ],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

/// The moves each outcome of a call of this record type feeds, by the type's word for them.
fn outcome_names(word: &str) -> [String; 4] {
    ["done", "failed", "unknown", "refused"].map(|end| format!("{word}_{end}"))
}

fn path_of(actor: &str, record: &OpaqueId, outcome: EffectOutcome) -> String {
    let [done, failed, unknown, refused] = outcome_names(word_of(actor, record));
    match outcome {
        EffectOutcome::Answered => done,
        EffectOutcome::Failed => failed,
        EffectOutcome::Unknown => unknown,
        EffectOutcome::Refused => refused,
    }
}

/// A record's type word in this actor: its shipment's, or the order's.
fn word_of(actor: &str, record: &OpaqueId) -> &'static str {
    if record.as_str() == child_of(actor).as_str() {
        "booking"
    } else {
        "charge"
    }
}

fn call(path: &str, word: &str) -> FollowOn {
    let [done, failed, unknown, refused] = outcome_names(word);
    let text = |value: &str| Value::Text(value.into());
    FollowOn::OutsideCall {
        destination: name(PARTNER),
        request: Expr::Literal(Value::Record(
            BTreeMap::from([
                (name("method"), text("POST")),
                (name("path"), text(path)),
                (name("body"), text("{}")),
            ])
            .into(),
        )),
        paths: OutcomePaths {
            applied: Some(name(&done)),
            failed: Some(name(&failed)),
            unknown: Some(name(&unknown)),
            refused: Some(name(&refused)),
        },
    }
}

fn taking(keys: &[(&str, Type)]) -> InputSchema {
    let each = keys.iter().map(|(key, ty)| InputKey {
        name: name(key),
        ty: ty.clone(),
        source: InputSource::Caller,
    });
    InputSchema { keys: each.collect() }
}

fn action(called: &str, on: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(on),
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

fn outcome_moves(on: &str, word: &str) -> Vec<Action> {
    let [done, failed, unknown, refused] = outcome_names(word);
    let mut done = action(
        &done,
        on,
        any_status(),
        vec![
            set("status", status("Done")),
            set("receipt", Expr::Input(name("receipt"))),
        ],
        vec![],
    );
    done.input = taking(&[("receipt", Type::Text)]);
    let mut refused = action(
        &refused,
        on,
        any_status(),
        vec![
            set("status", status("Refused")),
            set("cause", Expr::Input(name("cause"))),
        ],
        vec![],
    );
    refused.input = taking(&[("cause", Type::Text), ("hop", Type::Int)]);
    let failed = action(&failed, on, any_status(), vec![set("status", status("Failed"))], vec![]);
    let unknown = action(
        &unknown,
        on,
        any_status(),
        vec![set("status", status("Unknown"))],
        vec![],
    );
    vec![done, refused, failed, unknown]
}

/// An order that opens and asks this of the partner.
fn opening(called: &str, path: &str) -> Action {
    action(
        called,
        ORDER,
        Sources::Absent,
        vec![set("status", status("Open"))],
        vec![call(path, "charge")],
    )
}

/// An order's move that makes its shipment, a child in its own actor.
fn shipping() -> Action {
    let shipment = Effect::Spawn {
        record: name(SHIPMENT),
        id: Expr::Binary(
            BinaryOp::ChildId,
            Box::new(Expr::This),
            Box::new(Expr::Literal(Value::Text(SHIP.into()))),
        ),
        fields: [(name("status"), status("Open"))].into(),
    };
    action("ship", ORDER, any_status(), vec![shipment], vec![])
}

fn moves() -> Vec<Action> {
    let mut all = outcome_moves(ORDER, "charge");
    all.extend(outcome_moves(SHIPMENT, "booking"));
    all.push(opening("open", CHARGE));
    all.push(opening("open_quick", QUICK));
    all.push(shipping());
    all.push(action(
        "again",
        ORDER,
        any_status(),
        vec![],
        vec![call(AGAIN, "charge")],
    ));
    all.push(action(
        "book",
        SHIPMENT,
        any_status(),
        vec![],
        vec![call(BOOK, "booking")],
    ));
    all
}

fn everyone_moves(actions: &[Action]) -> Policy {
    let mut statements = vec![];
    for on in [ORDER, SHIPMENT] {
        for who in [CallerKind::Person, CallerKind::AgentForPerson, CallerKind::App] {
            let mine = actions.iter().filter(|one| one.record.as_str() == on);
            statements.push(Statement {
                decision: Decision::Permit,
                who: Who::Caller(who),
                what: What::Moves {
                    record: RecordRef(name(on)),
                    actions: mine.map(|one| ActionRef(one.name.clone())).collect(),
                },
                condition: None,
            });
        }
    }
    Policy {
        groups: vec![],
        roles: vec![],
        statements,
    }
}

fn app() -> App {
    let actions = moves();
    App {
        records: vec![record(ORDER, None), record(SHIPMENT, Some(ORDER))],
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
pub struct OrdersApp;
impl MoveTable for OrdersApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-orders".to_owned(),
            control_position: 1,
        }
    }
}

type Orders = MachineFrom<OrdersApp>;

/// The record type of this app's one action of this name, which a move of it names.
fn set_of(app: &App, action: &str) -> Name {
    app.actions
        .iter()
        .find(|one| one.name == name(action))
        .map(|one| one.record.clone())
        .expect("a move here is of this app's action")
}

fn move_of(called: &str, record: OpaqueId, key: &str) -> MoveRequest {
    MoveRequest {
        set: set_of(&app(), called),
        action: name(called),
        record,
        input: vec![],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
        platform_positions: vec![],
    }
}

/// What one log says of one effect, in the order its log asks them.
#[derive(Clone, Debug)]
struct Fold {
    asked: AskedEffect,
    started: usize,
    ended: usize,
    outcome: Option<EffectOutcome>,
}

/// One log's effects, with the rules that hold of any prefix of it: an effect waits for every effect of its own
/// record asked before it, so one is in flight per record, in log order; a record's attempts count up, each
/// ending before the next; none begins once its outcome is journaled; and an outcome commits with the declared
/// move it feeds, on the record that asked it (S-WORK-07).
fn fold_effects(actor: &str, log: &[CommitRecord]) -> Result<Vec<Fold>, String> {
    let mut folds: Vec<Fold> = vec![];
    for commit in log {
        let at = commit.position;
        for asked in commit.effects_asked() {
            if folds.iter().any(|fold| fold.asked.key == asked.key) {
                return Err(format!("{actor} at {at} asks a second effect under {}", asked.key));
            }
            folds.push(Fold {
                asked,
                started: 0,
                ended: 0,
                outcome: None,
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
    let record = folds[place].asked.record.clone();
    let mut ahead = folds[..place].iter().filter(|before| before.asked.record == record);
    if !ahead.all(|before| before.outcome.is_some()) {
        return Err(format!(
            "{actor} at {at} journals {entry:?} while an effect {} asked before it has no outcome, so two are in flight on one record",
            record.as_str()
        ));
    }
    let fold = &mut folds[place];
    let said = |why: &str| Err(format!("{actor} at {at} journals {entry:?}: {why}"));
    match entry {
        EffectEntry::Started { attempt, .. } => {
            if fold.outcome.is_some() {
                return said("its outcome is already journaled, so no attempt begins");
            }
            let next = fold.started + 1;
            if fold.started > fold.ended || usize::try_from(*attempt).ok() != Some(next) {
                return said("attempts count up, each ending before the next");
            }
            fold.started = next;
        }
        EffectEntry::Ended { .. } => {
            if fold.started == fold.ended {
                return said("an attempt ends once, after it starts");
            }
            fold.ended += 1;
        }
        EffectEntry::Queried { .. } => return said("its destination has no status query to ask"),
        EffectEntry::Outcome { outcome, .. } => {
            if fold.outcome.is_some() {
                return said("an effect has one outcome");
            }
            let path = path_of(actor, &fold.asked.record, *outcome);
            if commit.cause != CommitCause::Move(Cause::EffectAnswer) || commit.action.as_str() != path {
                return said(&format!(
                    "it commits as {} under {:?}, and not {path}, the declared move it feeds",
                    commit.action.as_str(),
                    commit.cause
                ));
            }
            let moved = commit.written.iter().map(|one| one.id.as_str()).collect::<Vec<_>>();
            if moved != [fold.asked.record.as_str()] {
                return said(&format!("its move writes {moved:?}, and not the record that asked it"));
            }
            fold.outcome = Some(*outcome);
        }
    }
    Ok(())
}

/// One node's view of one log.
struct View {
    epoch: u64,
    commits: Vec<CommitRecord>,
}

/// The rules that run on every transition, and the workload of parents and children.
struct Ledger {
    outside: Outside,
    unread: BTreeSet<(u64, String)>,
    epochs: BTreeMap<(u64, String), u64>,
    views: BTreeMap<(u64, String), View>,
    replies: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    touched: BTreeSet<String>,
    /// The most attempts any view of any log has started of each key, a lost tail's included.
    most_started: BTreeMap<String, usize>,
    left: u32,
    next: u32,
}

impl Ledger {
    fn read(node: &NodeView<'_>, actor: &str) -> Result<Option<Vec<CommitRecord>>, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(None);
        };
        let each = rows.iter().map(|(_, row)| {
            CommitRecord::from_row(row).map_err(|why| format!("a row of {actor}'s log does not read: {why:?}"))
        });
        each.collect::<Result<Vec<_>, _>>().map(Some)
    }

    fn newest(&self, actor: &str) -> Option<(u64, &View)> {
        let each = self.views.iter().filter(|((_, of), _)| of == actor);
        let view = each.max_by_key(|((node, _), view)| (view.epoch, *node));
        view.map(|((node, _), view)| (*node, view))
    }

    fn log(&self, actor: &str) -> &[CommitRecord] {
        self.newest(actor).map_or(&[], |(_, view)| view.commits.as_slice())
    }

    fn effects(&self, actor: &str) -> Result<Vec<Fold>, String> {
        fold_effects(actor, self.log(actor))
    }

    /// Every request heard carries one key some log asked, and no key went out more times than any view journaled
    /// its starts: only the holder that journaled a start sends it, once (S-WORK-07).
    fn every_request_heard_had_its_start(&self) -> Result<(), String> {
        let mut sent: BTreeMap<String, usize> = BTreeMap::new();
        for one in self.outside.heard() {
            let keys = one.header(KEY_HEADER);
            let [key] = keys.as_slice() else {
                return Err(format!("{PARTNER} heard {} keys on {}", keys.len(), one.target));
            };
            if !self.most_started.contains_key(*key) {
                return Err(format!("{PARTNER} heard {} under {key}, which no log asks", one.target));
            }
            *sent.entry((*key).to_owned()).or_insert(0) += 1;
        }
        for (key, times) in sent {
            let started = self.most_started.get(&key).copied().unwrap_or(0);
            if times > started {
                return Err(format!("{key} went out {times} times, with {started} starts journaled"));
            }
        }
        Ok(())
    }
}

impl Scenario for Ledger {
    /// A new order, the last one's shipment, or the booking of that shipment.
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.left == 0 || rng.choose(4) != 0 {
            return None;
        }
        self.left -= 1;
        let which = if self.next == 0 { 0 } else { rng.choose(3) };
        if which == 0 {
            self.next += 1;
        }
        let actor = format!("w{}", self.next);
        let (called, record) = match which {
            0 => ("open_quick", OpaqueId::new(actor.clone())),
            1 => ("ship", OpaqueId::new(actor.clone())),
            _ => ("book", child_of(&actor)),
        };
        let key = format!("work-{}-{}", self.left, called);
        let body = move_of(called, record, &key).to_bytes().ok()?;
        self.touched.insert(actor.clone());
        Some(Request { actor, body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, epoch, .. } | Event::Restored { node, actor, epoch, .. } => {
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
            if let Some(commits) = Self::read(node, &actor)? {
                for fold in fold_effects(&actor, &commits)? {
                    let started = self.most_started.entry(fold.asked.key).or_insert(0);
                    *started = fold.started.max(*started);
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

struct Run {
    sim: Sim<Orders>,
    ledger: Ledger,
    outside: Outside,
    next_key: u64,
}

impl Run {
    fn start(seed: u64) -> Result<Self, Ending> {
        let outside = Outside::new(seed);
        outside.name(&partner_host(), vec![vec![partner_address()]]);
        for path in [QUICK, AGAIN, BOOK] {
            outside.turns(partner_address(), &target_of(path), vec![Turn::Answer(done_answer())]);
        }
        outside.turns(
            partner_address(),
            &target_of(CHARGE),
            vec![Turn::AnswerAfter(HANGS_MS, done_answer())],
        );
        let mut ledger = Ledger {
            outside: outside.clone(),
            unread: BTreeSet::new(),
            epochs: BTreeMap::new(),
            views: BTreeMap::new(),
            replies: BTreeMap::new(),
            touched: BTreeSet::new(),
            most_started: BTreeMap::new(),
            left: MOVES,
            next: 0,
        };
        let options = Options {
            steps: STEPS,
            seam: true,
            outside: Some(OutsideWork {
                world: outside.clone(),
                doors: doors(),
            }),
            ..Options::default()
        };
        match Sim::<Orders>::start(seed, options, &mut ledger) {
            Ok(sim) => Ok(Self {
                sim,
                ledger,
                outside,
                next_key: 0,
            }),
            Err(failure) => Err(Ending::failed(failure.trace, failure.message)),
        }
    }

    fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    fn pass_until(&mut self, most_ms: u64, waiting_for: &str, holds: impl Fn(&Self) -> bool) -> Going<()> {
        let mut left = most_ms;
        while !holds(self) {
            if left == 0 {
                return Err(Stop::Said(format!("after {most_ms} ms: {waiting_for}")));
            }
            let by = left.min(TICK_MS);
            left -= by;
            let up = self.up();
            self.sim.pass(by, &up, &mut self.ledger)?;
        }
        Ok(())
    }

    /// Sends this body to this actor until it is answered, and comes back with the reply.
    fn answered(&mut self, actor: &str, body: &[u8]) -> Going<Vec<u8>> {
        for _ in 0..TRIES {
            self.ledger.replies.remove(body);
            let from = self.up().first().copied().unwrap_or(1);
            self.sim.send(from, actor, body, &mut self.ledger)?;
            let wanted = body.to_vec();
            self.pass_until(ANSWERED_WITHIN_MS, &format!("{actor} never answered"), move |run| {
                run.ledger.replies.contains_key(&wanted)
            })?;
            if let Some(reply) = self.ledger.replies.get(body).cloned().flatten() {
                return Ok(reply);
            }
        }
        Err(Stop::Said(format!("{actor}: no answer in {TRIES} tries")))
    }

    /// A move on this record of this actor, which must commit.
    fn ask(&mut self, called: &str, actor: &str, record: OpaqueId) -> Going<()> {
        self.next_key += 1;
        let key = format!("{called}-{}", self.next_key);
        let shown = record.as_str().to_owned();
        let body = move_of(called, record, &key)
            .to_bytes()
            .map_err(|why| Stop::Said(why.0))?;
        self.ledger.touched.insert(actor.to_owned());
        match MoveReply::from_bytes(&self.answered(actor, &body)?) {
            Ok(MoveReply::Applied { .. }) => Ok(()),
            other => Err(Stop::Said(format!("{called} on {shown} answered {other:?}"))),
        }
    }

    /// A read of this actor, so a holder has it loaded and its newest view is its log as that holder has it.
    fn read_through(&mut self, actor: &str) -> Going<()> {
        let read = ReadRequest {
            record: name(ORDER),
            id: OpaqueId::new(actor.to_owned()),
            principal: the_agent(),
        };
        let body = read.to_bytes().map_err(|why| Stop::Said(why.0))?;
        self.answered(actor, &body).map(|_| ())
    }

    /// The stuck parent's effects, and its child's.
    fn of_the_stuck(&self) -> Going<(Vec<Fold>, Vec<Fold>)> {
        let folds = self.ledger.effects(STUCK)?;
        let child = child_of(STUCK);
        Ok(folds
            .into_iter()
            .partition(|fold| fold.asked.record.as_str() != child.as_str()))
    }

    fn heard_at(&self, path: &str) -> usize {
        let target = target_of(path);
        self.outside.heard().iter().filter(|one| one.target == target).count()
    }

    /// Time jumps an hour at a time until every effect any kept log asked has its outcome, never past the window
    /// they end inside, and then every call heard is judged by the logs that lasted.
    fn settle(&mut self) -> Going<()> {
        let touched: Vec<String> = self.ledger.touched.iter().cloned().collect();
        let mut waited = 0;
        loop {
            for actor in &touched {
                self.read_through(actor)?;
            }
            let pending = |actor: &String| {
                let folds = self.ledger.effects(actor).unwrap_or_default();
                folds.iter().any(|fold| fold.outcome.is_none())
            };
            if !touched.iter().any(pending) || waited >= THIRTY_ONE_DAYS_MS {
                break;
            }
            waited += ONE_HOUR_MS;
            self.sim.apply(Step::Advance(ONE_HOUR_MS), &mut self.ledger)?;
            let up = self.up();
            self.sim.pass(HALF_A_MINUTE_MS, &up, &mut self.ledger)?;
        }
        let mut lasted: BTreeMap<String, usize> = BTreeMap::new();
        for actor in &touched {
            for commit in self.ledger.log(actor) {
                let calls = commit.follow_ons.iter();
                let calls = calls.filter(|one| matches!(one, Planned::OutsideCall { .. })).count();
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
                    format!(
                        "{actor}'s effect {} for {} reached no outcome",
                        fold.asked.key,
                        fold.asked.record.as_str()
                    )
                })?;
                lasted.insert(fold.asked.key.clone(), fold.started);
            }
        }
        let mut sent: BTreeMap<String, usize> = BTreeMap::new();
        for one in self.outside.heard() {
            let Some(key) = one.header(KEY_HEADER).first().map(|key| (*key).to_owned()) else {
                continue;
            };
            holds(lasted.contains_key(&key), || {
                format!("{PARTNER} heard {key}, an outside call for a move no log kept")
            })?;
            *sent.entry(key).or_insert(0) += 1;
        }
        for (key, times) in sent {
            let started = lasted.get(&key).copied().unwrap_or(0);
            holds(times <= started, || {
                format!("{key} went out {times} times, with {started} starts in the log that lasted")
            })?;
        }
        Ok(())
    }
}

fn script(run: &mut Run) -> Going<()> {
    let stuck = || OpaqueId::new(STUCK.to_owned());
    run.ask("open", STUCK, stuck())?;
    run.ask("ship", STUCK, stuck())?;
    run.ask("again", STUCK, stuck())?;
    run.pass_until(REACHES_WITHIN_MS, "the parent's first call never went out", |run| {
        run.heard_at(CHARGE) > 0
    })?;
    run.sim.run(&mut run.ledger)?;
    run.sim.quiet(&mut run.ledger)?;
    run.outside.end_seeded_faults();
    run.read_through(STUCK)?;
    let (parent, _) = run.of_the_stuck()?;
    holds(
        parent.len() == 2 && parent.iter().all(|fold| fold.outcome.is_none()),
        || format!("the stuck parent's two effects had to be waiting still, and came to {parent:?}"),
    )?;

    run.ask("book", STUCK, child_of(STUCK))?;
    run.pass_until(
        REACHES_WITHIN_MS,
        "the child's call came to no outcome while its parent's call to the same destination hung",
        |run| {
            run.of_the_stuck()
                .is_ok_and(|(_, child)| child.first().is_some_and(|fold| fold.outcome.is_some()))
        },
    )?;
    let (parent, child) = run.of_the_stuck()?;
    holds(
        child
            .first()
            .is_some_and(|fold| fold.outcome == Some(EffectOutcome::Answered)),
        || format!("the child's call came to {child:?}"),
    )?;
    holds(parent.iter().all(|fold| fold.outcome.is_none()), || {
        format!("the stuck parent's effects had to be waiting still, and came to {parent:?}")
    })?;
    holds(parent.get(1).is_some_and(|fold| fold.started == 0), || {
        format!("the parent's second effect began while its first was in flight: {parent:?}")
    })?;
    holds(run.heard_at(AGAIN) == 0, || {
        "the parent's second call went out while its first was in flight".to_owned()
    })
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = script(&mut run).and_then(|()| run.settle());
    let trace = format!("{}{}", run.sim.trace_hash(), run.outside.trace());
    match went {
        Ok(()) => Ending::passed(trace),
        Err(Stop::Sim(failure)) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        Err(Stop::Said(said)) => Ending::failed(trace, said),
    }
}
