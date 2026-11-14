//! What each backend really heard, from actual runs of the simulator with every fault on. This package's
//! binary prints this, and `checks/45-assertion-backends` reads it.
//!
//! Both backends hear one run through the library. Hyp's end of the socket is a buffer here, so what
//! it heard can be read back and held against what the simulator evaluated.
//!
//! A run that keeps every property proves nothing of how a run becomes a sighting, so each property
//! must also break on an actual run. Where it can, a machine here does what breaks it, the kernel's own
//! `MoveMachine` among them. What no machine can do, since the pinned runtime keeps it, shows by the
//! simulator's plant or by hyp's library hearing the actual run's events with one changed or held back,
//! so that everything else about the sighting is still what the run really showed.
//!
//! A property that broke on one seed may still see little of the rest, so the report also counts what it
//! reads: every reply's own write must be held as owed, and no commit may go unread.
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{MachineFrom, MoveMachine, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::policy::MakesDoors;
use temper_kernel::scope::RunningScope;
use temper_kernel::{ActorMachine, DueTimer, MachineError, MakesMachine, Txn};
use temper_step::TransitionTable;

use super::properties::what_breaks_each;
use super::simulator::{show_event, show_world};
use super::{Hyp, Library, Sighting, Simulator, registered};
use crate::{Event, Failure, FaultKind, NodeView, Options, Plant, Request, Scenario, Schedule, Sim, World};

/// The plain seeds, every one run before the fault floor may stop, and the seeds each property's break on an actual run
/// is looked for in. Every one must boot and keep every property.
const SEEDS: u64 = 64;
/// The most seeds, from seed 0, that a rule held over the seed set runs before it says no seed showed what it looks for:
/// each fault kind landing, an actual rollback and a library run judged, and the library deciding before a scenario.
/// The plain seeds run SEEDS, and go on past them only until every kind has landed, each kept to every property. A rule
/// that finds its case sooner stops there (DST-FINDINGS 235).
const MOST_SEEDS: u64 = 1_024;
/// Seeds of the kernel's own machine.
const KERNEL_SEEDS: u64 = 16;
/// Seeds whose caller names each actor in full, as the kernel writes an actor of the run's own tenant and app.
const FULL_NAME_SEEDS: u64 = 8;
/// The actors the seeds write to.
const ACTORS: [&str; 3] = ["a", "b", "c"];
/// How long after its run a request's timer comes due.
const TIMER_DUE_IN_MS: u64 = 1_000;
/// What a scenario says that must come second to the library.
const SCENARIO_SAYS: &str = "the scenario spoke first";

/// Every fault a run takes unless it asks for fewer: damage to a disk has scenarios of its own.
fn every_fault_of_a_run() -> impl Iterator<Item = FaultKind> {
    FaultKind::ALL
        .into_iter()
        .filter(|kind| *kind != FaultKind::DiskCorrupted)
}

/// An actor with a little to do, on every node a seed sends it to: each request commits a write, its
/// pair and a timer, one in four sends another actor a message that does the same, and the timer of
/// another one in four sends one too.
#[derive(Debug, Default)]
struct WritesAndTimers;
impl ActorMachine for WritesAndTimers {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let id = String::from_utf8_lossy(request);
        txn.put(format!("row/{id}").as_bytes(), b"1")?;
        txn.put(format!("pair/{id}").as_bytes(), b"1")?;
        txn.set_timer(&id, txn.now() + TIMER_DUE_IN_MS, b"", 0)?;
        if let Some(number) = id.parse::<u64>().ok().filter(|number| number % 4 == 0) {
            let to = ACTORS[usize::try_from(number).unwrap_or(0) % ACTORS.len()];
            txn.send(to, number, format!("message {id}").into_bytes())?;
        }
        Ok(Vec::new())
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        if let Some(number) = timer.name.parse::<u64>().ok().filter(|number| number % 4 == 1) {
            let to = ACTORS[usize::try_from(number).unwrap_or(0) % ACTORS.len()];
            txn.send(to, number, format!("timer message {number}").into_bytes())?;
        }
        Ok(())
    }
}

/// An actor that only sets timers, so what its commits leave shows in no row.
#[derive(Debug, Default)]
struct TimersOnly;
impl ActorMachine for TimersOnly {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let id = String::from_utf8_lossy(request);
        txn.set_timer(&id, txn.now() + TIMER_DUE_IN_MS, b"", 0)?;
        Ok(Vec::new())
    }
    fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}

/// An actor whose requests only set timers and whose timers write, so a timer run has a row to leave.
#[derive(Debug, Default)]
struct WritesInItsTimers;
impl ActorMachine for WritesInItsTimers {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        TimersOnly.handle(request, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        txn.put(format!("row/{}", timer.name).as_bytes(), b"1")
    }
}

/// An actor whose every timer run fails, so each has an actual rollback and a library run after it.
#[derive(Debug, Default)]
struct TimersFail;
impl ActorMachine for TimersFail {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        TimersOnly.handle(request, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
        Err(MachineError(format!("timer {} fails", timer.name)))
    }
}

/// An actor whose every odd request, and every timer run, sends a message and then fails. Its even
/// requests commit, and set the timers.
#[derive(Debug, Default)]
struct SendsThenFails;
impl ActorMachine for SendsThenFails {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let id = String::from_utf8_lossy(request);
        if id.parse::<u64>().is_ok_and(|number| number % 2 == 0) {
            txn.set_timer(&id, txn.now() + TIMER_DUE_IN_MS, b"", 0)?;
            return Ok(Vec::new());
        }
        txn.send(ACTORS[0], 1, format!("from the failed run of {id}").into_bytes())?;
        Err(MachineError(format!("request {id} fails")))
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        let name = &timer.name;
        txn.send(ACTORS[0], 1, format!("from the failed timer {name}").into_bytes())?;
        Err(MachineError(format!("timer {name} fails")))
    }
}

