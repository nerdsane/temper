//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! A refusal carries only what its caller may read. Someone with no statement behind them hears the same thing of a
//! ticket whatever state it is in, and not which guard or status stopped them, while someone who may make the move hears
//! exactly that. On every transition, under the seed's faults, no refusal's bytes or words hold what a ticket holds, and
//! a caller who may do nothing here never hears what state one is in.
use super::desk::{
    BOB, CAROL, Drawn, RITA, Script, Served, THE_AMOUNT, could_not_start, id, int, name, one_node, person, read_request,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_kernel::commit::MoveRequest;
use temper_kernel::refusal::{RefusedBy, WouldPass};
use temper_sim::{Failure, FaultKind, Options};

const TICKETS: [&str; 3] = ["t0", "t1", "t2"];
const STEPS_UNDER_FAULTS: usize = 2_000;

fn on_one_node() -> Options {
    Options {
        steps: STEPS_UNDER_FAULTS,
        faults: vec![
            FaultKind::CrashRestart,
            FaultKind::CrashInCommit,
            FaultKind::MessageLost,
            FaultKind::MessageDelayed,
            FaultKind::MessageDuplicated,
            FaultKind::StoreReplyLost,
            FaultKind::TornWrite,
            FaultKind::ClockSkew,
        ],
        ..one_node()
    }
}

fn the_same_in_every_state(run: &mut Script<Served>) -> Result<(), Failure> {
    let ticket = "t0";
    let (bob, carol) = (person(BOB), person(CAROL));
    run.opened(ticket, THE_AMOUNT)?;

    // Each of these would be stopped by the ticket's state, if policy let the caller get that far.
    let when_open = run.refused(&carol, "Hold", ticket, vec![])?;
    if !matches!(when_open.refused_by, RefusedBy::NoStatement) {
        return run.fail(format!("carol may not make this move, and heard {when_open:?}"));
    }
    let of_the_guard = run.refused(&carol, "Close", ticket, vec![])?;
    if !matches!(of_the_guard.refused_by, RefusedBy::NoStatement) {
        return run.fail(format!(
            "carol may not make this move, and heard its guard: {of_the_guard:?}"
        ));
    }
    run.applies(&person(RITA), "Hold", ticket, vec![])?;
    let when_held = run.refused(&carol, "Hold", ticket, vec![])?;
    if when_open != when_held {
        return run.fail(format!(
            "what carol hears tells a ticket's state: {when_open:?} when open and {when_held:?} when held"
        ));
    }
    // Whoever may make the move hears what the state says.
    let told = run.refused(&bob, "Hold", ticket, vec![])?;
    let statuses = WouldPass::Statuses {
        statuses: vec![name("Open")],
    };
    if told.would_pass != statuses {
        return run.fail(format!("bob may make this move, and heard {told:?}"));
    }
    run.applies(&bob, "Release", ticket, vec![])
}

fn seed_load(run: &mut Script<Served>) {
    let people = [person(BOB), person(CAROL), person(RITA)];
    for who in &people {
        for ticket in TICKETS {
            let actor = ticket.to_owned();
            run.ear.load.push(Drawn::Read(actor.clone(), read_request(who, ticket)));
            for action in ["Hold", "Release", "Close", "Pay", "Purge", "Nobody"] {
                let asked = MoveRequest {
                    action: name(action),
                    record: id(ticket),
                    input: vec![],
                    principal: who.clone(),
                    key: String::new(),
                    trace_context: vec![],
                    platform_positions: vec![],
                };
                run.ear.load.push(Drawn::Move(actor.clone(), asked));
            }
            let opens = MoveRequest {
                action: name("Open"),
                record: id(ticket),
                input: vec![
                    ("note".to_owned(), Value::Text(super::desk::THE_NOTE.to_owned())),
                    ("amount".to_owned(), int(THE_AMOUNT)),
                ],
                principal: who.clone(),
                key: String::new(),
                trace_context: vec![],
                platform_positions: vec![],
            };
            run.ear.load.push(Drawn::Move(actor, opens));
        }
    }
}

fn script(run: &mut Script<Served>) -> Result<(), Failure> {
    the_same_in_every_state(run)?;
    seed_load(run);
    run.sim.run(&mut run.ear)
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Served>::start(seed, on_one_node()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
