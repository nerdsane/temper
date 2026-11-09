//! covers = ["S-READ-03"]
//! route = "dst"
//!
//! The kernel itself refuses anything outside the bounded OData subset, each with a typed refusal naming what it refused,
//! and nothing is clamped, skipped or guessed: an unknown option, `$search`, `$apply` and `$batch`, `?await_integration`
//! which has no v2 meaning, an unknown property, a filter or order on an undeclared index, an `$expand` past its bounds, an
//! invalid cursor, an undeclared set, action or route, an action of another set, and an internal action. None of it leaves
//! anything in any log, and a repeat of a committed move still gets its first receipt under a path the app's version would
//! refuse. Under the seed's faults a refusal stays that refusal.
use super::world::{Cast, Stop, World, goes, ran, refused, refused_naming, text_at, work_under_faults};
use crate::Ending;

/// Comparisons one more than a filter may hold.
fn too_many_terms() -> String {
    let term = "label%20eq%20'x'";
    vec![term; 17].join("%20or%20")
}

fn refused_reads(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let parcel = cast.path("/tdata/Parcel");
    let terms = too_many_terms();
    let table: Vec<(String, &str, &str)> = vec![
        ("$search=x".to_owned(), "unknown_query_option", "$search"),
        ("$apply=x".to_owned(), "unknown_query_option", "$apply"),
        (
            "await_integration=true".to_owned(),
            "unknown_query_option",
            "await_integration",
        ),
        ("nonsense=1".to_owned(), "unknown_query_option", "nonsense"),
        ("$top=1&$top=2".to_owned(), "repeated_query_option", "$top"),
        ("$select=nope".to_owned(), "unknown_property", "nope"),
        ("$select=label,nope".to_owned(), "unknown_property", "nope"),
        ("$filter=note%20eq%20'x'".to_owned(), "undeclared_index", "note"),
        ("$filter=nope%20eq%20'x'".to_owned(), "unknown_property", "nope"),
        ("$filter=label%20eq%20".to_owned(), "bad_query_value", "$filter"),
        ("$filter=label%20like%20'x'".to_owned(), "bad_query_value", "$filter"),
        ("$filter=label%20eq%207".to_owned(), "bad_query_value", "$filter"),
        (format!("$filter={terms}"), "filter_past_its_bounds", "$filter"),
        ("$orderby=weight%20desc".to_owned(), "undeclared_index", "weight"),
        ("$orderby=label%20sideways".to_owned(), "bad_query_value", "$orderby"),
        ("$top=1000000".to_owned(), "top_past_its_limit", "$top"),
        ("$top=-1".to_owned(), "bad_query_value", "$top"),
        ("$count=maybe".to_owned(), "bad_query_value", "$count"),
        ("$expand=nope".to_owned(), "unknown_property", "nope"),
        (
            "$expand=a($expand=b($expand=c))".to_owned(),
            "expand_past_its_bounds",
            "$expand",
        ),
        ("$expand=a($top=100000)".to_owned(), "expand_past_its_bounds", "$expand"),
        ("$skiptoken=never-issued".to_owned(), "invalid_cursor", "$skiptoken"),
    ];
    for (query, code, names) in table {
        let request = world.get(&format!("{parcel}?{query}"), Some(&cast.ann));
        let answer = world.http(&request)?;
        refused_naming(&answer, code, names, &format!("a list with ?{query}"))?;
    }
    // What is in the subset gets as far as the list itself, which says it is not served yet and refuses nothing it asked.
    let request = world.get(
        &format!("{parcel}?$select=label&$filter=label%20eq%20'a'%20and%20(phase%20eq%20'Open'%20or%20created%20gt%200)&$orderby=label%20desc&$top=10&$count=true"),
        Some(&cast.ann),
    );
    refused_naming(
        &world.http(&request)?,
        "list_not_served",
        "Parcel",
        "a list inside the subset",
    )?;
    let nope = cast.path("/tdata/Nope");
    let request = world.get(&nope, Some(&cast.ann));
    refused_naming(&world.http(&request)?, "undeclared_set", "Nope", "a list of no set")
}

