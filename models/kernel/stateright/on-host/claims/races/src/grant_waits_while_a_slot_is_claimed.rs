//! Finding 3, R-15's other way (4.4; a candidate, not the protocol). With `taken` answered while another
//! actor's claim only waits, the client's attempt ends but its request stays on the wire. Once the slot
//! is free that request is granted to no live attempt, and costs an Abandon that moves the position, so
//! two claimers can alternate and their logs grow without end, after one lost attempt.
//! The rule: GrantClaim answers nothing while a claim waits, and `taken` only for a bound slot.
//! Removed: the protocol as written.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const LONGEST_LOG: u8 = 2;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
enum Hold {
    #[default]
    Free,
    Claimed(usize, u8), // the claiming actor, and the position its claim id names
    Bound(usize),
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    log_length: [u8; 2],
    live_attempt_at: [Option<u8>; 2],
    request_on_the_wire_at: [Option<u8>; 2],
    hold: Hold,
    committed: [bool; 2],
    one_attempt_was_lost: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ClientSends(usize),
    AttemptIsLost(usize),
    RegistryDecides(usize),
    ClaimerCommits(usize),
    ClaimerAbandonsAndRegistryReleases(usize),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        for actor in 0..2 {
            out.extend([Step::ClientSends(actor), Step::AttemptIsLost(actor), Step::RegistryDecides(actor), Step::ClaimerCommits(actor), Step::ClaimerAbandonsAndRegistryReleases(actor)]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ClientSends(a) if s.live_attempt_at[a].is_none() && !s.committed[a] => {
                t.live_attempt_at[a] = Some(s.log_length[a]);
                t.request_on_the_wire_at[a] = Some(s.log_length[a]);
            }
            Step::AttemptIsLost(a) if s.live_attempt_at[a].is_some() && !s.one_attempt_was_lost => {
                t.live_attempt_at[a] = None;
                t.one_attempt_was_lost = true;
            }
            Step::RegistryDecides(a) => {
                let at = s.request_on_the_wire_at[a]?;
                match s.hold {
                    Hold::Free => {
                        t.hold = Hold::Claimed(a, at);
                        t.request_on_the_wire_at[a] = None;
                    }
                    Hold::Claimed(other, _) if other != a && !self.rule => t.live_attempt_at[a] = None, // taken: the wire keeps the request
                    Hold::Bound(_) => {
                        t.live_attempt_at[a] = None;
                        t.request_on_the_wire_at[a] = None;
                    }
                    _ => return None,
                }
            }
            Step::ClaimerCommits(a) if matches!(s.hold, Hold::Claimed(claimer, at) if claimer == a && s.live_attempt_at[a] == Some(at)) => {
                t.committed[a] = true;
                t.live_attempt_at[a] = None;
                t.hold = Hold::Bound(a);
            }
            Step::ClaimerAbandonsAndRegistryReleases(a) if s.log_length[a] <= LONGEST_LOG && matches!(s.hold, Hold::Claimed(claimer, at) if claimer == a && s.live_attempt_at[a] != Some(at)) => {
                t.log_length[a] += 1;
                t.hold = Hold::Free;
            }
            _ => return None,
        }
        (t != *s).then_some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_claiming_actors_log_stays_short", |_, s: &State| s.log_length.iter().all(|&length| length <= LONGEST_LOG)),
            Property::sometimes("a_waiting_claim_commits_after_the_lost_one_is_released", |_, s: &State| (s.committed[0] && s.log_length[1] > 0) || (s.committed[1] && s.log_length[0] > 0)),
        ]
    }
}
