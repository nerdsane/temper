//! `temper-sim-app run <request.json>`: one app's moves, run in memory on a virtual clock, as docs/app-sim/README.md says.
//!
//! Each move goes through what a node's actor machine runs for it, called here and copied from nowhere: the kernel's
//! [`move_of`] reads its input as the route's caller sent it, the kernel's [`asked_first`] asks the app's Cedar policy
//! before the step, the one step decides it ([`step`], [`step_on_message`]), and [`through_the_door`] asks the policy of
//! every record it wrote. A refusal is told as a node's caller hears it ([`of_move`]). What a commit leaves runs as the
//! node runs it (`crates/temper-kernel/src/commit/delivery.rs`): an intent on its own record, a message on its receiver
//! with the sender's record as its sender and how it ended back on the sender by the path it names, and a timer's fire at
//! its due time, an arming replacing the actor's earlier one of that name. A module call runs as the node runs it, by
//! temper-wasm's [`AppModules::run`] on what admission compiled, and its answer comes to the move its spec names for that
//! outcome, the first whose guard holds ([`guard_holds`]). Nothing leaves but a calling module's door call to a destination
//! the request names an oracle, within the oracle's budget, and its reply is journaled, so `replay` answers it from the
//! journal and calls nothing. To a destination that names no signing module this program makes that call itself, as the
//! module made it, at the oracle's url. To one that names a signing module the call goes as a node's goes
//! (`node_task::signed`): [`DoorCall::of_module_call`], signed by the app's own signer with the destination's keys, each
//! the oracle's key and never a vault's, at the virtual clock's time and fresh random bytes, then through the node's
//! [`EgressDoor`] over the app's destinations, the oracle's at its url, so the door's checks and its scrub of the reply
//! are the node's, and so is its refusal of a private address. The key goes only to the signer. Any other door call is
//! refused, as is an outside call, and a grant and a message to another app are left pending, named.
//!
//! What it doesn't do yet: the read door's check of what a guard reads of other records, minted ids, an outside call to
//! an oracle, and a snapshot read from a node (unit 4).

use std::collections::{BTreeMap, VecDeque};
use std::future::{pending, poll_fn, ready};
use std::pin::pin;
use std::sync::mpsc;
use std::task::{Context, Poll, Waker};

use temper_api::json::{as_value, parse, written};
use temper_api::refusal::of_move;
use temper_egress::authorities::Authorities;
use temper_egress::client::{
    Addresses, Bounds, Client, ClientError, OutsideConnections, Request, Scheme as ClientScheme, Target,
};
use temper_egress::door::{EgressDoor, Outcome};
use temper_egress::effects::DoorCall;
use temper_egress::secret::vault::unsealed;
use temper_host::Jitter;
use temper_host::modules::artefacts_named;
use temper_io::listen::on_this_thread;
use temper_io::{ExitCode, arguments, files_in, read_text, run_for_bytes, say};
use temper_ir::encoding::read_stored;
use temper_ir::hash::{hex_of, sha256};
use temper_ir::json::{Json, base64_of, bytes_of_base64, fields_to_json};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{ModulePaths, OutcomePaths};
use temper_ir::kinds::door::{Destination, Door, Endpoint, Reach, Scheme};
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, POLICY_WORK, RECURSION, REPLY_THROUGH_THE_DOOR};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::claims::actor_at_the_door;
use temper_kernel::commit::{MoveRequest, RefusedFor, asked_first, guard_holds, move_of};
use temper_kernel::module_call::{
    DoorHeard, DoorReply, DoorRequest, ModuleEnded, RunStopped, answer_as_input, door_call_key,
};
use temper_kernel::policy::{Authority, HeldGrant, PolicyAnswer, PolicyDoor, PolicyRequest};
use temper_policy::CedarDoor;
use temper_step::authorized::{Authorized, NotAuthorized, PolicySide, WriteAsked, WriteRecord, through_the_door};
use temper_step::interpret::Planned;
use temper_step::one_move::{ActorRecords, Moved, StepOutcome, TransitionTable, step, step_on_message};
use temper_wasm::{AppModules, ModuleDoor, ModuleHost, NamedArtefact};

/// Why a run could not start or go on: a request or a verdict this can't read.
struct WillNotRun(String);

fn will_not(why: impl Into<String>) -> WillNotRun {
    WillNotRun(why.into())
}

// ---- reading the request ----

fn member<'a>(json: &'a Json, key: &str) -> Option<&'a Json> {
    let Json::Object(fields) = json else {
        return None;
    };
    fields.iter().find(|(name, _)| name == key).map(|(_, value)| value)
}

fn text<'a>(json: &'a Json, key: &str) -> Result<&'a str, WillNotRun> {
    match member(json, key) {
        Some(Json::Text(value)) => Ok(value),
        Some(_) | None => Err(will_not(format!("the request has no text {key}"))),
    }
}

