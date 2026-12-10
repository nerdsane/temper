//! What a V1 app's move to V2 leans on (S-EVOLVE-05): the importer outside the kernel brings each record in through its
//! app's import action, with the times V1 kept of it.
use crate::Entry;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_api::ApiAnswer;
use temper_sim::Failure;

mod before_the_epoch;
mod described_people;
mod held;
mod imports;
mod originates;
mod people;
mod retried;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_v1_record_comes_in_once_with_its_own_times",
        run: imports::a_v1_record_comes_in_once_with_its_own_times,
    },
    Entry {
        name: "a_v1_record_from_before_the_epoch_comes_in_and_is_overdue_at_once",
        run: before_the_epoch::a_v1_record_from_before_the_epoch_comes_in_and_is_overdue_at_once,
    },
    Entry {
        name: "a_v1_apps_people_come_in_by_subject",
        run: people::a_v1_apps_people_come_in_by_subject,
    },
    Entry {
        name: "a_person_field_is_described_as_a_user",
        run: described_people::a_person_field_is_described_as_a_user,
    },
    Entry {
        name: "an_app_held_fires_no_timer_until_it_is_served",
        run: held::an_app_held_fires_no_timer_until_it_is_served,
    },
    Entry {
        name: "a_retry_naming_a_person_by_subject_gets_its_first_receipt",
        run: retried::a_retry_naming_a_person_by_subject_gets_its_first_receipt,
    },
    Entry {
        name: "a_held_app_originates_nothing_until_served",
        run: originates::a_held_app_originates_nothing_until_served,
    },
    Entry {
        name: "a_held_apps_run_under_way_waits_until_served",
        run: originates::a_held_apps_run_under_way_waits_until_served,
    },
];

/// How many times an ask whose answer a scenario judges is sent under the faults, and as many again once the run is
/// quiet, and how many of the seed's steps go by between: a client told 503 (or never told) sends the same ask again
/// under the same key, as the front's answers ask it to.
const TRIES: usize = 20;
const STEPS_BETWEEN_TRIES: usize = 200;

/// The answer to an ask once a node gave one that is not 503, or the last of its tries. Its first such answer is judged
/// at once, faults or not; one unavailable answer after another says nothing of the import, so the run is made quiet
/// and the ask goes on (t-v2-dst-liveness, Sesh and Rita, hub chat, 21 November 2026: safety is judged under the
/// faults, liveness after them). Seeds 0-12 of 200 at 43d5120e22: a node's listener answered `not_ready` (failed
/// runtime) to every one of twenty tries under the faults.
pub(super) fn answered(
    run: &mut Run,
    mut ask: impl FnMut(&mut Run) -> Result<Option<ApiAnswer>, Failure>,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut answer = None;
    for at in 0..2 * TRIES {
        if at == TRIES {
            run.sim.quiet(&mut run.judge)?;
        }
        answer = ask(run)?;
        if answer.as_ref().is_some_and(|answer| !front::unavailable(answer)) {
            break;
        }
        run.steps(STEPS_BETWEEN_TRIES)?;
    }
    Ok(answer)
}

/// A node that is up stopped and booted again at once, as a deploy restarts it: the importer's own process died with
/// it. None is restarted when no node is up.
pub(super) fn one_node_restarted(run: &mut Run) -> Result<(), Failure> {
    let up = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).next();
    if let Some(node) = up {
        run.apply(temper_sim::Step::Crash(node))?;
        run.apply(temper_sim::Step::Boot(node))?;
    }
    Ok(())
}
