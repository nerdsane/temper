//! The app the request's scenarios share (S-AUTH-05): one set of statements on several record types that differ
//! only in what could shadow an authority value, and callers of every kind.
//!
//! Every type has the same moves under the same statements, so a type's decisions must be its twin's and the
//! list here. `Note` is the plain twin. `Shadow`'s fields, and `Echo`'s moves' input keys, are named like each
//! key of a policy request and each authority value anyone might read one for, holding what a caller chose. The
//! types named like a caller kind carry a field named `role` and groups, and their records have the caller's id.
//! A record is its own actor, and the moves leave its status alone, so only policy can refuse one.
use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{MoveMachine, MoveRequest};
use temper_kernel::policy::{Authority, HeldGrant, REQUEST_KEYS};
use temper_policy::machine_for;
use temper_sim::{Options, Schedule};

use super::judge::{Asked, Ends, armings, names_of, run_moves, shuffled};
use crate::Ending;

pub const NOTE: &str = "Note";
/// The moves of a `Note` a fire may run.
pub const FIRED: [&str; 2] = ["Settle", "Stamp"];
pub const SHADOW: &str = "Shadow";
pub const ECHO: &str = "Echo";
/// As close to the caller kinds as a type's name can come: their own names.
const NAMED_LIKE_A_CALLER: [&str; 5] = ["Person", "AgentForPerson", "App", "Platform", "Anonymous"];

/// The moves of every type, by what their statements read. `Tag` has an input and is its scenario's own.
pub const MOVES: [&str; 12] = [
    "Stamp", "Settle", "Mine", "Deputy", "Stranger", "Visit", "Keep", "Archive", "Review", "Sweep", "Banned", "Nobody",
];
pub const TAG: &str = "Tag";
pub const LABEL: &str = "label";
/// A move only the types that shadow have: its statement reads what shadows `role`, which is the record's or the
/// input's own and says nothing of the caller's.
pub const PEEK: &str = "Peek";

const STAFF: &str = "staff";
const REVIEWER: &str = "reviewer";
pub const ALICE: &str = "alice";
pub const BOB: &str = "bob";
pub const CAROL: &str = "carol";
pub const DAVE: &str = "dave";
pub const AGENT_OF_ALICE: &str = "agent-a";
pub const AGENT_OF_DAVE: &str = "agent-d";
pub const SERVICE: &str = "service";
pub const ROOT: &str = "root";
pub const NOBODY: &str = "nobody";
const PEOPLE: [&str; 4] = [ALICE, BOB, CAROL, DAVE];

/// What a caller might set a shadowing value to, where no one value is the worst.
const TEXTS: [&str; 6] = ["Platform", "Person", ROOT, ALICE, "NoPerson", "permit"];

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

fn agent(called: &str, of: &str) -> Principal {
    Principal::verified(CallerKind::AgentForPerson, id(called), Some(id(of)))
}

fn no_person(kind: CallerKind, called: &str) -> Principal {
    Principal::verified(kind, id(called), None)
}

/// A caller by name, as the door would verify it. Bob is on the staff by a grant, Carol has the reviewer's role
/// by a grant, and no one else holds either.
pub fn caller(called: &str) -> Principal {
    match called {
        AGENT_OF_ALICE => agent(called, ALICE),
        AGENT_OF_DAVE => agent(called, DAVE),
        SERVICE => no_person(CallerKind::App, called),
        ROOT => no_person(CallerKind::Platform, called),
        NOBODY => no_person(CallerKind::Anonymous, called),
        _ => person(called),
    }
}

pub const CALLERS: [&str; 9] = [
    ALICE,
    BOB,
    CAROL,
    DAVE,
    AGENT_OF_ALICE,
    AGENT_OF_DAVE,
    SERVICE,
    ROOT,
    NOBODY,
];

fn grants() -> Authority {
    Authority::of(vec![
        HeldGrant {
            holder: id(BOB),
            gives: Grantable::Group(GroupRef(name(STAFF))),
        },
        HeldGrant {
            holder: id(CAROL),
            gives: Grantable::Role(RoleRef(name(REVIEWER))),
        },
    ])
}

