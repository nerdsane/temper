//! What the scenarios of policy-first share: a real app under its real door, made the way a node makes a machine, its
//! callers, and what every answer here is held to on every transition.
//!
//! Sesh, decision 99: policy decides first, so a refused caller hears only what the policy says. So every ask of a
//! caller with no permit is answered in one set of bytes, whatever the record it names has come to: there or not, in any
//! status, whether a guard would pass or a forbid would hold, however far its log has come. [`Ear`] holds that on
//! every transition. A case is an actor of its own, and a caller asks of one case all along its life, so the bytes can
//! be compared whole.
//!
//! Bob is staff and may make every move and read every field. Carol holds nothing, and her agent and an anonymous
//! caller hold less. Anyone may make `Mine` and read a case they own, a person may `FileLarge` what would come out
//! large, and two forbids read the case: `Hold` of a large one by a person, and an agent's read of a large one.

use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::asked::AskedMove;
use temper_kernel::commit::{Conditional, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::history::HistoryRequest;
use temper_kernel::outcome::{ReadRequest, WriteOutcome};
use temper_kernel::policy::{Authority, HeldGrant, PolicyDoor};
use temper_kernel::refusal::{LetThrough, TypedRefusal};
use temper_policy::CedarDoor;
use temper_sim::{Event, Failure, FaultKind, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

pub const CASE: &str = "Case";
pub const STAFF: &str = "staff";
pub const GUARD_SENTENCE: &str = "a case with money on it stays open";
pub const FILE_SENTENCE: &str = "a case is filed with no debt on it";
pub const RULE: &str = "never_below_zero";
pub const RULE_SENTENCE: &str = "a case's amount is never below zero";
/// Past this, anyone may file it.
pub const LARGE: i128 = 10;
/// Past this, a person may not hold it, and an agent may not read it.
pub const BIG: i128 = 100;
pub const BOB: &str = "bob";
pub const CAROL: &str = "carol";
pub const DAVE: &str = "dave";
pub const AGENT: &str = "agent-of-carol";
pub const NOBODY: &str = "nobody";
/// The one node a script runs.
pub const NODE: u64 = 1;
/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How long a run goes on under the seed's faults.
const STEPS_UNDER_FAULTS: usize = 1_500;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

pub fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

pub fn int(number: i128) -> Value {
    Value::Int(Int::from_i128(number))
}

pub fn n(number: i128) -> Vec<(&'static str, Value)> {
    vec![("n", int(number))]
}

pub fn amount(number: i128) -> Vec<(&'static str, Value)> {
    vec![("amount", int(number))]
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

fn to_status(variant: &str) -> Effect {
    set("status", status(variant))
}

fn own(called: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name(CASE),
        field: name(called),
    }
}

fn input(called: &str) -> Expr {
    Expr::Input(name(called))
}

fn number(value: i128) -> Expr {
    Expr::Literal(int(value))
}

fn compare(op: BinaryOp, one: Expr, other: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(other))
}

fn their_person() -> Expr {
    Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)))
}

fn key(called: &str, ty: Type) -> InputKey {
    InputKey {
        name: name(called),
        ty,
        source: InputSource::Caller,
    }
}

fn action(called: &str, sources: Sources, keys: Vec<InputKey>, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(CASE),
        sources,
        input: InputSchema { keys },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|one| name(one)).collect())
}

fn moves(decision: Decision, who: Who, actions: &[&str], condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what: What::Moves {
            record: RecordRef(name(CASE)),
            actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
        },
        condition,
    }
}

fn reads(decision: Decision, who: Who, condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what: What::Reads {
            record: RecordRef(name(CASE)),
            fields: ReadFields::All,
        },
        condition,
    }
}

const EVERY_MOVE: [&str; 13] = [
    "File",
    "FileLarge",
    "Settle",
    "Charge",
    "Hold",
    "Release",
    "Close",
    "Reopen",
    "Take",
    "Log",
    "Mine",
    "Purge",
    "Burn",
];

