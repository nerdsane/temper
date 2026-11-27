//! `temper-sim-app run <request.json>`: one app's moves, run in memory on a virtual clock, as docs/app-sim/README.md says.
//!
//! Each move runs on temper-simulate's world, the one a node's simulation runs on (S-READ-10): what a node's actor machine
//! runs for it, and what a commit leaves run as the node runs it. Here every actor starts with no records, the grants are
//! the request's, and nothing leaves but a calling module's door call to a destination the request names an oracle: this
//! program makes that call itself, with the request's key and never a vault's, within the oracle's budget, and journals
//! its reply, so `replay` answers it from the journal and calls nothing. Any other door call is refused, as is an outside
//! call, and a grant and a message to another app are left pending, named. Minted ids are not made yet.
//!
//! `temper-sim-app simulate`: one simulation request on standard input, its answer on standard output (S-READ-10,
//! docs/design/sim-anywhere.md section 8). A node's shell runs it as a process apart from serving (C-15), on a snapshot
//! the node read itself, and what it answers is `temper_simulate::answer`'s.

use std::collections::{BTreeMap, VecDeque};
use std::future::{pending, ready};

use temper_api::json::{as_value, parse, written};
use temper_egress::authorities::Authorities;
use temper_egress::client::{Addresses, Bounds, Client, ClientError, OutsideConnections, Request, Target};
use temper_egress::door::Outcome;
use temper_egress::effects::DoorCall;
use temper_host::modules::artefacts_named;
use temper_io::listen::on_this_thread;
use temper_io::{ExitCode, arguments, files_in, read_bytes, read_text, say};
use temper_ir::built_from;
use temper_ir::encoding::read_stored;
use temper_ir::hash::{hex_of, sha256};
use temper_ir::json::{Json, fields_to_json};
use temper_ir::kinds::App;
use temper_ir::kinds::door::{Door, KeyPlace, Reach, Scheme};
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, POLICY_WORK, RECURSION, REPLY_THROUGH_THE_DOOR};
use temper_ir::values::{Name, OpaqueId};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::module_call::{DoorHeard, DoorReply, DoorRequest, ModuleEnded};
use temper_kernel::policy::{Authority, HeldGrant};
use temper_kernel::read::UnderPolicy;
use temper_policy::CedarDoor;
use temper_simulate::reply_of;
use temper_simulate::world::{
    Actors, DoorReplies, Event, Grants, Shared, World, heard, label, member, number, record_name, request_of, said,
    texts,
};
use temper_step::one_move::TransitionTable;
use temper_wasm::{AppModules, ModuleHost, NamedArtefact};

/// Why a run could not start or go on: a request or a verdict this can't read.
struct WillNotRun(String);

fn will_not(why: impl Into<String>) -> WillNotRun {
    WillNotRun(why.into())
}

// ---- reading the request ----

fn text<'a>(json: &'a Json, key: &str) -> Result<&'a str, WillNotRun> {
    match member(json, key) {
        Some(Json::Text(value)) => Ok(value),
        Some(_) | None => Err(will_not(format!("the request has no text {key}"))),
    }
}

fn whole(json: &Json, key: &str) -> Result<Option<u64>, WillNotRun> {
    match member(json, key) {
        Some(Json::Number(value)) => value
            .to_decimal()
            .parse()
            .map(Some)
            .map_err(|_| will_not(format!("{key} is no count of milliseconds"))),
        Some(_) => Err(will_not(format!("{key} is no number"))),
        None => Ok(None),
    }
}

fn list<'a>(json: &'a Json, key: &str) -> &'a [Json] {
    match member(json, key) {
        Some(Json::Array(values)) => values,
        Some(_) | None => &[],
    }
}

/// `<Type>('<id>')`, as a route names a record.
fn record_named(named: &str) -> Result<(Name, OpaqueId), WillNotRun> {
    let refused = || will_not(format!("{named} names no record as <Type>('<id>')"));
    let (set, rest) = named.split_once("('").ok_or_else(refused)?;
    let id = rest.strip_suffix("')").ok_or_else(refused)?;
    let set = Name::parse(set).map_err(|_| refused())?;
    Ok((set, OpaqueId::new(id.to_owned())))
}

