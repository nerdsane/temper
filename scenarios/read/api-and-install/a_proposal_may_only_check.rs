//! covers = ["S-VERIFY-01", "S-READ-03"]
//! route = "dst"
//!
//! A proposal reaches the one gate whichever way it comes, and a check-only one runs every step of it, journals nothing and
//! moves no pointer: its answer is what the gate said, the steps not run named, and the app stays as it was. A caller's
//! budget bounds only its wait, so what it hears past that says the gate is running and where to read how it ended, and the
//! proposal goes on to its end. A refused bundle leaves the pointer where it was, a bundle with a rule stops at a gate that
//! can't give it a verdict, a stranger may not even check, and a new version waits for the evolution check.
use super::world::{
    Cast, Stop, World, at, goes, json_of, parcels_bundle, ran, refused, shown, text_at, work_under_faults,
};
use crate::Ending;
use temper_check::gate::bundle_hash;
use temper_ir::json::Json;

fn check_only(world: &World, cast: &Cast, credential: &str, bundle: &str) -> temper_api::ApiRequest {
    let mut request = world.get(&format!("{}?check_only=true", cast.path("/bundles")), Some(credential));
    request.method = "POST".to_owned();
    request.body = bundle.as_bytes().to_vec();
    request
}

fn admitted_says(answer: &temper_api::ApiAnswer) -> Result<bool, Stop> {
    let json = json_of(answer).ok_or_else(|| format!("no JSON in {}", shown(answer)))?;
    match at(&json, "admitted") {
        Some(Json::Bool(said)) => Ok(*said),
        _ => Err(format!("a check should say whether it admits: {}", shown(answer)).into()),
    }
}

/// A move, which only an app under a deployed bundle runs.
fn no_move_yet(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let path = cast.path("/tdata/Depot('early')/App.open_depot");
    let request = world.post(&path, Some(&cast.ann), "{}");
    refused(&world.http(&request)?, "no_bundle", "a move with nothing deployed")
}

fn checks(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let before = world.commits_of_app(&cast.app);
    // What the gate admits, checked and no more, and it needs no key, since it writes nothing.
    let request = check_only(world, cast, &cast.ann, &parcels_bundle());
    let answer = world.http(&request)?;
    goes(&answer, "a check of what the gate admits")?;
    if !admitted_says(&answer)? {
        return Err(format!("the gate should admit this: {}", shown(&answer)).into());
    }
    if text_at(&answer, "bundle").as_deref() != Some(cast.hash.as_str()) {
        return Err(format!("a check should name its hash: {}", shown(&answer)).into());
    }
    let json = json_of(&answer).ok_or("no JSON")?;
    let Some(Json::Array(steps)) = at(&json, "steps_not_run") else {
        return Err(format!("a check should name the steps not run: {}", shown(&answer)).into());
    };
    if steps.is_empty() {
        return Err(format!("this gate has steps it has not run: {}", shown(&answer)).into());
    }
    // What it refuses: no spec.
    let request = check_only(world, cast, &cast.ann, "module broken { this is no spec");
    let answer = world.http(&request)?;
    goes(&answer, "a check of what the gate refuses, which is an answer")?;
    if admitted_says(&answer)? || text_at(&answer, "refused_at").is_none() {
        return Err(format!("the gate should refuse this, naming its step: {}", shown(&answer)).into());
    }
    // A stranger may not check, and an option that means nothing is refused.
    let request = check_only(world, cast, &cast.cara, &parcels_bundle());
    refused(&world.http(&request)?, "not_allowed", "a stranger's check")?;
    let mut request = check_only(world, cast, &cast.ann, &parcels_bundle());
    request.path = format!("{}?check_only=maybe", cast.path("/bundles"));
    refused(
        &world.http(&request)?,
        "bad_query_value",
        "a check that is not a yes or a no",
    )?;
    let after = world.commits_of_app(&cast.app);
    if after != before {
        return Err(format!("a check journaled something: {before} commits became {after}").into());
    }
    no_move_yet(world, cast)
}

/// A caller's budget bounds its wait and nothing else.
fn a_budget(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let mut request = world.post(&cast.path("/bundles"), Some(&cast.ann), &parcels_bundle());
    request.headers.push(("x-temper-budget-ms".to_owned(), "5".to_owned()));
    let turn = world.turn_of(&request);
    let asked = match world.up_to_the_gate(turn)? {
        Ok(asked) => asked,
        Err(answer) => return Err(format!("a proposal should reach the gate: {}", shown(&answer)).into()),
    };
    if asked.wait_ms != Some(5) {
        return Err(format!("the shell should hear the caller's budget, and has {:?}", asked.wait_ms).into());
    }
    if bundle_hash(&asked.bundle) != cast.hash {
        return Err("the gate should get the bundle as it came".into());
    }
    let waited = world.api().waited_out(&asked);
    if waited.status != 202 || text_at(&waited, "code").as_deref() != Some("admission_running") {
        return Err(format!("past its budget a caller hears the gate is running: {}", shown(&waited)).into());
    }
    let json = json_of(&waited).ok_or("no JSON")?;
    let Some(Json::Number(proposal)) = at(&json, "proposal") else {
        return Err(format!("it should hear where to read how it ended: {}", shown(&waited)).into());
    };
    let proposal = proposal.to_decimal();
    let status = cast.path(&format!("/bundles/{proposal}"));
    let request = world.get(&status, Some(&cast.ann));
    let answer = world.http(&request)?;
    goes(&answer, "a read of the proposal under way")?;
    // A holder that died while it ran ends a proposal unknown, so what it says is one of the two.
    let word = text_at(&answer, "admission");
    if !matches!(word.as_deref(), Some("running" | "unknown")) {
        return Err(format!("the gate has not ended, and that says {}", shown(&answer)).into());
    }
    let request = world.get(&status, Some(&cast.cara));
    refused(&world.http(&request)?, "not_allowed", "a stranger's read of a proposal")?;
    // The gate runs on, and the proposal goes on to its end.
    let verdict = temper_check::gate::verdict_on(&asked.bundle, Vec::new());
    let now_ms = world.now_ms();
    let turn = world.api().admitted(asked, Some(&verdict), now_ms);
    let answer = world.run_out(turn)?;
    goes(&answer, "the proposal's end, past its caller's wait")?;
    let request = world.get(&status, Some(&cast.ann));
    let answer = world.http(&request)?;
    let word = text_at(&answer, "admission");
    if !matches!(word.as_deref(), Some("admitted" | "unknown")) {
        return Err(format!("the proposal ended, and that says {}", shown(&answer)).into());
    }
    Ok(())
}

fn after_a_deploy(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    // The same bundle again may be checked, and a new version waits for the step that holds it to stored records.
    let request = check_only(world, cast, &cast.ann, &parcels_bundle());
    let answer = world.http(&request)?;
    goes(&answer, "a check of what is served")?;
    let request = check_only(world, cast, &cast.ann, &super::world::another_version());
    refused(
        &world.http(&request)?,
        "new_version_not_checked_yet",
        "a check of a new version",
    )?;
    let mut request = world.post(&cast.path("/bundles"), Some(&cast.ann), &parcels_bundle());
    request
        .headers
        .push(("x-temper-budget-ms".to_owned(), "soon".to_owned()));
    refused(&world.http(&request)?, "malformed_budget", "a budget that is no number")
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    checks(world, &cast)?;
    a_budget(world, &cast)?;
    after_a_deploy(world, &cast)?;
    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
