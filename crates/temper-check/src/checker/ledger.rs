//! What a run has done, as `runCommands` and `accepts` in `Checker/Proof.lean` say it, kept apart from what a run is so
//! that a proof of one command reads none of it. It holds no code: rustc reads this file as comments.

/*@ verus! { @*/

/*@
use alloc::string::String;
use super::grows::*;
use super::lean::*;
use super::table::{Form, Row};
use super::text::{Sexp, all_at, shapes};
use temper_step::terms::*;
use vstd::string::*;

/// The commands a run has run, on these facts, and the lemmas it was told count.
pub ghost struct Ledger {
    pub said: Set<Tm>,
    pub commands: Seq<Command<'static>>,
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
pub open spec fn rule_of_table(one: Command<'static>, rows: Seq<Row>, top: nat) -> bool {
    one is Step ==> exists|at: int| 0 <= at < rows.len() && #[trigger] row_says(rows[at], one->rule, top)
}

/// Each step of these commands is a row of this table.
pub open spec fn each_rule_is_a_row(commands: Seq<Command<'static>>, rows: Seq<Row>, top: nat) -> bool {
    forall|i: int| 0 <= i < commands.len() ==> #[trigger] rule_of_table(commands[i], rows, top)
}

/// What `checkCommand` does with this step, whatever it states: it concludes this.
pub open spec fn step_gives(one: Command<'static>, sig: Sig, known: Map<String, Seq<Tm>>, s: State, c: Tm) -> bool {
    &&& one is Step
    &&& premises_of(s, one->premises) is Some
    &&& forall|i: int| 0 <= i < one->args.len() ==> argument_exists(sig, #[trigger] one->args[i])
    &&& step_conclusion(one->rule, sig, opens(s), known, premises_of(s, one->premises)->0, one->given, one->args) == Some(c)
    &&& sort_of(sig, c) == Some(BOOL)
}

/// The step as it states this, or as it states nothing.
pub open spec fn stating(one: Command<'static>, stated: Option<Tm>) -> Command<'static> {
    Command::Step { rule: one->rule, premises: one->premises, given: one->given, args: one->args, stated }
}

/// What a step that gives this does, if it states nothing else.
pub proof fn lemma_step_checks(one: Command<'static>, sig: Sig, known: Map<String, Seq<Tm>>, facts: Set<Tm>, s: State, c: Tm, stated: Option<Tm>)
    requires
        step_gives(one, sig, known, s, c),
        stated is None || stated == Some(c),
    ensures
        check_command(sig, known, facts, s, stating(one, stated)) == Some(conclude(s, c)),
{
}

/// A step that gives this goes on giving it as the signature grows.
pub proof fn lemma_step_gives_grows(one: Command<'static>, sig: Sig, more: Sig, known: Map<String, Seq<Tm>>, known_more: Map<String, Seq<Tm>>, s: State, c: Tm)
    requires
        sig_grows(sig, more),
        known_grows(known, known_more),
        step_gives(one, sig, known, s, c),
    ensures
        step_gives(one, more, known_more, s, c),
{
    let command = stating(one, None);
    lemma_step_checks(one, sig, known, Set::empty(), s, c, None);
    check_command_grows(sig, more, known, known_more, Set::empty(), s, command);
    sort_of_grows(sig, more, c);
    let ps = premises_of(s, one->premises)->0;
    step_conclusion_grows(one->rule, sig, more, opens(s), known, known_more, ps, one->given, one->args);
}

/// The run on these facts got to this state, through these commands, each from the table.
pub closed spec fn ledger_holds(ledger: Ledger, sig: Sig, known: Map<String, Seq<Tm>>, rows: Seq<Row>, top: nat, s: State) -> bool {
    &&& run_commands(sig, known, ledger.said, state_start(), ledger.commands) == Some(s)
    &&& each_rule_is_a_row(ledger.commands, rows, top)
}

/// Nothing has run yet.
pub proof fn lemma_ledger_starts(said: Set<Tm>, sig: Sig, known: Map<String, Seq<Tm>>, rows: Seq<Row>, top: nat)
    ensures
        ledger_holds(Ledger { said, commands: Seq::empty(), told: Set::empty() }, sig, known, rows, top, state_start()),
{
}

/// One more command.
pub proof fn lemma_ledger_one_more(ledger: Ledger, sig: Sig, known: Map<String, Seq<Tm>>, rows: Seq<Row>, top: nat, s: State, one: Command<'static>, next: State)
    requires
        ledger_holds(ledger, sig, known, rows, top, s),
        check_command(sig, known, ledger.said, s, one) == Some(next),
        rule_of_table(one, rows, top),
    ensures
        ledger_holds(Ledger { commands: ledger.commands.push(one), ..ledger }, sig, known, rows, top, next),
{
    lemma_run_one_more(sig, known, ledger.said, state_start(), ledger.commands, one, s);
    let now = ledger.commands.push(one);
    assert forall|i: int| 0 <= i < now.len() implies #[trigger] rule_of_table(now[i], rows, top) by {
        if i < ledger.commands.len() {
            assert(now[i] == ledger.commands[i]);
        }
    }
}

/// What has run goes on checking as the signature grows and more lemmas are known, whatever else the ledger says.
pub proof fn lemma_ledger_grows(ledger: Ledger, told: Set<String>, sig: Sig, more: Sig, known: Map<String, Seq<Tm>>, known_more: Map<String, Seq<Tm>>, rows: Seq<Row>, top: nat, s: State)
    requires
        ledger_holds(ledger, sig, known, rows, top, s),
        sig_grows(sig, more),
        known_grows(known, known_more),
    ensures
        ledger_holds(Ledger { told, ..ledger }, more, known_more, rows, top, s),
{
    run_commands_grows(sig, more, known, known_more, ledger.said, state_start(), ledger.commands);
}

/// What a run that ends as a proof must comes to.
pub proof fn lemma_ledger_accepts(ledger: Ledger, sig: Sig, known: Map<String, Seq<Tm>>, rows: Seq<Row>, top: nat, s: State)
    requires
        ledger_holds(ledger, sig, known, rows, top, s),
        ends_as_a_proof_must(s),
    ensures
        accepts(sig, known, ledger.said, ledger.commands),
        each_rule_is_a_row(ledger.commands, rows, top),
{
}
@*/

/*@ } @*/
