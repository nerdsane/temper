//! `temper-sim-app run <request.json>`: one app's moves, run in memory on a virtual clock, as docs/app-sim/README.md says.
//!
//! Each move runs on temper-simulate's world, the one a node's simulation runs on (S-READ-10): what a node's actor machine
//! runs for it, and what a commit leaves run as the node runs it. Here every actor starts with no records, the grants are
//! the request's, and nothing leaves but a calling module's egress call to a destination the request names an oracle, within
//! the oracle's budget, and its reply is journaled, so `replay` answers it from the journal and calls nothing. To a
//! destination that names no signing module this program makes that call itself, as the module made it, at the oracle's
//! url. To one that names a signing module the call goes as a node's goes (`node_task::signed`): signed by the app's own
//! signer with the destination's keys, at the virtual clock's time and fresh random bytes, then through the node's
//! [`Egress`] over the app's destinations as its bundle declares them, so it goes only to the declared endpoint, and an
//! oracle whose url is elsewhere is refused it, with nothing sent. This program reads no vault and holds no key, so a
//! signed destination that lists a key is refused `no_key` here, with nothing sent. Any other egress call is refused, as is
//! an outside call, and a grant and a message to another app are left pending, named. Minted ids are not made yet.
//!
//! `temper-sim-app simulate`: one simulation request on standard input, its answer on standard output (S-READ-10,
//! docs/design/sim-anywhere.md section 8). A node's shell runs it as a process apart from serving (C-15), on a snapshot
//! the node read itself, and what it answers is `temper_simulate::answer`'s.

use std::collections::{BTreeMap, VecDeque};

use temper_api::json::{parse, written};
use temper_egress::authorities::Authorities;
use temper_egress::client::{Addresses, Bounds, Client, ClientError, OutsideConnections, Request, Target};
use temper_egress::effects::EgressCall;
use temper_egress::egress::{Egress, Outcome};
use temper_host::Jitter;
use temper_host::modules::artefacts_named;
use temper_io::listen::on_this_thread;
use temper_io::{ExitCode, arguments, files_in, read_bytes, read_text, run_for_bytes, say};
use temper_ir::built_from;
use temper_ir::encoding::read_stored;
use temper_ir::hash::{hex_of, sha256};
use temper_ir::json::{Json, base64_of, fields_to_json};
use temper_ir::kinds::App;
use temper_ir::kinds::integration::{Destination, Integration, Reach, Scheme};
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, MAX_EGRESS_REPLY, POLICY_WORK, RECURSION};
use temper_ir::values::{Name, OpaqueId};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::module_call::{EgressHeard, EgressReply, EgressRequest, ModuleEnded, egress_call_key};
use temper_kernel::policy::{Authority, HeldGrant};
use temper_kernel::read::UnderPolicy;
use temper_policy::CedarAuthorizer;
use temper_simulate::reply_of;
use temper_simulate::world::{
    Actors, CallAt, EgressReplies, Event, Grants, Shared, World, heard, input_values, label, member, number,
    record_name, record_named, request_of, said, texts,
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
    temper_simulate::world::text(json, key).ok_or_else(|| will_not(format!("the request has no text {key}")))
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

/// A caller as a node's authenticator makes one (caller.rs `found`): the person its issuer's subject is, and with a `client_id`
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
    let kind = temper_simulate::world::text(principal, "agent_kind")
        .map(|kind| Name::parse(kind).map_err(|_| will_not(format!("{kind} is no agent kind"))))
        .transpose()?;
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

/// A destination the request names an oracle: calls to it go to `url`, as many times as the request's `budget` says.
struct Oracle {
    url: String,
    calls_left: u64,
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
    /// The node's egress adapter over the app's destinations as its bundle declares them, for a call that is signed.
    egress: Egress,
    /// The fresh random bytes each signed call is handed, drawn as a node draws them, from a seed no one else holds:
    /// drawn from this machine at the first signed call.
    draws: Option<Jitter>,
}

struct Oracles {
    named: BTreeMap<Name, Oracle>,
    replies: Replies,
    /// The app's destinations, for where a call may go.
    integrations: Vec<Integration>,
    /// Why a replay can't go on: it asked for a reply its journal does not hold.
    lost: Option<String>,
}

impl EgressReplies for Oracles {
    /// The reply to one egress call of a calling module's run. A destination no oracle names is refused, as the egress adapter refuses
    /// what it may not send, and a call that asks for a key itself, as a module admitted under IR 18 or before does, sends
    /// nothing, as the kernel refuses it.
    fn module_call(&mut self, place: u32, request: &EgressRequest, at: &CallAt<'_>) -> EgressReply {
        let Some(oracle) = self.named.get_mut(&request.destination) else {
            return EgressReply::Refused;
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
                        EgressReply::Refused
                    }
                }
            }
            Replies::Asked(_) if !request.old_form_keys.is_empty() => EgressReply::KeyWithoutMiddleware,
            Replies::Asked(_) if oracle.calls_left == 0 => EgressReply::Refused,
            Replies::Asked(asking) => {
                oracle.calls_left = oracle.calls_left.saturating_sub(1);
                asking.sent(oracle, &self.integrations, (place, request), at)
            }
        }
    }

    fn outside_call(&mut self, _destination: &Name) -> EgressReply {
        EgressReply::Refused
    }
}

