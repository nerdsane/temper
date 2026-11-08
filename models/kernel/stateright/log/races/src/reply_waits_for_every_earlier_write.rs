//! G-ACK with more than one write on its way (section 7 keeps pipelined writes out of the main
//! model): a restore stops at the first empty spot, so a reply waits until its write and every
//! earlier write are stored. Removed: a reply waits only for its own write, which can land first.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    first_write_stored: bool,
    second_write_stored: bool,
    second_write_answered: bool,
    holder_crashed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FirstWriteLands,
    SecondWriteLands,
    ReplyToTheSecondWrite,
    HolderCrashes,
}

/// The restore holds the second write only if the first is there too: a gap ends the area.
fn restore_holds_the_second_write(s: &State) -> bool {
    s.first_write_stored && s.second_write_stored
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::FirstWriteLands, Step::SecondWriteLands, Step::ReplyToTheSecondWrite, Step::HolderCrashes]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::FirstWriteLands if !s.first_write_stored && !s.holder_crashed => t.first_write_stored = true,
            Step::SecondWriteLands if !s.second_write_stored && !s.holder_crashed => t.second_write_stored = true,
            Step::ReplyToTheSecondWrite if !s.second_write_answered && !s.holder_crashed && s.second_write_stored && (s.first_write_stored || !self.rule) => {
                t.second_write_answered = true;
            }
            Step::HolderCrashes if !s.holder_crashed => t.holder_crashed = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_every_restore_after_a_crash", |_, s: &State| {
                !(s.second_write_answered && s.holder_crashed) || restore_holds_the_second_write(s)
            }),
            Property::sometimes("the_second_write_lands_first_and_is_answered_after_the_first", |_, s: &State| {
                s.second_write_answered && s.holder_crashed
            }),
        ]
    }
}
