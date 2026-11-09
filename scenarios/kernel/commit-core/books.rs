//! What the scenarios that came of trying wrong code on the kernel share: a small real app that uses more of
//! what an app can declare than the orders do, the real machine serving it, and a script's way of asking it.
//!
//! An account is an actor of its own, with the entries it owns. An audit is another actor, which an account
//! reaches only by a message. A guard here is one of two, a status one of several, a rule one of four, and each
//! follow-on says more than a name, so a step or a commit that reads only the first of a list or drops what one
//! holds has something to lose. Nothing here stands in for the machine: a scenario reads what its log holds and
//! holds that to what this app says.
//!
//! This file does not change once it has landed, since a red of any scenario beside it reads it as shared. A
//! scenario that needs more builds on [`app`] in its own file.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, RefusedFor, Serving};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use super::orders::{LogRule, LogView};
use crate::Ending;

/// The hash of the bundle these actors run under.
pub const BUNDLE: &str = "bundle-of-books";
/// The position of the control actor's log these actors run under.
pub const CONTROL_POSITION: u64 = 11;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// A run under faults, after a scenario's script.
pub const STEPS_UNDER_FAULTS: usize = 3_000;
/// The one audit accounts tell.
pub const AUDIT: &str = "the-audit";
/// What a first guard on an amount says, and what its second says.
pub const POSITIVE: &str = "an amount is more than nothing";
pub const SMALL: &str = "an amount is under the most one move takes";
/// The most one move takes, which the second guard holds to.
pub const MOST_IN_ONE_MOVE: i128 = 1_000;
/// The most an account may hold, which the second rule holds to.
pub const MOST_HELD: i128 = 1_500;
/// The most one move may take from an account, which the step rule holds to.
pub const MOST_DROPPED: i128 = 700;
/// How long after the move that arms it each timer comes due, unless the account says otherwise.
pub const DUE_IN_MS: i128 = 2_000;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

pub fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

pub fn number(value: Option<&Value>) -> Option<i128> {
    let Some(Value::Int(held)) = value else {
        return None;
    };
    let magnitude = held.magnitude().iter();
    let total = magnitude.fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    Some(if held.is_negative() { -total } else { total })
}

pub fn millis(time: &Time) -> i128 {
    let magnitude = time.0.magnitude().iter();
    let total = magnitude.fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    if time.0.is_negative() { -total } else { total }
}

pub fn field(called: &str, ty: Type, initial: Option<Value>) -> Field {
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

pub fn record(called: &str, parent: Option<&str>, statuses: &[&str], fields: Vec<Field>) -> Record {
    let sum = Type::Sum(statuses.iter().map(|status| (name(status), None)).collect());
    let mut all = vec![field("status", sum, None)];
    all.extend(fields);
    Record {
        name: name(called),
        fields: all,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

pub fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

pub fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

pub fn now() -> Expr {
    Expr::Context(Context::Now)
}

pub fn input(key: &str) -> Expr {
    Expr::Input(name(key))
}

pub fn literal(value: i128) -> Expr {
    Expr::Literal(int(value))
}

pub fn binary(op: BinaryOp, first: Expr, second: Expr) -> Expr {
    Expr::Binary(op, Box::new(first), Box::new(second))
}

pub fn own(record: &str, called: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name(record),
        field: name(called),
    }
}

pub fn arm(timer: &str, input: BTreeMap<Name, Expr>) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: input.into(),
    }
}

pub fn cancel(timer: &str) -> FollowOn {
    FollowOn::CancelTimer { timer: name(timer) }
}

pub fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|status| name(status)).collect())
}

pub fn taking(keys: &[(&str, Type)]) -> InputSchema {
    InputSchema {
        keys: keys
            .iter()
            .map(|(key, ty)| InputKey {
                name: name(key),
                ty: ty.clone(),
                source: InputSource::Caller,
            })
            .collect(),
    }
}

pub fn action(called: &str, of: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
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

pub fn timer(called: &str, of: &str, after: i128, fires: &str) -> Timer {
    Timer {
        name: name(called),
        record: name(of),
        when: TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(after))),
        },
        fires: name(fires),
    }
}

/// An entry's id under its account: the id type's one constructor, of a part an input names.
fn entry_id() -> Expr {
    binary(BinaryOp::ChildId, Expr::This, input("part"))
}

