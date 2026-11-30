//! An app a node was started with, which it holds from its start, is served there whether or not a pointer on its
//! board names it: a node started with `--app` and no `--stores` has none, and its app's index, taken up by a read-only
//! start, still gets its pass (S-READ-04: an index's pass starts when its app is served here, `INDEX_PASS_AFTER_START`;
//! review rv-b6ae8fde55). Serve asks `temper_host::node_task::apps_served_here` which apps it serves, from its board and
//! the apps it was started with, and hears each served app's index from `TakenUp`.
//!
//! The run's app's index is taken up under `EPOCH` on a node whose board is empty and that was started with the app: the
//! apps it serves must name the app, and the index is heard under `EPOCH`.
//!
//! check = "an_index_of_an_app_started_with_is_heard_with_no_pointer"
//! covers = ["S-READ-04"]
//! route = "dst"

use core::task::{Context, Waker};

use crate::Ending;
use crate::suite::mbt::ThingsMachine;
use temper_host::node_task::{TakenUp, apps_served_here, index_of};
use temper_kernel::commit::index::INDEX_ACTOR;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Sim;

/// The epoch the run's start takes the index up under.
const EPOCH: u64 = 7;

pub fn an_index_of_an_app_started_with_is_heard_with_no_pointer(_seed: u64) -> Ending {
    let Ok(RunningScope::Actor(index)) = mint_running(&Sim::<ThingsMachine>::runtime_actor(INDEX_ACTOR)) else {
        return Ending::failed(String::new(), "the run's index has no app's name");
    };
    let app = index.app().app_key_prefix();
    let turn = Context::from_waker(Waker::noop());
    let taken_up = TakenUp::default();
    // The work's first turn, whose waker each take-up from now on tells.
    let _ = taken_up.heard(&turn, &[]);
    taken_up.told(&index, EPOCH);
    let served = apps_served_here(&[], std::slice::from_ref(&app));
    if served != [app.clone()] {
        return Ending::failed(
            String::new(),
            format!("a node started with {app} and no pointer serves {served:?}"),
        );
    }
    let indexes: Vec<_> = served
        .iter()
        .filter_map(|prefix| match mint_running(&index_of(prefix)) {
            Ok(RunningScope::Actor(handle)) => Some(handle),
            _ => None,
        })
        .collect();
    let heard = taken_up.heard(&turn, &indexes);
    if heard != [(index_of(&app), EPOCH)] {
        return Ending::failed(String::new(), format!("heard {heard:?} of the app it was started with"));
    }
    Ending::passed(crate::trace_of(&format!("{heard:?}")))
}