/// A caller as a node's door makes one (caller.rs `found`): the person its issuer's subject is, and with a `client_id`
/// that program as an agent acting for them, of the `agent_kind` named. A node keys both by a digest of the issuer, which
/// this program holds no key for, so the subject and the client id stand for those ids here, in the grants too: the
/// same subject under an issuer of its own is another person, whom no grant names.
fn principal_of(principal: &Json) -> Result<Principal, WillNotRun> {
    let under = |name: &str| match member(principal, "issuer") {
        Some(Json::Text(issuer)) => OpaqueId::new(format!("{issuer}#{name}")),
        Some(_) | None => OpaqueId::new(name.to_string()),
    };
    let person = under(text(principal, "subject")?);
    let Some(Json::Text(client)) = member(principal, "client_id") else {
        return Ok(Principal::verified(CallerKind::Person, person, None));
    };
    let kind = match member(principal, "agent_kind") {
        Some(Json::Text(kind)) => Some(Name::parse(kind).map_err(|_| will_not(format!("{kind} is no agent kind")))?),
        Some(_) | None => None,
    };
    Ok(Principal::verified_agent(under(client), person, kind))
}

/// The app a verdict at `directory` lets this release load for `bundle`, and what admission compiled of its modules there,
/// as a node's program reads them (`found_app`).
fn app_of(bundle: &str, directory: &str) -> Result<(App, Vec<NamedArtefact>), WillNotRun> {
    let paths = files_in(directory).map_err(|failure| will_not(format!("the verdicts at {directory}: {failure:?}")))?;
    let mut files = Vec::new();
    for path in paths {
        let Ok(text) = read_text(&path) else {
            continue;
        };
        if let Some(record) = VerdictRecord::read(&text) {
            let named = record.key.file_name();
            if path.ends_with(&named) {
                files.push((named, text));
            }
        }
    }
    let verdict = serving_verdict(bundle, &THIS_RELEASE, verdicts_among(bundle, &files))
        .ok_or_else(|| will_not(format!("no verdict at {directory} lets this release load {bundle}")))?;
    let read_file = |file: &str| read_text(&format!("{directory}/{file}")).ok().map(String::into_bytes);
    let artefacts = artefacts_named(&verdict.modules, read_file)
        .map_err(|_| will_not("the verdict has a module line that names no module and hash"))?
        .into_iter()
        .map(|named| NamedArtefact {
            module: named.module,
            named: named.named.0,
            bytes: named.bytes,
        })
        .collect();
    let stored = verdict.stored.ok_or_else(|| will_not("the verdict stores no app"))?;
    // As every reader of a stored bundle reads it (temper-api's `loaded`), at any IR version this release reads.
    let app =
        read_stored(&stored, DepthLeft::of(RECURSION)).map_err(|why| will_not(format!("the stored app: {why:?}")))?;
    Ok((app, artefacts))
}

// ---- oracles ----

/// A destination the request names an oracle: this program calls it itself at `url`, with `key` where the app's key handle
/// for it places one, as many times as the request's `budget` says.
struct Oracle {
    url: String,
    calls_left: u64,
    key: Option<String>,
}

/// Where an oracle's replies come from: the oracles themselves, through this program's own client, or a journal's
/// answers, in their order, which a replay holds to.
enum Replies {
    Asked(Box<Client>),
    Journaled(VecDeque<Json>),
}

struct Oracles {
    named: BTreeMap<Name, Oracle>,
    replies: Replies,
    /// The app's doors, for where a key goes.
    doors: Vec<Door>,
    /// Why a replay can't go on: it asked for a reply its journal does not hold.
    lost: Option<String>,
}