pub fn staff() -> Who {
    Who::Group(GroupRef(name(STAFF)))
}

pub fn the_owner_is_them() -> Expr {
    compare(BinaryOp::Equal, own("owner"), their_person())
}

fn past(line: i128) -> Expr {
    compare(BinaryOp::Greater, own("amount"), number(line))
}

/// The statements of this app. A permit that reads the case stands beside each forbid that does. A forbid of `File` reads
/// what it would make.
fn statements() -> Vec<Statement> {
    use CallerKind::{AgentForPerson, Person};
    use Decision::{Forbid, Permit};
    vec![
        moves(Permit, staff(), &EVERY_MOVE, None),
        moves(Permit, Who::Caller(Person), &["FileLarge"], Some(past(LARGE))),
        moves(Permit, Who::Caller(Person), &["Mine"], Some(the_owner_is_them())),
        moves(Forbid, Who::Caller(Person), &["Hold"], Some(past(BIG))),
        moves(Forbid, Who::Caller(Person), &["File"], Some(past(BIG))),
        moves(Forbid, Who::Caller(Person), &["Purge"], None),
        reads(Permit, staff(), None),
        reads(Permit, Who::Caller(Person), Some(the_owner_is_them())),
        reads(Forbid, Who::Caller(AgentForPerson), Some(past(BIG))),
    ]
}

fn app_under(statements: Vec<Statement>) -> App {
    let statuses = Type::Sum(["Open", "Held", "Closed"].iter().map(|one| (name(one), None)).collect());
    let number_key = || vec![key("n", Type::Int)];
    let amount_key = || vec![key("amount", Type::Int)];
    let filed = || {
        vec![
            to_status("Open"),
            set("amount", input("amount")),
            set("owner", their_person()),
        ]
    };
    let mut file = action("File", Sources::Absent, amount_key(), filed());
    file.guard = vec![Require {
        condition: compare(BinaryOp::GreaterOrEqual, input("amount"), number(0)),
        sentence: Sentence(FILE_SENTENCE.into()),
    }];
    let mut close = action("Close", from(&["Open", "Held"]), vec![], vec![to_status("Closed")]);
    close.guard = vec![Require {
        condition: compare(BinaryOp::Equal, own("amount"), number(0)),
        sentence: Sentence(GUARD_SENTENCE.into()),
    }];
    let any = || from(&["Open", "Held", "Closed"]);
    let actions = vec![
        file,
        action("FileLarge", Sources::Absent, amount_key(), filed()),
        action("Settle", from(&["Open"]), vec![], vec![set("amount", number(0))]),
        action("Charge", from(&["Open"]), number_key(), vec![set("amount", input("n"))]),
        action("Hold", from(&["Open"]), vec![], vec![to_status("Held")]),
        action("Release", from(&["Held"]), vec![], vec![to_status("Open")]),
        close,
        action("Reopen", from(&["Closed"]), vec![], vec![to_status("Open")]),
        action("Take", any(), vec![], vec![set("owner", their_person())]),
        action("Log", any(), number_key(), vec![]),
        action("Mine", from(&["Open"]), number_key(), vec![]),
        action("Purge", any(), vec![], vec![]),
        action("Burn", any(), vec![], vec![]),
        action("Nobody", from(&["Open"]), vec![], vec![]),
    ];
    App {
        records: vec![Record {
            name: name(CASE),
            fields: vec![
                field("status", statuses),
                field("amount", Type::Int),
                field("owner", Type::User),
            ],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        actions,
        rules: vec![Rule {
            name: name(RULE),
            sentence: Sentence(RULE_SENTENCE.into()),
            form: RuleForm::SingleRecord {
                record: name(CASE),
                holds: compare(BinaryOp::GreaterOrEqual, own("amount"), number(0)),
            },
            helper_facts: vec![],
            proof_steps: vec![],
            leads_to_outline: vec![],
        }],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name(STAFF)],
            roles: vec![],
            statements,
        },
        limits: vec![],
    }
}

