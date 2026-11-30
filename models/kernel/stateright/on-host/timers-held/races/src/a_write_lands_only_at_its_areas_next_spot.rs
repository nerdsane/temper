//! TM-2 (timers-held), G-POS (4.9), the log model's check in StoreReceive. A part is accepted only
//! at its own area's next spot. On the host one handler runs at a time per actor (S-LOG-06), so a
//! holder has one write on its way; two handlers at once would send two parts for one spot, as
//! here. Removed: the store takes any part, and two writes land where one was named.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// One epoch's area: its Snap fills spot 0, so the next spot is 1 + the writes stored.
#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    /// Each stored write's spot as its part named it, in the order stored.
    writes: Vec<u8>,
    /// The parts on their way: (spot, which handler).
    wire: Vec<(u8, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    StoreReceive(u8),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { writes: vec![], wire: vec![(1, 0), (1, 1)] }]
    }

    fn actions(&self, s: &State, out: &mut Vec<Step>) {
        out.extend(s.wire.iter().map(|&(_, which)| Step::StoreReceive(which)));
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let Step::StoreReceive(which) = step;
        let &(spot, _) = s.wire.iter().find(|part| part.1 == which)?;
        let next_spot = 1 + s.writes.len() as u8;
        if self.rule && spot != next_spot {
            return None; // G-POS
        }
        let mut t = s.clone();
        t.wire.retain(|part| part.1 != which);
        t.writes.push(spot);
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("each_write_is_stored_at_the_spot_it_named", |_, s: &State| {
                s.writes.iter().enumerate().all(|(index, &spot)| spot as usize == index + 1)
            }),
            Property::sometimes("a_second_part_for_a_filled_spot_is_refused", |_, s: &State| {
                s.writes.len() == 1 && s.wire.iter().any(|&(spot, _)| spot == 1)
            }),
        ]
    }
}
