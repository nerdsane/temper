//! An agent's kind (S-AUTH-08): the agent type apps read, from a Quint app through the one loader to the real machine.
use crate::Entry;

mod a_guard_reads_an_agents_kind;
mod world;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_guard_reads_an_agents_kind",
    run: a_guard_reads_an_agents_kind::run,
}];
