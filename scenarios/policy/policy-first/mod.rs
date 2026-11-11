//! Sesh, decision 99: policy decides first, so a refused caller hears only what the policy says. On the real machine
//! under its real door, through the simulator, under the seed's faults.
use crate::Entry;

mod a_forbid_of_nothing_lets_nothing_through;
mod a_nodes_door_asks_policy_first;
mod a_permit_hears_every_refusal;
mod a_role_given_lets_its_first_move_through;
mod a_statement_of_a_record_not_there_holds_nothing;
mod a_stranger_hears_one_answer_to_a_move;
mod a_stranger_hears_one_answer_to_a_read;
mod a_used_key_tells_a_stranger_nothing;
mod an_agent_holds_its_persons_grants;
mod an_owners_agent_does_all_an_owner_does;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "an_agent_holds_its_persons_grants",
        run: an_agent_holds_its_persons_grants::run,
    },
    Entry {
        name: "an_owners_agent_does_all_an_owner_does",
        run: an_owners_agent_does_all_an_owner_does::run,
    },
    Entry {
        name: "a_stranger_hears_one_answer_to_a_move",
        run: a_stranger_hears_one_answer_to_a_move::run,
    },
    Entry {
        name: "a_stranger_hears_one_answer_to_a_read",
        run: a_stranger_hears_one_answer_to_a_read::run,
    },
    Entry {
        name: "a_used_key_tells_a_stranger_nothing",
        run: a_used_key_tells_a_stranger_nothing::run,
    },
    Entry {
        name: "a_permit_hears_every_refusal",
        run: a_permit_hears_every_refusal::run,
    },
    Entry {
        name: "a_statement_of_a_record_not_there_holds_nothing",
        run: a_statement_of_a_record_not_there_holds_nothing::run,
    },
    Entry {
        name: "a_forbid_of_nothing_lets_nothing_through",
        run: a_forbid_of_nothing_lets_nothing_through::run,
    },
    Entry {
        name: "a_role_given_lets_its_first_move_through",
        run: a_role_given_lets_its_first_move_through::run,
    },
    Entry {
        name: "a_nodes_door_asks_policy_first",
        run: a_nodes_door_asks_policy_first::run,
    },
];
