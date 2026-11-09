//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! A move no statement permits has no statement to name, so its refusal says who would pass: another group or role,
//! which a grant gives, or another kind of caller, each on its statement's condition if it has one, or that nothing in
//! this version would. It says to file a decision only where a grant could help and the caller may ask. A read is the
//! same, and a refused read is not an ask. A caller holding what a refusal named does pass.
use super::desk::{
    AGENT, BOB, CAROL, REVIEWER, RITA, STAFF, Script, Served, TICKET, VISIT_NUMBER, anonymous, carols_agent,
    could_not_start, id, int, name, one_node, person,
};
use crate::Ending;
use temper_ir::kinds::policy::{GroupRef, RoleRef, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::refusal::{Asked, HowToAsk, Passes, RefusedBy, TypedRefusal, WouldPass};
use temper_sim::{Failure, Schedule};

fn staff() -> Passes {
    Passes {
        who: Who::Group(GroupRef(name(STAFF))),
        on_condition: false,
    }
}

fn reviewer() -> Passes {
    Passes {
        who: Who::Role(RoleRef(name(REVIEWER))),
        on_condition: false,
    }
}

fn refused(would_pass: WouldPass, how_to_ask: HowToAsk) -> TypedRefusal {
    TypedRefusal {
        refused_by: RefusedBy::NoStatement,
        would_pass,
        how_to_ask,
    }
}

fn script(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    run.opened(ticket, 0)?;
    let (carol, agent, nobody) = (person(CAROL), carols_agent(), anonymous());
    let hold = || Asked::Move { action: name("Hold") };
    let who_may_hold = || WouldPass::Callers {
        who: vec![staff(), reviewer()],
    };
    let file = |asked| HowToAsk::FileDecision {
        asked,
        record: id(ticket),
    };

    let told = run.refused(&carol, "Hold", ticket, vec![])?;
    run.is(&told, &refused(who_may_hold(), file(hold())))?;
    let told = run.refused(&agent, "Hold", ticket, vec![])?;
    run.is(&told, &refused(who_may_hold(), file(hold())))?;
    // No answer could reach an anonymous caller, so asking isn't offered.
    let told = run.refused(&nobody, "Hold", ticket, vec![])?;
    run.is(&told, &refused(who_may_hold(), HowToAsk::NoDecisionHelps))?;

    // A statement names this action, and no grant gives what it asks.
    let told = run.refused(&carol, "Visit", ticket, vec![("n", int(VISIT_NUMBER + 1))])?;
    let on_its_condition = WouldPass::Callers {
        who: vec![Passes {
            who: Who::Caller(CallerKind::Person),
            on_condition: true,
        }],
    };
    run.is(&told, &refused(on_its_condition, HowToAsk::NoDecisionHelps))?;
    run.applies(&carol, "Visit", ticket, vec![("n", int(VISIT_NUMBER))])?;

    // Nothing names this action, so nothing in this version would pass, whoever asks.
    for who in [&carol, &person(BOB)] {
        let told = run.refused(who, "Nobody", ticket, vec![])?;
        run.is(&told, &refused(WouldPass::Nothing, HowToAsk::NoDecisionHelps))?;
    }

    // A read says the same of its own statements.
    let may_read = WouldPass::Callers { who: vec![staff()] };
    let read = Asked::Read { record: name(TICKET) };
    let told = run.read_refused(&carol, ticket)?;
    run.is(&told, &refused(may_read.clone(), file(read)))?;
    let told = run.read_refused(&nobody, ticket)?;
    run.is(&told, &refused(may_read, HowToAsk::NoDecisionHelps))?;
    // A forbid decided this one, for every field.
    let told = run.read_refused(&agent, ticket)?;
    if !matches!(told.refused_by, RefusedBy::Statement { .. }) || told.would_pass != WouldPass::Nothing {
        return run.fail(format!("{AGENT}'s read was forbidden, and it read {told:?}"));
    }

    // Who the first refusal named does pass.
    run.applies(&person(RITA), "Hold", ticket, vec![])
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
