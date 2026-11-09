//! covers = ["S-IR-05"]
//! route = "dst"
//!
//! What a person may type where a record's id goes, through the production API: an empty id, or one past `RECORD_ID`,
//! is no id, so a read, a history and a first move naming it are each refused with a typed reason, and none is told to
//! come back later. Under the seed's faults such a path still goes nowhere, and it leaves no row in the app's actors.
//! What an id within the limit does on a real disk is finding 59, which this leaves out.
use super::world::{
    Claims, Expect, Issuer, Marks, NOTE_SET, Stop, Work, World, goes, notes_bundle, ran, refused_with_a_reason,
};
use crate::Ending;
use temper_api::ApiRequest;
use temper_ir::limits::RECORD_ID;

const ANN: &str = "subject-ann-5858";
const ROUNDS_UNDER_FAULTS: u64 = 4;

fn get(path: &str, credential: &str) -> ApiRequest {
    ApiRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        body: Vec::new(),
    }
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

    let most = usize::try_from(RECORD_ID.value().0).map_err(|_| "a record id's limit is no size")?;
    let of_record = |id: &str| format!("/apps/{app}/tdata/{NOTE_SET}('{id}')");
    let past_the_limit = "n".repeat(most.saturating_add(1));
    let mut work = Vec::new();
    for (id, what) in [("", "an empty id"), (past_the_limit.as_str(), "an id past the limit")] {
        let record = of_record(id);
        let read = get(&record, &ann);
        refused_with_a_reason(&world.http(&read)?, &format!("a read of {what}"))?;
        let history = get(&format!("{record}/$history"), &ann);
        refused_with_a_reason(&world.http(&history)?, &format!("a history of {what}"))?;
        let first_move = world.post(&format!("{record}/App.write"), Some(&ann), r#"{"says":"a note"}"#);
        refused_with_a_reason(&world.http(&first_move)?, &format!("a move of {what}"))?;
        for _ in 0..ROUNDS_UNDER_FAULTS {
            for request in [read.clone(), first_move.clone()] {
                work.push(Work {
                    request,
                    expect: Expect::NeverGoes,
                });
            }
        }
    }
    world.under_faults(work)?;
    let rows = world.commits_of_app(&app)?;
    if !rows.is_empty() {
        return Err(format!("what is no id left {} rows in the app's actors", rows.len()).into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
