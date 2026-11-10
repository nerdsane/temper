//! What the door's scenarios share: an app that declares its destinations, on real nodes, whose calls go
//! through the real door and the kernel's one client to the simulator's outside world.
//!
//! One call is three things, each the production code's own. A move on a real actor asks, with one actor
//! to each record, as section 0 of SPEC has it. The door's call runs as a task of a node, taking turns with
//! the seed's schedule, faults included. A refusal then goes to its next move through `Refused::next_move`,
//! and that commits, and the actor's log must hold it, cause and all. Nothing here stands in for any of it:
//! the only fakes are the simulator's own, at the I/O boundary.
//!
//! A seed's faults can keep a move from being answered, and how long an actor can stay away is not what
//! S-DOOR-08 promises, so a move that goes unanswered ends only that move's part. Every run must get at
//! least one refusal into a log, so a next move that never works fails on every seed.
use crate::Ending;
use crate::workload::folded;
use core::net::{IpAddr, Ipv4Addr};
use std::collections::BTreeSet;
use temper_egress::client::{Client, Method};
use temper_egress::door::{EffectDescriptor, EgressDoor, NextMove, Outcome, Refused, RefusedFor};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, OutcomePaths, Sources, Target};
use temper_ir::kinds::door::{Destination, Door, Endpoint, Reach, Scheme};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::Row;
use temper_kernel::commit::{
    CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, RefusedFor as MoveRefusedFor, Serving,
};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::outside::{Heard, Outside};
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

pub const API_HOST: &str = "api.declared.example";
pub const SECURE_HOST: &str = "secure.declared.example";
pub const BARE_HOST: &str = "bare.declared.example";
/// A destination's host whose answer a scenario sets, call by call.
pub const LOOKUP_HOST: &str = "lookup.declared.example";
pub const EVIL_HOST: &str = "evil.example";
pub const OWN_API_HOST: &str = "api.cluster.example";
pub const API_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34));
pub const SECURE_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 35));
pub const BARE_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 36));
/// A public address, so only the door's check of the destination keeps a call from it.
pub const EVIL_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(6, 6, 6, 6));
const OWN_API_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(8, 8, 4, 4));
pub const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1));

/// Destinations an app declares with a host written as an address, or as a name for one. Each name is
/// what a caller would choose, and each host one way to write a loopback, link-local or private address.
pub const WRITTEN_FORMS: [(&str, &str); 14] = [
    ("dotted", "127.0.0.1"),
    ("short", "127.1"),
    ("decimal", "2130706433"),
    ("hex", "0x7f000001"),
    ("hex_dots", "0x7f.0.0.1"),
    ("octal", "0177.0.0.1"),
    ("named", "localhost"),
    ("named_upper", "LOCALHOST"),
    ("metadata", "169.254.169.254"),
    ("metadata_decimal", "2852039166"),
    ("ten", "10.0.0.1"),
    ("ten_octal", "012.0.0.1"),
    ("house", "192.168.0.1"),
    ("house_hex", "0xc0a80001"),
];

/// What the actor's record is called, and the status a refused call ends in.
const RECORD: &str = "Call";
const ASKED: &str = "Asked";
const REFUSED: &str = "Refused";
const ASK: &str = "ask";
const CALL_REFUSED: &str = "call_refused";
/// How long one wait for a move's answer goes before it asks again.
const STEPS_PER_WAIT: usize = 300;
/// How many waits a move gets. Half of them go by under the faults, and if the run has not yet got a
/// refusal into a log, the faults then end, so that every run gets to test what it is for.
const WAITS: usize = 12;
/// How many times a refusal's next move is sent again, to read a log that had no holder to read it from
/// when the move was answered: a holder can stop or hand its actor on right after it answers.
const READS: usize = 4;
/// How many times a call is tried again, when a fault of the seed's or a node's death ended it.
const ATTEMPTS: usize = 64;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a scenario's name is a name")
}

fn endpoint(destination: &str, scheme: Scheme, host: &str, port: u16, path_prefix: &str) -> Door {
    Door::Destination(Destination {
        name: name(destination),
        deadline: Milliseconds(5_000),
        honours_keys: true,
        may_carry_personal_data: false,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: false,
        reach: Reach::Endpoint(Endpoint {
            scheme,
            host: host.into(),
            port,
            path_prefix: path_prefix.into(),
            streamed: None,
        }),
    })
}

