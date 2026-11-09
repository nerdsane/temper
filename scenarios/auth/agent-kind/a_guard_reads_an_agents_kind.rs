//! covers = ["S-AUTH-08"]
//! route = "dst"
//!
//! An app says in Quint who may move by an agent's kind, and the real machine reads that kind in the one step. Of
//! two kinds a guard names, an agent of either applies and an agent of any other kind, or of none, is refused. So is
//! everyone who is no agent, each of whom has no kind at all: a person, an app, the platform and no one. A person
//! passes a guard that says a person passes it, and nothing about the kind does that.
//!
//! The kind stays with who armed a move. A timer armed by a helper fires as that helper and applies, across a restart
//! of every node and the seed's faults, and one armed by anyone else fires and is refused, since a stored principal
//! is what a follow-on acts as (S-AUTH-07).
use std::sync::OnceLock;

use temper_ir::kinds::App;
use temper_ir::kinds::principal::Principal;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_step::TransitionTable;

use super::world::{
    Armed, Asked, CAPPED, Ends, GUARDED, HELPER, OPEN, PERSON_OR_HELPER, Plan, REVIEWER, SERVICE, agent, an_app,
    bare_agent, loaded, no_one, person, run as run_seed, the_platform,
};
use crate::Ending;

const NOTE_ID: &str = "the-note";

static APP: OnceLock<Result<App, String>> = OnceLock::new();

fn app() -> &'static Result<App, String> {
    APP.get_or_init(|| loaded(GUARDED))
}

#[derive(Debug)]
struct Guarded;
impl MoveTable for Guarded {
    fn table() -> TransitionTable {
        let served = app().clone().expect("run reads the app before any machine is made");
        TransitionTable::new(served)
    }
    fn serving() -> Serving {
        Serving {
            bundle: "guarded".to_owned(),
            control_position: 0,
        }
    }
}

/// Who a move's guard must let through, and who it must not.
fn the_callers() -> Vec<(Principal, Ends, Ends)> {
    vec![
        (agent(Some(HELPER)), Ends::Applied, Ends::Applied),
        (agent(Some(SERVICE)), Ends::Applied, Ends::Guarded),
        (agent(Some(REVIEWER)), Ends::Guarded, Ends::Guarded),
        (agent(None), Ends::Guarded, Ends::Guarded),
        (bare_agent(), Ends::Guarded, Ends::Guarded),
        (person(), Ends::Guarded, Ends::Applied),
        // No statement lets these make either move, so they hear the policy and nothing of a guard (Sesh, decision 99).
        (an_app(), Ends::PolicyRefused, Ends::PolicyRefused),
        (the_platform(), Ends::PolicyRefused, Ends::PolicyRefused),
        (no_one(), Ends::PolicyRefused, Ends::PolicyRefused),
    ]
}

fn the_plan() -> Plan {
    let mut moves = Vec::new();
    let mut armed = Vec::new();
    for (at, (who, capped, person_or_helper)) in the_callers().into_iter().enumerate() {
        moves.push(Asked::new(CAPPED, NOTE_ID, &who, capped));
        moves.push(Asked::new(PERSON_OR_HELPER, NOTE_ID, &who, person_or_helper));
        armed.push(Armed {
            fired: Asked::new(CAPPED, &format!("armed-{at}"), &who, capped),
        });
    }
    Plan {
        opening: vec![Asked::new(OPEN, NOTE_ID, &person(), Ends::Applied)],
        moves,
        armed,
    }
}

pub fn run(seed: u64) -> Ending {
    if let Err(why) = app() {
        return Ending::failed(String::new(), why.clone());
    }
    run_seed::<MachineFrom<Guarded>>(seed, &the_plan())
}
