//! G-BUMP, Acquire (4.1): a takeover is one conditional write on the epoch record, so one
//! epoch has one holder (SC-1). Removed: a node writes the epoch it read plus one, unconditionally.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    epoch: u8,
    epoch_read: [Option<u8>; 2],
    epoch_held: [Option<u8>; 2],
    a_write_was_refused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ReadEpoch(usize),
    WriteEpoch(usize),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ReadEpoch(0), Step::ReadEpoch(1), Step::WriteEpoch(0), Step::WriteEpoch(1)]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ReadEpoch(n) if s.epoch_read[n].is_none() && s.epoch_held[n].is_none() => {
                t.epoch_read[n] = Some(s.epoch);
            }
            Step::WriteEpoch(n) => {
                let read = s.epoch_read[n]?;
                t.epoch_read[n] = None;
                if self.rule && s.epoch != read {
                    t.a_write_was_refused = true;
                } else {
                    t.epoch = read + 1;
                    t.epoch_held[n] = Some(read + 1);
                }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("one_holder_per_epoch", |_, s: &State| s.epoch_held[0].is_none() || s.epoch_held[0] != s.epoch_held[1]),
            Property::sometimes("the_loser_of_a_takeover_is_refused", |_, s: &State| s.a_write_was_refused),
        ]
    }
}