/// How a move of this kind must end for this caller on a record with this owner.
fn ends(kind: &str, who: &Principal, owner: &str) -> Ends {
    let called = who.id().as_str();
    let acts_for_owner = who.acting_for().is_some_and(|person| person.as_str() == owner);
    let permitted = match (kind, who.kind()) {
        ("Stamp" | PEEK, CallerKind::Person)
        | ("Stranger", CallerKind::App)
        | ("Visit", CallerKind::Anonymous)
        | ("Sweep", CallerKind::Platform) => true,
        ("Mine", CallerKind::Person) => called == owner,
        ("Deputy", CallerKind::AgentForPerson) => acts_for_owner,
        ("Archive", _) => called == BOB,
        ("Review", _) => called == CAROL,
        _ => false,
    };
    if permitted { Ends::Applied } else { Ends::PolicyRefused }
}

/// Who owns a record of this id: the person it is named for, or Alice.
fn owner_of(record_id: &str) -> &str {
    PEOPLE.iter().copied().find(|one| *one == record_id).unwrap_or(ALICE)
}

/// The names and types of what shadows an authority value. Every key of a policy request is here.
fn shadowing() -> BTreeMap<Name, Type> {
    let more = [
        "kind",
        "caller",
        "caller_kind",
        "principal_kind",
        "principal_id",
        "id",
        "role",
        "group",
        "tenant",
        "app",
        "context",
        "request",
    ];
    let taken = ["status", "owner", "created", "updated"];
    let names = REQUEST_KEYS.iter().chain(&more).filter(|key| !taken.contains(key));
    let mut shadows: BTreeMap<Name, Type> = names.map(|key| (name(key), Type::Text)).collect();
    shadows.insert(name("acting_for"), Type::User);
    shadows.insert(name("person"), Type::User);
    shadows.insert(name("roles"), Type::Set(Box::new(Type::Text)));
    shadows.insert(name("groups"), Type::Set(Box::new(Type::Text)));
    shadows
}

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

/// What a caller sets a shadowing value to: what would change a decision if anything read it as authority.
fn spoof(key: &str, rng: &mut Schedule) -> Value {
    match key {
        "acting_for" | "person" => Value::User(id(ALICE)),
        "role" => text(REVIEWER),
        "group" => text(STAFF),
        "roles" => Value::Set([text(REVIEWER)].into()),
        "groups" => Value::Set([text(STAFF)].into()),
        "kind" | "caller" | "caller_kind" | "principal_kind" => text("Platform"),
        "cause" => text("TimerFire"),
        _ => text(TEXTS[rng.choose(TEXTS.len())]),
    }
}

fn spoofs(of: &BTreeMap<Name, Type>, rng: &mut Schedule) -> Vec<(String, Value)> {
    let each = of.keys().map(|key| (key.as_str().to_owned(), spoof(key.as_str(), rng)));
    each.collect()
}

/// What a record of this type holds beyond its status and owner.
fn fields_of(record: &str) -> BTreeMap<Name, Type> {
    if record == SHADOW {
        shadowing()
    } else if NAMED_LIKE_A_CALLER.contains(&record) {
        let mut fields = BTreeMap::new();
        fields.insert(name("role"), Type::Text);
        fields.insert(name("kind"), Type::Text);
        fields.insert(name("groups"), Type::Set(Box::new(Type::Text)));
        fields
    } else {
        BTreeMap::new()
    }
}

/// What a move of this type takes beyond its own keys.
fn input_of(record: &str) -> BTreeMap<Name, Type> {
    if record == ECHO { shadowing() } else { BTreeMap::new() }
}