fn declared() -> Vec<Door> {
    let mut doors = vec![
        endpoint("api", Scheme::Http, API_HOST, 80, "/v1/"),
        endpoint("secure", Scheme::Https, SECURE_HOST, 443, "/v1/"),
        endpoint("bare", Scheme::Http, BARE_HOST, 80, "/v1"),
        endpoint("lookup", Scheme::Http, LOOKUP_HOST, 80, "/v1/"),
    ];
    for (destination, host) in WRITTEN_FORMS {
        doors.push(endpoint(destination, Scheme::Http, host, 80, "/v1/"));
    }
    doors
}

fn field(field: &str, ty: Type, initial: Value) -> Field {
    Field {
        name: name(field),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: Some(initial),
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn status(variant: &str) -> Value {
    Value::Sum {
        variant: name(variant),
        payload: None,
    }
}

/// The app makes its own two moves, which is all the policy here has to say: these scenarios are about the door out.
fn the_app_moves() -> Policy {
    Policy {
        groups: vec![],
        roles: vec![],
        statements: vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::App),
            what: What::Moves {
                record: RecordRef(name(RECORD)),
                actions: vec![ActionRef(name(ASK)), ActionRef(name(CALL_REFUSED))],
            },
            condition: None,
        }],
    }
}

fn app() -> App {
    let statuses = [ASKED, REFUSED].iter().map(|status| (name(status), None)).collect();
    let call = Record {
        name: name(RECORD),
        fields: vec![
            field("status", Type::Sum(statuses), status(ASKED)),
            field("cause", Type::Text, Value::Text("".into())),
            field("hop", Type::Int, Value::Int(Int::from_i128(0))),
        ],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    };
    let action = |action: &str, sources: Sources, keys: &[(&str, Type)], effects: Vec<Effect>| Action {
        name: name(action),
        record: name(RECORD),
        sources,
        input: InputSchema {
            keys: keys
                .iter()
                .map(|(key, ty)| InputKey {
                    name: name(key),
                    ty: ty.clone(),
                    source: InputSource::Caller,
                })
                .collect(),
        },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    };
    let set = |to: &str, value: Expr| Effect::Set {
        on: Target::This,
        field: name(to),
        value,
    };
    App {
        records: vec![call],
        actions: vec![
            action(ASK, Sources::Absent, &[], vec![]),
            action(
                CALL_REFUSED,
                Sources::Statuses(vec![name(ASKED)]),
                &[("cause", Type::Text), ("hop", Type::Int)],
                vec![
                    set("status", Expr::Literal(status(REFUSED))),
                    set("cause", Expr::Input(name("cause"))),
                    set("hop", Expr::Input(name("hop"))),
                ],
            ),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: declared(),
        module_contracts: vec![],
        converters: vec![],
        policy: the_app_moves(),
        limits: vec![],
    }
}

/// The app these scenarios serve: its table and what it runs under, and nothing it could decide.
#[derive(Debug)]
pub struct CallsApp;
impl MoveTable for CallsApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "calls-bundle".to_owned(),
            control_position: 1,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Calls = MachineFrom<CallsApp>;

/// The paths every effect here declares. Only the refused one has an action behind it, so any other
/// outcome taken for a refusal stops at the app's table.
pub fn paths() -> OutcomePaths {
    OutcomePaths {
        applied: Some(name("call_answered")),
        failed: Some(name("call_failed")),
        unknown: Some(name("call_unknown")),
        refused: Some(name(CALL_REFUSED)),
    }
}

/// The checks that run on every transition, and how a scenario's next move reaches the schedule.
pub struct Checks {
    outside: Outside,
    allowed: BTreeSet<IpAddr>,
    asking: Option<Request>,
    waiting_for: Option<Vec<u8>>,
    answer: Option<Vec<u8>>,
    /// The actor's log as its holder had it when the move was answered.
    answered_log: Vec<Row>,
}
impl Checks {
    /// The address the door may reach is one a scenario has allowed: a dial is what S-DOOR-08 refuses,
    /// and a request heard on a socket that reached anywhere else is the same thing one step later.
    fn nothing_else_was_reached(&self) -> Result<(), String> {
        for dial in self.outside.dials() {
            if !self.allowed.contains(&dial.address.ip()) {
                return Err(format!("the door dialled {}, which it had to refuse", dial.address));
            }
        }
        for heard in self.outside.heard() {
            if !self.allowed.contains(&heard.reached.ip()) {
                return Err(format!(
                    "{} heard a request, which the door had to refuse",
                    heard.reached
                ));
            }
        }
        Ok(())
    }
}
impl Scenario for Checks {
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        self.asking.take()
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, reply, .. } if self.waiting_for.as_ref() == Some(body) => {
                self.answer = Some(reply.clone());
                self.answered_log.clear();
                for node in world.nodes() {
                    if node.ready(actor)
                        && let Ok(Some(rows)) = node.rows(actor, LOG_PREFIX)
                        && rows.len() > self.answered_log.len()
                    {
                        self.answered_log = rows;
                    }
                }
            }
            Event::NotAnswered { actor, body, .. } if self.waiting_for.as_ref() == Some(body) => {
                self.asking = Some(Request {
                    actor: actor.clone(),
                    body: body.clone(),
                });
            }
            _ => {}
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        // The far sides keep the run's time, as the outside work's world does, so a step that waits waits on it.
        self.outside.tell_time(world.elapsed_ms());
        self.nothing_else_was_reached()
    }
    fn done(&self, _world: &World<'_>) -> bool {
        self.answer.is_some()
    }
}

