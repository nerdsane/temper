//! covers = ["S-READ-01", "S-POLICY-01"]
//! route = "dst"
//!
//! A machine no host has handed a door moves nothing, and it reads nothing either. There is no implicit permit and no
//! fallback, on a read as on a move: where no statement can be asked, none has let anyone through. So a node whose machine
//! lost its door between one start and the next (what wrapped it forgot to hand it on, as finding 49's did) tells no
//! caller of any kind what its log holds, and says that as an engine error, never as a record or as absent. Under the
//! seed's faults and workload no such read finds a record, on any answer.
use std::sync::atomic::{AtomicBool, Ordering};

use super::notes::{
    NotesApp, PAST_ANY_LEASE_MS, Watching, caller, move_body, must_apply, name, says, stopped, under_faults,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind::{self, AgentForPerson, Anonymous, App, Person, Platform};
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{MachineFrom, MoveReply, RefusedFor};
use temper_kernel::outcome::{CallEnded, FailureCode, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::overdue::OverduePace;
use temper_kernel::policy::MakesDoors;
use temper_kernel::scope::{ActorScope, InputError, RunningScope, ScopeHandle};
use temper_kernel::served::FindsTables;
use temper_kernel::start::{NotRecovered, ReadAnswer, StartFailure, StartRead};
use temper_kernel::{ActorMachine, DueTimer, MachineError, MakesMachine, OnNode, Txn};
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, Step, World};

const NOTE: &str = "note-doorless";
/// The node a script asks from.
const ASKS_FROM: u64 = 1;
const KINDS: [CallerKind; 5] = [Person, AgentForPerson, Anonymous, App, Platform];

/// From here on no machine is handed its door. A run is one process, on one thread.
static FORGETS: AtomicBool = AtomicBool::new(false);

/// The machine a node hosts, under what forgets to hand it its door once [`FORGETS`] is set.
#[derive(Debug)]
struct Forgets(<MachineFrom<NotesApp> as MakesMachine>::Machine);

impl Default for Forgets {
    fn default() -> Self {
        Self(<MachineFrom<NotesApp> as MakesMachine>::machine())
    }
}

impl ActorMachine for Forgets {
    const STARTS_ON_ITS_FIRST_SNAPSHOT: bool = true;

    fn runs_in(&mut self, running: Result<RunningScope, InputError>) -> Result<(), MachineError> {
        self.0.runs_in(running)
    }
    fn serves(&mut self, given: &impl FindsTables, actor: &ScopeHandle<ActorScope>) {
        self.0.serves(given, actor);
    }
    fn can_serve(&mut self, txn: &mut impl OnNode) -> bool {
        self.0.can_serve(txn)
    }
    /// What may hand a door again, so once the door is gone this follows nothing, as an app with one bundle does.
    fn follow_the_pointer(
        &mut self,
        row: Option<&[u8]>,
        given: &impl FindsTables,
        doors: &impl MakesDoors,
        running: Option<&RunningScope>,
    ) -> Result<(), MachineError> {
        if FORGETS.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.0.follow_the_pointer(row, given, doors, running)
    }
    fn keeps_overdue_to(&mut self, pace: OverduePace) {
        self.0.keeps_overdue_to(pace);
    }
    fn overdue_pace(&self) -> Option<&OverduePace> {
        self.0.overdue_pace()
    }
    fn answers_through(&mut self, doors: &impl MakesDoors, running: &RunningScope) {
        if !FORGETS.load(Ordering::Relaxed) {
            self.0.answers_through(doors, running);
        }
    }
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.start(txn)
    }
    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), NotRecovered> {
        self.0.recovered(running, txn)
    }
    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        self.0.read_at_start()
    }
    fn started_on(&mut self, read: StartRead) {
        self.0.started_on(read);
    }
    fn read_by_start(&self) -> StartRead {
        self.0.read_by_start()
    }
    fn told_on_nothing(
        &mut self,
        running: Option<&RunningScope>,
        request: &[u8],
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, MachineError> {
        self.0.told_on_nothing(running, request, now_ms)
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.0.handle(request, txn)
    }
    fn handle_on_node(
        &mut self,
        request: &[u8],
        given: &impl FindsTables,
        txn: &mut impl OnNode,
    ) -> Option<Result<Vec<u8>, MachineError>> {
        self.0.handle_on_node(request, given, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        self.0.on_give_up(timer, txn)
    }
}

fn read_body(kind: CallerKind, note: &str) -> Vec<u8> {
    ReadRequest {
        record: name("Note"),
        id: OpaqueId::new(note.to_owned()),
        principal: caller(kind),
    }
    .to_bytes()
    .expect("a read of this app has a form")
}

/// What a read comes to must be no record, once the door is gone.
fn holds_no_record(actor: &str, reply: &[u8]) -> Result<(), String> {
    match read_outcome(actor, CallEnded::Replied(reply)) {
        ReadOutcome::Found { fields, .. } => Err(format!(
            "{actor} has no door to ask, and a read of it was told {} fields",
            fields.len()
        )),
        _ => Ok(()),
    }
}

/// The rule of the run, and what the last call came to.
#[derive(Debug)]
struct Heard {
    rule: Watching,
    ended: Option<Event>,
}

impl Scenario for Heard {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let drawn = self.rule.next_request(rng)?;
        if rng.choose(2) == 0 {
            return Some(drawn);
        }
        let kind = KINDS[rng.choose(KINDS.len())];
        Some(Request {
            actor: NOTE.to_owned(),
            body: read_body(kind, NOTE),
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Event::Answered { actor, body, reply, .. } = event
            && FORGETS.load(Ordering::Relaxed)
            && ReadRequest::from_bytes(body).is_ok()
        {
            holds_no_record(actor, reply)?;
        }
        if matches!(event, Event::Answered { .. } | Event::NotAnswered { .. }) {
            self.ended = Some(event.clone());
        }
        self.rule.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.rule.in_node(node)
    }
}

fn answered(
    sim: &mut Sim<Forgets>,
    heard: &mut Heard,
    seed: u64,
    actor: &str,
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    heard.ended = None;
    sim.send(ASKS_FROM, actor, body, heard)?;
    sim.drive(heard, |_| true, |_| false)?;
    if heard.ended.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, heard)?;
    }
    match heard.ended.take() {
        Some(Event::Answered { reply, .. }) => Ok(reply),
        other => Err(stopped(sim, seed, format!("{actor} was asked and ended in {other:?}"))),
    }
}