impl DoorReplies for Oracles {
    /// The reply to one door call of a calling module's run. A destination no oracle names is refused, as the door refuses
    /// what it may not send.
    fn module_call(&mut self, _place: u32, request: &DoorRequest) -> DoorReply {
        let Some(oracle) = self.named.get_mut(&request.destination) else {
            return DoorReply::Refused;
        };
        match &mut self.replies {
            Replies::Journaled(answers) => {
                let next = answers.pop_front();
                let holds = next.as_ref().is_some_and(|line| {
                    member(line, "oracle") == Some(&said(request.destination.as_str()))
                        && member(line, "request_digest") == Some(&said(&hex_of(&request.digest())))
                });
                match next.as_ref().and_then(|line| member(line, "reply")).and_then(reply_of) {
                    Some(reply) if holds => reply,
                    Some(_) | None => {
                        let destination = request.destination.as_str();
                        self.lost.get_or_insert_with(|| {
                            format!("the replay asked the oracle {destination} for a reply its journal does not hold, and calls none")
                        });
                        DoorReply::Refused
                    }
                }
            }
            Replies::Asked(_) if oracle.calls_left == 0 => DoorReply::Refused,
            Replies::Asked(client) => {
                oracle.calls_left = oracle.calls_left.saturating_sub(1);
                sent(client, oracle, &self.doors, request)
            }
        }
    }

    fn outside_call(&mut self, _destination: &Name) -> DoorReply {
        DoorReply::Refused
    }
}

fn reply_json(reply: &DoorReply) -> Json {
    match reply {
        DoorReply::Answered { status, body } => texts(vec![(
            "answered",
            texts(vec![("status", number(u64::from(*status))), ("body", said(body))]),
        )]),
        DoorReply::Failed { status } => texts(vec![("failed", texts(vec![("status", number(u64::from(*status)))]))]),
        DoorReply::Refused => said("refused"),
        DoorReply::Unknown => said("unknown"),
        DoorReply::TooLarge { status, bytes } => texts(vec![(
            "too_large",
            texts(vec![("status", number(u64::from(*status))), ("bytes", number(*bytes))]),
        )]),
    }
}

/// Where the app declares a destination, as a URL below its path prefix: an oracle's default.
fn declared_url(doors: &[Door], destination: &Name) -> Option<String> {
    doors.iter().find_map(|door| match door {
        Door::Destination(declared) if declared.name == *destination => match &declared.reach {
            Reach::Endpoint(at) => {
                let scheme = match at.scheme {
                    Scheme::Http => "http",
                    Scheme::Https => "https",
                };
                Some(format!(
                    "{scheme}://{}:{}{}",
                    at.host.as_str(),
                    at.port,
                    at.path_prefix.as_str()
                ))
            }
            Reach::ConnectionService { .. } => None,
        },
        Door::Destination(..) | Door::Route(..) | Door::KeyHandle(..) | Door::Mark(..) => None,
    })
}

/// One door call sent to its oracle by this program's own client, and how it ended as the node's door tells a module
/// ([`DoorCall::heard_by_a_module`]). The oracle is the request's own endpoint, so any address may be reached.
fn sent(client: &Client, oracle: &Oracle, doors: &[Door], request: &DoorRequest) -> DoorReply {
    let url = format!("{}{}", oracle.url, request.path.trim_start_matches('/'));
    let Ok(target) = Target::parse(&url) else {
        return DoorReply::Refused;
    };
    // The key goes where the app's handle places it for this destination; a place this program can't fill sends nothing.
    // An oracle is given one key, so a call that asks for two or more is one this program can't fill either.
    let key = match (request.keys.as_slice(), &oracle.key) {
        ([_, _, ..], _) => return DoorReply::Failed { status: 0 },
        ([handle], Some(key)) => {
            let place = doors.iter().find_map(|door| match door {
                Door::KeyHandle(declared) if declared.name == *handle => Some(&declared.place),
                Door::KeyHandle(..) | Door::Route(..) | Door::Destination(..) | Door::Mark(..) => None,
            });
            match place {
                Some(KeyPlace::HeaderOf {
                    destination,
                    header,
                    prefix,
                }) if *destination == request.destination => {
                    Some((header.as_str().to_string(), format!("{}{key}", prefix.as_str())))
                }
                Some(
                    KeyPlace::Header(_)
                    | KeyPlace::QueryParameter(_)
                    | KeyPlace::HeaderOf { .. }
                    | KeyPlace::BasicPasswordOf { .. }
                    | KeyPlace::JsonFieldOf { .. }
                    | KeyPlace::FormFieldOf { .. },
                )
                | None => return DoorReply::Failed { status: 0 },
            }
        }
        ([_], None) | ([], _) => None,
    };
    let headers: Vec<(&str, &str)> = request
        .headers
        .iter()
        .chain(key.iter())
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let asked = Request {
        method: request.method,
        target: &target,
        headers: &headers,
        body: request.body.as_bytes(),
    };
    let bounds = Bounds {
        reply: REPLY_THROUGH_THE_DOOR,
        step: DESTINATION_DEADLINE_CEILING,
        addresses: Addresses::Any,
    };
    let outcome = match on_this_thread(client.send(&asked, bounds)) {
        Ok(reply) => Outcome::Answered(reply),
        Err(lost @ (ClientError::Lost(_) | ClientError::Reply(_))) => Outcome::Unknown(lost),
        Err(failed @ (ClientError::Header | ClientError::Connect(_) | ClientError::NotConnected(_))) => {
            Outcome::Failed(failed)
        }
    };
    let heard: DoorHeard = on_this_thread(DoorCall::heard_by_a_module(Box::pin(ready(outcome)), pending::<()>()));
    heard.as_the_module_reads_it()
}

