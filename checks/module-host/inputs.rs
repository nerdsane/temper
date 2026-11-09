//! `checks/49-module-inputs` (S-MODULE-04): what a module call starts from, through the real kernel. Reads go through
//! the real machine under the real policy door, with only the seam's rows in memory.
//!
//! The script builds this file against the real crates and runs it. Exit 1 is a broken promise, and exit 2 means this
//! fixture could not get as far as asking.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{ActionRef, Decision, GroupRef, Grantable, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, BundleLimit};
use temper_ir::limits::{
    Bytes, Count, MODULE_CALL_INPUT_CEILING, MODULE_CALL_INSTRUCTIONS_CEILING, MODULE_CALL_MEMORY_CEILING,
    MODULE_RUN_CALLS_CEILING, POLICY_WORK,
};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest};
use temper_kernel::module_call::{CallLimits, DeclaredInputs, Given, InputRefused, InputRefusedFor};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::policy::{Authority, HeldGrant};
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::machine_for;

const ORDER: &str = "Order";
const OPEN: &str = "OrderOpen";
const LIVE: &str = "Live";
const STATUS: &str = "status";
const NOTE: &str = "note";
const BIG: &str = "big";
const WHO: &str = "who";
const REPLY: &str = "reply";
const THE_MODULE: &str = "summarise";
const CLERKS: &str = "clerks";
const A_RECORD: &str = "order-1";
const NO_RECORD: &str = "order-2";
const A_NOTE: &str = "a small note";
/// As v1's builder ran out of memory near 4 MB of record text (L2-144).
const BIG_FIELD_BYTES: usize = 4 * 1024 * 1024;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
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

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn text_key(called: &str) -> InputKey {
    InputKey {
        name: name(called),
        ty: Type::Text,
        source: InputSource::Caller,
    }
}

fn statement(who: Who, what: What) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what,
        condition: None,
    }
}

/// A person may open an order and read all of one, and a clerk reads only its big field, not its note.
fn app() -> App {
    let anyone = Who::Caller(CallerKind::Person);
    let live: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let order = Record {
        name: name(ORDER),
        fields: vec![field(STATUS, Type::Sum(live)), field(NOTE, Type::Text), field(BIG, Type::Text)],
        status: name(STATUS),
        status_sentences: BTreeMap::new(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    };
    let open = Action {
        name: name(OPEN),
        record: name(ORDER),
        sources: Sources::Absent,
        input: InputSchema {
            keys: vec![text_key(NOTE), text_key(BIG)],
        },
        guard: vec![],
        effects: vec![
            set(
                STATUS,
                Expr::Variant {
                    name: name(LIVE),
                    payload: None,
                },
            ),
            set(NOTE, Expr::Input(name(NOTE))),
            set(BIG, Expr::Input(name(BIG))),
        ],
        follow_ons: vec![],
        published: false,
        sentence: None,
    };
    let reads = |fields| What::Reads {
        record: RecordRef(name(ORDER)),
        fields,
    };
    App {
        records: vec![order],
        actions: vec![open],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name(CLERKS)],
            roles: vec![],
            statements: vec![
                statement(
                    anyone.clone(),
                    What::Moves {
                        record: RecordRef(name(ORDER)),
                        actions: vec![ActionRef(name(OPEN))],
                    },
                ),
                statement(Who::Caller(CallerKind::Platform), reads(ReadFields::All)),
                statement(Who::Group(GroupRef(name(CLERKS))), reads(ReadFields::Only(vec![name(BIG)]))),
            ],
        },
        limits: vec![],
    }
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

/// One actor's rows, and the clock's one reading: all of the seam a machine needs for this, and no behaviour.
#[derive(Default)]
struct Rows(BTreeMap<Vec<u8>, Vec<u8>>);

impl Txn for Rows {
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
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) {}
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

struct World {
    machine: MoveMachine,
    rows: Rows,
}

impl World {
    fn read(&mut self, record: &str, caller: Principal) -> Result<ReadOutcome, MachineError> {
        let asked = ReadRequest {
            record: name(ORDER),
            id: id(record),
            principal: caller,
        };
        let reply = self.machine.handle(&asked.to_bytes()?, &mut self.rows)?;
        Ok(read_outcome(A_RECORD, CallEnded::Replied(&reply)))
    }

