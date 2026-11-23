//! What a V1 app's move to V2 leans on (S-EVOLVE-05): the importer outside the kernel brings each record in through its
//! app's import action, with the times V1 kept of it.
use crate::Entry;
use crate::suite::storm::Run;
use temper_api::ApiAnswer;
use temper_sim::Failure;

mod imports;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_v1_record_comes_in_once_with_its_own_times",
    run: imports::a_v1_record_comes_in_once_with_its_own_times,
}];

/// How many times an ask whose answer a scenario judges is sent, and how many of the seed's steps go by between: a
/// client told 503 (or never told) sends the same ask again under the same key, as the front's answers ask it to.
const TRIES: usize = 20;
const STEPS_BETWEEN_TRIES: usize = 200;

/// The answer to an ask once a node gave one that is not 503, or the last of `TRIES`.
pub(super) fn answered(
    run: &mut Run,
    mut ask: impl FnMut(&mut Run) -> Result<Option<ApiAnswer>, Failure>,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut answer = None;
    for _ in 0..TRIES {
        answer = ask(run)?;
        if answer.as_ref().is_some_and(|answer| answer.status != 503) {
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
