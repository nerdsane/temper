//! covers = ["S-VERIFY-01", "S-EVOLVE-02"]
//! route = "dst"
//!
//! The evolution check against stored records runs for a first version, and its verdict names what it compared: nothing,
//! since the app's pointer names no bundle and no move commits under none. How the gate knows is the control actor's
//! pointer, read on the real path: a move with nothing deployed is refused, and once a bundle is deployed and a record is
//! stored, a new version is refused at its route before any gate, naming the step it waits for. So the step that runs is
//! the one with nothing to compare, and the step not run is the vacuity and seed checks alone.
use super::world::{Cast, Stop, World, at, goes, json_of, parcels_bundle, ran, refused, shown, work_under_faults};
use crate::Ending;
use temper_check::gate::verdict_on;
use temper_ir::json::Json;

const STORED_RECORDS: &str = "the evolution check against stored records";
const VACUITY: &str = "the vacuity and seed checks";

fn check_only(world: &World, cast: &Cast, bundle: &str) -> temper_api::ApiRequest {
    let mut request = world.get(&format!("{}?check_only=true", cast.path("/bundles")), Some(&cast.ann));
    request.method = "POST".to_owned();
    request.body = bundle.as_bytes().to_vec();
    request
}

fn steps_not_run(answer: &temper_api::ApiAnswer) -> Result<Vec<String>, Stop> {
    let json = json_of(answer).ok_or_else(|| format!("no JSON in {}", shown(answer)))?;
    let Some(Json::Array(steps)) = at(&json, "steps_not_run") else {
        return Err(format!("a check should name the steps not run: {}", shown(answer)).into());
    };
    let named = steps.iter().map(|step| match step {
        Json::Text(step) => Ok(step.clone()),
        _ => Err(format!("a step not run that is no text: {}", shown(answer))),
    });
    Ok(named.collect::<Result<Vec<_>, _>>()?)
}

/// Before any deploy, nothing is stored: the app's pointer names no bundle, so no move commits.
fn nothing_stored_yet(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let path = cast.path("/tdata/Parcel('early')/App.make");
    let request = world.post(&path, Some(&cast.ann), r#"{"label":"early","kind":"Crate","weight":1}"#);
    refused(&world.http(&request)?, "no_bundle", "a move with nothing deployed")
}

/// The first version's check runs the evolution step, and its verdict says what it compared and read.
fn a_first_version(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let answer = world.http(&check_only(world, cast, &parcels_bundle()))?;
    goes(&answer, "a check of a first version")?;
    let steps = steps_not_run(&answer)?;
    if steps.iter().any(|step| step == STORED_RECORDS) {
        return Err(format!(
            "a first version, with nothing stored, should have its evolution check run, and the gate says it did not run: {steps:?}"
        )
        .into());
    }
    if steps != [VACUITY] {
        return Err(format!("the step not run should be the vacuity and seed checks alone: {steps:?}").into());
    }
    let verdict = verdict_on(parcels_bundle().as_bytes(), Vec::new());
    let compared = verdict
        .basis
        .bounds
        .iter()
        .find(|bound| bound.starts_with(&format!("{STORED_RECORDS}: a first version")));
    let Some(compared) = compared else {
        return Err(format!(
            "the verdict should name what its evolution check compared: {:?}",
            verdict.basis.bounds
        )
        .into());
    };
    if !compared.contains("read at no log position") || !verdict.log_positions.is_empty() {
        return Err(format!(
            "a first version's evolution check reads no stored state, and its verdict says {compared:?} with positions {:?}",
            verdict.log_positions
        )
        .into());
    }
    Ok(())
}

/// Once a record is stored under a deployed bundle, a new version stops at its route, naming the step it waits for.
fn a_version_over_stored_records(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    world.deploy(cast)?;
    let path = cast.path("/tdata/Parcel('kept')/App.make");
    let request = world.post(&path, Some(&cast.ann), r#"{"label":"kept","kind":"Crate","weight":2}"#);
    goes(
        &world.http(&request)?,
        "a move under the first version, which stores a record",
    )?;
    let request = check_only(world, cast, &super::world::another_version());
    refused(
        &world.http(&request)?,
        "new_version_not_checked_yet",
        "a new version over a stored record",
    )
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    nothing_stored_yet(world, &cast)?;
    a_first_version(world, &cast)?;
    a_version_over_stored_records(world, &cast)?;
    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
