//! An app's index taken up on a node before the app's pointer is on its board gets its pass when the app is served,
//! not before (S-READ-04: an index's pass starts when its app is served here, `INDEX_PASS_AFTER_START`; focus,
//! 23 Nov, a Forum post). Serve keeps each index a start took up under that index's own scope
//! (`temper_host::node_task::TakenUp`, S-TENANT-01), and the work off its handlers looks up the index of each app its
//! board serves, so one whose app has no pointer yet stays kept until it has one.
//!
//! The run's app's index is taken up under `EPOCH`, then heard: once with the board serving no app, when nothing is
//! due; once serving the app, when the index is due under `EPOCH`; and once more, when nothing is due again.
//!
//! check = "an_index_taken_up_before_its_pointer_is_heard_once_served"
//! covers = ["S-READ-04"]
//! route = "dst"

use core::task::{Context, Waker};

use crate::suite::mbt::ThingsMachine;
use crate::{Ending, Entry};
use temper_host::node_task::{TakenUp, index_of};
use temper_kernel::commit::index::INDEX_ACTOR;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Sim;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "an_index_taken_up_before_its_pointer_is_heard_once_served",
    run: an_index_taken_up_before_its_pointer_is_heard_once_served,
}];

/// The epoch the run's start takes the index up under.
const EPOCH: u64 = 7;

pub fn an_index_taken_up_before_its_pointer_is_heard_once_served(_seed: u64) -> Ending {
    let trace = String::new();
    let Ok(RunningScope::Actor(index)) = mint_running(&Sim::<ThingsMachine>::runtime_actor(INDEX_ACTOR)) else {
        return Ending::failed(trace, "the run's index has no app's name");
    };
    let app = index.app().app_key_prefix();
    let turn = Context::from_waker(Waker::noop());
    let taken_up = TakenUp::default();
    // The work's first turn, whose waker each take-up from now on tells.
    let _ = taken_up.heard(&turn, &[]);
    taken_up.told(&index, EPOCH);
    let unserved = taken_up.heard(&turn, &[]);
    if !unserved.is_empty() {
        return Ending::failed(
            trace,
            format!("heard {unserved:?} before its app's pointer is on the board"),
        );
    }
    let served = taken_up.heard(&turn, std::slice::from_ref(&index));
    if served != [(index_of(&app), EPOCH)] {
        return Ending::failed(trace, format!("heard {served:?} once its app was served"));
    }
    let again = taken_up.heard(&turn, std::slice::from_ref(&index));
    if !again.is_empty() {
        return Ending::failed(trace, format!("heard {again:?} a second time"));
    }
    Ending::passed(trace)
}