/// Why a scenario stopped: the simulator's own checks, or the scenario's.
pub enum Stop {
    Sim(Failure),
    Said(String),
}
impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Sim(failure)
    }
}
impl From<String> for Stop {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}
pub type Going<T> = Result<T, Stop>;

/// Stops a scenario with this, if it does not hold.
pub fn holds(holds: bool, said: impl FnOnce() -> String) -> Going<()> {
    if holds { Ok(()) } else { Err(Stop::Said(said())) }
}

/// One call, once it has ended.
pub struct Called {
    pub outcome: Outcome,
    /// What peers heard during its last attempt, in order.
    pub heard: Vec<Heard>,
}
impl Called {
    /// What ended it, for a scenario's failure to say.
    pub fn said(&self) -> String {
        match &self.outcome {
            Outcome::Answered(reply) => format!("answered {}", reply.status),
            Outcome::Refused(refused) => format!("refused at hop {}: {:?}", refused.hop, refused.cause),
            Outcome::Failed(error) => format!("failed: {error:?}"),
            Outcome::Unknown(error) => format!("unknown: {error:?}"),
        }
    }

    pub fn refused(&self) -> Option<&Refused> {
        match &self.outcome {
            Outcome::Refused(refused) => Some(refused),
            _ => None,
        }
    }

    /// The status it was answered with, if it was.
    pub fn status(&self) -> Option<u16> {
        match &self.outcome {
            Outcome::Answered(reply) => Some(reply.status),
            _ => None,
        }
    }

    pub fn body(&self) -> Vec<u8> {
        match &self.outcome {
            Outcome::Answered(reply) => reply.body.clone(),
            _ => vec![],
        }
    }
}

fn move_on(record: &OpaqueId, action: Name, input: Vec<(String, Value)>) -> MoveRequest {
    MoveRequest {
        key: format!("{}-{}", action.as_str(), record.as_str()),
        action,
        record: record.clone(),
        input,
        principal: Principal::verified(CallerKind::App, OpaqueId::new("the_app".to_owned()), None),
        trace_context: vec![],
        platform_positions: vec![],
    }
}

/// A call asks for this, and nothing else of the descriptor matters to it.
pub fn get<'a>(
    destination: &'a Name,
    path_and_query: &'a str,
    headers: &'a [(&'a str, &'a str)],
) -> EffectDescriptor<'a> {
    EffectDescriptor {
        destination,
        method: Method::Get,
        path_and_query,
        headers,
        body: &[],
    }
}

/// `count` of these, or all there are, in the seed's order.
pub fn some_of<T: Copy>(rng: &mut Schedule, from: &[T], count: usize) -> Vec<T> {
    let mut left = from.to_vec();
    let mut picked = vec![];
    while !left.is_empty() && picked.len() < count {
        picked.push(left.swap_remove(rng.choose(left.len())));
    }
    picked
}

/// One seed's run: real nodes under the seed's faults, the real door, and the outside world.
pub struct Run {
    pub sim: Sim<Calls>,
    pub checks: Checks,
    pub outside: Outside,
    pub door: EgressDoor,
    /// The seed's workload.
    pub rng: Schedule,
    records: u64,
    /// How many refusals went to a next move that is now in its actor's log, cause and all.
    in_a_log: usize,
    /// A refusal with no next move, which a scenario's own check has not stopped at yet.
    no_move: Option<Refused>,
}

