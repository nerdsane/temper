//! What a simulation decides (S-READ-10, docs/design/sim-anywhere.md sections 7 and 8): from a request's bytes, which the
//! route builds from what the node read itself (the bundle, the grants and each actor the run reaches, whole, at its
//! position) and the caller's moves, the answer's bytes. The node's shell runs it in a process of its own
//! (`temper-sim-app simulate`), and the simulator's front runs it on its one thread.
//!
//! It is pure: no I/O, no clock and no randomness but the seeds the request names. Each run decides its moves as a node
//! does ([`world`]), and what it answers is what the read door mints for the route's caller over the run's end: a record
//! or a field the caller may not read never appears, nor a follow-on on such a record. A run that reaches an actor the
//! request did not carry answers which, and the route asks again with them.

mod draws;
mod world;

use std::collections::BTreeMap;

use temper_api::json::{as_value, parse, written};
use temper_api::refusal::Status;
use temper_ir::encoding::read_stored;
use temper_ir::hash::{Hash, bytes_of_hex, hex_of, sha256};
use temper_ir::json::Json;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Count, DepthLeft, POLICY_WORK, RECURSION, STEPS_ONE_SIMULATION_RUNS};
use temper_ir::values::{Name, OpaqueId};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::serving_verdict;
use temper_kernel::claims::actor_at_the_door;
use temper_kernel::control::ControlReply;
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::module_call::DoorReply;
use temper_kernel::policy::Authority;
use temper_kernel::read::UnderPolicy;
use temper_kernel::snapshot::ActorSnapshot;
use temper_policy::CedarDoor;
use temper_step::one_move::TransitionTable;
use temper_wasm::{AppModules, ModuleHost, NamedArtefact};

use crate::draws::{Draws, GENERATOR};
use crate::world::{Held, Shared, World, member, number, record_name, request_of, said, texts};

/// The fields a caller's body may hold.
const ASKED_FIELDS: [&str; 8] = [
    "moves",
    "run_for_ms",
    "steps",
    "seeds",
    "seed_start",
    "count",
    "bundle",
    "replies",
];
/// The fields a move may hold.
const MOVE_FIELDS: [&str; 5] = ["record", "action", "input", "at_ms", "as"];

/// What the program answers.
enum Said {
    /// The run reached these actors, which the request did not carry.
    Needs(Vec<String>),
    /// The route answers this status and body as they are.
    Answer(Status, Json),
}

fn refusal(status: Status, code: &str, more: Vec<(&str, Json)>) -> Said {
    let mut body = vec![("code", said(code))];
    body.extend(more);
    Said::Answer(status, texts(body))
}

fn bad(why: &str, at: Option<usize>) -> Said {
    let mut more = vec![("why", said(why))];
    more.extend(at.map(|at| ("move", place(at))));
    refusal(Status::Malformed, "bad_request", more)
}

/// A request the route built that this can't read: a node's fault, not the caller's, and it changes nothing.
fn unavailable() -> Said {
    refusal(Status::Unavailable, "unavailable", Vec::new())
}

fn place(at: usize) -> Json {
    number(u64::try_from(at).unwrap_or(u64::MAX))
}

fn whole(json: &Json) -> Option<u64> {
    match json {
        Json::Number(number) => number.to_decimal().parse().ok(),
        Json::Null | Json::Bool(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => None,
    }
}

fn text<'j>(json: &'j Json, key: &str) -> Option<&'j str> {
    match member(json, key) {
        Some(Json::Text(value)) => Some(value),
        Some(_) | None => None,
    }
}

/// The answer to one simulation request.
#[must_use]
pub fn answer(request: &[u8]) -> Vec<u8> {
    let json = match answered(request) {
        Said::Needs(actors) => texts(vec![(
            "needs",
            Json::Array(actors.iter().map(|one| said(one)).collect()),
        )]),
        Said::Answer(status, body) => texts(vec![
            ("status", number(u64::from(status.http_status()))),
            ("body", body),
        ]),
    };
    written(&json, DepthLeft::of(RECURSION))
        .unwrap_or_else(|| {
            let status = Status::BodyTooLong.http_status();
            format!("{{\"status\":{status},\"body\":{{\"code\":\"too_much\",\"what\":\"answer\"}}}}")
        })
        .into_bytes()
}

