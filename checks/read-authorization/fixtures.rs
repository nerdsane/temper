//! `checks/49-read-authorization`, second half (S-READ-01): what must not compile doesn't, and the kernel machine under its one
//! authorizer does what the entry says, on a fixture app, with no mock.
//!
//! Compiled as a crate of its own would be, against v2's kernel: an `AuthorizedRead` and a `StoredRecord` can't be
//! made from outside by any spelling here, each for the error that says why, and what a surface may do with one does
//! compile.
//!
//! Run through `machine_for` itself, with only the seam's rows in memory: each caller reads exactly what the policy's
//! read statements let through; a read statement's condition is read against the record's stored value at that
//! position, each read, so what a move changes changes what comes next and no decision is kept; a statement that errors
//! says so; a guard that reads another record of its own actor is decided for the move's caller, before it runs, and
//! a refusal there holds nothing of that record.
//!
//! The script builds this file against v2's crates and runs it.

use std::collections::BTreeMap;
use std::process::{Command, ExitCode};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{ActionRef, Decision, GroupRef, Grantable, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::Sentence;
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{MachineFrom, MoveMachine, MoveReply, MoveRequest, MoveTable, RefusedFor, Serving};
use temper_kernel::outcome::{CallEnded, FailureCode, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::policy::{Authority, HeldGrant, Authorizer};
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, MakesMachine, Row, Txn};
use temper_policy::{CedarAuthorizer, machine_for};
use temper_step::TransitionTable;

const ORDER: &str = "Order";
const LINE: &str = "Line";
const LIVE: &str = "Live";
const OPEN: &str = "OrderOpen";
const GIVE: &str = "OrderGive";
const PEEK: &str = "OrderPeek";
const ADD_LINE: &str = "OrderAddLine";
const STATUS: &str = "status";
const OWNER: &str = "owner";
const TITLE: &str = "title";
const SECRET: &str = "secret";
const PRICE: &str = "price";
const THE_TITLE: &str = "the title";
const THE_SECRET: &str = "the secret";
const THE_PRICE: &str = "line-price-canary";
const CLERKS: &str = "clerks";
const AUDITORS: &str = "auditors";
const ACTOR: &str = "order-1";
/// What the runtime would hold that actor under, in a scope a machine can mint a handle from.
const AN_ACTORS_NAME: &str = "t00000000000000000000000000000001-a00000000000000000000000000000001-order-1";
/// The part that makes the line's id, and what the kernel's one way of making a child's id makes of it.
const THE_LINE: &str = "a";
const THE_LINES_ID: &str = "order-1.a";
/// The input that names the line: a reference the caller sets.
const WHICH_LINE: &str = "line";
/// A guard's sentence, which says nothing of what it read.
const CHEAP_ONLY: &str = "only a cheap line can be peeked at";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn text(value: &str) -> Expr {
    Expr::Literal(Value::Text(value.to_owned().into()))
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
    let mut fields = vec![field(STATUS, Type::Sum(live.into()))];
    fields.extend(more);
    Record {
        name: name(called),
        fields,
        status: name(STATUS),
        status_sentences: BTreeMap::new().into(),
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

fn an_action(called: &str, sources: Sources, keys: Vec<InputKey>, guard: Vec<Require>, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(ORDER),
        sources,
        input: InputSchema { keys },
        guard,
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn owner_key() -> InputKey {
    InputKey {
        name: name(OWNER),
        ty: Type::User,
        source: InputSource::Caller,
    }
}

fn the_lines_id() -> Expr {
    Expr::Binary(BinaryOp::ChildId, Box::new(Expr::This), Box::new(text(THE_LINE)))
}

/// The guard that reads another record of its own actor, by a reference its caller sets.
fn the_lines_price_is_cheap() -> Require {
    let the_line = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::Table(name(LINE))),
        Box::new(Expr::Input(name(WHICH_LINE))),
    );
    let price = Expr::Field {
        of: Box::new(the_line),
        record: name(LINE),
        field: name(PRICE),
    };
    Require {
        condition: Expr::Binary(BinaryOp::Equal, Box::new(price), Box::new(text("cheap"))),
        sentence: Sentence(CHEAP_ONLY.to_owned().into()),
    }
}

fn statement(who: Who, what: What, condition: Option<Expr>) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what,
        condition,
    }
}

