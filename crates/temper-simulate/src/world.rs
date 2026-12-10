//! One run of a simulation: the moves asked, on a virtual clock, through what a node's actor machine runs for each, and
//! what a commit leaves, run as the node runs it. Each move goes through the kernel's [`move_of`], the policy's
//! [`asked_first`], the read authorizer's check of what its guard reads ([`guard_may_read`]), the one step ([`step`],
//! [`step_on_message`]) and [`authorize`], called here and copied from nowhere; a refusal is told as a node's
//! caller hears it ([`heard`]). What a commit leaves runs as `crates/temper-kernel/src/commit/delivery.rs` runs it:
//! intents before messages, a message's end back on its sender by the path it names, makes, timers by due time, and a
//! module call by temper-wasm's [`AppModules::run`], its answer coming to the first move its spec names whose guard holds
//! ([`guard_holds`]). Nothing leaves: a module's egress call and an outside call hear what the run's [`EgressReplies`] say,
//! for a node's simulation the request's stated reply for its destination, in order, or `refused`, and for the app
//! runner (`temper-sim-app run`) its oracles. A grant, a move to another app, a give-up and a minted make are named in
//! what is left, never guessed. A move that reaches an actor the request did not carry is not run: that actor is named,
//! and the route asks again with it. What a run did is one log of [`Event`]s, which each program writes its answer from.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::future::poll_fn;
use std::pin::pin;
use std::sync::mpsc;
use std::task::{Context, Poll, Waker};

pub use temper_api::drawn::record_named;
use temper_api::json::{as_value, parse};
use temper_api::refusal::of_move;
use temper_ir::errors::NotSimulable;
use temper_ir::hash::hex_of;
use temper_ir::json::{Json, fields_to_json};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{ModulePaths, OutcomePaths};
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::{actor_name_of, root_of};
use temper_kernel::commit::{MoveRequest, RefusedFor, asked_first, guard_holds, move_of};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::module_call::{EgressReply, EgressRequest, ModuleEnded, RunStopped, answer_as_input};
use temper_kernel::policy::{Authority, Authorizer, PolicyAnswer};
use temper_kernel::read::{GuardRead, ReadAt, UnderPolicy, guard_may_read_in_a_simulation, read_of_a_simulation};
use temper_step::authorized::{NotAuthorized, authorize};
use temper_step::interpret::Planned;
use temper_step::one_move::{ActorRecords, Moved, StepOutcome, TransitionTable, step, step_on_message};
use temper_wasm::{AppModules, ModuleEgress};

/// One actor as the run holds it: its records, and the position of its log they stand at, none for no log yet.
#[derive(Clone)]
pub struct Held {
    pub records: ActorRecords,
    pub position: Option<u64>,
}

/// What every run of one request shares: the app, its policy and modules, and the actors it starts from.
pub struct Shared<'a> {
    pub app: &'a App,
    pub table: &'a TransitionTable,
    pub modules: Option<&'a AppModules>,
    pub grants: Grants<'a>,
    pub actors: Actors<'a>,
    /// The route's clock: a move's `at_ms` counts from here.
    pub now_ms: u64,
}

/// The grants a run decides under: what the node adopted, as they stand at each move's time, or a fixed set.
pub enum Grants<'a> {
    Adopted(&'a AdoptedGrants),
    Fixed(&'a Authority),
}

/// Where a run's actors start: each as the node read it, whole, at its position, or every one with no records yet.
pub enum Actors<'a> {
    Read(&'a BTreeMap<String, Held>),
    Fresh,
}

/// Where a calling module's egress call is made: the app's modules, whose signer signs a call to a destination that names
/// one, the virtual clock's time, and the run's own key, as its stored key names it on a node.
pub struct CallAt<'a> {
    pub modules: &'a AppModules,
    pub now_ms: u64,
    pub run: &'a str,
}

/// What an egress call hears, since nothing leaves a run: a calling module's, at its place in the module's run, and an
/// outside call's.
pub trait EgressReplies {
    fn module_call(&mut self, place: u32, request: &EgressRequest, at: &CallAt<'_>) -> EgressReply;
    fn outside_call(&mut self, destination: &Name) -> EgressReply;
}

/// The replies a request states, by destination, in order: a call past them, or to a destination with none, is refused.
pub struct Stated(pub BTreeMap<Name, VecDeque<EgressReply>>);

impl Stated {
    fn next(&mut self, destination: &Name) -> EgressReply {
        self.0
            .get_mut(destination)
            .and_then(VecDeque::pop_front)
            .unwrap_or(EgressReply::Refused)
    }
}

impl EgressReplies for Stated {
    fn module_call(&mut self, _place: u32, request: &EgressRequest, _at: &CallAt<'_>) -> EgressReply {
        self.next(&request.destination)
    }

