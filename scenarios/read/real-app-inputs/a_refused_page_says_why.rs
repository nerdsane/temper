//! covers = ["S-POLICY-06", "S-READ-05"]
//! route = "dst"
//!
//! A caller the policy won't let read a record's history hears what a refused read of that record says: what refused it,
//! what would pass, how to ask and words made from those, and nothing of the record. Under the seed's faults a refused
//! page stays refused for that reason, or is an outage, and never holds a move.
use super::world::{
    Claims, Expect, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, goes, move_path, ran, refused, sample_bundle,
    shown,
};
use crate::Ending;
use temper_api::ApiAnswer;
use temper_ir::json::{Json, json_from_text};
use temper_ir::limits::{DepthLeft, RECURSION};

const ANN: &str = "subject-ann-5151";
const NOTE: &str = "Note";
const WORK: u64 = 6;
const WRITE: &str = r#"{"says":"a secret note","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{"shelf":"top","slot":"None"},"due":0,"wait":0,"done":false,"total":"0"}"#;
/// What a refusal the policy decided says, each a field a client reads.
const FIELDS: [&str; 3] = ["refused_by", "would_pass", "how_to_ask"];

/// These fields of a refusal, as its body wrote them.
fn told(answer: &ApiAnswer, what: &str) -> Result<Vec<Json>, Stop> {
    refused(answer, "not_allowed", what)?;
    let json = json_from_text(&answer.body, DepthLeft::of(RECURSION))
        .map_err(|why| Stop::from(format!("{what}: {why:?} in {}", shown(answer))))?;
    let Json::Object(parts) = json else {
        return Err(format!("{what} is no object: {}", shown(answer)).into());
    };
    let mut held = Vec::new();
    for field in FIELDS.iter().chain(["words"].iter()) {
        let one = parts
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, value)| value.clone());
        held.push(one.ok_or_else(|| format!("{what} says no {field}: {}", shown(answer)))?);
    }
    Ok(held)
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    // A program for her, which no statement of the app lets read.
    let agent = site.signed(&Claims::of("records", ANN, now).by_program("a-program"));
    world
        .shell
        .never_kept
        .extend([ann.clone(), agent.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;
    let write = world.post(&move_path(&app, NOTE, "n1", "write"), Some(&ann), WRITE);
    goes(&world.http(&write)?, "a person's first move")?;

    let record = format!("/apps/{app}/tdata/{NOTE}('n1')");
    let page = format!("{record}/$history");
    goes(
        &world.http(&world.get(&page, Some(&ann)))?,
        "a page for someone who may read",
    )?;

    let refused_read = world.http(&world.get(&record, Some(&agent)))?;
    let of_a_read = told(&refused_read, "a refused read")?;
    let refused_page = world.http(&world.get(&page, Some(&agent)))?;
    let of_a_page = told(&refused_page, "a refused page")?;
    if of_a_page != of_a_read {
        return Err(format!(
            "a refused page says {} where a refused read says {}",
            shown(&refused_page),
            shown(&refused_read)
        )
        .into());
    }
    if String::from_utf8_lossy(&refused_page.body).contains("a secret note") {
        return Err(format!("a refused page holds the record: {}", shown(&refused_page)).into());
    }

    // Under the seed's faults a refused page never goes through.
    let mut work = Vec::new();
    for at in 0..WORK {
        let request = world.post(&move_path(&app, NOTE, &format!("w{at}"), "write"), Some(&ann), WRITE);
        work.push(Work::good(&request));
        let read = world.get(&format!("/apps/{app}/tdata/{NOTE}('w{at}')/$history"), Some(&agent));
        work.push(Work {
            request: read,
            expect: Expect::NeverGoes,
        });
    }
    world.under_faults(work)?;
    for at in 0..WORK {
        let read = world.get(&format!("/apps/{app}/tdata/{NOTE}('w{at}')/$history"), Some(&agent));
        let answer = world.http_until_told(&read)?;
        if answer.status == 404 {
            continue;
        }
        told(&answer, "a refused page once the faults are over")?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