fn reads(of: &str, fields: ReadFields) -> What {
    What::Reads {
        record: RecordRef(name(of)),
        fields,
    }
}

fn group(called: &str) -> Who {
    Who::Group(GroupRef(name(called)))
}

/// Is this record's owner the person the move or read is for?
fn owned_by_the_caller() -> Expr {
    let owner = Expr::Field {
        of: Box::new(Expr::This),
        record: name(ORDER),
        field: name(OWNER),
    };
    let person = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    Expr::Binary(BinaryOp::Equal, Box::new(owner), Box::new(person))
}

/// Anyone may make these moves. Owners read all of an order, clerks only its title, auditors its lines, and no one
/// else anything.
fn app() -> App {
    let anyone = Who::Caller(CallerKind::Person);
    let open_effects = vec![
        set(STATUS, live()),
        set(OWNER, Expr::Input(name(OWNER))),
        set(TITLE, text(THE_TITLE)),
        set(SECRET, text(THE_SECRET)),
    ];
    let spawn_the_line = Effect::Spawn {
        record: name(LINE),
        id: the_lines_id(),
        fields: [(name(STATUS), live()), (name(PRICE), text(THE_PRICE))].into(),
    };
    let which_line = InputKey {
        name: name(WHICH_LINE),
        ty: Type::Id(name(LINE)),
        source: InputSource::Caller,
    };
    let every_status = || Sources::Statuses(vec![name(LIVE)]);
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
            an_action(OPEN, Sources::Absent, vec![owner_key()], vec![], open_effects),
            an_action(
                GIVE,
                every_status(),
                vec![owner_key()],
                vec![],
                vec![set(OWNER, Expr::Input(name(OWNER)))],
            ),
            an_action(ADD_LINE, every_status(), vec![], vec![], vec![spawn_the_line]),
            an_action(PEEK, every_status(), vec![which_line], vec![the_lines_price_is_cheap()], vec![]),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name(CLERKS), name(AUDITORS)],
            roles: vec![],
            statements: vec![
                statement(
                    anyone.clone(),
                    What::Moves {
                        record: RecordRef(name(ORDER)),
                        actions: [OPEN, GIVE, ADD_LINE, PEEK].iter().map(|one| ActionRef(name(one))).collect(),
                    },
                    None,
                ),
                statement(anyone, reads(ORDER, ReadFields::All), Some(owned_by_the_caller())),
                statement(group(CLERKS), reads(ORDER, ReadFields::Only(vec![name(TITLE)])), None),
                statement(group(AUDITORS), reads(LINE, ReadFields::All), None),
            ],
        },
        limits: vec![],
    }
}

fn the_grants() -> Authority {
    Authority::of(vec![
        HeldGrant {
            holder: id("clerk"),
            gives: Grantable::Group(GroupRef(name(CLERKS))),
        },
        HeldGrant {
            holder: id("auditor"),
            gives: Grantable::Group(GroupRef(name(AUDITORS))),
        },
    ])
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

/// One actor's rows, and the clock's one reading: all of the seam a machine needs for this, and no behaviour.
#[derive(Default)]
struct Rows(BTreeMap<Vec<u8>, Vec<u8>>);

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        1_000
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.0.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.0.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.0.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.0.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

/// The way a node makes a machine, by the table it serves, which says its authorizer.
struct Served;

impl MoveTable for Served {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "a-bundle".to_owned(),
            control_position: 1,
        }
    }
    fn policy() -> Option<(Box<dyn Authorizer>, Authority)> {
        Some((Box::new(CedarAuthorizer::new(&app(), POLICY_WORK.value())), the_grants()))
    }
}

struct World<M> {
    machine: M,
    rows: Rows,
    keys: u64,
}

