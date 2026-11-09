//! covers = ["S-READ-03", "S-POLICY-08"]
//! route = "dst"
//!
//! An app's API is generated from the IR it serves. Its `$metadata` has the app's id as its namespace and lists its sets and
//! the actions a request can reach, and not the one no statement permits. Its OpenAPI document says the same through the
//! OASIS mapping, and the client generated from that holds its operations and adds a key to each write. Its policy sheet is
//! served at one route, whole to its owner and what it publishes to anyone else. A readable name redirects to the path with
//! the id, and every answer here names the bundle it was served under. Another app has another namespace, another tenant
//! reaches none of it, and an app with no bundle has nothing to describe. The kernel's own routes are one list, and each
//! route on it is one the kernel declares.
use super::world::{
    Cast, Stop, World, at, goes, header, json_of, names_bundle, ran, refused, shown, text_at, work_under_faults,
};
use crate::Ending;
use temper_ir::json::Json;

fn body_text(answer: &temper_api::ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

fn holds(text: &str, part: &str, what: &str) -> Result<(), Stop> {
    if text.contains(part) {
        return Ok(());
    }
    Err(format!("{what} should hold {part}, and is {text}").into())
}

fn holds_not(text: &str, part: &str, what: &str) -> Result<(), Stop> {
    if text.contains(part) {
        return Err(format!("{what} should not hold {part}, and is {text}").into());
    }
    Ok(())
}

fn the_metadata(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let request = world.get(&cast.path("/$metadata"), Some(&cast.ann));
    let answer = world.http(&request)?;
    goes(&answer, "$metadata")?;
    names_bundle(&answer, &cast.hash, "$metadata")?;
    let xml = body_text(&answer);
    holds(&xml, &format!("Namespace=\"{}\"", cast.app), "$metadata")?;
    for part in [
        "EntitySet Name=\"Parcel\"",
        "EntitySet Name=\"Depot\"",
        "Action Name=\"make\"",
        "Action Name=\"send\"",
        "Action Name=\"open_depot\"",
        "Property Name=\"label\"",
        "Parameter Name=\"kind\"",
    ] {
        holds(&xml, part, "$metadata")?;
    }
    holds_not(&xml, "Action Name=\"audit\"", "$metadata")?;
    // The same at the path below the app's records.
    let request = world.get(&cast.path("/tdata/$metadata"), Some(&cast.ann));
    goes(&world.http(&request)?, "$metadata below tdata")
}

fn the_openapi(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let request = world.get(&cast.path("/openapi.json"), Some(&cast.ann));
    let answer = world.http(&request)?;
    goes(&answer, "the OpenAPI document")?;
    names_bundle(&answer, &cast.hash, "the OpenAPI document")?;
    let document = json_of(&answer).ok_or_else(|| format!("the OpenAPI document is no JSON: {}", shown(&answer)))?;
    if !matches!(at(&document, "openapi"), Some(Json::Text(version)) if version.starts_with("3.")) {
        return Err(format!("that is no OpenAPI document: {}", shown(&answer)).into());
    }
    let info = at(&document, "info").ok_or("an OpenAPI document with no info")?;
    if !matches!(at(info, "version"), Some(Json::Text(version)) if *version == cast.hash) {
        return Err(format!("its version should be the bundle's hash: {}", shown(&answer)).into());
    }
    let paths = at(&document, "paths").ok_or("an OpenAPI document with no paths")?;
    let action = "/tdata/Parcel('{id}')/App.make";
    let make = at(paths, action).ok_or_else(|| format!("no path {action} in {}", shown(&answer)))?;
    let post = at(make, "post").ok_or("the move's path has no POST")?;
    if !matches!(at(post, "operationId"), Some(Json::Text(id)) if id == "Parcel_make") {
        return Err(format!("its operation should be Parcel_make: {}", shown(&answer)).into());
    }
    if at(paths, "/tdata/Parcel('{id}')/App.audit").is_some() {
        return Err("an internal action is described".into());
    }
    let client = world.get(&cast.path("/client.py"), Some(&cast.ann));
    let client = world.http(&client)?;
    goes(&client, "the generated client")?;
    names_bundle(&client, &cast.hash, "the generated client")?;
    let text = body_text(&client);
    holds(&text, "Parcel_make", "the generated client")?;
    holds(&text, "idempotency-key", "the generated client")?;
    holds_not(&text, "Parcel_audit", "the generated client")
}

fn the_sheet(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let request = world.get(&cast.path("/$sheet"), Some(&cast.ann));
    let whole = world.http(&request)?;
    goes(&whole, "the owner's read of the sheet")?;
    names_bundle(&whole, &cast.hash, "the sheet")?;
    let lines = |answer: &temper_api::ApiAnswer| match json_of(answer).as_ref().and_then(|json| at(json, "lines")) {
        Some(Json::Array(lines)) => Some(lines.len()),
        _ => None,
    };
    let owner_reads = lines(&whole).ok_or_else(|| format!("the sheet holds no lines: {}", shown(&whole)))?;
    if owner_reads == 0 {
        return Err("the owner read an empty sheet".into());
    }
    let request = world.get(&cast.path("/$sheet"), Some(&cast.cara));
    let part = world.http(&request)?;
    goes(&part, "a stranger's read of the sheet")?;
    let stranger_reads = lines(&part).ok_or_else(|| format!("the sheet holds no lines: {}", shown(&part)))?;
    if stranger_reads >= owner_reads {
        return Err(format!("a stranger read {stranger_reads} lines of a sheet of {owner_reads}").into());
    }
    Ok(())
}

fn the_name(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    // Who the owner is comes from any answer that names its caller.
    let asked = format!(r#"{{"app":"{}","moves":[]}}"#, cast.app);
    let request = world.post("/api/authorize", Some(&cast.ann), &asked);
    let answer = world.http(&request)?;
    goes(&answer, "an ask about nothing")?;
    let owner = text_at(&answer, "caller").ok_or_else(|| format!("no caller in {}", shown(&answer)))?;
    let request = world.get(&format!("/named/{owner}/parcels/$metadata"), Some(&cast.ann));
    let answer = world.http(&request)?;
    if answer.status != 307 || header(&answer, "location") != Some(cast.path("/$metadata").as_str()) {
        return Err(format!(
            "a readable name should redirect to its id: {} {:?}",
            shown(&answer),
            answer.headers
        )
        .into());
    }
    let request = world.get(&format!("/named/{owner}/no-such-name"), Some(&cast.ann));
    refused(&world.http(&request)?, "no_such", "a name no one has")?;
    let request = world.get(&format!("/named/{owner}/parcels"), Some(&cast.bea));
    refused(&world.http(&request)?, "no_such", "another tenant's read of the name")
}

fn the_kernel_list(world: &mut World, cast: &Cast) -> Result<(), Stop> {
    let request = world.get("/api/routes", Some(&cast.ann));
    let answer = world.http(&request)?;
    goes(&answer, "the kernel's list of routes")?;
    let json = json_of(&answer).ok_or("the list of routes is no JSON")?;
    let Some(Json::Array(routes)) = at(&json, "routes") else {
        return Err(format!("no routes in {}", shown(&answer)).into());
    };
    let mut said = Vec::new();
    for route in routes {
        let (
            Some(Json::Text(method)),
            Some(Json::Text(path)),
            Some(Json::Text(principal)),
            Some(Json::Array(outcomes)),
        ) = (
            at(route, "method"),
            at(route, "path"),
            at(route, "principal"),
            at(route, "outcomes"),
        )
        else {
            return Err(format!("a route says too little: {route:?}").into());
        };
        if principal.is_empty() || outcomes.is_empty() {
            return Err(format!("{method} {path} names no principal or outcome").into());
        }
        said.push(format!("{method} {path}"));
        // Each is a route the kernel declares: asked with no credential and nothing to go by it is refused for that.
        let filled = path
            .replace("{tenant}", "1")
            .replace("{app}", "1")
            .replace("{proposal}", "1")
            .replace("{owner}", "o")
            .replace("{readable}", "r");
        let request = temper_api::ApiRequest {
            method: method.clone(),
            path: filled,
            headers: vec![("Idempotency-Key".to_owned(), "k".to_owned())],
            body: Vec::new(),
        };
        let answer = world.http(&request)?;
        if text_at(&answer, "code").as_deref() == Some("undeclared_route") {
            return Err(format!("{method} {path} is on the list and undeclared: {}", shown(&answer)).into());
        }
    }
    for must in ["POST /api/authorize", "POST /apps/{app}/bundles", "POST /tenants"] {
        if !said.iter().any(|route| route == must) {
            return Err(format!("{must} is not on the kernel's list: {said:?}").into());
        }
    }
    let request = world.get("/api/openapi.json", Some(&cast.ann));
    let answer = world.http(&request)?;
    goes(&answer, "the kernel's OpenAPI document")?;
    holds(&body_text(&answer), "propose_bundle", "the kernel's OpenAPI document")?;
    let request = world.get("/api/client.py", Some(&cast.ann));
    let answer = world.http(&request)?;
    goes(&answer, "the kernel's client")?;
    holds(&body_text(&answer), "propose_bundle", "the kernel's client")
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let cast = world.cast(seed)?;
    // With no bundle there is nothing to describe.
    let request = world.get(&cast.path("/$metadata"), Some(&cast.ann));
    refused(&world.http(&request)?, "no_bundle", "$metadata before any deploy")?;
    world.deploy(&cast)?;
    the_metadata(world, &cast)?;
    the_openapi(world, &cast)?;
    the_sheet(world, &cast)?;
    the_name(world, &cast)?;
    the_kernel_list(world, &cast)?;

    // Another tenant's person reaches nothing of it, and the platform has no tenant to read it in.
    for path in ["/$metadata", "/openapi.json", "/client.py", "/$sheet"] {
        let request = world.get(&cast.path(path), Some(&cast.bea));
        refused(
            &world.http(&request)?,
            "no_such",
            &format!("another tenant's read of {path}"),
        )?;
    }
    // Another app has its own namespace.
    let request = world.post("/apps", Some(&cast.ann), r#"{"readable_name":"parcels-two"}"#);
    let answer = world.http(&request)?;
    goes(&answer, "a second app")?;
    let second = text_at(&answer, "app").ok_or("a second app's answer names none")?;
    let bundles = format!("/apps/{second}/bundles");
    let request = world.post(&bundles, Some(&cast.ann), &super::world::parcels_bundle());
    goes(&world.http(&request)?, "a second app's deploy")?;
    let request = world.get(&format!("/apps/{second}/$metadata"), Some(&cast.ann));
    let answer = world.http(&request)?;
    goes(&answer, "a second app's $metadata")?;
    holds(
        &body_text(&answer),
        &format!("Namespace=\"{second}\""),
        "a second app's $metadata",
    )?;

    let work = work_under_faults(world, &cast, 6);
    world.under_faults(work)
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
