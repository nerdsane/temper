//! G-ONE with a run, E-3 (S-WORK-07: "a calling module's whole run counting as one"). A run stays in
//! flight between its egress calls, so another effect of the record waits for its final outcome.
//! Removed: only the egress call in flight counts, so another call starts between two of them.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
pub enum Run {
    #[default]
    NotStarted,
    InEgressCall(u8),
    BetweenCalls(u8),
    Ended,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    run: Run,
    other_call_in_flight: bool,
    other_call_ended: bool,
    both_in_flight: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    StartEgressCall,
    EndEgressCall,
    FinishRun,
    BeginOtherCall,
    EndOtherCall,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::StartEgressCall, Step::EndEgressCall, Step::FinishRun, Step::BeginOtherCall, Step::EndOtherCall]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match (step, s.run) {
            (Step::StartEgressCall, Run::NotStarted) if !s.other_call_in_flight => t.run = Run::InEgressCall(1),
            (Step::StartEgressCall, Run::BetweenCalls(1)) if !s.other_call_in_flight => t.run = Run::InEgressCall(2),
            (Step::EndEgressCall, Run::InEgressCall(place)) => t.run = Run::BetweenCalls(place),
            (Step::FinishRun, Run::BetweenCalls(2)) => t.run = Run::Ended,
            (Step::BeginOtherCall, run) if !s.other_call_in_flight && !s.other_call_ended => {
                let run_in_flight = if self.rule {
                    matches!(run, Run::InEgressCall(_) | Run::BetweenCalls(_))
                } else {
                    matches!(run, Run::InEgressCall(_))
                };
                if run_in_flight { return None; }
                t.other_call_in_flight = true;
                t.both_in_flight = matches!(run, Run::BetweenCalls(_));
            }
            (Step::EndOtherCall, _) if s.other_call_in_flight => {
                t.other_call_in_flight = false;
                t.other_call_ended = true;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_most_one_effect_of_a_record_is_in_flight", |_, s: &State| !s.both_in_flight),
            Property::sometimes("the_run_and_the_other_call_both_end", |_, s: &State| s.run == Run::Ended && s.other_call_ended),
        ]
    }
}
