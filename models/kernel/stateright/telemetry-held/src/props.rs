//! What S-OBSERVE-03 promises, read off what the collector holds.
//!
//! The last three are telemetry-held's (T-1 to T-3). `no_answer_waited_on_the_collector` is ../telemetry's, kept as it was: its ghost
//! was set only by the rule's own branch, which now holds the move back instead, so nothing sets it and
//! `telemetry_never_holds_a_commit` is what reads the promise.

use crate::model::*;
use stateright::Property;

fn no_event_is_of_a_commit_not_confirmed(_: &Telemetry, s: &State) -> bool {
    !s.event_of_an_unconfirmed_commit
}

/// However often one comes, an event's id is its record's: an id names a commit.
fn each_event_has_one_id(_: &Telemetry, s: &State) -> bool {
    s.received.iter().all(|id| *id < s.committed)
}

fn exporting_made_no_commit(_: &Telemetry, s: &State) -> bool {
    s.commits_by_export == 0
}

fn no_answer_waited_on_the_collector(_: &Telemetry, s: &State) -> bool {
    !s.answer_waited_on_export
}

/// With nothing left to do, each confirmed commit's event is at the collector, a collector outage and a restart included.
fn at_rest_every_confirmed_commit_has_its_event(m: &Telemetry, s: &State) -> bool {
    !m.at_rest(s) || (0..s.confirmed).all(|event| s.received.contains(&event))
}

/// An outage doesn't hold an actor up: it can unload with events undelivered. The step is there or it isn't, so this asks the step.
fn an_outage_leaves_an_actor_free_to_unload(m: &Telemetry, s: &State) -> bool {
    use stateright::Model;
    !s.loaded || s.unloads >= m.size.unloads || m.next_state(s, Step::Unload).is_some()
}

/// T-1. Telemetry never holds a move back: a loaded actor under its commit bound can always commit, the collector up or down and
/// whatever is undelivered (S-OBSERVE-03: telemetry "never delays, fails or changes a move"). Read through the step, as
/// `an_outage_leaves_an_actor_free_to_unload` is: holding a commit back removes steps, not states.
fn telemetry_never_holds_a_commit(m: &Telemetry, s: &State) -> bool {
    use stateright::Model;
    !s.loaded || s.committed >= m.size.commits || m.next_state(s, Step::Commit).is_some()
}

/// T-2. Every commit in the actor's log is a move's (S-OBSERVE-03: "exporting adds no commit of its own"), read against a count
/// only `Commit` writes, whatever made the commit.
fn every_commit_is_a_moves(_: &Telemetry, s: &State) -> bool {
    s.committed == s.moves
}

/// T-3. Each copy at the collector carries its own record's id (S-OBSERVE-03: "an id derived from its record so a re-sent copy is the
/// same event"): an id that names another commit fails here, not only one past the commit count.
fn each_copy_carries_its_own_records_id(_: &Telemetry, s: &State) -> bool {
    s.received_from.iter().all(|(id, record)| id == record)
}

pub fn all() -> Vec<Property<Telemetry>> {
    vec![
        Property::always("no_event_is_of_a_commit_not_confirmed", no_event_is_of_a_commit_not_confirmed),
        Property::always("each_event_has_one_id", each_event_has_one_id),
        Property::always("exporting_made_no_commit", exporting_made_no_commit),
        Property::always("no_answer_waited_on_the_collector", no_answer_waited_on_the_collector),
        Property::always("at_rest_every_confirmed_commit_has_its_event", at_rest_every_confirmed_commit_has_its_event),
        Property::always("an_outage_leaves_an_actor_free_to_unload", an_outage_leaves_an_actor_free_to_unload),
        Property::always("telemetry_never_holds_a_commit", telemetry_never_holds_a_commit),
        Property::always("every_commit_is_a_moves", every_commit_is_a_moves),
        Property::always("each_copy_carries_its_own_records_id", each_copy_carries_its_own_records_id),
        Property::sometimes("an_event_comes_twice_under_one_id", |_: &Telemetry, s: &State| {
            s.received.windows(2).any(|pair| pair[0] == pair[1])
        }),
        Property::sometimes("a_commit_lands_during_an_outage", |_: &Telemetry, s: &State| !s.collector_up && s.committed > s.delivered),
        Property::sometimes("an_actor_unloads_with_events_undelivered", |_: &Telemetry, s: &State| !s.loaded && s.delivered < s.confirmed),
        Property::sometimes("a_later_life_sends_again", |_: &Telemetry, s: &State| s.restarts > 0 && s.delivered < s.received.len() as u8),
    ]
}