/// An app of one record and one action that makes it and moves it on, for the kernel's own machine to serve.
#[derive(Debug)]
struct NoteApp;
impl MoveTable for NoteApp {
    fn table() -> TransitionTable {
        TransitionTable::new(an_app_of_one_note())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-notes".to_owned(),
            control_position: 1,
        }
    }
}
type KernelMoves = MachineFrom<NoteApp>;

fn name(text: &str) -> Name {
    Name::parse(text).unwrap_or_else(|why| panic!("{text} is a name: {why:?}"))
}

fn an_app_of_one_note() -> App {
    let live = name("Live");
    App {
        records: vec![Record {
            name: name("Note"),
            fields: vec![Field {
                name: name("status"),
                ty: Type::Sum(BTreeMap::from([(live.clone(), None)]).into()),
                index: false,
                server_derived: false,
                personal_to: None,
                initial: Some(Value::Sum {
                    variant: live,
                    payload: None,
                }),
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status"),
            superstates: Vec::new(),
            alternate_ids: Vec::new(),
            parent: None,
            status_sentences: Default::default(),
        }],
        actions: vec![Action {
            name: name("Write"),
            record: name("Note"),
            // A note's first write makes it, and each later one moves it on from Live, so an actor commits again and
            // again and is restored after a fault with all it answered.
            sources: Sources::Opening(vec![name("Live")]),
            input: InputSchema { keys: Vec::new() },
            guard: Vec::new(),
            effects: Vec::new(),
            follow_ons: Vec::new(),
            published: false,
            sentence: None,
        }],
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        doors: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy {
            groups: Vec::new(),
            roles: Vec::new(),
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Moves {
                    record: RecordRef(name("Note")),
                    actions: vec![ActionRef(name("Write"))],
                },
                condition: None,
            }],
        },
        limits: Vec::new(),
    }
}

