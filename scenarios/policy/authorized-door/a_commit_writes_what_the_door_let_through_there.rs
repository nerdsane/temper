//! covers = ["S-AUTH-04", "S-POLICY-01", "S-AUTH-07"]
//! route = "dst"
//!
//! Every state change, whatever its cause, needs a value for each record it writes, bound to that record and to the
//! position the commit fills. So on every view of every log a commit that wrote a record at a position wrote it under a
//! value the real engine gave for that record at that position: not one it gave for the position after, or for the
//! record beside it, or for a move before. A line a statement forbids is refused though its parent may be written, so a
//! move asks of each record it writes. A move that holds grants and one under an If-Match ask as any other. An intent, a
//! message and a timer's fire no statement permits each leave their refusal and write nothing, whoever asked for them,
//! and those a statement permits to their asker commit as their asker. The same holds under the seed's faults and
//! workload.
use super::witnessed::{
    ASKS_FROM, BANNED, FINE, Heard, PAST_ANY_LEASE_MS, REMINDER_MS, TOLD, Witness, at_the_door, move_body,
    move_request, refused_for, serving, table,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind::{self, Anonymous, Person};
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{Conditional, MachineFrom, MoveReply, MoveTable, RefusedFor, Serving};
use temper_kernel::policy::{Authority, PolicyDoor};
use temper_sim::{Failure, NodeView, Options, Sim};
use temper_step::TransitionTable;

const THE_ORDER: &str = "order-script";
const STEPS_UNDER_FAULTS: usize = 3_000;

/// What these actors serve, under a witness over the real engine.
#[derive(Debug)]
pub struct Witnessed;
impl MoveTable for Witnessed {
    fn table() -> TransitionTable {
        table()
    }
    fn serving() -> Serving {
        serving()
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        Some((Box::new(Witness::over_the_app()), Authority::default()))
    }
}
type Node = MachineFrom<Witnessed>;

fn failed(sim: &Sim<Node>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// These bytes to this order's actor, as a node's door names it, with no faults drawn and no time passing unless the
/// work needs it, and what it answered.
fn sent(sim: &mut Sim<Node>, heard: &mut Heard, seed: u64, order: &str, body: &[u8]) -> Result<Vec<u8>, Failure> {
    heard.reply = None;
    heard.not_answered = None;
    sim.send(ASKS_FROM, &at_the_door(order), body, heard)?;
    sim.drive(heard, |_| true, |_| false)?;
    if heard.reply.is_none() && heard.not_answered.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, heard)?;
    }
    match heard.reply.take() {
        Some(reply) => Ok(reply),
        None => {
            let said = heard.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
            Err(failed(sim, seed, format!("{order} was asked and said {said}")))
        }
    }
}

/// One move, and what it answered.
fn ask(
    sim: &mut Sim<Node>,
    heard: &mut Heard,
    seed: u64,
    asked: (&str, &str, CallerKind),
    input: &[(&str, &str)],
) -> Result<Vec<u8>, Failure> {
    let key = heard.key();
    let body = move_body(asked, input, &key).map_err(|why| failed(sim, seed, why))?;
    sent(sim, heard, seed, asked.1, &body)
}

/// The same move as one that holds grants, and as one under an If-Match: every way a move comes in asks the door.
fn every_other_way_in(
    sim: &mut Sim<Node>,
    heard: &mut Heard,
    seed: u64,
    kind: CallerKind,
) -> Result<Vec<Vec<u8>>, Failure> {
    let input = [("tag", FINE)];
    let asked = ("OrderRetag", THE_ORDER, kind);
    let granted = GrantedMove {
        request: move_request(asked, &input, &heard.key()),
        grants: vec![],
    };
    let conditional = Conditional {
        request: move_request(asked, &input, &heard.key()),
        if_match: None,
        pinned: None,
    };
    let bodies = [granted.to_bytes(), conditional.to_bytes()];
    let mut replies = vec![];
    for body in bodies {
        let body = body.map_err(|why| failed(sim, seed, format!("a move has no form: {why:?}")))?;
        replies.push(sent(sim, heard, seed, THE_ORDER, &body)?);
    }
    Ok(replies)
}

fn applies(
    sim: &mut Sim<Node>,
    heard: &mut Heard,
    seed: u64,
    (called, order): (&str, &str),
    input: &[(&str, &str)],
) -> Result<(), Failure> {
    let reply = ask(sim, heard, seed, (called, order, Person), input)?;
    match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Applied { .. }) => Ok(()),
        other => Err(failed(
            sim,
            seed,
            format!("{called} on {order} is permitted, and it answered {other:?}"),
        )),
    }
}

