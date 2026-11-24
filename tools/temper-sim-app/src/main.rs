//! `temper-sim-app run <request.json>`: one app's moves, run in memory on a virtual clock, as docs/app-sim/README.md says.
//!
//! Each move goes through what a node's actor machine runs for it, called here and copied from nowhere: the kernel's
//! [`move_of`] reads its input as the route's caller sent it, the kernel's [`asked_first`] asks the app's Cedar policy
//! before the step, the one step decides it ([`step`], [`step_on_message`]), and [`through_the_door`] asks the policy of
//! every record it wrote. A refusal is told as a node's caller hears it ([`of_move`]). What a commit leaves runs as the
//! node runs it (`crates/temper-kernel/src/commit/delivery.rs`): an intent on its own record, a message on its receiver
//! with the sender's record as its sender and how it ended back on the sender by the path it names, and a timer's fire at
//! its due time, an arming replacing the actor's earlier one of that name. Nothing leaves: an outside call is refused in
//! the outcome, and a module call, a grant and a message to another app are left pending, named.
//!
//! What it doesn't do yet: the read door's check of what a guard reads of other records, minted ids, oracles and their
//! journal (unit 3) and a snapshot read from a node (unit 4).

use std::collections::{BTreeMap, VecDeque};
use std::process::ExitCode;

use temper_api::json::{as_value, parse, written};
use temper_api::refusal::of_move;
use temper_io::{arguments, files_in, read_text, say};
use temper_ir::encoding::from_ir_bytes;
use temper_ir::hash::{hex_of, sha256};
use temper_ir::json::{Json, fields_to_json};
use temper_ir::kinds::App;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::{DepthLeft, POLICY_WORK, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::claims::actor_at_the_door;
use temper_kernel::commit::{MoveRequest, RefusedFor, asked_first, move_of};
use temper_kernel::policy::{Authority, HeldGrant, PolicyAnswer, PolicyDoor, PolicyRequest};
use temper_policy::CedarDoor;
use temper_step::authorized::{Authorized, NotAuthorized, PolicySide, WriteAsked, WriteRecord, through_the_door};
use temper_step::interpret::Planned;
use temper_step::one_move::{ActorRecords, Moved, StepOutcome, TransitionTable, step, step_on_message};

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
    Ok((set, OpaqueId::new(id.replace("''", "'"))))
}

fn record_name(set: &Name, id: &OpaqueId) -> String {
    format!("{}('{}')", set.as_str(), id.as_str().replace('\'', "''"))
}

/// Who a move runs as: the person the subject names, or with a `client_id` that program as an agent acting for them, of
/// the `agent_kind` named, as a node's door makes a caller (`caller.rs`, `found`). A node names a person by a keyed digest
/// of its issuer and subject, and an agent by one of its issuer and client id, which this program holds no key for, so
/// the subject and the client id stand for those ids here, in the grants too. The kind is the one the request names: on a
/// node, the binding the agent signs in under lists it.
fn principal_of(principal: &Json) -> Result<Principal, WillNotRun> {
    let person = OpaqueId::new(text(principal, "subject")?.to_string());
    let Some(Json::Text(client)) = member(principal, "client_id") else {
        return Ok(Principal::verified(CallerKind::Person, person, None));
    };
    let kind = match member(principal, "agent_kind") {
        Some(Json::Text(kind)) => Some(Name::parse(kind).map_err(|_| will_not(format!("{kind} is no agent kind")))?),
        Some(_) | None => None,
    };
    Ok(Principal::verified_agent(OpaqueId::new(client.clone()), person, kind))
}

fn time_of(ms: u64) -> Time {
    Time(Int::from_i128(i128::from(ms)))
}

fn ms_of(time: &Time) -> Option<u64> {
    time.0.to_decimal().parse().ok()
}

/// The app a verdict directory serves, read as a node reads it: the verdict this release loads, and the IR it stores.
fn app_of(bundle: &str, directory: &str) -> Result<App, WillNotRun> {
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
    let stored = verdict.stored.ok_or_else(|| will_not("the verdict stores no app"))?;
    from_ir_bytes::<App>(&stored, DepthLeft::of(RECURSION)).map_err(|why| will_not(format!("the stored app: {why:?}")))
}

// ---- the policy, as a node's door asks it ----

/// The app's Cedar door under the request's grants, as the kernel's `UnderPolicy` asks it of each record a move wrote.
struct Door {
    cedar: CedarDoor,
    authority: Authority,
}

impl PolicySide for Door {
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
    door: Door,
    /// Each actor's records, by the name a node's door gives the actor.
    actors: BTreeMap<String, ActorRecords>,
    positions: BTreeMap<String, u64>,
    timers: BTreeMap<(String, Name), Armed>,
    work: VecDeque<Work>,
    left: Vec<Json>,
    now_ms: u64,
    steps: u64,
    most_steps: u64,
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
                        });
                    }
                }
                Planned::ModuleCall { module, .. } => self.left.push(texts(&[
                    ("module_call", said_text(module.as_str())),
                    ("record", said_text(&record_name(&own, &request.record))),
                ])),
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
        Ok(())
    }

    /// Everything a commit left that runs now, until none is left or the steps run out.
    fn settle(&mut self) -> Result<(), WillNotRun> {
        while self.steps < self.most_steps {
            let Some(work) = self.work.pop_front() else {
                return Ok(());
            };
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
            if self.steps >= self.most_steps {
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

fn run(request_path: &str) -> Result<String, WillNotRun> {
    let request_text = read_text(request_path).map_err(|failure| will_not(format!("the request: {failure:?}")))?;
    let request = parse(request_text.as_bytes()).ok_or_else(|| will_not("the request is no JSON"))?;
    let bundle = text(&request, "bundle_hash")?;
    let app = app_of(bundle, text(&request, "bundle")?)?;
    let mut grants = Vec::new();
    for grant in list(&request, "grants") {
        let role = Name::parse(text(grant, "role")?).map_err(|_| will_not("a grant names no role"))?;
        grants.push(HeldGrant {
            holder: OpaqueId::new(text(grant, "subject")?.to_string()),
            gives: Grantable::Role(RoleRef(role)),
        });
    }
    let door = Door {
        cedar: CedarDoor::new(&app, POLICY_WORK.value()),
        authority: Authority::of(grants),
    };
    let limits = member(&request, "limits").cloned().unwrap_or(Json::Null);
    let mut world = World {
        table: TransitionTable::new(app.clone()),
        app,
        door,
        actors: BTreeMap::new(),
        positions: BTreeMap::new(),
        timers: BTreeMap::new(),
        work: VecDeque::new(),
        left: Vec::new(),
        now_ms: number(&request, "clock_start_ms")?.unwrap_or(0),
        steps: 0,
        most_steps: number(&limits, "steps")?.unwrap_or(10_000),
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
        };
        world.run(&work, true)?;
        world.settle()?;
        last_ms = last_ms.max(at_ms);
    }
    world.advance_to(number(&request, "run_until_ms")?.unwrap_or(last_ms))?;
    let trace = sha256(world.journal.join("\n").as_bytes());
    let response = texts(&[
        ("outcomes", Json::Array(world.outcomes.clone())),
        ("final_records", world.final_records()?),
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
        [command, request] if command == "run" => run(request),
        _ => Err(will_not("usage: temper-sim-app run <request.json>")),
    };
    match ran {
        Ok(response) => {
            say(&response);
            ExitCode::SUCCESS
        }
        Err(WillNotRun(why)) => {
            say(&format!("temper-sim-app: will not run: {why}"));
            ExitCode::from(2)
        }
    }
}
