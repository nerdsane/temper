//! claims-held, plant round 2's CL-2: G-FRESH in GrantClaim's taken branch (4.4; S-COMMIT-04, "refused as a
//! typed conflict, which names the record holding that id or key"; S-2(d)). The registry is replaced twice
//! while g's claim waits: its first holder grants the claim, a second holder takes the registry over, g's
//! attempt ends (its own holder replaced), g abandons the claim and the second registry holder releases it.
//! The first holder, replaced, still serves its stale view, in which the slot is g's. b asks it for the slot.
//! G-FRESH (a taken answer only from a view at the log's end under the node's own epoch) stops it naming g.
//! Removed: the stale holder answers taken(g) from its view, which the log no longer says: S-2(d) fails.
//! The main model needs two steals for this run, where its full search does not end in its time limit, so
//! this is the rule's own model, beside `taken_answer_needs_a_fresh_view`, which holds GotClaim's G-FRESH.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    first_holder_granted_g: bool,
    second_holder_took_the_registry: bool,
    gs_attempt_ended: bool,
    g_abandoned: bool,
    slot_released: bool,
    b_asked: bool,
    taken_answered: bool,
    taken_answer_false_when_sent: bool, // ghost: the log did not hold the slot for g when taken(g) was sent
    b_granted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FirstHolderGrantsG,
    SecondHolderTakesTheRegistry,
    GsAttemptEnds,
    GAbandonsItsClaim,
    SecondHolderReleasesTheSlot,
    BAsksForTheSlot,
    FirstHolderAnswersTaken,
    SecondHolderGrantsB,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([FirstHolderGrantsG, SecondHolderTakesTheRegistry, GsAttemptEnds, GAbandonsItsClaim, SecondHolderReleasesTheSlot, BAsksForTheSlot, FirstHolderAnswersTaken, SecondHolderGrantsB]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let first_holders_view_is_fresh = !s.second_holder_took_the_registry; // G-FRESH
        let log_holds_the_slot_for_g = s.first_holder_granted_g && !s.slot_released;
        match step {
            Step::FirstHolderGrantsG if !s.first_holder_granted_g => t.first_holder_granted_g = true,
            Step::SecondHolderTakesTheRegistry if s.first_holder_granted_g && !s.second_holder_took_the_registry => t.second_holder_took_the_registry = true,
            Step::GsAttemptEnds if s.first_holder_granted_g && !s.gs_attempt_ended => t.gs_attempt_ended = true,
            Step::GAbandonsItsClaim if s.gs_attempt_ended && !s.g_abandoned => t.g_abandoned = true,
            Step::SecondHolderReleasesTheSlot if s.second_holder_took_the_registry && s.g_abandoned && !s.slot_released => t.slot_released = true,
            Step::BAsksForTheSlot if !s.b_asked => t.b_asked = true,
            Step::FirstHolderAnswersTaken if s.b_asked && s.first_holder_granted_g && !s.taken_answered && (first_holders_view_is_fresh || !self.rule) => {
                t.taken_answered = true;
                t.taken_answer_false_when_sent = !log_holds_the_slot_for_g;
            }
            Step::SecondHolderGrantsB if s.b_asked && s.slot_released && !s.b_granted => t.b_granted = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_taken_answer_names_who_the_log_holds_the_slot_for", |_, s: &State| !s.taken_answer_false_when_sent),
            Property::sometimes("a_replaced_registry_holder_is_asked_for_a_released_slot", |_, s: &State| {
                s.b_asked && s.slot_released && s.second_holder_took_the_registry && !s.taken_answered
            }),
            Property::sometimes("the_second_claimer_gets_the_released_slot", |_, s: &State| s.b_granted),
            Property::sometimes("a_taken_answer_is_sent_while_it_is_true", |_, s: &State| s.taken_answered && !s.taken_answer_false_when_sent),
        ]
    }
}