/// What the route read, as the program runs on it.
struct Read {
    app: App,
    artefacts: Vec<NamedArtefact>,
    principal: Principal,
    grants: AdoptedGrants,
    reads_grants: bool,
    now_ms: u64,
    actors: BTreeMap<String, Held>,
    bundle: String,
}

/// The route's request, read; none when it is not as the route writes it.
fn read_request(request: &Json) -> Option<Read> {
    let bundle = text(request, "bundle")?.to_owned();
    let verdict = VerdictRecord::read(text(request, "verdict")?)?;
    let verdict = serving_verdict(&bundle, &THIS_RELEASE, vec![verdict])?;
    let app = read_stored(verdict.stored.as_ref()?, DepthLeft::of(RECURSION)).ok()?;
    // What admission compiled of each module, in the file its verdict line names, which holds the bytes in hex.
    let files = member(request, "artefacts");
    let mut artefacts = Vec::new();
    for line in &verdict.modules {
        let (module, hash) = line.split_once(' ')?;
        let file = text(files?, &format!("{hash}.artefact")).unwrap_or_default();
        artefacts.push(NamedArtefact {
            module: Name::parse(module).ok()?,
            named: Hash::of_hex(hash)?.0,
            bytes: bytes_of_hex(file.trim()).unwrap_or_default(),
        });
    }
    let principal = principal_of(member(request, "principal")?)?;
    let grants = bytes_of_hex(text(request, "grants")?)?;
    let ControlReply::Grants { position, grants } = ControlReply::from_bytes(&grants).ok()? else {
        return None;
    };
    let reads_grants = member(request, "reads_grants") == Some(&Json::Bool(true));
    let now_ms = whole(member(request, "now_ms")?)?;
    let mut actors = BTreeMap::new();
    if let Some(Json::Object(given)) = member(request, "actors") {
        for (actor, bytes) in given {
            let Json::Text(bytes) = bytes else {
                return None;
            };
            let snapshot = ActorSnapshot::from_bytes(&bytes_of_hex(bytes)?).ok()?;
            let held = Held {
                records: snapshot.records(),
                position: snapshot.position(),
            };
            actors.insert(actor.clone(), held);
        }
    }
    Some(Read {
        app,
        artefacts,
        principal,
        grants: AdoptedGrants { position, grants },
        reads_grants,
        now_ms,
        actors,
        bundle,
    })
}

/// A principal in temper-ir's JSON form of one, as the route resolved its caller.
fn principal_of(json: &Json) -> Option<Principal> {
    let id = OpaqueId::new(text(json, "id")?.to_owned());
    match text(json, "kind")? {
        "person" => Some(Principal::verified(CallerKind::Person, id, None)),
        "agent_for_person" => {
            let person = OpaqueId::new(text(json, "acting_for")?.to_owned());
            let kind = match text(json, "agent_kind") {
                Some(kind) => Some(Name::parse(kind).ok()?),
                None => None,
            };
            Some(Principal::verified_agent(id, person, kind))
        }
        _ => None,
    }
}

/// The person a caller is or acts for.
fn person_of(caller: &Principal) -> Option<&OpaqueId> {
    match caller.kind() {
        CallerKind::Person => Some(caller.id()),
        CallerKind::AgentForPerson => caller.acting_for(),
        CallerKind::App | CallerKind::Platform | CallerKind::Anonymous | CallerKind::Hook => None,
    }
}

/// Who an asked move runs as.
enum Runs {
    /// The caller, or its own agent.
    Own(Principal),
    /// Another person, or their agent: allowed only to a caller who may read the app's grants and every record the
    /// run reads.
    Other(Principal),
}

impl Runs {
    fn principal(&self) -> &Principal {
        match self {
            Self::Own(principal) | Self::Other(principal) => principal,
        }
    }
}