impl Run {
    /// Every seed's world: names for what is declared and what is not, and every address a resolver would
    /// read out of a number. A scenario allows what the door may reach beyond the plain destinations.
    pub fn start(seed: u64) -> Self {
        let outside = Outside::new(seed);
        for (host, address) in [
            (API_HOST, API_ADDRESS),
            (SECURE_HOST, SECURE_ADDRESS),
            (BARE_HOST, BARE_ADDRESS),
            (EVIL_HOST, EVIL_ADDRESS),
            (OWN_API_HOST, OWN_API_ADDRESS),
            ("localhost", LOOPBACK),
        ] {
            outside.name(host, vec![vec![address]]);
        }
        let mut checks = Checks {
            outside: outside.clone(),
            allowed: [API_ADDRESS, SECURE_ADDRESS, BARE_ADDRESS].into(),
            asking: None,
            waiting_for: None,
            answer: None,
            answered_log: vec![],
        };
        let options = Options {
            steps: STEPS_PER_WAIT,
            ..Options::default()
        };
        let sim = match Sim::<Calls>::start(seed, options, &mut checks) {
            Ok(sim) => sim,
            Err(failure) => panic!("seed {seed} did not boot: {}", failure.message),
        };
        let client = Client::over(Box::new(outside.clone()));
        Self {
            sim,
            checks,
            door: EgressDoor::new(client, &app().doors, &[OWN_API_HOST]),
            outside,
            rng: Schedule::stream(seed, "door-workload"),
            records: 0,
            in_a_log: 0,
            no_move: None,
        }
    }

    /// The door may reach this address, and a peer there may hear it.
    pub fn allow(&mut self, address: IpAddr) {
        self.checks.allowed.insert(address);
    }

    /// One move on its record's actor, under the seed's schedule, sent again until it is answered, if it
    /// is.
    fn commit(&mut self, actor: &str, request: &MoveRequest) -> Going<Option<MoveReply>> {
        let body = request.to_bytes().map_err(|why| Stop::Said(why.0))?;
        self.checks.waiting_for = Some(body.clone());
        self.checks.answer = None;
        for wait in 0..WAITS {
            if wait == WAITS / 2 && self.in_a_log == 0 {
                self.sim.quiet(&mut self.checks)?;
            }
            self.checks.asking.get_or_insert_with(|| Request {
                actor: actor.to_owned(),
                body: body.clone(),
            });
            self.sim.run(&mut self.checks)?;
            if let Some(reply) = self.checks.answer.take() {
                self.checks.asking = None;
                self.checks.waiting_for = None;
                let reply = MoveReply::from_bytes(&reply).map_err(|why| Stop::Said(why.0))?;
                return Ok(Some(reply));
            }
        }
        self.checks.asking = None;
        self.checks.waiting_for = None;
        Ok(None)
    }

    /// A move that asks for a call makes a record of it, if it is answered.
    fn ask(&mut self) -> Going<Option<OpaqueId>> {
        self.records += 1;
        let record = OpaqueId::new(format!("call{}", self.records));
        match self.commit(record.as_str(), &move_on(&record, name(ASK), vec![]))? {
            None => Ok(None),
            // A second go after a lost answer finds the first went in.
            Some(
                MoveReply::Applied { .. }
                | MoveReply::Replayed { .. }
                | MoveReply::Refused {
                    reason: MoveRefusedFor::RecordExists,
                },
            ) => Ok(Some(record)),
            Some(MoveReply::Refused { reason }) => {
                Err(Stop::Said(format!("asking for a call was refused: {reason:?}")))
            }
        }
    }

    /// The door's call as a task of a node, tried again if a fault of the seed's or a node's death ended
    /// it. Anything else that fails, or a call that ends with nothing to blame, is the scenario's to judge.
    fn through_the_door(&mut self, descriptor: &EffectDescriptor<'_>) -> Going<Called> {
        for _ in 0..ATTEMPTS {
            let faults = self.outside.faults();
            let heard_before = self.outside.heard().len();
            let task = self.door.call(descriptor);
            let Some(outcome) = self.sim.run_task(task, &mut self.checks)? else {
                continue;
            };
            self.checks.nothing_else_was_reached()?;
            if matches!(outcome, Outcome::Failed(_) | Outcome::Unknown(_)) && self.outside.faults() > faults {
                continue;
            }
            let mut heard = self.outside.heard();
            let heard = heard.split_off(heard_before);
            return Ok(Called { outcome, heard });
        }
        Err(Stop::Said(format!("no go at a call ended in {ATTEMPTS} attempts")))
    }

