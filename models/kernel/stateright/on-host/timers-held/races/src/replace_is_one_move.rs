//! A replace is a Cancel and an Arm in one move (3.1), so the actor holds the old arming or the
//! new one at every position. Removed: the two are separate commits, and a failure between them
//! leaves no arming at all, with no fire and no record.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    old_arming_live: bool,
    new_arming_live: bool,
    replace_begun: bool,
    holder_failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Replace,
    ArmTheNewOne,
    HolderFails,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { old_arming_live: true, new_arming_live: false, replace_begun: false, holder_failed: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Replace, Step::ArmTheNewOne, Step::HolderFails]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Replace if !s.replace_begun && !s.holder_failed => {
                t.replace_begun = true;
                t.old_arming_live = false;
                t.new_arming_live = self.rule;
            }
            Step::ArmTheNewOne if !self.rule && s.replace_begun && !s.new_arming_live && !s.holder_failed => t.new_arming_live = true,
            Step::HolderFails if !s.holder_failed => t.holder_failed = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_replace_never_leaves_the_actor_without_an_arming", |_, s: &State| {
                !s.holder_failed || s.old_arming_live || s.new_arming_live
            }),
            Property::sometimes("a_replace_commits_and_then_the_holder_fails", |_, s: &State| s.replace_begun && s.holder_failed),
        ]
    }
}
