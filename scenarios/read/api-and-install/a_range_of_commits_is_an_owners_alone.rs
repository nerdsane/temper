//! covers = ["S-READ-03", "S-LOG-07"]
//! route = "dst"
//!
//! The one route for a range of a record's commits reaches its actor, whose door says it is an owner's alone: a caller its
//! grants give no ownership hears a typed refusal holding nothing of the log, and another tenant finds no app. What it is
//! asked is read first, and nothing of it is kept. An owner's own read through this route waits on what a node's door takes
//! its grants from, and `checks/log-chain` holds the machine's answer to one.
use super::world::{Stop, World, goes, ran, refused, refused_naming, work_under_faults};
use crate::Ending;

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    world.deploy(&cast)?;
    let make = cast.path("/tdata/Parcel('c')/App.make");
    let request = world.post(
        &make,
        Some(&cast.ann),
        r#"{"label":"never-in-a-refusal","kind":"Box","weight":1}"#,
    );
    goes(&world.http(&request)?, "a parcel with a log")?;
    let before = world.commits_of_app(&cast.app);
    let range = cast.path("/tdata/Parcel('c')/$commits");
    let answer = world.http(&world.get(&range, Some(&cast.cara)))?;
    refused(&answer, "not_allowed", "a stranger's read of a range of commits")?;
    if String::from_utf8_lossy(&answer.body).contains("never-in-a-refusal") {
        return Err(format!(
            "a refusal held what the log does: {}",
            String::from_utf8_lossy(&answer.body)
        )
        .into());
    }
    refused(
        &world.http(&world.get(&range, Some(&cast.bea)))?,
        "no_such",
        "another tenant's read of it",
    )?;
    let from = format!("{range}?from=word");
    refused_naming(
        &world.http(&world.get(&from, Some(&cast.cara)))?,
        "bad_query_value",
        "from",
        "a range from no position",
    )?;
    let other = format!("{range}?$top=1");
    refused_naming(
        &world.http(&world.get(&other, Some(&cast.cara)))?,
        "unknown_query_option",
        "$top",
        "a range with an option it does not take",
    )?;
    if world.commits_of_app(&cast.app) != before {
        return Err("a read of a range left a commit".into());
    }
    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
