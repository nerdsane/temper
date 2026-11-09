//! G-LOAD (4.1, S-4): a node serves only what it loaded from the store, never its local disk
//! alone. Its database can hold a local commit that never reached the store.
//! Removed: a restarted node serves from its disk.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    on_disk: bool,
    stored: bool,
    down: bool,
    restarted: bool,
    view_has_the_write: bool,
    a_read_returned_it: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    HandlerCommitsLocally,
    Upload,
    Crash,
    RestartAndLoad,
    Read,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::HandlerCommitsLocally, Step::Upload, Step::Crash, Step::RestartAndLoad, Step::Read]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::HandlerCommitsLocally if !s.on_disk && !s.down && !s.restarted => t.on_disk = true,
            Step::Upload if s.on_disk && !s.stored && !s.down && !s.restarted => t.stored = true,
            Step::Crash if !s.down && !s.restarted && s.on_disk => t.down = true,
            Step::RestartAndLoad if s.down => {
                t.down = false;
                t.restarted = true;
                t.view_has_the_write = if self.rule { s.stored } else { s.on_disk };
            }
            Step::Read if s.restarted && s.view_has_the_write => t.a_read_returned_it = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_read_returns_only_what_is_in_the_store", |_, s: &State| !s.a_read_returned_it || s.stored),
            Property::sometimes("a_restarted_node_reads_a_stored_write", |_, s: &State| s.a_read_returned_it),
        ]
    }
}