fn reply_json(reply: &EgressReply) -> Json {
    match reply {
        EgressReply::Answered { status, headers, body } => {
            let headers = headers
                .iter()
                .map(|(name, value)| Json::Array(vec![said(name), said(value)]))
                .collect();
            texts(vec![(
                "answered",
                texts(vec![
                    ("status", number(u64::from(*status))),
                    ("headers", Json::Array(headers)),
                    // Its body as the text it is when it is text, so the journal reads as the request writes it.
                    match std::str::from_utf8(body) {
                        Ok(text) => ("body", said(text)),
                        Err(_) => ("body_base64", said(&base64_of(body))),
                    },
                ]),
            )])
        }
        EgressReply::Failed { status } => texts(vec![("failed", texts(vec![("status", number(u64::from(*status)))]))]),
        EgressReply::Refused => said("refused"),
        EgressReply::KeyWithoutMiddleware => said("key_without_middleware"),
        EgressReply::Unknown => said("unknown"),
        EgressReply::TooLarge { status, bytes } => texts(vec![(
            "too_large",
            texts(vec![("status", number(u64::from(*status))), ("bytes", number(*bytes))]),
        )]),
    }
}

/// The destination of this name the app declares.
fn destination_named<'a>(integrations: &'a [Integration], name: &Name) -> Option<&'a Destination> {
    integrations.iter().find_map(|integration| match integration {
        Integration::Destination(declared) if declared.name == *name => Some(declared),
        Integration::Destination(..) | Integration::Route(..) | Integration::KeyHandle(..) | Integration::Mark(..) => {
            None
        }
    })
}

/// Where the app declares a destination, as a URL below its path prefix: an oracle's default.
fn declared_url(integrations: &[Integration], destination: &Name) -> Option<String> {
    match &destination_named(integrations, destination)?.reach {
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
    }
}

/// How a call through an egress adapter ended, as the node's egress adapter tells a module ([`EgressCall::module_hears`]).
fn as_a_module_hears(outcome: Outcome) -> EgressReply {
    let heard: EgressHeard = EgressCall::module_hears(Some(outcome));
    heard.as_the_module_reads_it()
}

impl Asking {
    /// One egress call sent to its oracle: signed and through the node's egress adapter when its destination names a signing
    /// module, and as the module made it by this program's own client when it names none. The egress sends a signed call
    /// only to the host the bundle declares, so an oracle elsewhere can't take one: it is refused, with nothing sent.
    fn sent(
        &mut self,
        oracle: &Oracle,
        integrations: &[Integration],
        (place, request): (u32, &EgressRequest),
        at: &CallAt<'_>,
    ) -> EgressReply {
        let declared = destination_named(integrations, &request.destination);
        match declared.and_then(|declared| Some((declared, declared.middleware.as_ref()?))) {
            Some(_) if declared_url(integrations, &request.destination).as_deref() != Some(oracle.url.as_str()) => {
                EgressReply::Refused
            }
            Some(signing) => self.signed(signing, (place, request), at),
            None => sent_as_made(&self.client, oracle, request),
        }
    }

    /// A call to a destination that names a signing module, as a node sends one (`node_task::signed`): the module's own
    /// call under the run's key and its place, signed by the app's signer of that name with the destination's keys, at
    /// the virtual clock's time and fresh random bytes, then through the node's egress adapter, which checks the signer and its
    /// keys, signs it, walks its hops and scrubs the reply. This program reads no vault, so it hands no key's value: a
    /// destination that lists a key is refused `no_key` with nothing sent, as a node's call missing one is. An app with no
    /// signer of that name sends it unsigned, and the egress adapter refuses it.
    fn signed(
        &mut self,
        (declared, module): (&Destination, &Name),
        (place, request): (u32, &EgressRequest),
        at: &CallAt<'_>,
    ) -> EgressReply {
        let Ok(key) = egress_call_key(at.run, place) else {
            return EgressReply::Failed { status: 0 };
        };
        let Some(call) = EgressCall::of_module_call(request, &key) else {
            return EgressReply::Refused;
        };
        let call = match at.modules.signer(module) {
            Some(signer) => {
                let call = call.signed_by(signer, &declared.keys);
                // With nothing to draw the send's random bytes from, nothing is sent: a failure with no status, as a
                // node's call that can't go yet is.
                let Some(random) = self.fresh() else {
                    return EgressReply::Failed { status: 0 };
                };
                call.sent_at(at.now_ms, &random)
            }
            None => call,
        };
        as_a_module_hears(on_this_thread(call.through(&self.egress)))
    }

