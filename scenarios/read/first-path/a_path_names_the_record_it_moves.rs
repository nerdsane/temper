//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A record is committed in the actor its id names, and its set is part of that name. A real caller's path that names a
//! set no app declares, or another set than the action's record, is no way to a second record of one id: a first move
//! there is refused and leaves no row, and the record the id names is the only one there is.
use super::world::{Claims, Issuer, Marks, NOTE_SET, Stop, World, code_of, goes, notes_bundle, ran, said};
use crate::Ending;

const ANN: &str = "subject-ann-4444";
const SAYS: &str = r#"{"says":"a note"}"#;

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://a.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    let app = world.app_by(&ann, "notes")?;
    let bundle = notes_bundle();
    let request = world.post(&format!("/apps/{app}/bundles"), Some(&ann), &bundle);
    goes(&world.http(&request)?, "the owner's proposal")?;

    let first = world.post(
        &format!("/apps/{app}/tdata/{NOTE_SET}('n1')/App.write"),
        Some(&ann),
        SAYS,
    );
    let answer = world.http(&first)?;
    goes(&answer, "a first move on a note")?;
    let actor = said(&answer, "actor");

    // The same id and the same action, by a path that names another set.
    let again = world.post(
        &format!("/apps/{app}/tdata/Elsewhere('n1')/App.write"),
        Some(&ann),
        SAYS,
    );
    let answer = world.http(&again)?;
    if code_of(&answer).is_none() {
        return Err(format!(
            "a path naming a set no app declares made a second note n1, at {:?} beside {actor:?}: {}",
            said(&answer, "actor"),
            String::from_utf8_lossy(&answer.body)
        )
        .into());
    }
    if code_of(&answer).as_deref() != Some("undeclared_action") {
        return Err(format!(
            "a path naming a set no app declares was to be an undeclared action, and answered {:?}",
            String::from_utf8_lossy(&answer.body)
        )
        .into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