/// A write of the note with this id. A note has no parent, so its id names the actor it is in, as the door names it
/// ([`the_notes_actor`]), and a move on any other note there is refused (S-COMMIT-04).
fn a_move(id: &str, number: u64) -> Vec<u8> {
    let request = MoveRequest {
        set: name("Note"),
        action: name("Write"),
        record: OpaqueId::new(id.to_owned()),
        input: Vec::new(),
        principal: Principal::verified(CallerKind::Person, OpaqueId::new("someone".to_owned()), None),
        key: format!("key-{number}"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
    };
    request.to_bytes().unwrap_or_default()
}

/// The actor a note of this id is in: what the door names for its type and id, the one name an actual request reaches
/// it by (decision 135), so the kernel's machine there holds it.
fn the_notes_actor(id: &str) -> String {
    name_at_the_door(&name("Note"), id)
}

/// The keys under a prefix.
fn keys_under(prefix: &[u8], txn: &mut impl Txn) -> Result<Vec<Vec<u8>>, MachineError> {
    let rows = txn.list(prefix, b"", usize::MAX)?;
    Ok(rows.into_iter().map(|(key, _)| key).collect())
}

/// One request in ten writes a row and loses its pair.
#[derive(Debug, Default)]
struct LosesAPair(WritesAndTimers);
impl ActorMachine for LosesAPair {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let reply = self.0.handle(request, txn)?;
        if request.ends_with(b"5") {
            txn.delete(format!("pair/{}", String::from_utf8_lossy(request)).as_bytes())?;
        }
        Ok(reply)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
}

/// One request in ten deletes the writes before it, row and pair.
#[derive(Debug, Default)]
struct ForgetsWrites(WritesAndTimers);
impl ActorMachine for ForgetsWrites {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let reply = self.0.handle(request, txn)?;
        if request.ends_with(b"7") {
            let id = String::from_utf8_lossy(request);
            let (own_row, own_pair) = (format!("row/{id}"), format!("pair/{id}"));
            let mut keys = keys_under(b"row/", txn)?;
            keys.extend(keys_under(b"pair/", txn)?);
            for key in keys
                .iter()
                .filter(|key| **key != own_row.as_bytes() && **key != own_pair.as_bytes())
            {
                txn.delete(key)?;
            }
        }
        Ok(reply)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
}

/// The production machine, for a machine here to go wrong after.
fn kernel_machine() -> MoveMachine {
    MoveMachine::new(NoteApp::table(), NoteApp::serving())
}

/// A move at a position ending in 3 leaves its commit row half written.
#[derive(Debug)]
struct TearsACommit(MoveMachine);
impl Default for TearsACommit {
    fn default() -> Self {
        Self(kernel_machine())
    }
}
impl ActorMachine for TearsACommit {
    fn answers_through(&mut self, doors: &impl MakesDoors, running: &RunningScope) {
        self.0.answers_through(doors, running);
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let reply = self.0.handle(request, txn)?;
        if let Some(last) = keys_under(LOG_PREFIX, txn)?.last().filter(|last| last.ends_with(b"3")) {
            txn.put(last, b"half")?;
        }
        Ok(reply)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
}

/// Every move deletes the commit rows before its own.
#[derive(Debug)]
struct ForgetsItsLog(MoveMachine);
impl Default for ForgetsItsLog {
    fn default() -> Self {
        Self(kernel_machine())
    }
}
impl ActorMachine for ForgetsItsLog {
    fn answers_through(&mut self, doors: &impl MakesDoors, running: &RunningScope) {
        self.0.answers_through(doors, running);
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let reply = self.0.handle(request, txn)?;
        let keys = keys_under(LOG_PREFIX, txn)?;
        for key in keys.iter().rev().skip(1) {
            txn.delete(key)?;
        }
        Ok(reply)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
}

/// How an event of an actual run reaches hyp's library.
type Doctor = fn(&Event) -> Vec<Event>;

fn as_it_was(event: &Event) -> Vec<Event> {
    vec![event.clone()]
}

/// Beside a holder's work this route shows, the same work changed.
fn beside(event: &Event, route: fn(&Event) -> bool, change: fn(&mut u64, &mut u64)) -> Vec<Event> {
    let mut shown = as_it_was(event);
    if route(event) {
        let mut changed = event.clone();
        if let Event::Started { node, epoch, .. }
        | Event::Finished { node, epoch, .. }
        | Event::Restored { node, epoch, .. } = &mut changed
        {
            change(node, epoch);
        }
        shown.push(changed);
    }
    shown
}

fn a_message_run_starts(event: &Event) -> bool {
    matches!(event, Event::Started { .. })
}

/// A run no message started has no `Started`, so its end is the first the library hears of its holder.
fn a_timer_run_ends(event: &Event) -> bool {
    matches!(event, Event::Finished { body: None, .. })
}

fn a_restore_ends(event: &Event) -> bool {
    matches!(event, Event::Restored { .. })
}

fn on_a_second_node(node: &mut u64, _: &mut u64) {
    *node += 1;
}

/// The next epoch, which the actual owner record has not named.
fn under_the_next_epoch(_: &mut u64, epoch: &mut u64) {
    *epoch += 1;
}

/// How a run shows a holder's work, by what shows it, with a doctor for each way to change that work.
const HOLDER_ROUTES: [(&str, Doctor, Doctor); 3] = [
    (
        "a message run's start",
        |event| beside(event, a_message_run_starts, on_a_second_node),
        |event| beside(event, a_message_run_starts, under_the_next_epoch),
    ),
    (
        "a timer run's end",
        |event| beside(event, a_timer_run_ends, on_a_second_node),
        |event| beside(event, a_timer_run_ends, under_the_next_epoch),
    ),
    (
        "a restore",
        |event| beside(event, a_restore_ends, on_a_second_node),
        |event| beside(event, a_restore_ends, under_the_next_epoch),
    ),
];

/// After a run only a replaced holder finished, the reply the fence kept back.
fn answered_though_replaced(event: &Event) -> Vec<Event> {
    let mut shown = as_it_was(event);
    if let Event::Finished {
        node,
        actor,
        body: Some(body),
        replaced: true,
        ..
    } = event
    {
        // The replaced holder's node, as the one whose reply it would have been.
        shown.push(Event::Answered {
            node: *node,
            call: 0,
            actor: actor.clone(),
            body: body.clone(),
            reply: Vec::new(),
        });
    }
    shown
}

/// No commit is heard, so what an actual restore holds reads as what none made.
fn no_commit_heard(event: &Event) -> Vec<Event> {
    if matches!(event, Event::Committing { .. }) {
        Vec::new()
    } else {
        as_it_was(event)
    }
}

/// Every run's end reads as a replaced holder's, so no sender of a message reads as current.
fn every_run_replaced(event: &Event) -> Vec<Event> {
    let mut shown = event.clone();
    if let Event::Finished { replaced, .. } = &mut shown {
        *replaced = true;
    }
    vec![shown]
}

/// As that, for a timer's runs alone: what they send goes by the same road as a request's.
fn timer_runs_replaced(event: &Event) -> Vec<Event> {
    let mut shown = event.clone();
    if let Event::Finished {
        body: None, replaced, ..
    } = &mut shown
    {
        *replaced = true;
    }
    vec![shown]
}

/// Every actual check's read found another owner, which the fence would have stopped there.
fn checks_found_another_owner(event: &Event) -> Vec<Event> {
    let mut shown = event.clone();
    if let Event::Released { found_own, .. } = &mut shown {
        *found_own = false;
    }
    vec![shown]
}

/// The write a caller's reply rests on: the name of a request's own row, or of the commit a move's reply
/// names. A refused move has none, nor one that stopped before its key was looked up.
type OwnWrite = fn(&[u8], &[u8]) -> Option<String>;

fn row_of_the_request(body: &[u8], _: &[u8]) -> Option<String> {
    Some(String::from_utf8_lossy(body).into_owned())
}

fn commit_of_the_reply(_: &[u8], reply: &[u8]) -> Option<String> {
    match MoveReply::from_bytes(reply).ok()? {
        MoveReply::Applied { position } | MoveReply::Replayed { position } => {
            Some(String::from_utf8_lossy(&log_key(position)).into_owned())
        }
        MoveReply::Refused { .. } | MoveReply::BeforeItsKey { .. } => None,
    }
}

/// A seed's writes, with hyp's backend listening to the same run.
struct GuestListening {
    requests: u64,
    /// The actor a request for one of [`ACTORS`] goes to: that one, or, for a move, the actor the door names for its note.
    to: fn(&str) -> String,
    /// A request's body, for which of [`ACTORS`] it is for and its number.
    body: fn(&str, u64) -> Vec<u8>,
    doctor: Doctor,
    /// Says its own failure on every rollback it hears of whose database read, so what it left is told.
    says_at_a_rollback: bool,
    /// Says its own failure, in each of its world's checks, once a node has a place for an actor that
    /// has an owner record, which is what the library's own look at a world reads.
    says_of_a_world: bool,
    /// It did, which only a transition whose events the library let through can reach.
    said_of_a_world: bool,
    hyp: Library<Hyp<Vec<u8>>>,
    own_write: OwnWrite,
    seen: Seen,
}

/// What a run did, counted apart from what the library made of it.
#[derive(Debug, Default)]
struct Seen {
    /// Replies that rest on a write, and those whose write the library has as owed by then.
    answers: u64,
    owed: u64,
    /// Commits whose rows could not be read, which no property can judge.
    commits_unread: u64,
    /// Rollbacks whose database read, at the run's start and at its report.
    rollbacks: u64,
}
impl Seen {
    fn add(&mut self, other: &Self) {
        self.answers += other.answers;
        self.owed += other.owed;
        self.commits_unread += other.commits_unread;
        self.rollbacks += other.rollbacks;
    }
}
impl GuestListening {
    fn new() -> Self {
        Self {
            requests: 0,
            to: str::to_owned,
            body: |_, number| number.to_string().into_bytes(),
            doctor: as_it_was,
            says_at_a_rollback: false,
            says_of_a_world: false,
            said_of_a_world: false,
            hyp: Library::ready(Hyp::over(Vec::new())),
            own_write: row_of_the_request,
            seen: Seen::default(),
        }
    }
    /// Moves of the note app, each on the one note of the actor it goes to, since the kernel's machine holds a record
    /// to the actor its id names and refuses a move on another's (S-COMMIT-04).
    fn with_moves() -> Self {
        Self {
            to: the_notes_actor,
            body: a_move,
            own_write: commit_of_the_reply,
            ..Self::new()
        }
    }
    fn hearing(doctor: Doctor) -> Self {
        Self { doctor, ..Self::new() }
    }
    /// Told of an owner record no run can reach, so the actual records go back from it.
    fn told_of_the_records_ahead() -> Self {
        let mut guest = Self::new();
        for sighting in &records_ahead() {
            guest.hyp.see(sighting);
        }
        guest
    }
    fn count(&mut self, event: &Event) {
        match event {
            Event::Answered { actor, body, reply, .. } => {
                if let Some(write) = (self.own_write)(body, reply) {
                    self.seen.answers += 1;
                    self.seen.owed += u64::from(self.hyp.owes(actor, &write));
                }
            }
            Event::Committing { rows: None, .. } => self.seen.commits_unread += 1,
            // A rollback whose database read, as before every rollback was named (decision 208).
            Event::RolledBack { left: Some(_), .. } => self.seen.rollbacks += 1,
            _ => {}
        }
    }
    fn say_of_a_world(&mut self, a_record_shows: bool) -> Result<(), String> {
        if self.says_of_a_world && a_record_shows {
            self.said_of_a_world = true;
            return Err(SCENARIO_SAYS.to_owned());
        }
        Ok(())
    }
}
impl Scenario for GuestListening {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.requests += 1;
        let one = ACTORS[rng.choose(ACTORS.len())];
        Some(Request {
            actor: (self.to)(one),
            body: (self.body)(one, self.requests),
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        for shown in (self.doctor)(event) {
            show_event(&mut self.hyp, &shown, world);
        }
        self.count(event);
        if self.says_at_a_rollback && matches!(event, Event::RolledBack { left: Some(_), .. }) {
            return Err(SCENARIO_SAYS.to_owned());
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.say_of_a_world(an_owner_record_shows(node))
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        show_world(&mut self.hyp, world);
        self.say_of_a_world(world.nodes().iter().any(an_owner_record_shows))
    }
}

/// This node has a place for an actor that has an owner record.
fn an_owner_record_shows(node: &NodeView<'_>) -> bool {
    node.actors()
        .iter()
        .any(|actor| node.cluster.owner_epoch(actor).is_some())
}

fn records_ahead() -> [Sighting<'static>; ACTORS.len()] {
    ACTORS.map(|actor| Sighting::OwnerRecord { actor, epoch: u64::MAX })
}

/// What the runs showed. `broken` empty means the two backends agree and the library is whole.
#[derive(Debug, Default)]
pub struct Report {
    /// One `property <id> simulator=<n> hyp=<n>` for each property on the list.
    pub lines: Vec<String>,
    pub broken: Vec<String>,
}

type Counts = BTreeMap<String, u64>;

/// What hyp's end of the socket holds.
#[derive(Default)]
struct Frames {
    /// How many frames it heard for each property.
    heard: Counts,
    /// The properties it heard broken.
    broken: BTreeSet<String>,
}

/// What hyp heard, and what about it is wrong.
fn read_frames(socket: &[u8], broken: &mut Vec<String>) -> Frames {
    let text = String::from_utf8_lossy(socket);
    let mut lines = text.lines();
    if lines.next() != Some("rig_ready") {
        broken.push("hyp's first frame was not rig_ready".to_owned());
    }
    let mut frames = Frames::default();
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        match words[..] {
            ["assert", property, "held"] => *frames.heard.entry(property.to_owned()).or_default() += 1,
            ["assert", property, "broken", ..] => {
                *frames.heard.entry(property.to_owned()).or_default() += 1;
                frames.broken.insert(property.to_owned());
            }
            _ => broken.push(format!("hyp heard a frame no property gave: {line}")),
        }
    }
    frames
}

/// Runs the simulator on every seed, and holds what hyp heard against what the simulator evaluated.
#[must_use]
pub fn run() -> Report {
    let mut report = Report::default();
    let mut evaluated = Counts::new();
    let mut heard = Counts::new();
    let mut landed: BTreeMap<FaultKind, u64> = BTreeMap::new();
    let mut first_landed: BTreeMap<FaultKind, u64> = BTreeMap::new();
    let mut seen = Seen::default();
    let mut seeds_run = 0;
    for seed in 0..MOST_SEEDS {
        if seed >= SEEDS && every_fault_of_a_run().all(|kind| first_landed.contains_key(&kind)) {
            break;
        }
        seeds_run = seed + 1;
        let mut guest = GuestListening::new();
        match run_seed::<WritesAndTimers>(seed, Options::default(), &[], &mut guest) {
            Ok(sim) => {
                for (property, count) in sim.assertions.backend().evaluated() {
                    *evaluated.entry((*property).to_owned()).or_default() += count;
                }
                for (kind, count) in sim.fired() {
                    *landed.entry(kind).or_default() += count;
                    if count > 0 {
                        first_landed.entry(kind).or_insert(seed);
                    }
                }
            }
            Err(failure) => {
                let at = failure.transition;
                report
                    .broken
                    .push(format!("seed {seed} transition {at}: {}", failure.message));
            }
        }
        seen.add(&guest.seen);
        let frames = read_frames(guest.hyp.backend().socket(), &mut report.broken);
        for (property, count) in frames.heard {
            *heard.entry(property).or_default() += count;
        }
    }
    hold_against_the_list(&evaluated, &heard, &mut report);
    the_runs_met_every_fault(&landed, &first_landed, seeds_run, &mut report);
    every_answer_is_owed("the plain machine", &seen, &mut report);
    a_reply_is_its_holders_however_its_caller_names_the_actor(&mut report);
    every_property_can_say_broken(&mut report);
    a_broken_property_fails_a_run_only_in_the_simulator(&mut report);
    the_kernels_machine_keeps_and_shows_every_write(&mut report);
    what_a_failed_run_sends_reaches_nobody(&mut report);
    every_property_breaks_on_a_real_run(&mut report);
    a_rollback_and_a_library_run_are_judged(&mut report);
    the_library_decides_before_a_scenario(&mut report);
    report
}

/// One seed's whole run, from boot on, with the simulator's library told this once the nodes are up.
fn run_seed<M: MakesMachine>(
    seed: u64,
    options: Options,
    told: &[Sighting<'_>],
    scenario: &mut impl Scenario,
) -> Result<Sim<M>, Failure> {
    let mut sim = Sim::start(seed, options, scenario)?;
    for sighting in told {
        sim.assertions.see(sighting);
    }
    sim.run(scenario)?;
    Ok(sim)
}

/// Each reply's own write is held as owed, and no commit went unread, or a restore that loses a write could
/// pass with no property saying so. A count above nothing would not show that, nor would one seed's break.
fn every_answer_is_owed(machine: &str, seen: &Seen, report: &mut Report) {
    let Seen {
        answers,
        owed,
        commits_unread,
        ..
    } = *seen;
    report.lines.push(format!(
        "answered {machine}: replies={answers} owed={owed} commits_unread={commits_unread}"
    ));
    if answers == 0 || owed != answers {
        report.broken.push(format!(
            "{machine}: the library holds {owed} of {answers} replies' own writes as owed"
        ));
    }
    if commits_unread != 0 {
        report
            .broken
            .push(format!("{machine}: {commits_unread} commits went unread"));
    }
}

/// What the runs evaluated counts only if they were runs with faults on: every kind must have landed, as the
/// harness saw it, on some seed of the plain seeds run, which go on past SEEDS until each has, up to MOST_SEEDS.
fn the_runs_met_every_fault(
    landed: &BTreeMap<FaultKind, u64>,
    first_landed: &BTreeMap<FaultKind, u64>,
    seeds_run: u64,
    report: &mut Report,
) {
    report.lines.push(format!("plain seeds run: {seeds_run}"));
    for kind in every_fault_of_a_run() {
        let count = landed.get(&kind).copied().unwrap_or(0);
        let first = first_landed
            .get(&kind)
            .map_or_else(|| "none".to_owned(), u64::to_string);
        report
            .lines
            .push(format!("fault {kind:?} landed={count} first_seed={first}"));
        if count == 0 {
            report.broken.push(format!(
                "no run here met a fault of the kind {kind:?}, in {seeds_run} seeds"
            ));
        }
    }
}

/// Each property is shown what it must call broken, in plain sightings, through each backend. The simulator's run ends on that property and no other, and hyp hears it.
fn every_property_can_say_broken(report: &mut Report) {
    for (property, sightings) in what_breaks_each() {
        let mut simulator = Library::ready(Simulator::default());
        let mut hyp = Library::ready(Hyp::over(Vec::new()));
        for sighting in sightings {
            simulator.see(sighting);
            hyp.see(sighting);
        }
        let verdict = simulator.backend().verdict();
        if !verdict
            .as_ref()
            .is_err_and(|why| why.starts_with(&format!("{property} ")))
        {
            report.broken.push(format!(
                "{property} was shown what breaks it, and the simulator made of it: {verdict:?}"
            ));
        }
        if !read_frames(hyp.backend().socket(), &mut report.broken)
            .broken
            .contains(property)
        {
            report.broken.push(format!(
                "{property} was shown what breaks it, and hyp did not hear it broken"
            ));
        }
    }
}

/// Clean runs never reach a broken property, so each backend is told of an owner record no run can
/// reach, and the actual records then go back from it. With hyp listening alone, it must hear what is
/// broken and the run must go on to its end. A backend returns nothing, so a panic is the one way it
/// could end a run, and that counts as ending it. With the simulator told too, the run must end on
/// what is broken.
fn a_broken_property_fails_a_run_only_in_the_simulator(report: &mut Report) {
    let mut alone = GuestListening::told_of_the_records_ahead();
    // One simulator at a time, so this run's is gone before the next.
    let went_to_its_end = matches!(
        catch_unwind(AssertUnwindSafe(|| run_seed::<WritesAndTimers>(
            0,
            Options::default(),
            &[],
            &mut alone
        ))),
        Ok(Ok(_))
    );
    if !went_to_its_end {
        report
            .broken
            .push("a broken property only hyp heard ended a run".to_owned());
        // The next run has hyp listening as well, so it would end the same way.
        return;
    }
    if !heard_a_broken_property(&alone) {
        report
            .broken
            .push("hyp alone did not hear a broken property".to_owned());
    }

    let mut both = GuestListening::told_of_the_records_ahead();
    match run_seed::<WritesAndTimers>(0, Options::default(), &records_ahead(), &mut both) {
        Err(failure) if failure.message.contains("owner_epoch_never_goes_back") => {}
        Err(failure) => report.broken.push(format!(
            "a run with a broken property failed on something else: {}",
            failure.message
        )),
        Ok(_) => report
            .broken
            .push("a broken property did not fail a run of the simulator".to_owned()),
    }
    if !heard_a_broken_property(&both) {
        report.broken.push("hyp did not hear a broken property".to_owned());
    }
}

fn heard_a_broken_property(guest: &GuestListening) -> bool {
    String::from_utf8_lossy(guest.hyp.backend().socket()).contains(" broken ")
}

/// A caller may name an actor of the run's own tenant and app in full, as the kernel writes it and the storm names its
/// apps' actors, while what the actor's holder does is told under the bare name. A reply is seen under its holder's name
/// all the same, or one a current holder let go would read as one no check let go, and
/// `a_reply_comes_only_from_a_current_holder` would break on a run that kept it (DST-FINDINGS 178). So these seeds,
/// whose every request names its actor in full, keep every property in both backends.
fn a_reply_is_its_holders_however_its_caller_names_the_actor(report: &mut Report) {
    for seed in 0..FULL_NAME_SEEDS {
        let mut guest = GuestListening {
            to: crate::runtime_name,
            ..GuestListening::new()
        };
        if let Err(failure) = run_seed::<WritesAndTimers>(seed, Options::default(), &[], &mut guest) {
            let at = failure.transition;
            report.broken.push(format!(
                "a caller naming its actor in full, seed {seed} transition {at}: {}",
                failure.message
            ));
        } else if heard_a_broken_property(&guest) {
            report.broken.push(format!(
                "a caller naming its actor in full, seed {seed}: hyp's library heard a broken property"
            ));
        }
    }
}

/// The kernel's own machine under every fault keeps every property, and what it commits reaches the two
/// properties that judge a write, or a machine of ours would keep them by saying nothing.
fn the_kernels_machine_keeps_and_shows_every_write(report: &mut Report) {
    let mut heard = Counts::new();
    let mut seen = Seen::default();
    for seed in 0..KERNEL_SEEDS {
        let mut guest = GuestListening::with_moves();
        if let Err(failure) = run_seed::<KernelMoves>(seed, Options::default(), &[], &mut guest) {
            let at = failure.transition;
            report.broken.push(format!(
                "the kernel's machine, seed {seed} transition {at}: {}",
                failure.message
            ));
        }
        seen.add(&guest.seen);
        let frames = read_frames(guest.hyp.backend().socket(), &mut report.broken);
        for (property, count) in frames.heard {
            *heard.entry(property).or_default() += count;
        }
    }
    for property in ["a_commit_is_all_or_nothing", "a_restore_holds_every_answered_write"] {
        let count = heard.get(property).copied().unwrap_or(0);
        report.lines.push(format!("kernel {property} heard={count}"));
        if count == 0 {
            report
                .broken
                .push(format!("{property} said nothing of the kernel's own machine"));
        }
    }
    every_answer_is_owed("the kernel's machine", &seen, report);
}

/// Actual runs that send and then fail, by a request and by a timer. What they sent must stay with them. If it
/// left, the message would reach a handler with no commit behind it, and the library says so. A clean run
/// shows this much only if such runs happened.
fn what_a_failed_run_sends_reaches_nobody(report: &mut Report) {
    let mut seen = Seen::default();
    for seed in 0..KERNEL_SEEDS {
        let mut guest = GuestListening::new();
        if let Err(failure) = run_seed::<SendsThenFails>(seed, Options::default(), &[], &mut guest) {
            let at = failure.transition;
            report.broken.push(format!(
                "a machine that sends and then fails, seed {seed} transition {at}: {}",
                failure.message
            ));
        }
        seen.add(&guest.seen);
    }
    report.lines.push(format!("failed runs that sent: {}", seen.rollbacks));
    if seen.rollbacks == 0 {
        report.broken.push("no run here sent and then failed".to_owned());
    }
}

/// Whether hyp's library heard this property broken on some seed's actual run.
fn breaks<M: MakesMachine>(property: &str, options: &Options, guest: impl Fn() -> GuestListening) -> bool {
    (0..SEEDS).any(|seed| {
        let mut guest = guest();
        // The run may end there, on the simulator's own library, or go on to its end.
        drop(run_seed::<M>(seed, options.clone(), &[], &mut guest));
        read_frames(guest.hyp.backend().socket(), &mut Vec::new())
            .broken
            .contains(property)
    })
}

/// Every property on the list breaks on an actual run, by each route a run takes from the runtime to its
/// sighting. A judge that only ever saw hand-written sightings says nothing of a route, and a case that
/// breaks it by one route says nothing of the others.
fn every_property_breaks_on_a_real_run(report: &mut Report) {
    let new = GuestListening::new;
    let moves = GuestListening::with_moves;
    let hearing = GuestListening::hearing;
    let plain = Options::default();
    let plant = Options {
        plant: Some(Plant::RunsTakenAsFailed),
        ..Options::default()
    };
    let timer_runs_plant = Options {
        plant: Some(Plant::TimerRunsTakenAsFailed),
        ..Options::default()
    };
    let mut broke = BTreeSet::new();
    let mut case = |property: &'static str, how: &str, real_run: &dyn Fn(&str) -> bool| {
        if real_run(property) {
            broke.insert(property);
            report.lines.push(format!("broke {property} {how}"));
        } else {
            report
                .broken
                .push(format!("{property} never broke on a real run: {how}"));
        }
    };
    for (route, second_node, next_epoch) in HOLDER_ROUTES {
        case(
            "each_epoch_of_an_actor_has_one_holder",
            &format!("{route} with another node beside it"),
            &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(second_node)),
        );
        case(
            "no_holder_runs_ahead_of_the_owner_record",
            &format!("{route} under an epoch past the real record"),
            &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(next_epoch)),
        );
    }
    case(
        "owner_epoch_never_goes_back",
        "real owner records after one no run can reach",
        &|p| breaks::<WritesAndTimers>(p, &plain, GuestListening::told_of_the_records_ahead),
    );
    case(
        "a_reply_comes_only_from_a_current_holder",
        "a reply to a run a real replaced holder finished",
        &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(answered_though_replaced)),
    );
    case(
        "a_reply_comes_only_from_a_current_holder",
        "a real check whose read found another owner",
        &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(checks_found_another_owner)),
    );
    case("a_commit_is_all_or_nothing", "a machine that loses a pair", &|p| {
        breaks::<LosesAPair>(p, &plain, new)
    });
    case(
        "a_commit_is_all_or_nothing",
        "the kernel's machine with its commit row torn",
        &|p| breaks::<TearsACommit>(p, &plain, moves),
    );
    case(
        "a_restore_holds_every_answered_write",
        "a machine that deletes answered writes",
        &|p| breaks::<ForgetsWrites>(p, &plain, new),
    );
    case(
        "a_restore_holds_every_answered_write",
        "the kernel's machine deleting its answered commits",
        &|p| breaks::<ForgetsItsLog>(p, &plain, moves),
    );
    case(
        "a_restore_holds_only_what_a_commit_made",
        "a real restore with its commits unheard",
        &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(no_commit_heard)),
    );
    case(
        "a_failed_run_leaves_nothing",
        "every commit's rows read as a rollback left them",
        &|p| breaks::<WritesAndTimers>(p, &plant, new),
    );
    case(
        "a_failed_run_leaves_nothing",
        "a timer run's rows read as a rollback left them",
        &|p| breaks::<WritesInItsTimers>(p, &timer_runs_plant, new),
    );
    case(
        "a_message_comes_only_from_a_commit",
        "a real message with its commit unheard",
        &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(no_commit_heard)),
    );
    case(
        "a_message_comes_only_from_a_current_holder",
        "a request's real message with its sender's end heard as replaced",
        &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(every_run_replaced)),
    );
    case(
        "a_message_comes_only_from_a_current_holder",
        "a timer's real message with its sender's end heard as replaced",
        &|p| breaks::<WritesAndTimers>(p, &plain, || hearing(timer_runs_replaced)),
    );
    case(
        "a_timer_runs_only_if_a_commit_set_it",
        "every commit's timers read as a rollback left them",
        &|p| breaks::<TimersOnly>(p, &plant, new),
    );
    for property in registered().filter(|property| !broke.contains(property)) {
        report.broken.push(format!("{property} has no real run that breaks it"));
    }
}

