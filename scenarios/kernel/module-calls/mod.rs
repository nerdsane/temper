//! A calling module runs on a node after the commit that asked for it (S-MODULE-11): each call it makes goes through the one
//! door to a declared destination and its reply comes back to the module, a run keeps to its most calls (S-MODULE-09), and
//! its result goes to the spec, which picks the move (S-MODULE-06). On the one real machine through the simulator, with the
//! real host running what admission compiled and a stand-in at the destination's address.
use crate::Entry;

mod a_calling_module_asks_once_and_takes_its_answer;
mod a_run_past_its_most_calls_sends_nothing_more;
mod modules;
mod under_faults_each_run_sends_each_call_once;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_calling_module_asks_once_and_takes_its_answer",
        run: a_calling_module_asks_once_and_takes_its_answer::run,
    },
    Entry {
        name: "a_run_past_its_most_calls_sends_nothing_more",
        run: a_run_past_its_most_calls_sends_nothing_more::run,
    },
    Entry {
        name: "under_faults_each_run_sends_each_call_once",
        run: under_faults_each_run_sends_each_call_once::run,
    },
];
