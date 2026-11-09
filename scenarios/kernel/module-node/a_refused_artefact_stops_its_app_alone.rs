//! covers = ["S-TENANT-05"]
//! route = "dst"
//!
//! What a node loads is exactly what a verdict named by hash (C-15), and a node's store can hold anything. One app's artefact
//! has a byte changed under the hash a verdict named, and another's is not there. Each of those apps' actors fails its start,
//! typed, and no call of theirs runs, whatever a move asks, under the seed's faults. The app beside them runs its modules
//! (S-TENANT-05). `checks/49-module-load` has what the host refuses, a wrong engine among it.
use temper_kernel::start::{StartFailure, StartStatus};
use temper_sim::{ModulesOfApp, Options};

use super::world::{
    COMES_TO_ITS_OUTCOME_WITHIN_MS, DOUBLES, Going, OTHER_APP, Run, THE_APP, app, artefacts, ask, held, holds, int,
    order_of,
};
use crate::Ending;

const TAMPERED: u128 = OTHER_APP;
const WITHOUT_ONE: u128 = OTHER_APP + 1;

fn script(run: &mut Run) -> Going<()> {
    let sound = order_of(THE_APP, "sound");
    run.ask_of(&ask(DOUBLES), &sound, 21)?;
    let calls = run.until_outcomes(&sound, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    holds(run.field_of(&sound, "answer") == Some(int(42)), || {
        format!("the sound app's call came to {:?}", calls[0].entry)
    })?;
    for refused in [TAMPERED, WITHOUT_ONE] {
        let order = order_of(refused, "order");
        let committed = run.ask_of(&ask(DOUBLES), &order, 21).is_ok();
        holds(!committed, || {
            "an app whose artefact was refused committed a move".to_owned()
        })?;
        let ran = run.runs();
        holds(!ran.iter().any(|one| one.actor == order), || {
            format!("an app whose artefact was refused ran {ran:?}")
        })?;
        let statuses: Vec<StartStatus> = run
            .sim
            .world()
            .nodes()
            .iter()
            .map(|node| node.start_status(&order))
            .collect();
        let failed = StartStatus::Failed {
            why: StartFailure::MalformedBundle,
        };
        holds(statuses.contains(&failed), || {
            format!("an app whose artefact was refused says {statuses:?}")
        })?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut tampered = artefacts();
    let byte = tampered[0].bytes.len() / 2;
    tampered[0].bytes[byte] ^= 1;
    let mut without_one = artefacts();
    without_one.remove(0);
    let base = Run::options(seed);
    let mut apps = base.apps.clone();
    let mut modules = base.modules.clone();
    for (refused, artefacts) in [(TAMPERED, tampered), (WITHOUT_ONE, without_one)] {
        let of = order_of(refused, "any");
        apps.push((of.clone(), held()));
        modules.push(ModulesOfApp {
            of,
            app: app(),
            artefacts,
        });
    }
    let options = Options { apps, modules, ..base };
    let mut run = match Run::with(seed, options) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = run.through_the_seeds_faults().and_then(|()| script(&mut run));
    run.finish(went)
}