    /// An order whose note is small and whose other field is not.
    fn with_an_order() -> Result<Self, MachineError> {
        let clerk = HeldGrant {
            holder: id("clerk"),
            gives: Grantable::Group(GroupRef(name(CLERKS))),
        };
        let machine = machine_for(app(), Authority::of(vec![clerk]), POLICY_WORK.value());
        let mut world = Self {
            machine,
            rows: Rows::default(),
        };
        let asked = MoveRequest {
            action: name(OPEN),
            record: id(A_RECORD),
            input: vec![
                (NOTE.to_owned(), Value::Text(A_NOTE.to_owned())),
                (BIG.to_owned(), Value::Text("x".repeat(BIG_FIELD_BYTES))),
            ],
            principal: person("ann"),
            key: "key-1".to_owned(),
            trace_context: vec![],
            platform_positions: vec![],
        };
        let reply = world.machine.handle(&asked.to_bytes()?, &mut world.rows)?;
        match MoveReply::from_bytes(&reply)? {
            MoveReply::Applied { .. } => Ok(world),
            other => Err(MachineError(format!("opening the fixture's order: {other:?}"))),
        }
    }
}

fn contract(input: Type) -> ModuleContract {
    ModuleContract {
        name: name(THE_MODULE),
        source_hash: vec![],
        form: ModuleForm::Pure,
        input,
        answer: Type::Text,
        constraints: vec![],
    }
}

fn three_inputs() -> ModuleContract {
    let reply: BTreeMap<Name, Type> = [(name("ok"), Type::Bool)].into();
    contract(Type::Record(
        [
            (name(NOTE), Type::Text),
            (name(REPLY), Type::Record(reply)),
            (name(WHO), Type::User),
        ]
        .into(),
    ))
}

fn user() -> Given<'static> {
    Given::Built(Value::User(id("ann")))
}

fn a_good_response() -> Given<'static> {
    Given::Response(br#"{"ok":true}"#)
}

/// A call holds exactly what its contract declares: the record's other 4 MiB stays behind, and so does what the kernel
/// offered that the contract does not name.
fn holds_only_what_it_declares(world: &mut World, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let read = world.read(A_RECORD, Principal::verified(CallerKind::Platform, id("platform"), None))?;
    let ReadOutcome::Found { fields, .. } = &read else {
        return Err(MachineError(format!("the fixture's read: {read:?}")));
    };
    if !fields.contains_key(&name(BIG)) {
        return Err(MachineError("the fixture's read holds no big field to leave behind".to_owned()));
    }
    let given: BTreeMap<Name, Given<'_>> = [
        (
            name(NOTE),
            Given::Read {
                outcome: &read,
                field: name(NOTE),
            },
        ),
        (name(WHO), user()),
        (name(REPLY), a_good_response()),
        (name(BIG), Given::Built(Value::Text("x".repeat(BIG_FIELD_BYTES)))),
    ]
    .into();
    let wanted: BTreeMap<Name, Value> = [
        (name(NOTE), Value::Text(A_NOTE.to_owned())),
        (name(WHO), Value::User(id("ann"))),
        (name(REPLY), Value::Record([(name("ok"), Value::Bool(true))].into())),
    ]
    .into();
    match DeclaredInputs::gather(&three_inputs(), &given) {
        Ok(inputs) if *inputs.value() == Value::Record(wanted) => {}
        Ok(inputs) => {
            let keys = match inputs.value() {
                Value::Record(fields) => fields.keys().map(|one| one.as_str().to_owned()).collect(),
                _ => vec![],
            };
            broken.push(format!("a call declaring three small inputs holds other values, under {keys:?}"));
        }
        Err(refused) => broken.push(format!("a call with all its inputs was refused: {refused:?}")),
    }
    Ok(())
}

/// What `gather` must say of this one input, the others being fine.
fn refuses(broken: &mut Vec<String>, what: &str, input: &str, note: Option<Given<'_>>, why: InputRefusedFor) {
    let mut given: BTreeMap<Name, Given<'_>> = [(name(WHO), user()), (name(REPLY), a_good_response())].into();
    if let Some(note) = note {
        given.insert(name(NOTE), note);
    }
    let wanted = InputRefused {
        module: name(THE_MODULE),
        input: name(input),
        why,
    };
    match DeclaredInputs::gather(&three_inputs(), &given) {
        Err(refused) if refused == wanted => {}
        other => broken.push(format!("{what}: wanted {wanted:?}, and heard {other:?}")),
    }
}

