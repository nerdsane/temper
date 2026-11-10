//! NEW_OWNER_SNAPSHOT (2.2, 4.9) for timers: with the fence at the reply, a replaced holder's fire
//! can reach the store after the new holder fired the same arming. The new holder's `Snap` cuts
//! the old area off, so the restore holds one fire. Removed: a restore takes every area's
//! writes in epoch order, and SC-4 breaks over it.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    old_holders_fire_on_the_wire: bool,
    old_holders_fire_landed: bool,
    took_over: bool,
    list_holds_the_old_fire: bool,
    new_holder_fired: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    OldHolderFires,
    OldFireLands,
    NewHolderTakesOverAndLoads,
    NewHolderFiresIfLive,
}

impl Race {
    fn fires_in_the_restore(&self, s: &State) -> u8 {
        let old = if self.rule && s.took_over { s.list_holds_the_old_fire } else { s.old_holders_fire_landed };
        old as u8 + s.new_holder_fired as u8
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::OldHolderFires, Step::OldFireLands, Step::NewHolderTakesOverAndLoads, Step::NewHolderFiresIfLive]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::OldHolderFires if !s.old_holders_fire_on_the_wire && !s.took_over => t.old_holders_fire_on_the_wire = true,
            Step::OldFireLands if s.old_holders_fire_on_the_wire && !s.old_holders_fire_landed => t.old_holders_fire_landed = true,
            Step::NewHolderTakesOverAndLoads if !s.took_over => {
                t.took_over = true;
                t.list_holds_the_old_fire = s.old_holders_fire_landed;
            }
            Step::NewHolderFiresIfLive if s.took_over && !s.list_holds_the_old_fire && !s.new_holder_fired => t.new_holder_fired = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("each_arming_fires_at_most_once_in_every_restore", |m: &Race, s: &State| m.fires_in_the_restore(s) <= 1),
            Property::sometimes("the_old_fire_lands_after_the_new_holder_fired", |_, s: &State| s.old_holders_fire_landed && s.new_holder_fired),
        ]
    }
}