/// An actual rollback undoes what its run wrote, and a library run has no author code, so no machine can make
/// either leave anything for a property to call broken. That each is read at all shows in how often the
/// property that judges a rollback speaks: a run has actual rollbacks, and the same seed with library runs
/// read as rollbacks too, which changes nothing of what it does, has more.
fn a_rollback_and_a_library_run_are_judged(report: &mut Report) {
    let judged = |seed: u64, plant: Option<Plant>| {
        let mut guest = GuestListening::new();
        let options = Options {
            plant,
            ..Options::default()
        };
        // The run may end on its own library: all that counts is what hyp heard up to there.
        drop(run_seed::<TimersFail>(seed, options, &[], &mut guest));
        let frames = read_frames(guest.hyp.backend().socket(), &mut Vec::new());
        frames.heard.get("a_failed_run_leaves_nothing").copied().unwrap_or(0)
    };
    let (mut a_real_rollback_read, mut a_library_run_read) = (false, false);
    for seed in 0..MOST_SEEDS {
        let real = judged(seed, None);
        a_real_rollback_read |= real > 0;
        a_library_run_read |= judged(seed, Some(Plant::TimerRunsTakenAsFailed)) > real;
        if a_real_rollback_read && a_library_run_read {
            report
                .lines
                .push(format!("an actual rollback and a library run judged by seed {seed}"));
            break;
        }
    }
    if !a_real_rollback_read {
        report.broken.push("no real rollback of a run was judged".to_owned());
    }
    if !a_library_run_read {
        report
            .broken
            .push("no library run read as failed was judged".to_owned());
    }
}