/// The oracles the request names, each `{"budget": n, "url": "...", "key_file": "..."}` or just its budget, answered by
/// themselves or, for a replay, by `journal`'s oracle lines in their order. A run with oracles reaches https ones under the
/// authorities in the request's `authorities` file, or this host's usual bundle.
fn oracles_of(request: &Json, app: &App, journal: Option<&str>) -> Result<Oracles, WillNotRun> {
    let mut named = BTreeMap::new();
    if let Some(Json::Object(oracles)) = member(request, "oracles") {
        for (destination, said) in oracles {
            let name = Name::parse(destination).map_err(|_| will_not(format!("{destination} names no destination")))?;
            let calls_left = match said {
                Json::Number(budget) => budget.to_decimal().parse().ok(),
                Json::Null | Json::Bool(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => whole(said, "budget")?,
            }
            .unwrap_or(0);
            let url = match member(said, "url") {
                Some(Json::Text(url)) => url.clone(),
                Some(_) | None => declared_url(&app.doors, &name).ok_or_else(|| {
                    will_not(format!("the oracle {destination} has no url and the app declares none"))
                })?,
            };
            let key = match member(said, "key_file") {
                Some(Json::Text(file)) => Some(
                    read_text(file)
                        .map_err(|_| will_not(format!("the oracle {destination}'s key file can't be read")))?
                        .trim()
                        .to_string(),
                ),
                Some(_) | None => None,
            };
            named.insert(name, Oracle { url, calls_left, key });
        }
    }
    let replies = match journal {
        Some(path) => {
            let text = read_text(path).map_err(|failure| will_not(format!("the journal: {failure:?}")))?;
            let answers = text
                .lines()
                .filter_map(|line| parse(line.as_bytes()))
                .filter(|line| member(line, "oracle").is_some())
                .collect();
            Replies::Journaled(answers)
        }
        None => {
            let pem = match member(request, "authorities") {
                Some(Json::Text(file)) => read_text(file).ok(),
                Some(_) | None => read_text("/etc/ssl/certs/ca-certificates.crt").ok(),
            };
            let trusted = pem
                .and_then(|pem| Authorities::from_pem(&pem).ok())
                .unwrap_or_else(Authorities::none);
            Replies::Asked(Box::new(Client::on_this_host(&trusted, &OutsideConnections::default())))
        }
    };
    Ok(Oracles {
        named,
        replies,
        doors: app.doors.clone(),
        lost: None,
    })
}

// ---- the answer ----

fn ended_word(ended: Option<&ModuleEnded>) -> String {
    match ended {
        Some(ModuleEnded::Answered(Some(_))) => "answered".to_string(),
        Some(ModuleEnded::Answered(None)) => "answered nothing".to_string(),
        Some(ModuleEnded::Failed(failed)) => format!("failed: {failed:?}"),
        Some(ModuleEnded::Refused(refused)) => format!("refused: {:?}", refused.why),
        None => "stopped".to_string(),
    }
}

/// The run's journal, which `replay` reads back, and its outcomes: each move and each module call, in order, and in the
/// journal alone each reply an oracle gave.
fn journal_of(events: &[Event], oracles: &BTreeMap<Name, Oracle>) -> (Vec<Json>, Vec<Json>) {
    let (mut journal, mut outcomes) = (Vec::new(), Vec::new());
    for event in events {
        let line = match event {
            Event::Moved {
                step,
                now_ms,
                cause,
                record,
                action,
                asked,
                ended,
            } => {
                let mut line = vec![
                    ("step", number(*step)),
                    ("now_ms", number(*now_ms)),
                    ("cause", said(label(*cause))),
                    ("record", said(&record_name(&record.0, &record.1))),
                    ("action", said(action.as_str())),
                ];
                if asked.is_some() {
                    line.push(("asked", Json::Bool(true)));
                }
                line.push(match ended {
                    Ok(()) => ("applied", Json::Bool(true)),
                    Err(refused) => {
                        let (status, body) = heard(refused);
                        let code = member(&body, "code").cloned().unwrap_or(Json::Null);
                        (
                            "refused",
                            texts(vec![("status", number(status)), ("code", code), ("body", body)]),
                        )
                    }
                });
                line
            }
            Event::ModuleCall { module, record, ended } => vec![
                ("module_call", said(module.as_str())),
                ("record", said(&record_name(&record.0, &record.1))),
                ("ended", said(&ended_word(ended.as_ref()))),
            ],
            Event::Door {
                place,
                destination,
                digest,
                reply,
            } => {
                if oracles.contains_key(destination) {
                    journal.push(texts(vec![
                        ("oracle", said(destination.as_str())),
                        ("place", number(u64::from(*place))),
                        ("request_digest", said(digest)),
                        ("reply", reply_json(reply)),
                    ]));
                }
                continue;
            }
        };
        journal.push(texts(line.clone()));
        outcomes.push(texts(line));
    }
    (journal, outcomes)
}

/// Every record the run left, by its name.
fn final_records(world: &World<'_, Oracles>, app: &App) -> Result<Json, WillNotRun> {
    let mut records = Vec::new();
    for records_of in world.records() {
        for declared in &app.records {
            for id in records_of.ids_of(&declared.name) {
                let Some(fields) = records_of.record(&declared.name, id) else {
                    continue;
                };
                let json = fields_to_json(Some(app), &declared.name, &fields)
                    .map_err(|_| will_not("a record too large to write"))?;
                records.push((record_name(&declared.name, id), json));
            }
        }
    }
    records.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Json::Object(records))
}

