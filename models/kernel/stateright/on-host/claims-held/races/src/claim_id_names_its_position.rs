//! claims-held, plant round 2's CL-3: the claim id names its position (4.1; S-COMMIT-04, "whose id is a
//! digest of the claiming actor, key, holder actor, slot, epoch and position, so a resend is the same claim,
//! a new attempt is a new one", and "a repeat whose claim's attempt has ended is a new claim"). The run the
//! main model cannot make with no fault, since there a pending claim blocks Serving: S-COMMIT-04's node-local
//! task asks the holder actor while the actor goes on serving, and "if the position moved, the step runs
//! again as a new attempt". So b's first attempt, at position p, is granted; another move of b commits, at
//! p, so the attempt ends at its own epoch with no fault; b abandons the claim (a second record) and the
//! registry releases it; the step runs again at the new position. The id names that position, so the
//! registry decides the new attempt as new and grants it, and the create commits carrying it.
//! Removed: the id leaves out the position, so the new attempt is the old claim: the registry answers it
//! from its earlier decision (released), and b's own log has abandoned it, so it can never commit.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    position: u8,               // b's log length
    pending: Option<u8>,        // the claim id b's attempt waits on, by the position it names
    request_on_the_wire: Option<u8>,
    decided: Vec<u8>,           // the registry's decided claims (its dedup index)
    slot_claimed_by: Option<u8>,
    abandoned: Vec<u8>,         // b's abandon records
    first_attempt_ended: bool,
    asked_again: bool,
    granted: Option<u8>,        // a granted answer on the wire
    answered_from_another_attempts_decision: bool, // ghost: an attempt's request was answered by a decision of another attempt
    committed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    BAsks,
    RegistryDecides,
    AnotherMoveOfBCommits,
    BAbandonsItsEndedClaim,
    RegistryReleases,
    TheStepRunsAgain,
    BCommitsTheCreate,
}

impl Race {
    fn claim_id(&self, position: u8) -> u8 {
        if self.rule { position } else { 0 }
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([BAsks, RegistryDecides, AnotherMoveOfBCommits, BAbandonsItsEndedClaim, RegistryReleases, TheStepRunsAgain, BCommitsTheCreate]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::BAsks if s.pending.is_none() && !s.first_attempt_ended => {
                let claim = self.claim_id(s.position);
                (t.pending, t.request_on_the_wire) = (Some(claim), Some(claim));
            }
            Step::RegistryDecides if s.request_on_the_wire.is_some() => {
                let claim = s.request_on_the_wire?;
                t.request_on_the_wire = None;
                if s.decided.contains(&claim) {
                    // the claim was decided before: answered from that decision, granted only if the slot still holds it
                    t.answered_from_another_attempts_decision = s.first_attempt_ended;
                    if s.slot_claimed_by == Some(claim) {
                        t.granted = Some(claim);
                    }
                } else if s.slot_claimed_by.is_none() {
                    t.decided.push(claim);
                    t.slot_claimed_by = Some(claim);
                    t.granted = Some(claim);
                } else {
                    return None;
                }
            }
            // the position moved under the waiting attempt (S-COMMIT-04's node-local task): it ends at its epoch
            Step::AnotherMoveOfBCommits if s.pending.is_some() && !s.first_attempt_ended => {
                (t.position, t.pending, t.first_attempt_ended, t.granted) = (s.position + 1, None, true, None);
            }
            // AnswerCheck: a claim no live attempt waits on (a live attempt first) and no record carries is
            // abandoned, by a record of b's
            Step::BAbandonsItsEndedClaim if s.first_attempt_ended && s.pending != Some(self.claim_id(0)) && !s.abandoned.contains(&self.claim_id(0)) && !s.committed => {
                t.abandoned.push(self.claim_id(0));
                t.position = s.position + 1;
            }
            Step::RegistryReleases if s.slot_claimed_by.is_some_and(|claim| s.abandoned.contains(&claim)) => t.slot_claimed_by = None,
            Step::TheStepRunsAgain if s.first_attempt_ended && !s.asked_again && s.pending.is_none() => {
                let claim = self.claim_id(s.position);
                (t.pending, t.request_on_the_wire, t.asked_again) = (Some(claim), Some(claim), true);
            }
            // G-CLAIM: the create carries the claim granted to its own attempt, which b's log has not abandoned
            Step::BCommitsTheCreate if s.asked_again && s.pending.is_some() && s.granted == s.pending && !s.abandoned.contains(&s.pending?) && !s.committed => {
                (t.committed, t.pending, t.position) = (true, None, s.position + 1);
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_new_attempt_is_decided_as_new", |_, s: &State| !s.answered_from_another_attempts_decision),
            Property::always("at_rest_the_new_attempt_has_committed", |model: &Race, s: &State| {
                !(s.asked_again && crate::harness::at_rest(model, s)) || s.committed
            }),
            Property::sometimes("the_position_moves_under_a_waiting_claim", |_, s: &State| s.first_attempt_ended),
            Property::sometimes("the_new_attempt_asks_with_the_old_claim_abandoned_and_free", |_, s: &State| {
                s.slot_claimed_by.is_none() && s.abandoned.len() == 1 && s.asked_again
            }),
            Property::sometimes("the_new_attempt_commits", |_, s: &State| s.committed),
        ]
    }
}