/// What a scenario says of a transition comes second to what the library says of it, so a scenario's own
/// copy of a property can't decide. A check has two halves, and each is held to it apart: an event, and
/// a look at the world.
fn the_library_decides_before_a_scenario(report: &mut Report) {
    // A rollback is one event for both, with nothing before it to judge. Each seed from 0 is run until one shows the
    // case, up to MOST_SEEDS. A seed shows nothing of it when its run reads no commit as a rollback, or when the first
    // rollback the scenario speaks at is one hyp's library heard nothing broken in, a rollback that left nothing:
    // there was nothing for the library to decide first.
    let options = Options {
        plant: Some(Plant::RunsTakenAsFailed),
        ..Options::default()
    };
    let (mut decided, mut failed) = (None, false);
    for seed in 0..MOST_SEEDS {
        let mut guest = GuestListening {
            says_at_a_rollback: true,
            ..GuestListening::new()
        };
        match run_seed::<WritesAndTimers>(seed, options.clone(), &[], &mut guest) {
            Err(failure) if failure.message.starts_with("a_failed_run_leaves_nothing ") => {}
            Err(failure)
                if failure.message == SCENARIO_SAYS
                    && !read_frames(guest.hyp.backend().socket(), &mut Vec::new())
                        .broken
                        .contains("a_failed_run_leaves_nothing") =>
            {
                continue;
            }
            Err(failure) => {
                report.broken.push(format!(
                    "the library did not decide before a scenario, and the run said, at seed {seed}: {}",
                    failure.message
                ));
                failed = true;
                break;
            }
            Ok(_) => continue,
        }
        decided = Some(seed);
        break;
    }
    match decided {
        Some(seed) => report.lines.push(format!(
            "the library decides before a scenario: at a rollback, seed {seed}"
        )),
        None if failed => {}
        None => report.broken.push(format!(
            "no run of commits read as rollbacks, in {MOST_SEEDS} seeds, came to a rollback the library judged"
        )),
    }
    // Told of owner records no run can reach, the library calls the first actual one it reads broken, and a
    // claim's record shows in a world before any holder's event shows it. The scenario speaks there too. A seed whose
    // run goes to its end shows nothing of it, and the next is run, up to MOST_SEEDS.
    let (mut decided, mut failed) = (None, false);
    for seed in 0..MOST_SEEDS {
        let mut guest = GuestListening {
            says_of_a_world: true,
            ..GuestListening::new()
        };
        match run_seed::<WritesAndTimers>(seed, Options::default(), &records_ahead(), &mut guest) {
            Err(failure) if guest.said_of_a_world && failure.message.starts_with("owner_epoch_never_goes_back ") => {}
            Err(failure) => {
                report.broken.push(format!(
                    "the library did not decide before a scenario in a look at the world, and the run said, at seed {seed}: {}",
                    failure.message
                ));
                failed = true;
                break;
            }
            Ok(_) => continue,
        }
        decided = Some(seed);
        break;
    }
    match decided {
        Some(seed) => report.lines.push(format!(
            "the library decides before a scenario: in a look at the world, seed {seed}"
        )),
        None if failed => {}
        None => report.broken.push(format!(
            "no run told of owner records ahead of it, in {MOST_SEEDS} seeds, came to one the library judged"
        )),
    }
}