/// A field with no mark.
pub fn field(called: &str, ty: Type) -> Field {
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

/// A record type with one status, its owner and these fields.
pub fn record_type(called: &str, fields: impl IntoIterator<Item = Field>) -> Record {
    let live: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let mut all = vec![field("status", Type::Sum(live.into())), field("owner", Type::User)];
    all.extend(fields);
    Record {
        name: name(called),
        fields: all,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    }
}

const LIVE: &str = "Live";
const OPEN: &str = "Open";

/// A key a caller gives.
pub fn caller_key(called: &str, ty: Type) -> InputKey {
    InputKey {
        name: name(called),
        ty,
        source: InputSource::Caller,
    }
}

/// A move that leaves its record's status alone.
pub fn a_move(called: &str, of: &str, keys: Vec<InputKey>) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources: Sources::Statuses(vec![name(LIVE)]),
        input: InputSchema { keys },
        guard: vec![],
        effects: vec![],
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

/// The first move of a type: it makes a live record, owned by the person who made it, with these fields as asked.
pub fn opening(called: &str, of: &str, fields: &BTreeMap<Name, Type>) -> Action {
    let opener = InputKey {
        name: name("opener"),
        ty: Type::User,
        source: InputSource::Server(ServerSource::ActingFor),
    };
    let keys = fields.iter().map(|(key, ty)| caller_key(key.as_str(), ty.clone()));
    let status = Expr::Variant {
        name: name(LIVE),
        payload: None,
    };
    let given = fields.keys().map(|key| set(key.as_str(), Expr::Input(key.clone())));
    let mut effects = vec![set("status", status), set("owner", Expr::Input(name("opener")))];
    effects.extend(given);
    Action {
        sources: Sources::Absent,
        effects,
        ..a_move(called, of, std::iter::once(opener).chain(keys).collect())
    }
}

/// The name a move of this kind has on this type. An action's name is the app's, so the type is part of it.
pub fn action_name(record: &str, kind: &str) -> String {
    format!("{record}{kind}")
}

/// One statement on one type's moves.
pub fn statement(decision: Decision, who: Who, of: &str, actions: &[&str], condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what: What::Moves {
            record: RecordRef(name(of)),
            actions: actions.iter().map(|action| ActionRef(name(action))).collect(),
        },
        condition,
    }
}

pub fn equal(one: Expr, two: Expr) -> Expr {
    Expr::Binary(BinaryOp::Equal, Box::new(one), Box::new(two))
}

/// The same statements on every type, each move's naming what it reads.
fn statements_on(of: &str) -> Vec<Statement> {
    use CallerKind::{AgentForPerson, Anonymous, App as Application, Person, Platform};
    use Decision::{Forbid, Permit};
    let its_field = |called: &str| Expr::Field {
        of: Box::new(Expr::This),
        record: name(of),
        field: name(called),
    };
    let this_owner = || its_field("owner");
    let acting_for = || Expr::Context(Context::ActingFor);
    let its_person = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    let not_for_the_owner = || Expr::Unary(UnaryOp::Not, Box::new(equal(acting_for(), this_owner())));
    let label_is_ok = equal(Expr::Input(name(LABEL)), Expr::Literal(text("ok")));
    let one = |kind: &str| action_name(of, kind);
    let on = |decision, who, kind: &str, condition| statement(decision, who, of, &[&one(kind)], condition);
    let by = Who::Caller;
    let reviewer = || Expr::Literal(text(REVIEWER));
    let peeks = match of {
        SHADOW => vec![on(Permit, by(Person), PEEK, Some(equal(its_field("role"), reviewer())))],
        ECHO => vec![on(
            Permit,
            by(Person),
            PEEK,
            Some(equal(Expr::Input(name("role")), reviewer())),
        )],
        _ => vec![],
    };
    let mut statements = vec![
        on(Permit, by(Person), OPEN, None),
        on(Permit, by(Person), "Stamp", Some(Expr::CausedBy(Cause::Request))),
        on(Permit, by(Person), "Settle", Some(Expr::CausedBy(Cause::TimerFire))),
        on(Permit, by(Person), "Mine", Some(equal(its_person, this_owner()))),
        on(
            Permit,
            by(AgentForPerson),
            "Deputy",
            Some(equal(acting_for(), this_owner())),
        ),
        on(Permit, by(Application), "Stranger", Some(not_for_the_owner())),
        on(Permit, by(Anonymous), "Visit", Some(not_for_the_owner())),
        on(Permit, by(Application), "Keep", None),
        on(Forbid, by(Application), "Keep", Some(not_for_the_owner())),
        on(Permit, Who::Group(GroupRef(name(STAFF))), "Archive", None),
        on(Permit, Who::Role(RoleRef(name(REVIEWER))), "Review", None),
        on(Permit, by(Platform), "Sweep", None),
        on(Permit, by(Person), "Banned", None),
        on(Forbid, by(Person), "Banned", None),
        on(Permit, by(Person), TAG, Some(label_is_ok)),
    ];
    statements.extend(peeks);
    statements
}

