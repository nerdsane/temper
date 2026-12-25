//! What a simulation decides (S-READ-10, docs/design/sim-anywhere.md sections 7 and 8): from a request's bytes, which the
//! route builds from what the node read itself (the bundle, the grants and each actor the run reaches, whole, at its
//! position) and the caller's moves, the answer's bytes. The node's shell runs it in a process of its own
//! (`temper-sim-app simulate`), and the simulator's front runs it on its one thread.
//!
//! It is pure: no I/O, no clock and no randomness but the seeds the request names. Each run decides its moves as a node
//! does ([`world`]), and what it answers is what the read authorizer mints for the route's caller over the run's end: a record
//! or a field the caller may not read never appears, nor a follow-on on such a record. A run that reaches an actor the
//! request did not carry answers which, and the route asks again with them.

mod draws;
pub mod steady;
pub mod world;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use temper_api::json::{parse, written};
use temper_api::refusal::Status;
use temper_api::{Runs, runs_as, subject_named};
use temper_ir::encoding::read_stored;
use temper_ir::errors::NotSimulable;
use temper_ir::hash::{Hash, bytes_of_hex, hex_of, sha256};
use temper_ir::json::{Json, bytes_of_base64};
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::{Count, DepthLeft, POLICY_WORK, RECURSION, STEPS_ONE_SIMULATION_RUNS};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::serving_verdict;
use temper_kernel::claims::actor_name_of;
use temper_kernel::control::ControlReply;
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::module_call::EgressReply;
use temper_kernel::policy::Authority;
use temper_kernel::read::UnderPolicy;
use temper_kernel::snapshot::ActorSnapshot;
use temper_load::loader::load_verified_source;
use temper_policy::CedarAuthorizer;
use temper_step::one_move::TransitionTable;
use temper_wasm::{AppModules, LoadRefused, ModuleHost, NamedArtefact};

use crate::draws::{Draws, GENERATOR};
use crate::world::{
    Actors, Event, Grants, Held, Shared, Stated, World, heard, input_values, label, member, number, record_name,
    record_named, request_of, said, text, texts,
};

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
    Needs(BTreeSet<String>),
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
    now_ms: u64,
    actors: BTreeMap<String, Held>,
    bundle: String,
    /// The id each person the moves name by subject goes by, as the route found it, and the issuer it found them under.
    subjects: BTreeMap<String, OpaqueId>,
    issuer: Option<String>,
}

/// The route's request, read; none when it is not as the route writes it.
fn read_request(request: &Json) -> Option<Read> {
    let bundle = text(request, "bundle")?.to_owned();
    let verdict = VerdictRecord::read(text(request, "verdict")?)?;
    let verdict = serving_verdict(&bundle, &THIS_RELEASE, vec![verdict])?;
    let app = match member(request, "source") {
        Some(Json::Text(source)) => load_verified_source(&bundle, source.as_bytes()).ok()?,
        Some(_) => return None,
        None => read_stored(verdict.stored.as_ref()?, DepthLeft::of(RECURSION)).ok()?,
    };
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
    let mut subjects = BTreeMap::new();
    match member(request, "subjects") {
        Some(Json::Object(given)) => {
            for (subject, id) in given {
                let Json::Text(id) = id else {
                    return None;
                };
                subjects.insert(subject.clone(), OpaqueId::new(id.clone()));
            }
        }
        Some(_) => return None,
        None => {}
    }
    let issuer = match member(request, "issuer") {
        Some(Json::Text(issuer)) => Some(issuer.clone()),
        Some(Json::Null) | None => None,
        Some(_) => return None,
    };
    Some(Read {
        app,
        artefacts,
        principal,
        grants: AdoptedGrants { position, grants },
        now_ms,
        actors,
        bundle,
        subjects,
        issuer,
    })
}