/// Every property on the list is evaluated by the simulator, once each is written, and hyp hears
/// nothing the simulator did not.
fn hold_against_the_list(evaluated: &Counts, heard: &Counts, report: &mut Report) {
    let list: Vec<&str> = registered().collect();
    if list.is_empty() {
        report.broken.push("no property is registered".to_owned());
    }
    let unique: BTreeSet<&str> = list.iter().copied().collect();
    if unique.len() != list.len() {
        report.broken.push("a property is registered twice".to_owned());
    }
    for property in &list {
        let by_simulator = evaluated.get(*property).copied().unwrap_or(0);
        let by_hyp = heard.get(*property).copied().unwrap_or(0);
        report
            .lines
            .push(format!("property {property} simulator={by_simulator} hyp={by_hyp}"));
        if by_simulator == 0 {
            report
                .broken
                .push(format!("{property} is registered and the simulator never evaluated it"));
        }
    }
    for (property, count) in heard {
        let by_simulator = evaluated.get(property).copied().unwrap_or(0);
        if *count != by_simulator {
            report.broken.push(format!(
                "hyp heard {property} {count} times, and the simulator evaluated it {by_simulator} times"
            ));
        }
        if !unique.contains(property.as_str()) {
            report
                .broken
                .push(format!("hyp heard {property}, which is not registered"));
        }
    }
    for property in evaluated.keys().filter(|p| !unique.contains(p.as_str())) {
        report
            .broken
            .push(format!("the simulator evaluated {property}, which is not registered"));
    }
}