/// Each way the kernel can't give an input stops the call, and the refusal names that input.
fn each_refusal_names_its_input(world: &mut World, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let the_note = || name(NOTE);
    refuses(broken, "an input with no value", NOTE, None, InputRefusedFor::NoValue);

    let absent = world.read(NO_RECORD, Principal::verified(CallerKind::Platform, id("platform"), None))?;
    let from_absent = Given::Read {
        outcome: &absent,
        field: the_note(),
    };
    if !matches!(absent, ReadOutcome::Absent { .. }) {
        return Err(MachineError(format!("the fixture's read of no record: {absent:?}")));
    }
    refuses(broken, "a record that is not there", NOTE, Some(from_absent), InputRefusedFor::NoValue);

    let without_it = world.read(A_RECORD, person("clerk"))?;
    match &without_it {
        ReadOutcome::Found { fields, .. } if !fields.contains_key(&name(NOTE)) => {}
        other => return Err(MachineError(format!("the clerk's read should hold no note: {other:?}"))),
    }
    let from_clerk = Given::Read {
        outcome: &without_it,
        field: the_note(),
    };
    refuses(broken, "a read the door let through without the field", NOTE, Some(from_clerk), InputRefusedFor::ReadRefused);

    let stranger = world.read(A_RECORD, person("ann"))?;
    if !matches!(stranger, ReadOutcome::Failed { .. }) {
        return Err(MachineError(format!("a read no statement allows should fail: {stranger:?}")));
    }
    let from_stranger = Given::Read {
        outcome: &stranger,
        field: the_note(),
    };
    refuses(broken, "a read the door refused", NOTE, Some(from_stranger), InputRefusedFor::ReadRefused);

    let not_json = Given::Response(b"\x00raw bytes");
    refuses(broken, "a response that is no JSON", NOTE, Some(not_json), InputRefusedFor::ResponseDidNotDecode);
    let not_text = Given::Response(b"17");
    refuses(broken, "a response of another type", NOTE, Some(not_text), InputRefusedFor::ResponseDidNotDecode);
    let good = Given::Response(br#""a note""#);
    let mut given: BTreeMap<Name, Given<'_>> = [(name(WHO), user()), (name(REPLY), Given::Response(b"[]"))].into();
    given.insert(name(NOTE), good);
    let wanted = InputRefused {
        module: name(THE_MODULE),
        input: name(REPLY),
        why: InputRefusedFor::ResponseDidNotDecode,
    };
    if DeclaredInputs::gather(&three_inputs(), &given).as_ref().err() != Some(&wanted) {
        broken.push("a response that decodes to no record did not refuse the input it was for".to_owned());
    }

    let not_its_type = Given::Built(Value::Bool(true));
    refuses(broken, "a value of another type", NOTE, Some(not_its_type), InputRefusedFor::NotItsType);
    Ok(())
}

fn text_of(bytes: u64) -> Value {
    Value::Text("x".repeat(usize::try_from(bytes).expect("a fixture's text fits in memory")))
}

/// Encoded inputs past the limit stop the call, and the refusal names the input that went past it. Inputs under it go.
fn past_the_size_limit_does_not_start(broken: &mut Vec<String>) {
    let Bytes(ceiling) = MODULE_CALL_INPUT_CEILING.value();
    let two = contract(Type::Record([(name(NOTE), Type::Text), (name(WHO), Type::Text)].into()));
    let half = ceiling / 2;
    let given: BTreeMap<Name, Given<'_>> = [
        (name(NOTE), Given::Built(text_of(half + 16))),
        (name(WHO), Given::Built(text_of(half + 16))),
    ]
    .into();
    match DeclaredInputs::gather(&two, &given) {
        Err(InputRefused {
            module,
            input,
            why: InputRefusedFor::OverInputLimit(_),
        }) if module == name(THE_MODULE) && input == name(WHO) => {}
        other => broken.push(format!(
            "two inputs each half the limit and a little: wanted a refusal naming the second, and heard {}",
            short(&other)
        )),
    }
    let given: BTreeMap<Name, Given<'_>> = [
        (name(NOTE), Given::Built(text_of(half / 2))),
        (name(WHO), Given::Built(text_of(half / 2))),
    ]
    .into();
    let under = DeclaredInputs::gather(&two, &given);
    if under.is_err() {
        broken.push(format!("inputs under the limit were refused: {}", short(&under)));
    }
}

