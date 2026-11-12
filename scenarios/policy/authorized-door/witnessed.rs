//! What the scenarios of a door's value share (S-AUTH-04): an order and its lines in one actor, the real engine over
//! their statements, and that engine's answers kept beside it, so a scenario can hold a commit to what the door let
//! through for it.
//!
//! A person may open an order, retag it, add a line, arm a reminder, leave an intent and send a message. Adding a line
//! whose tag is `BANNED` is forbidden, and what reads that is the line's own record, so the parent's value says nothing
//! of it: a move has to ask of each record it writes. Nothing names what the reminder fires, what the intent runs, what
//! the message asks, or a caller of any other kind, so each of those refused leaves its row and writes nothing. A
//! person may also make an intent, a message and that message's answer of their own, and only a person, so those commit
//! only as who asked for them (S-AUTH-07).
//!
//! [`Heard`] holds every view of every log to this: a commit that wrote a record at a position wrote it under a value the
//! real engine gave for that record at that position, and no line it wrote is one a statement forbids.
use std::collections::BTreeSet;
use std::sync::Mutex;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitRecord, DoorOfNothing, MoveReply, MoveRequest, RefusedFor, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::policy::{
    ChangeRequest, DecidedBy, PartRequest, PolicyAnswer, PolicyDoor, PolicyRequest, ReadAnswer, ReadRequest,
};
use temper_policy::CedarDoor;
use temper_sim::{Event, NodeView, Request, Scenario, Schedule, World};
use temper_step::TransitionTable;
use temper_step::authorized::{Authorized, NotAuthorized, WriteRecord};

pub const ORDER: &str = "Order";
pub const LINE: &str = "Line";
/// What a line's tag may not be.
pub const BANNED: &str = "banned";
pub const FINE: &str = "fine";
/// What a follow-on a statement permits leaves behind it.
pub const FOLLOWED: &str = "followed";
/// How long after the move that arms it a reminder comes due.
pub const REMINDER_MS: i128 = 2_000;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// The node a script asks from.
pub const ASKS_FROM: u64 = 1;
/// The order a message goes to, which a script opens first.
pub const TOLD: &str = "order-told";
const TAG: &str = "tag";
const STATUS: &str = "status";
const ORDERS: [&str; 3] = ["order-0", "order-1", "order-2"];

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