/// Who a move's `as` names, by the ids the app's grants name people and agents by; none when it names nothing this
/// caller may run as.
fn runs_as(caller: &Principal, said_as: Option<&Json>) -> Result<Option<Runs>, String> {
    let Some(said_as) = said_as else {
        return Ok(Some(Runs::Own(caller.clone())));
    };
    let Json::Object(fields) = said_as else {
        return Err("as is an object".to_owned());
    };
    if let Some((unknown, _)) = fields
        .iter()
        .find(|(name, _)| !["person", "client_id", "agent_kind"].contains(&name.as_str()))
    {
        return Err(format!("as holds no field {unknown}"));
    }
    let person = text(said_as, "person").map(|person| OpaqueId::new(person.to_owned()));
    let client = text(said_as, "client_id").map(|client| OpaqueId::new(client.to_owned()));
    let kind = match text(said_as, "agent_kind") {
        Some(kind) => Some(Name::parse(kind).map_err(|_| format!("{kind} is no agent kind"))?),
        None => None,
    };
    let own = person_of(caller);
    let Some(person) = person.or_else(|| own.cloned()) else {
        return Ok(None);
    };
    let is_own_person = own == Some(&person);
    let runs = match client {
        None => Principal::verified(CallerKind::Person, person, None),
        Some(client) => Principal::verified_agent(client, person, kind),
    };
    // A person runs as itself and its own agents; an agent caller runs only as itself.
    let own_run = is_own_person
        && match caller.kind() {
            CallerKind::Person => true,
            CallerKind::AgentForPerson => runs == *caller,
            CallerKind::App | CallerKind::Platform | CallerKind::Anonymous | CallerKind::Hook => false,
        };
    Ok(Some(if own_run { Runs::Own(runs) } else { Runs::Other(runs) }))
}

/// One asked move as the caller wrote it.
struct Asked {
    set: Name,
    id: OpaqueId,
    action: Name,
    input: Json,
    at_ms: Json,
    runs: Runs,
}

/// A stated reply, as the request writes one.
fn reply_of(json: &Json) -> Option<DoorReply> {
    let status = |of: &Json| {
        member(of, "status")
            .and_then(whole)
            .and_then(|status| u16::try_from(status).ok())
    };
    match json {
        Json::Text(word) if word == "refused" => Some(DoorReply::Refused),
        Json::Text(word) if word == "unknown" => Some(DoorReply::Unknown),
        Json::Object(_) => {
            if let Some(answered) = member(json, "answered") {
                let Some(Json::Text(body)) = member(answered, "body") else {
                    return None;
                };
                Some(DoorReply::Answered {
                    status: status(answered)?,
                    body: body.clone(),
                })
            } else if let Some(too_large) = member(json, "too_large") {
                Some(DoorReply::TooLarge {
                    status: status(too_large)?,
                    bytes: member(too_large, "bytes").and_then(whole)?,
                })
            } else {
                Some(DoorReply::Failed {
                    status: status(member(json, "failed")?)?,
                })
            }
        }
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
    }
}

/// The caller's body, read against the bundle: its moves, seeds, steps, clock and replies, or the 400 it is told.
struct Body {
    moves: Vec<Asked>,
    seeds: Vec<u64>,
    steps: Option<u64>,
    run_for_ms: u64,
    replies: BTreeMap<Name, Vec<DoorReply>>,
}