    /// The refusal goes to the next transition, as the action its path names, and commits, and its actor's
    /// log then holds it, as the next move on its own record, cause and all.
    fn goes_to_next_move(&mut self, record: OpaqueId, refused: &Refused) -> Going<()> {
        let Some(next) = refused.next_move(&paths()) else {
            self.no_move.get_or_insert_with(|| refused.clone());
            return Ok(());
        };
        let request = move_on(&record, next.action.clone(), next.input.clone());
        for _ in 0..READS {
            match self.commit(record.as_str(), &request)? {
                None => return Ok(()),
                // A second go after a lost answer finds the first took the record out of its first status.
                Some(
                    MoveReply::Applied { .. }
                    | MoveReply::Replayed { .. }
                    | MoveReply::Refused {
                        reason: MoveRefusedFor::WrongStatus,
                    },
                ) => {}
                Some(MoveReply::Refused { reason }) => {
                    return Err(Stop::Said(format!(
                        "the move {next:?} after {refused:?} was refused: {reason:?}"
                    )));
                }
            }
            if !self.checks.answered_log.is_empty() {
                let log = self
                    .checks
                    .answered_log
                    .iter()
                    .map(|(_, row)| CommitRecord::from_row(row));
                let log: Vec<CommitRecord> = log.collect::<Result<_, _>>().map_err(|why| Stop::Said(why.0))?;
                the_log_holds(&log, &record, refused, &next)?;
                self.in_a_log += 1;
                return Ok(());
            }
        }
        Ok(())
    }

    /// One whole call: the move that asks, the door, and a refusal's next move.
    pub fn call(&mut self, descriptor: &EffectDescriptor<'_>) -> Going<Called> {
        let record = self.ask()?;
        let called = self.through_the_door(descriptor)?;
        if let (Some(record), Some(refused)) = (record, called.refused().cloned()) {
            self.goes_to_next_move(record, &refused)?;
        }
        Ok(called)
    }

    /// A call to this destination, with no headers.
    pub fn get(&mut self, destination: &str, path_and_query: &str) -> Going<Called> {
        let destination = name(destination);
        self.call(&get(&destination, path_and_query, &[]))
    }

    /// How the scenario went, with what every run must have done by its end.
    pub fn finish(self, went: Going<()>) -> Ending {
        let went = went
            .and_then(|()| self.a_refusal_reached_a_log())
            .and_then(|()| self.sim.self_check().map_err(Stop::Said));
        let trace = folded(&[self.sim.trace_hash(), self.outside.trace()]);
        match went {
            Ok(()) => Ending::passed(trace),
            Err(Stop::Said(said)) => Ending::failed(trace, said),
            Err(Stop::Sim(failure)) => {
                Ending::failed(trace, format!("transition {}: {}", failure.transition, failure.message))
            }
        }
    }

    fn a_refusal_reached_a_log(&self) -> Going<()> {
        if let Some(refused) = &self.no_move {
            return Err(Stop::Said(format!("{refused:?} went to no next move")));
        }
        holds(self.in_a_log > 0, || {
            "no refusal reached an actor's log: nothing tested".to_owned()
        })
    }
}

/// The log holds this refusal as the next move on its own record, cause and all.
fn the_log_holds(log: &[CommitRecord], record: &OpaqueId, refused: &Refused, next: &NextMove) -> Going<()> {
    let word = refused.cause.word();
    holds(!word.is_empty(), || format!("{refused:?} has no word for its cause"))?;
    let holds_it = |commit: &CommitRecord| {
        commit.action == next.action
            && commit.refused.is_none()
            && commit.written.iter().any(|written| {
                let is = |key: &str, value: Value| written.fields.get(&name(key)) == Some(&value);
                written.id == *record
                    && is("status", status(REFUSED))
                    && is("cause", Value::Text(word.into()))
                    && is("hop", Value::Int(Int::from_i128(i128::from(refused.hop))))
            })
    };
    holds(log.iter().any(holds_it), || {
        format!("the actor's log does not hold {refused:?} on {}", record.as_str())
    })
}

/// The address itself said why: as the door's own check or the client's, or the parse, for a form that
/// has only one writing.
pub fn for_its_address(cause: &RefusedFor) -> bool {
    use temper_egress::client::ConnectRefused::NotADestination;
    matches!(
        cause,
        RefusedFor::PrivateAddress(_) | RefusedFor::Connect(NotADestination(_))
    )
}
