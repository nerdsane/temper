//! F-M10, G-RECHECK on G-MDEDUP, S-2 for a repeat, M-3: a replaced holder's Load can read a decision
//! nobody answered, which the next owner's pending Snap leaves out. So the repeat's answer reads the
//! epoch record as any reply does.
//! Removed: 4.3's answer from the index, with no epoch test. Its sender journals an outcome that the
//! receiver's next owner never decided, and may decide otherwise.
//!
//! At the start the next owner has read its list, without the decision, and its Snap is on the way.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    late_decision_stored: bool,
    next_snap_stored: bool,
    replaced_holders_view_has_it: bool,
    answered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    LateDecisionLands,
    ReplacedHolderLoads,
    ReplacedHolderAnswersARepeat,
    NextOwnersSnapLands,
}

fn restore_holds_the_decision(s: &State) -> bool {
    s.late_decision_stored && !s.next_snap_stored
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::LateDecisionLands, Step::ReplacedHolderLoads, Step::ReplacedHolderAnswersARepeat, Step::NextOwnersSnapLands]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::LateDecisionLands if !s.late_decision_stored => t.late_decision_stored = true,
            Step::ReplacedHolderLoads if !s.replaced_holders_view_has_it && restore_holds_the_decision(s) => t.replaced_holders_view_has_it = true,
            // G-RECHECK fails for a replaced holder, always
            Step::ReplacedHolderAnswersARepeat if !self.rule && s.replaced_holders_view_has_it => t.answered = true,
            Step::NextOwnersSnapLands if !s.next_snap_stored => t.next_snap_stored = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_answer_names_a_decision_in_the_restore", |_, s: &State| !s.answered || restore_holds_the_decision(s)),
            Property::sometimes("a_replaced_holders_view_holds_a_decision_the_next_snap_leaves_out", |_, s: &State| s.replaced_holders_view_has_it && s.next_snap_stored),
        ]
    }
}