fn refused(
    sim: &mut Sim<Node>,
    heard: &mut Heard,
    seed: u64,
    asked: (&str, &str, CallerKind),
    input: &[(&str, &str)],
) -> Result<(), Failure> {
    let reply = ask(sim, heard, seed, asked, input)?;
    if refused_for(&reply) == Some(RefusedFor::PolicyRefused) {
        return Ok(());
    }
    let (called, order, kind) = asked;
    let said = MoveReply::from_bytes(&reply);
    Err(failed(
        sim,
        seed,
        format!("{kind:?} moving {called} on {order} must be refused by policy, and it answered {said:?}"),
    ))
}

fn script(sim: &mut Sim<Node>, heard: &mut Heard, seed: u64) -> Result<(), Failure> {
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    applies(sim, heard, seed, ("OrderOpen", TOLD), &[("tag", FINE)])?;
    applies(sim, heard, seed, ("OrderOpen", THE_ORDER), &[("tag", FINE)])?;
    applies(sim, heard, seed, ("OrderRetag", THE_ORDER), &[("tag", FINE)])?;
    applies(
        sim,
        heard,
        seed,
        ("OrderAddLine", THE_ORDER),
        &[("tag", FINE), ("line", "a")],
    )?;
    // Its parent would be written, and the line it spawns is what a statement forbids.
    let banned = [("tag", BANNED), ("line", "b")];
    refused(sim, heard, seed, ("OrderAddLine", THE_ORDER, Person), &banned)?;
    refused(sim, heard, seed, ("OrderRetag", THE_ORDER, Anonymous), &[("tag", FINE)])?;
    for reply in every_other_way_in(sim, heard, seed, Anonymous)? {
        if refused_for(&reply) != Some(RefusedFor::PolicyRefused) {
            let said = MoveReply::from_bytes(&reply);
            return Err(failed(
                sim,
                seed,
                format!("no statement permits this, and it answered {said:?}"),
            ));
        }
    }
    for reply in every_other_way_in(sim, heard, seed, Person)? {
        if !matches!(MoveReply::from_bytes(&reply), Ok(MoveReply::Applied { .. })) {
            let said = MoveReply::from_bytes(&reply);
            return Err(failed(
                sim,
                seed,
                format!("a statement permits this, and it answered {said:?}"),
            ));
        }
    }
    // Each of these a person may ask, and none of them may do what it asks for.
    applies(sim, heard, seed, ("OrderLater", THE_ORDER), &[])?;
    applies(sim, heard, seed, ("OrderTell", THE_ORDER), &[])?;
    applies(sim, heard, seed, ("OrderArm", THE_ORDER), &[])?;
    let due = u64::try_from(REMINDER_MS).unwrap_or(u64::MAX);
    sim.pass(due.saturating_add(PAST_ANY_LEASE_MS), &up, heard)?;
    let wanted = [
        (THE_ORDER, "OrderSettle"),
        (THE_ORDER, "OrderRemind"),
        (TOLD, "OrderTold"),
    ];
    for (order, action) in wanted {
        let actor = at_the_door(order);
        if !heard.refused_moves.contains(&(actor.clone(), action.to_owned())) {
            return Err(failed(
                sim,
                seed,
                format!("{action} on {actor} came due, and no view of its log holds its refusal"),
            ));
        }
    }
    // A person may ask for these and may do what they ask for, and only a person may, so each commits as its asker.
    applies(sim, heard, seed, ("OrderLaterAllowed", THE_ORDER), &[])?;
    applies(sim, heard, seed, ("OrderTellAllowed", THE_ORDER), &[])?;
    sim.pass(PAST_ANY_LEASE_MS, &up, heard)?;
    let wrote = [
        (THE_ORDER, "OrderSettled"),
        (THE_ORDER, "OrderHeardBack"),
        (TOLD, "OrderToldAllowed"),
    ];
    for (order, action) in wrote {
        let actor = at_the_door(order);
        if !heard.written_moves.contains(&(actor.clone(), action.to_owned())) {
            return Err(failed(
                sim,
                seed,
                format!("a statement lets its asker make {action} on {actor}, and no view of its log holds it"),
            ));
        }
    }
    // None of that changed its status, so what a person may do they still may.
    applies(sim, heard, seed, ("OrderRetag", THE_ORDER), &[("tag", FINE)])?;
    applies(sim, heard, seed, ("OrderRetag", TOLD), &[("tag", FINE)])
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    };
    let mut heard = Heard::default();
    let mut sim = match Sim::<Node>::start(seed, options, &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut heard, seed)
        .and_then(|()| {
            heard.working = true;
            sim.run(&mut heard)
        })
        .and_then(|()| {
            if heard.read_writes == 0 {
                return Err(failed(&sim, seed, "no commit that wrote a record was read".to_owned()));
            }
            Ok(())
        });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
