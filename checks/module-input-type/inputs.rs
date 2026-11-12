//! `checks/49-module-input-type` (DST findings 195): what a module call gives its module is of the contract's input type.
//!
//! The fixture's app goes through the real generator and the one loader and runs on the real machine under the real
//! Cedar door. Each record's first move asks the module, and the input its commit stored is read as the kernel reads it
//! to start a call (`DeclaredInputs::of_stored`):
//! - a Wrapped record's Ask is a sum of one variant per ask, and its call's input is the variant whose payload is the
//!   contract's input record: the module is given that record, n, as a Plain record's call gives it;
//! - a call whose input is a variant around a record of other fields than the contract's is refused at load (wrong.qnt),
//!   since no reading of it is the module's declared input.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Milliseconds, POLICY_WORK};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::commit::{AskedOfASet, CommitRecord, MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::log::log_key;
use temper_kernel::module_call::DeclaredInputs;
use temper_kernel::policy::Authority;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::CedarDoor;
use temper_step::{Planned, TransitionTable};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
const MODULE: &str = "worker";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixed name is a name")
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

impl Rows {
    /// Every commit of this actor's log, in order.
    fn commits(&self) -> Result<Vec<CommitRecord>, String> {
        let rows = self.0.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
        rows.map(|(_, row)| CommitRecord::from_row(row).map_err(|why| format!("a row does not read: {why:?}")))
            .collect()
    }
}

/// One record's first move, by ann, with n = 7, on the real machine under the real door: the input its commit stored for
/// its module call.
fn asked_input(app: &App, set: &str) -> Result<Value, String> {
    let serving = Serving {
        bundle: "inputs".to_string(),
        control_position: 1,
    };
    let door = CedarDoor::new(app, POLICY_WORK.value());
    let mut machine =
        MoveMachine::new(TransitionTable::new(app.clone()), serving).under_policy(Box::new(door), Authority::default());
    let mut rows = Rows::default();
    let request = MoveRequest {
        set: name(set),
        action: name("ask"),
        record: OpaqueId::new("one".to_string()),
        input: vec![("n".to_string(), Value::Int(Int::from_i128(7)))],
        principal: Principal::verified(CallerKind::Person, OpaqueId::new("ann".to_string()), None),
        key: format!("inputs-{set}"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
    };
    let asked = request.to_bytes().map_err(|why| format!("{set}: {why:?}"))?;
    let body = AskedOfASet { set: name(set), asked }
        .to_bytes()
        .map_err(|why| format!("{set}: {why:?}"))?;
    let reply = machine
        .handle(&body, &mut rows)
        .map_err(|why| format!("{set}'s ask: the machine failed: {why:?}"))?;
    let MoveReply::Applied { position } = MoveReply::from_bytes(&reply).map_err(|why| format!("{set}: {why:?}"))? else {
        return Err(format!("{set}'s ask was not applied"));
    };
    let row = rows
        .get(&log_key(position))
        .map_err(|why| format!("{why:?}"))?
        .ok_or_else(|| format!("{set}'s ask applied at {position}, and no row is there"))?;
    let commit = CommitRecord::from_row(&row).map_err(|why| format!("{why:?}"))?;
    commit
        .follow_ons
        .iter()
        .find_map(|planned| match planned {
            Planned::ModuleCall { module, input, .. } if *module == name(MODULE) => Some(input.clone()),
            _ => None,
        })
        .ok_or_else(|| format!("{set}'s ask planned no call of {MODULE}"))
}

fn loaded(text: &str, worker: &str) -> Result<App, String> {
    let written = generate_marked_part(text).map_err(|refusal| format!("{refusal:?}"))?;
    let files = [
        BundleFile {
            path: "inputs.qnt".to_string(),
            text: written,
        },
        BundleFile {
            path: "worker.rs".to_string(),
            text: worker.to_string(),
        },
    ];
    load(&files, &CEILINGS)
        .map(|admitted| admitted.ir)
        .map_err(|refusal| format!("{refusal:?}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(dir) = args.get(1) else {
        eprintln!("module-input-type: needs the fixture's directory");
        return ExitCode::from(2);
    };
    let read = |file: &str| fs::read_to_string(Path::new(dir).join(file));
    let (Ok(inputs), Ok(wrong), Ok(worker)) = (read("inputs.qnt"), read("wrong.qnt"), read("worker.rs")) else {
        eprintln!("module-input-type: the fixture is not there");
        return ExitCode::from(2);
    };
    let app = match loaded(&inputs, &worker) {
        Ok(app) => app,
        Err(why) => {
            println!("module-input-type: the one loader refused the fixture: {why}");
            return ExitCode::FAILURE;
        }
    };
    let Some(contract) = app.module_contracts.iter().find(|contract| contract.name == name(MODULE)) else {
        println!("module-input-type: the fixture declares no module {MODULE}");
        return ExitCode::FAILURE;
    };
    let fields: BTreeMap<Name, Value> = [(name("n"), Value::Int(Int::from_i128(7)))].into();
    let declared = DeclaredInputs::of_stored(contract, &Value::Record(fields.into()));
    let mut broken = Vec::new();
    for set in ["Plain", "Wrapped"] {
        match asked_input(&app, set) {
            Ok(input) => {
                let given = DeclaredInputs::of_stored(contract, &input);
                if given != declared || given.is_err() {
                    broken.push(format!(
                        "a {set} record's call stored {input:?}, which gives its module {given:?}, where its contract's input is n = 7"
                    ));
                }
            }
            Err(why) => broken.push(why),
        }
    }
    if let Ok(app) = loaded(&wrong, &worker) {
        let input = app.actions.iter().find(|action| action.record == name("Wrapped")).map(|action| &action.follow_ons);
        broken.push(format!(
            "the one loader admitted a module call whose input is a variant around a record of other fields than its contract's, which no call of it can be given: {input:?}"
        ));
    }
    if broken.is_empty() {
        println!(
            "module-input-type: a call's input, the record itself or the Ask variant around it, gives its module its declared input, and one of other fields is refused at load"
        );
        ExitCode::SUCCESS
    } else {
        for line in &broken {
            println!("module-input-type: {line}");
        }
        ExitCode::FAILURE
    }
}