/// The actor a node's door names for this order, as it names every actor and as a message to it is sent: by its type and
/// id (S-WORK-05, DST-FINDINGS 129). The script and the workload ask an order there, so its moves and the messages it
/// hears land in one actor.
pub fn at_the_door(order: &str) -> String {
    name_at_the_door(&name(ORDER), order)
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

fn record(called: &str, parent: Option<&str>) -> Record {
    let statuses = Type::Sum([(name("Open"), None), (name("Pinned"), None)].into());
    Record {
        name: name(called),
        fields: vec![field(STATUS, statuses), field(TAG, Type::Text)],
        status: name(STATUS),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn to_status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn action(called: &str, sources: Sources, keys: &[&str], effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    let keys = keys.iter().map(|key| InputKey {
        name: name(key),
        ty: Type::Text,
        source: InputSource::Caller,
    });
    Action {
        name: name(called),
        record: name(ORDER),
        sources,
        input: InputSchema { keys: keys.collect() },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn set(on: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(on),
        value,
    }
}

/// The app of these scenarios.
pub fn app() -> App {
    let open = || Sources::Statuses([name("Open")].into_iter().collect());
    let tagged = || Expr::Input(name(TAG));
    let spawn = Effect::Spawn {
        record: name(LINE),
        id: Expr::Binary(
            BinaryOp::ChildId,
            Box::new(Expr::This),
            Box::new(Expr::Input(name("line"))),
        ),
        fields: [(name(STATUS), to_status("Open")), (name(TAG), tagged())].into(),
    };
    let arm = FollowOn::ArmTimer {
        timer: name("reminder"),
        input: Default::default(),
    };
    let later = FollowOn::Intent {
        action: name("OrderSettle"),
        on: Target::This,
        input: Default::default(),
    };
    let tell = FollowOn::Message {
        record: name(ORDER),
        action: name("OrderTold"),
        to: Expr::Literal(Value::Id {
            record: name(ORDER),
            id: OpaqueId::new(TOLD.to_owned()),
        }),
        input: Default::default(),
        paths: OutcomePaths::default(),
    };
    let settled = FollowOn::Intent {
        action: name("OrderSettled"),
        on: Target::This,
        input: Default::default(),
    };
    let told = FollowOn::Message {
        record: name(ORDER),
        action: name("OrderToldAllowed"),
        to: Expr::Literal(Value::Id {
            record: name(ORDER),
            id: OpaqueId::new(TOLD.to_owned()),
        }),
        input: Default::default(),
        paths: OutcomePaths {
            applied: Some(name("OrderHeardBack")),
            ..OutcomePaths::default()
        },
    };
    let moves = |actions: &[&str]| What::Moves {
        record: RecordRef(name(ORDER)),
        actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
    };
    let read_tag = Expr::Field {
        of: Box::new(Expr::This),
        record: name(ORDER),
        field: name(TAG),
    };
    App {
        records: vec![record(ORDER, None), record(LINE, Some(ORDER))],
        actions: vec![
            action(
                "OrderOpen",
                Sources::Absent,
                &[TAG],
                vec![set(STATUS, to_status("Open")), set(TAG, tagged())],
                vec![],
            ),
            action("OrderRetag", open(), &[TAG], vec![set(TAG, tagged())], vec![]),
            action("OrderAddLine", open(), &[TAG, "line"], vec![spawn], vec![]),
            action(
                "OrderArm",
                open(),
                &[],
                vec![set(TAG, Expr::Literal(Value::Text(FINE.into())))],
                vec![arm],
            ),
            action(
                "OrderRemind",
                open(),
                &[],
                vec![set(STATUS, to_status("Pinned"))],
                vec![],
            ),
            action(
                "OrderLater",
                open(),
                &[],
                vec![set(TAG, Expr::Literal(Value::Text(FINE.into())))],
                vec![later],
            ),
            action(
                "OrderSettle",
                open(),
                &[],
                vec![set(STATUS, to_status("Pinned"))],
                vec![],
            ),
            action(
                "OrderTell",
                open(),
                &[],
                vec![set(TAG, Expr::Literal(Value::Text(FINE.into())))],
                vec![tell],
            ),
            action("OrderTold", open(), &[], vec![set(STATUS, to_status("Pinned"))], vec![]),
            action("OrderLaterAllowed", open(), &[], vec![], vec![settled]),
            action(
                "OrderSettled",
                open(),
                &[],
                vec![set(TAG, Expr::Literal(Value::Text(FOLLOWED.into())))],
                vec![],
            ),
            action("OrderTellAllowed", open(), &[], vec![], vec![told]),
            action(
                "OrderToldAllowed",
                open(),
                &[],
                vec![set(TAG, Expr::Literal(Value::Text(FOLLOWED.into())))],
                vec![],
            ),
            action(
                "OrderHeardBack",
                open(),
                &[],
                vec![set(TAG, Expr::Literal(Value::Text(FOLLOWED.into())))],
                vec![],
            ),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::Person),
                    what: moves(&[
                        "OrderOpen",
                        "OrderRetag",
                        "OrderAddLine",
                        "OrderArm",
                        "OrderLater",
                        "OrderTell",
                        "OrderLaterAllowed",
                        "OrderSettled",
                        "OrderTellAllowed",
                        "OrderToldAllowed",
                        "OrderHeardBack",
                    ]),
                    condition: None,
                },
                Statement {
                    decision: Decision::Forbid,
                    who: Who::Caller(CallerKind::Person),
                    what: moves(&["OrderAddLine"]),
                    condition: Some(Expr::Binary(
                        BinaryOp::Equal,
                        Box::new(read_tag),
                        Box::new(Expr::Literal(Value::Text(BANNED.into()))),
                    )),
                },
            ],
        },
        rules: vec![],
        timers: vec![Timer {
            name: name("reminder"),
            record: name(ORDER),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(REMINDER_MS))),
            },
            fires: name("OrderRemind"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

pub fn table() -> TransitionTable {
    TransitionTable::new(app())
}

pub fn serving() -> Serving {
    Serving {
        bundle: "bundle-of-orders".to_owned(),
        control_position: 0,
    }
}

/// What the real engine said yes to in this run: a record, its id and a position. One run is one process, on one thread.
static LET_THROUGH: Mutex<BTreeSet<(String, String, u64)>> = Mutex::new(BTreeSet::new());

fn let_through(record: &str, id: &str, position: u64) -> bool {
    let held = LET_THROUGH.lock().expect("one thread holds this");
    held.contains(&(record.to_owned(), id.to_owned(), position))
}

/// The real engine over this app's statements, and what it said yes to, kept. It decides everything itself.
#[derive(Debug)]
pub struct Witness(pub CedarDoor);

impl Witness {
    pub fn over_the_app() -> Self {
        Self(CedarDoor::new(&app(), POLICY_WORK.value()))
    }
}

impl PolicyDoor for Witness {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        self.0.decide(request)
    }
    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        let answer = self.0.authorize(request, position);
        if answer.is_ok() {
            let mut held = LET_THROUGH.lock().expect("one thread holds this");
            let (record, id) = (&request.resource.record, &request.resource.id);
            held.insert((record.as_str().to_owned(), id.as_str().to_owned(), position));
        }
        answer
    }
    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy {
        self.0.decided_by(request)
    }
    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        self.0.readable(request)
    }
    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.0.read_decided_by(request)
    }
    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        self.0.part_readable(request)
    }
    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer {
        self.0.change_permitted(request)
    }
    /// The real engine's, which writes nothing, so nothing here needs keeping.
    fn of_nothing(&self) -> DoorOfNothing<'_> {
        self.0.of_nothing()
    }
}