fn write(json: &Json) -> Result<String, WillNotRun> {
    written(json, DepthLeft::of(RECURSION)).ok_or_else(|| will_not("an answer too deep to write"))
}

fn run(request_path: &str, journal: Option<&str>) -> Result<String, WillNotRun> {
    let request_text = read_text(request_path).map_err(|failure| will_not(format!("the request: {failure:?}")))?;
    let request = parse(request_text.as_bytes()).ok_or_else(|| will_not("the request is no JSON"))?;
    let (app, artefacts) = app_of(text(&request, "bundle_hash")?, text(&request, "bundle")?)?;
    let host = ModuleHost::new().map_err(|why| will_not(format!("no module engine: {why:?}")))?;
    let oracles = oracles_of(&request, &app, journal)?;
    let modules = AppModules::load(&host, &app, &artefacts).map_err(|refused| {
        let module = refused.module.as_str();
        will_not(format!("the module {module} does not load: {:?}", refused.why))
    })?;
    let mut grants = Vec::new();
    for grant in list(&request, "grants") {
        let role = Name::parse(text(grant, "role")?).map_err(|_| will_not("a grant names no role"))?;
        grants.push(HeldGrant {
            holder: OpaqueId::new(text(grant, "subject")?.to_string()),
            gives: Grantable::Role(RoleRef(role)),
        });
    }
    let authority = Authority::of(grants);
    let start_ms = whole(&request, "clock_start_ms")?.unwrap_or(0);
    let table = TransitionTable::new(app.clone());
    let shared = Shared {
        app: &app,
        table: &table,
        modules: Some(&modules),
        grants: Grants::Fixed(&authority),
        actors: Actors::Fresh,
        now_ms: start_ms,
    };
    let door = UnderPolicy::of(
        Box::new(CedarDoor::new(&app, POLICY_WORK.value())),
        Authority::default(),
    );
    // The request's `limits.steps`, or none: a run with no bound goes on until nothing is left to do.
    let steps = whole(member(&request, "limits").unwrap_or(&Json::Null), "steps")?;
    let mut world = World::new(&shared, door, steps.unwrap_or(u64::MAX), oracles);
    let mut moves = Vec::new();
    for (place, one) in list(&request, "moves").iter().enumerate() {
        let (set, record) = record_named(text(one, "record")?)?;
        let action = Name::parse(text(one, "action")?).map_err(|_| will_not("a move names no action"))?;
        let principal = principal_of(member(one, "principal").unwrap_or(&Json::Null))?;
        let at_ms = whole(one, "at_ms")?.unwrap_or(start_ms);
        // The body as a route reads it, which the action's schema then reads (`input_of`, `move_of`).
        let given = member(one, "input").cloned().unwrap_or(Json::Null);
        let input = match &given {
            Json::Object(fields) => fields
                .iter()
                .map(|(key, value)| {
                    as_value(value.clone())
                        .map(|value| (key.clone(), value))
                        .ok_or_else(|| will_not(format!("the input {key} is no value")))
                })
                .collect::<Result<Vec<_>, _>>()?,
            Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => Vec::new(),
        };
        moves.push((
            at_ms,
            place,
            request_of(&set, &action, &record, input, &principal),
            given,
        ));
    }
    moves.sort_by_key(|(at_ms, ..)| *at_ms);
    let mut last_ms = start_ms;
    for (at_ms, place, asked, given) in moves {
        world
            .ask(at_ms.saturating_sub(start_ms), asked, (given, place))
            .map_err(will_not)?;
        last_ms = last_ms.max(at_ms);
    }
    let until_ms = whole(&request, "run_until_ms")?.unwrap_or(last_ms);
    world.finish(until_ms.saturating_sub(start_ms)).map_err(will_not)?;
    if let Some(lost) = world.replies.lost.take() {
        return Err(will_not(lost));
    }
    let (journal, outcomes) = journal_of(&world.events, &world.replies.named);
    let journal = journal
        .iter()
        .map(|line| write(line).map(Json::Text))
        .collect::<Result<Vec<_>, _>>()?;
    let final_records = final_records(&world, &app)?;
    // The trace is what the run was asked, what it did and what it ended with, so two runs that differ in any of them hash
    // apart, and a replay of one hashes the same. Where the bundle and the oracles are reached is no part of it.
    let asked = ["bundle_hash", "snapshot", "grants", "clock_start_ms", "seed", "moves"]
        .map(|key| (key, member(&request, key).cloned().unwrap_or(Json::Null)));
    let traced = texts(vec![
        ("request", texts(asked.to_vec())),
        ("journal", Json::Array(journal.clone())),
        ("final_records", final_records.clone()),
    ]);
    let trace = sha256(write(&traced)?.as_bytes());
    write(&texts(vec![
        ("outcomes", Json::Array(outcomes)),
        ("final_records", final_records),
        (
            "pending",
            Json::Array(world.pending().into_iter().map(|left| left.line).collect()),
        ),
        ("trace_hash", said(&hex_of(&trace.0))),
        ("journal", Json::Array(journal)),
    ]))
}

/// A node's simulation request, read whole from standard input, and its answer.
fn simulate() -> Result<String, WillNotRun> {
    let request = read_bytes("/dev/stdin").map_err(|_| will_not("standard input can't be read"))?;
    Ok(String::from_utf8_lossy(&temper_simulate::answer(&request)).into_owned())
}

fn main() -> ExitCode {
    let args = arguments();
    let ran = match args.as_slice() {
        [command, request] if command == "run" => run(request, None),
        [command, request, journal] if command == "replay" => run(request, Some(journal)),
        [command] if command == "simulate" => simulate(),
        [command] if command == "--built-from" => Ok(format!("temper-sim-app: {}", built_from::said())),
        _ => Err(will_not(
            "usage: temper-sim-app run <request.json> | temper-sim-app replay <request.json> <journal.jsonl> | \
             temper-sim-app simulate < request.json",
        )),
    };
    match ran {
        Ok(response) => {
            say(&response);
            ExitCode::SUCCESS
        }
        Err(WillNotRun(why)) => {
            say(&format!("temper-sim-app: will not run: {why}"));
            ExitCode::FAILURE
        }
    }
}
