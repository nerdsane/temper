//! covers = ["S-POLICY-01"]
//! route = "dst"
//!
//! Only the statements of the bundle an app serves decide its requests. A host may make a machine knowing one table and
//! load another at an actor's start, as a node that holds a newer bundle does, and then what it was made knowing decides
//! nothing: what the loaded bundle permits moves, and what only the other permits does not. The same holds under the
//! seed's faults and workload, on every view of every log.
use super::notes::{Watching, app, must_apply, must_refuse, name, script_then_faults};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind::{self, Person};
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::scope::AppId;
use temper_kernel::start::BundleUnreadable;
use temper_sim::{Failure, Sim};
use temper_step::TransitionTable;

const NOTE: &str = "note-loaded";

fn under(permitted: &[&str]) -> App {
    App {
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(Person),
                what: What::Moves {
                    record: RecordRef(name("Note")),
                    actions: permitted.iter().map(|one| ActionRef(name(one))).collect(),
                },
                condition: None,
            }],
        },
        ..app()
    }
}

/// Made knowing a table that permits `NoteSeal`, and loading a bundle that permits `NotePin` instead.
#[derive(Debug)]
struct Loads;
impl MoveTable for Loads {
    fn table() -> TransitionTable {
        TransitionTable::new(under(&["NoteOpen", "NoteSeal"]))
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-it-was-made-knowing".to_owned(),
            control_position: 0,
        }
    }
    fn bundle_of(_app: AppId) -> Result<TransitionTable, BundleUnreadable> {
        Ok(TransitionTable::new(under(&["NoteOpen", "NotePin"])))
    }
}
type Node = MachineFrom<Loads>;

/// What the loaded bundle's statements let a caller do.
fn says(action: &str, who: CallerKind) -> bool {
    who == Person && matches!(action, "NoteOpen" | "NotePin")
}

fn script(sim: &mut Sim<Node>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    must_apply(sim, checks, seed, ("NoteOpen", NOTE, Person))?;
    must_refuse(sim, checks, seed, ("NoteSeal", NOTE, Person))?;
    must_apply(sim, checks, seed, ("NotePin", NOTE, Person))
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Node>(seed, says, script)
}
