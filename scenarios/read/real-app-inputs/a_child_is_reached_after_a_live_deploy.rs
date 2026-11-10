//! covers = ["S-COMMIT-04", "S-EVOLVE-08"]
//! route = "dst"
//!
//! A child is reached by its id under a version deployed while the node ran, as under one it was started with. Here the
//! program was started with no IR of the app: what it serves, it finds as `temper-serve` does in admission's store after
//! a live deploy. A line its order's move made is read by its id from its order's actor, and moved there too.
use super::groups::{
    GroupsWorld, get, groups_app, groups_bundle, its_actor, moved, order_with_a_line, ran, record_path, status_said,
};
use super::world::{AGENT_KINDS, Claims, Issuer, REVIEWER, SIGNS_PEOPLE, Stop, goes, shown};
use crate::Ending;
use temper_api::FindsBundles;
use temper_check::gate::bundle_hash;
use temper_ir::kinds::App;
use temper_ir::verdict_record::VerdictRecord;

const ANN: &str = "subject-ann-3131";

/// What admission's store holds of the app, as `temper-serve`'s `AdmissionStores` finds it: the one bundle deployed.
struct InTheStore;

impl FindsBundles for InTheStore {
    fn found(&self, _actors: &str, bundle: &str) -> Option<(App, Option<VerdictRecord>)> {
        (bundle == bundle_hash(groups_bundle().as_bytes())).then(|| (groups_app().clone(), None))
    }
}

fn script(world: &mut GroupsWorld, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.shell.kinds_listed = vec![REVIEWER.to_owned()];
    world.bind(
        &tenant,
        &site,
        "records",
        &[SIGNS_PEOPLE, (AGENT_KINDS, &format!(r#"["{REVIEWER}"]"#))],
    )?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    // The program holds no IR of the app. It finds what it is deployed under, as it would once the node ran.
    world.api_finds_others_in(Box::new(InTheStore));
    let app = world.installed(&ann, groups_bundle())?;

    let added = order_with_a_line(world, &app, &ann, "o1", ("l1", "red"))?;
    let actor = its_actor(&added)?;
    let line = record_path(&app, "Line", "o1.l1");
    let read = world.http_until_told(&get(&line, &ann))?;
    goes(
        &read,
        "a read of a line by its id, under a version deployed while the node ran",
    )?;
    if its_actor(&read)? != actor || status_said(&read).as_deref() != Some("Placed") {
        return Err(format!(
            "a line is read from another actor, or not as its order made it: {}",
            shown(&read)
        )
        .into());
    }
    let packed = moved(world, &app, ("Line", "o1.l1", "pack"), &ann, "{}")?;
    goes(
        &packed,
        "a line's move by its id, under a version deployed while the node ran",
    )?;
    if its_actor(&packed)? != actor {
        return Err(format!("a line's move ran in another actor: {}", shown(&packed)).into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
