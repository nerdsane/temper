//! TM-1 (timers-held), S-CLUSTER-05 "a change of holder never loses a confirmed move", S-LOG-06's
//! restore from the bucket. n0 held the actor and was replaced while it kept its view in memory; n1
//! committed an arming and its reply passed the recheck. n0 takes the actor back: it stages a Snap of
//! `restore(a)`, read from the bucket after it won the epoch. Removed: it stages its own memory,
//! which never saw n1's commit, so the confirmed arming is gone from every later restore.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    /// n1's arming is stored and its reply released: the ghost `confirmed` holds it.
    confirmed: bool,
    /// The Snap n0 stages when it takes the actor back, and whether it holds n1's arming.
    snap_holds_the_arming: Option<bool>,
}

impl State {
    fn restore_holds_the_arming(&self) -> bool {
        self.snap_holds_the_arming.unwrap_or(self.confirmed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewHolderCommitsAndAnswers,
    OldHolderTakesBack,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewHolderCommitsAndAnswers, Step::OldHolderTakesBack]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NewHolderCommitsAndAnswers if !s.confirmed && s.snap_holds_the_arming.is_none() => t.confirmed = true,
            Step::OldHolderTakesBack if s.confirmed && s.snap_holds_the_arming.is_none() => {
                let from_the_bucket = s.restore_holds_the_arming();
                let from_its_own_memory = false;
                t.snap_holds_the_arming = Some(if self.rule { from_the_bucket } else { from_its_own_memory });
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_confirmed_write_is_in_every_later_restore", |_, s: &State| !s.confirmed || s.restore_holds_the_arming()),
            Property::sometimes("the_old_holder_takes_back_the_confirmed_arming", |_, s: &State| s.snap_holds_the_arming == Some(true)),
        ]
    }
}
