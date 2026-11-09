//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! Over the API, a move that failed says so, with the code of what failed and that code's fixed sentence, and never
//! unknown, which is only for what the kernel can't tell. Every node's disk fills as a move reaches its actor: its commit
//! fails, with its actor as it was, or its actor can't start again to take it, so nothing of it committed and its caller may
//! go again, and it hears that, in the words of the code and none of the store's. Once the disks have room, the same
//! request under the same key commits, at the position the failed try never filled.
use super::world::{Claims, Issuer, Marks, NOTE_SET, Stop, World, code_of, goes, notes_bundle, number, ran, said};
use crate::Ending;
use temper_kernel::outcome::FailureCode;

const ANN: &str = "subject-ann-4444";
/// More than a commit can put on a disk with no room.
const LARGE_BYTES: usize = 64 * 1024;

fn note_path(app: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{NOTE_SET}('n1')/App.{action}")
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
    let body = format!(r#"{{"says":"{says}"}}"#);
    let amend = world.post(&note_path(&app, "amend"), Some(&ann), &body);
    let answer = world.http_with_disks_full_at(&amend, "Note-n1")?;
    let shown = String::from_utf8_lossy(&answer.body).into_owned();
    if answer.status != 503 || code_of(&answer).as_deref() != Some("unavailable") {
        return Err(format!(
            "a commit that failed on a full disk was answered {} {shown}",
            answer.status
        )
        .into());
    }
    let failed = said(&answer, "failed");
    let code = [FailureCode::Store, FailureCode::Runtime]
        .into_iter()
        .find(|code| failed.as_deref() == Some(code.word()));
    let Some(code) = code else {
        return Err(format!("a commit that failed on a full disk did not say what failed: {shown}").into());
    };
    if said(&answer, "words").as_deref() != Some(code.sentence()) {
        return Err(format!("what failed is said in the code's one sentence, and this said: {shown}").into());
    }
    for words in ["SQLite", "sqlite", "database", "disk"] {
        if shown.contains(words) {
            return Err(format!("what a caller hears holds what the store said: {shown}").into());
        }
    }

    world.disks_are_freed()?;
    let again = world.http_until_it_goes(&amend)?;
    goes(&again, "the same move once there was room")?;
    if number(&again, "position") != Some(1) {
        return Err(format!(
            "nothing of the failed move committed, so it fills the next position, and this answered {}",
            String::from_utf8_lossy(&again.body)
        )
        .into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
