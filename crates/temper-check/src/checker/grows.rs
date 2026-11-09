//! A signature growing changes nothing a command said. A run here reads a lemma's question when a step first cites it
//! and may add a map's sort when it reads a term, where Lean's run has one signature and one list of lemmas whole before
//! it starts. So what follows is why a command that checks under what a run had read so far checks the same under all it
//! went on to read, and `Ledger` can hold a run to Lean's `runCommands` as it stands. It holds no code: rustc reads this
//! file as comments.

/*@ verus! { @*/

/*@
use alloc::string::String;
use super::lean::*;
use super::table::Computed;
use super::Arg;
use temper_step::terms::*;

/// Lemmas known stay known, as they were.
pub open spec fn known_grows(known: Map<String, Seq<Tm>>, more: Map<String, Seq<Tm>>) -> bool {
    forall|hash: String| #[trigger] known.contains_key(hash) ==> more.contains_key(hash) && more[hash] == known[hash]
}

proof fn is_ctor_grows(sig: Sig, more: Sig, name: NameId)
    requires
        sig_grows(sig, more),
        is_ctor(sig, name),
    ensures
        is_ctor(more, name),
        more.symbols[name] == sig.symbols[name],
        selectors_of(more, name) == selectors_of(sig, name),
        ctor_datatype(more, name) == ctor_datatype(sig, name),
{
    assert(more.symbols.contains_key(name));
}

proof fn chain_left_grows(sig: Sig, more: Sig, acc: Seq<Tm>, cs: Seq<Tm>, pols: Seq<Tm>, ls: Seq<Tm>)
    requires
        sig_grows(sig, more),
        chain_left(sig, acc, cs, pols, ls) is Some,
    ensures
        chain_left(more, acc, cs, pols, ls) == chain_left(sig, acc, cs, pols, ls),
    decreases cs.len(),
{
    if cs.len() > 0 {
        sort_of_grows(sig, more, ls[0]);
        chain_left_grows(sig, more, chain_step(acc, cs[0], pivot_sides(pols[0]->Bool_0, ls[0])), cs.drop_first(),
            pols.drop_first(), ls.drop_first());
    }
}

proof fn chain_back_grows(sig: Sig, more: Sig, cs: Seq<Tm>, pols: Seq<Tm>, ls: Seq<Tm>)
    requires
        sig_grows(sig, more),
        chain_back(sig, cs, pols, ls) is Some,
    ensures
        chain_back(more, cs, pols, ls) == chain_back(sig, cs, pols, ls),
    decreases cs.len(),
{
    if cs.len() > 0 {
        sort_of_grows(sig, more, ls[0]);
        chain_back_grows(sig, more, cs.drop_first(), pols.drop_first(), ls.drop_first());
    }
}

proof fn are_distinct_grows(sig: Sig, more: Sig, a: Tm, b: Tm)
    requires
        sig_grows(sig, more),
        are_distinct(sig, a, b),
    ensures
        are_distinct(more, a, b),
    decreases a,
{
    if let (Tm::App(Head::Symbol(c), xs), Tm::App(Head::Symbol(d), ys)) = (a, b) {
        is_ctor_grows(sig, more, c);
        is_ctor_grows(sig, more, d);
        if c == d {
            are_distinct_list_grows(sig, more, xs, ys);
        }
    }
}

proof fn are_distinct_list_grows(sig: Sig, more: Sig, xs: Seq<Tm>, ys: Seq<Tm>)
    requires
        sig_grows(sig, more),
        are_distinct_list(sig, xs, ys),
    ensures
        are_distinct_list(more, xs, ys),
    decreases xs,
{
    if are_distinct(sig, xs[0], ys[0]) {
        are_distinct_grows(sig, more, xs[0], ys[0]);
    } else {
        are_distinct_list_grows(sig, more, xs.drop_first(), ys.drop_first());
    }
}

proof fn fits_vars_grows(sig: Sig, more: Sig, vs: Seq<V>, ts: Seq<Tm>)
    requires
        sig_grows(sig, more),
        fits_vars(sig, vs, ts),
    ensures
        fits_vars(more, vs, ts),
{
    assert forall|i: int| 0 <= i < vs.len() implies sort_of(more, #[trigger] ts[i]) == Some(vs[i].sort) by {
        assert(sort_of(sig, ts[i]) == Some(vs[i].sort));
        sort_of_grows(sig, more, ts[i]);
    }
}

proof fn kind_fits_grows(sig: Sig, more: Sig, t: Tm, kind: RowKind)
    requires
        sig_grows(sig, more),
        kind_fits(sig, t, kind),
    ensures
        kind_fits(more, t, kind),
{
    sort_of_grows(sig, more, t);
    let s = sort_of(sig, t)->0;
    sort_is_in_the_table(sig, t);
    assert(more.sorts[s.at()] == sig.sorts[s.at()]);
    match kind {
        RowKind::Index => {
            is_key_grows(sig, more, s);
        }
        _ => {}
    }
}

proof fn kinds_fit_grows<'r>(vars: Seq<(&'r str, RowKind)>, sig: Sig, more: Sig, sigma: Map<&'r str, Tm>)
    requires
        sig_grows(sig, more),
        kinds_fit(vars, sig, sigma),
    ensures
        kinds_fit(vars, more, sigma),
{
    assert forall|i: int| 0 <= i < vars.len() implies sigma.contains_key(#[trigger] vars[i].0) && kind_fits(more, sigma[vars[i].0], vars[i].1) by {
        assert(sigma.contains_key(vars[i].0) && kind_fits(sig, sigma[vars[i].0], vars[i].1));
        kind_fits_grows(sig, more, sigma[vars[i].0], vars[i].1);
    }
}

/// What a row of data concludes stays what it concludes.
proof fn row_apply_grows<'r>(row: RowText<'r>, sig: Sig, more: Sig, ps: Seq<Tm>, args: Seq<Tm>)
    requires
        sig_grows(sig, more),
        row_apply(row, sig, ps, args) is Some,
    ensures
        row_apply(row, more, ps, args) == row_apply(row, sig, ps, args),
{
    let sigma = match_shapes(row.premises, ps, Map::empty())->0;
    let sigma2 = match_shapes(row.args, args, sigma)->0;
    kinds_fit_grows(row.vars, sig, more, sigma2);
}

/// What a row written by hand concludes stays what it concludes.
proof fn computed_grows(
    rule: Computed,
    sig: Sig,
    more: Sig,
    opens: Seq<Tm>,
    known: Map<String, Seq<Tm>>,
    known_more: Map<String, Seq<Tm>>,
    ps: Seq<Tm>,
    given: Seq<Arg>,
    args: Seq<Tm>,
)
    requires
        sig_grows(sig, more),
        known_grows(known, known_more),
        computed_conclude(rule, sig, opens, known, ps, given, args) is Some,
    ensures
        computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args),
{
    match rule {
        Computed::Resolution => {
            sort_of_grows(sig, more, args[1]);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::ChainMResolution => {
            let pols = args[1]->App_1;
            let ls = args[2]->App_1;
            let first_pivot = if pols.len() > 0 && pols[0] is Bool && ls.len() > 0 {
                Some(pivot_sides(pols[0]->Bool_0, ls[0]).0)
            } else {
                None
            };
            chain_left_grows(sig, more, read_clause(first_pivot, ps[0]), ps.drop_first(), pols, ls);
            let acc = read_clause(first_pivot, ps[0]);
            assert(chain_left(more, acc, ps.drop_first(), pols, ls) == chain_left(sig, acc, ps.drop_first(), pols, ls));
            assert(chain_m_resolution(more, ps, args) == chain_m_resolution(sig, ps, args));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::ChainResolution => {
            chain_back_grows(sig, more, ps.drop_first(), args[0]->App_1, args[1]->App_1);
            assert(chain_resolution(more, ps, args) == chain_resolution(sig, ps, args));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::DistinctValues => {
            are_distinct_grows(sig, more, args[0], args[1]);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::AciNorm => {
            sort_of_grows(sig, more, eq_left(args[0]));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::ArithPolyNorm => {
            sort_of_grows(sig, more, eq_left(args[0]));
            sort_of_grows(sig, more, eq_right(args[0]));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::ArithPolyNormRel => {
            let (_, x1, x2) = scaled_difference(eq_left(ps[0]))->0;
            let (_, y1, y2) = scaled_difference(eq_right(ps[0]))->0;
            sort_of_grows(sig, more, x1);
            sort_of_grows(sig, more, x2);
            sort_of_grows(sig, more, y1);
            sort_of_grows(sig, more, y2);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::Instantiate => {
            fits_vars_grows(sig, more, ps[0]->Quant_1, args[0]->App_1);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::QuantVarElimEq => {
            let (disequality, _) = first_literal(*eq_left(args[0])->Quant_2);
            sort_of_grows(sig, more, eq_right(under_not(disequality)));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::DtSplit => {
            sort_of_grows(sig, more, args[0]);
            let s = sort_of(sig, args[0])->0;
            sort_is_in_the_table(sig, args[0]);
            assert(more.sorts[s.at()] == sig.sorts[s.at()]);
            assert(sig.sorts[s.at()] is Datatype);
            assert(sig.constructors.contains_key(s));
            assert(ctors_of(more, s) == ctors_of(sig, s));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::DtInst => {
            let c = eq_left(args[0])->App_0->Is_0;
            is_ctor_grows(sig, more, c);
            sort_of_grows(sig, more, eq_left(args[0])->App_1[0]);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::DtCollapseSelector => {
            let built = eq_left(args[0])->App_1[0];
            is_ctor_grows(sig, more, built->App_0->Symbol_0);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::DtCollapseTester => {
            is_ctor_grows(sig, more, eq_left(args[0])->App_1[0]->App_0->Symbol_0);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::DtConsEq => {
            is_ctor_grows(sig, more, eq_left(eq_left(args[0]))->App_0->Symbol_0);
            is_ctor_grows(sig, more, eq_right(eq_left(args[0]))->App_0->Symbol_0);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::DtConsEqClash => {
            are_distinct_grows(sig, more, eq_left(eq_left(args[0])), eq_right(eq_left(args[0])));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::Lemma => {
            assert(known_more.contains_key(given[0]->Named_0));
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::Absorb => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::QuantMergePrenex => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::Factoring => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::Reordering => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::AndElim => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::AndIntro => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::NotOrElim => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::NotAnd => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::CnfAndPos => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::CnfAndNeg => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::CnfOrPos => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::CnfOrNeg => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::Symm => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::Trans => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::Cong => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::NaryCong => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::ProcessScope => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::DistinctElim => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::Evaluate => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::ArithSumUb => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::ArithMultPos => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::ArithMultNeg => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::ArithTrichotomy => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::IntTightUb => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::IntTightLb => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::IntGeqScaled => {
            sort_of_grows(sig, more, eq_left(args[0])->App_1[0]->App_1[1]);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::IntEqScaled => {
            sort_of_grows(sig, more, eq_left(args[0])->App_1[0]->App_1[1]);
            assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args));
        }
        Computed::Skolemize => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::SkolemIntro => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::AlphaEquiv => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::ExistsElim => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::QuantMiniscopeAnd => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
        Computed::QuantUnusedVars => { assert(computed_conclude(rule, more, opens, known_more, ps, given, args) == computed_conclude(rule, sig, opens, known, ps, given, args)); }
    }
}

/// What a step concludes stays what it concludes.
pub proof fn step_conclusion_grows<'r>(
    rule: Rule<'r>,
    sig: Sig,
    more: Sig,
    opens: Seq<Tm>,
    known: Map<String, Seq<Tm>>,
    known_more: Map<String, Seq<Tm>>,
    ps: Seq<Tm>,
    given: Seq<Arg>,
    args: Seq<Tm>,
)
    requires
        sig_grows(sig, more),
        known_grows(known, known_more),
        step_conclusion(rule, sig, opens, known, ps, given, args) is Some,
    ensures
        step_conclusion(rule, more, opens, known_more, ps, given, args) == step_conclusion(rule, sig, opens, known, ps, given, args),
{
    match rule {
        Rule::Computed(computed) => {
            computed_grows(computed, sig, more, opens, known, known_more, ps, given, args);
        }
        Rule::Row(row) => {
            row_apply_grows(row, sig, more, ps, args);
        }
    }
}

/// What a command does stays what it does.
pub proof fn check_command_grows<'r>(
    sig: Sig,
    more: Sig,
    known: Map<String, Seq<Tm>>,
    known_more: Map<String, Seq<Tm>>,
    facts: Set<Tm>,
    s: State,
    command: Command<'r>,
)
    requires
        sig_grows(sig, more),
        known_grows(known, known_more),
        check_command(sig, known, facts, s, command) is Some,
    ensures
        check_command(more, known_more, facts, s, command) == check_command(sig, known, facts, s, command),
{
    match command {
        Command::Assume(_) => {}
        Command::Suppose(f) => {
            sort_of_grows(sig, more, f);
        }
        Command::Discharge(premise) => {
            let c = visible(s, premise)->0;
            sort_of_grows(sig, more, tm_implies(s.frames[0].assumption, c));
        }
        Command::Step { rule, premises, given, args, stated } => {
            let ps = premises_of(s, premises)->0;
            assert forall|i: int| 0 <= i < args.len() implies argument_exists(more, #[trigger] args[i]) by {
                assert(argument_exists(sig, args[i]));
                if let Tm::App(Head::List, ts) = args[i] {
                    assert forall|k: int| 0 <= k < ts.len() implies sort_of(more, #[trigger] ts[k]) is Some by {
                        assert(sort_of(sig, ts[k]) is Some);
                        sort_of_grows(sig, more, ts[k]);
                    }
                } else {
                    sort_of_grows(sig, more, args[i]);
                }
            }
            step_conclusion_grows(rule, sig, more, opens(s), known, known_more, ps, given, args);
            let c = step_conclusion(rule, sig, opens(s), known, ps, given, args)->0;
            sort_of_grows(sig, more, c);
        }
    }
}

/// What a run came to stays what it came to.
pub proof fn run_commands_grows<'r>(
    sig: Sig,
    more: Sig,
    known: Map<String, Seq<Tm>>,
    known_more: Map<String, Seq<Tm>>,
    facts: Set<Tm>,
    s: State,
    commands: Seq<Command<'r>>,
)
    requires
        sig_grows(sig, more),
        known_grows(known, known_more),
        run_commands(sig, known, facts, s, commands) is Some,
    ensures
        run_commands(more, known_more, facts, s, commands) == run_commands(sig, known, facts, s, commands),
    decreases commands.len(),
{
    if commands.len() > 0 {
        check_command_grows(sig, more, known, known_more, facts, s, commands[0]);
        let next = check_command(sig, known, facts, s, commands[0])->0;
        run_commands_grows(sig, more, known, known_more, facts, next, commands.drop_first());
    }
}
@*/

/*@ } @*/