    fn outside_call(&mut self, destination: &Name) -> EgressReply {
        self.next(destination)
    }
}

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

/// What a run did, in its order.
pub enum Event {
    /// One move decided: its step, the clock it ran at, why it ran, its record and action, for an asked move the input
    /// it was asked with and its place in the request, and how it ended.
    Moved {
        step: u64,
        now_ms: u64,
        cause: Cause,
        record: (Name, OpaqueId),
        action: Name,
        asked: Option<(Json, usize)>,
        ended: Result<(), RefusedFor>,
    },
    /// One module call a commit left, and how it ended: none for a run told not to go on.
    ModuleCall {
        module: Name,
        record: (Name, OpaqueId),
        ended: Option<ModuleEnded>,
    },
    /// One asked move the route refused before any step, as a move route refuses it: one of its own subjects, which its
    /// draw gave, names no one the route found (`temper_api::subject_named`). It takes no step and touches no record.
    Intercepted {
        now_ms: u64,
        record: (Name, OpaqueId),
        action: Name,
        asked: (Json, usize),
        code: &'static str,
    },
    /// One egress call of a calling module's run, at its place in the run, by its destination and digest, and its reply.
    Egress {
        place: u32,
        destination: Name,
        digest: String,
        reply: EgressReply,
    },
}

/// What was left at the end, and the record it names if it names one.
#[derive(Clone)]
pub struct Left {
    pub line: Json,
    pub record: Option<(Name, OpaqueId)>,
}

/// Why a move was not run: the step and the policy refused it, or it reached an actor the request did not carry.
enum Stopped {
    Refused(RefusedFor),
    Unreached,
}

pub struct World<'a, R> {
    shared: &'a Shared<'a>,
    authorizer: Option<UnderPolicy>,
    /// Each actor the run reached, as it stands now.
    actors: BTreeMap<String, Held>,
    /// Each arming, by its actor, the record that armed it and the timer's name: a timer is "fire action A on record R
    /// at time T" (S-WORK-01), so a child's arming never takes the place of a sibling's of the same timer. A timer is
    /// declared on one record type, so the id and the name say which record.
    timers: BTreeMap<(String, OpaqueId, Name), Armed>,
    work: VecDeque<Work>,
    left: Vec<Left>,
    pub replies: R,
    now_ms: u64,
    steps: u64,
    most_steps: u64,
    pub events: Vec<Event>,
    /// Each record a move of the run wrote or was asked of, which the answer shows if its caller may read it.
    pub touched: BTreeSet<(Name, OpaqueId)>,
    /// Each actor the run read, with its root record as a route names it, which the answer names with the position it
    /// was read at, none for a fresh actor or one with no log yet.
    pub read: BTreeMap<String, (String, Option<u64>)>,
    /// Each actor a move reached that the request did not carry.
    pub unreached: BTreeSet<String>,
}

pub fn time_of(ms: u64) -> Time {
    Time(Int::from_i128(i128::from(ms)))
}

fn ms_of(time: &Time) -> Option<u64> {
    time.0.to_decimal().parse().ok()
}

pub fn number(value: u64) -> Json {
    Json::Number(Int::from_i128(i128::from(value)))
}

