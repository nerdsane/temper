//! covers = ["S-READ-02", "S-POLICY-01"]
//! route = "dst"
//!
//! A node's door decides a request on an actor with no files, with a machine no host has handed a policy door, so what
//! the policy decides isn't its to say. A move that gets as far as the policy goes to the actor, and an ask about one
//! must too (`POST /api/authorize`, for an absent id, from the initial action's check). So whoever a statement permits
//! hears that it may, whoever none permits hears that it may not, and neither hears the machine has no door. An ask
//! writes nothing, and the move it asked about still commits as its first. The rule of every default-deny scenario
//! holds on every view of every log, and under the seed's faults and workload for the rest of the run.
use super::notes::{Notes, PAST_ANY_LEASE_MS, Watching, caller, move_body, name, says, stopped, under_faults};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind::{self, AgentForPerson, Anonymous, App, Person, Platform};
use temper_ir::values::OpaqueId;
use temper_kernel::asked::{AskedAnswer, AskedMove};
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, World};

/// The node a script asks from.
const ASKS_FROM: u64 = 1;
/// How many times a caller asks a door whose listing keeps failing, under faults that end.
const DOOR_ASKS: usize = 16;

/// The rule of every scenario here, and what the last call came to.
#[derive(Debug)]
struct Heard {
    rule: Watching,
    ended: Option<Event>,
}

impl Scenario for Heard {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.rule.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if matches!(event, Event::Answered { .. } | Event::NotAnswered { .. }) {
            self.ended = Some(event.clone());
        }
        self.rule.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.rule.in_node(node)
    }
}

/// One call through a node's door, as a caller's goes, and what it was answered. A caller told there was no connection,
/// by a fault the seed drew on the door's listing or a node that died with its listing out, asks again as any caller may:
/// nothing ran.
fn through_the_door(
    sim: &mut Sim<Notes>,
    heard: &mut Heard,
    seed: u64,
    actor: &str,
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    for _ in 0..DOOR_ASKS {
        heard.ended = None;
        sim.call(ASKS_FROM, actor, body, heard)?;
        sim.drive(heard, |_| true, |_| false)?;
        if heard.ended.is_none() {
            let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
            sim.pass(PAST_ANY_LEASE_MS, &up, heard)?;
        }
        match heard.ended.take() {
            Some(Event::Answered { reply, .. }) => return Ok(reply),
            Some(event) if event.found_no_connection() && !sim.listings_fail() => {}
            other => return Err(stopped(sim, seed, format!("{actor} was asked and ended in {other:?}"))),
        }
    }
    Err(stopped(
        sim,
        seed,
        format!("{actor} was asked through the door {DOOR_ASKS} times and no listing ended"),
    ))
}

fn ask(
    sim: &mut Sim<Notes>,
    heard: &mut Heard,
    seed: u64,
    (called, record, kind): (&str, &str, CallerKind),
) -> Result<AskedAnswer, Failure> {
    let request = MoveRequest {
        action: name(called),
        record: OpaqueId::new(record.to_owned()),
        input: vec![],
        principal: caller(kind),
        key: String::new(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    let asked = AskedMove {
        request,
        repeat_only: false,
    };
    let body = asked
        .to_bytes()
        .map_err(|why| stopped(sim, seed, format!("an ask has no form: {why:?}")))?;
    let reply = through_the_door(sim, heard, seed, record, &body)?;
    AskedAnswer::from_bytes(&reply).map_err(|why| {
        stopped(
            sim,
            seed,
            format!("an ask about {called} on {record} heard what does not read: {why:?}"),
        )
    })
}

fn allowed(
    sim: &mut Sim<Notes>,
    heard: &mut Heard,
    seed: u64,
    (called, record, kind): (&str, &str, CallerKind),
) -> Result<(), Failure> {
    match ask(sim, heard, seed, (called, record, kind))? {
        AskedAnswer::Allowed { .. } => Ok(()),
        other => Err(stopped(
            sim,
            seed,
            format!("a statement lets {kind:?} move {called} on {record}, and an ask heard {other:?}"),
        )),
    }
}

fn refused_as(
    sim: &mut Sim<Notes>,
    heard: &mut Heard,
    seed: u64,
    (called, record, kind): (&str, &str, CallerKind),
    wanted: &RefusedFor,
) -> Result<(), Failure> {
    match ask(sim, heard, seed, (called, record, kind))? {
        AskedAnswer::Refused { reason, .. } if reason == *wanted => Ok(()),
        other => Err(stopped(
            sim,
            seed,
            format!("an ask of {kind:?} about {called} on {record} must hear {wanted:?}, and heard {other:?}"),
        )),
    }
}

fn applied(sim: &mut Sim<Notes>, heard: &mut Heard, seed: u64, called: &str, record: &str) -> Result<(), Failure> {
    let key = heard.rule.key();
    let body = move_body(called, record, Person, &key);
    let reply = through_the_door(sim, heard, seed, record, &body)?;
    match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Applied { .. }) => Ok(()),
        other => Err(stopped(
            sim,
            seed,
            format!("{called} on {record} is permitted, and it answered {other:?}"),
        )),
    }
}

fn script(sim: &mut Sim<Notes>, heard: &mut Heard, seed: u64) -> Result<(), Failure> {
    const NOTE: &str = "note-asked";
    const BARE: &str = "bare-asked";
    // An absent id, from the initial action's check.
    allowed(sim, heard, seed, ("NoteOpen", NOTE, Person))?;
    allowed(sim, heard, seed, ("NoteOpen", NOTE, AgentForPerson))?;
    for kind in [Anonymous, App, Platform] {
        refused_as(sim, heard, seed, ("NoteOpen", NOTE, kind), &RefusedFor::PolicyRefused)?;
    }
    refused_as(sim, heard, seed, ("BareOpen", BARE, Person), &RefusedFor::PolicyRefused)?;
    refused_as(sim, heard, seed, ("NoteTouch", NOTE, Person), &RefusedFor::NoSuchRecord)?;
    // None of that wrote anything: the first move is still the first.
    applied(sim, heard, seed, "NoteOpen", NOTE)?;
    // Now the actor is there, and it answers as it did.
    allowed(sim, heard, seed, ("NoteTouch", NOTE, Person))?;
    refused_as(sim, heard, seed, ("NotePin", NOTE, Person), &RefusedFor::PolicyRefused)?;
    refused_as(
        sim,
        heard,
        seed,
        ("NoteTouch", NOTE, Anonymous),
        &RefusedFor::PolicyRefused,
    )?;
    refused_as(sim, heard, seed, ("NoteOpen", NOTE, Person), &RefusedFor::RecordExists)
}

pub fn run(seed: u64) -> Ending {
    let mut heard = Heard {
        rule: Watching::with(says),
        ended: None,
    };
    let mut sim = match Sim::<Notes>::start(seed, under_faults(), &mut heard) {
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
