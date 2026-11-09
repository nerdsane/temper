//! What S-OBSERVE-03 promises, read off what the collector holds.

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

pub fn all() -> Vec<Property<Telemetry>> {
    vec![
        Property::always("no_event_is_of_a_commit_not_confirmed", no_event_is_of_a_commit_not_confirmed),
        Property::always("each_event_has_one_id", each_event_has_one_id),
        Property::always("exporting_made_no_commit", exporting_made_no_commit),
        Property::always("no_answer_waited_on_the_collector", no_answer_waited_on_the_collector),
        Property::always("at_rest_every_confirmed_commit_has_its_event", at_rest_every_confirmed_commit_has_its_event),
        Property::always("an_outage_leaves_an_actor_free_to_unload", an_outage_leaves_an_actor_free_to_unload),
        Property::sometimes("an_event_comes_twice_under_one_id", |_: &Telemetry, s: &State| {
            s.received.windows(2).any(|pair| pair[0] == pair[1])
        }),
        Property::sometimes("a_commit_lands_during_an_outage", |_: &Telemetry, s: &State| !s.collector_up && s.committed > s.delivered),
        Property::sometimes("an_actor_unloads_with_events_undelivered", |_: &Telemetry, s: &State| !s.loaded && s.delivered < s.confirmed),
        Property::sometimes("a_later_life_sends_again", |_: &Telemetry, s: &State| s.restarts > 0 && s.delivered < s.received.len() as u8),
    ]
}
