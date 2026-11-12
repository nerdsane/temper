//! covers = ["S-WORK-05"]
//! route = "dst"
//!
//! The door names a record's actor by its set and its id, `Depot-<id>`, so a record a move names by its id is reached
//! under that name. A message from an actor so named goes to the actor the door would ask for its receiver, whose log
//! decides it once, and no actor named by the id alone is made. Its end comes back to the actor that sent it, on the
//! path that actor declared.
use super::parcels::{
    NODES, Parcels, READY_DEPOT, SOON_MS, Watching, actions_of, app, ask, committed_at, decisions_of, name, no_faults,
    outcomes_of, scripted, set_of, stopped, the_agent,
};
use crate::Ending;
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{MessageEnded, MoveRequest};
use temper_sim::{Failure, Sim};

const ORDER: &str = "o-sent";
const ORDER_ACTOR: &str = "Order-o-sent";
const DEPOT_ACTOR: &str = "Depot-d-ready";

/// This action on the record with this id, as the door asks it of the actor it names.
fn asked(
    sim: &mut Sim<Parcels>,
    checks: &mut Watching,
    seed: u64,
    to: (u64, &str),
    on: (&str, &str),
) -> Result<u64, Failure> {
    let (action, record) = on;
    let Some(set) = set_of(&app(), action) else {
        return Err(stopped(sim, seed, format!("{action} is not this app's action")));
    };
    let request = MoveRequest {
        set,
        action: name(action),
        record: OpaqueId::new(record.to_owned()),
        input: vec![],
        principal: the_agent(),
        key: checks.next_key(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    let body = request.to_bytes().expect("a request of this app has a form");
    let reply = ask(sim, checks, seed, to, &body)?;
    committed_at(sim, seed, action, &reply)
}

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    asked(sim, checks, seed, (3, DEPOT_ACTOR), ("Stock", READY_DEPOT))?;
    asked(sim, checks, seed, (2, ORDER_ACTOR), ("Open", ORDER))?;
    let shipped = asked(sim, checks, seed, (1, ORDER_ACTOR), ("Ship", ORDER))?;
    sim.pass(SOON_MS, &NODES, checks)?;

    if !checks.seen(READY_DEPOT).is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a message went to an actor named by its id alone, {READY_DEPOT}, whose log holds {:?}, and the door reads {DEPOT_ACTOR}",
                actions_of(checks.seen(READY_DEPOT))
            ),
        ));
    }
    let decided = decisions_of(checks.seen(DEPOT_ACTOR));
    if !matches!(decided[..], [one] if one.refused.is_none() && !one.written.is_empty()) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{DEPOT_ACTOR} was sent one message, and its log holds {:?}",
                actions_of(checks.seen(DEPOT_ACTOR))
            ),
        ));
    }
    // `Ship`'s message is the last of its follow-ons.
    let log = checks.seen(ORDER_ACTOR);
    let ended: Vec<_> = outcomes_of(log, shipped, 2)
        .iter()
        .map(|commit| {
            (
                commit.action.clone(),
                commit.message_outcome.as_ref().map(|one| one.ended.clone()),
            )
        })
        .collect();
    let on_its_path = matches!(&ended[..], [(path, Some(MessageEnded::Applied))] if *path == name("Received"));
    if !on_its_path {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ORDER_ACTOR}'s message was applied, and its log says {ended:?}: {:?}",
                actions_of(log)
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
