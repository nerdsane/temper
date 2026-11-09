//! F-M9, G-RECHECK on Deliver, M-4: with the fence at the reply a replaced holder's Load can read a
//! Send that one more replaced holder stored and nobody answered, which the next owner's pending
//! Snap leaves out. So a send reads the epoch record as a reply does.
//! Removed: 4.3's Deliver, with no epoch test. The message leaves from a commit that no later
//! restore holds.
//!
//! At the start the next owner has read its list, without the Send, and its Snap is on the way.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    late_send_stored: bool,
    next_snap_stored: bool,
    replaced_holders_view_has_it: bool,
    message_on_wire: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    LateSendLands,
    ReplacedHolderLoads,
    ReplacedHolderDelivers,
    NextOwnersSnapLands,
}

fn restore_holds_the_send(s: &State) -> bool {
    s.late_send_stored && !s.next_snap_stored
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::LateSendLands, Step::ReplacedHolderLoads, Step::ReplacedHolderDelivers, Step::NextOwnersSnapLands]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::LateSendLands if !s.late_send_stored => t.late_send_stored = true,
            Step::ReplacedHolderLoads if !s.replaced_holders_view_has_it && restore_holds_the_send(s) => t.replaced_holders_view_has_it = true,
            // G-RECHECK fails for a replaced holder, always
            Step::ReplacedHolderDelivers if !self.rule && s.replaced_holders_view_has_it => t.message_on_wire = true,
            Step::NextOwnersSnapLands if !s.next_snap_stored => t.next_snap_stored = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("messages_come_only_from_commits", |_, s: &State| !s.message_on_wire || restore_holds_the_send(s)),
            Property::sometimes("a_replaced_holders_view_holds_a_send_the_next_snap_leaves_out", |_, s: &State| s.replaced_holders_view_has_it && s.next_snap_stored),
        ]
    }
}
