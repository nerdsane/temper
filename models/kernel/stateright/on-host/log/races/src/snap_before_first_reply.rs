//! NEW_OWNER_SNAPSHOT = BeforeFirstReply (2.2, 4.9): a new owner stores its `Snap` before it
//! serves. With no fence at the store, the `Snap` is what cuts off the old holder's late writes.
//! Removed: the new owner serves at once, and a restore takes every area's writes in epoch
//! order, the only history left, so a late write joins a history the new owner already served.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    epoch_moved_on: bool,
    list_read_with_late_write: Option<bool>,
    snap_stored: bool,
    served: bool,
    late_write_landed: bool,
    late_write_landed_after_serving: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewOwnerWinsTheEpoch,
    NewOwnerLoads,
    NewOwnerStoresSnap,
    NewOwnerServes,
    LateWriteLands,
}

impl Race {
    fn restore_holds_the_late_write(&self, s: &State) -> bool {
        if self.rule && s.snap_stored { s.list_read_with_late_write == Some(true) } else { s.late_write_landed }
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewOwnerWinsTheEpoch, Step::NewOwnerLoads, Step::NewOwnerStoresSnap, Step::NewOwnerServes, Step::LateWriteLands]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NewOwnerWinsTheEpoch if !s.epoch_moved_on => t.epoch_moved_on = true,
            Step::NewOwnerLoads if s.epoch_moved_on && s.list_read_with_late_write.is_none() => t.list_read_with_late_write = Some(s.late_write_landed),
            Step::NewOwnerStoresSnap if self.rule && s.list_read_with_late_write.is_some() && !s.snap_stored => t.snap_stored = true,
            Step::NewOwnerServes if !s.served && s.list_read_with_late_write.is_some() && (s.snap_stored || !self.rule) => t.served = true,
            Step::LateWriteLands if !s.late_write_landed => {
                t.late_write_landed = true;
                t.late_write_landed_after_serving = s.served;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_write_landing_after_the_new_owner_served_is_never_restored", |m: &Race, s: &State| {
                !(s.late_write_landed_after_serving && m.restore_holds_the_late_write(s))
            }),
            Property::sometimes("a_late_write_lands_after_the_new_owner_served", |_, s: &State| s.late_write_landed_after_serving),
        ]
    }
}
