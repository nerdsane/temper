//! covers = ["S-COMMIT-03", "S-LOG-11"]
//! route = "dst"
//!
//! Every node's disk fills as a move is about to reach its actor, and later each has room again. A scenario once seemed
//! to show the platform logs never running again after that, every request answered `503 {"code":"unavailable"}`
//! (DST-FINDINGS 96); its free was a step that left each disk full, and no code of v2's was at fault. A move that
//! failed committed nothing, so its caller may go again (S-COMMIT-02), and a repeat under its key settles it
//! (S-COMMIT-03); and platform logs are actors under the same rules as any other's (S-LOG-11), which a disk with room
//! again serves. So through the production API, once the disks have room the same move under its key commits at the
//! position its failed try never filled, the tenant's log makes a new app and the cluster's a new tenant, and after the
//! seed's faults the note still moves, each as a client gets there that was told it may go again.
use super::world::{Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, goes, notes_bundle, number, ran};
use crate::Ending;
use temper_api::{ApiAnswer, ApiRequest};

const ANN: &str = "subject-ann-9696";
/// More than a commit can put on a disk with no room.
const LARGE_BYTES: usize = 64 * 1024;
/// How many times a client told it may go again goes again, and the time between: what the scenario that found this
/// tried, five times 25 s apart.
const TRIES: usize = 5;
const BETWEEN_TRIES_MS: u64 = 25_000;
/// How many moves the seed's workload asks for under its faults.
const MOVES_UNDER_FAULTS: usize = 4;

fn note_path(app: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{NOTE_SET}('n1')/App.{action}")
}

fn shown(answer: &ApiAnswer) -> String {
    format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body))
}

/// The same request under its key until it goes through, as a client does that was told it may go again, as far as
/// one tries.
fn until_it_goes(world: &mut World, request: &ApiRequest) -> Result<ApiAnswer, Stop> {
    let mut answer = world.http(request)?;
    for _ in 1..TRIES {
        if (200..300).contains(&answer.status) {
            break;
        }
        world.time_passes(BETWEEN_TRIES_MS)?;
        answer = world.http(request)?;
    }
    Ok(answer)
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://a.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    let app = world.app_by(&ann, "notes")?;
    let proposal = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &notes_bundle());
    goes(&world.http(&proposal)?, "the owner's proposal")?;
    let first = world.post(&note_path(&app, "write"), Some(&ann), r#"{"says":"a note"}"#);
    goes(&world.http(&first)?, "a first move on a note")?;

    let says = "x".repeat(LARGE_BYTES);
    let amend = world.post(
        &note_path(&app, "amend"),
        Some(&ann),
        &format!(r#"{{"says":"{says}"}}"#),
    );
    let full = world.http_with_disks_full_at(&amend, "Note-n1")?;
    if (200..300).contains(&full.status) {
        return Err(format!("a move went through with every node's disk full: {}", shown(&full)).into());
    }

    world.disks_are_freed()?;
    let again = until_it_goes(world, &amend)?;
    goes(&again, "the same move under its key, once every disk had room again")?;
    if number(&again, "position") != Some(1) {
        return Err(format!(
            "nothing of the failed move committed, so it fills the next position, and it was answered {}",
            shown(&again)
        )
        .into());
    }
    let new_app = world.post("/apps", Some(&ann), r#"{"readable_name":"notes-again"}"#);
    goes(
        &until_it_goes(world, &new_app)?,
        "a new app in the tenant's log, once every disk had room again",
    )?;
    let platform = world.platform_credential();
    let new_tenant = world.post("/tenants", Some(&platform), "{}");
    goes(
        &until_it_goes(world, &new_tenant)?,
        "a new tenant in the cluster's log, once every disk had room again",
    )?;

    let mut work = Vec::new();
    for at in 0..MOVES_UNDER_FAULTS {
        let body = format!(r#"{{"says":"round {at}"}}"#);
        work.push(Work {
            request: world.post(&note_path(&app, "amend"), Some(&ann), &body),
            expect: Expect::GoodCredential,
        });
    }
    world.under_faults(work)?;
    let last = world.post(&note_path(&app, "amend"), Some(&ann), r#"{"says":"last"}"#);
    goes(&until_it_goes(world, &last)?, "a move once the seed's faults were over")
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