/// The two guards every amount meets, in the order a step must read them all.
fn guards_on_an_amount() -> Vec<Require> {
    vec![
        Require {
            condition: binary(BinaryOp::Greater, input("amount"), literal(0)),
            sentence: Sentence(POSITIVE.into()),
        },
        Require {
            condition: binary(BinaryOp::Less, input("amount"), literal(MOST_IN_ONE_MOVE)),
            sentence: Sentence(SMALL.into()),
        },
    ]
}

fn on_an_amount(mut action: Action) -> Action {
    action.input = taking(&[("amount", Type::Int)]);
    action.guard = guards_on_an_amount();
    action
}

fn plus_amount() -> Expr {
    binary(BinaryOp::Add, own("Account", "balance"), input("amount"))
}

fn minus_amount() -> Expr {
    binary(BinaryOp::Subtract, own("Account", "balance"), input("amount"))
}

/// Every follow-on a move can leave and every part of each that can be lost: what a message goes on to, what
/// it and an intent take, and which child an intent is on.
fn tell_everything() -> Vec<FollowOn> {
    let paid = BTreeMap::from([
        (name("amount"), input("amount")),
        (name("by"), Expr::Context(Context::ActingFor)),
    ]);
    vec![
        FollowOn::Message {
            action: name("Told"),
            to: Expr::Literal(Value::Id {
                record: name("Audit"),
                id: OpaqueId::new(AUDIT.to_owned()),
            }),
            input: paid.into(),
            paths: OutcomePaths {
                applied: Some(name("Heard")),
                failed: Some(name("Unheard")),
                unknown: Some(name("Unsure")),
                refused: Some(name("Turned")),
            },
        },
        FollowOn::Intent {
            action: name("Settle"),
            on: Target::Child {
                record: name("Entry"),
                id: entry_id(),
            },
            input: BTreeMap::from([(name("amount"), input("amount"))]).into(),
        },
        arm("payday", BTreeMap::from([(name("amount"), input("amount"))])),
    ]
}

fn every_action() -> Vec<Action> {
    const LIVE: &[&str] = &["Active", "Frozen"];
    let mut post = on_an_amount(action(
        "Post",
        "Account",
        from(&["Active"]),
        vec![
            Effect::Spawn {
                record: name("Entry"),
                id: entry_id(),
                fields: BTreeMap::from([(name("status"), status("Posted")), (name("amount"), input("amount"))]).into(),
            },
            set("balance", plus_amount()),
        ],
        vec![],
    ));
    post.input = taking(&[("amount", Type::Int), ("part", Type::Text)]);
    let void = Action {
        input: taking(&[("part", Type::Text)]),
        ..action(
            "Void",
            "Account",
            from(LIVE),
            vec![Effect::Set {
                on: Target::Child {
                    record: name("Entry"),
                    id: entry_id(),
                },
                field: name("status"),
                value: status("Voided"),
            }],
            vec![],
        )
    };
    let tell = Action {
        input: taking(&[("amount", Type::Int), ("part", Type::Text)]),
        guard: guards_on_an_amount(),
        ..action("Tell", "Account", from(LIVE), vec![], tell_everything())
    };
    let settle = Action {
        input: taking(&[("amount", Type::Int)]),
        ..action("Settle", "Entry", from(&["Posted"]), vec![], vec![])
    };
    let told = Action {
        input: taking(&[("amount", Type::Int), ("by", Type::Text)]),
        ..action(
            "Told",
            "Audit",
            Sources::Absent,
            vec![set("status", status("Written"))],
            vec![],
        )
    };
    let mature = Action {
        input: taking(&[("amount", Type::Int)]),
        ..action(
            "Mature",
            "Account",
            from(LIVE),
            vec![set("balance", plus_amount())],
            vec![],
        )
    };
    let payday_of_amount = || BTreeMap::from([(name("amount"), input("amount"))]);
    let rearm = Action {
        input: taking(&[("amount", Type::Int)]),
        ..action(
            "Rearm",
            "Account",
            from(LIVE),
            vec![],
            vec![cancel("payday"), arm("payday", payday_of_amount())],
        )
    };
    let arm_and_drop = Action {
        input: taking(&[("amount", Type::Int)]),
        ..action(
            "ArmAndDrop",
            "Account",
            from(LIVE),
            vec![],
            vec![arm("payday", payday_of_amount()), cancel("payday")],
        )
    };
    vec![
        action(
            "Open",
            "Account",
            Sources::Absent,
            vec![set("status", status("Active")), set("seen", now())],
            vec![],
        ),
        action(
            "Reopen",
            "Account",
            Sources::Opening(vec![name("Frozen")]),
            vec![set("status", status("Active")), set("seen", now())],
            vec![],
        ),
        on_an_amount(action(
            "Deposit",
            "Account",
            from(LIVE),
            vec![set("balance", plus_amount())],
            vec![],
        )),
        on_an_amount(action(
            "Withdraw",
            "Account",
            from(&["Active"]),
            vec![set("balance", minus_amount())],
            vec![],
        )),
        post,
        void,
        tell,
        settle,
        told,
        mature,
        rearm,
        arm_and_drop,
        action(
            "Freeze",
            "Account",
            from(&["Active"]),
            vec![set("status", status("Frozen"))],
            vec![],
        ),
        action(
            "Close",
            "Account",
            from(LIVE),
            vec![set("status", status("Closed"))],
            vec![],
        ),
        action("Note", "Account", from(LIVE), vec![], vec![]),
        action("Heard", "Account", from(LIVE), vec![], vec![]),
        action("Unheard", "Account", from(LIVE), vec![], vec![]),
        action("Unsure", "Account", from(LIVE), vec![], vec![]),
        action("Turned", "Account", from(LIVE), vec![], vec![]),
    ]
}