pub fn app() -> App {
    app_under(statements())
}

/// The same moves and reads as a node serves them, which holds no grant yet: any person may do all of them, and no one
/// else may do anything.
pub fn app_of_persons() -> App {
    let person = || Who::Caller(CallerKind::Person);
    app_under(vec![
        moves(Decision::Permit, person(), &EVERY_MOVE, None),
        reads(Decision::Permit, person(), None),
    ])
}

/// Bob is in the staff group. No grant names anyone else.
fn grants() -> Authority {
    Authority::of(vec![HeldGrant {
        holder: id(BOB),
        gives: Grantable::Group(GroupRef(name(STAFF))),
    }])
}

pub fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

pub fn carols_agent() -> Principal {
    Principal::verified_agent(id(AGENT), id(CAROL), None)
}

pub fn anonymous() -> Principal {
    Principal::verified(CallerKind::Anonymous, id(NOBODY), None)
}

pub fn strangers() -> [Principal; 3] {
    [person(CAROL), carols_agent(), anonymous()]
}

pub fn served() -> Serving {
    Serving {
        bundle: "bundle-of-cases".to_owned(),
        control_position: 1,
    }
}

/// This app, as a node makes its machine, by the table that says its door.
#[derive(Debug)]
pub struct Served;
impl MoveTable for Served {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        served()
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        Some((Box::new(CedarDoor::new(&app(), POLICY_WORK.value())), grants()))
    }
}

pub type Desk = MachineFrom<Served>;

/// One way a caller can ask about a move.
#[derive(Clone, Debug)]
pub enum Asking {
    /// As a write, under a key of its own.
    Fresh,
    /// As a write, under this key.
    Under(String),
    /// As a write, with an If-Match that is long past.
    Stale,
    /// As a write, with no key.
    Keyless,
    /// Whether its own check allows it.
    Asked,
    /// Whether this key repeats a commit.
    RepeatOf(String),
}

/// The ask this body is, if it is one of a caller who holds no permit: what must be answered in one set of bytes. What
/// holds a permit on what it asks isn't one: a person's `FileLarge` of what would come out large, and anything on a
/// case Carol made, named `own-`.
fn a_strangers_ask(body: &[u8]) -> Option<String> {
    let a_stranger = |who: &Principal| matches!(who.id().as_str(), CAROL | AGENT | NOBODY | DAVE);
    let a_move = |kind: &str, asked: &MoveRequest| {
        let large = asked.action == name("FileLarge")
            && asked.principal.kind() == CallerKind::Person
            && asked
                .input
                .iter()
                .any(|(_, value)| matches!(value, Value::Int(given) if *given > Int::from_i128(LARGE)));
        (a_stranger(&asked.principal) && !large && !asked.record.as_str().starts_with("own-")).then(|| {
            format!(
                "{kind} {} {} {:?} on {}",
                asked.principal.id().as_str(),
                asked.action.as_str(),
                asked.input,
                asked.record.as_str()
            )
        })
    };
    let of_a_read = |kind: &str, who: &Principal, record: &OpaqueId| {
        (a_stranger(who) && !record.as_str().starts_with("own-"))
            .then(|| format!("{kind} {} of {}", who.id().as_str(), record.as_str()))
    };
    match body.first() {
        Some(b'm') => {
            let asked = MoveRequest::from_bytes(body).ok()?;
            a_move(if asked.key.is_empty() { "keyless" } else { "write" }, &asked)
        }
        // A stale If-Match says nothing to one who may not make the move, so it is the same write.
        Some(b'c') => a_move("write", &Conditional::from_bytes(body).ok()?.request),
        Some(b'a') => {
            let asked = AskedMove::from_bytes(body).ok()?;
            a_move(if asked.repeat_only { "repeat?" } else { "asked" }, &asked.request)
        }
        Some(b'r') => {
            let asked = ReadRequest::from_bytes(body).ok()?;
            of_a_read("read", &asked.principal, &asked.id)
        }
        Some(b'h') => {
            let asked = HistoryRequest::from_bytes(body).ok()?;
            of_a_read("history", &asked.principal, &asked.id)
        }
        _ => None,
    }
}

