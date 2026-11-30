//! OPEN-1 (section 8), G-BUMP: a node that takes back an actor it held raises the epoch like any
//! other takeover, so what its earlier life sent lands in an area no restore reads again.
//! Removed: the node reclaims under its old epoch, and a write from its earlier life lands
//! behind its new `Snap` in the same area, and is restored.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    epoch: u8,
    up: bool,
    reclaimed: bool,
    old_write_on_the_wire: bool,
    old_write_landed: bool,
    new_snap_stored: bool,
    old_write_in_new_snap: bool,
    old_write_landed_behind_new_snap: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    SendOldWrite,
    Crash,
    Reclaim,
    StoreNewSnap,
    OldWriteLands,
}

fn restore_holds_the_old_write(s: &State) -> bool {
    if !s.new_snap_stored {
        s.old_write_landed
    } else {
        s.old_write_in_new_snap || (s.epoch == 1 && s.old_write_landed)
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            epoch: 1,
            up: true,
            reclaimed: false,
            old_write_on_the_wire: false,
            old_write_landed: false,
            new_snap_stored: false,
            old_write_in_new_snap: false,
            old_write_landed_behind_new_snap: false,
        }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::SendOldWrite, Step::Crash, Step::Reclaim, Step::StoreNewSnap, Step::OldWriteLands]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::SendOldWrite if s.up && !s.old_write_on_the_wire && !s.old_write_landed && s.epoch == 1 => {
                t.old_write_on_the_wire = true;
            }
            Step::Crash if s.up && s.old_write_on_the_wire => t.up = false,
            Step::Reclaim if !s.up => {
                t.up = true;
                t.reclaimed = true;
                t.epoch = if self.rule { 2 } else { 1 };
            }
            Step::StoreNewSnap if s.reclaimed && !s.new_snap_stored => {
                t.new_snap_stored = true;
                t.old_write_in_new_snap = s.old_write_landed;
            }
            Step::OldWriteLands if s.old_write_on_the_wire => {
                t.old_write_on_the_wire = false;
                t.old_write_landed = true;
                t.old_write_landed_behind_new_snap = s.new_snap_stored;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_write_stored_after_a_later_snap_is_never_restored", |_, s: &State| {
                !(s.old_write_landed_behind_new_snap && restore_holds_the_old_write(s))
            }),
            Property::sometimes("a_write_from_an_earlier_life_lands_behind_the_new_snap", |_, s: &State| s.old_write_landed_behind_new_snap),
        ]
    }
}
