//! What a run has done, as `runCommands` and `accepts` in `Checker/Proof.lean` say it, kept apart from what a run is so
//! that a proof of one command reads none of it. It holds no code: rustc reads this file as comments.

/*@ verus! { @*/

/*@
use alloc::string::String;
use super::lean::*;
use super::table::{Form, Row};
use super::text::{Sexp, all_at, shapes};
use temper_step::terms::*;
use vstd::string::*;

/// The commands a run has run, on these facts, and the lemmas it was told count.
pub ghost struct Ledger {
    pub said: Set<Tm>,
    pub commands: Seq<Ran<'static>>,
    pub told: Set<String>,
}

/// This rule is what this row of a table says, its text read within these levels.
pub open spec fn row_says(row: Row, rule: Rule<'static>, top: nat) -> bool {
    match (row.form, rule) {
        (Form::Computed { rule: named, .. }, Rule::Computed(computed)) => named == computed,
        (Form::Schema { vars, premises, args, conclusion }, Rule::Row(text)) => {
            exists|v: Seq<Sexp<'static>>, p: Seq<Sexp<'static>>, a: Seq<Sexp<'static>>, c: Seq<Sexp<'static>>| {
                &&& #[trigger] row_of(v, p, a, c) == Some(text)
                &&& all_at(vars.spec_bytes(), 0, top) == Some(shapes(v, v.len() as int))
                &&& all_at(premises.spec_bytes(), 0, top) == Some(shapes(p, p.len() as int))
                &&& all_at(args.spec_bytes(), 0, top) == Some(shapes(a, a.len() as int))
                &&& all_at(conclusion.spec_bytes(), 0, top) == Some(shapes(c, c.len() as int))
            }
        }
        _ => false,
    }
}

/// This command, if it is a step, is a row of this table.
pub open spec fn rule_of_table(one: Ran<'static>, rows: Seq<Row>, top: nat) -> bool {
    one.command is Step ==> exists|at: int| 0 <= at < rows.len() && #[trigger] row_says(rows[at], one.command->rule, top)
}

/// Each step of these commands is a row of this table.
pub open spec fn each_rule_is_a_row(commands: Seq<Ran<'static>>, rows: Seq<Row>, top: nat) -> bool {
    forall|i: int| 0 <= i < commands.len() ==> #[trigger] rule_of_table(commands[i], rows, top)
}

/// Each lemma these commands ran with is one the world said was accepted.
pub open spec fn each_lemma_was_told(commands: Seq<Ran<'static>>, told: Set<String>) -> bool {
    forall|i: int| 0 <= i < commands.len() ==> #[trigger] commands[i].known.dom().subset_of(told)
}

/// What `checkCommand` does with this step, whatever it states: it concludes this.
pub open spec fn step_gives(one: Ran<'static>, s: State, c: Tm) -> bool {
    &&& one.command is Step
    &&& premises_of(s, one.command->premises) is Some
    &&& forall|i: int| 0 <= i < one.command->args.len() ==> argument_exists(one.sig, #[trigger] one.command->args[i])
    &&& step_conclusion(one.command->rule, one.sig, opens(s), one.known, premises_of(s, one.command->premises)->0,
            one.command->given, one.command->args) == Some(c)
    &&& sort_of(one.sig, c) == Some(BOOL)
}

/// The step as it states this, or as it states nothing.
pub open spec fn stating(one: Ran<'static>, stated: Option<Tm>) -> Ran<'static> {
    Ran {
        command: Command::Step {
            rule: one.command->rule,
            premises: one.command->premises,
            given: one.command->given,
            args: one.command->args,
            stated,
        },
        ..one
    }
}

/// What a step that gives this does, if it states nothing else.
pub proof fn lemma_step_checks(one: Ran<'static>, known_facts: Set<Tm>, s: State, c: Tm, stated: Option<Tm>)
    requires
        step_gives(one, s, c),
        stated is None || stated == Some(c),
    ensures
        check_command(one.sig, one.known, known_facts, s, stating(one, stated).command) == Some(conclude(s, c)),
{
}

/// The run on these facts got to this state, through these commands, each from the table and with lemmas it was told of.
pub closed spec fn ledger_holds(ledger: Ledger, rows: Seq<Row>, top: nat, s: State) -> bool {
    &&& run_commands(ledger.said, state_start(), ledger.commands) == Some(s)
    &&& each_rule_is_a_row(ledger.commands, rows, top)
    &&& each_lemma_was_told(ledger.commands, ledger.told)
}

/// Nothing has run yet.
pub proof fn lemma_ledger_starts(said: Set<Tm>, rows: Seq<Row>, top: nat)
    ensures
        ledger_holds(Ledger { said, commands: Seq::empty(), told: Set::empty() }, rows, top, state_start()),
{
}

/// One more command.
pub proof fn lemma_ledger_one_more(ledger: Ledger, rows: Seq<Row>, top: nat, s: State, one: Ran<'static>, next: State)
    requires
        ledger_holds(ledger, rows, top, s),
        check_command(one.sig, one.known, ledger.said, s, one.command) == Some(next),
        rule_of_table(one, rows, top),
        one.known.dom().subset_of(ledger.told),
    ensures
        ledger_holds(Ledger { commands: ledger.commands.push(one), ..ledger }, rows, top, next),
{
    lemma_run_one_more(ledger.said, state_start(), ledger.commands, one, s);
    let now = ledger.commands.push(one);
    assert forall|i: int| 0 <= i < now.len() implies #[trigger] rule_of_table(now[i], rows, top) by {
        if i < ledger.commands.len() {
            assert(now[i] == ledger.commands[i]);
        }
    }
    assert forall|i: int| 0 <= i < now.len() implies #[trigger] now[i].known.dom().subset_of(ledger.told) by {
        if i < ledger.commands.len() {
            assert(now[i] == ledger.commands[i]);
        }
    }
}

/// Being told of more lemmas changes nothing that has run.
pub proof fn lemma_ledger_told_more(ledger: Ledger, rows: Seq<Row>, top: nat, s: State, more: Set<String>)
    requires
        ledger_holds(ledger, rows, top, s),
        ledger.told.subset_of(more),
    ensures
        ledger_holds(Ledger { told: more, ..ledger }, rows, top, s),
{
    assert forall|i: int| 0 <= i < ledger.commands.len() implies #[trigger] ledger.commands[i].known.dom().subset_of(more) by {
        assert(ledger.commands[i].known.dom().subset_of(ledger.told));
    }
}

/// What a run that ends as a proof must comes to.
pub proof fn lemma_ledger_accepts(ledger: Ledger, rows: Seq<Row>, top: nat, s: State)
    requires
        ledger_holds(ledger, rows, top, s),
        ends_as_a_proof_must(s),
    ensures
        accepts(ledger.said, ledger.commands),
        each_rule_is_a_row(ledger.commands, rows, top),
        each_lemma_was_told(ledger.commands, ledger.told),
{
}
@*/

/*@ } @*/