/// The four rules, each with a reach of its own: the first of each record it writes, one more of the same, one
/// of the whole group's next records, and one of the records before a move and after it.
fn every_rule() -> Vec<Rule> {
    let rule = |called: &str, form| Rule {
        name: name(called),
        sentence: Sentence(format!("the sentence of {called}").into()),
        form,
        helper_facts: vec![],
        proof_steps: vec![],
        leads_to_outline: vec![],
    };
    let entries = Expr::Unary(
        UnaryOp::Size,
        Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Entry"))))),
    );
    let one_account = |account: &str| binary(BinaryOp::Get, Expr::Table(name("Account")), Expr::Bound(name(account)));
    let next_of = |account: &str| {
        binary(
            BinaryOp::Get,
            Expr::NextTable(name("Account")),
            Expr::Bound(name(account)),
        )
    };
    let drop_is_small = Expr::Bind {
        op: BindOp::ForAll,
        over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Account"))))),
        bound: name("account"),
        body: Box::new(binary(
            BinaryOp::LessOrEqual,
            binary(
                BinaryOp::Subtract,
                Expr::Field {
                    of: Box::new(one_account("account")),
                    record: name("Account"),
                    field: name("balance"),
                },
                Expr::Field {
                    of: Box::new(next_of("account")),
                    record: name("Account"),
                    field: name("balance"),
                },
            ),
            literal(MOST_DROPPED),
        )),
    };
    vec![
        rule(
            "never_overdrawn",
            RuleForm::SingleRecord {
                record: name("Account"),
                holds: binary(BinaryOp::GreaterOrEqual, own("Account", "balance"), literal(0)),
            },
        ),
        rule(
            "never_over_the_most",
            RuleForm::SingleRecord {
                record: name("Account"),
                holds: binary(BinaryOp::LessOrEqual, own("Account", "balance"), literal(MOST_HELD)),
            },
        ),
        rule(
            "few_entries",
            RuleForm::CrossRecord {
                holds: binary(BinaryOp::Less, entries, literal(MOST_ENTRIES)),
            },
        ),
        rule(
            "no_big_drop",
            RuleForm::Step {
                record: name("Account"),
                holds: drop_is_small,
            },
        ),
    ]
}

/// The most entries an account's group may hold, which the group's rule holds to.
pub const MOST_ENTRIES: i128 = 4;

/// A person and an agent may make each of these moves and read each of the app's records.
pub fn everyone_moves(actions: &[Action]) -> Policy {
    let permit = |who: CallerKind, what: What| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what,
        condition: None,
    };
    let moves = |of: &str| What::Moves {
        record: RecordRef(name(of)),
        actions: actions
            .iter()
            .filter(|action| action.record == name(of))
            .map(|action| ActionRef(action.name.clone()))
            .collect(),
    };
    let reads = |of: &str| What::Reads {
        record: RecordRef(name(of)),
        fields: ReadFields::All,
    };
    let mut statements = vec![];
    for who in [CallerKind::Person, CallerKind::AgentForPerson] {
        for of in ["Account", "Entry", "Audit"] {
            statements.push(permit(who, moves(of)));
            statements.push(permit(who, reads(of)));
        }
    }
    Policy {
        groups: vec![],
        roles: vec![],
        statements,
    }
}