fn number(json: &Json, key: &str) -> Result<Option<u64>, WillNotRun> {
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

/// `<Type>('<id>')`, as a route names a record, with a quote in the id written twice.
fn record_named(named: &str) -> Result<(Name, OpaqueId), WillNotRun> {
    let refused = || will_not(format!("{named} names no record as <Type>('<id>')"));
    let (set, rest) = named.split_once("('").ok_or_else(refused)?;
    let id = rest.strip_suffix("')").ok_or_else(refused)?;
    let set = Name::parse(set).map_err(|_| refused())?;
    Ok((set, OpaqueId::new(id.to_owned())))
}

fn record_name(set: &Name, id: &OpaqueId) -> String {
    format!("{}('{}')", set.as_str(), id.as_str())
}

/// Who a move runs as: the person the subject names, or with a `client_id` that program as an agent acting for them, of
/// the `agent_kind` named, as a node's door makes a caller (`caller.rs`, `found`). A node names a person by a keyed digest
/// of its issuer and subject, and an agent by one of its issuer and client id, which this program holds no key for, so
/// the subject and the client id stand for those ids here, in the grants too. The kind is the one the request names: on a
/// node, the binding the agent signs in under lists it.
/// A caller as a node's door makes one (caller.rs `found`): the person its issuer's subject is, and with a `client_id`
/// that program as an agent acting for them. A node keys both by issuer, so the same subject under an issuer of its own
/// is another person, whom no grant names; with no `issuer` it is the site's, which the request's grants name.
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

fn time_of(ms: u64) -> Time {
    Time(Int::from_i128(i128::from(ms)))
}

fn ms_of(time: &Time) -> Option<u64> {
    time.0.to_decimal().parse().ok()
}

/// The app a verdict directory serves, read as a node reads it: the verdict this release loads, and the IR it stores.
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

/// A destination the request names an oracle: calls to it go to `url`, as many times as the request's `budget` says, and
/// `key` is the value of each key its destination lists, handed only to its signing module.
struct Oracle {
    url: String,
    /// How many more calls the request lets this program make to it.
    calls_left: u64,
    key: Option<String>,
}

/// Where an oracle's replies come from: the oracles themselves, or a journal's answers, in their order, which a replay
/// holds to.
enum Replies {
    Asked(Box<Asking>),
    Journaled(VecDeque<Json>),
}

/// How this program asks the oracles themselves.
struct Asking {
    /// This program's own client, for a call to a destination that names no signing module: the oracle is the request's
    /// own endpoint, so any address may be reached.
    client: Client,
    /// The node's door over the app's destinations, each oracle's at its url, for a call that is signed.
    door: EgressDoor,
    /// The fresh random bytes each signed call is handed, drawn as a node draws them, from a seed no one else holds:
    /// drawn from this machine at the first signed call.
    draws: Option<Jitter>,
}

/// What a signed call is handed besides the oracle's key: the app's modules, whose signer signs it, the virtual clock's
/// time, and the run's own key for the idempotency key the door sends.
struct SignedAt<'a> {
    modules: &'a AppModules,
    now_ms: u64,
    run: &'a str,
}

struct Oracles {
    named: BTreeMap<Name, Oracle>,
    replies: Replies,
    /// The app's doors, for where a key goes.
    doors: Vec<Door>,
    /// Each reply since the last module call ended, as its journal line.
    heard: Vec<Json>,
    /// Why a replay can't go on: it asked for a reply its journal does not hold.
    lost: Option<String>,
}

fn reply_json(reply: &DoorReply) -> Json {
    let status = |status: &u16| Json::Number(Int::from_i128(i128::from(*status)));
    match reply {
        DoorReply::Answered {
            status: code,
            headers,
            body,
        } => {
            let headers = headers
                .iter()
                .map(|(name, value)| Json::Array(vec![said_text(name), said_text(value)]))
                .collect();
            texts(&[(
                "answered",
                texts(&[
                    ("status", status(code)),
                    ("headers", Json::Array(headers)),
                    ("body", said_text(&base64_of(body))),
                ]),
            )])
        }
        DoorReply::Failed { status: code } => texts(&[("failed", texts(&[("status", status(code))]))]),
        DoorReply::Refused => said_text("refused"),
        DoorReply::KeyWithoutMiddleware => said_text("key_without_middleware"),
        DoorReply::Unknown => said_text("unknown"),
        DoorReply::TooLarge { status: code, bytes } => texts(&[(
            "too_large",
            texts(&[
                ("status", status(code)),
                ("bytes", Json::Number(Int::from_i128(i128::from(*bytes)))),
            ]),
        )]),
    }
}

