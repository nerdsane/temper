//! covers = ["S-POLICY-01"]
//! route = "dst"
//!
//! An app's policy is one default-deny set, with no implicit permit and no fallback. What no statement permits does
//! not move: an action no statement names, a type no statement names, which is what v1's type with no policy file
//! was and got an implicit permit, and a caller kind no statement names, the platform and an app among them, since
//! no kind holds a built-in permit as upstream's did. A permit for one kind stops at that kind, and a forbid beats a
//! permit. What a statement does permit moves, so none of this holds by refusing everything, and the same holds
//! under the seed's faults and workload on every view of every log.
use super::notes::{Notes, Watching, must_apply, must_refuse, says, script_then_faults};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind::{AgentForPerson, Anonymous, App, Person, Platform};
use temper_sim::{Failure, Sim};

const NOTE: &str = "note-script";
const OTHER_NOTE: &str = "note-script-agent";

fn script(sim: &mut Sim<Notes>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    must_apply(sim, checks, seed, ("NoteOpen", NOTE, Person))?;
    must_apply(sim, checks, seed, ("NoteTouch", NOTE, Person))?;
    must_apply(sim, checks, seed, ("NoteOpen", OTHER_NOTE, AgentForPerson))?;
    must_refuse(sim, checks, seed, ("NotePin", NOTE, Person))?;
    must_refuse(sim, checks, seed, ("NotePin", NOTE, AgentForPerson))?;
    must_refuse(sim, checks, seed, ("BareOpen", "bare-script-person", Person))?;
    must_refuse(sim, checks, seed, ("BareOpen", "bare-script-agent", AgentForPerson))?;
    must_refuse(sim, checks, seed, ("BareOpen", "bare-script-platform", Platform))?;
    must_refuse(sim, checks, seed, ("NoteTouch", NOTE, Anonymous))?;
    must_refuse(sim, checks, seed, ("NoteTouch", NOTE, App))?;
    must_refuse(sim, checks, seed, ("NoteTouch", NOTE, Platform))?;
    must_refuse(sim, checks, seed, ("NoteOpen", "note-script-platform", Platform))?;
    must_refuse(sim, checks, seed, ("NoteAgentOnly", NOTE, Person))?;
    must_apply(sim, checks, seed, ("NoteAgentOnly", NOTE, AgentForPerson))?;
    must_refuse(sim, checks, seed, ("NoteSeal", NOTE, Person))?;
    must_apply(sim, checks, seed, ("NoteTouch", NOTE, Person))
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Notes>(seed, says, script)
}