/// The app.
pub fn app() -> App {
    let actions = every_action();
    App {
        records: vec![
            record(
                "Account",
                None,
                &["Active", "Frozen", "Closed"],
                vec![
                    field("seen", Type::Time, None),
                    field("balance", Type::Int, Some(int(0))),
                ],
            ),
            record(
                "Entry",
                Some("Account"),
                &["Posted", "Voided"],
                vec![field("amount", Type::Int, None)],
            ),
            record("Audit", None, &["Written"], vec![]),
        ],
        policy: everyone_moves(&actions),
        actions,
        rules: every_rule(),
        timers: vec![timer("payday", "Account", DUE_IN_MS, "Mature")],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What the accounts' actors serve: this app's table, under this bundle and control position.
#[derive(Debug)]
pub struct BooksApp;
impl MoveTable for BooksApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Books = MachineFrom<BooksApp>;

/// An agent acting for a person, as the door would verify one.
pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

/// A move of this action on this actor's record, under this key, with these keys of input.
pub fn move_of(called: &str, account: &str, key: &str, keys: Vec<(&str, Value)>) -> MoveRequest {
    MoveRequest {
        action: name(called),
        record: OpaqueId::new(account.to_owned()),
        input: keys.into_iter().map(|(key, value)| (key.to_owned(), value)).collect(),
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: trace_of(key),
        platform_positions: vec![],
    }
}

pub fn request_of(request: &MoveRequest) -> Request {
    Request {
        actor: request.record.as_str().to_owned(),
        body: request.to_bytes().expect("a request of this app has a form"),
    }
}

/// A scenario that holds a [`LogRule`] on every node's view of every log, read again on each transition that
/// ends a run or a restore there, and every row's place in its log along with it, and keeps what callers heard.
#[derive(Debug, Default)]
pub struct Eyes<R> {
    pub rule: R,
    unread: BTreeSet<(u64, String)>,
    told: BTreeMap<Vec<u8>, Result<Vec<u8>, String>>,
}

impl<R> Eyes<R> {
    pub const fn with(rule: R) -> Self {
        Self {
            rule,
            unread: BTreeSet::new(),
            told: BTreeMap::new(),
        }
    }
}

impl<R: LogRule> Eyes<R> {
    fn read(&self, node: &NodeView<'_>, actor: &str) -> Result<Option<LogView>, String> {
        let (Some(rows), Some(timers)) = (node.rows(actor, LOG_PREFIX)?, node.timers(actor)?) else {
            return Ok(None);
        };
        let mut commits: Vec<CommitRecord> = Vec::with_capacity(rows.len());
        for (at, (key, row)) in rows.iter().enumerate() {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
            let first = commits.first().map_or(commit.position, |first| first.position);
            let in_place = u64::try_from(at).is_ok_and(|at| first + at == commit.position);
            if !in_place || *key != log_key(commit.position) {
                return Err(format!(
                    "{actor} on node {}: row {at} under {} holds position {}",
                    node.id(),
                    String::from_utf8_lossy(key),
                    commit.position
                ));
            }
            commits.push(commit);
        }
        Ok(Some(LogView {
            node: node.id(),
            actor: actor.to_owned(),
            commits,
            timers,
        }))
    }
}

impl<R: LogRule> Scenario for Eyes<R> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.rule.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.rule.heard(event);
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { body, reply, .. } => {
                self.told.insert(body.clone(), Ok(reply.clone()));
            }
            Event::NotAnswered { body, error, .. } => {
                self.told.insert(body.clone(), Err(error.clone()));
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
            if let Some(view) = self.read(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
                self.rule.view(&view)?;
            }
        }
        Ok(())
    }
}

/// One run, as a scenario's script drives it, on the real machine a host makes from `M`.
#[derive(Debug)]
pub struct Script<M: MakesMachine, R> {
    pub sim: Sim<M>,
    pub eyes: Eyes<R>,
    pub seed: u64,
}

impl<M: MakesMachine, R: LogRule> Script<M, R> {
    pub fn fail<T>(&self, message: impl Into<String>) -> Result<T, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    pub fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    /// Time passes on the nodes up, with no fault drawn.
    pub fn pass(&mut self, ms: u64) -> Result<(), Failure> {
        let up = self.up();
        self.sim.pass(ms, &up, &mut self.eyes)
    }

    /// All the work there is, with no time passing and no fault drawn.
    pub fn settle(&mut self) -> Result<(), Failure> {
        self.sim.drive(&mut self.eyes, |_| true, |_| false).map(|_| ())
    }

