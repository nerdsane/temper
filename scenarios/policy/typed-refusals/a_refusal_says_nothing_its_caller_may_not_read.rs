//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! A refusal carries only what its caller may read. Someone with no statement behind them hears the same thing of a
//! ticket whatever state it is in, and not which guard or status stopped them, while someone who may make the move
//! hears exactly that. What they hear is the whole answer as production gives it: the reply's reason, what they are
//! told of the write, and the typed refusal. On every transition, under every fault `Options::default` draws on its
//! three nodes, recovery included, no refusal's bytes or words hold what a ticket holds, and a caller who may do
//! nothing here never hears what state one is in, of a move or of a read, in a refusal's fields or in a move's reason.
use super::desk::{
    AGENT, BOB, CAROL, Drawn, Ear, RITA, STEPS_UNDER_FAULTS, Script, Served, THE_AMOUNT, could_not_start, id, int,
    name, person, read_request, reply_of,
};
use crate::Ending;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::Value;
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_kernel::outcome::WriteOutcome;
use temper_kernel::refusal::{RefusedBy, TypedRefusal, WouldLetThrough};
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, World};

const TICKETS: [&str; 3] = ["t0", "t1", "t2"];

/// Every fault the seed's run draws by default, on three nodes, as `scenarios/kernel/commit-core/orders.rs` runs.
fn under_faults() -> Options {
    Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    }
}

/// All a caller hears of a refused move, as production gave it: the reply's reason, what the caller is told of the
/// write, and the typed refusal.
#[derive(Debug, PartialEq, Eq)]
struct Heard {
    reply: Option<MoveReply>,
    outcome: Option<WriteOutcome>,
    told: TypedRefusal,
}

impl Heard {
    /// What of it names no move: the reply's reason and what the caller is told of the write.
    const fn of_any_move(&self) -> (Option<&MoveReply>, Option<&WriteOutcome>) {
        (self.reply.as_ref(), self.outcome.as_ref())
    }
}

/// All this caller hears of this move, which must be refused.
fn heard_of(run: &mut Script<Served>, who: &Principal, action: &str, ticket: &str) -> Result<Heard, Failure> {
    let said = format!("{} moving {action} on {ticket}", who.id().as_str());
    let answered = run.moved(who, action, ticket, vec![])?;
    let told = run.told_of(&answered, &said)?;
    Ok(Heard {
        reply: reply_of(&answered),
        outcome: answered.write_outcome(),
        told,
    })
}

fn the_same_in_every_state(run: &mut Script<Served>) -> Result<(), Failure> {
    let ticket = "t0";
    let (bob, carol) = (person(BOB), person(CAROL));
    run.opened(ticket, THE_AMOUNT)?;

    // Each of these would be stopped by the ticket's state, if policy let the caller get that far.
    let when_open = heard_of(run, &carol, "Hold", ticket)?;
    if !matches!(when_open.told.refused_by, RefusedBy::NoStatement) {
        return run.fail(format!("carol may not make this move, and heard {when_open:?}"));
    }
    let of_the_guard = heard_of(run, &carol, "Close", ticket)?;
    if !matches!(of_the_guard.told.refused_by, RefusedBy::NoStatement) {
        return run.fail(format!(
            "carol may not make this move, and heard its guard: {of_the_guard:?}"
        ));
    }
    run.applies(&person(RITA), "Hold", ticket, vec![])?;
    let when_held = heard_of(run, &carol, "Hold", ticket)?;
    if when_open != when_held {
        return run.fail(format!(
            "what carol hears tells a ticket's state: {when_open:?} when open and {when_held:?} when held"
        ));
    }
    let of_the_guard_when_held = heard_of(run, &carol, "Close", ticket)?;
    if of_the_guard != of_the_guard_when_held {
        return run.fail(format!(
            "what carol hears of Close tells a ticket's state: {of_the_guard:?} when open and \
             {of_the_guard_when_held:?} when held"
        ));
    }
    // The policy lets her make neither move, and that is all either answer may tell her.
    if of_the_guard.of_any_move() != when_open.of_any_move() {
        return run.fail(format!(
            "carol may make neither move, and what she heard of Close tells more than the policy: \
             {of_the_guard:?}, where of Hold she heard {when_open:?}"
        ));
    }
    // Whoever may make the move hears what the state says.
    let told = run.refused(&bob, "Hold", ticket, vec![])?;
    let statuses = WouldLetThrough::Statuses {
        statuses: vec![name("Open")],
    };
    if told.would_pass != statuses {
        return run.fail(format!("bob may make this move, and heard {told:?}"));
    }
    run.applies(&bob, "Release", ticket, vec![])
}

/// What a caller who may do nothing on a ticket may be told of a move on it: what the policy says, whether the ticket
/// is there, which a read of it says to anyone, or what is wrong with the request itself. Nothing a step says of a
/// record.
const fn a_stranger_may_be_told(reason: &RefusedFor) -> bool {
    matches!(
        reason,
        RefusedFor::PolicyRefused
            | RefusedFor::NoSuchRecord
            | RefusedFor::RecordExists
            | RefusedFor::UndeclaredAction
            | RefusedFor::InvalidId
            | RefusedFor::BadInput { .. }
            | RefusedFor::NoKey
            | RefusedFor::KeyConflict
            | RefusedFor::DispatchTransient
    )
}

/// The desk's ear over the seed's load, which also holds every move it hears refused, of a caller who may do nothing
/// here, to a reason a stranger may be told, as that caller is told it of the write.
struct StrangersHearNoState<'a>(&'a mut Ear);

impl Scenario for StrangersHearNoState<'_> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.0.next_request(rng)
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.0.heard(event, world)?;
        let Event::Answered { body, .. } = event else {
            return Ok(());
        };
        let (Ok(asked), Some(WriteOutcome::Refused { reason, .. })) =
            (MoveRequest::from_bytes(body), event.write_outcome())
        else {
            return Ok(());
        };
        let id = asked.principal.id().as_str();
        if (id == CAROL || id == AGENT) && asked.action.as_str() != "Visit" && !a_stranger_may_be_told(&reason) {
            return Err(format!(
                "{id} may do nothing on a ticket and was told this of {}: {reason:?}",
                asked.action.as_str()
            ));
        }
        Ok(())
    }
}

fn seed_load(run: &mut Script<Served>) {
    let people = [person(BOB), person(CAROL), person(RITA)];
    for who in &people {
        for ticket in TICKETS {
            let actor = ticket.to_owned();
            run.ear.load.push(Drawn::Read(actor.clone(), read_request(who, ticket)));
            for action in ["Hold", "Release", "Close", "Pay", "Purge", "Nobody"] {
                let asked = MoveRequest {
                    set: name("Ticket"),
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
                set: name("Ticket"),
                action: name("Open"),
                record: id(ticket),
                input: vec![
                    ("note".to_owned(), Value::Text(super::desk::THE_NOTE.into())),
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
    run.sim.run(&mut StrangersHearNoState(&mut run.ear))
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Served>::start(seed, under_faults()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
