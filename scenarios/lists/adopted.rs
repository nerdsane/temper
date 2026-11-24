//! A pointer adopted after an app's index was taken up wakes the work off the node's handlers, so the index's pass
//! starts with the adoption, not when unrelated work next wakes that work (S-READ-04: an index's pass starts when its
//! app is served here, `INDEX_PASS_AFTER_START`; review rv-b6ae8fde55). Serve's turn at its pointers tells `TakenUp`
//! which apps' indexes its board serves (`TakenUp::now_served`) once a row moves.
//!
//! The run's app's index is taken up under `EPOCH` while the board serves no app, and the work turns, hearing nothing.
//! The board then serves the app: that must wake the work's waker, and its next turn hears the index under `EPOCH`.
//!
//! check = "a_pointer_adopted_after_a_take_up_wakes_the_index_s_pass"
//! covers = ["S-READ-04"]
//! route = "dst"

use core::task::{Context, Waker};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Wake;

use crate::Ending;
use crate::suite::mbt::ThingsMachine;
use temper_host::node_task::{TakenUp, index_of};
use temper_kernel::commit::index::INDEX_ACTOR;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Sim;

/// The epoch the run's start takes the index up under.
const EPOCH: u64 = 7;

/// A waker that counts how often it is woken.
#[derive(Default)]
struct Wakes(AtomicUsize);

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn a_pointer_adopted_after_a_take_up_wakes_the_index_s_pass(_seed: u64) -> Ending {
    let Ok(RunningScope::Actor(index)) = mint_running(&Sim::<ThingsMachine>::runtime_actor(INDEX_ACTOR)) else {
        return Ending::failed(String::new(), "the run's index has no app's name");
    };
    let app = index.app().app_key_prefix();
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let turn = Context::from_waker(&waker);
    let taken_up = TakenUp::default();
    // The work's first turn, whose waker each take-up from now on tells.
    let _ = taken_up.heard(&turn, &[]);
    taken_up.told(&index, EPOCH);
    // The work turns on the take-up's wake, with no pointer on the board yet, and sleeps.
    let unserved = taken_up.heard(&turn, &[]);
    if !unserved.is_empty() {
        return Ending::failed(
            String::new(),
            format!("heard {unserved:?} before its app's pointer is on the board"),
        );
    }
    let asleep = wakes.0.load(Ordering::SeqCst);
    taken_up.now_served(std::slice::from_ref(&index));
    let woken = wakes.0.load(Ordering::SeqCst) - asleep;
    if woken == 0 {
        return Ending::failed(
            String::new(),
            "the board's adopting its app's pointer left the work asleep, its index's take-up kept",
        );
    }
    let heard = taken_up.heard(&turn, std::slice::from_ref(&index));
    if heard != [(index_of(&app), EPOCH)] {
        return Ending::failed(String::new(), format!("heard {heard:?} on the turn the adoption woke"));
    }
    Ending::passed(crate::trace_of(&format!("{woken} {heard:?}")))
}