    /// The next fresh random bytes, as a node draws them ([`Jitter`]): from a seed this machine drew at the first signed
    /// call, which nothing journals, and how many draws came before.
    fn fresh(&mut self) -> Option<Vec<u8>> {
        if self.draws.is_none() {
            let asked = ["-c", "32", "/dev/urandom"].map(str::to_owned);
            let drawn = run_for_bytes("head", &asked)
                .ok()
                .filter(|drawn| drawn.code == Some(0))?;
            self.draws = Some(Jitter::from_seed(drawn.output.as_slice().try_into().ok()?));
        }
        let draws = self.draws.as_ref()?;
        Some(draws.drawn().to_vec())
    }
}

/// One egress call to a destination that names no signing module, sent to its oracle by this program's own client as the
/// module made it, and how it ended as the node's egress adapter tells a module. The oracle is the request's own endpoint, so any
/// address may be reached.
fn sent_as_made(client: &Client, oracle: &Oracle, request: &EgressRequest) -> EgressReply {
    let url = format!("{}{}", oracle.url, request.path.trim_start_matches('/'));
    let Ok(target) = Target::parse(&url) else {
        return EgressReply::Refused;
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
        reply: MAX_EGRESS_REPLY,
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

/// The oracles the request names, each `{"budget": n, "url": "..."}` or just its budget, answered by themselves or, for a
/// replay, by `journal`'s oracle lines in their order. A run with oracles reaches https ones under the authorities in the
/// request's `authorities` file, or this host's usual bundle.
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
                Some(_) | None => declared_url(&app.integrations, &name).ok_or_else(|| {
                    will_not(format!("the oracle {destination} has no url and the app declares none"))
                })?,
            };
            named.insert(name, Oracle { url, calls_left });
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
            Replies::Asked(Box::new(Asking {
                client: Client::on_this_host(&trusted, &open),
                egress: Egress::new(
                    Client::on_this_host(&trusted, &open),
                    (&app.integrations, &app.module_contracts),
                    &[],
                ),
                draws: None,
            }))
        }
    };
    Ok(Oracles {
        named,
        replies,
        integrations: app.integrations.clone(),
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
            // The app runner's moves name no one by subject, so the route refuses none of them.
            Event::Intercepted { .. } => continue,
            Event::ModuleCall { module, record, ended } => vec![
                ("module_call", said(module.as_str())),
                ("record", said(&record_name(&record.0, &record.1))),
                ("ended", said(&ended_word(ended.as_ref()))),
            ],
            Event::Egress {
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
    let authorizer = UnderPolicy::of(
        Box::new(CedarAuthorizer::new(&app, POLICY_WORK.value())),
        Authority::default(),
    );
    // The request's `limits.steps`, or none: a run with no bound goes on until nothing is left to do.
    let steps = whole(member(&request, "limits").unwrap_or(&Json::Null), "steps")?;
    let mut world = World::new(&shared, authorizer, steps.unwrap_or(u64::MAX), oracles);
    let mut moves = Vec::new();
    for (place, one) in list(&request, "moves").iter().enumerate() {
        let (set, record) = record_named(text(one, "record")?).map_err(|why| will_not(why.0))?;
        let action = Name::parse(text(one, "action")?).map_err(|_| will_not("a move names no action"))?;
        let principal = principal_of(member(one, "principal").unwrap_or(&Json::Null))?;
        let at_ms = whole(one, "at_ms")?.unwrap_or(start_ms);
        // The body as a route reads it, which the action's schema then reads (`input_of`, `move_of`).
        let given = member(one, "input").cloned().unwrap_or(Json::Null);
        let input = match &given {
            Json::Object(fields) => input_values(fields).map_err(|why| will_not(why.0))?,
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
        world.ask(at_ms.saturating_sub(start_ms), asked, (given, place));
        last_ms = last_ms.max(at_ms);
    }
    let until_ms = whole(&request, "run_until_ms")?.unwrap_or(last_ms);
    world.finish(until_ms.saturating_sub(start_ms));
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
