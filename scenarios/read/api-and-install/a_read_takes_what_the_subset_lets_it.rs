//! covers = ["S-READ-03", "S-LOG-03"]
//! route = "dst"
//!
//! A read of one record takes `$select` and names the bundle it was served under, and a property its version does not
//! declare is refused by name, never skipped. A read may name the least position it will take, and at a position it has not
//! reached hears a typed retryable outcome, never an older answer. Under the seed's faults what it answers stays what the
//! door minted.
use super::world::{
    Cast, Stop, World, at, goes, json_of, names_bundle, ran, refused, refused_naming, shown, work_under_faults,
};
use crate::Ending;
use temper_api::ApiRequest;
use temper_ir::json::Json;

fn with_header(mut request: ApiRequest, name: &str, value: &str) -> ApiRequest {
    request.headers.push((name.to_owned(), value.to_owned()));
    request
}

/// The answer's fields, by name, and the position of its log it reflects.
fn fields_of(answer: &temper_api::ApiAnswer) -> Result<(Vec<String>, String), Stop> {
    let json = json_of(answer).ok_or_else(|| format!("no JSON in {}", shown(answer)))?;
    let Some(Json::Object(fields)) = at(&json, "fields") else {
        return Err(format!("no fields in {}", shown(answer)).into());
    };
    let Some(Json::Number(position)) = at(&json, "position") else {
        return Err(format!("no position in {}", shown(answer)).into());
    };
    Ok((
        fields.iter().map(|(name, _)| name.clone()).collect(),
        position.to_decimal(),
    ))
}

fn reads(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let make = cast.path("/tdata/Parcel('r')/App.make");
    let request = world.post(&make, Some(&cast.ann), r#"{"label":"r","kind":"Crate","weight":3}"#);
    goes(&world.http(&request)?, "a parcel to read")?;
    let path = cast.path("/tdata/Parcel('r')");
    let answer = world.http(&world.get(&path, Some(&cast.ann)))?;
    goes(&answer, "a read of it")?;
    names_bundle(&answer, &cast.hash, "a read")?;
    let (fields, position) = fields_of(&answer)?;
    for must in ["label", "kind", "weight"] {
        if !fields.iter().any(|field| field == must) {
            return Err(format!("a read should hold {must}: {}", shown(&answer)).into());
        }
    }
    let selected = format!("{path}?$select=label");
    let answer = world.http(&world.get(&selected, Some(&cast.ann)))?;
    goes(&answer, "a read that selects")?;
    let (fields, _) = fields_of(&answer)?;
    if fields != ["label"] {
        return Err(format!("a read that selects holds what it selected: {}", shown(&answer)).into());
    }
    for (query, code, names) in [
        ("$select=nope", "unknown_property", "nope"),
        ("$expand=nope", "unknown_property", "nope"),
        ("$filter=label%20eq%20'r'", "unknown_query_option", "$filter"),
        ("await_integration=true", "unknown_query_option", "await_integration"),
    ] {
        let request = world.get(&format!("{path}?{query}"), Some(&cast.ann));
        refused_naming(&world.http(&request)?, code, names, &format!("a read with ?{query}"))?;
    }
    let nope = cast.path("/tdata/Nope('r')");
    refused_naming(
        &world.http(&world.get(&nope, Some(&cast.ann)))?,
        "undeclared_set",
        "Nope",
        "a read of no set",
    )?;
    // At the position its write's receipt named it has what it asked for, and past that it is told to come back.
    let at_receipt = with_header(world.get(&path, Some(&cast.ann)), "x-temper-min-position", &position);
    goes(&world.http(&at_receipt)?, "a read at the position it names")?;
    let least = format!("{position}9");
    let past = with_header(world.get(&path, Some(&cast.ann)), "x-temper-min-position", &least);
    let answer = world.http(&past)?;
    if answer.status != 503 {
        return Err(format!("a position not reached is retryable, and got {}", shown(&answer)).into());
    }
    refused(&answer, "position_not_reached", "a read past the log")?;
    let malformed = with_header(world.get(&path, Some(&cast.ann)), "x-temper-min-position", "soon");
    refused(
        &world.http(&malformed)?,
        "malformed_min_position",
        "a position that is no number",
    )?;
    // A record that is not there is not there, a read of what no move made writes nothing, and another tenant has no app.
    let before = world.commits_of_app(&cast.app);
    let absent = cast.path("/tdata/Parcel('never')");
    refused(
        &world.http(&world.get(&absent, Some(&cast.ann)))?,
        "no_such_record",
        "a read of what no move made",
    )?;
    if world.commits_of_app(&cast.app) != before {
        return Err("a read left a commit".into());
    }
    refused(
        &world.http(&world.get(&path, Some(&cast.bea)))?,
        "no_such",
        "another tenant's read",
    )
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    world.deploy(&cast)?;
    reads(world, &cast)?;
    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