/// A caller of this kind, as the door would verify one.
pub fn caller(kind: CallerKind) -> Principal {
    let behind = matches!(kind, CallerKind::Person | CallerKind::AgentForPerson);
    let person = behind.then(|| OpaqueId::new("person-1".to_owned()));
    Principal::verified(kind, OpaqueId::new(format!("{kind:?}-1")), person)
}

/// A move of this action on this order, under this key.
pub fn move_request((called, order, kind): (&str, &str, CallerKind), input: &[(&str, &str)], key: &str) -> MoveRequest {
    MoveRequest {
        set: name(ORDER),
        action: name(called),
        record: OpaqueId::new(order.to_owned()),
        input: input
            .iter()
            .map(|(key, value)| ((*key).to_owned(), Value::Text((*value).into())))
            .collect(),
        principal: caller(kind),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    }
}

/// The same, in the form a machine takes.
pub fn move_body(asked: (&str, &str, CallerKind), input: &[(&str, &str)], key: &str) -> Result<Vec<u8>, String> {
    move_request(asked, input, key)
        .to_bytes()
        .map_err(|why| format!("a move has no form: {why:?}"))
}

/// What every scenario here holds of every view of every log, and what a script hears.
#[derive(Debug, Default)]
pub struct Heard {
    /// The seed's workload is on from here.
    pub working: bool,
    keys: u64,
    unread: BTreeSet<(u64, String)>,
    /// Kernel moves the door refused, as an actor and the action.
    pub refused_moves: BTreeSet<(String, String)>,
    /// Moves that wrote a record, as an actor and the action.
    pub written_moves: BTreeSet<(String, String)>,
    /// Commits that wrote records, which says the rule read something.
    pub read_writes: u64,
}

impl Heard {
    pub fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    fn hold_log(&mut self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row does not read: {why:?}", node.id()))?;
            self.hold_commit(node, actor, &commit)?;
        }
        Ok(true)
    }

    fn hold_commit(&mut self, node: &NodeView<'_>, actor: &str, commit: &CommitRecord) -> Result<(), String> {
        if commit.refused.is_some() {
            self.refused_moves
                .insert((actor.to_owned(), commit.action.as_str().to_owned()));
        }
        let at = commit.position;
        // No one a run asks as is the platform, so no move of the app's runs as it.
        if commit.principal.kind() == CallerKind::Platform
            && table().app().action(&name(ORDER), &commit.action).is_some()
        {
            return Err(format!(
                "{actor} on node {} at position {at}: {} ran as the platform, and no one asked as the platform",
                node.id(),
                commit.action.as_str()
            ));
        }
        if !commit.written.is_empty() {
            self.written_moves
                .insert((actor.to_owned(), commit.action.as_str().to_owned()));
        }
        for one in &commit.written {
            self.read_writes += 1;
            let (record, id) = (one.record.as_str(), one.id.as_str());
            if !let_through(record, id, at) {
                return Err(format!(
                    "{actor} on node {}: position {at} wrote {record} {id}, and the door let no such write through \
                     for that position",
                    node.id()
                ));
            }
            if record == LINE && one.fields.get(&name(TAG)) == Some(&Value::Text(BANNED.into())) {
                return Err(format!(
                    "{actor} on node {}: position {at} wrote a line a statement forbids",
                    node.id()
                ));
            }
        }
        Ok(())
    }
}

impl Scenario for Heard {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        let order = ORDERS[rng.choose(ORDERS.len())];
        let tag = if rng.choose(3) == 0 { BANNED } else { FINE };
        let line = format!("line-{}", rng.choose(4));
        let kind = if rng.choose(5) == 0 {
            CallerKind::Anonymous
        } else {
            CallerKind::Person
        };
        let key = self.key();
        let body = match rng.choose(8) {
            0 => move_body(("OrderOpen", order, kind), &[(TAG, tag)], &key),
            1 => move_body(("OrderRetag", order, kind), &[(TAG, FINE)], &key),
            2 => move_body(("OrderAddLine", order, kind), &[(TAG, tag), ("line", &line)], &key),
            3 => move_body(("OrderLater", order, kind), &[], &key),
            4 => move_body(("OrderTell", order, kind), &[], &key),
            5 => move_body(("OrderLaterAllowed", order, kind), &[], &key),
            6 => move_body(("OrderTellAllowed", order, kind), &[], &key),
            _ => move_body(("OrderArm", order, kind), &[], &key),
        };
        Some(Request {
            actor: at_the_door(order),
            body: body.ok()?,
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone())) && self.hold_log(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
}

/// What a reply says of a move, for a script.
pub fn refused_for(reply: &[u8]) -> Option<RefusedFor> {
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Refused { reason }) => Some(reason),
        _ => None,
    }
}
