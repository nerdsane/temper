//! `checks/49-one-authorizer`, through the one authorizer: what the step computes is written only with an `Authorized` value for
//! each record it wrote, each bound to that record and to the position the commit fills, and an answer that is not a
//! permit stops the whole move. A whole app, the one step and the production policy engine.
use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputSchema, ServerValues};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::commit::written_records;
use temper_kernel::policy::{Authority, Authorizer, PolicyRequest};
use temper_policy::CedarAuthorizer;
use temper_step::authorized::{Authorized, NotAuthorized, PolicySide, WriteAsked, WriteRecord, authorize};
use temper_step::{ActorRecords, Move, Moved, StepOutcome, TransitionTable, step};

const ORDER: &str = "Order";
const LINE: &str = "Line";
const OPEN: &str = "Open";
const ADD_LINE: &str = "AddLine";
const BANNED: &str = "Banned";
const THE_ORDER: &str = "order-1";
const THE_LINE: &str = "line-1";
const POSITION: u64 = 7;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn opaque(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn status_is(variant: &str) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(variant),
            payload: None,
        },
    }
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
    Record {
        name: name(called),
        fields: vec![field("status", Type::Sum([(name("Live"), None)].into()))],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(ORDER),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn app() -> App {
    let live = || Sources::Statuses([name("Live")].into_iter().collect());
    let spawn = Effect::Spawn {
        record: name(LINE),
        id: Expr::Literal(Value::Id {
            record: name(LINE),
            id: opaque(THE_LINE),
        }),
        fields: [(
            name("status"),
            Expr::Variant {
                name: name("Live"),
                payload: None,
            },
        )]
        .into_iter()
        .collect(),
    };
    App {
        records: vec![record(ORDER, None), record(LINE, Some(ORDER))],
        actions: vec![
            action(OPEN, Sources::Absent, vec![status_is("Live")]),
            action(ADD_LINE, live(), vec![spawn]),
            action(BANNED, live(), vec![]),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Moves {
                    record: RecordRef(name(ORDER)),
                    actions: vec![ActionRef(name(OPEN)), ActionRef(name(ADD_LINE))],
                },
                condition: None,
            }],
        },
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

fn one_move(called: &str, who: &Principal) -> Result<Move, String> {
    let server = ServerValues {
        principal: who.clone(),
        commit_time: Time(Int::from_i128(1)),
        stored_bytes: None,
    };
    let input = InputSchema { keys: vec![] }
        .check_request(&[], &server)
        .map_err(|why| format!("{why:?}"))?;
    Ok(Move {
        set: name(ORDER),
        action: name(called),
        record: opaque(THE_ORDER),
        input,
        now: Time(Int::from_i128(1)),
        principal: who.clone(),
        cause: Cause::Request,
    })
}

fn stepped(table: &TransitionTable, on: &ActorRecords, one: &Move) -> Result<Moved, String> {
    match step(table, on, one) {
        StepOutcome::Applied(moved) => Ok(moved),
        StepOutcome::Refused(refused) => Err(format!("the step refused {}: {:?}", one.action.as_str(), refused.refusal)),
    }
}

/// The production engine, as a machine holds it.
struct WritePolicy(CedarAuthorizer);

impl PolicySide for WritePolicy {
    fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        let request = PolicyRequest::for_write(asked, &Authority::default());
        self.0.authorize(&request, asked.position)
    }
}

/// The production engine, asked of the position after the one the step asks of.
struct AnotherPosition(WritePolicy);

impl PolicySide for AnotherPosition {
    fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        let request = PolicyRequest::for_write(asked, &Authority::default());
        self.0.0.authorize(&request, asked.position + 1)
    }
}

fn checks(broken: &mut Vec<String>) -> Result<(), String> {
    let app = app();
    let authorizer = WritePolicy(CedarAuthorizer::new(&app, POLICY_WORK.value()));
    let table = TransitionTable::new(app);
    let person = Principal::verified(CallerKind::Person, opaque("someone"), Some(opaque("someone")));
    let nobody = Principal::verified(CallerKind::Anonymous, opaque("nobody"), None);
    let empty = ActorRecords::new();

    // A first move: one value, bound to the record it makes and to the position.
    let open = one_move(OPEN, &person)?;
    let opened = stepped(&table, &empty, &open)?;
    let next = opened.next_records().clone();
    match authorize(opened, &empty, &open, POSITION, &authorizer) {
        Ok(authorized) => {
            let written = written_records(&authorized).map_err(|why| format!("{why:?}"))?;
            if written.len() != 1 || authorized.each().len() != 1 {
                broken.push(format!("a first move wrote {written:?} under {:?}", authorized.each()));
            }
            let bound = authorized.each().first().is_some_and(|one| {
                one.record().as_str() == ORDER && one.id().as_str() == THE_ORDER && one.position() == POSITION
            });
            if !bound {
                broken.push(format!("a first move's value is bound to {:?}", authorized.each()));
            }
            // Bound to the position it was asked for, which is what a commit compares with its own.
            if authorized.position() != POSITION {
                broken.push(format!("a move asked at {POSITION} is held for {}", authorized.position()));
            }
        }
        Err(why) => broken.push(format!("a permitted first move stopped at the authorizer: {why:?}")),
    }

    // A value bound to anything but what was asked stops the move, as a value for another position would.
    let opened = stepped(&table, &empty, &open)?;
    let another_position = AnotherPosition(WritePolicy(CedarAuthorizer::new(table.app(), POLICY_WORK.value())));
    if authorize(opened, &empty, &open, POSITION, &another_position).is_ok() {
        broken.push("a value for one position let through a move at another".to_owned());
    }

    // One value for each record a move writes, a child it spawns among them.
    let add = one_move(ADD_LINE, &person)?;
    let added = stepped(&table, &next, &add)?;
    let wrote = added.written().len();
    if wrote != 2 {
        return Err(format!("the spawning move wrote {wrote} records, where this means two"));
    }
    match authorize(added, &next, &add, POSITION, &authorizer) {
        Ok(authorized) => {
            let names: Vec<(&str, &str)> = authorized
                .each()
                .iter()
                .map(|one| (one.record().as_str(), one.id().as_str()))
                .collect();
            if authorized.each().len() != wrote || !names.contains(&(LINE, THE_LINE)) {
                broken.push(format!("a move that wrote {wrote} records holds values for {names:?}"));
            }
        }
        Err(why) => broken.push(format!("a permitted move with a child stopped at the authorizer: {why:?}")),
    }

    // Anything but a permit stops the whole move, whoever asks and whatever they ask.
    let banned = one_move(BANNED, &person)?;
    let not_permitted = stepped(&table, &next, &banned)?;
    if authorize(not_permitted, &next, &banned, POSITION, &authorizer) != Err(NotAuthorized::Refused) {
        broken.push("a move no statement permits got past the authorizer".to_owned());
    }
    let anonymous = one_move(ADD_LINE, &nobody)?;
    let not_permitted = stepped(&table, &next, &anonymous)?;
    if authorize(not_permitted, &next, &anonymous, POSITION, &authorizer) != Err(NotAuthorized::Refused) {
        broken.push("a caller no statement names got past the authorizer".to_owned());
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(why) = checks(&mut broken) {
        eprintln!("one-authorizer: {why}");
        return ExitCode::from(2);
    }
    for finding in &broken {
        println!("one-authorizer: {finding}");
    }
    if broken.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
