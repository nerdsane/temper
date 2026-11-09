//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A permit is for a record, and a record is committed in the actor its id names. So a caller every statement lets open
//! a note can't open one at another note's actor, under another id or as another type with that id. Such a move finds
//! nothing here and makes nothing, whoever asks. Beside it each record's own moves, on its own actor, end as the list
//! says, and whatever the faults do.
use super::judge::{Asked, Ends, run_moves, shuffled};
use super::twins::{ALICE, DAVE, ECHO, NOTE, Named, TwinApp, actor_of, asked, open};
use crate::Ending;
use temper_sim::{Options, Schedule};

const HERE: Named<'static> = (NOTE, "here");
const THERE: Named<'static> = (NOTE, "there");
/// Another type's record, under the id of the one that is here. No move runs at its own actor, so no fault that re-aims a
/// request can make it there, and it is made nowhere.
const AS_ANOTHER_TYPE: Named<'static> = (ECHO, "here");
/// An actor of the other type, which a note under its id reaches.
const OF_ANOTHER_TYPE: Named<'static> = (ECHO, "elsewhere");
const NOTE_LIKE_IT: Named<'static> = (NOTE, "elsewhere");

/// This move, at the actor of `reached`, which holds no record it names.
fn at_another_actor(reached: Named<'_>, opening: Asked) -> Asked {
    Asked {
        actor: actor_of(reached),
        ends: Ends::NoSuchRecord,
        ..opening
    }
}

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "a_permit_moves_only_a_record_of_its_actor");
    let opens = [open(HERE, &mut rng), open(THERE, &mut rng)];
    let moves = vec![
        asked(HERE, "Mine", ALICE, &mut rng),
        asked(THERE, "Mine", ALICE, &mut rng),
        asked(HERE, "Stamp", DAVE, &mut rng),
        at_another_actor(HERE, open((NOTE, "of-no-actor-here"), &mut rng)),
        at_another_actor(THERE, open((NOTE, "of-no-actor-here"), &mut rng)),
        at_another_actor(HERE, open(AS_ANOTHER_TYPE, &mut rng)),
        at_another_actor(OF_ANOTHER_TYPE, open(NOTE_LIKE_IT, &mut rng)),
    ];
    let walk = shuffled(moves.clone(), &mut rng);
    run_moves::<TwinApp>(seed, Options::default(), &opens, moves, &walk)
}
