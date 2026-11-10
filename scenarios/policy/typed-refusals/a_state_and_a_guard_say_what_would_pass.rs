//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! A caller who may make a move, and whose move the app's own declarations refuse, reads which of them refused and what
//! would pass: the guard by its sentence and its one printed form, the statuses an earlier state could be in, the rule
//! that would break, the key of the input that does not fit, what the request itself lacks. No decision helps any of
//! these, so none says to ask. Each has its way through, and the scenario takes it, so a refusal's fields are enough to
//! find the next move. Then the refusals that no move of the ticket's can change (an `Open` of a ticket that is there,
//! a `Pay` of one never opened, an action no one declared, an input its schema doesn't take) are asked again under the
//! seed's faults, recovery included, and must read the same whenever they are answered.
use super::desk::{
    BOB, Drawn, GUARD_SENTENCE, RULE, RULE_SENTENCE, Script, Served, could_not_start, int, name, one_node, person,
    read_request,
};
use crate::Ending;
use temper_ir::kinds::Sentence;
use temper_ir::values::Value;
use temper_kernel::commit::Conditional;
use temper_kernel::refusal::{HowToAsk, InputProblem, RefusedBy, TypedRefusal, WouldLetThrough};
use temper_sim::{Failure, Schedule};

fn refused(refused_by: RefusedBy, would_pass: WouldLetThrough) -> TypedRefusal {
    TypedRefusal {
        refused_by,
        would_pass,
        how_to_ask: HowToAsk::NoDecisionHelps,
    }
}

fn the_guard_says_so(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let told = run.refused(&bob, "Close", ticket, vec![])?;
    let RefusedBy::Guard {
        action,
        sentence,
        printed,
    } = &told.refused_by
    else {
        return run.fail(format!(
            "a guard refused this, and its refusal does not name it: {told:?}"
        ));
    };
    if action != &name("Close") || sentence.0 != GUARD_SENTENCE.into() {
        return run.fail(format!("a refusal names the wrong guard: {told:?}"));
    }
    if !printed.contains("amount") || printed.contains("sentence") {
        return run.fail(format!("a guard's printed form comes from its condition: {printed}"));
    }
    if told.would_pass != WouldLetThrough::AnotherState || told.how_to_ask != HowToAsk::NoDecisionHelps {
        return run.fail(format!(
            "a guard refused this, and what would pass is its own: {told:?}"
        ));
    }
    if !told.words().contains(GUARD_SENTENCE) {
        return run.fail(format!("a refusal's words must come from its fields: {}", told.words()));
    }
    run.applies(&bob, "Pay", ticket, vec![])?;
    run.applies(&bob, "Close", ticket, vec![])
}

fn the_state_says_so(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let told = run.refused(&bob, "Hold", ticket, vec![])?;
    let wanted = refused(
        RefusedBy::Sources { action: name("Hold") },
        WouldLetThrough::Statuses {
            statuses: vec![name("Open")],
        },
    );
    run.is(&told, &wanted)?;
    run.applies(&bob, "Reopen", ticket, vec![])?;
    run.applies(&bob, "Hold", ticket, vec![])?;
    run.applies(&bob, "Release", ticket, vec![])
}

fn the_record_says_so(run: &mut Script<Served>, ticket: &str, never: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let again = vec![("note", Value::Text("again".into())), ("amount", int(0))];
    let told = run.refused(&bob, "Open", ticket, again)?;
    let wanted = refused(
        RefusedBy::Sources { action: name("Open") },
        WouldLetThrough::AnAbsentRecord,
    );
    run.is(&told, &wanted)?;
    let told = run.refused(&bob, "Pay", never, vec![])?;
    let wanted = refused(
        RefusedBy::Sources { action: name("Pay") },
        WouldLetThrough::ARecordThatExists,
    );
    run.is(&told, &wanted)
}

fn the_rule_says_so(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let told = run.refused(&bob, "Charge", ticket, vec![("n", int(-1))])?;
    let wanted = refused(
        RefusedBy::Rule {
            rule: name(RULE),
            sentence: Sentence(RULE_SENTENCE.into()),
        },
        WouldLetThrough::AnotherState,
    );
    run.is(&told, &wanted)?;
    run.applies(&bob, "Charge", ticket, vec![("n", int(1))])?;
    run.applies(&bob, "Pay", ticket, vec![])
}

