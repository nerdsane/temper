//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! A move no statement permits has no statement to name, so its refusal says who would pass: another group or role,
//! which a grant gives, or another kind of caller, each on its statement's condition if it has one, or that nothing in
//! this version would. It says to file a decision only where a grant could help and the caller may ask. A read is the
//! same, and a refused read is not an ask. A caller holding what a refusal named does pass. Then every refusal here is
//! asked again under the seed's faults, recovery included, and must read the same whenever it is answered: what
//! refused each is the policy, which no state of the ticket changes.
use super::desk::{
    AGENT, BOB, CAROL, Drawn, REVIEWER, RITA, STAFF, Script, Served, TICKET, VISIT_NUMBER, anonymous, carols_agent,
    could_not_start, id, int, name, one_node, person, read_request,
};
use crate::Ending;
use temper_ir::kinds::policy::{GroupRef, RoleRef, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::Value;
use temper_kernel::refusal::{Asked, HowToAsk, LetThrough, RefusedBy, TypedRefusal, WouldLetThrough};
use temper_sim::{Failure, Schedule};

fn staff() -> LetThrough {
    LetThrough {
        who: Who::Group(GroupRef(name(STAFF))),
        on_condition: false,
    }
}

fn reviewer() -> LetThrough {
    LetThrough {
        who: Who::Role(RoleRef(name(REVIEWER))),
        on_condition: false,
    }
}

fn refused(would_pass: WouldLetThrough, how_to_ask: HowToAsk) -> TypedRefusal {
    TypedRefusal {
        refused_by: RefusedBy::NoStatement,
        would_pass,
        how_to_ask,
    }
}

/// Each refusal a script held, as the load draws it again.
type Held = Vec<(Drawn, TypedRefusal)>;

fn refused_as(
    run: &mut Script<Served>,
    held: &mut Held,
    (who, action, ticket): (&Principal, &str, &str),
    input: Vec<(&str, Value)>,
    wanted: &TypedRefusal,
) -> Result<(), Failure> {
    let told = run.refused(who, action, ticket, input.clone())?;
    run.is(&told, wanted)?;
    held.push((run.drawn_move(who, action, ticket, input), told));
    Ok(())
}

fn script(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    let mut held = Held::new();
    run.opened(ticket, 0)?;
    let (carol, agent, nobody) = (person(CAROL), carols_agent(), anonymous());
    let hold = || Asked::Move { action: name("Hold") };
    let who_may_hold = || WouldLetThrough::Callers {
        who: vec![staff(), reviewer()],
    };
    let file = |asked| HowToAsk::FileDecision {
        asked,
        record: id(ticket),
    };

    refused_as(
        run,
        &mut held,
        (&carol, "Hold", ticket),
        vec![],
        &refused(who_may_hold(), file(hold())),
    )?;
    refused_as(
        run,
        &mut held,
        (&agent, "Hold", ticket),
        vec![],
        &refused(who_may_hold(), file(hold())),
    )?;
    // No answer could reach an anonymous caller, so asking isn't offered.
    let wanted = refused(who_may_hold(), HowToAsk::NoDecisionHelps);
    refused_as(run, &mut held, (&nobody, "Hold", ticket), vec![], &wanted)?;

    // A statement names this action, and no grant gives what it asks.
    let on_its_condition = WouldLetThrough::Callers {
        who: vec![LetThrough {
            who: Who::Caller(CallerKind::Person),
            on_condition: true,
        }],
    };
    let wanted = refused(on_its_condition, HowToAsk::NoDecisionHelps);
    let past_it = vec![("n", int(VISIT_NUMBER + 1))];
    refused_as(run, &mut held, (&carol, "Visit", ticket), past_it, &wanted)?;
    run.applies(&carol, "Visit", ticket, vec![("n", int(VISIT_NUMBER))])?;

    // Nothing names this action, so nothing in this version would pass, whoever asks.
    for who in [&carol, &person(BOB)] {
        let wanted = refused(WouldLetThrough::Nothing, HowToAsk::NoDecisionHelps);
        refused_as(run, &mut held, (who, "Nobody", ticket), vec![], &wanted)?;
    }

    // A read says the same of its own statements.
    let may_read = WouldLetThrough::Callers { who: vec![staff()] };
    let read = Asked::Read { record: name(TICKET) };
    let told = run.read_refused(&carol, ticket)?;
    run.is(&told, &refused(may_read.clone(), file(read)))?;
    held.push((Drawn::Read(ticket.to_owned(), read_request(&carol, ticket)), told));
    let told = run.read_refused(&nobody, ticket)?;
    run.is(&told, &refused(may_read, HowToAsk::NoDecisionHelps))?;
    held.push((Drawn::Read(ticket.to_owned(), read_request(&nobody, ticket)), told));
    // A forbid decided this one, for every field.
    let told = run.read_refused(&agent, ticket)?;
    if !matches!(told.refused_by, RefusedBy::Statement { .. }) || told.would_pass != WouldLetThrough::Nothing {
        return run.fail(format!("{AGENT}'s read was forbidden, and it read {told:?}"));
    }
    held.push((Drawn::Read(ticket.to_owned(), read_request(&agent, ticket)), told));

    // Who the first refusal named does pass.
    run.applies(&person(RITA), "Hold", ticket, vec![])?;
    let read = Drawn::Read(ticket.to_owned(), read_request(&person(RITA), ticket));
    run.under_faults(held, vec![read])
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Served>::start(seed, one_node()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let mut rng = Schedule::stream(seed, "no_statement_says_who_would_pass");
    let ticket = format!("t{}", rng.choose(1_000));
    let went = script(&mut run, &ticket);
    run.ended(went)
}