fn body_of(asked: &Json, app: &App, caller: &Principal) -> Result<Body, Said> {
    let Json::Object(fields) = asked else {
        return Err(bad("the body is a JSON object", None));
    };
    if let Some((unknown, _)) = fields.iter().find(|(name, _)| !ASKED_FIELDS.contains(&name.as_str())) {
        return Err(bad(&format!("the body holds no field {unknown}"), None));
    }
    let count_of = |key: &str| match member(asked, key) {
        None => Ok(None),
        Some(json) => whole(json)
            .map(Some)
            .ok_or_else(|| bad(&format!("{key} is a whole number of 0 or more"), None)),
    };
    let run_for_ms = count_of("run_for_ms")?.unwrap_or(0);
    let steps = count_of("steps")?;
    if steps == Some(0) {
        return Err(bad("steps is 1 or more", None));
    }
    let seeds = match (member(asked, "seeds"), count_of("seed_start")?, count_of("count")?) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
            return Err(bad(
                "seeds and seed_start with count are each a way to name seeds: one only",
                None,
            ));
        }
        (Some(Json::Array(seeds)), None, None) => {
            let mut named = Vec::new();
            for seed in seeds {
                let seed = whole(seed).ok_or_else(|| bad("each seed is a whole number of 0 or more", None))?;
                if named.contains(&seed) {
                    return Err(bad("each seed is named once", None));
                }
                named.push(seed);
            }
            if named.is_empty() {
                return Err(bad("seeds names at least one", None));
            }
            named
        }
        (Some(_), None, None) => return Err(bad("seeds is a list", None)),
        (None, Some(start), Some(count)) if count > 0 => (0..count).map(|at| start.saturating_add(at)).collect(),
        (None, Some(_), Some(_)) => return Err(bad("count is 1 or more", None)),
        (None, Some(_), None) | (None, None, Some(_)) => {
            return Err(bad("seed_start and count come together", None));
        }
        (None, None, None) => vec![0],
    };
    if let Some(bundle) = member(asked, "bundle")
        && !matches!(bundle, Json::Text(_))
    {
        return Err(bad("bundle is a bundle's hash", None));
    }
    let mut replies = BTreeMap::new();
    match member(asked, "replies") {
        None => {}
        Some(Json::Object(each)) => {
            for (destination, said) in each {
                let name =
                    Name::parse(destination).map_err(|_| bad(&format!("{destination} names no destination"), None))?;
                let Json::Array(said) = said else {
                    return Err(bad(&format!("the replies of {destination} are a list"), None));
                };
                let said = said
                    .iter()
                    .map(reply_of)
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| bad(&format!("a reply of {destination} is no reply"), None))?;
                replies.insert(name, said);
            }
        }
        Some(_) => return Err(bad("replies is an object", None)),
    }
    let Some(Json::Array(listed)) = member(asked, "moves") else {
        return Err(bad("moves is a list", None));
    };
    if listed.is_empty() {
        return Err(bad("moves names at least one", None));
    }
    let mut moves = Vec::new();
    for (at, one) in listed.iter().enumerate() {
        moves.push(move_of_body(one, app, caller).map_err(|why| bad(&why, Some(at)))?);
    }
    Ok(Body {
        moves,
        seeds,
        steps,
        run_for_ms,
        replies,
    })
}

fn move_of_body(one: &Json, app: &App, caller: &Principal) -> Result<Asked, String> {
    let Json::Object(fields) = one else {
        return Err("a move is an object".to_owned());
    };
    if let Some((unknown, _)) = fields.iter().find(|(name, _)| !MOVE_FIELDS.contains(&name.as_str())) {
        return Err(format!("a move holds no field {unknown}"));
    }
    let named = text(one, "record").ok_or("a move names its record")?;
    let refused = || format!("{named} names no record as <Type>('<id>')");
    let (set, rest) = named.split_once("('").ok_or_else(refused)?;
    let id = rest.strip_suffix("')").ok_or_else(refused)?;
    let set = Name::parse(set).map_err(|_| refused())?;
    if app.record(&set).is_none() {
        return Err(format!("the bundle declares no record {}", set.as_str()));
    }
    let action = text(one, "action").ok_or("a move names its action")?;
    let action = Name::parse(action).map_err(|_| format!("{action} names no action"))?;
    if app.action(&set, &action).is_none() {
        return Err(format!(
            "the bundle declares no action {} of {}",
            action.as_str(),
            set.as_str()
        ));
    }
    let input = member(one, "input").cloned().unwrap_or(Json::Object(Vec::new()));
    if !matches!(input, Json::Object(_)) {
        return Err("a move's input is an object".to_owned());
    }
    // Each draw is checked before any run, so a bad one is told once, here.
    let mut tried = Draws::of(0);
    tried.fill(&input)?;
    let at_ms = member(one, "at_ms").cloned().unwrap_or(number(0));
    tried.fill(&at_ms)?;
    let runs = runs_as(caller, member(one, "as"))?.ok_or("as names no one this caller may run as")?;
    Ok(Asked {
        set,
        id: OpaqueId::new(id.to_owned()),
        action,
        input,
        at_ms,
        runs,
    })
}