pub fn texts(pairs: Vec<(&str, Json)>) -> Json {
    Json::Object(pairs.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

pub fn said(text: &str) -> Json {
    Json::Text(text.to_owned())
}

/// A refusal as a node's caller hears it ([`of_move`]): its status and its body.
pub fn heard(refused: &RefusedFor) -> (u64, Json) {
    let answer = of_move(refused, None);
    (u64::from(answer.status), parse(&answer.body).unwrap_or(Json::Null))
}

pub fn record_name(set: &Name, id: &OpaqueId) -> String {
    format!("{}('{}')", set.as_str(), id.as_str())
}

pub fn label(cause: Cause) -> &'static str {
    match cause {
        Cause::Request => "request",
        Cause::TimerFire => "timer",
        Cause::IntentDelivery => "intent",
        Cause::Message => "message",
        Cause::ModuleAnswer => "module_answer",
        Cause::EffectAnswer => "outside_answer",
    }
}

pub fn request_of(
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
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
}

/// An asked move's input as a route reads its body, which the action's schema then reads (`input_of`, `move_of`).
///
/// # Errors
///
/// Which input is no value.
pub fn input_values(fields: &[(String, Json)]) -> Result<Vec<(String, Value)>, NotSimulable> {
    let mut values = Vec::new();
    for (key, value) in fields {
        values.push((
            key.clone(),
            as_value(value.clone()).ok_or_else(|| format!("the input {key} is no value"))?,
        ));
    }
    Ok(values)
}

fn typed(input: &BTreeMap<Name, Value>) -> Vec<(String, Value)> {
    input
        .iter()
        .map(|(key, value)| (key.as_str().to_owned(), value.clone()))
        .collect()
}

fn work_of(request: MoveRequest, cause: Cause) -> Work {
    Work {
        request,
        cause,
        sender: None,
        reply: None,
        candidates: Vec::new(),
    }
}

/// The id of every record of this type the actor holds, but the move's own: what a guard that reads the table is
/// checked against.
fn others_of_type(held: &Held, table: &Name, (own_type, own): (&Name, &OpaqueId)) -> Vec<OpaqueId> {
    let ids = held.records.ids_of(table);
    ids.filter(|id| table != own_type || *id != own).cloned().collect()
}

impl<'a, R: EgressReplies> World<'a, R> {
    pub fn new(shared: &'a Shared<'a>, authorizer: UnderPolicy, most_steps: u64, replies: R) -> Self {
        Self {
            shared,
            authorizer: Some(authorizer),
            actors: BTreeMap::new(),
            timers: BTreeMap::new(),
            work: VecDeque::new(),
            left: Vec::new(),
            replies,
            now_ms: shared.now_ms,
            steps: 0,
            most_steps,
            events: Vec::new(),
            touched: BTreeSet::new(),
            read: BTreeMap::new(),
            unreached: BTreeSet::new(),
        }
    }

    /// The actor as the run holds it now, read from the snapshot the first time the run reaches it.
    fn reached(&mut self, actor: &str, (set, id): (&Name, &OpaqueId)) -> Option<&Held> {
        let shared = self.shared;
        if !self.actors.contains_key(actor) {
            let held = match shared.actors {
                Actors::Read(read) => read.get(actor).cloned(),
                Actors::Fresh => Some(Held {
                    records: ActorRecords::default(),
                    position: None,
                }),
            };
            let Some(held) = held else {
                self.unreached.insert(actor.to_owned());
                return None;
            };
            let (root, root_id) = root_of(shared.app, set, id);
            self.read
                .insert(actor.to_owned(), (record_name(root, &root_id), held.position));
            self.actors.insert(actor.to_owned(), held);
        }
        self.actors.get(actor)
    }

    /// The authorizer, deciding under the grants as they stand at this time, as a node decides a move at its commit's time.
    fn policy_at(&mut self, now: &Time) -> Option<&UnderPolicy> {
        let authority = match self.shared.grants {
            Grants::Adopted(adopted) => adopted.authority_at(now),
            Grants::Fixed(fixed) => fixed.clone(),
        };
        let authorizer = self.authorizer.take()?.under(authority);
        self.authorizer = Some(authorizer);
        self.authorizer.as_ref()
    }

    /// One asked move at its time, with everything it leaves that runs then.
    pub fn ask(&mut self, at_ms: u64, request: MoveRequest, (input, place): (Json, usize)) {
        self.advance_to(self.shared.now_ms.saturating_add(at_ms));
        if !self.within_steps() {
            return;
        }
        self.run(&work_of(request, Cause::Request), Some((input, place)));
        self.settle();
    }

    /// One asked move at its time that the route refuses, by this code, before it reaches its step.
    pub fn refuse_intercepted(&mut self, at_ms: u64, request: &MoveRequest, asked: (Json, usize), code: &'static str) {
        self.advance_to(self.shared.now_ms.saturating_add(at_ms));
        self.events.push(Event::Intercepted {
            now_ms: self.now_ms,
            record: (request.set.clone(), request.record.clone()),
            action: request.action.clone(),
            asked,
            code,
        });
    }

    /// The rest of the run: each timer due by this offset fires.
    pub fn finish(&mut self, until_ms: u64) {
        self.advance_to(self.shared.now_ms.saturating_add(until_ms));
    }

    /// One move, decided as a node's actor machine decides it (`MoveMachine::decide`), and on a commit what it left.
    fn run(&mut self, work: &Work, asked: Option<(Json, usize)>) {
        let request = &work.request;
        let ended = match self.decide(work) {
            Err(Stopped::Unreached) => return,
            Err(Stopped::Refused(refused)) => Err(refused),
            Ok(moved) => {
                for (record, id) in moved.written() {
                    if let Value::Id { id, .. } = id {
                        self.touched.insert((record.clone(), id.clone()));
                    }
                }
                self.leave(work, &moved);
                Ok(())
            }
        };
        self.steps = self.steps.saturating_add(1);
        if asked.is_some() {
            self.touched.insert((request.set.clone(), request.record.clone()));
        }
        let applied = ended.is_ok();
        let found_there = matches!(ended, Err(RefusedFor::RecordExists));
        self.events.push(Event::Moved {
            step: self.steps,
            now_ms: self.now_ms,
            cause: work.cause,
            record: (request.set.clone(), request.record.clone()),
            action: request.action.clone(),
            asked,
            ended,
        });
        // How a delivered message ended goes back on its sender by the path it names, as one more move there. A make if
        // missing that finds its record is told it is there and goes back by its applied path (decision 146).
        if let Some(reply) = &work.reply {
            let path = if applied || (reply.if_missing && found_there) {
                &reply.paths.applied
            } else {
                &reply.paths.refused
            };
            if let Some(action) = path {
                let back = request_of(&reply.set, action, &reply.record, Vec::new(), &request.principal);
                self.work.push_back(work_of(back, Cause::Message));
            }
        }
    }

    fn decide(&mut self, work: &Work) -> Result<Moved, Stopped> {
        let request = &work.request;
        let now = time_of(self.now_ms);
        let refused = |why: RefusedFor| Stopped::Refused(why);
        let under = self.policy_at(&now).ok_or_else(|| {
            refused(RefusedFor::EngineError {
                why: "no policy door".to_owned(),
            })
        })?;
        if !under.authority().lets_act(&request.principal) {
            return Err(refused(RefusedFor::PolicyRefused));
        }
        let (app, table) = (self.shared.app, self.shared.table);
        let declared = app
            .action(&request.set, &request.action)
            .ok_or(Stopped::Refused(RefusedFor::UndeclaredAction))?;
        let one = move_of(app, request, declared, work.cause, &now).map_err(|why| {
            Stopped::Refused(RefusedFor::BadInput {
                why: format!("{why:?}"),
            })
        })?;
        let actor = actor_name_of(app, &declared.record, &request.record);
        let held = self
            .reached(&actor, (&declared.record, &request.record))
            .cloned()
            .ok_or(Stopped::Unreached)?;
        let under = self.authorizer.as_ref().ok_or_else(|| {
            refused(RefusedFor::EngineError {
                why: "no authorizer".to_owned(),
            })
        })?;
        let stands = held.records.record(&declared.record, &request.record);
        let authorizer: &dyn Authorizer = under.authorizer();
        let first = asked_first(
            table,
            (authorizer, under.authority()),
            (declared, &one, &held.records, stands.as_ref()),
            |authorizer, asked| authorizer.decide(asked),
            |said| *said == PolicyAnswer::Permit,
        );
        match first {
            PolicyAnswer::Permit => {}
            PolicyAnswer::Refuse => return Err(refused(RefusedFor::PolicyRefused)),
            PolicyAnswer::EngineError { why } => return Err(refused(RefusedFor::EngineError { why })),
        }
        // What its guard reads of the actor's other records, for the move's caller, before the guard runs (S-READ-01).
        let others = |of: &Name| others_of_type(&held, of, (&declared.record, &one.record));
        let at = ReadAt {
            cause: one.cause,
            now: &one.now,
        };
        let records = (&held.records, held.position.unwrap_or(0));
        match guard_may_read_in_a_simulation(&declared.guard, records, others, &one.principal, at, under) {
            GuardRead::Allowed => {}
            GuardRead::Refused => return Err(refused(RefusedFor::PolicyRefused)),
            GuardRead::Undecided { why } => return Err(refused(RefusedFor::EngineError { why })),
        }
        let outcome = match &work.sender {
            Some(sender) => step_on_message(table, &held.records, &one, sender),
            None => step(table, &held.records, &one),
        };
        let moved = match outcome {
            StepOutcome::Refused(stopped) => return Err(refused(stopped.refusal.into())),
            StepOutcome::Applied(moved) => moved,
        };
        // A timer due at a time the seam can't hold refuses the move (`timer_changes`).
        for follow_on in moved.follow_ons() {
            if let Planned::ArmTimer { timer, at, .. } = follow_on {
                let due = if let Value::Time(due) = at { ms_of(due) } else { None };
                if due.is_none() {
                    return Err(refused(RefusedFor::EffectCannotApply { effect: timer.clone() }));
                }
            }
        }
        // The position the next commit of this actor fills.
        let position = held.position.map_or(0, |position| position.saturating_add(1));
        let authorized = authorize(moved, &held.records, &one, position, under).map_err(|stopped| match stopped {
            NotAuthorized::Refused => refused(RefusedFor::PolicyRefused),
            NotAuthorized::Undecided { why } => refused(RefusedFor::EngineError { why }),
        })?;
        let moved = authorized.into_moved();
        let next = Held {
            records: moved.next_records().clone(),
            position: Some(position),
        };
        self.actors.insert(actor, next);
        Ok(moved)
    }

    /// What a commit left that this does not run, named by the record whose move left it.
    fn left_over(&mut self, mut line: Vec<(&str, Json)>, (own, id): (&Name, &OpaqueId)) {
        line.push(("record", said(&record_name(own, id))));
        self.left.push(Left {
            line: texts(line),
            record: Some((own.clone(), id.clone())),
        });
    }

    /// What a commit left: intents and messages to run next, in its order, and its timers armed or cancelled.
    fn leave(&mut self, work: &Work, moved: &Moved) {
        let request = &work.request;
        let Some(declared) = self.shared.app.action(&request.set, &request.action) else {
            return;
        };
        let own = declared.record.clone();
        let here = (&own, &request.record);
        let actor = actor_name_of(self.shared.app, &own, &request.record);
        let principal = &request.principal;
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
                    let request = request_of(&set, action, &record, typed(input), principal);
                    intents.push(work_of(request, Cause::IntentDelivery));
                }
                Planned::Message {
                    action,
                    to,
                    input,
                    paths,
                }
                | Planned::Make {
                    action,
                    to,
                    input,
                    paths,
                    ..
                } => {
                    let Value::Id { record: set, id } = to else {
                        self.left.push(Left {
                            line: texts(vec![("message", said(action.as_str())), ("to", said("no record"))]),
                            record: Some((own.clone(), request.record.clone())),
                        });
                        continue;
                    };
                    messages.push(Work {
                        request: request_of(set, action, id, typed(input), principal),
                        cause: Cause::Message,
                        sender: Some(Value::Id {
                            record: own.clone(),
                            id: request.record.clone(),
                        }),
                        reply: Some(Reply {
                            set: own.clone(),
                            record: request.record.clone(),
                            paths: paths.clone(),
                            if_missing: matches!(follow_on, Planned::Make { if_missing: true, .. }),
                        }),
                        candidates: Vec::new(),
                    });
                }
                Planned::ArmTimer { timer, at, input } => {
                    let (Some(declared), Value::Time(due)) = (self.shared.app.timer(timer), at) else {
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
                    self.timers.insert(
                        (actor.clone(), request.record.clone(), timer.clone()),
                        Armed { due_ms, request: fires },
                    );
                }
                Planned::CancelTimer { timer } => {
                    self.timers
                        .remove(&(actor.clone(), request.record.clone(), timer.clone()));
                }
                Planned::OutsideCall { destination, paths, .. } => {
                    // Nothing leaves (S-DOOR-12). A call with no stated reply, or one stated refused, is refused by the
                    // path that names it; any other stated reply is left named, as what this does not run.
                    match self.replies.outside_call(destination) {
                        EgressReply::Refused => {
                            if let Some(action) = &paths.refused {
                                let refused = request_of(&own, action, &request.record, Vec::new(), principal);
                                messages.push(work_of(refused, Cause::EffectAnswer));
                            }
                        }
                        EgressReply::Answered { .. }
                        | EgressReply::Failed { .. }
                        | EgressReply::Unknown
                        | EgressReply::TooLarge { .. }
                        | EgressReply::KeyWithoutMiddleware => {
                            self.left_over(vec![("outside_call", said(destination.as_str()))], here);
                        }
                    }
                }
                Planned::ModuleCall { module, input, paths } => {
                    let run = format!("{}/{}", record_name(&own, &request.record), module.as_str());
                    let ended = self.run_module(&run, module, input);
                    self.events.push(Event::ModuleCall {
                        module: module.clone(),
                        record: (own.clone(), request.record.clone()),
                        ended: ended.clone(),
                    });
                    let candidates: Vec<MoveRequest> = Self::candidates(paths, ended.as_ref())
                        .iter()
                        .map(|action| {
                            let answer = match &ended {
                                Some(ModuleEnded::Answered(Some(answer))) => {
                                    answer_as_input(self.shared.app.action(&own, action), answer)
                                }
                                Some(
                                    ModuleEnded::Answered(None) | ModuleEnded::Failed(_) | ModuleEnded::Refused(_),
                                )
                                | None => Vec::new(),
                            };
                            request_of(&own, action, &request.record, answer, principal)
                        })
                        .collect();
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
                Planned::Grant { .. } => self.left_over(vec![("grant", said("not run here"))], here),
                Planned::ToOtherApp { alias, action, .. } => self.left_over(
                    vec![
                        ("to_other_app", said(alias.as_str())),
                        ("action", said(action.as_str())),
                    ],
                    here,
                ),
                Planned::GiveUp { .. } => self.left_over(vec![("give_up", said("not run here"))], here),
                Planned::MakeMinted { record, action, .. } => self.left_over(
                    vec![
                        ("make_minted", said(record.as_str())),
                        ("action", said(action.as_str())),
                    ],
                    here,
                ),
            }
        }
        // An intent runs before any message is sent (`run_work`).
        self.work.extend(intents);
        self.work.extend(messages);
        self.work.extend(answers);
    }

    /// One call of an app's module on the input its asking move stored, run as a node runs it ([`AppModules::run`]). As a
    /// node's request handler asks its actor, the run asks this world: each egress call goes over a channel with one of its own for the
    /// reply, and the world answers it between polls of the run, from its replies. None is a run told not to go on. `run`
    /// names the run, as its stored key does on a node.
    fn run_module(&mut self, run: &str, module: &Name, input: &Value) -> Option<ModuleEnded> {
        let modules = self.shared.modules?;
        let (asking, asks) = mpsc::channel::<(u32, EgressRequest, mpsc::Sender<EgressReply>)>();
        let egress: ModuleEgress = Box::new(move |place, request, _ran| {
            let (replying, reply) = mpsc::channel();
            let sent = asking.send((place, request, replying));
            Box::pin(poll_fn(move |_| match (&sent, reply.try_recv()) {
                (Ok(()), Ok(answer)) => Poll::Ready(Ok(answer)),
                (Ok(()), Err(mpsc::TryRecvError::Empty)) => Poll::Pending,
                (Err(_), _) | (Ok(()), Err(mpsc::TryRecvError::Disconnected)) => Poll::Ready(Err(RunStopped)),
            }))
        });
        let mut running = pin!(modules.run(module, input, egress));
        let mut turn = Context::from_waker(Waker::noop());
        let ran = loop {
            if let Poll::Ready(ran) = running.as_mut().poll(&mut turn) {
                break ran;
            }
            while let Ok((place, request, replying)) = asks.try_recv() {
                let at = CallAt {
                    modules,
                    now_ms: self.now_ms,
                    run,
                };
                let reply = self.replies.module_call(place, &request, &at);
                self.events.push(Event::Egress {
                    place,
                    destination: request.destination.clone(),
                    digest: hex_of(&request.digest()),
                    reply: reply.clone(),
                });
                drop(replying.send(reply));
            }
        };
        ran.ok().map(|(ended, _ran)| ended)
    }

    /// The moves a module's spec names for how its call ended (S-MODULE-06): none for no answer or a run that stopped.
    fn candidates<'p>(paths: &'p ModulePaths, ended: Option<&ModuleEnded>) -> &'p [Name] {
        match ended {
            Some(ModuleEnded::Answered(Some(_))) => &paths.applied,
            Some(ModuleEnded::Failed(_)) => &paths.failed,
            Some(ModuleEnded::Refused(_)) => &paths.refused,
            Some(ModuleEnded::Answered(None)) | None => &[],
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
                .shared
                .app
                .action(&request.set, &request.action)
                .map(|declared| actor_name_of(self.shared.app, &declared.record, &request.record));
            let records = actor
                .and_then(|actor| self.actors.get(&actor))
                .map(|held| held.records.clone())
                .unwrap_or_default();
            if guard_holds((self.shared.app, self.shared.table), &records, request, &now) {
                break;
            }
        }
        if let Some(request) = chosen {
            work.request = request.clone();
        }
        work
    }

    fn within_steps(&self) -> bool {
        self.steps < self.most_steps
    }

    /// Everything a commit left that runs now, until none is left or the steps run out.
    fn settle(&mut self) {
        while self.within_steps() {
            let Some(work) = self.work.pop_front() else {
                return;
            };
            let work = self.taken(work);
            self.run(&work, None);
        }
    }

    /// Each timer due by then fires, earliest first, with what it leaves run after it.
    fn advance_to(&mut self, until_ms: u64) {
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
            self.run(&work_of(armed.request, Cause::TimerFire), None);
            self.settle();
        }
        self.now_ms = self.now_ms.max(until_ms);
    }

    /// What the read authorizer lets this caller read of this record as the run left it, decided at the run's end.
    pub fn read_by(&mut self, caller: &Principal, (set, id): (&Name, &OpaqueId)) -> Option<Json> {
        let app = self.shared.app;
        let actor = actor_name_of(app, set, id);
        let held = self.actors.get(&actor)?.clone();
        let now = time_of(self.now_ms);
        let under = self.policy_at(&now)?;
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let records = (&held.records, held.position.unwrap_or(0));
        let read = read_of_a_simulation(records, (set, id), caller, at, under)?;
        fields_to_json(Some(app), set, read.fields()).ok()
    }

    /// What was still due or could not run at the end, each line with the record it names.
    pub fn pending(&self) -> Vec<Left> {
        let base = self.shared.now_ms;
        let mut pending: Vec<Left> = self
            .timers
            .iter()
            .map(|((_, _, timer), armed)| Left {
                line: texts(vec![
                    ("timer", said(timer.as_str())),
                    ("record", said(&record_name(&armed.request.set, &armed.request.record))),
                    ("due_ms", number(armed.due_ms.saturating_sub(base))),
                ]),
                record: Some((armed.request.set.clone(), armed.request.record.clone())),
            })
            .collect();
        pending.extend(self.work.iter().map(|work| Left {
            line: texts(vec![
                ("cause", said(label(work.cause))),
                ("record", said(&record_name(&work.request.set, &work.request.record))),
                ("action", said(work.request.action.as_str())),
            ]),
            record: Some((work.request.set.clone(), work.request.record.clone())),
        }));
        pending.extend(self.left.iter().cloned());
        pending
    }

    /// Each timer armed now: the record it fires on, by its type and id, the action it fires, and when it is due, counted
    /// from the run's start.
    pub fn armed(&self) -> impl Iterator<Item = (&Name, &OpaqueId, &Name, u64)> {
        let base = self.shared.now_ms;
        self.timers.values().map(move |armed| {
            let request = &armed.request;
            (
                &request.set,
                &request.record,
                &request.action,
                armed.due_ms.saturating_sub(base),
            )
        })
    }

    /// The records of each actor the run reached, as it left them.
    pub fn records(&self) -> impl Iterator<Item = &ActorRecords> {
        self.actors.values().map(|held| &held.records)
    }

    /// The authorizer, for the next run.
    pub fn into_policy(self) -> Option<UnderPolicy> {
        self.authorizer
    }
}

pub fn member<'j>(json: &'j Json, key: &str) -> Option<&'j Json> {
    let Json::Object(fields) = json else {
        return None;
    };
    fields.iter().find(|(name, _)| name == key).map(|(_, value)| value)
}

pub fn text<'j>(json: &'j Json, key: &str) -> Option<&'j str> {
    match member(json, key) {
        Some(Json::Text(value)) => Some(value),
        Some(_) | None => None,
    }
}