    /// With no fault drawn: this request from this node, and what its caller heard. A script's moves go this
    /// way, so what it sets out to test is always there.
    pub fn ask(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Vec<u8>, Failure> {
        self.eyes.told.remove(body);
        self.sim.send(from, actor, body, &mut self.eyes)?;
        self.settle()?;
        if !self.eyes.told.contains_key(body) {
            self.pass(PAST_ANY_LEASE_MS)?;
        }
        match self.eyes.told.remove(body) {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(said)) => self.fail(format!("{actor} was asked from node {from} and said {said}")),
            None => self.fail(format!("{actor} was asked from node {from} and said nothing")),
        }
    }

    /// A move a script needs: it must commit, and its position comes back.
    pub fn moved(&mut self, from: u64, request: &MoveRequest) -> Result<u64, Failure> {
        let body = request.to_bytes().expect("a request of this app has a form");
        let reply = self.ask(from, request.record.as_str(), &body)?;
        match MoveReply::from_bytes(&reply) {
            Ok(MoveReply::Applied { position }) => Ok(position),
            other => self.fail(format!(
                "{} on {} should have committed, and answered {other:?}",
                request.action.as_str(),
                request.record.as_str()
            )),
        }
    }

    /// A move a script needs refused: its reason comes back, and its log is as it was.
    pub fn refused(&mut self, from: u64, request: &MoveRequest) -> Result<RefusedFor, Failure> {
        let actor = request.record.as_str();
        let before = self.log_on_if_any(from, actor);
        let body = request.to_bytes().expect("a request of this app has a form");
        let reply = self.ask(from, actor, &body)?;
        let reason = match MoveReply::from_bytes(&reply) {
            Ok(MoveReply::Refused { reason }) => reason,
            other => {
                return self.fail(format!(
                    "{} on {actor} should have been refused, and answered {other:?}",
                    request.action.as_str()
                ));
            }
        };
        let after = self.log_on_if_any(from, actor);
        let (before, after) = (before.map_or(0, |log| log.len()), after.map_or(0, |log| log.len()));
        if before != after {
            return self.fail(format!(
                "{} on {actor} was refused and took its log from {before} to {after} commits",
                request.action.as_str()
            ));
        }
        Ok(reason)
    }

    fn log_on_if_any(&self, node: u64, actor: &str) -> Option<Vec<CommitRecord>> {
        let world = self.sim.world();
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .find(|view| view.id() == node)?
            .rows(actor, LOG_PREFIX)
            .ok()??;
        rows.iter().map(|(_, row)| CommitRecord::from_row(row).ok()).collect()
    }

    /// The log of this actor as this node has it now. A script reads it when no handler is open.
    pub fn log_on(&self, node: u64, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
        match self.log_on_if_any(node, actor) {
            Some(log) => Ok(log),
            None => self.fail(format!("node {node} has no log of {actor} to read")),
        }
    }

    /// The commit at the position a move filled.
    pub fn commit_at(&self, node: u64, actor: &str, position: u64) -> Result<CommitRecord, Failure> {
        let log = self.log_on(node, actor)?;
        match log.into_iter().find(|commit| commit.position == position) {
            Some(commit) => Ok(commit),
            None => self.fail(format!("node {node}'s log of {actor} holds nothing at {position}")),
        }
    }
}

/// How a run under a scenario's faults goes, after its script: the seed's faults but for a frame arriving twice.
/// Here a request's first delivery may be refused and its second commit, and the simulator's audit then hears the
/// second run's write as what the first run's reply answered, so it fails a run for losing what no caller was told
/// (`docs/DST-FINDINGS.md`). Until that is settled, a duplicated frame is the scenario's own to ask for.
pub fn under_faults() -> Options {
    let defaults = Options::default();
    Options {
        steps: STEPS_UNDER_FAULTS,
        faults: defaults
            .faults
            .iter()
            .copied()
            .filter(|kind| *kind != FaultKind::MessageDuplicated)
            .collect(),
        ..defaults
    }
}

/// A seed's script, then the same rule under the seed's faults for the rest of the run.
pub fn script_then_faults<M: MakesMachine, R: LogRule>(
    seed: u64,
    options: Options,
    rule: R,
    script: fn(&mut Script<M, R>) -> Result<(), Failure>,
) -> Ending {
    let mut eyes = Eyes::with(rule);
    let sim = match Sim::<M>::start(seed, options, &mut eyes) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Script { sim, eyes, seed };
    let went = script(&mut run).and_then(|()| run.sim.run(&mut run.eyes));
    match went {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// A W3C trace context for this key: a request's is one of these, or none.
fn trace_of(key: &str) -> Vec<u8> {
    let digest = temper_ir::hash::sha256(key.as_bytes()).hex();
    format!("00-{}-{}-01", &digest[..32], &digest[32..48]).into_bytes()
}