fn answered(request: &[u8]) -> Said {
    let Some(request) = parse(request) else {
        return unavailable();
    };
    let Some(read) = read_request(&request) else {
        return unavailable();
    };
    let asked = member(&request, "asked").cloned().unwrap_or(Json::Null);
    let body = match body_of(&asked, &read.app, &read.principal) {
        Ok(body) => body,
        Err(said) => return said,
    };
    // Another person's moves are simulated only for a caller who may read the app's grants. The route refuses a move
    // whose `as.person` is not the caller before it reads a snapshot; this also holds an agent caller to itself, which
    // the route's gate does not see.
    if let Some(at) = body
        .moves
        .iter()
        .position(|one| matches!(one.runs, Runs::Other(_)))
        .filter(|_| !read.reads_grants)
    {
        return refusal(Status::NotAllowed, "not_your_move", vec![("move", place(at))]);
    }
    let Count(budget) = STEPS_ONE_SIMULATION_RUNS.value();
    let runs = u64::try_from(body.seeds.len()).unwrap_or(u64::MAX);
    let per_run = match body.steps {
        Some(steps) => Some(steps).filter(|steps| steps.saturating_mul(runs) <= budget),
        None => budget.checked_div(runs).filter(|steps| *steps > 0),
    };
    let Some(per_run) = per_run else {
        return refusal(
            Status::BodyTooLong,
            "too_much",
            vec![("what", said("steps")), ("most", number(budget))],
        );
    };
    // The actors the moves name are read before any run; the rest as the runs reach them.
    let mut needs: Vec<String> = body
        .moves
        .iter()
        .map(|one| actor_at_the_door(&read.app, &one.set, &one.id))
        .filter(|actor| !read.actors.contains_key(actor))
        .collect();
    needs.sort();
    needs.dedup();
    if !needs.is_empty() {
        return Said::Needs(needs);
    }
    simulated(&read, &asked, &body, per_run)
}

/// Each run of the request, and the answer made of them.
fn simulated(read: &Read, asked: &Json, body: &Body, per_run: u64) -> Said {
    let host;
    let modules = if read.app.module_contracts.is_empty() {
        None
    } else {
        host = match ModuleHost::new() {
            Ok(host) => host,
            Err(_) => return unavailable(),
        };
        match AppModules::load(&host, &read.app, &read.artefacts) {
            Ok(modules) => Some(modules),
            Err(_) => return unavailable(),
        }
    };
    let table = TransitionTable::new(read.app.clone());
    let shared = Shared {
        app: &read.app,
        table: &table,
        modules: modules.as_ref(),
        grants: &read.grants,
        actors: &read.actors,
        now_ms: read.now_ms,
        replies: &body.replies,
    };
    let mut door = Some(UnderPolicy::of(
        Box::new(CedarDoor::new(&read.app, POLICY_WORK.value())),
        Authority::default(),
    ));
    let mut runs = Vec::new();
    let mut needs = Vec::new();
    let mut as_of = BTreeMap::new();
    for seed in &body.seeds {
        let Some(this_door) = door.take() else {
            return unavailable();
        };
        let mut world = World::new(&shared, this_door, per_run);
        let ran = match one_run(&mut world, body, *seed) {
            Ok(ran) => ran,
            Err(said) => return said,
        };
        needs.extend(world.unreached.iter().cloned());
        let other = body.moves.iter().position(|one| matches!(one.runs, Runs::Other(_)));
        if let Some(at) = other
            && world.unreached.is_empty()
            && !world.reads_all_it_read(&read.principal)
        {
            return refusal(Status::NotAllowed, "not_your_move", vec![("move", place(at))]);
        }
        for (root, position) in world.positions() {
            as_of.insert(root, position.map_or(Json::Null, number));
        }
        runs.push((*seed, ran, world_answer(&mut world, &read.principal)));
        door = world.into_door();
    }
    if !needs.is_empty() {
        needs.sort();
        needs.dedup();
        return Said::Needs(needs);
    }
    let as_of = Json::Object(as_of.into_iter().collect());
    let mut answered_runs = Vec::new();
    for (seed, inputs, (outcomes, records, pending)) in &runs {
        let traced = texts(vec![
            ("bundle", said(&read.bundle)),
            ("as_of", as_of.clone()),
            ("request", asked.clone()),
            ("seed", number(*seed)),
            ("inputs", Json::Array(inputs.clone())),
            ("outcomes", Json::Array(outcomes.clone())),
        ]);
        let Some(traced) = written(&traced, DepthLeft::of(RECURSION)) else {
            return refusal(Status::BodyTooLong, "too_much", vec![("what", said("answer"))]);
        };
        answered_runs.push(texts(vec![
            ("seed", number(*seed)),
            ("outcomes", Json::Array(outcomes.clone())),
            ("records", Json::Array(records.clone())),
            ("pending", Json::Array(pending.clone())),
            ("trace_hash", said(&hex_of(&sha256(traced.as_bytes()).0))),
        ]));
    }
    let summary = summary(body.moves.len(), &answered_runs);
    Said::Answer(
        Status::Done,
        texts(vec![
            ("code", said("forecast")),
            ("bundle", said(&read.bundle)),
            ("as_of", as_of),
            ("draws", said(GENERATOR)),
            ("runs", Json::Array(answered_runs)),
            ("summary", summary),
        ]),
    )
}