/// What a caller hears of this answer: of a move, its outcome and what it reads of a refusal, and of anything else, the
/// bytes it is told.
fn what_a_caller_hears(event: &Event, body: &[u8], reply: &[u8]) -> String {
    if matches!(body.first(), Some(b'm' | b'c')) {
        format!("{:?} {:?}", event.write_outcome(), event.refusal())
    } else {
        format!("{reply:?}")
    }
}

/// A request a seed may draw, with a key of its own if it is a move.
#[derive(Clone, Debug)]
pub enum Drawn {
    Move(String, MoveRequest),
    Body(String, Vec<u8>),
}

/// What a run hears, and what it draws under faults.
#[derive(Debug, Default)]
pub struct Ear {
    /// What a script is asking, and how that ended. A load's asks may be going on around it.
    awaited: Option<Vec<u8>>,
    ended: Option<Event>,
    pub load: Vec<Drawn>,
    keys: u64,
    /// What each ask of a stranger has been answered.
    answered: BTreeMap<String, String>,
    /// How many asks of a stranger were answered.
    asks: usize,
    /// Each case a first move was sent for.
    asked_to_file: BTreeSet<String>,
}

impl Ear {
    pub fn next_key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    /// A forbid that reads a record stops no one of a record that isn't there, so the step is what stands between a
    /// permit and a move on nothing: on every transition, nothing commits on a case no first move was sent for.
    fn only_a_first_move_makes_a_case(&mut self, event: &Event) -> Result<(), String> {
        let (Event::Called { body, .. } | Event::Answered { body, .. }) = event else {
            return Ok(());
        };
        let Ok(asked) = MoveRequest::from_bytes(body) else {
            return Ok(());
        };
        let case = asked.record.as_str();
        if asked.action == name("File") || asked.action == name("FileLarge") {
            self.asked_to_file.insert(case.to_owned());
        }
        if matches!(reply_of(event), Some(MoveReply::Applied { .. })) && !self.asked_to_file.contains(case) {
            return Err(format!(
                "{} committed on {case}, which no first move was sent for",
                asked.action.as_str()
            ));
        }
        Ok(())
    }
}

impl Scenario for Ear {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let drawn = self.load.get(rng.choose(self.load.len().max(1)))?.clone();
        match drawn {
            Drawn::Move(actor, request) => {
                let keyed = MoveRequest {
                    key: self.next_key(),
                    ..request
                };
                Some(Request {
                    actor,
                    body: keyed.to_bytes().ok()?,
                })
            }
            Drawn::Body(actor, body) => Some(Request { actor, body }),
        }
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.only_a_first_move_makes_a_case(event)?;
        if let Event::Answered { body, reply, .. } = event
            && let Some(ask) = a_strangers_ask(body)
        {
            self.asks += 1;
            let heard = what_a_caller_hears(event, body, reply);
            let first = self.answered.entry(ask.clone()).or_insert_with(|| heard.clone());
            if *first != heard {
                return Err(format!(
                    "one with no permit heard two answers to {ask}: {first}, then {heard}"
                ));
            }
        }
        if let Event::Answered { body, .. } | Event::NotAnswered { body, .. } = event
            && self.awaited.as_deref() == Some(body.as_slice())
        {
            self.ended = Some(event.clone());
        }
        Ok(())
    }
}

/// One simulated run, and a caller who asks from its one node.
#[derive(Debug)]
pub struct Script<M: MakesMachine> {
    pub sim: Sim<M>,
    pub ear: Ear,
    pub seed: u64,
}