fn script(sim: &mut Sim<Forgets>, heard: &mut Heard, seed: u64) -> Result<(), Failure> {
    must_apply(sim, &mut heard.rule, seed, ("NoteOpen", NOTE, Person))?;
    must_apply(sim, &mut heard.rule, seed, ("NoteTouch", NOTE, Person))?;
    // Every node goes down with the door, and comes back without it.
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    FORGETS.store(true, Ordering::Relaxed);
    for node in &up {
        sim.apply(Step::Crash(*node), heard)?;
    }
    sim.apply(Step::Advance(PAST_ANY_LEASE_MS), heard)?;
    for node in &up {
        sim.apply(Step::Boot(*node), heard)?;
    }
    sim.drive(heard, |_| true, |_| false)?;
    for kind in KINDS {
        let reply = answered(sim, heard, seed, NOTE, &read_body(kind, NOTE))?;
        holds_no_record(NOTE, &reply).map_err(|why| stopped(sim, seed, why))?;
        let said = read_outcome(NOTE, CallEnded::Replied(&reply));
        if !matches!(
            said,
            ReadOutcome::Failed {
                code: FailureCode::PolicyEngine,
                ..
            }
        ) {
            return Err(stopped(
                sim,
                seed,
                format!("a read with no door to ask must end as an engine error, and {kind:?} was told {said:?}"),
            ));
        }
    }
    let key = heard.rule.key();
    let reply = answered(sim, heard, seed, NOTE, &move_body("NoteTouch", NOTE, Person, &key))?;
    if !matches!(
        MoveReply::from_bytes(&reply),
        Ok(MoveReply::Refused {
            reason: RefusedFor::EngineError { .. }
        })
    ) {
        return Err(stopped(
            sim,
            seed,
            "a move with no door to ask must end as an engine error".to_owned(),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    FORGETS.store(false, Ordering::Relaxed);
    let mut heard = Heard {
        rule: Watching::with(says),
        ended: None,
    };
    let mut sim = match Sim::<Forgets>::start(seed, under_faults(), &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut heard, seed).and_then(|()| {
        heard.rule.working = true;
        sim.run(&mut heard)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