/// What a result shows, with no multi-megabyte value in it.
fn short(result: &Result<DeclaredInputs, InputRefused>) -> String {
    match result {
        Ok(_) => "a call that starts".to_owned(),
        Err(refused) => format!("{refused:?}"),
    }
}

/// A contract whose input is no record has one input, which goes by the module's name.
fn one_input_goes_by_the_modules_name(broken: &mut Vec<String>) {
    let one = contract(Type::Text);
    let wanted = InputRefused {
        module: name(THE_MODULE),
        input: name(THE_MODULE),
        why: InputRefusedFor::NoValue,
    };
    if DeclaredInputs::gather(&one, &BTreeMap::new()).as_ref().err() != Some(&wanted) {
        broken.push("a call with its one input missing did not name the input by the module".to_owned());
    }
    let given: BTreeMap<Name, Given<'_>> = [(name(THE_MODULE), Given::Built(Value::Text(A_NOTE.to_owned())))].into();
    match DeclaredInputs::gather(&one, &given) {
        Ok(inputs) if *inputs.value() == Value::Text(A_NOTE.to_owned()) => {}
        other => broken.push(format!("one input that is there: {other:?}")),
    }
}

/// What a bundle says of its module's limits stands only under the operator's ceilings, and a bundle that says nothing
/// gets the ceilings.
fn a_bundle_never_goes_past_a_ceiling(broken: &mut Vec<String>) {
    let module = name(THE_MODULE);
    let ceilings = CallLimits {
        memory: MODULE_CALL_MEMORY_CEILING.value(),
        instructions: MODULE_CALL_INSTRUCTIONS_CEILING.value(),
        calls: MODULE_RUN_CALLS_CEILING.value(),
    };
    let with = |limits: Vec<BundleLimit>| {
        let mut app = app();
        app.limits = limits;
        CallLimits::for_module(&app, &module)
    };
    if with(vec![]) != ceilings {
        broken.push("a bundle that declares no limit does not get the ceilings".to_owned());
    }
    let as_written = [
        BundleLimit::ModuleMemory {
            module: module.clone(),
            memory: Bytes(4 * 1024 * 1024 * 1024),
        },
        BundleLimit::ModuleFuel {
            module: module.clone(),
            fuel: Count(u64::MAX),
        },
        BundleLimit::ModuleCalls {
            module: module.clone(),
            calls: Count(u64::MAX),
        },
    ];
    let too_high = with(as_written.to_vec());
    if too_high != ceilings {
        broken.push(format!("a bundle's 4 GiB and u64::MAX stood past the ceilings: {too_high:?}"));
    }
    let low = CallLimits {
        memory: Bytes(65_536),
        instructions: Count(1_000),
        calls: Count(3),
    };
    let lower = vec![
        BundleLimit::ModuleMemory {
            module: module.clone(),
            memory: low.memory,
        },
        BundleLimit::ModuleFuel {
            module: module.clone(),
            fuel: low.instructions,
        },
        BundleLimit::ModuleCalls {
            module: module.clone(),
            calls: low.calls,
        },
        BundleLimit::ChainBound { follow_ons: Count(1) },
    ];
    if with(lower) != low {
        broken.push("a bundle's limits under the ceilings did not stand".to_owned());
    }
    let another = name("another");
    let of_another = vec![BundleLimit::ModuleFuel {
        module: another,
        fuel: Count(1),
    }];
    if with(of_another) != ceilings {
        broken.push("another module's limit reached this one".to_owned());
    }
}

fn run(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut world = World::with_an_order()?;
    holds_only_what_it_declares(&mut world, broken)?;
    each_refusal_names_its_input(&mut world, broken)?;
    past_the_size_limit_does_not_start(broken);
    one_input_goes_by_the_modules_name(broken);
    a_bundle_never_goes_past_a_ceiling(broken);
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(stopped) = run(&mut broken) {
        eprintln!("49-module-inputs: this fixture could not run: {stopped:?}");
        return ExitCode::from(2);
    }
    for line in &broken {
        eprintln!("49-module-inputs: {line}");
    }
    if broken.is_empty() {
        println!("49-module-inputs: a call starts only from what its contract declares");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
