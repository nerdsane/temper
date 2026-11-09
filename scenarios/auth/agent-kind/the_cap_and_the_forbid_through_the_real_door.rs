//! covers = ["S-AUTH-08"]
//! route = "dst"
//!
//! An app's policy in Quint says who moves by an agent's kind, and Cedar decides it on the real machine: the cap as a
//! permit and as a forbid, a forbid naming a kind, with and without a condition, and a permit naming one. Of the kinds
//! the cap names, an agent of either moves, and one of any other kind does not.
//!
//! An unknown or absent kind fails closed: an agent of no known kind gets no further than one of any kind, so it is
//! stopped by the forbid naming a kind as much as the kind it names. A person has no kind, and a statement about one
//! neither lets a person through nor stops one. Nor is what a caller says of itself a kind: an input key and a record's
//! field named like one change no decision (S-AUTH-05).
//!
//! The kind stays with who armed a move, across a restart of every node and the seed's faults: a fire decides as its
//! arming's caller, by the same door (S-AUTH-07).
use temper_ir::kinds::principal::Principal;

use super::world::{
    AGENT_KIND, Armed, Asked, CAPPED, Decides, Ends, HELPER, OPEN, PLATFORM_TOKEN, Plan, Policed, REVIEWER, SERVICE,
    TOLD_ITS_KIND, agent, an_app, bare_agent, no_one, person, policed_app, run as run_seed, the_platform,
};
use crate::Ending;

const NOTE_ID: &str = "the-note";

fn the_callers() -> Vec<(Principal, Decides)> {
    vec![
        (agent(Some(HELPER)), Decides::IN_THE_CAP),
        (agent(Some(SERVICE)), Decides::IN_THE_CAP),
        (agent(Some(REVIEWER)), Decides::A_REVIEWER),
        (agent(Some(PLATFORM_TOKEN)), Decides::A_PLATFORM_TOKEN),
        (agent(None), Decides::STOPPED),
        (bare_agent(), Decides::STOPPED),
        (person(), Decides::A_PERSON),
        (an_app(), Decides::STOPPED),
        (the_platform(), Decides::STOPPED),
        (no_one(), Decides::STOPPED),
    ]
}

fn the_plan() -> Plan {
    let mut moves = Vec::new();
    let mut armed = Vec::new();
    for (at, (who, decides)) in the_callers().into_iter().enumerate() {
        for (action, ends) in decides.moves() {
            moves.push(Asked::new(action, NOTE_ID, &who, ends));
        }
        // Saying a kind in its input gets a caller no further than the cap would have.
        moves.push(Asked::new(TOLD_ITS_KIND, NOTE_ID, &who, decides.capped).saying(AGENT_KIND, HELPER));
        armed.push(Armed {
            fired: Asked::new(CAPPED, &format!("armed-{at}"), &who, decides.capped),
        });
    }
    Plan {
        opening: vec![Asked::new(OPEN, NOTE_ID, &person(), Ends::Applied).saying(AGENT_KIND, HELPER)],
        moves,
        armed,
    }
}

pub fn run(seed: u64) -> Ending {
    if let Err(why) = policed_app() {
        return Ending::failed(String::new(), why.clone());
    }
    run_seed::<Policed>(seed, &the_plan())
}