/// One node, with the seed's faults for whenever the script lets them run.
pub fn with_faults() -> Options {
    Options {
        nodes: vec![NODE],
        steps: STEPS_UNDER_FAULTS,
        faults: vec![
            FaultKind::CrashRestart,
            FaultKind::CrashInCommit,
            FaultKind::MessageLost,
            FaultKind::MessageDelayed,
            FaultKind::MessageDuplicated,
            FaultKind::StoreReplyLost,
            FaultKind::TornWrite,
            FaultKind::ClockSkew,
        ],
        ..Options::default()
    }
}

impl<M: MakesMachine> Script<M> {
    pub fn start(seed: u64, options: Options) -> Result<Self, Failure> {
        let mut ear = Ear::default();
        let sim = Sim::<M>::start(seed, options, &mut ear)?;
        Ok(Self { sim, ear, seed })
    }

    pub fn fail<V>(&self, message: impl Into<String>) -> Result<V, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    /// One call to the actor, which must be answered.
    pub fn call(&mut self, actor: &str, body: &[u8]) -> Result<Event, Failure> {
        self.ear.ended = None;
        self.ear.awaited = Some(body.to_vec());
        self.sim.send(NODE, actor, body, &mut self.ear)?;
        self.sim.drive(&mut self.ear, |_| true, |_| false)?;
        if self.ear.ended.is_none() {
            self.sim.pass(PAST_ANY_LEASE_MS, &[NODE], &mut self.ear)?;
        }
        match self.ear.ended.take() {
            Some(answered @ Event::Answered { .. }) => Ok(answered),
            other => self.fail(format!("{actor} was asked and ended in {other:?}")),
        }
    }

    /// One call through the node's door, which lists an unloaded actor's files before anything claims it.
    pub fn at_the_door(&mut self, actor: &str, body: &[u8]) -> Result<Event, Failure> {
        self.ear.ended = None;
        self.ear.awaited = Some(body.to_vec());
        self.sim.call(NODE, actor, body, &mut self.ear)?;
        self.sim.drive(&mut self.ear, |_| true, |_| false)?;
        if self.ear.ended.is_none() {
            self.sim.pass(PAST_ANY_LEASE_MS, &[NODE], &mut self.ear)?;
        }
        match self.ear.ended.take() {
            Some(answered @ Event::Answered { .. }) => Ok(answered),
            other => self.fail(format!("{actor} was asked at the door and ended in {other:?}")),
        }
    }

    /// Nothing of this actor came of being asked.
    pub fn left_no_trace(&self, actor: &str, asked: &str) -> Result<(), Failure> {
        let world = self.sim.world();
        let owner = world.owner_epoch(actor);
        let files = world.stored_files(actor);
        if owner.is_some() || !files.is_empty() {
            return self.fail(format!(
                "{asked} on {actor}, which has no files, left owner epoch {owner:?} and files {files:?}"
            ));
        }
        Ok(())
    }

    pub fn move_request(&mut self, who: &Principal, action: &str, case: &str, given: &[(&str, Value)]) -> MoveRequest {
        MoveRequest {
            action: name(action),
            record: id(case),
            input: given
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect(),
            principal: who.clone(),
            key: self.ear.next_key(),
            trace_context: vec![],
            platform_positions: vec![],
        }
    }

    /// What this asking of this move is, as a caller sends it.
    pub fn body_asking(
        &mut self,
        who: &Principal,
        action: &str,
        case: &str,
        given: &[(&str, Value)],
        asking: &Asking,
    ) -> Result<Vec<u8>, Failure> {
        let mut request = self.move_request(who, action, case, given);
        let body = match asking {
            Asking::Fresh => request.to_bytes(),
            Asking::Under(key) => {
                request.key.clone_from(key);
                request.to_bytes()
            }
            Asking::Keyless => {
                request.key = String::new();
                request.to_bytes()
            }
            Asking::Stale => Conditional {
                request,
                if_match: Some(0),
                pinned: None,
            }
            .to_bytes(),
            Asking::Asked => AskedMove {
                request,
                repeat_only: false,
            }
            .to_bytes(),
            Asking::RepeatOf(key) => {
                request.key.clone_from(key);
                AskedMove {
                    request,
                    repeat_only: true,
                }
                .to_bytes()
            }
        };
        body.or_else(|why| self.fail(format!("a move has no form: {why:?}")))
    }

