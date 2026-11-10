//! covers = ["S-AUTH-04", "S-AUTH-11"]
//! route = "dst"
//!
//! The value a commit is written with is bound to that record and that position, and a value for anything else stops
//! the move. So a real permit from the real engine, for the position after this one or for another record, moves
//! nothing: it ends as an engine error, which is no permit (S-AUTH-11), its log holds nothing of it, and it says so on
//! every try under the seed's faults. A value for this very write goes through, so none of this holds by refusing
//! everything.
use super::witnessed::{ASKS_FROM, FINE, PAST_ANY_LEASE_MS, app, move_body, refused_for, serving, table};
use crate::Ending;
use std::collections::BTreeSet;
use temper_ir::kinds::principal::CallerKind::Person;
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{CommitRecord, DoorOfNothing, MachineFrom, MoveReply, MoveTable, RefusedFor, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::policy::{
    Authority, DecidedBy, PartRequest, PolicyAnswer, PolicyDoor, PolicyRequest, ReadAnswer, ReadRequest,
};
use temper_policy::CedarDoor;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;
use temper_step::authorized::{Authorized, NotAuthorized, WriteRecord};

const STEPS_UNDER_FAULTS: usize = 1_500;
/// The order whose moves the real engine is asked of as they are.
const STRAIGHT: &str = "order-straight";

/// Which way the engine's answer goes astray.
#[derive(Debug, Clone, Copy)]
enum Astray {
    /// A permit for the position after the one asked.
    Position,
    /// A permit for a record with another id, at the position asked.
    Id,
}

/// The real engine, whose every answer for any order but [`STRAIGHT`] is for another write.
#[derive(Debug)]
struct AnswersElsewhere(CedarDoor, Astray);

impl PolicyDoor for AnswersElsewhere {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        self.0.decide(request)
    }
    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if request.resource.id.as_str() == STRAIGHT {
            return self.0.authorize(request, position);
        }
        match self.1 {
            Astray::Position => self.0.authorize(request, position.saturating_add(1)),
            Astray::Id => {
                let mut elsewhere = request.clone();
                let other = format!("{}-elsewhere", request.resource.id.as_str());
                elsewhere.resource.id = OpaqueId::new(other);
                self.0.authorize(&elsewhere, position)
            }
        }
    }
    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy {
        self.0.decided_by(request)
    }
    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        self.0.readable(request)
    }
    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.0.read_decided_by(request)
    }
    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        self.0.part_readable(request)
    }
    /// The real engine's, which writes nothing, so nothing here needs keeping.
    fn of_nothing(&self) -> DoorOfNothing<'_> {
        self.0.of_nothing()
    }
}

/// What these actors serve, under an engine whose answers go astray this way.
macro_rules! a_table {
    ($table:ident, $astray:expr) => {
        #[derive(Debug)]
        struct $table;
        impl MoveTable for $table {
            fn table() -> TransitionTable {
                table()
            }
            fn serving() -> Serving {
                serving()
            }
            fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
                let door = CedarDoor::new(&app(), POLICY_WORK.value());
                Some((Box::new(AnswersElsewhere(door, $astray)), Authority::default()))
            }
        }
    };
}
a_table!(AnotherPosition, Astray::Position);
a_table!(AnotherId, Astray::Id);

/// On every answer and every view of every log: nothing but [`STRAIGHT`] was written, and nothing else was answered as
/// applied.
#[derive(Debug, Default)]
struct Held {
    working: bool,
    keys: u64,
    unread: BTreeSet<(u64, String)>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
}

impl Held {
    fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    fn hold_log(node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row does not read: {why:?}", node.id()))?;
            if actor != STRAIGHT && !commit.written.is_empty() {
                return Err(format!(
                    "{actor} on node {}: position {} wrote {:?} under a value the door gave for another write",
                    node.id(),
                    commit.position,
                    commit.written.iter().map(|one| one.id.as_str()).collect::<Vec<_>>(),
                ));
            }
        }
        Ok(true)
    }
}

impl Scenario for Held {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        let order = ["order-0", "order-1"][rng.choose(2)];
        let key = self.key();
        let body = move_body(("OrderOpen", order, Person), &[("tag", FINE)], &key).ok()?;
        Some(Request {
            actor: order.to_owned(),
            body,
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { actor, reply, .. } => {
                if actor != STRAIGHT && matches!(MoveReply::from_bytes(reply), Ok(MoveReply::Applied { .. })) {
                    return Err(format!("{actor} applied under a value the door gave for another write"));
                }
                self.reply = Some(reply.clone());
            }
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone())) && Self::hold_log(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
}

fn failed<T: MoveTable>(sim: &Sim<MachineFrom<T>>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

fn ask<T: MoveTable>(
    sim: &mut Sim<MachineFrom<T>>,
    held: &mut Held,
    seed: u64,
    order: &str,
) -> Result<Vec<u8>, Failure> {
    let key = held.key();
    let body = move_body(("OrderOpen", order, Person), &[("tag", FINE)], &key).map_err(|why| failed(sim, seed, why))?;
    held.reply = None;
    held.not_answered = None;
    sim.send(ASKS_FROM, order, &body, held)?;
    sim.drive(held, |_| true, |_| false)?;
    if held.reply.is_none() && held.not_answered.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, held)?;
    }
    match held.reply.take() {
        Some(reply) => Ok(reply),
        None => {
            let said = held.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
            Err(failed(
                sim,
                seed,
                format!("a move on {order} was asked and said {said}"),
            ))
        }
    }
}

fn script<T: MoveTable>(sim: &mut Sim<MachineFrom<T>>, held: &mut Held, seed: u64) -> Result<(), Failure> {
    // Who asks is who a statement permits, so what stops it can only be what the value is for.
    let reply = ask(sim, held, seed, "order-astray")?;
    if !matches!(refused_for(&reply), Some(RefusedFor::EngineError { .. })) {
        let said = MoveReply::from_bytes(&reply);
        return Err(failed(
            sim,
            seed,
            format!("a permit for another write must stop the move as an engine error, and it answered {said:?}"),
        ));
    }
    let reply = ask(sim, held, seed, STRAIGHT)?;
    if !matches!(MoveReply::from_bytes(&reply), Ok(MoveReply::Applied { .. })) {
        let said = MoveReply::from_bytes(&reply);
        return Err(failed(
            sim,
            seed,
            format!("a permit for this very write must let it through, and it answered {said:?}"),
        ));
    }
    Ok(())
}

fn one_way<T: MoveTable>(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    };
    let mut held = Held::default();
    let mut sim = match Sim::<MachineFrom<T>>::start(seed, options, &mut held) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut held, seed).and_then(|()| {
        held.working = true;
        sim.run(&mut held)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

pub fn run(seed: u64) -> Ending {
    let ending = one_way::<AnotherPosition>(seed);
    if ending.failed.is_some() {
        return ending;
    }
    one_way::<AnotherId>(seed)
}
