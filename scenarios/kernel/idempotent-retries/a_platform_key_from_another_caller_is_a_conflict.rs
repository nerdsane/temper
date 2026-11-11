//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! The same key and body from another person of the tenant, who may make apps, is a typed conflict on the tenant's
//! log, `409 key_conflict`, and the log gains no row: a key compared without its principal is L2-059, and a keyed
//! reply that answers another principal is upstream lead 9. Neither may another caller's row take the first's place,
//! so after it the first caller's repeat still gets its first receipt, the same app at the same position, from the
//! log's next holder too.
//!
//! Under the seed's faults, the two of them send under shared keys with the same and with other bodies, and the
//! first caller repeats. On every node's copy of the tenant's log no key is in two rows, and no key made a second
//! app. With the faults over, the first caller's repeat still gets its first receipt.
use super::platform_keys::{app_under, apps_made, first_receipt, key_conflict, one_row_per_key, people, receipt};
use crate::Ending;
use crate::read_first_path::{Expect, Stop, Work, World, ran};

/// How many keys the two of them share under the seed's faults.
const SHARED_KEYS: usize = 4;

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let people = people(world, seed)?;
    let log = people.log.clone();

    let first = app_under(world, &people.ann, "k-w", "w one");
    let made = receipt(&world.http(&first)?, "Ann's app w one under k-w")?;
    let before = world.length(&log)?;

    let caras = app_under(world, &people.cara, "k-w", "w one");
    key_conflict(&world.http(&caras)?, "Cara's w one under k-w, Ann's key")?;
    world.unchanged(&[log.as_str()], &[before], "another caller under a used key")?;

    first_receipt(
        &world.http(&first)?,
        &made,
        "Ann's repeat of w one under k-w, after Cara's",
    )?;
    world.holder_dies(&log)?;
    first_receipt(
        &world.http(&first)?,
        &made,
        "Ann's repeat of w one under k-w, from the log's next holder",
    )?;
    one_row_per_key(world, &log, 1)?;

    let mut work = Vec::new();
    for at in 0..SHARED_KEYS {
        let key = format!("k-f{at}");
        let sent = [
            (people.ann.as_str(), format!("f{at} one")),
            (people.cara.as_str(), format!("f{at} one")),
            (people.ann.as_str(), format!("f{at} two")),
            (people.cara.as_str(), format!("f{at} three")),
        ];
        for (credential, readable) in sent {
            work.push(Work {
                request: app_under(world, credential, &key, &readable),
                expect: Expect::GoodCredential,
            });
        }
        work.push(Work {
            request: first.clone(),
            expect: Expect::GoodCredential,
        });
    }
    let apps = apps_made(world, &log)?;
    world.under_faults(work)?;
    one_row_per_key(world, &log, apps.saturating_add(SHARED_KEYS))?;
    first_receipt(
        &world.http(&first)?,
        &made,
        "Ann's repeat of w one under k-w, with the faults over",
    )?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