fn refused_writes(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let make = cast.path("/tdata/Parcel('p')/App.make");
    let body = r#"{"label":"a","kind":"Box","weight":1}"#;
    for (path, code, names) in [
        (
            format!("{make}?await_integration=true"),
            "unknown_query_option",
            "await_integration".to_owned(),
        ),
        (
            cast.path("/tdata/Parcel('p')/App.nope"),
            "undeclared_action",
            "nope".to_owned(),
        ),
        (
            cast.path("/tdata/Depot('p')/App.make"),
            "action_of_another_set",
            "make".to_owned(),
        ),
        (
            cast.path("/tdata/Parcel('p')/App.audit"),
            "internal_action",
            "audit".to_owned(),
        ),
        (
            cast.path("/tdata/$batch"),
            "undeclared_route",
            format!("POST {}", cast.path("/tdata/$batch")),
        ),
        (
            cast.path("/$batch"),
            "undeclared_route",
            format!("POST {}", cast.path("/$batch")),
        ),
        (
            cast.path("/tdata/Parcel('p')/Other.make"),
            "undeclared_route",
            format!("POST {}", cast.path("/tdata/Parcel('p')/Other.make")),
        ),
    ] {
        let request = world.post(&path, Some(&cast.ann), body);
        let answer = world.http(&request)?;
        refused_naming(&answer, code, &names, &format!("POST {path}"))?;
    }
    let delete = temper_api::ApiRequest {
        method: "DELETE".to_owned(),
        ..world.get(&cast.path("/tdata/Parcel('p')"), Some(&cast.ann))
    };
    let path = cast.path("/tdata/Parcel('p')");
    refused_naming(
        &world.http(&delete)?,
        "undeclared_route",
        &format!("DELETE {path}"),
        "a DELETE",
    )?;
    // A key past a write's own schema names the key.
    let request = world.post(&make, Some(&cast.ann), r#"{"bogus":1}"#);
    let answer = world.http(&request)?;
    refused(&answer, "bad_input", "a move with an undeclared key")?;
    if !text_at(&answer, "why").is_some_and(|why| why.contains("bogus")) {
        return Err(format!(
            "an undeclared key should be named, and got {}",
            String::from_utf8_lossy(&answer.body)
        )
        .into());
    }
    // A malformed If-Match or pin says which it was, and nothing runs.
    for (header, value, code) in [
        ("If-Match", "a-word", "malformed_if_match"),
        ("x-temper-pinned-version", "", "malformed_pin"),
    ] {
        let mut request = world.post(&make, Some(&cast.ann), body);
        request.headers.push((header.to_owned(), value.to_owned()));
        refused(&world.http(&request)?, code, header)?;
    }
    Ok(())
}

/// A repeat of what committed gets its first receipt under whatever path the version would refuse.
fn a_repeat_comes_first(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let make = cast.path("/tdata/Depot('d')/App.open_depot");
    let first = world.post(&make, Some(&cast.ann), "{}");
    let answer = world.http(&first)?;
    goes(&answer, "a first move on a depot")?;
    let again = world.http(&first)?;
    goes(&again, "a repeat of it")?;
    if text_at(&again, "mark").as_deref() != Some("replayed") {
        return Err(format!(
            "a repeat should be marked replayed: {}",
            String::from_utf8_lossy(&again.body)
        )
        .into());
    }
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    world.deploy(&cast)?;
    let before = world.commits_of_app(&cast.app);
    refused_reads(world, &cast)?;
    refused_writes(world, &cast)?;
    let after = world.commits_of_app(&cast.app);
    if after != before {
        return Err(format!("what was refused left commits: {before} became {after}").into());
    }
    a_repeat_comes_first(world, &cast)?;
    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