fn reply_of(json: &Json) -> Option<DoorReply> {
    let status = |of: &Json| {
        number(of, "status")
            .ok()
            .flatten()
            .and_then(|status| u16::try_from(status).ok())
    };
    match json {
        Json::Text(word) if word == "refused" => Some(DoorReply::Refused),
        Json::Text(word) if word == "unknown" => Some(DoorReply::Unknown),
        Json::Text(word) if word == "key_without_middleware" => Some(DoorReply::KeyWithoutMiddleware),
        Json::Object(_) => {
            if let Some(answered) = member(json, "answered") {
                let Some(Json::Text(body)) = member(answered, "body") else {
                    return None;
                };
                let headers = list(answered, "headers")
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
                Some(DoorReply::Answered {
                    status: status(answered)?,
                    headers,
                    body: bytes_of_base64(body)?,
                })
            } else if let Some(too_large) = member(json, "too_large") {
                Some(DoorReply::TooLarge {
                    status: status(too_large)?,
                    bytes: number(too_large, "bytes").ok().flatten()?,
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

impl Oracles {
    /// The reply to one door call of a calling module's run, journaled when an oracle gave it or a journal held it. A
    /// destination no oracle names is refused, as the door refuses what it may not send, and a call that asks for a key
    /// itself, as a module admitted under IR 18 or before does, sends nothing, as the kernel refuses it.
    fn reply(&mut self, place: u32, request: &DoorRequest, at: &SignedAt<'_>) -> DoorReply {
        let Some(oracle) = self.named.get_mut(&request.destination) else {
            return DoorReply::Refused;
        };
        let digest = hex_of(&request.digest());
        let reply = match &mut self.replies {
            Replies::Journaled(answers) => {
                let next = answers.pop_front();
                let holds = next.as_ref().is_some_and(|line| {
                    member(line, "oracle") == Some(&said_text(request.destination.as_str()))
                        && member(line, "request_digest") == Some(&said_text(&digest))
                });
                match next.as_ref().and_then(|line| member(line, "reply")).and_then(reply_of) {
                    Some(reply) if holds => reply,
                    Some(_) | None => {
                        self.lost.get_or_insert_with(|| {
                            format!(
                                "the replay asked the oracle {} for a reply its journal does not hold, and calls none",
                                request.destination.as_str()
                            )
                        });
                        return DoorReply::Refused;
                    }
                }
            }
            Replies::Asked(asking) => {
                if !request.old_form_keys.is_empty() {
                    DoorReply::KeyWithoutMiddleware
                } else if oracle.calls_left == 0 {
                    DoorReply::Refused
                } else {
                    oracle.calls_left = oracle.calls_left.saturating_sub(1);
                    asking.sent(oracle, &self.doors, (place, request), at)
                }
            }
        };
        self.heard.push(texts(&[
            ("oracle", said_text(request.destination.as_str())),
            ("place", Json::Number(Int::from_i128(i128::from(place)))),
            ("request_digest", said_text(&digest)),
            ("reply", reply_json(&reply)),
        ]));
        reply
    }
}

/// The destination of this name the app declares.
fn destination_named<'a>(doors: &'a [Door], name: &Name) -> Option<&'a Destination> {
    doors.iter().find_map(|door| match door {
        Door::Destination(declared) if declared.name == *name => Some(declared),
        Door::Destination(..) | Door::Route(..) | Door::KeyHandle(..) | Door::Mark(..) => None,
    })
}

/// How a call through a door ended, as the node's door tells a module ([`DoorCall::heard_by_a_module`]).
fn as_a_module_hears(outcome: Outcome) -> DoorReply {
    let heard: DoorHeard = on_this_thread(DoorCall::heard_by_a_module(Box::pin(ready(outcome)), pending::<()>()));
    heard.as_the_module_reads_it()
}

impl Asking {
    /// One door call sent to its oracle: signed and through the node's door when its destination names a signing
    /// module, and as the module made it by this program's own client when it names none.
    fn sent(
        &mut self,
        oracle: &Oracle,
        doors: &[Door],
        (place, request): (u32, &DoorRequest),
        at: &SignedAt<'_>,
    ) -> DoorReply {
        let declared = destination_named(doors, &request.destination);
        match declared.and_then(|declared| Some((declared, declared.middleware.as_ref()?))) {
            Some(signing) => self.signed(oracle, signing, (place, request), at),
            None => sent_as_made(&self.client, oracle, request),
        }
    }

    /// A call to a destination that names a signing module, as a node sends one (`node_task::signed`): the module's own
    /// call under the run's key and its place, signed by the app's signer of that name with the destination's keys, each
    /// the oracle's key, at the virtual clock's time and fresh random bytes, then through the node's door, which checks
    /// the signer and its keys, signs it, walks its hops and scrubs the reply. An app with no signer of that name sends
    /// it unsigned, and the door refuses it.
    fn signed(
        &mut self,
        oracle: &Oracle,
        (declared, module): (&Destination, &Name),
        (place, request): (u32, &DoorRequest),
        at: &SignedAt<'_>,
    ) -> DoorReply {
        let Ok(key) = door_call_key(at.run, place) else {
            return DoorReply::Failed { status: 0 };
        };
        let Some(call) = DoorCall::of_module_call(request, &key) else {
            return DoorReply::Refused;
        };
        let call = match at.modules.signer(module) {
            Some(signer) => {
                let mut call = call.signed_by(signer, &declared.keys);
                if let Some(value) = &oracle.key {
                    for handle in &declared.keys {
                        call = call.with_key(unsealed(handle.clone(), value.as_bytes().to_vec()));
                    }
                }
                // With nothing to draw the send's random bytes from, nothing is sent: a failure with no status, as a
                // node's call that can't go yet is.
                let Some(random) = self.fresh() else {
                    return DoorReply::Failed { status: 0 };
                };
                call.sent_at(at.now_ms, &random)
            }
            None => call,
        };
        as_a_module_hears(on_this_thread(call.through(&self.door)))
    }

    /// The next fresh random bytes, as a node draws them ([`Jitter`]): from a seed this machine drew at the first signed
    /// call, which nothing journals, and how many draws came before.
    fn fresh(&mut self) -> Option<Vec<u8>> {
        if self.draws.is_none() {
            let asked = ["-c", "32", "/dev/urandom"].map(str::to_owned);
            let drawn = run_for_bytes("head", &asked)
                .ok()
                .filter(|drawn| drawn.code == Some(0))?;
            let seed: [u8; 32] = drawn.output.as_slice().try_into().ok()?;
            self.draws = Some(Jitter::from_seed(seed));
        }
        let draws = self.draws.as_ref()?;
        Some((0..4).flat_map(|_| draws.random().to_be_bytes()).collect())
    }
}

/// One door call to a destination that names no signing module, sent to its oracle by this program's own client as the
/// module made it, and how it ended as the node's door tells a module. The oracle is the request's own endpoint, so any
/// address may be reached.
fn sent_as_made(client: &Client, oracle: &Oracle, request: &DoorRequest) -> DoorReply {
    let url = format!("{}{}", oracle.url, request.path.trim_start_matches('/'));
    let Ok(target) = Target::parse(&url) else {
        return DoorReply::Refused;
    };
    let headers: Vec<(&str, &str)> = request
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let asked = Request {
        method: request.method,
        target: &target,
        headers: &headers,
        body: &request.body,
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
    as_a_module_hears(outcome)
}

// ---- the policy, as a node's door asks it ----

/// The app's Cedar gate under the request's grants, as the kernel's `UnderPolicy` asks it of each record a move wrote.
struct Gate {
    cedar: CedarDoor,
    authority: Authority,
}

impl PolicySide for Gate {
    fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        self.cedar
            .authorize(&PolicyRequest::for_write(asked, &self.authority), asked.position)
    }
}

// ---- the world ----

/// A move a commit left, to run as the node runs it.
struct Work {
    request: MoveRequest,
    cause: Cause,
    /// The record whose message this is, as an id of its type (decision 191 (j)).
    sender: Option<Value>,
    /// Where how a message ended goes back to.
    reply: Option<Reply>,
    /// A module's answer: the moves its spec names for how the call ended, of which the first whose guard holds when it
    /// runs is taken, and where none holds the last (`module_call_ended`). `request` is the last.
    candidates: Vec<MoveRequest>,
}

struct Reply {
    set: Name,
    record: OpaqueId,
    paths: OutcomePaths,
    if_missing: bool,
}

/// A timer's one live arming on its actor.
struct Armed {
    due_ms: u64,
    request: MoveRequest,
}

struct World {
    app: App,
    table: TransitionTable,
    door: Gate,
    modules: AppModules,
    oracles: Oracles,
    /// Each actor's records, by the name a node's door gives the actor.
    actors: BTreeMap<String, ActorRecords>,
    positions: BTreeMap<String, u64>,
    timers: BTreeMap<(String, Name), Armed>,
    work: VecDeque<Work>,
    left: Vec<Json>,
    now_ms: u64,
    steps: u64,
    /// The request's `limits.steps`, or none: a run with no bound goes on until nothing is left to do.
    most_steps: Option<u64>,
    outcomes: Vec<Json>,
    journal: Vec<String>,
}

fn label(cause: Cause) -> &'static str {
    match cause {
        Cause::Request => "request",
        Cause::TimerFire => "timer",
        Cause::IntentDelivery => "intent",
        Cause::Message => "message",
        Cause::ModuleAnswer => "module_answer",
        Cause::EffectAnswer => "outside_answer",
    }
}

fn request_of(
    set: &Name,
    action: &Name,
    record: &OpaqueId,
    input: Vec<(String, Value)>,
    principal: &Principal,
) -> MoveRequest {
    MoveRequest {
        set: set.clone(),
        action: action.clone(),
        record: record.clone(),
        input,
        principal: principal.clone(),
        key: String::new(),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
    }
}

fn typed(input: &BTreeMap<Name, Value>) -> Vec<(String, Value)> {
    input
        .iter()
        .map(|(key, value)| (key.as_str().to_string(), value.clone()))
        .collect()
}

fn texts(pairs: &[(&str, Json)]) -> Json {
    Json::Object(
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect(),
    )
}

fn said_text(said: &str) -> Json {
    Json::Text(said.to_string())
}

impl World {
    /// One move, decided as a node's actor machine decides it (`MoveMachine::decide`), and on a commit what it left.
    fn run(&mut self, work: &Work, asked: bool) -> Result<(), WillNotRun> {
        self.steps = self.steps.saturating_add(1);
        let decided = self.decide(work);
        let request = &work.request;
        let mut said = vec![
            ("step", Json::Number(Int::from_i128(i128::from(self.steps)))),
            ("now_ms", Json::Number(Int::from_i128(i128::from(self.now_ms)))),
            ("cause", said_text(label(work.cause))),
            ("record", said_text(&record_name(&request.set, &request.record))),
            ("action", said_text(request.action.as_str())),
        ];
        if asked {
            said.push(("asked", Json::Bool(true)));
        }
        let applied = match decided {
            Ok(moved) => {
                said.push(("applied", Json::Bool(true)));
                self.leave(work, &moved)?;
                true
            }
            Err(refused) => {
                let answer = of_move(&refused, None);
                let body = parse(&answer.body).unwrap_or(Json::Null);
                let code = member(&body, "code").cloned().unwrap_or(Json::Null);
                said.push((
                    "refused",
                    texts(&[
                        ("status", Json::Number(Int::from_i128(i128::from(answer.status)))),
                        ("code", code),
                        ("body", body),
                    ]),
                ));
                if let (Some(reply), RefusedFor::RecordExists) = (&work.reply, &refused) {
                    // A make if missing that finds its record is told it is there and goes back by its applied path
                    // (decision 146).
                    if reply.if_missing {
                        self.answer(work, true);
                        return self.said(said);
                    }
                }
                false
            }
        };
        if work.reply.is_some() {
            self.answer(work, applied);
        }
        self.said(said)
    }

    fn said(&mut self, said: Vec<(&str, Json)>) -> Result<(), WillNotRun> {
        let line = texts(&said);
        let text = written(&line, DepthLeft::of(RECURSION)).ok_or_else(|| will_not("an outcome too deep to write"))?;
        self.journal.push(text);
        self.outcomes.push(line);
        Ok(())
    }

    fn decide(&mut self, work: &Work) -> Result<Moved, RefusedFor> {
        let request = &work.request;
        let now = time_of(self.now_ms);
        let declared = self
            .app
            .action(&request.set, &request.action)
            .ok_or(RefusedFor::UndeclaredAction)?;
        let one = move_of(&self.app, request, declared, work.cause, &now).map_err(|why| RefusedFor::BadInput {
            why: format!("{why:?}"),
        })?;
        let actor = actor_at_the_door(&self.app, &declared.record, &request.record);
        let records = self.actors.get(&actor).cloned().unwrap_or_default();
        let stands = records.record(&declared.record, &request.record);
        let cedar: &dyn PolicyDoor = &self.door.cedar;
        let first = asked_first(
            &self.table,
            (cedar, &self.door.authority),
            (declared, &one, &records, stands.as_ref()),
            |door, asked| door.decide(asked),
            |said| *said == PolicyAnswer::Permit,
        );
        match first {
            PolicyAnswer::Permit => {}
            PolicyAnswer::Refuse => return Err(RefusedFor::PolicyRefused),
            PolicyAnswer::EngineError { why } => return Err(RefusedFor::EngineError { why }),
        }
        let outcome = match &work.sender {
            Some(sender) => step_on_message(&self.table, &records, &one, sender),
            None => step(&self.table, &records, &one),
        };
        let moved = match outcome {
            StepOutcome::Refused(refused) => return Err(refused.refusal.into()),
            StepOutcome::Applied(moved) => moved,
        };
        // A timer due at a time the seam can't hold refuses the move (`timer_changes`).
        for follow_on in moved.follow_ons() {
            if let Planned::ArmTimer { timer, at, .. } = follow_on {
                let due = if let Value::Time(due) = at { ms_of(due) } else { None };
                if due.is_none() {
                    return Err(RefusedFor::EffectCannotApply { effect: timer.clone() });
                }
            }
        }
        let position = self.positions.get(&actor).copied().unwrap_or(0).saturating_add(1);
        let authorized =
            through_the_door(moved, &records, &one, position, &self.door).map_err(|stopped| match stopped {
                NotAuthorized::Refused => RefusedFor::PolicyRefused,
                NotAuthorized::Undecided { why } => RefusedFor::EngineError { why },
            })?;
        let moved = authorized.into_moved();
        self.actors.insert(actor.clone(), moved.next_records().clone());
        self.positions.insert(actor, position);
        Ok(moved)
    }

    /// How a delivered message ended, back on its sender by the path it names, as one more move there.
    fn answer(&mut self, work: &Work, applied: bool) {
        let Some(reply) = &work.reply else {
            return;
        };
        let path = if applied {
            &reply.paths.applied
        } else {
            &reply.paths.refused
        };
        if let Some(action) = path {
            self.work.push_back(Work {
                request: request_of(&reply.set, action, &reply.record, Vec::new(), &work.request.principal),
                cause: Cause::Message,
                sender: None,
                reply: None,
                candidates: Vec::new(),
            });
        }
    }

    /// What a commit left: intents and messages to run next, in its order, and its timers armed or cancelled.
    fn leave(&mut self, work: &Work, moved: &Moved) -> Result<(), WillNotRun> {
        let request = &work.request;
        let Some(declared) = self.app.action(&request.set, &request.action) else {
            return Ok(());
        };
        let own = declared.record.clone();
        let actor = actor_at_the_door(&self.app, &own, &request.record);
        let principal = &request.principal;
        let sender = Value::Id {
            record: own.clone(),
            id: request.record.clone(),
        };
        let back = |paths: &OutcomePaths, if_missing: bool| Reply {
            set: own.clone(),
            record: request.record.clone(),
            paths: paths.clone(),
            if_missing,
        };
        let mut intents = Vec::new();
        let mut messages = Vec::new();
        let mut answers = Vec::new();
        for follow_on in moved.follow_ons() {
            match follow_on {
                Planned::Intent { action, on, input } => {
                    let (set, record) = match on {
                        Some((child, Value::Id { id, .. })) => (child.clone(), id.clone()),
                        Some(_) | None => (own.clone(), request.record.clone()),
                    };
                    intents.push(Work {
                        request: request_of(&set, action, &record, typed(input), principal),
                        cause: Cause::IntentDelivery,
                        sender: None,
                        reply: None,
                        candidates: Vec::new(),
                    });
                }
                Planned::Message {
                    action,
                    to,
                    input,
                    paths,
                } => {
                    let Value::Id { record: set, id } = to else {
                        self.left.push(texts(&[
                            ("message", said_text(action.as_str())),
                            ("to", said_text("no record")),
                        ]));
                        continue;
                    };
                    messages.push(Work {
                        request: request_of(set, action, id, typed(input), principal),
                        cause: Cause::Message,
                        sender: Some(sender.clone()),
                        reply: Some(back(paths, false)),
                        candidates: Vec::new(),
                    });
                }
                Planned::Make {
                    action,
                    to,
                    input,
                    paths,
                    if_missing,
                } => {
                    let Value::Id { record: set, id } = to else {
                        self.left.push(texts(&[
                            ("make", said_text(action.as_str())),
                            ("to", said_text("no record")),
                        ]));
                        continue;
                    };
                    messages.push(Work {
                        request: request_of(set, action, id, typed(input), principal),
                        cause: Cause::Message,
                        sender: Some(sender.clone()),
                        reply: Some(back(paths, *if_missing)),
                        candidates: Vec::new(),
                    });
                }
                Planned::ArmTimer { timer, at, input } => {
                    let (Some(declared), Value::Time(due)) = (self.app.timer(timer), at) else {
                        continue;
                    };
                    let Some(due_ms) = ms_of(due) else {
                        continue;
                    };
                    let fires = request_of(
                        &declared.record,
                        &declared.fires,
                        &request.record,
                        typed(input),
                        principal,
                    );
                    self.timers
                        .insert((actor.clone(), timer.clone()), Armed { due_ms, request: fires });
                }
                Planned::CancelTimer { timer } => {
                    self.timers.remove(&(actor.clone(), timer.clone()));
                }
                Planned::OutsideCall { destination, paths, .. } => {
                    // Nothing leaves (S-DOOR-12): a destination no oracle names is refused, by the path that names it.
                    self.left.push(texts(&[
                        ("outside_call", said_text(destination.as_str())),
                        ("record", said_text(&record_name(&own, &request.record))),
                        ("refused", said_text("no oracle names this destination")),
                    ]));
                    if let Some(action) = &paths.refused {
                        messages.push(Work {
                            request: request_of(&own, action, &request.record, Vec::new(), principal),
                            cause: Cause::EffectAnswer,
                            sender: None,
                            reply: None,
                            candidates: Vec::new(),
                        });
                    }
                }
                Planned::ModuleCall { module, input, paths } => {
                    let run = format!("{}/{}", record_name(&own, &request.record), module.as_str());
                    let ended = self.run_module(&run, module, input)?;
                    let candidates: Vec<MoveRequest> = Self::candidates(paths, ended.as_ref())
                        .iter()
                        .map(|action| {
                            let answer = match &ended {
                                Some(ModuleEnded::Answered(Some(answer))) => {
                                    answer_as_input(self.app.action(&own, action), answer)
                                }
                                Some(
                                    ModuleEnded::Answered(None) | ModuleEnded::Failed(_) | ModuleEnded::Refused(_),
                                )
                                | None => Vec::new(),
                            };
                            request_of(&own, action, &request.record, answer, principal)
                        })
                        .collect();
                    self.said(vec![
                        ("module_call", said_text(module.as_str())),
                        ("record", said_text(&record_name(&own, &request.record))),
                        ("ended", said_text(&Self::ended_word(ended.as_ref()))),
                    ])?;
                    if let Some(last) = candidates.last() {
                        answers.push(Work {
                            request: last.clone(),
                            cause: Cause::ModuleAnswer,
                            sender: None,
                            reply: None,
                            candidates,
                        });
                    }
                }
                Planned::Grant { .. } => self.left.push(texts(&[
                    ("grant", said_text("not run here")),
                    ("record", said_text(&record_name(&own, &request.record))),
                ])),
                Planned::ToOtherApp { alias, action, .. } => self.left.push(texts(&[
                    ("to_other_app", said_text(alias.as_str())),
                    ("action", said_text(action.as_str())),
                ])),
                Planned::GiveUp { .. } => self.left.push(texts(&[("give_up", said_text("not run here"))])),
                Planned::MakeMinted { record, action, .. } => self.left.push(texts(&[
                    ("make_minted", said_text(record.as_str())),
                    ("action", said_text(action.as_str())),
                ])),
            }
        }
        // An intent runs before any message is sent (`run_work`).
        self.work.extend(intents);
        self.work.extend(messages);
        self.work.extend(answers);
        Ok(())
    }

    /// One call of an app's module on the input its asking move stored, run as a node runs it ([`AppModules::run`]): the
    /// contract's inputs gathered from that input, a pure module called with its fuel, and a calling module's run waiting on
    /// each door call. As a node's door asks its actor, the run asks this world: each call goes over a channel with one of
    /// its own for the reply, and the world answers it between polls of the run, from its oracles. None is a run told not
    /// to go on, which comes to nothing. `run` names the run, as its stored key does on a node.
    fn run_module(&mut self, run: &str, module: &Name, input: &Value) -> Result<Option<ModuleEnded>, WillNotRun> {
        let (asking, asks) = mpsc::channel::<(u32, DoorRequest, mpsc::Sender<DoorReply>)>();
        let door: ModuleDoor = Box::new(move |place, request, _ran| {
            let (replying, reply) = mpsc::channel();
            let sent = asking.send((place, request, replying));
            Box::pin(poll_fn(move |_| match (&sent, reply.try_recv()) {
                (Ok(()), Ok(answer)) => Poll::Ready(Ok(answer)),
                (Ok(()), Err(mpsc::TryRecvError::Empty)) => Poll::Pending,
                (Err(_), _) | (Ok(()), Err(mpsc::TryRecvError::Disconnected)) => Poll::Ready(Err(RunStopped)),
            }))
        });
        let mut running = pin!(self.modules.run(module, input, door));
        let mut turn = Context::from_waker(Waker::noop());
        let ran = loop {
            if let Poll::Ready(ran) = running.as_mut().poll(&mut turn) {
                break ran;
            }
            // The run waits on a door call this world answers now, or it yielded and is polled again.
            while let Ok((place, request, replying)) = asks.try_recv() {
                let at = SignedAt {
                    modules: &self.modules,
                    now_ms: self.now_ms,
                    run,
                };
                let answered = replying.send(self.oracles.reply(place, &request, &at));
                drop(answered);
            }
        };
        let ended = ran.ok().map(|(ended, _ran)| ended);
        if let Some(lost) = self.oracles.lost.take() {
            return Err(will_not(lost));
        }
        for line in self.oracles.heard.drain(..) {
            let text = written(&line, DepthLeft::of(RECURSION))
                .ok_or_else(|| will_not("an oracle's reply too deep to write"))?;
            self.journal.push(text);
        }
        Ok(ended)
    }

    /// The moves a module's spec names for how its call ended (S-MODULE-06): none for no answer or a run that stopped.
    fn candidates<'a>(paths: &'a ModulePaths, ended: Option<&ModuleEnded>) -> &'a [Name] {
        match ended {
            Some(ModuleEnded::Answered(Some(_))) => &paths.applied,
            Some(ModuleEnded::Failed(_)) => &paths.failed,
            Some(ModuleEnded::Refused(_)) => &paths.refused,
            Some(ModuleEnded::Answered(None)) | None => &[],
        }
    }

    fn ended_word(ended: Option<&ModuleEnded>) -> String {
        match ended {
            Some(ModuleEnded::Answered(Some(_))) => "answered".to_string(),
            Some(ModuleEnded::Answered(None)) => "answered nothing".to_string(),
            Some(ModuleEnded::Failed(failed)) => format!("failed: {failed:?}"),
            Some(ModuleEnded::Refused(refused)) => format!("refused: {:?}", refused.why),
            None => "stopped".to_string(),
        }
    }

    /// Of a module's answer, the first move its spec names whose guard holds over its actor's records now, and where none
    /// holds the last, which is refused as it runs (`module_call_ended`). Any other work is as it came.
    fn taken(&self, mut work: Work) -> Work {
        let now = time_of(self.now_ms);
        let mut chosen = None;
        for request in &work.candidates {
            chosen = Some(request);
            let actor = self
                .app
                .action(&request.set, &request.action)
                .map(|declared| actor_at_the_door(&self.app, &declared.record, &request.record));
            let records = actor
                .and_then(|actor| self.actors.get(&actor))
                .cloned()
                .unwrap_or_default();
            if guard_holds((&self.app, &self.table), &records, request, &now) {
                break;
            }
        }
        if let Some(request) = chosen {
            work.request = request.clone();
        }
        work
    }

    fn within_steps(&self) -> bool {
        self.most_steps.is_none_or(|most| self.steps < most)
    }

    /// Everything a commit left that runs now, until none is left or the steps run out.
    fn settle(&mut self) -> Result<(), WillNotRun> {
        while self.within_steps() {
            let Some(work) = self.work.pop_front() else {
                return Ok(());
            };
            let work = self.taken(work);
            self.run(&work, false)?;
        }
        Ok(())
    }

    /// Each timer due by then fires, earliest first, with what it leaves run after it.
    fn advance_to(&mut self, until_ms: u64) -> Result<(), WillNotRun> {
        loop {
            let due = self
                .timers
                .iter()
                .filter(|(_, armed)| armed.due_ms <= until_ms)
                .min_by_key(|(_, armed)| armed.due_ms)
                .map(|(key, _)| key.clone());
            let Some(key) = due else {
                break;
            };
            if !self.within_steps() {
                break;
            }
            let Some(armed) = self.timers.remove(&key) else {
                break;
            };
            self.now_ms = self.now_ms.max(armed.due_ms);
            let fire = Work {
                request: armed.request,
                cause: Cause::TimerFire,
                sender: None,
                reply: None,
                candidates: Vec::new(),
            };
            self.run(&fire, false)?;
            self.settle()?;
        }
        self.now_ms = self.now_ms.max(until_ms);
        Ok(())
    }

    fn final_records(&self) -> Result<Json, WillNotRun> {
        let mut records = Vec::new();
        for records_of in self.actors.values() {
            for declared in &self.app.records {
                for id in records_of.ids_of(&declared.name) {
                    let Some(fields) = records_of.record(&declared.name, id) else {
                        continue;
                    };
                    let json = fields_to_json(Some(&self.app), &declared.name, &fields)
                        .map_err(|_| will_not("a record too large to write"))?;
                    records.push((record_name(&declared.name, id), json));
                }
            }
        }
        records.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(Json::Object(records))
    }

    fn pending(&self) -> Json {
        let mut pending: Vec<Json> = self
            .timers
            .iter()
            .map(|((actor, timer), armed)| {
                texts(&[
                    ("timer", said_text(timer.as_str())),
                    ("actor", said_text(actor)),
                    ("due_ms", Json::Number(Int::from_i128(i128::from(armed.due_ms)))),
                ])
            })
            .collect();
        pending.extend(self.work.iter().map(|work| {
            texts(&[
                ("cause", said_text(label(work.cause))),
                (
                    "record",
                    said_text(&record_name(&work.request.set, &work.request.record)),
                ),
                ("action", said_text(work.request.action.as_str())),
            ])
        }));
        pending.extend(self.left.iter().cloned());
        Json::Array(pending)
    }
}

/// The app's doors with each destination an oracle names reached at that oracle's url, its scheme, host and port, and its
/// path the destination's prefix, for the node's door a signed call goes through.
fn at_the_oracles(doors: &[Door], named: &BTreeMap<Name, Oracle>) -> Result<Vec<Door>, WillNotRun> {
    let mut reached = doors.to_vec();
    for door in &mut reached {
        let declared = match door {
            Door::Destination(declared) => declared,
            Door::Route(..) | Door::KeyHandle(..) | Door::Mark(..) => continue,
        };
        let streamed = match &declared.reach {
            Reach::Endpoint(Endpoint { streamed, .. }) => *streamed,
            Reach::ConnectionService { .. } => continue,
        };
        let Some(oracle) = named.get(&declared.name) else {
            continue;
        };
        let target = Target::parse(&oracle.url)
            .map_err(|_| will_not(format!("the oracle {}'s url is no url", declared.name.as_str())))?;
        let scheme = match target.scheme() {
            ClientScheme::Http => Scheme::Http,
            ClientScheme::Https => Scheme::Https,
        };
        let path = target.path_and_query().split('?').next().unwrap_or_default();
        declared.reach = Reach::Endpoint(Endpoint {
            scheme,
            host: target.host().into(),
            port: target.port(),
            path_prefix: path.into(),
            streamed,
        });
    }
    Ok(reached)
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
                Json::Null | Json::Bool(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => {
                    number(said, "budget")?
                }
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
            let open = OutsideConnections::default();
            let doors = at_the_oracles(&app.doors, &named)?;
            Replies::Asked(Box::new(Asking {
                client: Client::on_this_host(&trusted, &open),
                door: EgressDoor::new(
                    Client::on_this_host(&trusted, &open),
                    (&doors, &app.module_contracts),
                    &[],
                ),
                draws: None,
            }))
        }
    };
    Ok(Oracles {
        named,
        replies,
        doors: app.doors.clone(),
        heard: Vec::new(),
        lost: None,
    })
}

