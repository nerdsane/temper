//! G-RECHECK on Begin (4.9), E-1, D29-1. SendCall's go-ahead is the rechecked reply to the start: the
//! holder reads the epoch record after its Begin is stored and finds its own epoch. The next
//! owner lists after it won the epoch, so its list then holds the Begin, and so does every later
//! restore. Here the new owner's listing and its Snap are separate store calls, as on the host.
//! Removed: the attempt goes out once its Begin is stored, with no read of the epoch record.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    begin_stored: bool,
    go_ahead: bool,
    sent: bool,
    new_owner_won: bool,
    new_owner_list_has_begin: Option<bool>,
    snap_stored: bool,
    new_owner_began_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    BeginLands,
    Recheck,
    SendCall,
    NewOwnerWinsTheEpoch,
    NewOwnerLists,
    SnapLands,
    NewOwnerBeginsTheSameAttempt,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::BeginLands, Step::Recheck, Step::SendCall, Step::NewOwnerWinsTheEpoch, Step::NewOwnerLists, Step::SnapLands, Step::NewOwnerBeginsTheSameAttempt]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::BeginLands if !s.begin_stored => t.begin_stored = true, // the store takes any epoch's write
            Step::Recheck if s.begin_stored && !s.new_owner_won && !s.go_ahead => t.go_ahead = true,
            Step::SendCall if !s.sent && (if self.rule { s.go_ahead } else { s.begin_stored }) => t.sent = true,
            Step::NewOwnerWinsTheEpoch if !s.new_owner_won => t.new_owner_won = true,
            Step::NewOwnerLists if s.new_owner_won && s.new_owner_list_has_begin.is_none() => t.new_owner_list_has_begin = Some(s.begin_stored),
            Step::SnapLands if s.new_owner_list_has_begin.is_some() && !s.snap_stored => t.snap_stored = true,
            Step::NewOwnerBeginsTheSameAttempt if s.snap_stored && s.new_owner_list_has_begin == Some(false) && !s.new_owner_began_again => t.new_owner_began_again = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_sent_attempt_is_in_every_later_restore", |_, s: &State| !(s.sent && s.snap_stored && s.new_owner_list_has_begin == Some(false))),
            Property::sometimes("a_stored_begin_gets_no_go_ahead_after_a_takeover", |_, s: &State| s.begin_stored && s.new_owner_won && !s.go_ahead),
            Property::sometimes("an_attempt_sent_then_a_takeover_finds_its_begin", |_, s: &State| s.sent && s.snap_stored && s.new_owner_list_has_begin == Some(true)),
            Property::sometimes("a_late_begin_is_dropped_by_the_snap", |_, s: &State| s.new_owner_began_again),
        ]
    }
}
