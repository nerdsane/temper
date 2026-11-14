//! G-RECHECK on repeats. Protocol 4.2 says a replaced holder that loads again may answer repeats
//! because they "come from confirmed records". With a fence at the reply that no longer holds:
//! a load can read a stored write that no holder answered and that the next owner's pending
//! `Snap` drops. So a repeat's reply passes the recheck too.
//! Removed: a replaced holder that reloaded answers a repeat from its view.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// At the start the new owner has read its list, without the late write, and its `Snap` is on the wire.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    late_write_landed: bool,
    new_snap_stored: bool,
    replaced_holder_view_has_it: bool,
    answered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    LateWriteLands,
    ReplacedHolderLoads,
    ReplacedHolderAnswersARepeat,
    NewOwnerSnapLands,
}

fn restore_holds_the_late_write(s: &State) -> bool {
    s.late_write_landed && !s.new_snap_stored
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::LateWriteLands, Step::ReplacedHolderLoads, Step::ReplacedHolderAnswersARepeat, Step::NewOwnerSnapLands]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::LateWriteLands if !s.late_write_landed => t.late_write_landed = true,
            Step::ReplacedHolderLoads if !s.replaced_holder_view_has_it && restore_holds_the_late_write(s) => t.replaced_holder_view_has_it = true,
            Step::ReplacedHolderAnswersARepeat if !self.rule && s.replaced_holder_view_has_it => t.answered = true,
            Step::NewOwnerSnapLands if !s.new_snap_stored => t.new_snap_stored = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_every_later_restore", |_, s: &State| !s.answered || restore_holds_the_late_write(s)),
            Property::sometimes("a_replaced_holder_loads_a_write_the_next_snap_drops", |_, s: &State| s.replaced_holder_view_has_it && s.new_snap_stored),
        ]
    }
}
