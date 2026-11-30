//! G-RECHECK on reads (4.9, "an answer, reply or send is released only after..."): a read's
//! reply passes the same recheck as a write's. Removed: a replaced holder answers from its view.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    epoch_moved_on: bool,
    new_owner_answered_a_commit: bool,
    a_read_saw_it: bool,
    a_read_missed_it: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewOwnerWinsTheEpoch,
    NewOwnerCommits,
    OldHolderAnswersARead,
    NewOwnerAnswersARead,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewOwnerWinsTheEpoch, Step::NewOwnerCommits, Step::OldHolderAnswersARead, Step::NewOwnerAnswersARead]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NewOwnerWinsTheEpoch if !s.epoch_moved_on => t.epoch_moved_on = true,
            Step::NewOwnerCommits if s.epoch_moved_on && !s.new_owner_answered_a_commit => t.new_owner_answered_a_commit = true,
            Step::OldHolderAnswersARead if !s.a_read_missed_it && (!self.rule || !s.epoch_moved_on) => {
                t.a_read_missed_it = s.new_owner_answered_a_commit;
            }
            Step::NewOwnerAnswersARead if s.new_owner_answered_a_commit => t.a_read_saw_it = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_read_sees_every_earlier_answer", |_, s: &State| !s.a_read_missed_it),
            Property::sometimes("a_read_after_the_commit_sees_it", |_, s: &State| s.a_read_saw_it),
        ]
    }
}