    /// What this move answers.
    pub fn moved(
        &mut self,
        who: &Principal,
        action: &str,
        case: &str,
        given: &[(&str, Value)],
    ) -> Result<Event, Failure> {
        let body = self.body_asking(who, action, case, given, &Asking::Fresh)?;
        self.call(case, &body)
    }

    /// This move commits, and this is the key it committed under.
    pub fn applies(
        &mut self,
        who: &Principal,
        action: &str,
        case: &str,
        given: &[(&str, Value)],
    ) -> Result<String, Failure> {
        let request = self.move_request(who, action, case, given);
        let body = request
            .to_bytes()
            .or_else(|why| self.fail(format!("a move has no form: {why:?}")))?;
        let answered = self.call(case, &body)?;
        match reply_of(&answered) {
            Some(MoveReply::Applied { .. }) => Ok(request.key),
            other => self.fail(format!(
                "{} moving {action} on {case} must apply, and it answered {other:?}",
                who.id().as_str()
            )),
        }
    }

    /// What this answer says to its caller of a refused move, with the position it says.
    pub fn refusal_in(&self, answered: &Event, said: &str) -> Result<(Refused, Option<u64>), Failure> {
        match answered.write_outcome() {
            Some(WriteOutcome::Refused { reason, reflects }) => Ok((
                Refused {
                    reason,
                    told: answered.refusal(),
                },
                reflects.position,
            )),
            other => self.fail(format!("{said} must be refused, and it heard {other:?}")),
        }
    }

    /// What this move, which must be refused, says.
    pub fn refused(
        &mut self,
        who: &Principal,
        action: &str,
        case: &str,
        given: &[(&str, Value)],
    ) -> Result<(Refused, Option<u64>), Failure> {
        let said = format!("{} moving {action} on {case}", who.id().as_str());
        let answered = self.moved(who, action, case, given)?;
        self.refusal_in(&answered, &said)
    }

    /// What a run came to.
    pub fn ended(&self, went: Result<(), Failure>) -> Ending {
        match went {
            Ok(()) => Ending::passed(self.sim.trace_hash()),
            Err(failure) => Ending::failed(
                failure.trace,
                format!("transition {}: {}", failure.transition, failure.message),
            ),
        }
    }
}

/// A refused move: why, and what its caller reads of that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub reason: temper_kernel::commit::RefusedFor,
    pub told: Option<TypedRefusal>,
}

pub fn read_body(who: &Principal, record: &str) -> Result<Vec<u8>, String> {
    ReadRequest {
        record: name(CASE),
        id: id(record),
        principal: who.clone(),
    }
    .to_bytes()
    .map_err(|why| format!("a read has no form: {why:?}"))
}

pub fn history_body(who: &Principal, record: &str) -> Result<Vec<u8>, String> {
    HistoryRequest {
        record: name(CASE),
        id: id(record),
        principal: who.clone(),
        after: None,
        most: 10,
    }
    .to_bytes()
    .map_err(|why| format!("a page of history has no form: {why:?}"))
}

/// What this answer says of a move, if it is an answer to one.
pub fn reply_of(answered: &Event) -> Option<MoveReply> {
    match answered {
        Event::Answered { reply, .. } => MoveReply::from_bytes(reply).ok(),
        _ => None,
    }
}

pub fn passes_on_staff() -> LetThrough {
    LetThrough {
        who: staff(),
        on_condition: false,
    }
}

/// A run that could not start.
pub fn could_not_start(failure: Failure) -> Ending {
    Ending::failed(failure.trace, failure.message)
}

/// What asks at each stage of a case's life: of this case, told the key Bob last committed under, and whether it asks at
/// the door.
pub type AtEachStage = fn(&mut Script<Desk>, &str, Option<&str>, bool) -> Result<(), Failure>;