impl World<MoveMachine> {
    fn new(app: App) -> Self {
        Self::of(machine_for(app, the_grants(), POLICY_WORK.value()))
    }
}

impl<M: ActorMachine> World<M> {
    fn of(machine: M) -> Self {
        Self {
            machine,
            rows: Rows::default(),
            keys: 0,
        }
    }

    fn do_move(&mut self, action: &str, who: &str, input: Vec<(String, Value)>) -> Result<Vec<u8>, MachineError> {
        self.keys += 1;
        let asked = MoveRequest {
            set: name(ORDER),
            action: name(action),
            record: id(ACTOR),
            input,
            principal: person(who),
            key: format!("key-{}", self.keys),
            trace_context: vec![],
            platform_positions: vec![],
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        };
        self.machine.handle(&asked.to_bytes()?, &mut self.rows)
    }

    /// A move this fixture needs made, so one that isn't stops the run rather than failing something later.
    fn made(&mut self, action: &str, who: &str, input: Vec<(String, Value)>) -> Result<(), MachineError> {
        let reply = self.do_move(action, who, input)?;
        match MoveReply::from_bytes(&reply)? {
            MoveReply::Applied { .. } => Ok(()),
            other => Err(MachineError(format!("{action} by {who}: {other:?}"))),
        }
    }

    fn read(&mut self, of: &str, record_id: &str, who: &str) -> Result<ReadOutcome, MachineError> {
        let asked = ReadRequest {
            record: name(of),
            id: id(record_id),
            principal: person(who),
            under: 0,
        };
        let before = self.rows.0.clone();
        let reply = self.machine.handle(&asked.to_bytes()?, &mut self.rows)?;
        if self.rows.0 != before {
            return Err(MachineError(format!("{who}'s read of {of} wrote a row")));
        }
        Ok(read_outcome(ACTOR, CallEnded::Replied(&reply)))
    }
}

fn owner_input(who: &str) -> Vec<(String, Value)> {
    vec![(OWNER.to_owned(), Value::User(id(who)))]
}

fn fields_of(outcome: &ReadOutcome) -> Option<Vec<String>> {
    let ReadOutcome::Found { fields, reflects } = outcome else {
        return None;
    };
    reflects.position?;
    Some(fields.keys().map(|field| field.as_str().to_owned()).collect())
}

/// Each caller reads what its statements say. A statement's condition reads the stored value at that position, so a
/// move that changes the owner changes who reads next, which a kept decision could not do.
fn run_reads(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut world = World::new(app());
    world.made(OPEN, "ann", owner_input("ann"))?;
    let every_field = ["created", OWNER, SECRET, STATUS, TITLE, "updated"];
    let every: Vec<String> = every_field.iter().map(|one| (*one).to_owned()).collect();
    let owners = world.read(ORDER, ACTOR, "ann")?;
    if fields_of(&owners) != Some(every.clone()) {
        broken.push(format!("the owner, whose statement reads every field, heard {owners:?}"));
    }
    let clerks = world.read(ORDER, ACTOR, "clerk")?;
    if fields_of(&clerks) != Some(vec![TITLE.to_owned()]) {
        broken.push(format!("a clerk, whose statement reads only the title, heard {clerks:?}"));
    }
    let strangers = world.read(ORDER, ACTOR, "stranger")?;
    let refused = |outcome: &ReadOutcome| {
        matches!(outcome, ReadOutcome::Failed { code: FailureCode::ReadRefused, reflects } if reflects.position.is_none())
    };
    if !refused(&strangers) {
        broken.push(format!("someone with no statement heard {strangers:?}"));
    }
    // A clerk's statement reads nothing of the record, so a clerk hears that it isn't there. The owner's reads who owns
    // it, and nothing owns what isn't there, so of that she is refused, as a stranger is (Sesh, decision 99).
    let absent = world.read(ORDER, "no-such-order", "clerk")?;
    if !matches!(absent, ReadOutcome::Absent { .. }) {
        broken.push(format!("a read of no record heard {absent:?}"));
    }
    for who in ["ann", "stranger"] {
        let of_nothing = world.read(ORDER, "no-such-order", who)?;
        if !refused(&of_nothing) {
            broken.push(format!("{who} may read no such record, and heard {of_nothing:?}"));
        }
    }
    world.made(GIVE, "ann", owner_input("stranger"))?;
    let now_owner = world.read(ORDER, ACTOR, "stranger")?;
    if fields_of(&now_owner) != Some(every) {
        broken.push(format!("the new owner, on what the log now holds, heard {now_owner:?}"));
    }
    let was_owner = world.read(ORDER, ACTOR, "ann")?;
    if !refused(&was_owner) {
        broken.push(format!("the old owner, on what the log now holds, heard {was_owner:?}"));
    }
    Ok(())
}

