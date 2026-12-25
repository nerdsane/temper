//! The fixture `checks/49-module-inputs` and `checks/49-module-host` share: a kernel machine under the one authorizer,
//! with only the seam's rows in memory, holding an order with a small note and a 4 MiB field beside it.

use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{ActionRef, Decision, GroupRef, Grantable, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::policy::{Authority, HeldGrant};
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::machine_for;

pub const ORDER: &str = "Order";
const OPEN: &str = "OrderOpen";
const LIVE: &str = "Live";
const STATUS: &str = "status";
pub const NOTE: &str = "note";
pub const BIG: &str = "big";
pub const WHO: &str = "who";
pub const REPLY: &str = "reply";
pub const THE_MODULE: &str = "summarise";
const CLERKS: &str = "clerks";
pub const A_RECORD: &str = "order-1";
pub const NO_RECORD: &str = "order-2";
pub const A_NOTE: &str = "a small note";
/// As v1's builder ran out of memory near 4 MB of record text (L2-144).
pub const BIG_FIELD_BYTES: usize = 4 * 1024 * 1024;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
}

pub fn id(text: &str) -> OpaqueId {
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
pub fn app() -> App {
    let anyone = Who::Caller(CallerKind::Person);
    let live: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let order = Record {
        name: name(ORDER),
        fields: vec![field(STATUS, Type::Sum(live.into())), field(NOTE, Type::Text), field(BIG, Type::Text)],
        status: name(STATUS),
        status_sentences: BTreeMap::new().into(),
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
        integrations: vec![],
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

pub fn person(called: &str) -> Principal {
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

pub struct World {
    machine: MoveMachine,
    rows: Rows,
}

impl World {
    pub fn read(&mut self, record: &str, caller: Principal) -> Result<ReadOutcome, MachineError> {
        let asked = ReadRequest {
            record: name(ORDER),
            id: id(record),
            principal: caller,
            under: 0,
        };
        let reply = self.machine.handle(&asked.to_bytes()?, &mut self.rows)?;
        Ok(read_outcome(A_RECORD, CallEnded::Replied(&reply)))
    }

    /// An order whose note is small and whose other field is not.
    pub fn with_an_order() -> Result<Self, MachineError> {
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
            set: name(ORDER),
            action: name(OPEN),
            record: id(A_RECORD),
            input: vec![
                (NOTE.to_owned(), Value::Text(A_NOTE.into())),
                (BIG.to_owned(), Value::Text("x".repeat(BIG_FIELD_BYTES).into())),
            ],
            principal: person("ann"),
            key: "key-1".to_owned(),
            trace_context: vec![],
            platform_positions: vec![],
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        };
        let reply = world.machine.handle(&asked.to_bytes()?, &mut world.rows)?;
        match MoveReply::from_bytes(&reply)? {
            MoveReply::Applied { .. } => Ok(world),
            other => Err(MachineError(format!("opening the fixture's order: {other:?}"))),
        }
    }
}

pub fn contract(input: Type) -> ModuleContract {
    ModuleContract {
        name: name(THE_MODULE),
        source_hash: vec![],
        form: ModuleForm::Pure,
        input,
        answer: Type::Text,
        constraints: vec![],
    }
}

/// A read as the platform makes it, which every statement of this app lets through whole.
pub fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, id("platform"), None)
}
