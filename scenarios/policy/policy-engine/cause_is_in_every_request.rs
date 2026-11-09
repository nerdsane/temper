//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! The cause is always in the request, whatever started the move, and a statement can say "follow-ons only". A
//! move permitted only as a timer's fire is refused to a caller who asks it and applied when it fires. One
//! permitted only on a request is applied when a caller asks it, and a fire of it is journaled as refused, with
//! its record untouched. The fire is the real one, on the one node where the pinned runtime keeps its timer facts.
use super::judge::{Asked, Ends, Fires, run_fires};
use super::twins::{ALICE, DAVE, NOTE, Named, TwinApp, action_name, actor_of, asked, caller, open, request_of};
use crate::Ending;
use temper_sim::Schedule;

const FIRED: Named<'static> = (NOTE, "fired");
const STAMPED: Named<'static> = (NOTE, "stamped");
const DIRECT: Named<'static> = (NOTE, "direct");

/// A fire of this kind of move on this note, started by Alice.
fn fire(at: Named<'_>, kind: &str, ends: Ends) -> Asked {
    Asked {
        actor: actor_of(at),
        request: request_of(at.1, &action_name(NOTE, kind), &caller(ALICE), vec![]),
        ends,
    }
}

/// A look at a note: a move no statement names.
fn look_at_note(actor: &str) -> Asked {
    let record_id = actor.strip_prefix("note-").unwrap_or(actor);
    Asked {
        actor: actor.to_owned(),
        request: request_of(record_id, &action_name(NOTE, "Nobody"), &caller(DAVE), vec![]),
        ends: Ends::PolicyRefused,
    }
}

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "cause_is_in_every_request");
    let plan = Fires {
        opens: [FIRED, STAMPED, DIRECT].map(|at| open(at, &mut rng)).to_vec(),
        fires: vec![
            fire(FIRED, "Settle", Ends::Applied),
            fire(STAMPED, "Stamp", Ends::PolicyRefused),
        ],
        asked: vec![
            asked(DIRECT, "Settle", ALICE, &mut rng),
            asked(DIRECT, "Stamp", ALICE, &mut rng),
        ],
        looks: [FIRED, STAMPED].map(|at| look_at_note(&actor_of(at))).to_vec(),
    };
    run_fires::<TwinApp>(seed, &plan)
}
