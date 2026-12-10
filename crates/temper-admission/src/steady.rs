//! Where the steady-input check starts (t-temper-v2-steady-input-dst): for each timer, the states the explorer reaches
//! first with it armed, as the asked moves that reach them. Admission hands them to the seed program in its input, which runs each on the
//! kernel's own step with the app's real modules (`temper_simulate::steady`), firing its timers again and again on
//! unchanged outside answers.
//!
//! The explorer stands a module's answer in by values of its pools, which read nothing the module does. An answer folded
//! back into what the next call is asked on drifts only when the real module runs, as Axia v200's bar did.

use std::collections::BTreeSet;

use temper_check::explorer::bounds::instance_for;
use temper_check::explorer::search::action_assignments;
use temper_ir::kinds::App;
use temper_ir::limits::EXPLORED_STATES_PER_RULE;
use temper_ir::seed_answer::SteadyAsked as Asked;
use temper_ir::values::Name;
use temper_step::explore::{ExploreStep, Renaming, Taken};

use crate::explore_app::{AppMove, AppOnTheStep, AppState};

/// The asked moves of each start: for each rule's instance, in the explorer's order, the states of the first depth at which
/// a timer is armed that no shallower state armed, within the explorer's own bound on one rule's states. None for an app
/// with no timer or no rule, which steady input can't break.
pub fn starts_of(app: &App) -> Vec<Vec<Asked>> {
    if app.timers.is_empty() || app.rules.is_empty() {
        return Vec::new();
    }
    let explorer = AppOnTheStep::new(app.clone());
    let facts = explorer.facts();
    let most = EXPLORED_STATES_PER_RULE.value().0;
    let mut starts: Vec<Vec<Asked>> = Vec::new();
    for rule in &facts.rules {
        let instance = instance_for(&facts, rule);
        // An action whose inputs take more assignments than one rule's states is one the explorer refuses before it
        // takes a step (`assignments_past_budget`), so its search reaches no state, and this one starts none either:
        // listing every move of such an action first held 167 GB for us-atc v11 before it counted one.
        let past = (0..facts.actions.len()).any(|action| {
            let fits = action_assignments(&facts, &instance, action).is_some_and(|product| product <= most);
            !fits && explorer.action_runs_in(action, &instance)
        });
        if past {
            continue;
        }
        let mut wanted: BTreeSet<Name> = app.timers.iter().map(|timer| timer.name.clone()).collect();
        // Each state by its bytes as the explorer encodes it, as its search tells states apart.
        let identity = Renaming::identity(instance.slot_count());
        let mut seen: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut level: Vec<(AppState, Vec<Asked>)> = explorer
            .start(&instance)
            .into_iter()
            .map(|state| (state, Vec::new()))
            .collect();
        let mut explored: u64 = 0;
        while !level.is_empty() && !wanted.is_empty() && explored < most {
            let mut next = Vec::new();
            for (state, path) in &level {
                let mut moves = Vec::new();
                explorer.app_moves(&instance, state, &mut moves);
                for one in moves {
                    let AppMove::Request {
                        set,
                        action,
                        record,
                        input,
                    } = &one
                    else {
                        continue;
                    };
                    let mut taken = Taken::none_of(facts.branches.len());
                    let Some(after) = explorer.step(state, &one, &mut taken) else {
                        continue;
                    };
                    let mut bytes = Vec::new();
                    explorer.encode(&after, &identity, &mut bytes);
                    if explored >= most || !seen.insert(bytes) {
                        continue;
                    }
                    explored = explored.saturating_add(1);
                    let input = input
                        .iter()
                        .map(|(key, value)| (key.as_str().to_owned(), value.clone()))
                        .collect();
                    let mut path = path.clone();
                    path.push((set.clone(), action.clone(), record.clone(), input));
                    next.push((after, path));
                }
            }
            let found: BTreeSet<Name> = next
                .iter()
                .flat_map(|(state, _)| state.timers().map(|row| row.timer.clone()))
                .filter(|timer| wanted.contains(timer))
                .collect();
            for (state, path) in &next {
                if state.timers().any(|row| found.contains(&row.timer)) && !starts.contains(path) {
                    starts.push(path.clone());
                }
            }
            wanted.retain(|timer| !found.contains(timer));
            level = next;
        }
    }
    starts
}
