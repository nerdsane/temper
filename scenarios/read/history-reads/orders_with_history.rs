//! What history's scenarios share: a small real app of orders with lines, whose owner can change, under statements that
//! say who reads what; how a caller asks it for a page; the rules every page keeps, on every answer, whatever the
//! seed's faults do; and a workload under those faults, with a last look at what the log holds.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveRequest, MoveTable, Serving};
use temper_kernel::history::{HistoryCursor, HistoryOutcome, HistoryPage, HistoryRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::WriteOutcome;
use temper_kernel::policy::{Authority, HeldGrant, PolicyDoor};
use temper_policy::CedarDoor;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

pub const ORDER: &str = "Order";
pub const LINE: &str = "Line";
pub const OPEN: &str = "OrderOpen";
pub const RENAME: &str = "OrderRename";
pub const NOTE: &str = "OrderNote";
pub const ADD_LINE: &str = "OrderAddLine";
pub const TRANSFER: &str = "OrderTransfer";
pub const TITLE: &str = "title";
/// What is stored in a field the clerk can't read, and leaves only for an owner.
pub const THE_SECRET: &str = "order-secret-canary";
/// What is stored on a line, and leaves only for the auditor.
pub const THE_PRICE: &str = "line-price-canary";
/// What a move takes as input and stores nowhere, which no page may ever hold.
pub const AN_INPUT: &str = "move-input-canary";
/// Owns an order until it is transferred.
pub const ANN: &str = "ann";
/// Owns an order once it is transferred.
pub const BOB: &str = "bob";
/// Reads only an order's title, and no line.
pub const CLERK: &str = "clerk";
/// Reads every line, and no order.
pub const AUDITOR: &str = "auditor";
/// Reads nothing.
pub const STRANGER: &str = "stranger";
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
const OWNER: &str = "owner";
const SECRET: &str = "secret";
const STATUS: &str = "status";
const PRICE: &str = "price";
const MEMO: &str = "memo";
const TO: &str = "to";
const LIVE: &str = "Live";
const CLERKS: &str = "clerks";
const AUDITORS: &str = "auditors";
/// The order a workload draws on, under the seed's faults.
const DRAWN: &str = "drawn-order";
const READERS: [&str; 5] = [ANN, BOB, CLERK, AUDITOR, STRANGER];
/// How many rounds of the nodes up a question goes.
const ROUNDS: usize = 4;
const STEPS_UNDER_FAULTS: usize = 2_500;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn literal(value: &str) -> Expr {
    Expr::Literal(Value::Text(value.to_owned()))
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

fn record_type(called: &str, parent: Option<&str>, more: Vec<Field>) -> Record {
    let live: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let mut fields = vec![field(STATUS, Type::Sum(live))];
    fields.extend(more);
    Record {
        name: name(called),
        fields,
        status: name(STATUS),
        status_sentences: BTreeMap::new(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn live() -> Expr {
    Expr::Variant {
        name: name(LIVE),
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

fn key(called: &str, ty: Type) -> InputKey {
    InputKey {
        name: name(called),
        ty,
        source: InputSource::Caller,
    }
}

fn an_action(called: &str, sources: Sources, keys: Vec<InputKey>, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(ORDER),
        sources,
        input: InputSchema { keys },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn reads(who: Who, of: &str, fields: ReadFields, condition: Option<Expr>) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what: What::Reads {
            record: RecordRef(name(of)),
            fields,
        },
        condition,
    }
}

fn group(called: &str) -> Who {
    Who::Group(GroupRef(name(called)))
}

fn owned_by_the_caller() -> Expr {
    let owner = Expr::Field {
        of: Box::new(Expr::This),
        record: name(ORDER),
        field: name(OWNER),
    };
    let person = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    Expr::Binary(BinaryOp::Equal, Box::new(owner), Box::new(person))
}

fn app() -> App {
    let anyone = Who::Caller(CallerKind::Person);
    let opened = vec![
        set(STATUS, live()),
        set(OWNER, Expr::Input(name(OWNER))),
        set(TITLE, literal("the first title")),
        set(SECRET, literal(THE_SECRET)),
    ];
    let the_lines_id = Expr::Binary(BinaryOp::ChildId, Box::new(Expr::This), Box::new(literal("a")));
    let spawned = vec![Effect::Spawn {
        record: name(LINE),
        id: the_lines_id,
        fields: [(name(STATUS), live()), (name(PRICE), literal(THE_PRICE))].into(),
    }];
    let from_live = || Sources::Statuses(vec![name(LIVE)]);
    let moves = [OPEN, RENAME, NOTE, ADD_LINE, TRANSFER];
    App {
        records: vec![
            record_type(
                ORDER,
                None,
                vec![
                    field(OWNER, Type::User),
                    field(TITLE, Type::Text),
                    field(SECRET, Type::Text),
                ],
            ),
            record_type(LINE, Some(ORDER), vec![field(PRICE, Type::Text)]),
        ],
        actions: vec![
            an_action(OPEN, Sources::Absent, vec![key(OWNER, Type::User)], opened),
            an_action(
                RENAME,
                from_live(),
                vec![key(TITLE, Type::Text)],
                vec![set(TITLE, Expr::Input(name(TITLE)))],
            ),
            an_action(
                NOTE,
                from_live(),
                vec![key(MEMO, Type::Text)],
                vec![set(TITLE, literal("noted"))],
            ),
            an_action(ADD_LINE, from_live(), vec![], spawned),
            an_action(
                TRANSFER,
                from_live(),
                vec![key(TO, Type::User)],
                vec![set(OWNER, Expr::Input(name(TO)))],
            ),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name(CLERKS), name(AUDITORS)],
            roles: vec![],
            statements: vec![
                Statement {
                    decision: Decision::Permit,
                    who: anyone.clone(),
                    what: What::Moves {
                        record: RecordRef(name(ORDER)),
                        actions: moves.iter().map(|one| ActionRef(name(one))).collect(),
                    },
                    condition: None,
                },
                reads(anyone, ORDER, ReadFields::All, Some(owned_by_the_caller())),
                reads(group(CLERKS), ORDER, ReadFields::Only(vec![name(TITLE)]), None),
                reads(group(AUDITORS), LINE, ReadFields::All, None),
            ],
        },
        limits: vec![],
    }
}

/// The app, as a node serves it.
pub struct Served;

impl MoveTable for Served {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-orders-with-history".to_owned(),
            control_position: 1,
        }
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        let grant = |holder: &str, of: &str| HeldGrant {
            holder: id(holder),
            gives: Grantable::Group(GroupRef(name(of))),
        };
        let authority = Authority::of(vec![grant(CLERK, CLERKS), grant(AUDITOR, AUDITORS)]);
        Some((Box::new(CedarDoor::new(&app(), POLICY_WORK.value())), authority))
    }
}

pub type Node = MachineFrom<Served>;

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

fn a_move(action: &str, order: &str, key: &str, input: Vec<(&str, Value)>) -> Vec<u8> {
    let asked = MoveRequest {
        action: name(action),
        record: id(order),
        input: input.into_iter().map(|(key, value)| (key.to_owned(), value)).collect(),
        principal: person(ANN),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    asked.to_bytes().expect("a move of this app has a form")
}

pub fn open(order: &str) -> Vec<u8> {
    a_move(OPEN, order, "open", vec![(OWNER, Value::User(id(ANN)))])
}

/// A new title, under a key of its own.
pub fn rename(order: &str, key: &str, title: &str) -> Vec<u8> {
    a_move(RENAME, order, key, vec![(TITLE, Value::Text(title.to_owned()))])
}

/// A move whose input goes nowhere.
pub fn note(order: &str, key: &str) -> Vec<u8> {
    a_move(NOTE, order, key, vec![(MEMO, Value::Text(AN_INPUT.to_owned()))])
}

pub fn add_the_line(order: &str) -> Vec<u8> {
    a_move(ADD_LINE, order, "add", vec![])
}

/// Bob owns the order from this move on, and Ann may read nothing of it.
pub fn transfer(order: &str) -> Vec<u8> {
    a_move(TRANSFER, order, "transfer", vec![(TO, Value::User(id(BOB)))])
}

/// What the kernel's one way of making a child's id makes of this order's id and `a`.
pub fn line_of(order: &str) -> String {
    format!("{}:{order}a", order.len())
}

/// Who reads the history of which record, and the actor that holds it.
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    pub who: &'a str,
    pub of: &'a str,
    pub id: &'a str,
    pub actor: &'a str,
}

impl<'a> Reading<'a> {
    pub const fn of_order(who: &'a str, order: &'a str) -> Self {
        Self {
            who,
            of: ORDER,
            id: order,
            actor: order,
        }
    }

    pub fn body(&self, after: Option<HistoryCursor>, most: u64) -> Vec<u8> {
        let asked = HistoryRequest {
            record: name(self.of),
            id: id(self.id),
            principal: person(self.who),
            after,
            most,
        };
        asked.to_bytes().expect("a page of this app has a form")
    }
}

/// How a caller who may read a record reads it: every field, or these.
fn fields_for(who: &str, of: &str) -> Option<Option<BTreeSet<&'static str>>> {
    match (who, of) {
        (ANN | BOB, ORDER) | (AUDITOR, LINE) => Some(None),
        (CLERK, ORDER) => Some(Some([TITLE].into())),
        _ => None,
    }
}

fn holds(reply: &[u8], canary: &str) -> bool {
    reply.windows(canary.len()).any(|bytes| bytes == canary.as_bytes())
}

/// What no reply to this caller may hold, whatever it says.
fn judge_reply(said: &str, who: &str, reply: &[u8]) -> Result<(), String> {
    if holds(reply, AN_INPUT) {
        return Err(format!("{said} holds a move's input"));
    }
    if who != ANN && who != BOB && holds(reply, THE_SECRET) {
        return Err(format!("{said} holds a field no statement lets {who} read"));
    }
    if who != AUDITOR && holds(reply, THE_PRICE) {
        return Err(format!(
            "{said} holds a line's price, which no statement lets {who} read"
        ));
    }
    Ok(())
}

/// What every page keeps: it names its actor and the position it was decided at, holds moves only up to there, in
/// order, after its cursor, and no more than it was asked for, leaves a cursor no later than there, says how far back
/// it reaches if it is the first, and is no empty page with nothing to say so.
fn judge_page(said: &str, asked: &HistoryRequest, actor: &str, page: &HistoryPage) -> Result<(), String> {
    let who = asked.principal.id().as_str();
    let Some(may) = fields_for(who, asked.record.as_str()) else {
        return Err(format!("{said} was answered with a page, and {who} may not read this"));
    };
    if page.reflects.actor != actor {
        return Err(format!("{said} names the actor {:?}", page.reflects.actor));
    }
    let Some(decided) = page.reflects.position else {
        return Err(format!("{said} names no position"));
    };
    let mut last = asked.after.map(|cursor| cursor.after);
    for one in &page.moves {
        if last.is_some_and(|last| one.position <= last) {
            return Err(format!("{said} holds the move at {} out of its order", one.position));
        }
        if one.position > decided {
            return Err(format!(
                "{said} holds the move at {}, past the position {decided} its decision was made at",
                one.position
            ));
        }
        if let Some(may) = &may
            && let Some(field) = one.fields.keys().find(|field| !may.contains(field.as_str()))
        {
            return Err(format!("{said} holds the field {field:?}, which {who} may not read"));
        }
        last = Some(one.position);
    }
    if u64::try_from(page.moves.len()).unwrap_or(u64::MAX) > asked.most {
        return Err(format!(
            "{said} holds {} moves, and {} were asked for",
            page.moves.len(),
            asked.most
        ));
    }
    if let Some(next) = page.next
        && (next.after > decided || last.is_some_and(|last| next.after < last))
    {
        return Err(format!(
            "{said} leaves the cursor {} after moves up to {last:?}, decided at {decided}",
            next.after
        ));
    }
    let first = asked.after.is_none();
    if first && page.reach.is_none() {
        return Err(format!(
            "{said} is a first page, and says nothing of how far back it reaches"
        ));
    }
    if first && page.moves.is_empty() && page.end_of_window.is_none() {
        return Err(format!(
            "{said} is an empty page of a record that exists, with no mark to say why"
        ));
    }
    Ok(())
}

fn judge(asked: &HistoryRequest, actor: &str, outcome: &HistoryOutcome) -> Result<(), String> {
    let who = asked.principal.id().as_str();
    let of = asked.record.as_str();
    let said = format!("{who}'s page of the {of} {} after {:?}", asked.id.as_str(), asked.after);
    match outcome {
        HistoryOutcome::Page(page) => {
            if outcome.retryable() {
                return Err(format!("{said} is a page that says to ask again"));
            }
            judge_page(&said, asked, actor, page)
        }
        HistoryOutcome::Refused { reflects } => {
            if reflects.position.is_some() {
                return Err(format!(
                    "{said} was refused, and told how far the log has come: {reflects:?}"
                ));
            }
            if outcome.retryable() {
                return Err(format!("{said} was refused, and told to ask again"));
            }
            if matches!((who, of), (CLERK, ORDER) | (AUDITOR, LINE)) {
                return Err(format!("{said} was refused, and a statement lets {who} read it"));
            }
            Ok(())
        }
        HistoryOutcome::Absent { .. } => Ok(()),
        HistoryOutcome::Unavailable { .. } => {
            if outcome.retryable() {
                Ok(())
            } else {
                Err(format!("{said} could not be served, and does not say to ask again"))
            }
        }
    }
}

/// A page some caller was answered with, for what the log says of it once it has run.
#[derive(Clone, Debug)]
struct Kept {
    who: String,
    actor: String,
    page: HistoryPage,
}

/// What a run hears: every answer is judged as it comes.
#[derive(Debug, Default)]
pub struct Eyes {
    calls: Vec<Event>,
    kept: Vec<Kept>,
    /// The order a workload draws on, while it does.
    drawing: Option<String>,
    drawn: u64,
    cursors: BTreeMap<String, HistoryCursor>,
}

impl Eyes {
    fn heard_a_page(&mut self, actor: &str, body: &[u8], event: &Event) -> Result<(), String> {
        let Ok(asked) = HistoryRequest::from_bytes(body) else {
            return Ok(());
        };
        let who = asked.principal.id().as_str().to_owned();
        if let Event::Answered { reply, .. } = event {
            judge_reply(&format!("a reply to {who}"), &who, reply)?;
        }
        let Some(outcome) = event.history_outcome() else {
            return Ok(());
        };
        judge(&asked, actor, &outcome)?;
        self.cursors.remove(&who);
        if let HistoryOutcome::Page(page) = outcome {
            if let Some(next) = page.next {
                self.cursors.insert(who.clone(), next);
            }
            self.kept.push(Kept {
                who,
                actor: actor.to_owned(),
                page,
            });
        }
        Ok(())
    }
}

impl Scenario for Eyes {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let order = self.drawing.clone()?;
        self.drawn += 1;
        let body = match rng.choose(24) {
            0 => transfer(&order),
            1..=8 => rename(&order, &format!("drawn-{}", self.drawn), "a drawn title"),
            _ => {
                let who = READERS[rng.choose(READERS.len())];
                let most = 1 + u64::try_from(rng.choose(4)).unwrap_or(0);
                let after = self.cursors.get(who).copied();
                Reading::of_order(who, &order).body(after, most)
            }
        };
        Some(Request { actor: order, body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let (Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. }) = event else {
            return Ok(());
        };
        if self.drawing.is_none() {
            self.calls.push(event.clone());
        }
        self.heard_a_page(actor, body, event)
    }
}

fn body_of(event: &Event) -> Option<&[u8]> {
    match event {
        Event::Answered { body, .. } | Event::NotAnswered { body, .. } => Some(body),
        _ => None,
    }
}

/// One run, as a script drives it. A script draws no fault until it asks for them.
#[derive(Debug)]
pub struct Run {
    pub sim: Sim<Node>,
    pub eyes: Eyes,
    pub seed: u64,
    faults_ended: bool,
}

pub type Script = fn(&mut Run) -> Result<(), Failure>;

impl Run {
    fn start(seed: u64, options: Options) -> Result<Self, Failure> {
        let mut eyes = Eyes::default();
        let sim = Sim::<Node>::start(seed, options, &mut eyes)?;
        Ok(Self {
            sim,
            eyes,
            seed,
            faults_ended: false,
        })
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

    pub fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    /// All the work there is, with no time passing and no fault drawn.
    pub fn settle(&mut self) -> Result<(), Failure> {
        self.sim.drive(&mut self.eyes, |_| true, |_| false).map(|_| ())
    }

    pub fn pass(&mut self, ms: u64, nodes: &[u64]) -> Result<(), Failure> {
        self.sim.pass(ms, nodes, &mut self.eyes)
    }

    /// The caller of this body has heard, if it has, and its call is off the list.
    pub fn heard_of(&mut self, body: &[u8]) -> Option<Event> {
        let at = self.eyes.calls.iter().position(|call| body_of(call) == Some(body))?;
        Some(self.eyes.calls.remove(at))
    }

    /// Ask, and wait for what the caller hears, as long as a lease if the work needs it.
    fn ask(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Event, Failure> {
        self.eyes.calls.retain(|call| body_of(call) != Some(body));
        self.sim.send(from, actor, body, &mut self.eyes)?;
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

    /// Ask each node up until the answer is one that settles it, the cluster going on between rounds. A script's own
    /// questions go through this, since a page that can't be served is asked again, as its outcome says to.
    fn around(&mut self, actor: &str, body: &[u8], settled: fn(&Event) -> bool) -> Result<Event, Failure> {
        for _ in 0..ROUNDS {
            for from in self.up() {
                let heard = self.ask(from, actor, body)?;
                if settled(&heard) {
                    return Ok(heard);
                }
            }
            if self.faults_ended {
                self.sim.quiet(&mut self.eyes)?;
            } else {
                let up = self.up();
                self.pass(PAST_ANY_LEASE_MS, &up)?;
            }
        }
        self.fail(format!(
            "{ROUNDS} rounds of the nodes up settled nothing asked of {actor}"
        ))
    }

    /// A move a script needs: it must commit, and this is where it did.
    pub fn moved(&mut self, actor: &str, body: &[u8]) -> Result<u64, Failure> {
        let settled = |heard: &Event| {
            matches!(
                heard.write_outcome(),
                Some(WriteOutcome::Committed { .. } | WriteOutcome::Refused { .. })
            )
        };
        let heard = self.around(actor, body, settled)?;
        match heard.write_outcome() {
            Some(WriteOutcome::Committed { receipt }) => Ok(receipt.position),
            other => self.fail(format!("a move a script needs on {actor} was told {other:?}")),
        }
    }

    /// What this reading is told, asked until it is told something that won't change by asking again.
    pub fn told(
        &mut self,
        reading: Reading<'_>,
        after: Option<HistoryCursor>,
        most: u64,
    ) -> Result<HistoryOutcome, Failure> {
        let settled = |heard: &Event| heard.history_outcome().is_some_and(|outcome| !outcome.retryable());
        let heard = self.around(reading.actor, &reading.body(after, most), settled)?;
        match heard.history_outcome() {
            Some(outcome) => Ok(outcome),
            None => self.fail(format!("{reading:?} ended in nothing")),
        }
    }

    /// A page a script needs.
    pub fn a_page(
        &mut self,
        reading: Reading<'_>,
        after: Option<HistoryCursor>,
        most: u64,
    ) -> Result<HistoryPage, Failure> {
        match self.told(reading, after, most)? {
            HistoryOutcome::Page(page) => Ok(page),
            other => self.fail(format!(
                "{} reads the history of the {} {} after {after:?}, and was told {other:?}",
                reading.who, reading.of, reading.id
            )),
        }
    }

    /// This caller is told no, and nothing of how far the log has come.
    pub fn refused(&mut self, reading: Reading<'_>, after: Option<HistoryCursor>, why: &str) -> Result<(), Failure> {
        match self.told(reading, after, 4)? {
            HistoryOutcome::Refused { .. } => Ok(()),
            other => self.fail(format!(
                "{} may read nothing of the {} {} ({why}), and after {after:?} was told {other:?}",
                reading.who, reading.of, reading.id
            )),
        }
    }

    /// Every page of this record's history, from the first until it says there are no more.
    pub fn walk(&mut self, reading: Reading<'_>, most: u64) -> Result<Vec<HistoryPage>, Failure> {
        let mut pages = vec![self.a_page(reading, None, most)?];
        let longest = self.log_of(reading.actor)?.len();
        for _ in 0..=longest {
            let Some(next) = pages.last().and_then(|page| page.next) else {
                return Ok(pages);
            };
            pages.push(self.a_page(reading, Some(next), most)?);
        }
        self.fail(format!(
            "{} walked {} pages of a log of {longest} moves, and the pages still go on",
            reading.who,
            pages.len()
        ))
    }

    /// This actor's log, as its holder has it now.
    pub fn log_of(&self, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
        let world = self.sim.world();
        let mut longest: Vec<CommitRecord> = vec![];
        for node in world.nodes().iter().filter(|node| node.ready(actor)) {
            let Ok(Some(rows)) = node.rows(actor, LOG_PREFIX) else {
                continue;
            };
            let read: Result<Vec<_>, _> = rows.iter().map(|(_, row)| CommitRecord::from_row(row)).collect();
            match read {
                Ok(commits) if commits.len() > longest.len() => longest = commits,
                Ok(_) => {}
                Err(why) => return self.fail(format!("a row of {actor}'s log does not read: {why:?}")),
            }
        }
        Ok(longest)
    }

    /// These pages hold exactly what this log's commits wrote of this record from this position on, and each move's
    /// fields as that move left them, as far as this caller may read them. No more, no less, and nothing else.
    pub fn hold_the_log(
        &self,
        reading: Reading<'_>,
        pages: &[HistoryPage],
        log: &[CommitRecord],
        from: u64,
    ) -> Result<(), Failure> {
        let written = |commit: &CommitRecord| {
            let of_it = |one: &&temper_kernel::commit::WrittenRecord| {
                one.record == name(reading.of) && one.id.as_str() == reading.id
            };
            commit.written.iter().find(of_it).map(|one| one.fields.clone())
        };
        let wanted: Vec<_> = log
            .iter()
            .filter(|commit| commit.position >= from)
            .filter_map(|commit| written(commit).map(|fields| (commit, fields)))
            .collect();
        let got: Vec<_> = pages.iter().flat_map(|page| &page.moves).collect();
        let wanted_at: Vec<u64> = wanted.iter().map(|(commit, _)| commit.position).collect();
        let got_at: Vec<u64> = got.iter().map(|one| one.position).collect();
        if wanted_at != got_at {
            return self.fail(format!(
                "{}'s pages of the {} {} hold the moves at {got_at:?}, and from {from} on its log's are at {wanted_at:?}",
                reading.who, reading.of, reading.id
            ));
        }
        let may = fields_for(reading.who, reading.of).flatten();
        for ((commit, fields), one) in wanted.iter().zip(got) {
            let mut fields = fields.clone();
            if let Some(may) = &may {
                fields.retain(|field, _| may.contains(field.as_str()));
            }
            if one.action != commit.action || one.time != commit.commit_time || one.fields != fields {
                return self.fail(format!(
                    "{}'s page says of the move at {}: {one:?}, and its log holds {:?} at {:?} leaving {fields:?}",
                    reading.who, commit.position, commit.action, commit.commit_time
                ));
            }
        }
        Ok(())
    }

    /// Faults, for the rest of this run. They end for what comes after.
    pub fn end_faults(&mut self) -> Result<(), Failure> {
        self.sim.quiet(&mut self.eyes)?;
        self.faults_ended = true;
        Ok(())
    }

    /// An order's owner changes under the seed's workload and faults. Every page is judged as it comes. Then the log
    /// settles what could not be said at the time: no page Ann heard was decided at or past the transfer, none Bob heard
    /// was decided before it, and each move any page held is the one the log holds at that position.
    pub fn under_faults(&mut self) -> Result<(), Failure> {
        self.moved(DRAWN, &open(DRAWN))?;
        self.eyes.drawing = Some(DRAWN.to_owned());
        self.sim.run(&mut self.eyes)?;
        self.eyes.drawing = None;
        self.end_faults()?;
        let transferred = self.moved(DRAWN, &transfer(DRAWN))?;
        self.settle()?;
        let log = self.log_of(DRAWN)?;
        for kept in self.eyes.kept.clone().iter().filter(|kept| kept.actor == DRAWN) {
            let decided = kept.page.reflects.position;
            let at_or_past = decided.is_some_and(|decided| decided >= transferred);
            if (kept.who == ANN && at_or_past) || (kept.who == BOB && !at_or_past) {
                return self.fail(format!(
                    "{} heard a page decided at {decided:?}, and the owner changed at {transferred}",
                    kept.who
                ));
            }
            for one in &kept.page.moves {
                let held = log.iter().find(|commit| commit.position == one.position);
                if held.is_none_or(|commit| commit.action != one.action || commit.commit_time != one.time) {
                    return self.fail(format!("a page held {one:?}, and the log holds {held:?}"));
                }
            }
        }
        self.refused(Reading::of_order(ANN, DRAWN), None, "the order is Bob's now")?;
        for who in [BOB, CLERK] {
            let reading = Reading::of_order(who, DRAWN);
            let pages = self.walk(reading, 5)?;
            let log = self.log_of(DRAWN)?;
            self.hold_the_log(reading, &pages, &log, 0)?;
        }
        Ok(())
    }
}

/// A script on one run, under the seed's faults when it asks for them.
pub fn scripted(seed: u64, script: Script) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    };
    let mut run = match Run::start(seed, options) {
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