/// Every stage of one case's life, from before it has a file to a long log, each move Bob's. `at_each` asks at each
/// stage, and is told the key Bob last committed under, if any. The first stage is asked at the door, on an actor with
/// no files; the second of an actor that holds nothing yet; the rest of a case that is open with money on it, open with
/// none, held, closed, open past the line a forbid reads, and with a log gone on from there.
pub fn its_whole_life(run: &mut Script<Desk>, case: &str, at_each: AtEachStage) -> Result<(), Failure> {
    let bob = person(BOB);
    at_each(run, case, None, true)?;
    run.left_no_trace(case, "asking with no permit")?;
    at_each(run, case, None, false)?;
    let key = run.applies(&bob, "File", case, &amount(5))?;
    at_each(run, case, Some(&key), false)?;
    let key = run.applies(&bob, "Settle", case, &[])?;
    at_each(run, case, Some(&key), false)?;
    let key = run.applies(&bob, "Hold", case, &[])?;
    at_each(run, case, Some(&key), false)?;
    run.applies(&bob, "Release", case, &[])?;
    let key = run.applies(&bob, "Close", case, &[])?;
    at_each(run, case, Some(&key), false)?;
    run.applies(&bob, "Reopen", case, &[])?;
    let key = run.applies(&bob, "Charge", case, &n(BIG + 1))?;
    at_each(run, case, Some(&key), false)?;
    let mut rng = Schedule::stream(run.seed, "its_whole_life");
    let mut key = key;
    for at in 0..=rng.choose(5) {
        let line = i128::try_from(at).unwrap_or(0);
        key = run.applies(&bob, "Log", case, &n(line))?;
    }
    at_each(run, case, Some(&key), false)
}

/// The rest of the seed: Bob moves these cases along, each an actor and the id it goes by, while each of `askers`, none
/// of whom holds a permit, asks of the same ones, under the seed's faults, and [`Ear`] holds what they hear to one answer
/// on every transition.
pub fn under_faults<M: MakesMachine>(
    run: &mut Script<M>,
    cases: &[(String, String)],
    askers: &[Principal],
) -> Result<(), Failure> {
    let bob = person(BOB);
    let mut load = Vec::new();
    for (actor, case) in cases {
        let of_bob: [(&str, Vec<(&str, Value)>); 8] = [
            ("File", amount(0)),
            ("Hold", vec![]),
            ("Release", vec![]),
            ("Close", vec![]),
            ("Reopen", vec![]),
            ("Charge", n(BIG + 1)),
            ("Settle", vec![]),
            ("Log", n(1)),
        ];
        for (action, given) in of_bob {
            let request = run.move_request(&bob, action, case, &given);
            load.push(Drawn::Move(actor.clone(), request));
        }
        for who in askers {
            let everything: [(&str, Vec<(&str, Value)>); 5] = [
                ("File", amount(0)),
                ("Hold", vec![]),
                ("Close", vec![]),
                ("Reopen", vec![]),
                ("Mine", n(1)),
            ];
            for (action, given) in everything {
                let request = run.move_request(who, action, case, &given);
                load.push(Drawn::Move(actor.clone(), request));
            }
            for body in [read_body(who, case), history_body(who, case)] {
                let body = body.or_else(|why| run.fail(why))?;
                load.push(Drawn::Body(actor.clone(), body));
            }
        }
    }
    run.ear.load = load;
    let before = run.ear.asks;
    run.sim.run(&mut run.ear)?;
    if run.ear.asks == before {
        return run.fail("no one with no permit was answered under the seed's faults, so this says nothing of them");
    }
    Ok(())
}

/// The two cases a seed's load runs over, of a desk whose actors go by their ids.
pub fn cases_of_the_load() -> Vec<(String, String)> {
    ["load-0", "load-1"]
        .iter()
        .map(|case| ((*case).to_owned(), (*case).to_owned()))
        .collect()
}
