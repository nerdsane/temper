//! covers = ["S-POLICY-01"]
//! route = "dst"
//!
//! An app's own set is all that can decide its requests, and there is no fallback set. An app whose policy holds no
//! statement is not an app with no policy to apply: nothing it declares moves for anyone, under the seed's faults
//! and workload too, on every view of every log (the implicit permit of v1's type with no policy file, and upstream's
//! auto-generated entity permit).
use super::notes::{NoStatements, Watching, must_refuse, nothing, script_then_faults};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind::{AgentForPerson, Person, Platform};
use temper_sim::{Failure, Sim};

fn script(sim: &mut Sim<NoStatements>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    must_refuse(sim, checks, seed, ("NoteOpen", "note-script", Person))?;
    must_refuse(sim, checks, seed, ("NoteOpen", "note-script", AgentForPerson))?;
    must_refuse(sim, checks, seed, ("NoteOpen", "note-script", Platform))?;
    must_refuse(sim, checks, seed, ("BareOpen", "bare-script", Person))
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<NoStatements>(seed, nothing, script)
}
