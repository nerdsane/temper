//! The seam's "atomic writes and sends", against a fence at the reply. A handler's write and its
//! send are one transaction, and the send leaves only through the recheck. A replaced holder's recheck
//! refuses, so its send is dropped, yet the write can land before the next owner's load and be
//! restored. So the new holder sends what its restored commits hold (`out` in the fold, 4.3).
//! Removed: the host's send is the only send, and the write is visible with its message lost.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    write_on_the_wire: bool,
    write_stored: bool,
    epoch_moved_on: bool,
    gate_refused: bool,
    new_owner_loaded_the_write: Option<bool>,
    message_sent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    HandlerWritesAndSends,
    WriteLands,
    GateReleasesTheSend,
    NewOwnerWinsTheEpoch,
    GateRefusesTheSend,
    NewOwnerLoads,
    NewOwnerSendsFromTheFold,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([
            Step::HandlerWritesAndSends,
            Step::WriteLands,
            Step::GateReleasesTheSend,
            Step::NewOwnerWinsTheEpoch,
            Step::GateRefusesTheSend,
            Step::NewOwnerLoads,
            Step::NewOwnerSendsFromTheFold,
        ]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::HandlerWritesAndSends if !s.write_on_the_wire && !s.epoch_moved_on => t.write_on_the_wire = true,
            Step::WriteLands if s.write_on_the_wire && !s.write_stored => t.write_stored = true,
            Step::GateReleasesTheSend if s.write_stored && !s.epoch_moved_on && !s.message_sent => t.message_sent = true,
            Step::NewOwnerWinsTheEpoch if !s.epoch_moved_on => t.epoch_moved_on = true,
            Step::GateRefusesTheSend if s.write_on_the_wire && s.epoch_moved_on && !s.message_sent && !s.gate_refused => t.gate_refused = true,
            Step::NewOwnerLoads if s.epoch_moved_on && s.new_owner_loaded_the_write.is_none() => t.new_owner_loaded_the_write = Some(s.write_stored),
            Step::NewOwnerSendsFromTheFold if self.rule && s.new_owner_loaded_the_write == Some(true) && !s.message_sent => t.message_sent = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_a_restored_commits_message_has_been_sent", |m: &Race, s: &State| {
                s.new_owner_loaded_the_write != Some(true) || s.message_sent || !at_rest(m, s)
            }),
            Property::sometimes("the_gate_refuses_and_the_new_holder_sends", |_, s: &State| {
                s.gate_refused && s.new_owner_loaded_the_write == Some(true) && s.message_sent
            }),
        ]
    }
}
