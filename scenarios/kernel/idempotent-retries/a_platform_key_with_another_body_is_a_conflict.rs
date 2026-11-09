//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A platform log keeps a caller's key as any actor's log does (S-LOG-11): over the production API, to a tenant's
//! log, the same key from the same person with another body is a typed conflict, `409 key_conflict`, and the log
//! gains no row. Another readable name under a used key is no new write: a key compared without its params is
//! L2-059, and a second app under one key is a same-key retry that ran again (L2-060). After it, the first request's
//! repeat gets its first receipt, the same app at the same position, and so it does from the log's next holder.
use super::platform_keys::{app_under, first_receipt, key_conflict, people, receipt};
use crate::Ending;
use crate::read_first_path::{Stop, World, ran};

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let people = people(world, seed)?;
    let log = people.log.clone();

    let first = app_under(world, &people.ann, "k-z", "z one");
    let made = receipt(&world.http(&first)?, "Ann's app z one under k-z")?;
    let before = world.length(&log)?;

    let other = app_under(world, &people.ann, "k-z", "z two");
    key_conflict(&world.http(&other)?, "Ann's z two under k-z, the key of her z one")?;
    world.unchanged(
        &[log.as_str()],
        &[before],
        "a request under a used key with another body",
    )?;

    first_receipt(&world.http(&first)?, &made, "Ann's repeat of z one under k-z")?;
    world.holder_dies(&log)?;
    first_receipt(
        &world.http(&first)?,
        &made,
        "Ann's repeat of z one under k-z, from the log's next holder",
    )?;
    key_conflict(
        &world.http(&other)?,
        "Ann's z two under k-z, from the log's next holder",
    )?;
    world.unchanged(&[log.as_str()], &[before], "a repeat, and a conflict of its key")?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