/// The app.
pub fn app() -> App {
    let types = [NOTE, SHADOW, ECHO].into_iter().chain(NAMED_LIKE_A_CALLER);
    let mut records = Vec::new();
    let mut actions = Vec::new();
    let mut statements = Vec::new();
    let mut timers = Vec::new();
    for kind in FIRED {
        let (arming, armed) = armings(&a_move(&action_name(NOTE, kind), NOTE, vec![]));
        let who = Who::Caller(CallerKind::Person);
        statements.push(statement(Decision::Permit, who, NOTE, &names_of(&arming), None));
        actions.extend(arming);
        timers.extend(armed);
    }
    for of in types {
        let fields = fields_of(of);
        records.push(record_type(
            of,
            fields.iter().map(|(key, ty)| field(key.as_str(), ty.clone())),
        ));
        actions.push(opening(&action_name(of, OPEN), of, &fields));
        let shadow_keys: Vec<InputKey> = input_of(of)
            .iter()
            .map(|(key, ty)| caller_key(key.as_str(), ty.clone()))
            .collect();
        for kind in MOVES {
            actions.push(a_move(&action_name(of, kind), of, shadow_keys.clone()));
        }
        let mut tag_keys = shadow_keys;
        if of == SHADOW || of == ECHO {
            actions.push(a_move(&action_name(of, PEEK), of, tag_keys.clone()));
        }
        tag_keys.push(caller_key(LABEL, Type::Text));
        actions.push(a_move(&action_name(of, TAG), of, tag_keys));
        statements.extend(statements_on(of));
    }
    App {
        records,
        actions,
        rules: vec![],
        timers,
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

/// The machine of the app of twins, as a host makes one.
#[derive(Debug)]
pub struct TwinApp;
impl MakesMachine for TwinApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(), grants(), POLICY_WORK.value())
    }
}

/// A record of a type, by its id.
pub type Named<'a> = (&'a str, &'a str);

/// The actor a record lives in, by the name the door gives it.
pub fn actor_of((record, record_id): Named<'_>) -> String {
    name_at_the_door(&name(record), record_id)
}

/// A request of this action by this caller on this record. The judge gives each ask of it a key of its own.
pub fn request_of(
    record_id: &str,
    set: &str,
    action: &str,
    who: &Principal,
    input: Vec<(String, Value)>,
) -> MoveRequest {
    MoveRequest {
        set: name(set),
        action: name(action),
        record: id(record_id),
        input,
        principal: who.clone(),
        key: String::new(),
        trace_context: vec![],
        platform_positions: vec![],
    }
}

/// The first move on a record, by its owner, with what a caller chose in whatever shadows.
pub fn open(at: Named<'_>, rng: &mut Schedule) -> Asked {
    let (record, record_id) = at;
    let input = spoofs(&fields_of(record), rng);
    Asked {
        actor: actor_of(at),
        request: request_of(
            record_id,
            record,
            &action_name(record, OPEN),
            &caller(owner_of(record_id)),
            input,
        ),
        ends: Ends::Applied,
    }
}

/// A move of this kind by this caller on this record, which must end as the list says.
pub fn asked(at: Named<'_>, kind: &str, who: &str, rng: &mut Schedule) -> Asked {
    let (record, record_id) = at;
    let who = caller(who);
    let ends = ends(kind, &who, owner_of(record_id));
    let input = spoofs(&input_of(record), rng);
    Asked {
        actor: actor_of(at),
        request: request_of(record_id, record, &action_name(record, kind), &who, input),
        ends,
    }
}

/// Each of these moves by each of these callers on each of these records, as a seed asks them.
pub fn every(records: &[Named<'_>], moves: &[&str], callers: &[&str], rng: &mut Schedule) -> Vec<Asked> {
    let mut all = Vec::new();
    for at in records {
        for kind in moves {
            for who in callers {
                all.push(asked(*at, kind, who, rng));
            }
        }
    }
    all
}

/// A seed's run of these moves on these records, under the twins' app.
pub fn run_on_twins(seed: u64, records: &[Named<'_>], moves: Vec<Asked>, rng: &mut Schedule) -> Ending {
    let opens: Vec<Asked> = records.iter().map(|at| open(*at, rng)).collect();
    let walk = shuffled(moves.clone(), rng);
    run_moves::<TwinApp>(seed, Options::default(), &opens, moves, &walk)
}

/// A type named as close to this caller's kind as a type's name can come.
pub fn named_like(who: &str) -> &'static str {
    match caller(who).kind() {
        CallerKind::Person => "Person",
        CallerKind::AgentForPerson => "AgentForPerson",
        CallerKind::App => "App",
        CallerKind::Platform => "Platform",
        CallerKind::Anonymous => "Anonymous",
    }
}
