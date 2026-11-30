//! Finding 6, GotClaim's key test (4.4: "k not in its seen, unexpired at clock(n)"). A repeat whose key
//! has passed its window is a new move, so Request claims for it. Read as "k not in its seen, expired or
//! not", GotClaim refuses its own grant, and where Request would claim again it has no answer. The claim
//! is abandoned, the position moves, and the client's next retry does the same, without end.
//! Removed: the test is read with no "unexpired".

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const LONGEST_LOG: u8 = 2;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
enum Attempt {
    #[default]
    None,
    AskedForAClaim,
    Granted,
    ClaimWaitsForItsCheck,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    log_length: u8, // past the record whose key expired
    attempt: Attempt,
    committed_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ClientRepeatsAfterTheWindow,
    RegistryGrants,
    GotClaim,
    ClaimerAbandonsAndRegistryReleases,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ClientRepeatsAfterTheWindow, Step::RegistryGrants, Step::GotClaim, Step::ClaimerAbandonsAndRegistryReleases]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match (step, s.attempt) {
            (Step::ClientRepeatsAfterTheWindow, Attempt::None) if !s.committed_again => t.attempt = Attempt::AskedForAClaim,
            (Step::RegistryGrants, Attempt::AskedForAClaim) => t.attempt = Attempt::Granted,
            (Step::GotClaim, Attempt::Granted) if self.rule => {
                t.attempt = Attempt::None;
                t.committed_again = true;
            }
            (Step::GotClaim, Attempt::Granted) => t.attempt = Attempt::ClaimWaitsForItsCheck,
            (Step::ClaimerAbandonsAndRegistryReleases, Attempt::ClaimWaitsForItsCheck) if s.log_length <= LONGEST_LOG => {
                t.log_length += 1;
                t.attempt = Attempt::None;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_repeat_after_its_window_does_not_grow_the_log", |_, s: &State| s.log_length <= LONGEST_LOG),
            Property::sometimes("a_repeat_after_its_window_commits_again", |_, s: &State| s.committed_again),
        ]
    }
}