/// A principal in temper-ir's JSON form of one, as the route resolved its caller.
fn principal_of(json: &Json) -> Option<Principal> {
    let id = OpaqueId::new(text(json, "id")?.to_owned());
    match text(json, "kind")? {
        "person" => Some(Principal::verified(CallerKind::Person, id, None)),
        "agent_for_person" => {
            let person = OpaqueId::new(text(json, "acting_for")?.to_owned());
            let kind = text(json, "agent_kind").map(Name::parse).transpose().ok()?;
            Some(Principal::verified_agent(id, person, kind))
        }
        _ => None,
    }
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

/// A stated reply, as the request writes one, and as the app runner's journal holds an oracle's.
pub fn reply_of(json: &Json) -> Option<EgressReply> {
    let status = |of: &Json| {
        member(of, "status")
            .and_then(whole)
            .and_then(|status| u16::try_from(status).ok())
    };
    match json {
        Json::Text(word) if word == "refused" => Some(EgressReply::Refused),
        Json::Text(word) if word == "unknown" => Some(EgressReply::Unknown),
        Json::Text(word) if word == "key_without_middleware" => Some(EgressReply::KeyWithoutMiddleware),
        Json::Object(_) => {
            if let Some(answered) = member(json, "answered") {
                // The body as the text it is, the form apps wrote before authorizer-pieces and still write, or as bytes in
                // base64: one of the two, never both.
                let body = match (member(answered, "body"), member(answered, "body_base64")) {
                    (Some(Json::Text(text)), None) => text.as_bytes().to_vec(),
                    (None, Some(Json::Text(bytes))) => bytes_of_base64(bytes)?,
                    _ => return None,
                };
                let headers = match member(answered, "headers") {
                    Some(Json::Array(pairs)) => pairs.as_slice(),
                    Some(_) | None => &[],
                };
                let headers = headers
                    .iter()
                    .map(|pair| {
                        let Json::Array(pair) = pair else {
                            return None;
                        };
                        let [Json::Text(name), Json::Text(value)] = pair.as_slice() else {
                            return None;
                        };
                        Some((name.clone(), value.clone()))
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(EgressReply::Answered {
                    status: status(answered)?,
                    headers,
                    body,
                })
            } else if let Some(too_large) = member(json, "too_large") {
                Some(EgressReply::TooLarge {
                    status: status(too_large)?,
                    bytes: member(too_large, "bytes").and_then(whole)?,
                })
            } else {
                Some(EgressReply::Failed {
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
    replies: BTreeMap<Name, VecDeque<EgressReply>>,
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
                    .collect::<Option<VecDeque<_>>>()
                    .ok_or_else(|| {
                        let form =
                            "an answered reply holds a status and its body as text in body or as base64 in body_base64";
                        bad(&format!("a reply of {destination} is no reply: {form}"), None)
                    })?;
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
        moves.push(move_of_body(one, app, caller).map_err(|why| bad(&why.0, Some(at)))?);
    }
    Ok(Body {
        moves,
        seeds,
        steps,
        run_for_ms,
        replies,
    })
}

fn move_of_body(one: &Json, app: &App, caller: &Principal) -> Result<Asked, NotSimulable> {
    let Json::Object(fields) = one else {
        return Err("a move is an object".into());
    };
    if let Some((unknown, _)) = fields.iter().find(|(name, _)| !MOVE_FIELDS.contains(&name.as_str())) {
        return Err(format!("a move holds no field {unknown}").into());
    }
    let (set, id) = record_named(text(one, "record").ok_or("a move names its record")?)?;
    if app.record(&set).is_none() {
        return Err(format!("the bundle declares no record {}", set.as_str()).into());
    }
    let action = text(one, "action").ok_or("a move names its action")?;
    let action = Name::parse(action).map_err(|_| format!("{action} names no action"))?;
    if app.action(&set, &action).is_none() {
        return Err(format!("the bundle declares no action {} of {}", action.as_str(), set.as_str()).into());
    }
    let input = member(one, "input").cloned().unwrap_or(Json::Object(Vec::new()));
    if !matches!(input, Json::Object(_)) {
        return Err("a move's input is an object".into());
    }
    // Each draw is checked before any run, so a bad one is told once, here.
    let mut tried = Draws::of(0);
    tried.fill(&input, DepthLeft::of(RECURSION))?;
    let at_ms = member(one, "at_ms").cloned().unwrap_or(number(0));
    tried.fill(&at_ms, DepthLeft::of(RECURSION))?;
    let runs = runs_as(caller, member(one, "as"))?.ok_or("as names no one this caller may run as")?;
    Ok(Asked {
        set,
        id,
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
    let needs: BTreeSet<String> = body
        .moves
        .iter()
        .map(|one| actor_name_of(&read.app, &one.set, &one.id))
        .filter(|actor| !read.actors.contains_key(actor))
        .collect();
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
        // A module that can't load leaves the run nothing to run its calls on, so the answer says which, and why, as
        // serving refuses such an app's actors (C-15).
        host = match ModuleHost::new() {
            Ok(host) => host,
            Err(_) => {
                return refusal(
                    Status::Unavailable,
                    "modules_not_loaded",
                    vec![("why", said("no module engine"))],
                );
            }
        };
        match AppModules::load(&host, &read.app, &read.artefacts) {
            Ok(modules) => Some(modules),
            Err(refused) => {
                // A word for why, never the engine's own text, which speaks of this host.
                let why = match refused.why {
                    LoadRefused::NotWhatWasNamed => "not what the verdict named",
                    LoadRefused::WrongEngine(_) => "another engine's",
                    LoadRefused::Import(_) => "an import no module may make",
                    LoadRefused::NotLinked(_) => "an import this host does not link",
                    LoadRefused::Engine(_) => "no module engine",
                };
                let module = ("module", said(refused.module.as_str()));
                return refusal(
                    Status::Unavailable,
                    "modules_not_loaded",
                    vec![module, ("why", said(why))],
                );
            }
        }
    };
    let table = TransitionTable::new(read.app.clone());
    let shared = Shared {
        app: &read.app,
        table: &table,
        modules: modules.as_ref(),
        grants: Grants::Adopted(&read.grants),
        actors: Actors::Read(&read.actors),
        now_ms: read.now_ms,
    };
    let mut authorizer = Some(UnderPolicy::of(
        Box::new(CedarAuthorizer::new(&read.app, POLICY_WORK.value())),
        Authority::default(),
    ));
    let mut runs = Vec::new();
    let mut needs = BTreeSet::new();
    let mut as_of = BTreeMap::new();
    for seed in &body.seeds {
        let Some(this_policy) = authorizer.take() else {
            return unavailable();
        };
        let mut world = World::new(&shared, this_policy, per_run, Stated(body.replies.clone()));
        let ran = match one_run(&mut world, read, body, *seed) {
            Ok(ran) => ran,
            Err(said) => return said,
        };
        needs.extend(world.unreached.iter().cloned());
        for (root, position) in world.read.values() {
            as_of.insert(root.clone(), position.map_or(Json::Null, number));
        }
        runs.push((*seed, ran, world_answer(&mut world, &read.principal, read.now_ms)));
        authorizer = world.into_policy();
    }
    if !needs.is_empty() {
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
    let Some(summary) = summary(body.moves.len(), &answered_runs) else {
        return refusal(Status::BodyTooLong, "too_much", vec![("what", said("summary"))]);
    };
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
/// the inputs it drew, or the 400 a drawn value is told. Each move is decided on its input with each person it names by
/// subject put as the id the route found them by (`turned`), and its outcome shows the input as drawn.
fn one_run(world: &mut World<'_, Stated>, read: &Read, body: &Body, seed: u64) -> Result<Vec<Json>, Said> {
    let mut draws = Draws::of(seed);
    let mut drawn = Vec::new();
    for (at, one) in body.moves.iter().enumerate() {
        let at_ms = draws
            .fill(&one.at_ms, DepthLeft::of(RECURSION))
            .map_err(|why| bad(&why.0, Some(at)))?;
        let at_ms = whole(&at_ms).ok_or_else(|| bad("at_ms is a whole number of 0 or more", Some(at)))?;
        let input = draws
            .fill(&one.input, DepthLeft::of(RECURSION))
            .map_err(|why| bad(&why.0, Some(at)))?;
        // The body as a route reads it, which the action's schema then reads (`move_of`).
        let Json::Object(fields) = &input else {
            return Err(bad("a move's input is an object", Some(at)));
        };
        let values = input_values(fields).map_err(|why| bad(&why.0, Some(at)))?;
        // A move the route refuses is never asked, so its request holds no input.
        let (values, refused) = match turned(read, one, values) {
            Ok(values) => (values, None),
            Err(code) => (Vec::new(), Some(code)),
        };
        let request = request_of(&one.set, &one.action, &one.id, values, one.runs.principal());
        drawn.push((at_ms, at, request, input, refused));
    }
    let inputs = drawn.iter().map(|(_, _, _, input, _)| input.clone()).collect();
    drawn.sort_by_key(|(at_ms, at, _, _, _)| (*at_ms, *at));
    let mut last_ms = 0;
    for (at_ms, at, request, input, refused) in drawn {
        match refused {
            Some(code) => world.refuse_intercepted(at_ms, &request, (input, at), code),
            None => world.ask(at_ms, request, (input, at)),
        }
        last_ms = last_ms.max(at_ms);
    }
    world.finish(last_ms.saturating_add(body.run_for_ms));
    Ok(inputs)
}

/// A move's input with each person it names by subject put as the id the route found them by, as the move route puts
/// them (`subject_named`, under the issuer the route found them under), or the code the route refuses the move by. A
/// subject the route did not find names no one (`subject_not_named`): only a draw or a literal held inside the subject's
/// own record gives one, and the route does not look inside a value for them (`temper_api::drawn::may_be`).
fn turned(read: &Read, one: &Asked, values: Vec<(String, Value)>) -> Result<Vec<(String, Value)>, &'static str> {
    let Some(declared) = read.app.action(&one.set, &one.action) else {
        return Ok(values);
    };
    values
        .into_iter()
        .map(
            |(key, value)| match subject_named(declared, &key, &value, read.issuer.as_deref())? {
                None => Ok((key, value)),
                Some(subject) => read
                    .subjects
                    .get(&subject)
                    .map(|id| (key, Value::User(id.clone())))
                    .ok_or("subject_not_named"),
            },
        )
        .collect()
}

/// A run's outcomes, records and what was left, as the read authorizer lets its caller see them at the run's end.
fn world_answer(world: &mut World<'_, Stated>, caller: &Principal, start_ms: u64) -> (Vec<Json>, Vec<Json>, Vec<Json>) {
    let mut readable: BTreeMap<(Name, OpaqueId), Option<Json>> = BTreeMap::new();
    let mut sees = |world: &mut World<'_, Stated>, record: &(Name, OpaqueId)| -> Option<Json> {
        if let Some(seen) = readable.get(record) {
            return seen.clone();
        }
        let seen = world.read_by(caller, (&record.0, &record.1));
        readable.insert(record.clone(), seen.clone());
        seen
    };
    let lines: Vec<(Json, bool, (Name, OpaqueId))> = world
        .events
        .iter()
        .filter_map(|event| forecast_line(event, start_ms))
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
        if left.record.as_ref().is_none_or(|record| sees(world, record).is_some()) {
            pending.push(left.line);
        }
    }
    (outcomes, records, pending)
}

/// A move as a forecast tells it, with whether it was asked and the record it moved; none for any other event.
fn forecast_line(event: &Event, start_ms: u64) -> Option<(Json, bool, (Name, OpaqueId))> {
    if let Event::Intercepted {
        now_ms,
        record,
        action,
        asked: (input, at),
        code,
    } = event
    {
        let status = number(u64::from(Status::Malformed.http_status()));
        let line = texts(vec![
            ("at_ms", number(now_ms.saturating_sub(start_ms))),
            ("cause", said(label(Cause::Request))),
            ("record", said(&record_name(&record.0, &record.1))),
            ("action", said(action.as_str())),
            ("asked", Json::Bool(true)),
            ("move", place(*at)),
            ("input", input.clone()),
            ("refused", texts(vec![("status", status), ("code", said(code))])),
        ]);
        return Some((line, true, record.clone()));
    }
    let Event::Moved {
        step,
        now_ms,
        cause,
        record,
        action,
        asked,
        ended,
    } = event
    else {
        return None;
    };
    let mut line = vec![
        ("step", number(*step)),
        ("at_ms", number(now_ms.saturating_sub(start_ms))),
        ("cause", said(label(*cause))),
        ("record", said(&record_name(&record.0, &record.1))),
        ("action", said(action.as_str())),
    ];
    if let Some((input, at)) = asked {
        line.push(("asked", Json::Bool(true)));
        line.push(("move", place(*at)));
        line.push(("input", input.clone()));
    }
    match ended {
        Ok(()) => line.push(("applied", Json::Bool(true))),
        Err(refused) => {
            let (status, body) = heard(refused);
            let code = member(&body, "code").cloned().unwrap_or(Json::Null);
            line.push(("refused", texts(vec![("status", number(status)), ("code", code)])));
        }
    }
    Some((texts(line), asked.is_some(), record.clone()))
}

/// What the runs came to together, from the runs alone: how each asked move ended, and each record's distinct ends; or
/// nothing when there is no room for a line per move.
fn summary(moves: usize, runs: &[Json]) -> Option<Json> {
    let mut ended: Vec<(u64, BTreeMap<String, u64>)> = Vec::new();
    ended.try_reserve_exact(moves).ok()?;
    ended.resize(moves, (0, BTreeMap::new()));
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
                if !ends.iter().any(|(held, _)| held == name) {
                    ends.push((name.clone(), Vec::new()));
                }
                let Some((_, distinct)) = ends.iter_mut().find(|(held, _)| held == name) else {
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
    Some(texts(vec![
        ("runs", number(u64::try_from(runs.len()).unwrap_or(u64::MAX))),
        ("moves", Json::Array(moves)),
        ("records", Json::Array(records)),
    ]))
}
