//! Finding F5, G-KEY, E-2, D29-2a (4.6, S-DOOR-12, S-MODULE-11). A replaced holder's journaled egress
//! call can still leave after its run's final outcome. It carries the key its start journaled,
//! so a destination that honours keys performs nothing new.
//! Removed: the late send makes a fresh key, as a retry in module code would.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    new_holder_resent: bool,
    performed_keys: Vec<u8>,
    run_returned: bool,
    replaced_holder_sent: bool,
    sent_after_the_run_returned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewHolderResendsWithTheKey,
    RunReturns,
    ReplacedHolderSends,
}

const THE_JOURNALED_KEY: u8 = 1;
const A_FRESH_KEY: u8 = 2;

fn perform(keys: &mut Vec<u8>, key: u8) {
    if !keys.contains(&key) { keys.push(key); }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewHolderResendsWithTheKey, Step::RunReturns, Step::ReplacedHolderSends]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NewHolderResendsWithTheKey if !s.new_holder_resent && !s.run_returned => {
                t.new_holder_resent = true;
                perform(&mut t.performed_keys, THE_JOURNALED_KEY);
            }
            Step::RunReturns if s.new_holder_resent && !s.run_returned => t.run_returned = true,
            Step::ReplacedHolderSends if !s.replaced_holder_sent => {
                t.replaced_holder_sent = true;
                t.sent_after_the_run_returned = s.run_returned;
                perform(&mut t.performed_keys, if self.rule { THE_JOURNALED_KEY } else { A_FRESH_KEY });
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_destination_that_honours_keys_performs_a_call_once", |_, s: &State| s.performed_keys.len() <= 1),
            Property::sometimes("a_journaled_egress_call_leaves_after_its_run_returned", |_, s: &State| s.sent_after_the_run_returned),
        ]
    }
}