/// A machine made the way a node makes one is under its table's authorizer.
fn run_served(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut machine = MachineFrom::<Served>::machine();
    machine.runs_in(mint_running(AN_ACTORS_NAME))?;
    let mut world = World::of(machine);
    world.made(OPEN, "ann", owner_input("ann"))?;
    let clerks = world.read(ORDER, ACTOR, "clerk")?;
    if fields_of(&clerks) != Some(vec![TITLE.to_owned()]) {
        broken.push(format!("a clerk, on a machine a table's authorizer decides, heard {clerks:?}"));
    }
    Ok(())
}

/// A statement Cedar can't evaluate withholds everything, and says it was the engine.
fn run_engine_error(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut erring = app();
    let reads_no_input = Expr::Binary(BinaryOp::Equal, Box::new(Expr::Input(name(TITLE))), Box::new(text("x")));
    erring.policy.statements.push(Statement {
        decision: Decision::Forbid,
        who: Who::Caller(CallerKind::Person),
        what: reads(ORDER, ReadFields::Only(vec![name(SECRET)])),
        condition: Some(reads_no_input),
    });
    let mut world = World::new(erring);
    world.made(OPEN, "ann", owner_input("ann"))?;
    let heard = world.read(ORDER, ACTOR, "ann")?;
    let engine = matches!(heard, ReadOutcome::Failed { code: FailureCode::PolicyEngine, .. });
    if !engine {
        broken.push(format!("a read under a statement that errors heard {heard:?}"));
    }
    Ok(())
}

/// A guard's read of another record of its own actor is decided for the move's caller: one who may not read it is
/// refused for the policy, before the guard could say anything of it, and nothing of it is in the reply.
fn run_guard(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut world = World::new(app());
    world.made(OPEN, "ann", owner_input("ann"))?;
    world.made(ADD_LINE, "ann", vec![])?;
    let the_line = || {
        let line = Value::Id {
            record: name(LINE),
            id: id(THE_LINES_ID),
        };
        vec![(WHICH_LINE.to_owned(), line)]
    };
    let reply = world.do_move(PEEK, "ann", the_line())?;
    let heard = MoveReply::from_bytes(&reply)?;
    if !matches!(heard, MoveReply::Refused { reason: RefusedFor::PolicyRefused }) {
        broken.push(format!("a guard read a record its caller may not read, and the caller heard {heard:?}"));
    }
    if reply.windows(THE_PRICE.len()).any(|bytes| bytes == THE_PRICE.as_bytes()) {
        broken.push("a refusal holds the value of the record the guard read".to_owned());
    }
    let reply = world.do_move(PEEK, "auditor", the_line())?;
    let heard = MoveReply::from_bytes(&reply)?;
    let guard_ran = matches!(&heard, MoveReply::Refused { reason: RefusedFor::Guard { .. } });
    if !guard_ran {
        broken.push(format!("a caller who may read the line did not reach the guard: {heard:?}"));
    }
    Ok(())
}