fn the_request_says_so(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let open = name("Open");
    let told = run.refused(&bob, "Nope", ticket, vec![])?;
    let wanted = refused(RefusedBy::Undeclared { action: name("Nope") }, WouldLetThrough::Nothing);
    run.is(&told, &wanted)?;

    let unknown = vec![("note", Value::Text("n".into())), ("amount", int(0)), ("extra", int(1))];
    let told = run.refused(&bob, "Open", "fresh", unknown)?;
    let wanted = refused(
        RefusedBy::Input {
            action: open.clone(),
            key: "extra".to_owned(),
            problem: InputProblem::Undeclared,
        },
        WouldLetThrough::InputItsSchemaTakes,
    );
    run.is(&told, &wanted)?;
    let wrong = vec![("note", int(1)), ("amount", int(0))];
    let told = run.refused(&bob, "Open", "fresh", wrong)?;
    let wanted = refused(
        RefusedBy::Input {
            action: open,
            key: "note".to_owned(),
            problem: InputProblem::WrongType,
        },
        WouldLetThrough::InputItsSchemaTakes,
    );
    run.is(&told, &wanted)?;

    let mut keyless = run.move_request(&bob, "Pay", ticket, vec![]);
    keyless.key = String::new();
    let body = run.body_of(&keyless)?;
    let answered = run.call(ticket, &body)?;
    let told = run.told_of(&answered, "a move with no key")?;
    run.is(&told, &refused(RefusedBy::Request, WouldLetThrough::AKey))?;

    let first = run.move_request(&bob, "Charge", ticket, vec![("n", int(0))]);
    let body = run.body_of(&first)?;
    run.call(ticket, &body)?;
    let mut other = first;
    other.input = vec![("n".to_owned(), int(1))];
    let body = run.body_of(&other)?;
    let answered = run.call(ticket, &body)?;
    let told = run.told_of(&answered, "another write under one key")?;
    run.is(&told, &refused(RefusedBy::Request, WouldLetThrough::AnotherKey))?;

    let request = run.move_request(&bob, "Pay", ticket, vec![]);
    let stale = Conditional {
        request,
        if_match: Some(0),
        pinned: None,
    };
    let body = stale
        .to_bytes()
        .or_else(|why| run.fail(format!("a conditional write has no form: {why:?}")))?;
    let answered = run.call(ticket, &body)?;
    let told = run.told_of(&answered, "a write past its If-Match")?;
    run.is(
        &told,
        &refused(RefusedBy::Request, WouldLetThrough::TheRecordAsItStands),
    )
}

/// What the record and the request say, asked again under the seed's faults: the ticket stays there, `never-opened`
/// and `fresh` stay absent, since nothing drawn opens them, and what is declared doesn't change.
fn under_the_seeds_faults(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let again = vec![("note", Value::Text("again".into())), ("amount", int(0))];
    let unknown = vec![("note", Value::Text("n".into())), ("amount", int(0)), ("extra", int(1))];
    let wrong = vec![("note", int(1)), ("amount", int(0))];
    let input_of = |key: &str, problem| {
        let refused_by = RefusedBy::Input {
            action: name("Open"),
            key: key.to_owned(),
            problem,
        };
        refused(refused_by, WouldLetThrough::InputItsSchemaTakes)
    };
    let asks = [
        (
            ticket,
            "Open",
            again,
            refused(
                RefusedBy::Sources { action: name("Open") },
                WouldLetThrough::AnAbsentRecord,
            ),
        ),
        (
            "never-opened",
            "Pay",
            vec![],
            refused(
                RefusedBy::Sources { action: name("Pay") },
                WouldLetThrough::ARecordThatExists,
            ),
        ),
        (
            ticket,
            "Nope",
            vec![],
            refused(RefusedBy::Undeclared { action: name("Nope") }, WouldLetThrough::Nothing),
        ),
        ("fresh", "Open", unknown, input_of("extra", InputProblem::Undeclared)),
        ("fresh", "Open", wrong, input_of("note", InputProblem::WrongType)),
    ];
    let mut held = Vec::new();
    for (on, action, input, wanted) in asks {
        let told = run.refused(&bob, action, on, input.clone())?;
        run.is(&told, &wanted)?;
        held.push((run.drawn_move(&bob, action, on, input), wanted));
    }
    let read = Drawn::Read(ticket.to_owned(), read_request(&bob, ticket));
    run.under_faults(held, vec![read])
}

fn script(run: &mut Script<Served>, ticket: &str) -> Result<(), Failure> {
    run.opened(ticket, 5)?;
    the_guard_says_so(run, ticket)?;
    the_state_says_so(run, ticket)?;
    the_record_says_so(run, ticket, "never-opened")?;
    the_rule_says_so(run, ticket)?;
    the_request_says_so(run, ticket)?;
    under_the_seeds_faults(run, ticket)
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Served>::start(seed, one_node()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let mut rng = Schedule::stream(seed, "a_state_and_a_guard_say_what_would_pass");
    let ticket = format!("t{}", rng.choose(1_000));
    let went = script(&mut run, &ticket);
    run.ended(went)
}