/// One run's moves, drawn from its seed in the order the request names them and then made in the order of their times:
/// the inputs it drew, or the 400 a drawn value is told.
fn one_run(world: &mut World<'_>, body: &Body, seed: u64) -> Result<Vec<Json>, Said> {
    let mut draws = Draws::of(seed);
    let mut drawn = Vec::new();
    for (at, one) in body.moves.iter().enumerate() {
        let at_ms = draws.fill(&one.at_ms).map_err(|why| bad(&why, Some(at)))?;
        let at_ms = whole(&at_ms).ok_or_else(|| bad("at_ms is a whole number of 0 or more", Some(at)))?;
        let input = draws.fill(&one.input).map_err(|why| bad(&why, Some(at)))?;
        // The body as a route reads it, which the action's schema then reads (`move_of`).
        let Json::Object(fields) = &input else {
            return Err(bad("a move's input is an object", Some(at)));
        };
        let mut values = Vec::new();
        for (key, value) in fields {
            let value =
                as_value(value.clone()).ok_or_else(|| bad(&format!("the input {key} is no value"), Some(at)))?;
            values.push((key.clone(), value));
        }
        let request = request_of(&one.set, &one.action, &one.id, values, one.runs.principal());
        drawn.push((at_ms, at, request, input));
    }
    let inputs = drawn.iter().map(|(_, _, _, input)| input.clone()).collect();
    drawn.sort_by_key(|(at_ms, at, _, _)| (*at_ms, *at));
    let mut last_ms = 0;
    for (at_ms, at, request, input) in drawn {
        world.ask(at_ms, request, (input, at)).map_err(|_| unavailable())?;
        last_ms = last_ms.max(at_ms);
    }
    world
        .finish(last_ms.saturating_add(body.run_for_ms))
        .map_err(|_| unavailable())?;
    Ok(inputs)
}

