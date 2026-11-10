//! What the scenarios of a refusal share (S-POLICY-06): a small real app under its real door, made the way a node makes
//! a machine, callers who hold what each scenario needs, and what every answer here is held to on every transition.
//!
//! A ticket is an actor of its own. `Open` writes a note and an amount, which are what no refusal may ever hold. Staff
//! may make every move and read every field, a reviewer may only `Hold`, anyone may `Visit` with the right number, and
//! two forbids stand over them: `Purge` for every person, and `Cap` for staff past a line.

use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::commit::{MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::outcome::ReadRequest;
use temper_kernel::policy::{Authority, HeldGrant, PolicyDoor};
use temper_kernel::refusal::{RefusedBy, TypedRefusal, WouldLetThrough};
use temper_policy::CedarDoor;
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

pub const TICKET: &str = "Ticket";
pub const STAFF: &str = "staff";
pub const REVIEWER: &str = "reviewer";
pub const GUARD_SENTENCE: &str = "a ticket with money on it stays open";
pub const RULE: &str = "never_below_zero";
pub const RULE_SENTENCE: &str = "a ticket's amount is never below zero";
/// What a ticket's note holds, and no refusal may.
pub const THE_NOTE: &str = "note-canary-of-the-ticket";
/// What a ticket's amount holds, which no refusal may say either.
pub const THE_AMOUNT: i128 = 7_654_321;
/// Past this a `Cap` is forbidden.
pub const CAP_LINE: i128 = 10;
pub const VISIT_NUMBER: i128 = 1;
/// The one node a script runs.
pub const NODE: u64 = 1;
/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How many transitions a script's last part runs under the seed's faults.
pub const STEPS_UNDER_FAULTS: usize = 2_000;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

pub fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

pub fn int(number: i128) -> Value {
    Value::Int(Int::from_i128(number))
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
        record: name(TICKET),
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
        record: name(TICKET),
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

fn statement(decision: Decision, who: Who, actions: &[&str], condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what: What::Moves {
            record: RecordRef(name(TICKET)),
            actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
        },
        condition,
    }
}

fn staff() -> Who {
    Who::Group(GroupRef(name(STAFF)))
}

/// The statements of this app, in the order `Served` keeps them. The `Purge` forbid is what a scenario changes.
fn statements(purge_says: Option<Expr>) -> Vec<Statement> {
    use Decision::{Forbid, Permit};
    let every_move = [
        "Open", "Pay", "Hold", "Release", "Close", "Reopen", "Purge", "Cap", "Charge",
    ];
    vec![
        statement(Permit, staff(), &every_move, None),
        statement(Permit, Who::Role(RoleRef(name(REVIEWER))), &["Hold"], None),
        statement(
            Permit,
            Who::Caller(CallerKind::Person),
            &["Visit"],
            Some(compare(BinaryOp::Equal, input("n"), number(VISIT_NUMBER))),
        ),
        statement(Forbid, Who::Caller(CallerKind::Person), &["Purge"], purge_says),
        statement(
            Forbid,
            staff(),
            &["Cap"],
            Some(compare(BinaryOp::Greater, input("n"), number(CAP_LINE))),
        ),
        Statement {
            decision: Permit,
            who: staff(),
            what: What::Reads {
                record: RecordRef(name(TICKET)),
                fields: ReadFields::All,
            },
            condition: None,
        },
        Statement {
            decision: Forbid,
            who: Who::Caller(CallerKind::AgentForPerson),
            what: What::Reads {
                record: RecordRef(name(TICKET)),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ]
}

/// The app, under these statements.
fn app_under(statements: Vec<Statement>) -> App {
    let statuses = Type::Sum(["Open", "Held", "Closed"].iter().map(|one| (name(one), None)).collect());
    let number_key = || vec![key("n", Type::Int)];
    let mut close = action("Close", from(&["Open", "Held"]), vec![], vec![to_status("Closed")]);
    close.guard = vec![Require {
        condition: compare(BinaryOp::Equal, own("amount"), number(0)),
        sentence: Sentence(GUARD_SENTENCE.into()),
    }];
    let actions = vec![
        action(
            "Open",
            Sources::Absent,
            vec![key("note", Type::Text), key("amount", Type::Int)],
            vec![
                to_status("Open"),
                set("note", input("note")),
                set("amount", input("amount")),
            ],
        ),
        action("Pay", from(&["Open"]), vec![], vec![set("amount", number(0))]),
        action("Hold", from(&["Open"]), vec![], vec![to_status("Held")]),
        action("Release", from(&["Held"]), vec![], vec![to_status("Open")]),
        close,
        action("Reopen", from(&["Closed"]), vec![], vec![to_status("Open")]),
        action("Purge", from(&["Open", "Held", "Closed"]), vec![], vec![]),
        action("Cap", from(&["Open", "Held"]), number_key(), vec![]),
        action("Charge", from(&["Open"]), number_key(), vec![set("amount", input("n"))]),
        action("Visit", from(&["Open", "Held", "Closed"]), number_key(), vec![]),
        action("Nobody", from(&["Open"]), vec![], vec![]),
    ];
    App {
        records: vec![Record {
            name: name(TICKET),
            fields: vec![
                field("status", statuses),
                field("note", Type::Text),
                field("amount", Type::Int),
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
                record: name(TICKET),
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
            roles: vec![name(REVIEWER)],
            statements,
        },
        limits: vec![],
    }
}

pub fn app() -> App {
    app_under(statements(None))
}

/// The same statements in another order: each says what it said.
pub fn app_with_statements_moved() -> App {
    let mut moved = statements(None);
    moved.reverse();
    app_under(moved)
}

/// The same statements, but the `Purge` forbid says something else, though it still forbids every `Purge`.
pub fn app_with_the_forbid_changed() -> App {
    let always = compare(BinaryOp::Equal, number(0), number(0));
    app_under(statements(Some(always)))
}

/// Bob is in the staff group, and Rita holds the reviewer role. No grant names anyone else.
fn grants() -> Authority {
    Authority::of(vec![
        HeldGrant {
            holder: id(BOB),
            gives: Grantable::Group(GroupRef(name(STAFF))),
        },
        HeldGrant {
            holder: id(RITA),
            gives: Grantable::Role(RoleRef(name(REVIEWER))),
        },
    ])
}

pub const BOB: &str = "bob";
pub const RITA: &str = "rita";
/// Holds nothing, so she may not read a ticket.
pub const CAROL: &str = "carol";
pub const AGENT: &str = "agent-of-carol";

pub fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

pub fn carols_agent() -> Principal {
    Principal::verified_agent(id(AGENT), id(CAROL), None)
}

pub fn anonymous() -> Principal {
    Principal::verified(CallerKind::Anonymous, id("nobody"), None)
}

fn served() -> Serving {
    Serving {
        bundle: "bundle-of-tickets".to_owned(),
        control_position: 1,
    }
}

/// A machine for an app, as a node makes one, by the table that says its door.
macro_rules! a_node_of {
    ($table:ident, $app:expr) => {
        #[derive(Debug)]
        pub struct $table;
        impl MoveTable for $table {
            fn table() -> TransitionTable {
                TransitionTable::new($app)
            }
            fn serving() -> Serving {
                served()
            }
            fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
                Some((Box::new(CedarDoor::new(&$app, POLICY_WORK.value())), grants()))
            }
        }
    };
}

a_node_of!(Served, app());
a_node_of!(ServedMoved, app_with_statements_moved());
a_node_of!(ServedChanged, app_with_the_forbid_changed());

/// Is this what a person or an agent who may do nothing on this ticket can hear of a move? What refused them is the
/// policy, whatever state the ticket is in, unless the action itself is what's wrong. Whether a ticket is there they
/// may hear, since a read of it says so to anyone.
fn a_stranger_may_hear(told: &TypedRefusal) -> bool {
    matches!(
        told.refused_by,
        RefusedBy::NoStatement
            | RefusedBy::Statement { .. }
            | RefusedBy::Undeclared { .. }
            | RefusedBy::Input { .. }
            | RefusedBy::Request
    ) || matches!(
        told.would_pass,
        WouldLetThrough::AnAbsentRecord | WouldLetThrough::ARecordThatExists
    )
}

/// What every answer here is held to, on every transition: a refusal's bytes and words hold no value of a record, and a
/// caller who may do nothing here hears nothing of what state a ticket is in.
fn holds_what_it_may(body: &[u8], reply: &[u8], told: &TypedRefusal) -> Result<(), String> {
    let says = |text: &[u8]| {
        let note = THE_NOTE.as_bytes();
        text.windows(note.len()).any(|window| window == note)
    };
    if says(reply) || says(told.words().as_bytes()) {
        return Err(format!("a refusal holds what a ticket's note holds: {told:?}"));
    }
    if told.words().contains(&THE_AMOUNT.to_string()) {
        return Err(format!("a refusal says what a ticket's amount is: {told:?}"));
    }
    if let Ok(asked) = MoveRequest::from_bytes(body) {
        let id = asked.principal.id().as_str();
        if (id == CAROL || id == AGENT) && asked.action.as_str() != "Visit" && !a_stranger_may_hear(told) {
            return Err(format!(
                "{id} may do nothing on a ticket and heard this of {}: {told:?}",
                asked.action.as_str()
            ));
        }
    } else if let Ok(asked) = ReadRequest::from_bytes(body) {
        let id = asked.principal.id().as_str();
        if (id == CAROL || id == AGENT) && !a_stranger_may_hear(told) {
            return Err(format!(
                "{id} may read nothing of a ticket and heard this of a read of it: {told:?}"
            ));
        }
    }
    Ok(())
}

/// Is this body what was drawn, but for a move's key?
fn is_drawn(body: &[u8], drawn: &Drawn) -> bool {
    match drawn {
        Drawn::Move(_, wanted) => MoveRequest::from_bytes(body).is_ok_and(|asked| {
            (&asked.action, &asked.record, &asked.input, &asked.principal)
                == (&wanted.action, &wanted.record, &wanted.input, &wanted.principal)
        }),
        Drawn::Read(_, wanted) => ReadRequest::from_bytes(body).is_ok_and(|asked| asked == *wanted),
    }
}

/// A move or a read a seed may draw, with a key of its own if it is a move.
#[derive(Clone, Debug)]
pub enum Drawn {
    Move(String, MoveRequest),
    Read(String, ReadRequest),
}

/// What a run hears, and what it draws under faults.
#[derive(Debug, Default)]
pub struct Ear {
    ended: Option<Event>,
    /// What a seed draws from under faults.
    pub load: Vec<Drawn>,
    /// What each of these must be told whenever it is answered, and never that it applied: refusals a script has
    /// already held, which no move the load draws can change.
    pub held: Vec<(Drawn, TypedRefusal)>,
    /// How many answers to those read as their script held, so a run in which none was answered says so.
    held_answered: usize,
    keys: u64,
}

impl Ear {
    fn next_key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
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
            Drawn::Read(actor, request) => Some(Request {
                actor,
                body: request.to_bytes().ok()?,
            }),
        }
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event
            && let Some(told) = event.refusal()
        {
            holds_what_it_may(body, reply, &told)?;
        }
        if let Event::Answered { body, reply, .. } = event
            && let Some((drawn, wanted)) = self.held.iter().find(|(drawn, _)| is_drawn(body, drawn))
        {
            if matches!(
                MoveReply::from_bytes(reply),
                Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
            ) {
                return Err(format!(
                    "{drawn:?} must be refused under the seed's faults, and it applied"
                ));
            }
            if let Some(told) = event.refusal() {
                if told != *wanted {
                    return Err(format!(
                        "{drawn:?} must read {wanted:?} under the seed's faults, and it read {told:?}"
                    ));
                }
                self.held_answered += 1;
            }
        }
        if matches!(event, Event::Answered { .. } | Event::NotAnswered { .. }) {
            self.ended = Some(event.clone());
        }
        Ok(())
    }
}

/// One simulated run, and a caller who asks from its one node.
#[derive(Debug)]
pub struct Script<T: MoveTable> {
    pub sim: Sim<MachineFrom<T>>,
    pub ear: Ear,
    pub seed: u64,
}

/// One node and no fault drawn until a script runs the rest of its seed under [`Script::under_faults`].
pub fn one_node() -> Options {
    Options {
        nodes: vec![NODE],
        ..Options::default()
    }
}

impl<T: MoveTable> Script<T> {
    pub fn start(seed: u64, options: Options) -> Result<Self, Failure> {
        let mut ear = Ear::default();
        let sim = Sim::<MachineFrom<T>>::start(seed, options, &mut ear)?;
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

    /// One call, which must be answered.
    pub fn call(&mut self, actor: &str, body: &[u8]) -> Result<Event, Failure> {
        self.ear.ended = None;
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

    pub fn move_request(
        &mut self,
        who: &Principal,
        action: &str,
        ticket: &str,
        input: Vec<(&str, Value)>,
    ) -> MoveRequest {
        MoveRequest {
            action: name(action),
            record: id(ticket),
            input: input.into_iter().map(|(key, value)| (key.to_owned(), value)).collect(),
            principal: who.clone(),
            key: self.ear.next_key(),
            trace_context: vec![],
            platform_positions: vec![],
        }
    }

    pub fn body_of(&self, request: &MoveRequest) -> Result<Vec<u8>, Failure> {
        request
            .to_bytes()
            .or_else(|why| self.fail(format!("a move has no form: {why:?}")))
    }

    /// The answer to this move.
    pub fn moved(
        &mut self,
        who: &Principal,
        action: &str,
        ticket: &str,
        input: Vec<(&str, Value)>,
    ) -> Result<Event, Failure> {
        let request = self.move_request(who, action, ticket, input);
        let body = self.body_of(&request)?;
        self.call(ticket, &body)
    }

    /// This move, which must commit: what a refusal said would pass must pass.
    pub fn applies(
        &mut self,
        who: &Principal,
        action: &str,
        ticket: &str,
        input: Vec<(&str, Value)>,
    ) -> Result<(), Failure> {
        let said = format!("{} moving {action} on {ticket}", who.id().as_str());
        let answered = self.moved(who, action, ticket, input)?;
        match reply_of(&answered) {
            Some(MoveReply::Applied { .. }) => Ok(()),
            other => self.fail(format!("{said} must apply, and it answered {other:?}")),
        }
    }

    /// What a caller reads of this move, which must be refused.
    pub fn refused(
        &mut self,
        who: &Principal,
        action: &str,
        ticket: &str,
        input: Vec<(&str, Value)>,
    ) -> Result<TypedRefusal, Failure> {
        let said = format!("{} moving {action} on {ticket}", who.id().as_str());
        let answered = self.moved(who, action, ticket, input)?;
        self.told_of(&answered, &said)
    }

    /// What a caller reads of this answer, which must be a refusal.
    pub fn told_of(&self, answered: &Event, said: &str) -> Result<TypedRefusal, Failure> {
        if matches!(
            reply_of(answered),
            Some(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
        ) {
            return self.fail(format!("{said} must be refused, and it applied"));
        }
        match answered.refusal() {
            Some(told) => Ok(told),
            None => self.fail(format!("{said} was refused, and it says nothing a caller can read")),
        }
    }

    /// What a caller reads of a read of this ticket, which must be refused.
    pub fn read_refused(&mut self, who: &Principal, ticket: &str) -> Result<TypedRefusal, Failure> {
        let body = read_body(who, ticket).or_else(|why| self.fail(why))?;
        let answered = self.call(ticket, &body)?;
        let said = format!("{} reading {ticket}", who.id().as_str());
        match answered.refusal() {
            Some(told) => Ok(told),
            None => self.fail(format!("{said} was refused, and it says nothing a caller can read")),
        }
    }

    /// A ticket Bob opens.
    pub fn opened(&mut self, ticket: &str, amount: i128) -> Result<(), Failure> {
        let input = vec![("note", Value::Text(THE_NOTE.into())), ("amount", int(amount))];
        self.applies(&person(BOB), "Open", ticket, input)
    }

    /// Holds a refusal to what it must be, and to words that come from those fields.
    pub fn is(&self, told: &TypedRefusal, wanted: &TypedRefusal) -> Result<(), Failure> {
        if told != wanted {
            return self.fail(format!("a refusal must read {wanted:?}, and it read {told:?}"));
        }
        Ok(())
    }

    /// A move this script asked, as the load draws it.
    pub fn drawn_move(&mut self, who: &Principal, action: &str, ticket: &str, input: Vec<(&str, Value)>) -> Drawn {
        Drawn::Move(ticket.to_owned(), self.move_request(who, action, ticket, input))
    }

    /// The rest of the seed's run under its faults, recovery included, drawing these refused asks and reads, each held
    /// to the refusal its script heard, and these other asks, held only to what every answer here is.
    pub fn under_faults(&mut self, held: Vec<(Drawn, TypedRefusal)>, also: Vec<Drawn>) -> Result<(), Failure> {
        self.ear.load = held.iter().map(|(drawn, _)| drawn.clone()).chain(also).collect();
        self.ear.held = held;
        self.ear.held_answered = 0;
        self.sim.run_for(STEPS_UNDER_FAULTS, &mut self.ear)?;
        self.sim.quiet(&mut self.ear)?;
        self.ear.load.clear();
        let held = std::mem::take(&mut self.ear.held);
        if !held.is_empty() && self.ear.held_answered == 0 {
            return self
                .fail("no refusal held here was answered under the seed's faults, so this says nothing of them");
        }
        Ok(())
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

pub fn read_request(who: &Principal, ticket: &str) -> ReadRequest {
    ReadRequest {
        record: name(TICKET),
        id: id(ticket),
        principal: who.clone(),
    }
}

fn read_body(who: &Principal, ticket: &str) -> Result<Vec<u8>, String> {
    read_request(who, ticket)
        .to_bytes()
        .map_err(|why| format!("a read has no form: {why:?}"))
}

/// What this answer says of a move, if it is an answer to one.
pub fn reply_of(answered: &Event) -> Option<MoveReply> {
    match answered {
        Event::Answered { reply, .. } => MoveReply::from_bytes(reply).ok(),
        _ => None,
    }
}

/// A run that could not start.
pub fn could_not_start(failure: Failure) -> Ending {
    Ending::failed(failure.trace, failure.message)
}
