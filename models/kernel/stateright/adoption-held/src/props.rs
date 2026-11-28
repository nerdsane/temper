//! What the adoption must keep. Safety is read off the board and the ghosts; each liveness property is read where the node is
//! at rest (`Adoption::at_rest`): nothing fair scheduling must take changes anything, every actor an older life names has
//! started, and every fault, request and restart that may never come again has not. At rest, the node turns forever as it
//! is, so what it owes there it never gives: that is a stall, and a log line or not, no one hears of it.

use crate::model::{Adoption, State};
use stateright::Property;

/// S-EVOLVE-03: a node adopts only what the control log journaled, the row its handlers read names no position past the
/// head, and the barrier passes no position the row does not name.
fn nothing_is_adopted_past_the_journal(_: &Adoption, s: &State) -> bool {
    s.board.pointer <= Some(s.head) && s.node.adopted <= Some(s.head) && s.board.barrier <= s.board.pointer
}

/// S-EVOLVE-03: within a life the row only moves forward through the journal, so nothing is adopted out of its order.
fn the_row_never_moves_back(_: &Adoption, s: &State) -> bool {
    !s.row_went_back
}

/// S-CLUSTER-01 and section 0: no deploy is answered in a life while an actor an older life named has had no first snapshot
/// of this life stored, so that life's last write can still land.
fn no_answer_while_an_older_life_can_write(_: &Adoption, s: &State) -> bool {
    !s.answered_unsettled
}

/// S-EVOLVE-03: no deploy is answered while a handler begun under the older row is open.
fn no_answer_while_an_old_handler_is_open(_: &Adoption, s: &State) -> bool {
    !s.answered_over_drain
}

/// S-EVOLVE-03: no turn reads the store for the older life and then asks for or moves the row. A turn's reads come before
/// its work, one for each actor left, so the swap would wait on every one (a production node: 24,000, the row 6 minutes behind).
fn no_look_holds_a_swap(_: &Adoption, s: &State) -> bool {
    !s.looked_before_a_swap
}

/// Liveness, at rest: every position a Wants row named in this life is adopted, so a deploy the node heard of is never left
/// behind. A life no request has reached since a deploy has heard of none, and owes nothing.
fn every_deploy_this_life_heard_of_is_adopted(m: &Adoption, s: &State) -> bool {
    s.board.pointer >= s.told || !m.at_rest(s)
}

/// Liveness, at rest: every deploy whose answer was asked in this life is answered.
fn every_asked_deploy_is_answered(m: &Adoption, s: &State) -> bool {
    s.board.barrier >= s.asked || !m.at_rest(s)
}

pub fn all() -> Vec<Property<Adoption>> {
    vec![
        Property::always("nothing_is_adopted_past_the_journal", nothing_is_adopted_past_the_journal),
        Property::always("the_row_never_moves_back", the_row_never_moves_back),
        Property::always("no_answer_while_an_older_life_can_write", no_answer_while_an_older_life_can_write),
        Property::always("no_answer_while_an_old_handler_is_open", no_answer_while_an_old_handler_is_open),
        Property::always("every_deploy_this_life_heard_of_is_adopted", every_deploy_this_life_heard_of_is_adopted),
        Property::always("no_look_holds_a_swap", no_look_holds_a_swap),
        Property::always("every_asked_deploy_is_answered", every_asked_deploy_is_answered),
        Property::sometimes("a_second_deploy_is_adopted_and_answered", |_: &Adoption, s: &State| {
            s.board.pointer >= Some(2) && s.board.barrier >= Some(2)
        }),
        Property::sometimes("an_answer_waits_for_a_drain", |_: &Adoption, s: &State| s.node.older),
        Property::sometimes("a_failed_ask_waits_to_ask_again", |_: &Adoption, s: &State| s.node.retry_armed),
        Property::sometimes("an_answer_waits_for_an_actor_still_starting", |m: &Adoption, s: &State| {
            s.board.counts && s.actors.iter().take(usize::from(1 + m.size.members)).any(|a| *a == crate::model::Standing::Claimed)
        }),
        Property::sometimes("the_node_rests_with_nothing_owed", |m: &Adoption, s: &State| {
            s.asked.is_some() && s.board.barrier >= s.asked && s.board.pointer >= s.told && m.at_rest(s)
        }),
    ]
}