/// A run's outcomes, records and what was left, as the read door lets its caller see them at the run's end.
fn world_answer(world: &mut World<'_>, caller: &Principal) -> (Vec<Json>, Vec<Json>, Vec<Json>) {
    let mut readable: BTreeMap<(Name, OpaqueId), Option<Json>> = BTreeMap::new();
    let mut sees = |world: &mut World<'_>, record: &(Name, OpaqueId)| -> Option<Json> {
        if let Some(seen) = readable.get(record) {
            return seen.clone();
        }
        let seen = world.read_by(caller, (&record.0, &record.1));
        readable.insert(record.clone(), seen.clone());
        seen
    };
    let lines: Vec<(Json, bool, (Name, OpaqueId))> = world
        .outcomes
        .iter()
        .map(|one| (one.line.clone(), one.asked.is_some(), one.record.clone()))
        .collect();
    let mut outcomes = Vec::new();
    for (line, asked, record) in lines {
        if asked || sees(world, &record).is_some() {
            outcomes.push(line);
        }
    }
    let mut touched: Vec<(Name, OpaqueId)> = world.touched.iter().cloned().collect();
    touched.sort_by_key(|(set, id)| record_name(set, id));
    let mut records = Vec::new();
    for record in touched {
        if let Some(fields) = sees(world, &record) {
            records.push(texts(vec![
                ("record", said(&record_name(&record.0, &record.1))),
                ("fields", fields),
            ]));
        }
    }
    let mut pending = Vec::new();
    for left in world.pending() {
        let shown = match &left.record {
            Some(record) => sees(world, record).is_some(),
            None => true,
        };
        if shown {
            pending.push(left.line);
        }
    }
    (outcomes, records, pending)
}

/// What the runs came to together, from the runs alone: how each asked move ended, and each record's distinct ends.
fn summary(moves: usize, runs: &[Json]) -> Json {
    let mut ended: Vec<(u64, BTreeMap<String, u64>)> = vec![(0, BTreeMap::new()); moves];
    let mut ends: Vec<(String, Vec<(Json, u64)>)> = Vec::new();
    for run in runs {
        if let Some(Json::Array(outcomes)) = member(run, "outcomes") {
            for outcome in outcomes {
                if member(outcome, "asked") != Some(&Json::Bool(true)) {
                    continue;
                }
                let place = member(outcome, "move")
                    .and_then(whole)
                    .and_then(|at| usize::try_from(at).ok());
                let Some((applied, refused)) = place.and_then(|place| ended.get_mut(place)) else {
                    continue;
                };
                if member(outcome, "applied") == Some(&Json::Bool(true)) {
                    *applied = applied.saturating_add(1);
                } else if let Some(Json::Text(code)) = member(outcome, "refused").and_then(|said| member(said, "code"))
                {
                    let count = refused.entry(code.clone()).or_insert(0);
                    *count = count.saturating_add(1);
                }
            }
        }
        if let Some(Json::Array(records)) = member(run, "records") {
            for record in records {
                let (Some(Json::Text(name)), Some(fields)) = (member(record, "record"), member(record, "fields"))
                else {
                    continue;
                };
                let at = match ends.iter().position(|(held, _)| held == name) {
                    Some(at) => at,
                    None => {
                        ends.push((name.clone(), Vec::new()));
                        ends.len().saturating_sub(1)
                    }
                };
                let Some((_, distinct)) = ends.get_mut(at) else {
                    continue;
                };
                match distinct.iter_mut().find(|(held, _)| held == fields) {
                    Some((_, count)) => *count = count.saturating_add(1),
                    None => distinct.push((fields.clone(), 1)),
                }
            }
        }
    }
    let moves = ended
        .into_iter()
        .enumerate()
        .map(|(at, (applied, refused))| {
            texts(vec![
                ("asked", place(at)),
                ("applied", number(applied)),
                (
                    "refused",
                    Json::Object(refused.into_iter().map(|(code, count)| (code, number(count))).collect()),
                ),
            ])
        })
        .collect();
    let records = ends
        .into_iter()
        .map(|(name, distinct)| {
            let distinct = distinct
                .into_iter()
                .map(|(fields, count)| texts(vec![("fields", fields), ("runs", number(count))]))
                .collect();
            texts(vec![("record", said(&name)), ("ends", Json::Array(distinct))])
        })
        .collect();
    texts(vec![
        ("runs", number(u64::try_from(runs.len()).unwrap_or(u64::MAX))),
        ("moves", Json::Array(moves)),
        ("records", Json::Array(records)),
    ])
}