fn run(request_path: &str, journal: Option<&str>) -> Result<String, WillNotRun> {
    let request_text = read_text(request_path).map_err(|failure| will_not(format!("the request: {failure:?}")))?;
    let request = parse(request_text.as_bytes()).ok_or_else(|| will_not("the request is no JSON"))?;
    let bundle = text(&request, "bundle_hash")?;
    let (app, artefacts) = app_of(bundle, text(&request, "bundle")?)?;
    let host = ModuleHost::new().map_err(|why| will_not(format!("no module engine: {why:?}")))?;
    let oracles = oracles_of(&request, &app, journal)?;
    let modules = AppModules::load(&host, &app, &artefacts).map_err(|refused| {
        will_not(format!(
            "the module {} does not load: {:?}",
            refused.module.as_str(),
            refused.why
        ))
    })?;
    let mut grants = Vec::new();
    for grant in list(&request, "grants") {
        let role = Name::parse(text(grant, "role")?).map_err(|_| will_not("a grant names no role"))?;
        grants.push(HeldGrant {
            holder: OpaqueId::new(text(grant, "subject")?.to_string()),
            gives: Grantable::Role(RoleRef(role)),
        });
    }
    let door = Gate {
        cedar: CedarDoor::new(&app, POLICY_WORK.value()),
        authority: Authority::of(grants),
    };
    let limits = member(&request, "limits").cloned().unwrap_or(Json::Null);
    let mut world = World {
        table: TransitionTable::new(app.clone()),
        app,
        door,
        modules,
        oracles,
        actors: BTreeMap::new(),
        positions: BTreeMap::new(),
        timers: BTreeMap::new(),
        work: VecDeque::new(),
        left: Vec::new(),
        now_ms: number(&request, "clock_start_ms")?.unwrap_or(0),
        steps: 0,
        most_steps: number(&limits, "steps")?,
        outcomes: Vec::new(),
        journal: Vec::new(),
    };
    let mut moves = Vec::new();
    for one in list(&request, "moves") {
        let (set, record) = record_named(text(one, "record")?)?;
        let action = Name::parse(text(one, "action")?).map_err(|_| will_not("a move names no action"))?;
        let principal = principal_of(member(one, "principal").unwrap_or(&Json::Null))?;
        let at_ms = number(one, "at_ms")?.unwrap_or(world.now_ms);
        // The body as a route reads it, which the action's schema then reads (`input_of`, `move_of`).
        let input = match member(one, "input") {
            Some(Json::Object(fields)) => fields
                .iter()
                .map(|(key, value)| {
                    as_value(value.clone())
                        .map(|value| (key.clone(), value))
                        .ok_or_else(|| will_not(format!("the input {key} is no value")))
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) | None => Vec::new(),
        };
        moves.push((at_ms, request_of(&set, &action, &record, input, &principal)));
    }
    moves.sort_by_key(|(at_ms, _)| *at_ms);
    let mut last_ms = world.now_ms;
    for (at_ms, asked) in moves {
        world.advance_to(at_ms)?;
        let work = Work {
            request: asked,
            cause: Cause::Request,
            sender: None,
            reply: None,
            candidates: Vec::new(),
        };
        world.run(&work, true)?;
        world.settle()?;
        last_ms = last_ms.max(at_ms);
    }
    world.advance_to(number(&request, "run_until_ms")?.unwrap_or(last_ms))?;
    // The trace is what the run was asked, what it did and what it ended with, so two runs that differ in any of them hash
    // apart, and a replay of one hashes the same. Where the bundle and the oracles are reached is no part of it.
    let asked = texts(
        &["bundle_hash", "snapshot", "grants", "clock_start_ms", "seed", "moves"]
            .map(|key| (key, member(&request, key).cloned().unwrap_or(Json::Null))),
    );
    let final_records = world.final_records()?;
    let traced = texts(&[
        ("request", asked),
        (
            "journal",
            Json::Array(world.journal.iter().cloned().map(Json::Text).collect()),
        ),
        ("final_records", final_records.clone()),
    ]);
    let trace = sha256(
        written(&traced, DepthLeft::of(RECURSION))
            .ok_or_else(|| will_not("a trace too deep to write"))?
            .as_bytes(),
    );
    let response = texts(&[
        ("outcomes", Json::Array(world.outcomes.clone())),
        ("final_records", final_records),
        ("pending", world.pending()),
        ("trace_hash", said_text(&hex_of(&trace.0))),
        (
            "journal",
            Json::Array(world.journal.iter().cloned().map(Json::Text).collect()),
        ),
    ]);
    written(&response, DepthLeft::of(RECURSION)).ok_or_else(|| will_not("a response too deep to write"))
}

fn main() -> ExitCode {
    let args = arguments();
    let ran = match args.as_slice() {
        [command, request] if command == "run" => run(request, None),
        [command, request, journal] if command == "replay" => run(request, Some(journal)),
        _ => Err(will_not(
            "usage: temper-sim-app run <request.json> | temper-sim-app replay <request.json> <journal.jsonl>",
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
