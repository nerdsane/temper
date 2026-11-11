//! covers = ["S-READ-02", "S-POLICY-06"]
//! route = "dst"
//!
//! An ask about a move (`POST /api/authorize`) is the move's own check, and a caller may ask only about itself, so it
//! hears what its own move would. A caller no statement lets make a move hears that it may not, whatever state the
//! ticket is in, as `a_refusal_says_nothing_its_caller_may_not_read` holds of the move, and an ask is no way round
//! that. Someone who may make the move hears what stopped it. An ask writes nothing, and on every transition under the
//! seed's faults a stranger's ask says nothing of what state a ticket is in.
use super::desk::{
    BOB, CAROL, GUARD_SENTENCE, RITA, Script, Served, THE_AMOUNT, carols_agent, could_not_start, id, int, name,
    one_node, person,
};
use crate::Ending;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::Value;
use temper_kernel::asked::{AskedAnswer, AskedMove};
use temper_kernel::commit::{MoveRequest, RefusedFor};
use temper_kernel::refusal::RefusedBy;
use temper_sim::{Event, Failure, FaultKind, Options, Request, Scenario, Schedule, World};

const TICKET: &str = "t-asked";
const TICKETS: [&str; 3] = ["t0", "t1", "t2"];
const STEPS_UNDER_FAULTS: usize = 2_000;
/// What a seed asks about, each of which some state of a ticket stops.
const ASKED: [&str; 5] = ["Hold", "Release", "Close", "Pay", "Reopen"];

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

/// What someone who may do nothing on a ticket may hear of a move on one that is there.
const fn a_stranger_may_hear(reason: &RefusedFor) -> bool {
    matches!(
        reason,
        RefusedFor::PolicyRefused | RefusedFor::NoSuchRecord | RefusedFor::RecordExists | RefusedFor::UndeclaredAction
    )
}

fn asked_about(ticket: &str, action: &str, who: &Principal) -> Result<Vec<u8>, String> {
    let request = MoveRequest {
        set: name("Ticket"),
        action: name(action),
        record: id(ticket),
        input: vec![],
        principal: who.clone(),
        key: String::new(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    let asked = AskedMove {
        request,
        repeat_only: false,
    };
    asked.to_bytes().map_err(|why| format!("an ask has no form: {why:?}"))
}

/// The rule of the run: what a stranger's ask comes back with, on every answer, whatever the faults do.
#[derive(Debug, Default)]
struct Asks;

impl Scenario for Asks {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let ticket = TICKETS[rng.choose(TICKETS.len())];
        let action = ASKED[rng.choose(ASKED.len())];
        let who = if rng.choose(2) == 0 {
            person(CAROL)
        } else {
            carols_agent()
        };
        Some(Request {
            actor: ticket.to_owned(),
            body: asked_about(ticket, action, &who).ok()?,
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let Event::Answered { body, reply, .. } = event else {
            return Ok(());
        };
        let Ok(asked) = AskedMove::from_bytes(body) else {
            return Ok(());
        };
        let who = asked.request.principal.id().as_str();
        match AskedAnswer::from_bytes(reply) {
            Ok(AskedAnswer::Refused { reason, .. }) if a_stranger_may_hear(&reason) => Ok(()),
            Ok(said) => Err(format!(
                "{who} may do nothing on a ticket and heard this of {}: {said:?}",
                asked.request.action.as_str()
            )),
            Err(why) => Err(format!("an ask's answer does not read: {why:?}")),
        }
    }
}

/// What an ask comes back with.
fn ask(run: &mut Script<Served>, who: &Principal, action: &str) -> Result<AskedAnswer, Failure> {
    let body = asked_about(TICKET, action, who).or_else(|why| run.fail(why))?;
    let answered = run.call(TICKET, &body)?;
    let Event::Answered { reply, .. } = &answered else {
        return run.fail(format!("an ask about {action} ended in {answered:?}"));
    };
    AskedAnswer::from_bytes(reply).or_else(|why| run.fail(format!("an ask's answer does not read: {why:?}")))
}

/// A stranger hears of this ask what their own move would: that they may not.
fn stranger_hears_no_more(run: &mut Script<Served>, who: &Principal, action: &str, state: &str) -> Result<(), Failure> {
    let said = ask(run, who, action)?;
    let reason = match &said {
        AskedAnswer::Refused { reason, .. } => reason.clone(),
        other => return run.fail(format!("a stranger's ask about {action} when {state} heard {other:?}")),
    };
    if reason != RefusedFor::PolicyRefused {
        return run.fail(format!(
            "{} may do nothing on a ticket, and an ask about {action} when {state} heard {reason:?}",
            who.id().as_str()
        ));
    }
    let told = run.refused(who, action, TICKET, vec![])?;
    if !matches!(told.refused_by, RefusedBy::NoStatement) {
        return run.fail(format!("a stranger's move of {action} when {state} heard {told:?}"));
    }
    Ok(())
}

fn script(run: &mut Script<Served>) -> Result<(), Failure> {
    let (bob, carol, agent) = (person(BOB), person(CAROL), carols_agent());
    let note = ("note", Value::Text(super::desk::THE_NOTE.into()));
    run.applies(&bob, "Open", TICKET, vec![note, ("amount", int(THE_AMOUNT))])?;
    // Open, with money on it: `Release` and `Reopen` are stopped by the status, and `Close` by its guard.
    for action in ASKED {
        stranger_hears_no_more(run, &carol, action, "open")?;
        stranger_hears_no_more(run, &agent, action, "open")?;
    }
    // Someone who may make the move hears what stopped it, and an ask is as good as the move.
    if !matches!(ask(run, &bob, "Hold")?, AskedAnswer::Allowed { .. }) {
        return run.fail("bob may hold an open ticket, and an ask says he may not");
    }
    match ask(run, &bob, "Release")? {
        AskedAnswer::Refused {
            reason: RefusedFor::WrongStatus,
            ..
        } => {}
        other => {
            return run.fail(format!(
                "an open ticket can't be released, and bob's ask heard {other:?}"
            ));
        }
    }
    match ask(run, &bob, "Close")? {
        AskedAnswer::Refused {
            reason: RefusedFor::Guard { sentence },
            ..
        } if sentence.0 == GUARD_SENTENCE.into() => {}
        other => return run.fail(format!("a guard stops bob's close, and his ask heard {other:?}")),
    }
    // A reviewer holds it, and a stranger hears what they did before.
    run.applies(&person(RITA), "Hold", TICKET, vec![])?;
    for action in ASKED {
        stranger_hears_no_more(run, &carol, action, "held")?;
    }
    if !matches!(ask(run, &bob, "Release")?, AskedAnswer::Allowed { .. }) {
        return run.fail("bob may release a held ticket, and an ask says he may not");
    }
    // What the seed draws runs under its faults, on tickets the seed's own moves never reach, with the rule on.
    run.applies(&bob, "Release", TICKET, vec![])?;
    for ticket in TICKETS {
        let note = ("note", Value::Text(super::desk::THE_NOTE.into()));
        run.applies(&bob, "Open", ticket, vec![note, ("amount", int(THE_AMOUNT))])?;
    }
    let mut asks = Asks;
    run.sim.run(&mut asks)
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Served>::start(seed, on_one_node()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