/// One source that must not compile, and the error that must be why.
const MUST_NOT_COMPILE: [(&str, &str, &str); 6] = [
    (
        "an AuthorizedRead by its fields",
        "E0451",
        "fn made(caller: temper_ir::kinds::principal::Principal, record: temper_ir::values::Name, id: temper_ir::values::OpaqueId) -> AuthorizedRead {
             AuthorizedRead { caller, record, id, position: 0, fields: std::collections::BTreeMap::new() }
         }",
    ),
    (
        "the authorizer's one constructor from outside",
        "E0624",
        "fn made(stored: fn() -> !) { let _ = AuthorizedRead::mint; let _ = stored; }",
    ),
    (
        "a StoredRecord from outside",
        "E0603",
        "use temper_kernel::read::StoredRecord;",
    ),
    (
        "the authorizer's answer from outside",
        "E0603",
        "use temper_kernel::read::Minted;",
    ),
    (
        "an AuthorizedRead by Default",
        "E0599",
        "fn made() -> AuthorizedRead { AuthorizedRead::default() }",
    ),
    (
        "an AuthorizedRead from an empty attribute map",
        "E0277",
        "fn made() -> AuthorizedRead { std::collections::BTreeMap::<temper_ir::values::Name, temper_ir::values::Value>::new().into() }",
    ),
];

/// What a surface may do with one, which has to compile, or the errors above could come from anywhere.
const MUST_COMPILE: &str = "pub fn read(read: &AuthorizedRead) -> (u64, usize) { (read.position(), read.fields().len()) }";

fn compile(target: &str, built: &str, source: &str) -> Result<(bool, String), String> {
    let file = format!("{built}/case.rs");
    let whole = format!("#![allow(unused)]\nuse temper_kernel::read::AuthorizedRead;\n{source}\n");
    std::fs::write(&file, whole).map_err(|e| format!("{file}: {e}"))?;
    let out = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--emit=metadata", "--crate-name", "case"])
        .arg("-L")
        .arg(format!("dependency={}", deps_of(target)))
        .arg("--extern")
        .arg(format!("temper_kernel={target}/libtemper_kernel.rlib"))
        .arg("--extern")
        .arg(format!("temper_ir={target}/libtemper_ir.rlib"))
        .arg("--out-dir")
        .arg(built)
        .arg(&file)
        .output()
        .map_err(|e| format!("rustc: {e}"))?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned()))
}

fn must_not_compile(target: &str, built: &str, broken: &mut Vec<String>) -> Result<(), String> {
    let (compiled, said) = compile(target, built, MUST_COMPILE)?;
    if !compiled {
        return Err(format!("what a surface may do with a read did not compile, so nothing here is known:\n{said}"));
    }
    for (what, error, source) in MUST_NOT_COMPILE {
        let (compiled, said) = compile(target, built, source)?;
        if compiled {
            broken.push(format!("{what} compiles"));
        } else if !said.contains(&format!("error[{error}]")) {
            broken.push(format!("{what} does not compile, but not for {error}:\n{said}"));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(target), Some(built)) = (args.next(), args.next()) else {
        eprintln!("read-authorization: usage: fixtures <target directory> <scratch directory>");
        return ExitCode::from(2);
    };
    let mut broken = Vec::new();
    if let Err(why) = must_not_compile(&target, &built, &mut broken) {
        eprintln!("read-authorization: {why}");
        return ExitCode::from(2);
    }
    let runs: [fn(&mut Vec<String>) -> Result<(), MachineError>; 4] =
        [run_reads, run_served, run_engine_error, run_guard];
    for run in runs {
        if let Err(why) = run(&mut broken) {
            broken.push(format!("the machine could not run: {why:?}"));
        }
    }
    if broken.is_empty() {
        println!("read-authorization: fixtures ok");
        return ExitCode::SUCCESS;
    }
    for line in broken {
        println!("read-authorization: {line}");
    }
    ExitCode::FAILURE
}

/// Where the crates this links compiled: the tree's shared build directory when the check names one, or beside them.
fn deps_of(target: &str) -> String {
    std::env::var("CARGO_BUILD_BUILD_DIR").map_or_else(|_| format!("{target}/deps"), |dir| format!("{dir}/debug/deps"))
}
