//! The computed rows of the rule table: logic over clauses, equalities, quantifiers and datatypes. Each
//! function is one row, and what the row says is what it does. Any shape it does not expect fails the
//! step.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use temper_ir::limits::DepthLeft;
use temper_step::terms::{FALSE, NameId, Node, Op, Quantifier, Symbol, TRUE, TermId, Terms, id_at};

use super::arith::{self, are_distinct_values, index_of, polarity};
use super::table::Computed;
use super::{Arg, Why};

/*@ verus! { @*/

/// What a rule can read of where the step stands, besides its premises and arguments.
pub struct Context<'a> {
    /// The assumptions of the scopes open at this step.
    pub open_assumptions: &'a [TermId],
    /// The facts of each lemma this step may cite, by the text of its hash.
    pub lemmas: &'a BTreeMap<alloc::string::String, Vec<TermId>>,
}

/*@ } @*/

/*@ verus! { @*/

/// The conclusion of a computed rule whose proof stands, as Lean's `Rule.conclude` gives it.
pub fn apply_proved(
    terms: &mut Terms,
    rule: Computed,
    premises: &[TermId],
    args: &[Arg],
    context: &Context<'_>,
) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
        old(terms).all_held(context.open_assumptions@),
        vstd::std_specs::btree::key_obeys_cmp_spec::<alloc::string::String>(),
        forall|hash: alloc::string::String| #[trigger] context.lemmas@.contains_key(hash) ==> old(terms).all_held(context.lemmas@[hash]@),
    ensures
        gives(*old(terms), *final(terms), made, lean::computed_conclude(
            rule,
            old(terms).sig(),
            old(terms).tms(context.open_assumptions@),
            context.lemmas@.map_values(|facts: Vec<TermId>| old(terms).tms(facts@)),
            old(terms).tms(premises@),
            args@,
            arg_trees(*old(terms), args@),
        )),
@*/ {
    match rule {
        Computed::Resolution => resolution(terms, premises, args),
        Computed::ChainMResolution => chain_m_resolution(terms, premises, args),
        Computed::ChainResolution => chain_resolution(terms, premises, args),
        Computed::Factoring => factoring(terms, premises),
        Computed::Reordering => reordering(terms, premises, args),
        Computed::AndElim => and_elim(terms, premises, args),
        Computed::AndIntro => and_intro(terms, premises),
        Computed::NotOrElim => not_or_elim(terms, premises, args),
        Computed::NotAnd => not_and(terms, premises),
        Computed::CnfAndPos => cnf_and_pos(terms, args),
        Computed::CnfAndNeg => cnf_and_neg(terms, args),
        Computed::CnfOrPos => cnf_or_pos(terms, args),
        Computed::CnfOrNeg => cnf_or_neg(terms, args),
        Computed::Symm => symm(terms, premises),
        Computed::Trans => trans(terms, premises),
        Computed::Cong => cong(terms, premises, args, context),
        Computed::NaryCong => nary_cong(terms, premises, args),
        Computed::ProcessScope => process_scope(terms, premises, args),
        Computed::DistinctElim => distinct_elim(terms, args),
        Computed::DistinctValues => distinct_values(terms, args),
        Computed::AciNorm => aci_norm(terms, args),
        Computed::Absorb => absorb(terms, args),
        Computed::Evaluate => arith::evaluate(terms, args),
        Computed::ArithSumUb => arith::arith_sum_ub(terms, premises),
        Computed::ArithMultPos => arith::arith_multiply(terms, args, true),
        Computed::ArithMultNeg => arith::arith_multiply(terms, args, false),
        Computed::ArithPolyNorm => arith::arith_poly_norm(terms, args),
        Computed::ArithPolyNormRel => arith::arith_poly_norm_rel(terms, premises, args),
        Computed::ArithTrichotomy => arith::arith_trichotomy(terms, premises),
        Computed::IntTightUb => arith::int_tighten(terms, premises, true),
        Computed::IntTightLb => arith::int_tighten(terms, premises, false),
        Computed::IntGeqScaled => arith::int_geq_scaled(terms, args),
        Computed::IntEqScaled => arith::int_eq_scaled(terms, args),
        Computed::Instantiate => instantiate(terms, premises, args),
        Computed::Skolemize => skolemize(terms, premises),
        Computed::SkolemIntro => skolem_intro(terms, args),
        Computed::AlphaEquiv => alpha_equiv(terms, args),
        Computed::ExistsElim => exists_elim(terms, args),
        Computed::QuantVarElimEq => quant_var_elim_eq(terms, args),
        Computed::QuantMiniscopeAnd => quant_miniscope_and(terms, args),
        Computed::QuantUnusedVars => quant_unused_vars(terms, args),
        Computed::QuantMergePrenex => quant_merge_prenex(terms, args),
        Computed::DtSplit => dt_split(terms, args),
        Computed::DtInst => dt_inst(terms, args),
        Computed::DtCollapseSelector => dt_collapse_selector(terms, args),
        Computed::DtCollapseTester => dt_collapse_tester(terms, args),
        Computed::DtConsEq => dt_cons_eq(terms, args),
        Computed::DtConsEqClash => dt_cons_eq_clash(terms, args),
        Computed::Lemma => lemma(terms, args, context),
    }
}

/*@ } @*/

// ---- clauses ----

/*@ verus! { @*/

/*@
use alloc::boxed::Box;
use super::lean;
use super::lean::{args_held, arg_tree, arg_trees, gives, may_run};
use temper_step::terms::{Head, Tm, V, all_vars, distinct_vars, free_vars, has_free, sort_of, tm_and, tm_eq, tm_list, tm_not, tm_or, tm_purify, vars_of};
@*/

/// A formula's literals as a clause: `false` holds none, an `or` holds its items, and anything else is
/// one literal.
fn literals(terms: &Terms, clause: TermId) -> Result<Vec<TermId>, Why> /*@ named read @*/
/*@
    requires
        terms.well(),
        terms.holds(clause),
    ensures
        read matches Ok(items) ==> terms.all_held(items@) && terms.tms(items@) == lean::literals_of(terms.tm(clause)),
@*/ {
    /*@ proof { terms.lemma_truths(); } @*/
    if clause == FALSE {
        return Ok(Vec::new());
    }
    /*@ proof { assert(terms.tm(clause) != Tm::Bool(false)); } @*/
    match terms.op_args(clause, Op::Or)? {
        Some(items) => Ok(Terms::list_of(items)),
        None => {
            let one = Terms::list_of(&[clause]);
            /*@ proof { assert(terms.tms(one@) =~= seq![terms.tm(clause)]); assert(one@[0] == clause); } @*/
            Ok(one)
        }
    }
}

/// A clause from its literals: none is `false`, one is itself, and more are an `or`.
fn clause_of(terms: &mut Terms, literals: Vec<TermId>) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(literals@),
    ensures
        gives(*old(terms), *final(terms), made, Some(lean::clause_of(old(terms).tms(literals@)))),
@*/ {
    /*@ proof { old(terms).lemma_truths(); } @*/
    if literals.is_empty() {
        Ok(FALSE)
    } else if literals.len() == 1 {
        Ok(id_at(literals.as_slice(), 0))
    } else {
        Ok(terms.op(Op::Or, literals)?)
    }
}

/// Whether this name is at this place of a list.
fn is_name_at(names: &[NameId], at: usize, name: NameId) -> bool /*@ named found @*/
/*@
    ensures
        found ==> at < names@.len() && names@[at as int] == name,
        !found && at < names@.len() ==> names@[at as int] != name,
@*/ {
    match names.get(at) {
        Some(held) => *held == name,
        None => false,
    }
}

/// The sides at this place of a list of them, which its caller has shown the list has.
fn side_at(sides: &[(TermId, TermId)], at: usize) -> (TermId, TermId) /*@ named side @*/
/*@
    requires
        at < sides@.len(),
    ensures
        side == sides@[at as int],
@*/ {
    match sides.get(at) {
        Some(side) => *side,
        None => (TRUE, TRUE),
    }
}

/// The literal a clause on the polarity's side holds, and the one on the other side.
fn pivot_sides(terms: &mut Terms, polarity_term: TermId, pivot: TermId) -> Result<(TermId, TermId), Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).holds(polarity_term),
        old(terms).holds(pivot),
    ensures
        final(terms).well(),
        old(terms).keeps(final(terms)),
        made matches Ok((here, there)) ==> {
            &&& final(terms).holds(here)
            &&& final(terms).holds(there)
            &&& old(terms).tm(polarity_term) is Bool
            &&& sort_of(old(terms).sig(), old(terms).tm(pivot)) == Some(temper_step::terms::BOOL)
            &&& lean::pivot_sides(old(terms).tm(polarity_term)->Bool_0, old(terms).tm(pivot))
                == (final(terms).tm(here), final(terms).tm(there))
        },
@*/ {
    let negated = terms.not(pivot)?;
    /*@
    proof {
        terms.lemma_held_sorted(negated);
    }
    @*/
    let side = polarity(polarity_term)?;
    /*@
    proof {
        old(terms).lemma_truths();
        temper_step::terms::lemma_not_sorted(terms.sig(), old(terms).tm(pivot));
    }
    @*/
    Ok(if side { (pivot, negated) } else { (negated, pivot) })
}

/*@
proof fn lemma_erase_at(ls: Seq<Tm>, at: int, l: Tm)
    requires
        0 <= at < ls.len(),
        ls[at] == l,
        forall|j: int| 0 <= j < at ==> #[trigger] ls[j] != l,
    ensures
        lean::erase(ls, l) == ls.remove(at),
    decreases at,
{
    if at == 0 {
        assert(ls.remove(0) =~= ls.drop_first());
    } else {
        let rest = ls.drop_first();
        assert(rest[at - 1] == l);
        assert forall|j: int| 0 <= j < at - 1 implies #[trigger] rest[j] != l by {
            assert(rest[j] == ls[j + 1]);
        }
        lemma_erase_at(rest, at - 1, l);
        assert(seq![ls[0]] + rest.remove(at - 1) =~= ls.remove(at));
    }
}

proof fn lemma_erase_none(ls: Seq<Tm>, l: Tm)
    requires
        forall|j: int| 0 <= j < ls.len() ==> #[trigger] ls[j] != l,
    ensures
        lean::erase(ls, l) == ls,
    decreases ls.len(),
{
    if ls.len() > 0 {
        let rest = ls.drop_first();
        assert forall|j: int| 0 <= j < rest.len() implies #[trigger] rest[j] != l by {
            assert(rest[j] == ls[j + 1]);
        }
        lemma_erase_none(rest, l);
        assert(seq![ls[0]] + rest =~= ls);
    }
}
@*/

/// A clause without one literal. A clause that is that literal, an `or` included, is left with nothing.
fn without(terms: &Terms, clause: TermId, literal: TermId) -> Result<Vec<TermId>, Why> /*@ named left @*/
/*@
    requires
        terms.well(),
        terms.holds(clause),
        terms.holds(literal),
    ensures
        left matches Ok(items) ==> terms.all_held(items@)
            && terms.tms(items@) == lean::without_literal(terms.tm(literal), terms.tm(clause)),
@*/ {
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    if clause == literal {
        return Ok(Vec::new());
    }
    let mut items = literals(terms, clause)?;
    /*@ let ghost held = items@; @*/
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            terms.well(),
            terms.holds(literal),
            0 <= at <= items@.len(),
            items@ == held,
            terms.all_held(held),
            terms.tms(held) == lean::literals_of(terms.tm(clause)),
            terms.tm(clause) != terms.tm(literal),
            forall|a: TermId, b: TermId| terms.holds(a) && terms.holds(b) && #[trigger] terms.tm(a) == #[trigger] terms.tm(b) ==> a == b,
            forall|j: int| 0 <= j < at ==> #[trigger] held[j] != literal,
        decreases items@.len() - at,
    @*/
    {
        if id_at(items.as_slice(), at) == literal {
            /*@ let ghost before = items@; @*/
            items.remove(at);
            /*@
            proof {
                let ts = terms.tms(before);
                assert forall|j: int| 0 <= j < at implies #[trigger] ts[j] != terms.tm(literal) by {
                    assert(ts[j] == terms.tm(before[j]));
                    assert(terms.holds(before[j]));
                }
                lemma_erase_at(ts, at as int, terms.tm(literal));
                assert(terms.tms(items@) =~= ts.remove(at as int));
                assert forall|i: int| 0 <= i < items@.len() implies terms.holds(#[trigger] items@[i]) by {
                    if i < at {
                        assert(items@[i] == before[i]);
                    } else {
                        assert(items@[i] == before[i + 1]);
                    }
                }
            }
            @*/
            return Ok(items);
        }
        at = at.saturating_add(1);
    }
    /*@
    proof {
        let ts = terms.tms(held);
        assert forall|j: int| 0 <= j < ts.len() implies #[trigger] ts[j] != terms.tm(literal) by {
            assert(ts[j] == terms.tm(held[j]));
            assert(terms.holds(held[j]));
        }
        lemma_erase_none(ts, terms.tm(literal));
    }
    @*/
    Ok(items)
}

fn resolution(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made,
            lean::resolution(old(terms).sig(), old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let [first, second] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    let [Arg::Term(polarity_term), Arg::Term(pivot)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(before.holds(premises@[0]));
        assert(before.holds(premises@[1]));
        assert(args@[0] == Arg::Term(*polarity_term));
        assert(args@[1] == Arg::Term(*pivot));
    }
    @*/
    let (here, there) = pivot_sides(terms, *polarity_term, *pivot)?;
    let mut result = without(terms, *first, here)?;
    let mut rest = without(terms, *second, there)?;
    /*@ let ghost (one, two) = (result@, rest@); @*/
    result.append(&mut rest);
    /*@
    proof {
        assert(result@ =~= one + two);
        assert(terms.tms(result@) =~= terms.tms(one) + terms.tms(two));
        assert forall|i: int| 0 <= i < result@.len() implies terms.holds(#[trigger] result@[i]) by {
            if i < one.len() {
                assert(result@[i] == one[i]);
            } else {
                assert(result@[i] == two[i - one.len()]);
            }
        }
        assert(before.tm(*first) == terms.tm(*first));
        assert(before.tm(*second) == terms.tm(*second));
        assert(before.tm(*polarity_term) == terms.tm(*polarity_term)) ;
        assert(arg_trees(before, args@)[0] == before.tm(*polarity_term));
        assert(arg_trees(before, args@)[1] == before.tm(*pivot));
        assert(before.tms(premises@)[0] == before.tm(*first));
        assert(before.tms(premises@)[1] == before.tm(*second));
    }
    @*/
    clause_of(terms, result)
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// These ids are what this list of trees holds, each way.
spec fn set_matches(terms: Terms, set: Set<TermId>, trees: Seq<Tm>) -> bool {
    &&& forall|id: TermId| #[trigger] set.contains(id) ==> terms.holds(id) && trees.contains(terms.tm(id))
    &&& forall|t: Tm| #[trigger] trees.contains(t) ==> exists|id: TermId| #[trigger] set.contains(id) && terms.tm(id) == t
}

proof fn lemma_filter_contains(s: Seq<Tm>, p: spec_fn(Tm) -> bool, x: Tm)
    ensures
        s.filter(p).contains(x) <==> s.contains(x) && p(x),
    decreases s.len(),
{
    reveal(Seq::filter);
    if s.len() > 0 {
        let front = s.drop_last();
        lemma_filter_contains(front, p, x);
        let last = s.last();
        assert(s =~= front.push(last));
        if s.contains(x) {
            let k = choose|k: int| 0 <= k < s.len() && s[k] == x;
            if k < s.len() - 1 {
                assert(front[k] == x);
            }
        }
        if front.contains(x) {
            let k = choose|k: int| 0 <= k < front.len() && front[k] == x;
            assert(s[k] == x);
        }
        if p(last) {
            let pushed = front.filter(p).push(last);
            assert(s.filter(p) == pushed);
            if pushed.contains(x) {
                let k = choose|k: int| 0 <= k < pushed.len() && pushed[k] == x;
                if k < front.filter(p).len() {
                    assert(front.filter(p)[k] == x);
                }
            }
            if front.filter(p).contains(x) {
                let k = choose|k: int| 0 <= k < front.filter(p).len() && front.filter(p)[k] == x;
                assert(pushed[k] == x);
            }
            if x == last {
                assert(pushed[front.filter(p).len() as int] == x);
            }
        } else {
            assert(s.filter(p) == front.filter(p));
        }
    }
}

proof fn lemma_append_contains(a: Seq<Tm>, b: Seq<Tm>, x: Tm)
    ensures
        (a + b).contains(x) <==> a.contains(x) || b.contains(x),
{
    if (a + b).contains(x) {
        let k = choose|k: int| 0 <= k < (a + b).len() && (a + b)[k] == x;
        if k < a.len() {
            assert(a[k] == x);
        } else {
            assert(b[k - a.len()] == x);
        }
    }
    if a.contains(x) {
        let k = choose|k: int| 0 <= k < a.len() && a[k] == x;
        assert((a + b)[k] == x);
    }
    if b.contains(x) {
        let k = choose|k: int| 0 <= k < b.len() && b[k] == x;
        assert((a + b)[a.len() + k] == x);
    }
}

/// One step of the chain keeps a set and a list of literals saying one thing.
proof fn lemma_chain_step_matches(
    terms: Terms,
    before: Set<TermId>,
    left: Seq<Tm>,
    read: Seq<TermId>,
    after: Set<TermId>,
    here: TermId,
    there: TermId,
)
    requires
        terms.well(),
        terms.holds(here),
        terms.holds(there),
        terms.all_held(read),
        set_matches(terms, before, left),
        forall|id: TermId| #[trigger] after.contains(id) <==> (before.contains(id) && id != here)
            || (read.contains(id) && id != there),
    ensures
        set_matches(
            terms,
            after,
            left.filter(lean::other_than(terms.tm(here))) + terms.tms(read).filter(lean::other_than(terms.tm(there))),
        ),
{
    terms.lemma_trees_tell_ids();
    let rs = terms.tms(read);
    let p = lean::other_than(terms.tm(here));
    let q = lean::other_than(terms.tm(there));
    let joined = left.filter(p) + rs.filter(q);
    assert forall|id: TermId| #[trigger] after.contains(id) implies terms.holds(id) && joined.contains(terms.tm(id)) by {
        lemma_append_contains(left.filter(p), rs.filter(q), terms.tm(id));
        lemma_filter_contains(left, p, terms.tm(id));
        lemma_filter_contains(rs, q, terms.tm(id));
        if before.contains(id) && id != here {
            assert(terms.tm(id) != terms.tm(here));
            assert(p(terms.tm(id)));
        } else {
            let k = choose|k: int| 0 <= k < read.len() && read[k] == id;
            assert(terms.holds(read[k]));
            assert(rs[k] == terms.tm(id));
            assert(terms.tm(id) != terms.tm(there));
            assert(q(terms.tm(id)));
        }
    }
    assert forall|t: Tm| #[trigger] joined.contains(t) implies exists|id: TermId| #[trigger] after.contains(id) && terms.tm(id) == t by {
        lemma_append_contains(left.filter(p), rs.filter(q), t);
        lemma_filter_contains(left, p, t);
        lemma_filter_contains(rs, q, t);
        if left.contains(t) && p(t) {
            let id = choose|id: TermId| #[trigger] before.contains(id) && terms.tm(id) == t;
            assert(id != here);
            assert(after.contains(id));
        } else {
            let k = choose|k: int| 0 <= k < rs.len() && rs[k] == t;
            assert(rs[k] == terms.tm(read[k]));
            assert(read[k] != there);
            assert(read.contains(read[k]));
            assert(after.contains(read[k]));
        }
    }
}
@*/

/// A clause's literals, a clause that is the pivot itself being one literal.
fn reading(terms: &Terms, clause: TermId, pivot: Option<TermId>) -> Result<Vec<TermId>, Why> /*@ named read @*/
/*@
    requires
        terms.well(),
        terms.holds(clause),
        pivot matches Some(p) ==> terms.holds(p),
    ensures
        read matches Ok(items) ==> terms.all_held(items@) && terms.tms(items@) == lean::read_clause(
            match pivot { Some(p) => Some(terms.tm(p)), None => None }, terms.tm(clause)),
@*/ {
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    let is_the_pivot = match pivot {
        Some(found) => found == clause,
        None => false,
    };
    if is_the_pivot {
        let one = Terms::list_of(&[clause]);
        /*@ proof { assert(terms.tms(one@) =~= seq![terms.tm(clause)]); assert(one@[0] == clause); } @*/
        Ok(one)
    } else {
        literals(terms, clause)
    }
}

/// These ids as a set.
fn set_of(items: &[TermId]) -> BTreeSet<TermId> /*@ named set @*/
/*@
    ensures
        forall|id: TermId| #[trigger] set@.contains(id) <==> items@.contains(id),
@*/ {
    /*@ proof { temper_step::terms::term_ids_are_ordered(); } @*/
    let mut set = BTreeSet::new();
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            0 <= at <= items@.len(),
            forall|id: TermId| #[trigger] set@.contains(id) <==> items@.take(at as int).contains(id),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost was = items@.take(at as int); @*/
        set.insert(id_at(items, at));
        at = at.saturating_add(1);
        /*@
        proof {
            let now = items@.take(at as int);
            assert(now =~= was.push(items@[at - 1]));
            assert forall|id: TermId| #[trigger] set@.contains(id) <==> now.contains(id) by {
                if now.contains(id) {
                    let k = choose|k: int| 0 <= k < now.len() && now[k] == id;
                    if k < was.len() {
                        assert(was[k] == id);
                    }
                }
                if was.contains(id) {
                    let k = choose|k: int| 0 <= k < was.len() && was[k] == id;
                    assert(now[k] == id);
                }
                if id == items@[at - 1] {
                    assert(now[at - 1] == id);
                }
            }
        }
        @*/
    }
    /*@ proof { assert(items@.take(at as int) =~= items@); } @*/
    set
}

/// Puts these in the set, but for the one left out, and keeps a list of each that went in.
fn gather(set: &mut BTreeSet<TermId>, added: &mut Vec<TermId>, items: &[TermId], left_out: Option<TermId>)
/*@
    ensures
        forall|id: TermId| #[trigger] final(set)@.contains(id) <==> old(set)@.contains(id)
            || (items@.contains(id) && left_out != Some(id)),
        forall|id: TermId| #[trigger] final(added)@.contains(id) <== old(added)@.contains(id)
            || (items@.contains(id) && left_out != Some(id)),
@*/
{
    /*@
    let ghost was_set = set@;
    let ghost was_added = added@;
    proof { temper_step::terms::term_ids_are_ordered(); }
    @*/
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            0 <= at <= items@.len(),
            forall|id: TermId| #[trigger] set@.contains(id) <==> was_set.contains(id)
                || (items@.take(at as int).contains(id) && left_out != Some(id)),
            forall|id: TermId| #[trigger] added@.contains(id) <== was_added.contains(id)
                || (items@.take(at as int).contains(id) && left_out != Some(id)),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost was = items@.take(at as int); let ghost added_was = added@; @*/
        let item = id_at(items, at);
        let leave_it = match left_out {
            Some(other) => other == item,
            None => false,
        };
        if !leave_it {
            set.insert(item);
            added.push(item);
        }
        at = at.saturating_add(1);
        /*@
        proof {
            let now = items@.take(at as int);
            assert(now =~= was.push(item));
            assert forall|id: TermId| now.contains(id) implies was.contains(id) || id == item by {
                let k = choose|k: int| 0 <= k < now.len() && now[k] == id;
                if k < was.len() {
                    assert(was[k] == id);
                }
            }
            assert forall|id: TermId| was.contains(id) implies now.contains(id) by {
                let k = choose|k: int| 0 <= k < was.len() && was[k] == id;
                assert(now[k] == id);
            }
            assert(now[at - 1] == item);
            if !leave_it {
                assert(added@ == added_was.push(item));
                assert(added@[added_was.len() as int] == item);
                assert forall|id: TermId| added_was.contains(id) implies added@.contains(id) by {
                    let k = choose|k: int| 0 <= k < added_was.len() && added_was[k] == id;
                    assert(added@[k] == id);
                }
            }
            assert forall|id: TermId| was_added.contains(id) || (now.contains(id) && left_out != Some(id))
                implies #[trigger] added@.contains(id) by {
                if was.contains(id) && left_out != Some(id) || was_added.contains(id) {
                    assert(added_was.contains(id));
                }
            }
        }
        @*/
    }
    /*@ proof { assert(items@.take(at as int) =~= items@); } @*/
}

fn chain_m_resolution(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made,
            lean::chain_m_resolution(old(terms).sig(), old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(concluded), Arg::List(polarities), Arg::List(pivots)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if premises.is_empty() {
        return Err(Why::PremisesDoNotFit);
    }
    let count = premises.len().saturating_sub(1);
    if count != polarities.len() || count != pivots.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    /*@
    let ghost before = *terms;
    let ghost sig = before.sig();
    let ghost trees = arg_trees(before, args@);
    let ghost pols = before.tms(polarities@);
    let ghost ls = before.tms(pivots@);
    let ghost cs = before.tms(premises@);
    proof {
        assert(args@[0] == Arg::Term(*concluded));
        assert(args@[1] == Arg::List(*polarities));
        assert(args@[2] == Arg::List(*pivots));
        assert(trees[1] == tm_list(pols));
        assert(trees[2] == tm_list(ls));
        assert(trees[0] == before.tm(*concluded));
        assert(before.holds(*concluded));
        assert(before.all_held(polarities@));
        assert(before.all_held(pivots@));
    }
    @*/
    let mut sides: Vec<(TermId, TermId)> = Vec::new();
    let mut at: usize = 0;
    while at < count
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.keeps(&*terms),
            sig == before.sig(),
            before.well(),
            before.all_held(polarities@),
            before.all_held(pivots@),
            count == polarities@.len(),
            count == pivots@.len(),
            pols == before.tms(polarities@),
            ls == before.tms(pivots@),
            0 <= at <= count,
            sides@.len() == at,
            forall|k: int| 0 <= k < at ==> {
                &&& terms.holds(#[trigger] sides@[k].0)
                &&& terms.holds(sides@[k].1)
                &&& pols[k] is Bool
                &&& sort_of(sig, ls[k]) == Some(temper_step::terms::BOOL)
                &&& lean::pivot_sides(pols[k]->Bool_0, ls[k]) == (terms.tm(sides@[k].0), terms.tm(sides@[k].1))
            },
        decreases count - at,
    @*/
    {
        /*@
        let ghost at_now = at as int;
        proof {
            assert(pols[at_now] == before.tm(polarities@[at_now]));
            assert(ls[at_now] == before.tm(pivots@[at_now]));
            assert(before.holds(polarities@[at_now]));
            assert(before.holds(pivots@[at_now]));
        }
        @*/
        let side = pivot_sides(terms, id_at(polarities, at), id_at(pivots, at))?;
        /*@
        proof {
            assert(terms.sig() == sig);
            assert(terms.tm(polarities@[at_now]) == pols[at_now]) by {
                assert(before.holds(polarities@[at_now]));
            }
        }
        @*/
        sides.push(side);
        at = at.saturating_add(1);
    }
    /*@
    let ghost grown = *terms;
    proof {
        grown.lemma_trees_tell_ids();
        assert forall|i: int| 0 <= i < premises@.len() implies grown.holds(#[trigger] premises@[i]) && grown.tm(premises@[i]) == cs[i] by {
            assert(before.holds(premises@[i]));
            assert(cs[i] == before.tm(premises@[i]));
        }
        assert(before.holds(*concluded));
        temper_step::terms::term_ids_are_ordered();
    }
    @*/
    let first_pivot = if sides.is_empty() {
        None
    } else {
        Some(side_at(sides.as_slice(), 0).0)
    };
    let first_read = reading(terms, id_at(premises, 0), first_pivot)?;
    let mut result: BTreeSet<TermId> = BTreeSet::new();
    let mut added: Vec<TermId> = Vec::new();
    gather(&mut result, &mut added, first_read.as_slice(), None);
    /*@
    let ghost first_clause_read = lean::read_clause(
        if pols.len() > 0 && pols[0] is Bool && ls.len() > 0 { Some(lean::pivot_sides(pols[0]->Bool_0, ls[0]).0) } else { None },
        cs[0],
    );
    let ghost mut left = grown.tms(first_read@);
    let ghost rest_clauses = cs.drop_first();
    proof {
        if count > 0 {
            assert(pols[0] is Bool);
            assert(grown.tm(sides@[0].0) == lean::pivot_sides(pols[0]->Bool_0, ls[0]).0);
        }
        assert(left == first_clause_read);
        assert forall|id: TermId| #[trigger] result@.contains(id) implies grown.holds(id) && left.contains(grown.tm(id)) by {
            assert(first_read@.contains(id));
            let k = choose|k: int| 0 <= k < first_read@.len() && first_read@[k] == id;
            assert(grown.holds(first_read@[k]));
            assert(left[k] == grown.tm(id));
        }
        assert forall|t: Tm| #[trigger] left.contains(t) implies exists|id: TermId| #[trigger] result@.contains(id) && grown.tm(id) == t by {
            let k = choose|k: int| 0 <= k < left.len() && left[k] == t;
            assert(first_read@.contains(first_read@[k]));
            assert(result@.contains(first_read@[k]));
        }
        assert(rest_clauses.skip(0) =~= rest_clauses);
        assert(pols.skip(0) =~= pols);
        assert(ls.skip(0) =~= ls);
    }
    let ghost whole = lean::chain_left(sig, left, rest_clauses, pols, ls);
    @*/
    let mut step: usize = 0;
    while step < count
    /*@
        invariant
            *terms == grown,
            grown.well(),
            before == *old(terms),
            before.keeps(&grown),
            cs.len() == premises@.len(),
            sig == grown.sig(),
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            0 <= step <= count,
            count == sides@.len(),
            count + 1 == premises@.len(),
            rest_clauses.len() == count,
            pols.len() == count,
            ls.len() == count,
            rest_clauses == cs.drop_first(),
            forall|k: int| 0 <= k < count ==> {
                &&& grown.holds(#[trigger] sides@[k].0)
                &&& grown.holds(sides@[k].1)
                &&& pols[k] is Bool
                &&& sort_of(sig, ls[k]) == Some(temper_step::terms::BOOL)
                &&& lean::pivot_sides(pols[k]->Bool_0, ls[k]) == (grown.tm(sides@[k].0), grown.tm(sides@[k].1))
            },
            forall|i: int| 0 <= i < premises@.len() ==> grown.holds(#[trigger] premises@[i]) && grown.tm(premises@[i]) == cs[i],
            set_matches(grown, result@, left),
            forall|id: TermId| #[trigger] result@.contains(id) ==> added@.contains(id),
            lean::chain_left(sig, left, rest_clauses.skip(step as int), pols.skip(step as int), ls.skip(step as int)) == whole,
        decreases count - step,
    @*/
    {
        /*@ let ghost was = result@; let ghost was_left = left; let ghost n = step as int; @*/
        let (here, there) = side_at(sides.as_slice(), step);
        result.remove(&here);
        /*@ proof { assert(forall|id: TermId| #[trigger] result@.contains(id) <==> was.contains(id) && id != here); } @*/
        /*@ let ghost took_out = result@; @*/
        let read = reading(terms, id_at(premises, step.saturating_add(1)), Some(there))?;
        gather(&mut result, &mut added, read.as_slice(), Some(there));
        /*@
        proof {
            assert(premises@[n + 1] == premises@[n + 1]);
            assert(cs[n + 1] == rest_clauses[n]);
            let (s0, s1) = lean::pivot_sides(pols[n]->Bool_0, ls[n]);
            assert(s0 == grown.tm(here) && s1 == grown.tm(there));
            assert forall|id: TermId| #[trigger] result@.contains(id) <==> (was.contains(id) && id != here)
                || (read@.contains(id) && id != there) by {
                if Some(there) != Some(id) {
                    assert(id != there);
                }
                if id != there {
                    assert(Some(there) != Some(id));
                }
            }
            lemma_chain_step_matches(grown, was, was_left, read@, result@, here, there);
            left = lean::chain_step(was_left, rest_clauses[n], (s0, s1));
            assert forall|id: TermId| #[trigger] result@.contains(id) implies added@.contains(id) by {
                if read@.contains(id) && Some(there) != Some(id) {
                } else {
                    assert(was.contains(id));
                }
            }
            let c_rest = rest_clauses.skip(n);
            let p_rest = pols.skip(n);
            let l_rest = ls.skip(n);
            assert(c_rest[0] == rest_clauses[n]);
            assert(p_rest[0] == pols[n]);
            assert(l_rest[0] == ls[n]);
            assert(c_rest.drop_first() =~= rest_clauses.skip(n + 1));
            assert(p_rest.drop_first() =~= pols.skip(n + 1));
            assert(l_rest.drop_first() =~= ls.skip(n + 1));
        }
        @*/
        step = step.saturating_add(1);
    }
    /*@
    proof {
        assert(rest_clauses.skip(count as int) =~= Seq::<Tm>::empty());
        assert(pols.skip(count as int) =~= Seq::<Tm>::empty());
        assert(ls.skip(count as int) =~= Seq::<Tm>::empty());
        assert(whole == Some(left));
    }
    @*/
    // The given clause must hold every literal left, read as a clause or as the one literal it is.
    let held_items = literals(terms, *concluded)?;
    let held = set_of(held_items.as_slice());
    let mut any_other = false;
    let mut any_missing = false;
    let mut check: usize = 0;
    while check < added.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            *terms == grown,
            grown.well(),
            before == *old(terms),
            before.keeps(&grown),
            0 <= check <= added@.len(),
            forall|k: int| 0 <= k < check && !any_other ==> result@.contains(#[trigger] added@[k]) ==> added@[k] == *concluded,
            forall|k: int| 0 <= k < check && !any_missing ==> result@.contains(#[trigger] added@[k]) ==> held@.contains(added@[k]),
        decreases added@.len() - check,
    @*/
    {
        let item = id_at(added.as_slice(), check);
        if result.contains(&item) {
            if item != *concluded {
                any_other = true;
            }
            if !held.contains(&item) {
                any_missing = true;
            }
        }
        check = check.saturating_add(1);
    }
    let only_itself = result.contains(concluded) && !any_other;
    if !only_itself && any_missing {
        return Err(Why::SideConditionFails);
    }
    /*@
    proof {
        let c = grown.tm(*concluded);
        assert(trees[0] == c);
        assert(forall|id: TermId| #[trigger] added@.contains(id) ==> exists|k: int| 0 <= k < added@.len() && added@[k] == id);
        if only_itself {
            assert(left.contains(c));
            assert(left.len() > 0);
            assert forall|i: int| 0 <= i < left.len() implies #[trigger] left[i] == c by {
                assert(left.contains(left[i]));
                let id = choose|id: TermId| #[trigger] result@.contains(id) && grown.tm(id) == left[i];
                assert(added@.contains(id));
                let k = choose|k: int| 0 <= k < added@.len() && added@[k] == id;
                assert(added@[k] == *concluded);
            }
        } else {
            assert forall|i: int| 0 <= i < left.len() implies lean::literals_of(c).contains(#[trigger] left[i]) by {
                assert(left.contains(left[i]));
                let id = choose|id: TermId| #[trigger] result@.contains(id) && grown.tm(id) == left[i];
                assert(added@.contains(id));
                let k = choose|k: int| 0 <= k < added@.len() && added@[k] == id;
                assert(held@.contains(added@[k]));
                assert(held_items@.contains(id));
                let p = choose|p: int| 0 <= p < held_items@.len() && held_items@[p] == id;
                assert(grown.tms(held_items@)[p] == grown.tm(id));
            }
        }
    }
    @*/
    Ok(*concluded)
}

/// A clause as `chain_resolution` reads it: an `or` holds its items, `false` none, and anything else is no list.
fn clause_items(terms: &Terms, clause: TermId) -> Result<Vec<TermId>, Why> /*@ named read @*/
/*@
    requires
        terms.well(),
        terms.holds(clause),
    ensures
        read matches Ok(items) ==> terms.all_held(items@) && lean::clause_list(terms.tm(clause)) == Some(terms.tms(items@)),
@*/ {
    /*@ proof { terms.lemma_truths(); } @*/
    if clause == FALSE {
        return Ok(Vec::new());
    }
    /*@ proof { assert(terms.tm(clause) != Tm::Bool(false)); } @*/
    match terms.op_args(clause, Op::Or)? {
        Some(items) => Ok(Terms::list_of(items)),
        None => Err(Why::PremisesDoNotFit),
    }
}

/// Where this id first stands in a list.
fn first_place(items: &[TermId], item: TermId) -> Option<usize> /*@ named found @*/
/*@
    ensures
        found matches Some(at) ==> at < items@.len() && items@[at as int] == item
            && forall|j: int| 0 <= j < at ==> #[trigger] items@[j] != item,
        found is None ==> forall|j: int| 0 <= j < items@.len() ==> #[trigger] items@[j] != item,
@*/ {
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            0 <= at <= items@.len(),
            forall|j: int| 0 <= j < at ==> #[trigger] items@[j] != item,
        decreases items@.len() - at,
    @*/
    {
        if id_at(items, at) == item {
            return Some(at);
        }
        at = at.saturating_add(1);
    }
    None
}

/// These items, where each of `takes` takes out one of them, the first it meets.
fn list_diff(/*@ Ghost(terms): Ghost<Terms>, @*/ items: &[TermId], takes: &[TermId]) -> Vec<TermId> /*@ named left @*/
/*@
    requires
        terms.well(),
        terms.all_held(items@),
        terms.all_held(takes@),
    ensures
        terms.all_held(left@),
        terms.tms(left@) == lean::list_diff(terms.tms(items@), terms.tms(takes@)),
@*/ {
    let mut left: Vec<TermId> = Vec::new();
    let mut taking = Terms::list_of(takes);
    /*@
    let ghost ts = terms.tms(items@);
    let ghost whole = lean::list_diff(ts, terms.tms(takes@));
    proof {
        terms.lemma_trees_tell_ids();
        assert(ts.skip(0) =~= ts);
        assert(terms.tms(left@) =~= Seq::<Tm>::empty());
        assert(Seq::<Tm>::empty() + whole =~= whole);
    }
    @*/
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            terms.well(),
            forall|a: TermId, b: TermId| terms.holds(a) && terms.holds(b) && #[trigger] terms.tm(a) == #[trigger] terms.tm(b) ==> a == b,
            terms.all_held(items@),
            terms.all_held(taking@),
            terms.all_held(left@),
            ts == terms.tms(items@),
            0 <= at <= items@.len(),
            terms.tms(left@) + lean::list_diff(ts.skip(at as int), terms.tms(taking@)) == whole,
        decreases items@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost here = ts.skip(n);
        let ghost was_left = left@;
        let ghost was_taking = taking@;
        let ghost bs = terms.tms(taking@);
        proof {
            assert(terms.holds(items@[n]));
            assert(ts[n] == terms.tm(items@[n]));
            assert(here[0] == ts[n]);
            assert(here.drop_first() =~= ts.skip(n + 1));
        }
        @*/
        let item = id_at(items, at);
        match first_place(taking.as_slice(), item) {
            Some(place) => {
                taking.remove(place);
                /*@
                proof {
                    let p = place as int;
                    assert(bs[p] == terms.tm(item));
                    assert(bs.contains(terms.tm(item)));
                    assert forall|j: int| 0 <= j < p implies #[trigger] bs[j] != terms.tm(item) by {
                        assert(terms.holds(was_taking[j]));
                        assert(bs[j] == terms.tm(was_taking[j]));
                    }
                    lemma_erase_at(bs, p, terms.tm(item));
                    assert(terms.tms(taking@) =~= bs.remove(p));
                    assert forall|i: int| 0 <= i < taking@.len() implies terms.holds(#[trigger] taking@[i]) by {
                        if i < p {
                            assert(taking@[i] == was_taking[i]);
                        } else {
                            assert(taking@[i] == was_taking[i + 1]);
                        }
                    }
                }
                @*/
            }
            None => {
                left.push(item);
                /*@
                proof {
                    assert forall|j: int| 0 <= j < bs.len() implies #[trigger] bs[j] != terms.tm(item) by {
                        assert(terms.holds(was_taking[j]));
                        assert(bs[j] == terms.tm(was_taking[j]));
                    }
                    assert(!bs.contains(terms.tm(item)));
                    assert(terms.tms(left@) =~= terms.tms(was_left) + seq![terms.tm(item)]);
                    assert forall|i: int| 0 <= i < left@.len() implies terms.holds(#[trigger] left@[i]) by {
                        if i < was_left.len() {
                            assert(left@[i] == was_left[i]);
                        }
                    }
                    let rest = lean::list_diff(here.drop_first(), bs);
                    assert(terms.tms(left@) + rest =~= terms.tms(was_left) + (seq![terms.tm(item)] + rest));
                }
                @*/
            }
        }
        at = at.saturating_add(1);
    }
    /*@
    proof {
        assert(ts.skip(at as int) =~= Seq::<Tm>::empty());
        assert(terms.tms(left@) + Seq::<Tm>::empty() =~= terms.tms(left@));
    }
    @*/
    left
}

/// One literal, then these.
fn one_then(first: TermId, rest: &[TermId]) -> Vec<TermId> /*@ named all @*/
/*@
    ensures
        all@ == seq![first] + rest@,
@*/ {
    let mut all = Terms::list_of(&[first]);
    let mut others = Terms::list_of(rest);
    /*@ proof { assert(all@ =~= seq![first]); } @*/
    all.append(&mut others);
    /*@ proof { assert(all@ =~= seq![first] + rest@); } @*/
    all
}

/// Each pivot's two sides, as its polarity has them.
fn sides_of_pivots(terms: &mut Terms, polarities: &[TermId], pivots: &[TermId]) -> Result<Vec<(TermId, TermId)>, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(polarities@),
        old(terms).all_held(pivots@),
        polarities@.len() == pivots@.len(),
    ensures
        final(terms).well(),
        old(terms).keeps(final(terms)),
        made matches Ok(sides) ==> {
            &&& sides@.len() == polarities@.len()
            &&& forall|k: int| 0 <= k < sides@.len() ==> {
                &&& final(terms).holds(#[trigger] sides@[k].0)
                &&& final(terms).holds(sides@[k].1)
                &&& old(terms).tm(polarities@[k]) is Bool
                &&& sort_of(old(terms).sig(), old(terms).tm(pivots@[k])) == Some(temper_step::terms::BOOL)
                &&& lean::pivot_sides(old(terms).tm(polarities@[k])->Bool_0, old(terms).tm(pivots@[k]))
                    == (final(terms).tm(sides@[k].0), final(terms).tm(sides@[k].1))
            }
        },
@*/ {
    let mut sides: Vec<(TermId, TermId)> = Vec::new();
    let mut at: usize = 0;
    /*@ let ghost before = *terms; @*/
    while at < pivots.len()
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.keeps(&*terms),
            before.well(),
            before.all_held(polarities@),
            before.all_held(pivots@),
            polarities@.len() == pivots@.len(),
            0 <= at <= pivots@.len(),
            sides@.len() == at,
            forall|k: int| 0 <= k < at ==> {
                &&& terms.holds(#[trigger] sides@[k].0)
                &&& terms.holds(sides@[k].1)
                &&& before.tm(polarities@[k]) is Bool
                &&& sort_of(before.sig(), before.tm(pivots@[k])) == Some(temper_step::terms::BOOL)
                &&& lean::pivot_sides(before.tm(polarities@[k])->Bool_0, before.tm(pivots@[k]))
                    == (terms.tm(sides@[k].0), terms.tm(sides@[k].1))
            },
        decreases pivots@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost now = *terms;
        proof {
            assert(before.holds(polarities@[n]));
            assert(before.holds(pivots@[n]));
            assert(now.tm(polarities@[n]) == before.tm(polarities@[n]));
            assert(now.tm(pivots@[n]) == before.tm(pivots@[n]));
            assert(now.sig() == before.sig());
        }
        @*/
        let side = pivot_sides(terms, id_at(polarities, at), id_at(pivots, at))?;
        sides.push(side);
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at implies {
                &&& terms.holds(#[trigger] sides@[k].0)
                &&& terms.holds(sides@[k].1)
                &&& before.tm(polarities@[k]) is Bool
                &&& sort_of(before.sig(), before.tm(pivots@[k])) == Some(temper_step::terms::BOOL)
                &&& lean::pivot_sides(before.tm(polarities@[k])->Bool_0, before.tm(pivots@[k]))
                    == (terms.tm(sides@[k].0), terms.tm(sides@[k].1))
            } by {
                if k < n {
                    assert(now.holds(sides@[k].0));
                    assert(now.holds(sides@[k].1));
                }
            }
        }
        @*/
    }
    Ok(sides)
}

/// `chain_resolution`: what cvc5's `$chain_m_resolve` computes, reading the clauses from the last back.
fn chain_resolution(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made,
            lean::chain_resolution(old(terms).sig(), old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::List(polarities), Arg::List(pivots)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if premises.is_empty() {
        return Err(Why::PremisesDoNotFit);
    }
    let count = premises.len().saturating_sub(1);
    if count == 0 || count != polarities.len() || count != pivots.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    /*@
    let ghost before = *terms;
    let ghost sig = before.sig();
    let ghost trees = arg_trees(before, args@);
    let ghost pols = before.tms(polarities@);
    let ghost ls = before.tms(pivots@);
    let ghost cs = before.tms(premises@);
    let ghost rest = cs.drop_first();
    proof {
        assert(args@[0] == Arg::List(*polarities));
        assert(args@[1] == Arg::List(*pivots));
        assert(trees[0] == tm_list(pols));
        assert(trees[1] == tm_list(ls));
        assert(before.all_held(polarities@));
        assert(before.all_held(pivots@));
    }
    @*/
    let sides = sides_of_pivots(terms, polarities.as_slice(), pivots.as_slice())?;
    /*@
    let ghost grown = *terms;
    proof {
        grown.lemma_trees_tell_ids();
        assert forall|i: int| 0 <= i < premises@.len() implies grown.holds(#[trigger] premises@[i]) && grown.tm(premises@[i]) == cs[i] by {
            assert(before.holds(premises@[i]));
            assert(cs[i] == before.tm(premises@[i]));
        }
        assert forall|k: int| 0 <= k < count implies pols[k] == before.tm(polarities@[k]) && ls[k] == before.tm(pivots@[k]) by {
        }
        assert(rest.skip(count as int) =~= Seq::<Tm>::empty());
        assert(pols.skip(count as int) =~= Seq::<Tm>::empty());
        assert(ls.skip(count as int) =~= Seq::<Tm>::empty());
        assert(grown.tms(Seq::<TermId>::empty()) =~= Seq::<Tm>::empty());
    }
    @*/
    let mut left: Vec<TermId> = Vec::new();
    let mut taken: Vec<TermId> = Vec::new();
    /*@
    proof {
        assert(left@ =~= Seq::<TermId>::empty());
        assert(taken@ =~= Seq::<TermId>::empty());
        assert(grown.tms(left@) =~= Seq::<Tm>::empty());
        assert(grown.tms(taken@) =~= Seq::<Tm>::empty());
    }
    @*/
    let mut at: usize = count;
    while at > 0
    /*@
        invariant
            *terms == grown,
            grown.well(),
            before == *old(terms),
            before.keeps(&grown),
            sig == before.sig(),
            sig == grown.sig(),
            0 <= at <= count,
            count > 0,
            count == sides@.len(),
            count + 1 == premises@.len(),
            cs.len() == premises@.len(),
            rest == cs.drop_first(),
            rest.len() == count,
            pols.len() == count,
            ls.len() == count,
            forall|a: TermId, b: TermId| grown.holds(a) && grown.holds(b) && #[trigger] grown.tm(a) == #[trigger] grown.tm(b) ==> a == b,
            forall|k: int| 0 <= k < count ==> {
                &&& grown.holds(#[trigger] sides@[k].0)
                &&& grown.holds(sides@[k].1)
                &&& pols[k] is Bool
                &&& sort_of(sig, ls[k]) == Some(temper_step::terms::BOOL)
                &&& lean::pivot_sides(pols[k]->Bool_0, ls[k]) == (grown.tm(sides@[k].0), grown.tm(sides@[k].1))
            },
            forall|i: int| 0 <= i < premises@.len() ==> grown.holds(#[trigger] premises@[i]) && grown.tm(premises@[i]) == cs[i],
            grown.all_held(left@),
            grown.all_held(taken@),
            taken@.len() == count - at,
            lean::chain_back(sig, rest.skip(at as int), pols.skip(at as int), ls.skip(at as int))
                == Some((grown.tms(left@), grown.tms(taken@))),
        decreases at,
    @*/
    {
        let step = at.saturating_sub(1);
        let (here, there) = side_at(sides.as_slice(), step);
        let clause = id_at(premises, at);
        /*@
        let ghost n = step as int;
        let ghost was_left = left@;
        let ghost was_taken = taken@;
        let ghost was_left_trees = grown.tms(left@);
        let ghost was_taken_trees = grown.tms(taken@);
        proof {
            let c_rest = rest.skip(n);
            let p_rest = pols.skip(n);
            let l_rest = ls.skip(n);
            assert(c_rest[0] == rest[n]);
            assert(rest[n] == cs[n + 1]);
            assert(cs[n + 1] == grown.tm(clause));
            assert(p_rest[0] == pols[n]);
            assert(l_rest[0] == ls[n]);
            assert(c_rest.drop_first() =~= rest.skip(n + 1));
            assert(p_rest.drop_first() =~= pols.skip(n + 1));
            assert(l_rest.drop_first() =~= ls.skip(n + 1));
            assert(c_rest.len() > 0 && p_rest.len() > 0 && l_rest.len() > 0);
            assert(lean::pivot_sides(pols[n]->Bool_0, ls[n]) == (grown.tm(here), grown.tm(there)));
        }
        @*/
        if clause != there {
            let items = clause_items(terms, clause)?;
            let takes = one_then(there, taken.as_slice());
            /*@
            proof {
                assert(grown.tms(takes@) =~= seq![grown.tm(there)] + was_taken_trees);
                assert forall|i: int| 0 <= i < takes@.len() implies grown.holds(#[trigger] takes@[i]) by {
                    if i > 0 {
                        assert(takes@[i] == was_taken[i - 1]);
                    }
                }
            }
            @*/
            let mut kept = list_diff(/*@ Ghost(*terms), @*/ items.as_slice(), takes.as_slice());
            /*@ let ghost diff = kept@; @*/
            kept.append(&mut left);
            /*@
            proof {
                assert(kept@ =~= diff + was_left);
                assert(grown.tms(kept@) =~= grown.tms(diff) + was_left_trees);
                assert forall|i: int| 0 <= i < kept@.len() implies grown.holds(#[trigger] kept@[i]) by {
                    if i < diff.len() {
                        assert(kept@[i] == diff[i]);
                    } else {
                        assert(kept@[i] == was_left[i - diff.len()]);
                    }
                }
            }
            @*/
            left = kept;
        }
        let next = one_then(here, taken.as_slice());
        /*@
        proof {
            assert(grown.tms(next@) =~= seq![grown.tm(here)] + was_taken_trees);
            assert forall|i: int| 0 <= i < next@.len() implies grown.holds(#[trigger] next@[i]) by {
                if i > 0 {
                    assert(next@[i] == was_taken[i - 1]);
                }
            }
        }
        @*/
        taken = next;
        at = step;
    }
    /*@
    proof {
        assert(rest.skip(0) =~= rest);
        assert(pols.skip(0) =~= pols);
        assert(ls.skip(0) =~= ls);
        assert(taken@.len() > 0);
        assert(trees[0]->App_1 == pols);
        assert(trees[1]->App_1 == ls);
        assert(lean::is_list(trees[0]));
        assert(lean::is_list(trees[1]));
    }
    @*/
    let first = id_at(taken.as_slice(), 0);
    let clause = id_at(premises, 0);
    /*@
    proof {
        assert(grown.tms(taken@)[0] == grown.tm(first));
        assert(grown.holds(taken@[0]));
        assert(cs[0] == grown.tm(clause));
    }
    @*/
    if clause == first {
        return clause_of(terms, left);
    }
    let items = clause_items(terms, clause)?;
    let mut kept = list_diff(/*@ Ghost(*terms), @*/ items.as_slice(), taken.as_slice());
    /*@ let ghost diff = kept@; let ghost was_left = left@; @*/
    kept.append(&mut left);
    /*@
    proof {
        assert(kept@ =~= diff + was_left);
        assert(grown.tms(kept@) =~= grown.tms(diff) + grown.tms(was_left));
        assert forall|i: int| 0 <= i < kept@.len() implies grown.holds(#[trigger] kept@[i]) by {
            if i < diff.len() {
                assert(kept@[i] == diff[i]);
            } else {
                assert(kept@[i] == was_left[i - diff.len()]);
            }
        }
    }
    @*/
    clause_of(terms, kept)
}

fn factoring(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::factoring(old(terms).tms(premises@))),
@*/ {
    let [clause] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@ proof { assert(terms.holds(premises@[0])); terms.lemma_trees_tell_ids(); temper_step::terms::term_ids_are_ordered(); } @*/
    let items = literals(terms, *clause)?;
    let mut seen: BTreeSet<TermId> = BTreeSet::new();
    let mut kept: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    /*@ let ghost ts = terms.tms(items@); @*/
    while at < items.len()
    /*@
        invariant
            terms.well(),
            *terms == *old(terms),
            terms.holds(*clause),
            terms.tms(items@) == lean::literals_of(terms.tm(*clause)),
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            terms.all_held(items@),
            ts == terms.tms(items@),
            0 <= at <= items@.len(),
            terms.all_held(kept@),
            terms.tms(kept@) == lean::erase_dups(ts.take(at as int)),
            forall|id: TermId| #[trigger] seen@.contains(id) <==> items@.take(at as int).contains(id),
            forall|a: TermId, b: TermId| terms.holds(a) && terms.holds(b) && #[trigger] terms.tm(a) == #[trigger] terms.tm(b) ==> a == b,
        decreases items@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost was = items@.take(n);
        let ghost was_kept = kept@;
        proof {
            assert(ts.take(n + 1).drop_last() =~= ts.take(n));
            assert(ts.take(n + 1).last() == ts[n]);
            assert(terms.holds(items@[n]));
            assert(ts[n] == terms.tm(items@[n]));
            assert(ts.take(n).contains(ts[n]) == was.contains(items@[n])) by {
                if ts.take(n).contains(ts[n]) {
                    let k = choose|k: int| 0 <= k < n && ts.take(n)[k] == ts[n];
                    assert(ts[k] == terms.tm(items@[k]));
                    assert(terms.holds(items@[k]));
                    assert(was[k] == items@[n]);
                }
                if was.contains(items@[n]) {
                    let k = choose|k: int| 0 <= k < n && was[k] == items@[n];
                    assert(ts.take(n)[k] == ts[n]);
                }
            }
        }
        @*/
        let item = id_at(items.as_slice(), at);
        if seen.insert(item) {
            kept.push(item);
            /*@
            proof {
                assert(terms.tms(kept@) =~= terms.tms(was_kept).push(terms.tm(item)));
                assert forall|i: int| 0 <= i < kept@.len() implies terms.holds(#[trigger] kept@[i]) by {
                    if i < was_kept.len() {
                        assert(kept@[i] == was_kept[i]);
                    }
                }
            }
            @*/
        }
        at = at.saturating_add(1);
        /*@
        proof {
            let now = items@.take(at as int);
            assert(now =~= was.push(item));
            assert forall|id: TermId| #[trigger] seen@.contains(id) <==> now.contains(id) by {
                if now.contains(id) {
                    let k = choose|k: int| 0 <= k < now.len() && now[k] == id;
                    if k < was.len() {
                        assert(was[k] == id);
                    }
                }
                if was.contains(id) {
                    let k = choose|k: int| 0 <= k < was.len() && was[k] == id;
                    assert(now[k] == id);
                }
                if id == item {
                    assert(now[n] == id);
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert(ts.take(ts.len() as int) =~= ts);
        assert(terms.tms(premises@)[0] == terms.tm(*clause));
    }
    @*/
    clause_of(terms, kept)
}

fn reordering(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::reordering(old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let ([clause], [Arg::Term(reordered)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    proof {
        assert(terms.holds(premises@[0]));
        assert(args@[0] == Arg::Term(*reordered));
        assert(terms.holds(*reordered));
        temper_step::terms::term_ids_are_ordered();
    }
    @*/
    let held_items = literals(terms, *reordered)?;
    let held = set_of(held_items.as_slice());
    let items = literals(terms, *clause)?;
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            terms.well(),
            *terms == *old(terms),
            0 <= at <= items@.len(),
            forall|k: int| 0 <= k < at ==> held@.contains(#[trigger] items@[k]),
        decreases items@.len() - at,
    @*/
    {
        if !held.contains(&id_at(items.as_slice(), at)) {
            return Err(Why::SideConditionFails);
        }
        at = at.saturating_add(1);
    }
    /*@
    proof {
        assert(terms.tms(premises@)[0] == terms.tm(*clause));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*reordered));
        assert forall|l: Tm| #[trigger] lean::literals_of(terms.tm(*clause)).contains(l)
            implies lean::literals_of(terms.tm(*reordered)).contains(l) by {
            let k = choose|k: int| 0 <= k < terms.tms(items@).len() && terms.tms(items@)[k] == l;
            assert(held@.contains(items@[k]));
            assert(held_items@.contains(items@[k]));
            let p = choose|p: int| 0 <= p < held_items@.len() && held_items@[p] == items@[k];
            assert(terms.tms(held_items@)[p] == terms.tm(items@[k]));
            assert(terms.tms(items@)[k] == terms.tm(items@[k]));
        }
    }
    @*/
    Ok(*reordered)
}

fn nth_item(terms: &Terms, list: TermId, op: Op, index: TermId) -> Result<TermId, Why> /*@ named found @*/
/*@
    requires
        terms.well(),
        terms.holds(list),
    ensures
        found matches Ok(item) ==> {
            &&& terms.holds(item)
            &&& lean::is_op(terms.tm(list), op)
            &&& terms.holds(index)
            &&& terms.tm(index) is Int
            &&& lean::item_at(terms.tm(list)->App_1, terms.tm(index)->Int_0) == Some(terms.tm(item))
        },
@*/ {
    let Some(items) = terms.op_args(list, op)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let at = index_of(terms, index)?;
    if at < items.len() {
        /*@ proof { assert(terms.tms(items@)[at as int] == terms.tm(items@[at as int])); assert(terms.holds(items@[at as int])); } @*/
        Ok(id_at(items, at))
    } else {
        Err(Why::ArgumentsDoNotFit)
    }
}

fn and_elim(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::and_elim(old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let ([conjunction], [Arg::Term(index)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@ proof { assert(terms.holds(premises@[0])); assert(args@[0] == Arg::Term(*index)); assert(terms.tms(premises@)[0] == terms.tm(*conjunction)); assert(arg_trees(*terms, args@)[0] == terms.tm(*index)); } @*/
    nth_item(terms, *conjunction, Op::And, *index)
}

fn and_intro(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::and_intro(old(terms).tms(premises@))),
@*/ {
    Ok(terms.op(Op::And, Terms::list_of(premises))?)
}

fn not_or_elim(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::not_or_elim(old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let ([negated], [Arg::Term(index)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@ proof { assert(terms.holds(premises@[0])); assert(args@[0] == Arg::Term(*index)); assert(terms.tms(premises@)[0] == terms.tm(*negated)); assert(arg_trees(*terms, args@)[0] == terms.tm(*index)); } @*/
    let Some(disjunction) = terms.negated(*negated)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let item = nth_item(terms, disjunction, Op::Or, *index)?;
    Ok(terms.not(item)?)
}

/// `(not l0) .. (not ln)` for the items of an `and`.
fn each_negated(terms: &mut Terms, conjunction: TermId) -> Result<Vec<TermId>, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).holds(conjunction),
    ensures
        final(terms).well(),
        old(terms).keeps(final(terms)),
        made matches Ok(negated) ==> {
            &&& lean::is_op(old(terms).tm(conjunction), Op::And)
            &&& final(terms).all_held(negated@)
            &&& final(terms).tms(negated@) == lean::each_not(old(terms).tm(conjunction)->App_1)
        },
@*/ {
    let Some(found) = terms.op_args(conjunction, Op::And)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let items = Terms::list_of(found);
    /*@ let ghost before = *terms; let ghost fs = before.tms(items@); @*/
    let mut negated: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            terms.well(),
            before.well(),
            before == *old(terms),
            before.keeps(&*terms),
            before.all_held(items@),
            fs == before.tms(items@),
            0 <= at <= items@.len(),
            negated@.len() == at,
            forall|k: int| 0 <= k < at ==> terms.holds(#[trigger] negated@[k]) && terms.tm(negated@[k]) == tm_not(fs[k]),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost n = at as int; let ghost mid = *terms; proof { assert(before.holds(items@[n])); assert(fs[n] == before.tm(items@[n])); } @*/
        let one = terms.not(id_at(items.as_slice(), at))?;
        negated.push(one);
        at = at.saturating_add(1);
        /*@ proof { assert(mid.tm(items@[n]) == fs[n]); } @*/
    }
    /*@
    proof {
        assert(terms.tms(negated@) =~= lean::each_not(fs));
    }
    @*/
    Ok(negated)
}

fn not_and(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::not_and(old(terms).tms(premises@))),
@*/ {
    let [negated] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@ proof { assert(terms.holds(premises@[0])); assert(terms.tms(premises@)[0] == terms.tm(*negated)); } @*/
    let Some(conjunction) = terms.negated(*negated)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let items = each_negated(terms, conjunction)?;
    Ok(terms.op(Op::Or, items)?)
}

fn cnf_and_pos(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::cnf_and_pos(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(conjunction), Arg::Term(index)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@ let ghost before = *terms; proof { assert(args@[0] == Arg::Term(*conjunction)); assert(args@[1] == Arg::Term(*index)); assert(terms.holds(*conjunction)); assert(arg_trees(before, args@)[0] == before.tm(*conjunction)); assert(arg_trees(before, args@)[1] == before.tm(*index)); } @*/
    let item = nth_item(terms, *conjunction, Op::And, *index)?;
    let negated = terms.not(*conjunction)?;
    let parts = Terms::list_of(&[negated, item]);
    /*@ proof { assert(terms.tms(parts@) =~= seq![terms.tm(negated), terms.tm(item)]); assert(parts@[0] == negated); assert(parts@[1] == item); assert(terms.tm(item) == before.tm(item)); } @*/
    Ok(terms.op(Op::Or, parts)?)
}

fn cnf_and_neg(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::cnf_and_neg(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(conjunction)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@ let ghost before = *terms; proof { assert(args@[0] == Arg::Term(*conjunction)); assert(terms.holds(*conjunction)); assert(arg_trees(before, args@)[0] == before.tm(*conjunction)); } @*/
    let mut items = Terms::list_of(&[*conjunction]);
    let mut negated = match each_negated(terms, *conjunction) {
        Ok(negated) => negated,
        Err(_) => return Err(Why::ArgumentsDoNotFit),
    };
    /*@ let ghost (head, tail) = (items@, negated@); @*/
    items.append(&mut negated);
    /*@
    proof {
        assert(head[0] == *conjunction);
        assert(terms.tm(*conjunction) == before.tm(*conjunction));
        assert(items@ =~= head + tail);
        assert(terms.tms(items@) =~= seq![terms.tm(*conjunction)] + terms.tms(tail));
        assert forall|i: int| 0 <= i < items@.len() implies terms.holds(#[trigger] items@[i]) by {
            if i == 0 {
                assert(items@[0] == *conjunction);
            } else {
                assert(items@[i] == tail[i - 1]);
            }
        }
    }
    @*/
    Ok(terms.op(Op::Or, items)?)
}

fn cnf_or_pos(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::cnf_or_pos(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(disjunction)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@ let ghost before = *terms; proof { assert(args@[0] == Arg::Term(*disjunction)); assert(terms.holds(*disjunction)); assert(arg_trees(before, args@)[0] == before.tm(*disjunction)); } @*/
    let Some(found) = terms.op_args(*disjunction, Op::Or)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let mut items = Terms::list_of(found);
    let negated = terms.not(*disjunction)?;
    let mut clause = Terms::list_of(&[negated]);
    /*@ let ghost (head, tail) = (clause@, items@); @*/
    clause.append(&mut items);
    /*@
    proof {
        assert(head[0] == negated);
        assert(clause@ =~= head + tail);
        assert(before.all_held(tail));
        assert(terms.tms(tail) =~= before.tms(tail)) by {
            assert forall|i: int| 0 <= i < tail.len() implies terms.tm(tail[i]) == before.tm(tail[i]) by {
                assert(before.holds(tail[i]));
            }
        }
        assert(terms.tms(clause@) =~= seq![terms.tm(negated)] + before.tms(tail));
        assert forall|i: int| 0 <= i < clause@.len() implies terms.holds(#[trigger] clause@[i]) by {
            if i == 0 {
                assert(clause@[0] == negated);
            } else {
                assert(clause@[i] == tail[i - 1]);
                assert(before.holds(tail[i - 1]));
            }
        }
    }
    @*/
    Ok(terms.op(Op::Or, clause)?)
}

fn cnf_or_neg(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::cnf_or_neg(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(disjunction), Arg::Term(index)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@ let ghost before = *terms; proof { assert(args@[0] == Arg::Term(*disjunction)); assert(args@[1] == Arg::Term(*index)); assert(terms.holds(*disjunction)); assert(arg_trees(before, args@)[0] == before.tm(*disjunction)); assert(arg_trees(before, args@)[1] == before.tm(*index)); } @*/
    let item = nth_item(terms, *disjunction, Op::Or, *index)?;
    let negated = terms.not(item)?;
    let parts = Terms::list_of(&[*disjunction, negated]);
    /*@ proof { assert(terms.tms(parts@) =~= seq![terms.tm(*disjunction), terms.tm(negated)]); assert(parts@[0] == *disjunction); assert(parts@[1] == negated); assert(terms.tm(*disjunction) == before.tm(*disjunction)); } @*/
    Ok(terms.op(Op::Or, parts)?)
}

/*@ } @*/

// ---- equalities ----

/*@ verus! { @*/

fn symm(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::symm(old(terms).tms(premises@))),
@*/ {
    let [premise] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@ proof { assert(terms.holds(premises@[0])); assert(terms.tms(premises@)[0] == terms.tm(*premise)); } @*/
    if let Some((left, right)) = terms.eq_sides(*premise)? {
        return Ok(terms.equals(right, left)?);
    }
    let Some(equality) = terms.negated(*premise)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let Some((left, right)) = terms.eq_sides(equality)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let turned = terms.equals(right, left)?;
    Ok(terms.not(turned)?)
}

/*@
/// `end_of_chain` after reading one more link.
proof fn lemma_chain_link(ps: Seq<Tm>, at: int, end: Tm)
    requires
        1 <= at < ps.len(),
        lean::is_eq(ps[at]),
        lean::eq_left(ps[at]) == end,
    ensures
        lean::end_of_chain(end, ps.skip(at)) == lean::end_of_chain(lean::eq_right(ps[at]), ps.skip(at + 1)),
{
    assert(ps.skip(at)[0] == ps[at]);
    assert(ps.skip(at).drop_first() =~= ps.skip(at + 1));
}
@*/

fn trans(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::trans(old(terms).tms(premises@))),
@*/ {
    if premises.is_empty() {
        return Err(Why::PremisesDoNotFit);
    }
    /*@ let ghost ps = terms.tms(premises@); proof { assert(terms.holds(premises@[0])); assert(ps[0] == terms.tm(premises@[0])); assert(ps.skip(1) =~= ps.drop_first()); terms.lemma_trees_tell_ids(); } @*/
    let Some((start, first_end)) = terms.eq_sides(id_at(premises, 0))? else {
        return Err(Why::PremisesDoNotFit);
    };
    let mut end = first_end;
    let mut at: usize = 1;
    while at < premises.len()
    /*@
        invariant
            terms.well(),
            *terms == *old(terms),
            terms.all_held(premises@),
            ps == terms.tms(premises@),
            ps.len() == premises@.len(),
            1 <= at <= premises@.len(),
            terms.holds(end),
            terms.holds(start),
            lean::end_of_chain(lean::eq_right(ps[0]), ps.drop_first())
                == lean::end_of_chain(terms.tm(end), ps.skip(at as int)),
            forall|a: TermId, b: TermId| terms.holds(a) && terms.holds(b) && #[trigger] terms.tm(a) == #[trigger] terms.tm(b) ==> a == b,
        decreases premises@.len() - at,
    @*/
    {
        /*@ proof { assert(terms.holds(premises@[at as int])); assert(ps[at as int] == terms.tm(premises@[at as int])); } @*/
        let Some((left, right)) = terms.eq_sides(id_at(premises, at))? else {
            return Err(Why::PremisesDoNotFit);
        };
        if left != end {
            return Err(Why::SideConditionFails);
        }
        /*@ proof { lemma_chain_link(ps, at as int, terms.tm(end)); } @*/
        end = right;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(ps.skip(at as int) =~= Seq::<Tm>::empty()); } @*/
    Ok(terms.equals(start, end)?)
}

/*@
/// Each of these is an equation whose left side is what it should be, and these are what they give.
proof fn lemma_right_sides(lefts: Seq<Tm>, eqs: Seq<Tm>, rights: Seq<Tm>)
    requires
        lefts.len() == eqs.len(),
        rights.len() == eqs.len(),
        forall|i: int| 0 <= i < eqs.len() ==> lean::is_eq(#[trigger] eqs[i]) && lean::eq_left(eqs[i]) == lefts[i] && lean::eq_right(eqs[i]) == rights[i],
    ensures
        lean::right_sides(lefts, eqs) == Some(rights),
    decreases lefts.len(),
{
    if lefts.len() > 0 {
        let (l, e, r) = (lefts.drop_first(), eqs.drop_first(), rights.drop_first());
        assert forall|i: int| 0 <= i < e.len() implies lean::is_eq(#[trigger] e[i]) && lean::eq_left(e[i]) == l[i] && lean::eq_right(e[i]) == r[i] by {
            assert(e[i] == eqs[i + 1]);
            assert(l[i] == lefts[i + 1]);
            assert(r[i] == rights[i + 1]);
            assert(lean::is_eq(eqs[i + 1]));
        }
        lemma_right_sides(l, e, r);
        assert(lean::is_eq(eqs[0]));
        assert(seq![rights[0]] + r =~= rights);
    }
}
@*/

/// `children` with its last items replaced by the right sides of `premises`, whose left sides they are.
fn with_last_replaced(terms: &Terms, children: &[TermId], premises: &[TermId]) -> Result<Vec<TermId>, Why> /*@ named replaced @*/
/*@
    requires
        terms.well(),
        terms.all_held(premises@),
        terms.all_held(children@),
    ensures
        replaced matches Ok(out) ==> {
            let cs = terms.tms(children@);
            let kept = cs.len() - premises@.len();
            &&& premises@.len() <= children@.len()
            &&& terms.all_held(out@)
            &&& lean::right_sides(cs.skip(kept), terms.tms(premises@)) matches Some(rights)
            &&& terms.tms(out@) == cs.take(kept) + rights
        },
@*/ {
    let Some(kept) = children.len().checked_sub(premises.len()) else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    let ghost cs = terms.tms(children@);
    let ghost es = terms.tms(premises@);
    let ghost mut rights: Seq<Tm> = seq![];
    proof { terms.lemma_trees_tell_ids(); }
    @*/
    let mut replaced: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < kept
    /*@
        invariant
            terms.well(),
            terms.all_held(children@),
            cs == terms.tms(children@),
            kept == children@.len() - premises@.len(),
            0 <= at <= kept,
            replaced@ == children@.take(at as int),
        decreases kept - at,
    @*/
    {
        replaced.push(id_at(children, at));
        at = at.saturating_add(1);
        /*@ proof { assert(replaced@ =~= children@.take(at as int)); } @*/
    }
    let mut step: usize = 0;
    while step < premises.len()
    /*@
        invariant
            terms.well(),
            terms.all_held(children@),
            terms.all_held(premises@),
            cs == terms.tms(children@),
            es == terms.tms(premises@),
            kept == children@.len() - premises@.len(),
            children@.len() <= usize::MAX,
            0 <= step <= premises@.len(),
            replaced@.len() == kept + step,
            forall|i: int| 0 <= i < kept ==> #[trigger] replaced@[i] == children@[i],
            rights.len() == step,
            forall|i: int| 0 <= i < step ==> terms.holds(#[trigger] replaced@[kept + i]) && terms.tm(replaced@[kept + i]) == rights[i],
            forall|i: int| 0 <= i < step ==> lean::is_eq(#[trigger] es[i]) && lean::eq_left(es[i]) == cs[kept + i] && lean::eq_right(es[i]) == rights[i],
            forall|a: TermId, b: TermId| terms.holds(a) && terms.holds(b) && #[trigger] terms.tm(a) == #[trigger] terms.tm(b) ==> a == b,
        decreases premises@.len() - step,
    @*/
    {
        /*@ let ghost n = step as int; proof { assert(terms.holds(premises@[n])); assert(es[n] == terms.tm(premises@[n])); assert(terms.holds(children@[kept + n])); assert(cs[kept + n] == terms.tm(children@[kept + n])); } @*/
        let Some((left, right)) = terms.eq_sides(id_at(premises, step))? else {
            return Err(Why::PremisesDoNotFit);
        };
        let place = kept.saturating_add(step);
        if left != id_at(children, place) {
            return Err(Why::SideConditionFails);
        }
        /*@ let ghost was = replaced@; proof { assert(place as int == kept + n); } @*/
        replaced.push(right);
        /*@
        proof {
            let rights_before = rights;
            rights = rights.push(terms.tm(right));
            assert forall|i: int| 0 <= i < n + 1 implies lean::is_eq(#[trigger] es[i]) && lean::eq_left(es[i]) == cs[kept + i] && lean::eq_right(es[i]) == rights[i] by {
                if i < n {
                    assert(lean::is_eq(es[i]));
                    assert(rights[i] == rights_before[i]);
                } else {
                    assert(es[n] == tm_eq(terms.tm(left), terms.tm(right)));
                    assert(lean::eq_left(es[n]) == terms.tm(left));
                    assert(lean::eq_right(es[n]) == terms.tm(right));
                    assert(rights[n] == terms.tm(right));
                    assert(left == children@[kept + n]);
                }
            }
            assert forall|i: int| 0 <= i < n + 1 implies terms.holds(#[trigger] replaced@[kept + i]) && terms.tm(replaced@[kept + i]) == rights[i] by {
                if i < n {
                    assert(replaced@[kept + i] == was[kept + i]);
                }
            }
            assert forall|i: int| 0 <= i < kept implies #[trigger] replaced@[i] == children@[i] by {
                assert(replaced@[i] == was[i]);
            }
        }
        @*/
        step = step.saturating_add(1);
    }
    /*@
    proof {
        let k = kept as int;
        assert forall|i: int| 0 <= i < es.len() implies lean::is_eq(#[trigger] es[i]) && lean::eq_left(es[i]) == cs.skip(k)[i] && lean::eq_right(es[i]) == rights[i] by {
            assert(lean::is_eq(es[i]));
            assert(cs.skip(k)[i] == cs[k + i]);
        }
        lemma_right_sides(cs.skip(k), es, rights);
        assert(terms.tms(replaced@) =~= cs.take(k) + rights) by {
            assert forall|i: int| 0 <= i < replaced@.len() implies #[trigger] terms.tm(replaced@[i]) == (cs.take(k) + rights)[i] by {
                if i < k {
                    assert(replaced@[i] == children@[i]);
                    assert(cs[i] == terms.tm(children@[i]));
                } else {
                    assert(terms.tm(replaced@[k + (i - k)]) == rights[i - k]);
                }
            }
        }
        assert forall|i: int| 0 <= i < replaced@.len() implies terms.holds(#[trigger] replaced@[i]) by {
            if i < k {
                assert(replaced@[i] == children@[i]);
                assert(terms.holds(children@[i]));
            } else {
                assert(terms.holds(replaced@[k + (i - k)]));
            }
        }
    }
    @*/
    Ok(replaced)
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// These are all variables.
spec fn all_vars_are_vars(terms: Terms, vars: Seq<TermId>) -> bool {
    forall|i: int| 0 <= i < vars.len() ==> #[trigger] terms.tm(vars[i]) is Var
}

/// The variables these ids are.
spec fn lean_vars(terms: Terms, vars: Seq<TermId>) -> Seq<V> {
    temper_step::terms::vars_of(terms.tms(vars))
}

proof fn lemma_pairs_from_empty(xs: Seq<Tm>)
    ensures
        Seq::<Tm>::empty() + lean::differing_pairs(xs.skip(0)) == lean::differing_pairs(xs),
{
    assert(xs.skip(0) =~= xs);
    assert(Seq::<Tm>::empty() + lean::differing_pairs(xs) =~= lean::differing_pairs(xs));
}
@*/

fn cong(terms: &mut Terms, premises: &[TermId], args: &[Arg], context: &Context<'_>) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
        old(terms).all_held(context.open_assumptions@),
    ensures
        gives(*old(terms), *final(terms), made, lean::cong_step(
            old(terms).tms(context.open_assumptions@), old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    let ghost ps = before.tms(premises@);
    let ghost opens = before.tms(context.open_assumptions@);
    proof {
        assert(args@[0] == Arg::Term(*term));
        assert(arg_trees(before, args@)[0] == before.tm(*term));
        assert(before.holds(*term));
    }
    @*/
    let replaced = match terms.node(*term)? {
        // An n-ary list has `nary_cong`, and `distinct` compares all its items with each other.
        Node::Op {
            op: Op::And | Op::Or | Op::Add | Op::Mul | Op::Distinct,
            ..
        } => return Err(Why::ArgumentsDoNotFit),
        Node::Op { op, args: children } => {
            let op = *op;
            let changed = with_last_replaced(terms, children.as_slice(), premises)?;
            terms.op(op, changed)?
        }
        Node::Call { symbol, args: children } => {
            let symbol = *symbol;
            let changed = with_last_replaced(terms, children.as_slice(), premises)?;
            terms.call(symbol, changed)?
        }
        Node::Is { constructor, of } => {
            let constructor = *constructor;
            let parts = [*of];
            /*@
            proof {
                assert(before.tms(parts@) =~= seq![before.tm(*of)]);
                assert(before.all_held(parts@));
            }
            @*/
            let changed = with_last_replaced(terms, &parts, premises)?;
            let [of] = changed.as_slice() else {
                return Err(Why::PremisesDoNotFit);
            };
            /*@ proof { assert(before.tms(changed@) =~= seq![before.tm(*of)]); } @*/
            terms.is_built_by(constructor, *of)?
        }
        Node::Quantified { quantifier, vars, body } => {
            let quantifier = *quantifier;
            let vars = Terms::list_of(vars.as_slice());
            let parts = [*body];
            /*@
            proof {
                assert(before.tms(parts@) =~= seq![before.tm(*body)]);
                assert(before.all_held(parts@));
                assert forall|i: int| 0 <= i < vars@.len() implies #[trigger] before.tm(vars@[i]) is Var by {
                    assert(before.tms(vars@)[i] == before.tm(vars@[i]));
                }
            }
            @*/
            // An equality under a binder must hold for every value of its variables, and one that
            // rests on an assumption about a variable holds only for the values that assumption allows.
            let mut at_var: usize = 0;
            while at_var < vars.len()
            /*@
                invariant
                    terms.well(),
                    *terms == before,
                    before == *old(terms),
                    before.all_held(vars@),
                    before.all_held(context.open_assumptions@),
                    opens == before.tms(context.open_assumptions@),
                    all_vars_are_vars(before, vars@),
                    0 <= at_var <= vars@.len(),
                    forall|i: int, j: int| 0 <= i < at_var && 0 <= j < opens.len()
                        ==> !has_free(before.tm(#[trigger] vars@[i])->Var_0, #[trigger] opens[j]),
                decreases vars@.len() - at_var,
            @*/
            {
                let mut at_open: usize = 0;
                while at_open < context.open_assumptions.len()
                /*@
                    invariant
                        terms.well(),
                        *terms == before,
                        before == *old(terms),
                        before.all_held(vars@),
                        before.all_held(context.open_assumptions@),
                        opens == before.tms(context.open_assumptions@),
                        all_vars_are_vars(before, vars@),
                        0 <= at_var < vars@.len(),
                        0 <= at_open <= context.open_assumptions@.len(),
                        forall|i: int, j: int| 0 <= i < at_var && 0 <= j < opens.len()
                            ==> !has_free(before.tm(#[trigger] vars@[i])->Var_0, #[trigger] opens[j]),
                        forall|j: int| 0 <= j < at_open ==> !has_free(before.tm(vars@[at_var as int])->Var_0, #[trigger] opens[j]),
                    decreases context.open_assumptions@.len() - at_open,
                @*/
                {
                    /*@ proof { assert(before.holds(vars@[at_var as int])); assert(before.tm(vars@[at_var as int]) is Var); assert(opens[at_open as int] == before.tm(context.open_assumptions@[at_open as int])); } @*/
                    if terms.is_free_in(id_at(vars.as_slice(), at_var), id_at(context.open_assumptions, at_open))? {
                        return Err(Why::SideConditionFails);
                    }
                    at_open = at_open.saturating_add(1);
                }
                at_var = at_var.saturating_add(1);
            }
            let changed = with_last_replaced(terms, &parts, premises)?;
            let [body] = changed.as_slice() else {
                return Err(Why::PremisesDoNotFit);
            };
            /*@
            proof {
                let vs = lean_vars(before, vars@);
                let cs = before.tms(parts@);
                let k = cs.len() - ps.len();
                assert(ps.len() <= 1);
                if ps.len() == 0 {
                    assert(cs.take(k) =~= cs);
                } else {
                    assert(cs.skip(0) =~= cs);
                    assert(cs.take(0) =~= Seq::<Tm>::empty());
                    let rights = lean::right_sides(cs, ps)->0;
                    assert(ps.drop_first() =~= Seq::<Tm>::empty());
                    assert(cs.drop_first() =~= Seq::<Tm>::empty());
                    assert(cs[0] == before.tm(parts@[0]));
                    assert(rights =~= seq![lean::eq_right(ps[0])]);
                }
                assert forall|i: int, j: int| 0 <= i < vs.len() && 0 <= j < opens.len()
                    implies !has_free(#[trigger] vs[i], #[trigger] opens[j]) by {
                    assert(vs[i] == before.tm(vars@[i])->Var_0);
                }
                assert(before.tms(changed@)[0] == before.tm(*body));
            }
            @*/
            terms.quantified(quantifier, vars, *body)?
        }
        Node::Bool(_) | Node::Int(_) | Node::Var { .. } | Node::Purified { .. } | Node::Witness { .. } => {
            return Err(Why::ArgumentsDoNotFit);
        }
    };
    /*@
    proof {
        assert(arg_trees(before, args@)[0] == before.tm(*term));
    }
    @*/
    Ok(terms.equals(*term, replaced)?)
}

fn nary_cong(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::nary_cong(old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    let ghost ps = before.tms(premises@);
    proof {
        assert(args@[0] == Arg::Term(*term));
        assert(arg_trees(before, args@)[0] == before.tm(*term));
        assert(before.holds(*term));
    }
    @*/
    let Node::Op {
        op: op @ (Op::And | Op::Or | Op::Add | Op::Mul),
        args: children,
    } = terms.node(*term)?
    else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let op = *op;
    if premises.len() != children.len() {
        return Err(Why::PremisesDoNotFit);
    }
    let changed = with_last_replaced(terms, children.as_slice(), premises)?;
    /*@
    proof {
        let cs = before.tms(children@);
        assert(cs.skip(0) =~= cs);
        assert(cs.take(0) =~= Seq::<Tm>::empty());
        let rights = lean::right_sides(cs, ps)->0;
        assert(before.tms(changed@) =~= Seq::<Tm>::empty() + rights);
    }
    @*/
    let replaced = terms.op(op, changed)?;
    Ok(terms.equals(*term, replaced)?)
}

fn process_scope(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::process_scope(old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let ([implication], [Arg::Term(concluded)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    let ghost before = *terms;
    let ghost c = before.tm(*concluded);
    let ghost whole = before.tm(*implication);
    proof {
        assert(args@[0] == Arg::Term(*concluded));
        assert(arg_trees(before, args@)[0] == c);
        assert(before.holds(*concluded));
        assert(before.holds(premises@[0]));
        assert(before.tms(premises@)[0] == whole);
        before.lemma_trees_tell_ids();
        before.lemma_truths();
    }
    @*/
    let mut antecedents: Vec<TermId> = Vec::new();
    let mut at = *implication;
    while at != *concluded
    /*@
        invariant
            terms.well(),
            *terms == before,
            before == *old(terms),
            before.holds(at),
            before.holds(*concluded),
            c == before.tm(*concluded),
            before.all_held(antecedents@),
            match lean::antecedents(c, before.tm(at)) {
                Some(rest) => lean::antecedents(c, whole) == Some(before.tms(antecedents@) + rest),
                None => lean::antecedents(c, whole) is None,
            },
            forall|a: TermId, b: TermId| before.holds(a) && before.holds(b) && #[trigger] before.tm(a) == #[trigger] before.tm(b) ==> a == b,
        decreases at.at(),
    @*/
    {
        let Some(parts) = terms.op_args(at, Op::Implies)? else {
            return Err(Why::SideConditionFails);
        };
        let [antecedent, consequent] = parts else {
            return Err(Why::SideConditionFails);
        };
        /*@
        let ghost was = antecedents@;
        proof {
            assert(parts@[0] == *antecedent);
            assert(parts@[1] == *consequent);
            assert(before.tms(parts@)[0] == before.tm(*antecedent));
            assert(before.tms(parts@)[1] == before.tm(*consequent));
            assert(parts@[1].at() < at.at());
            assert(before.tm(at) != c);
        }
        @*/
        antecedents.push(*antecedent);
        /*@
        proof {
            assert(before.tms(antecedents@) =~= before.tms(was).push(before.tm(*antecedent)));
            assert forall|i: int| 0 <= i < antecedents@.len() implies before.holds(#[trigger] antecedents@[i]) by {
                if i < was.len() {
                    assert(antecedents@[i] == was[i]);
                }
            }
            if lean::antecedents(c, before.tm(*consequent)) is Some {
                let rest = lean::antecedents(c, before.tm(*consequent))->0;
                assert(before.tms(was) + (seq![before.tm(*antecedent)] + rest) =~= before.tms(antecedents@) + rest);
            }
        }
        @*/
        at = *consequent;
    }
    /*@
    proof {
        assert(before.tms(antecedents@) + Seq::<Tm>::empty() =~= before.tms(antecedents@));
    }
    @*/
    // One antecedent stands for itself; several are an `and`.
    if antecedents.is_empty() {
        return Err(Why::SideConditionFails);
    }
    let antecedent = if antecedents.len() == 1 {
        id_at(antecedents.as_slice(), 0)
    } else {
        terms.op(Op::And, antecedents)?
    };
    if *concluded == FALSE {
        return Ok(terms.not(antecedent)?);
    }
    let parts = Terms::list_of(&[antecedent, *concluded]);
    /*@
    proof {
        assert(terms.tms(parts@) =~= seq![terms.tm(antecedent), terms.tm(*concluded)]);
        assert(parts@[0] == antecedent);
        assert(parts@[1] == *concluded);
    }
    @*/
    Ok(terms.op(Op::Implies, parts)?)
}

/// A list of one is its item, and a longer list is an `and`.
fn and_of(terms: &mut Terms, items: Vec<TermId>) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(items@),
    ensures
        gives(*old(terms), *final(terms), made, Some(lean::and_of(old(terms).tms(items@)))),
@*/ {
    /*@ proof { old(terms).lemma_truths(); } @*/
    if items.is_empty() {
        Ok(TRUE)
    } else if items.len() == 1 {
        Ok(id_at(items.as_slice(), 0))
    } else {
        Ok(terms.op(Op::And, items)?)
    }
}

fn distinct_elim(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::distinct_elim(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some(found) = terms.op_args(left, Op::Distinct)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let items = Terms::list_of(found);
    /*@
    let ghost xs = before.tms(items@);
    let ghost mut said: Seq<Tm> = seq![];
    proof {
        before.lemma_trees_tell_ids();
        lemma_pairs_from_empty(xs);
    }
    @*/
    let mut pairs: Vec<TermId> = Vec::new();
    let mut index: usize = 0;
    while index < items.len()
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.well(),
            before.keeps(&*terms),
            before.all_held(items@),
            xs == before.tms(items@),
            0 <= index <= items@.len(),
            terms.all_held(pairs@),
            terms.tms(pairs@) == said,
            said + lean::differing_pairs(xs.skip(index as int)) == lean::differing_pairs(xs),
        decreases items@.len() - index,
    @*/
    {
        /*@
        let ghost n = index as int;
        let ghost rest = xs.skip(n);
        let ghost tail = rest.drop_first();
        let ghost row = lean::differing_from(xs[n], tail);
        let ghost pairs_before = pairs@;
        let ghost said_before = said;
        proof {
            assert(rest[0] == xs[n]);
            assert(tail =~= xs.skip(n + 1));
            assert(lean::differing_pairs(rest) == row + lean::differing_pairs(tail));
            assert(said + (row + lean::differing_pairs(tail)) =~= (said + row) + lean::differing_pairs(tail));
            assert(xs[n] == before.tm(items@[n]));
            assert(before.holds(items@[n]));
        }
        @*/
        let mut other: usize = index.saturating_add(1);
        while other < items.len()
        /*@
            invariant
                terms.well(),
                before == *old(terms),
                before.well(),
                before.keeps(&*terms),
                before.all_held(items@),
                xs == before.tms(items@),
                0 <= n < items@.len(),
                index == n,
                tail == xs.skip(n + 1),
                row == lean::differing_from(xs[n], tail),
                n + 1 <= other <= items@.len(),
                terms.all_held(pairs@),
                terms.tms(pairs@) == said_before + row.take(other - (n + 1)),
                said_before == said,
                terms.all_held(pairs_before),
            decreases items@.len() - other,
        @*/
        {
            /*@
            let ghost k = other - (n + 1);
            let ghost was = pairs@;
            let ghost mid = *terms;
            proof {
                assert(before.holds(items@[other as int]));
                assert(xs[other as int] == before.tm(items@[other as int]));
                assert(tail[k] == xs[other as int]);
                assert(row[k] == tm_not(tm_eq(xs[n], xs[other as int])));
            }
            @*/
            let equal = terms.equals(id_at(items.as_slice(), index), id_at(items.as_slice(), other))?;
            let negated = terms.not(equal)?;
            pairs.push(negated);
            other = other.saturating_add(1);
            /*@
            proof {
                let now = terms.tms(pairs@);
                assert(mid.all_held(was));
                assert(terms.tms(was) =~= mid.tms(was)) by {
                    assert forall|i: int| 0 <= i < was.len() implies terms.tm(was[i]) == mid.tm(was[i]) by {
                        assert(mid.holds(was[i]));
                    }
                }
                assert(now =~= terms.tms(was).push(terms.tm(negated)));
                assert(row.take(k + 1) =~= row.take(k).push(row[k]));
                assert(now == said_before + row.take(k + 1));
                assert forall|i: int| 0 <= i < pairs@.len() implies terms.holds(#[trigger] pairs@[i]) by {
                    if i < was.len() {
                        assert(pairs@[i] == was[i]);
                        assert(mid.holds(was[i]));
                    }
                }
            }
            @*/
        }
        /*@
        proof {
            assert(row.take(tail.len() as int) =~= row);
            said = said_before + row;
        }
        @*/
        index = index.saturating_add(1);
    }
    /*@
    proof {
        assert(xs.skip(xs.len() as int) =~= Seq::<Tm>::empty());
        assert(lean::differing_pairs(Seq::<Tm>::empty()) == Seq::<Tm>::empty());
        assert(said + Seq::<Tm>::empty() =~= said);
    }
    @*/
    if and_of(terms, pairs)? != right {
        return Err(Why::SideConditionFails);
    }
    /*@
    proof {
        terms.lemma_trees_tell_ids();
    }
    @*/
    Ok(*equality)
}

fn distinct_values(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::distinct_values(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(left), Arg::Term(right)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*left));
        assert(args@[1] == Arg::Term(*right));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*left));
        assert(arg_trees(*terms, args@)[1] == terms.tm(*right));
        assert(terms.holds(*left));
        assert(terms.holds(*right));
    }
    @*/
    if !are_distinct_values(terms, *left, *right, terms.depth())? {
        return Err(Why::SideConditionFails);
    }
    let equal = terms.equals(*left, *right)?;
    Ok(terms.not(equal)?)
}

/*@ } @*/

/*@ verus! { @*/

/// A term's items under an associative, idempotent operator with an identity, as a list: repeats mean nothing here.
fn flattened(terms: &Terms, term: TermId, op: Op, identity: TermId, depth: DepthLeft) -> Result<Vec<TermId>, Why> /*@ named found @*/
/*@
    requires
        terms.well(),
        terms.holds(term),
        terms.holds(identity),
        terms.tm(identity) is Bool,
    ensures
        found matches Ok(items) ==> {
            &&& terms.all_held(items@)
            &&& forall|t: Tm| #[trigger] lean::flatten(op, terms.tm(identity)->Bool_0, terms.tm(term)).contains(t)
                <==> terms.tms(items@).contains(t)
        },
    decreases
        depth.levels(),
@*/ {
    /*@ let ghost side = terms.tm(identity)->Bool_0; proof { terms.lemma_trees_tell_ids(); assert(terms.tm(identity) == Tm::Bool(side)); } @*/
    if term == identity {
        return Ok(Vec::new());
    }
    let Some(items) = terms.op_args(term, op)? else {
        let one = Terms::list_of(&[term]);
        /*@
        proof {
            assert(terms.tms(one@) =~= seq![terms.tm(term)]);
            assert(one@[0] == term);
            assert forall|t: Tm| #[trigger] lean::flatten(op, side, terms.tm(term)).contains(t) <==> terms.tms(one@).contains(t) by {
                if terms.tms(one@).contains(t) {
                    let k = choose|k: int| 0 <= k < terms.tms(one@).len() && terms.tms(one@)[k] == t;
                    assert(k == 0);
                }
                if t == terms.tm(term) {
                    assert(terms.tms(one@)[0] == t);
                }
            }
        }
        @*/
        return Ok(one);
    };
    let below = depth.deeper()?;
    /*@ let ghost ts = terms.tms(items@); @*/
    let mut found: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            terms.well(),
            terms.holds(identity),
            terms.tm(identity) == Tm::Bool(side),
            terms.all_held(items@),
            ts == terms.tms(items@),
            below.levels() < depth.levels(),
            0 <= at <= items@.len(),
            terms.all_held(found@),
            forall|t: Tm| #[trigger] lean::flatten_list(op, side, ts.take(at as int)).contains(t) <==> terms.tms(found@).contains(t),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost n = at as int; let ghost was = found@; proof { assert(terms.holds(items@[n])); assert(ts[n] == terms.tm(items@[n])); } @*/
        let mut more = flattened(terms, id_at(items, at), op, identity, below.child())?;
        /*@ let ghost added = more@; @*/
        found.append(&mut more);
        at = at.saturating_add(1);
        /*@
        proof {
            lemma_flatten_take(op, side, ts, n);
            assert(found@ =~= was + added);
            assert(terms.tms(found@) =~= terms.tms(was) + terms.tms(added));
            assert forall|i: int| 0 <= i < found@.len() implies terms.holds(#[trigger] found@[i]) by {
                if i < was.len() {
                    assert(found@[i] == was[i]);
                } else {
                    assert(found@[i] == added[i - was.len()]);
                }
            }
            assert(at as int == n + 1);
            assert(terms.tm(identity)->Bool_0 == side);
            assert(ts[n] == terms.tm(items@[n]));
            let flat_was = lean::flatten_list(op, side, ts.take(n));
            let flat_item = lean::flatten(op, side, ts[n]);
            assert(lean::flatten_list(op, side, ts.take(at as int)) == flat_was.union(flat_item));
            assert forall|t: Tm| #[trigger] lean::flatten_list(op, side, ts.take(at as int)).contains(t) <==> terms.tms(found@).contains(t) by {
                lemma_append_contains(terms.tms(was), terms.tms(added), t);
                assert(flat_was.contains(t) == terms.tms(was).contains(t));
                assert(flat_item.contains(t) == terms.tms(added).contains(t));
            }
        }
        @*/
    }
    /*@
    proof {
        assert(ts.take(ts.len() as int) =~= ts);
        assert(terms.tm(term) == Tm::App(Head::Op(op), ts));
        assert(terms.tm(term) != Tm::Bool(side));
        assert(lean::flatten(op, side, terms.tm(term)) == lean::flatten_list(op, side, ts));
    }
    @*/
    Ok(found)
}

/*@
/// A list's flattening one item further.
proof fn lemma_flatten_take(op: Op, side: bool, ts: Seq<Tm>, n: int)
    requires
        0 <= n < ts.len(),
    ensures
        lean::flatten_list(op, side, ts.take(n + 1))
            == lean::flatten_list(op, side, ts.take(n)).union(lean::flatten(op, side, ts[n])),
    decreases n,
{
    let longer = ts.take(n + 1);
    if n == 0 {
        assert(longer =~= seq![ts[0]]);
        assert(longer.drop_first() =~= Seq::<Tm>::empty());
        assert(ts.take(0) =~= Seq::<Tm>::empty());
        assert(lean::flatten_list(op, side, Seq::<Tm>::empty()) == Set::<Tm>::empty());
        assert(lean::flatten_list(op, side, longer) =~= Set::<Tm>::empty().union(lean::flatten(op, side, ts[0])));
    } else {
        let rest = ts.drop_first();
        lemma_flatten_take(op, side, rest, n - 1);
        assert(longer.drop_first() =~= rest.take(n));
        assert(ts.take(n).drop_first() =~= rest.take(n - 1));
        assert(longer[0] == ts[0]);
        assert(ts.take(n)[0] == ts[0]);
        assert(rest[n - 1] == ts[n]);
        assert(lean::flatten_list(op, side, longer) =~= lean::flatten_list(op, side, ts.take(n)).union(lean::flatten(op, side, ts[n])));
    }
}
@*/

/// Every one of these is among those.
fn all_among(items: &[TermId], among: &[TermId]) -> bool /*@ named all @*/
/*@
    ensures
        all ==> forall|i: int| 0 <= i < items@.len() ==> among@.contains(#[trigger] items@[i]),
@*/ {
    /*@ proof { temper_step::terms::term_ids_are_ordered(); } @*/
    let held = set_of(among);
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            0 <= at <= items@.len(),
            forall|id: TermId| #[trigger] held@.contains(id) <==> among@.contains(id),
            forall|i: int| 0 <= i < at ==> among@.contains(#[trigger] items@[i]),
        decreases items@.len() - at,
    @*/
    {
        if !held.contains(&id_at(items, at)) {
            return false;
        }
        at = at.saturating_add(1);
    }
    true
}

/// Whether two terms, flattened through this operator and dropping its identity, hold the same items.
fn same_items(terms: &Terms, left: TermId, right: TermId, op: Op, identity: TermId) -> Result<bool, Why> /*@ named same @*/
/*@
    requires
        terms.well(),
        terms.holds(left),
        terms.holds(right),
        terms.holds(identity),
        terms.tm(identity) is Bool,
    ensures
        same matches Ok(true) ==> lean::flatten(op, terms.tm(identity)->Bool_0, terms.tm(left))
            == lean::flatten(op, terms.tm(identity)->Bool_0, terms.tm(right)),
@*/ {
    let one = flattened(terms, left, op, identity, terms.depth())?;
    let other = flattened(terms, right, op, identity, terms.depth())?;
    if !all_among(one.as_slice(), other.as_slice()) || !all_among(other.as_slice(), one.as_slice()) {
        return Ok(false);
    }
    /*@
    proof {
        let side = terms.tm(identity)->Bool_0;
        let (fl, fr) = (lean::flatten(op, side, terms.tm(left)), lean::flatten(op, side, terms.tm(right)));
        assert(forall|t: Tm| #[trigger] fl.contains(t) <==> terms.tms(one@).contains(t));
        assert(forall|t: Tm| #[trigger] fr.contains(t) <==> terms.tms(other@).contains(t));
        assert(fl =~= fr) by {
            assert forall|t: Tm| fl.contains(t) <==> fr.contains(t) by {
                if fl.contains(t) {
                    assert(terms.tms(one@).contains(t));
                    let k = choose|k: int| 0 <= k < terms.tms(one@).len() && terms.tms(one@)[k] == t;
                    assert(other@.contains(one@[k]));
                    let p = choose|p: int| 0 <= p < other@.len() && other@[p] == one@[k];
                    assert(terms.tms(other@)[p] == t);
                }
                if fr.contains(t) {
                    assert(terms.tms(other@).contains(t));
                    let k = choose|k: int| 0 <= k < terms.tms(other@).len() && terms.tms(other@)[k] == t;
                    assert(one@.contains(other@[k]));
                    let p = choose|p: int| 0 <= p < one@.len() && one@[p] == other@[k];
                    assert(terms.tms(one@)[p] == t);
                }
            }
        }
    }
    @*/
    Ok(true)
}

fn aci_norm(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::aci_norm(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
        before.lemma_truths();
        before.lemma_held_sorted(*equality);
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        temper_step::terms::lemma_eq_sorted(before.sig(), before.tm(left), before.tm(right));
        if before.tm(left) is App && before.tm(left)->App_0 == Head::Op(Op::And) {
            before.lemma_held_sorted(left);
        }
    }
    @*/
    let is_and = terms.op_args(left, Op::And)?.is_some() || terms.op_args(right, Op::And)?.is_some();
    let is_or = terms.op_args(left, Op::Or)?.is_some() || terms.op_args(right, Op::Or)?.is_some();
    if !is_and && !is_or {
        return Err(Why::ArgumentsDoNotFit);
    }
    // One side may be an item of the other's list: `(or (and a b) false)` is `(and a b)` under the `or` alone.
    let under_and = is_and && same_items(terms, left, right, Op::And, TRUE)?;
    let under_or = is_or && same_items(terms, left, right, Op::Or, FALSE)?;
    if !under_and && !under_or {
        return Err(Why::SideConditionFails);
    }
    /*@
    proof {
        let (l, r) = (before.tm(left), before.tm(right));
        temper_step::terms::lemma_parts_sorted(before.sig(), Head::Op(Op::Eq), seq![l, r]);
        lemma_formula_side(before, left, right);
    }
    @*/
    Ok(*equality)
}

/// `absorb`: `false` under an `and`, or `true` under an `or`, through its own nesting, is the whole of it.
fn absorb(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::absorb(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
        before.lemma_truths();
    }
    @*/
    let Some((list, zero)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (op, identity) = if zero == FALSE {
        (Op::And, TRUE)
    } else if zero == TRUE {
        (Op::Or, FALSE)
    } else {
        return Err(Why::SideConditionFails);
    };
    if terms.op_args(list, op)?.is_none() {
        return Err(Why::SideConditionFails);
    }
    let items = flattened(terms, list, op, identity, terms.depth())?;
    if !all_among(&[zero], items.as_slice()) {
        return Err(Why::SideConditionFails);
    }
    /*@
    proof {
        let side = if op == Op::And { true } else { false };
        assert(before.tm(identity) == Tm::Bool(side));
        assert(before.tm(identity)->Bool_0 == side);
        assert(forall|t: Tm| #[trigger] lean::flatten(op, side, before.tm(list)).contains(t) <==> before.tms(items@).contains(t));
        let one: Seq<TermId> = seq![zero];
        assert(items@.contains(zero));
        let k = choose|k: int| 0 <= k < items@.len() && items@[k] == zero;
        assert(before.tms(items@)[k] == before.tm(zero));
        assert(before.tms(items@).contains(before.tm(zero)));
        assert(lean::flatten(op, side, before.tm(list)).contains(before.tm(zero)));
    }
    @*/
    Ok(*equality)
}

/*@
/// An equation one of whose sides is an `and` or an `or` is between formulas.
proof fn lemma_formula_side(terms: Terms, left: TermId, right: TermId)
    requires
        terms.well(),
        terms.holds(left),
        terms.holds(right),
        sort_of(terms.sig(), terms.tm(left)) == sort_of(terms.sig(), terms.tm(right)),
        lean::is_op(terms.tm(left), Op::And) || lean::is_op(terms.tm(right), Op::And)
            || lean::is_op(terms.tm(left), Op::Or) || lean::is_op(terms.tm(right), Op::Or),
    ensures
        sort_of(terms.sig(), terms.tm(left)) == Some(temper_step::terms::BOOL),
{
    let sig = terms.sig();
    terms.lemma_held_sorted(left);
    terms.lemma_held_sorted(right);
    if lean::is_op(terms.tm(left), Op::And) || lean::is_op(terms.tm(left), Op::Or) {
        temper_step::terms::lemma_parts_sorted(sig, terms.tm(left)->App_0, terms.tm(left)->App_1);
    } else {
        temper_step::terms::lemma_parts_sorted(sig, terms.tm(right)->App_0, terms.tm(right)->App_1);
    }
}
@*/

// ---- quantifiers ----

/// `forall`'s variables and body, if `term` is one.
fn forall_parts(terms: &Terms, term: TermId) -> Result<Option<(Vec<TermId>, TermId)>, Why> /*@ named found @*/
/*@
    requires
        terms.well(),
        terms.holds(term),
    ensures
        found matches Ok(Some((vars, body))) ==> {
            &&& terms.all_held(vars@)
            &&& terms.holds(body)
            &&& all_vars(terms.tms(vars@))
            &&& terms.tm(term) == Tm::Quant(Quantifier::Forall, vars_of(terms.tms(vars@)), Box::new(terms.tm(body)))
        },
        found matches Ok(None) ==> !lean::is_forall(terms.tm(term)),
@*/ {
    if let Node::Quantified {
        quantifier: Quantifier::Forall,
        vars,
        body,
    } = terms.node(term)?
    {
        return Ok(Some((Terms::list_of(vars.as_slice()), *body)));
    }
    Ok(None)
}

/*@
/// What a forall's variables are, as the sort check holds them.
proof fn lemma_forall_vars(terms: Terms, term: TermId, vars: Seq<TermId>, body: TermId)
    requires
        terms.well(),
        terms.holds(term),
        terms.tm(term) == Tm::Quant(Quantifier::Forall, vars_of(terms.tms(vars)), Box::new(terms.tm(body))),
    ensures
        distinct_vars(vars_of(terms.tms(vars))),
{
    terms.lemma_held_sorted(term);
    temper_step::terms::lemma_quant_sorted(terms.sig(), Quantifier::Forall, vars_of(terms.tms(vars)), terms.tm(body));
}

/// Distinct trees come from distinct ids.
proof fn lemma_distinct_ids(terms: Terms, vars: Seq<TermId>)
    requires
        all_vars(terms.tms(vars)),
        distinct_vars(vars_of(terms.tms(vars))),
    ensures
        forall|i: int, j: int| 0 <= i < j < vars.len() ==> #[trigger] vars[i] != #[trigger] vars[j],
{
    let vs = vars_of(terms.tms(vars));
    assert forall|i: int, j: int| 0 <= i < j < vars.len() implies #[trigger] vars[i] != #[trigger] vars[j] by {
        assert(vs[i] != vs[j]);
        assert(vs[i] == terms.tms(vars)[i]->Var_0);
        assert(vs[j] == terms.tms(vars)[j]->Var_0);
        assert(terms.tms(vars)[i] == terms.tm(vars[i]));
        assert(terms.tms(vars)[j] == terms.tm(vars[j]));
    }
}
@*/

/// The map that gives each of these variables its value.
fn zip_map(vars: &[TermId], values: &[TermId]) -> BTreeMap<TermId, TermId> /*@ named map @*/
/*@
    requires
        vars@.len() == values@.len(),
        forall|i: int, j: int| 0 <= i < j < vars@.len() ==> #[trigger] vars@[i] != #[trigger] vars@[j],
    ensures
        forall|i: int| 0 <= i < vars@.len() ==> #[trigger] map@.contains_key(vars@[i]) && map@[vars@[i]] == values@[i],
        forall|k: TermId| #[trigger] map@.contains_key(k) ==> vars@.contains(k),
@*/ {
    /*@ proof { temper_step::terms::term_ids_are_ordered(); } @*/
    let mut map = BTreeMap::new();
    let mut at: usize = 0;
    while at < vars.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            vars@.len() == values@.len(),
            forall|i: int, j: int| 0 <= i < j < vars@.len() ==> #[trigger] vars@[i] != #[trigger] vars@[j],
            0 <= at <= vars@.len(),
            forall|i: int| 0 <= i < at ==> #[trigger] map@.contains_key(vars@[i]) && map@[vars@[i]] == values@[i],
            forall|k: TermId| #[trigger] map@.contains_key(k) ==> exists|i: int| 0 <= i < at && #[trigger] vars@[i] == k,
        decreases vars@.len() - at,
    @*/
    {
        /*@ let ghost n = at as int; let ghost was = map@; @*/
        map.insert(id_at(vars, at), id_at(values, at));
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|i: int| 0 <= i < at implies #[trigger] map@.contains_key(vars@[i]) && map@[vars@[i]] == values@[i] by {
                if i < n {
                    assert(vars@[i] != vars@[n]);
                    assert(was.contains_key(vars@[i]));
                }
            }
            assert forall|k: TermId| #[trigger] map@.contains_key(k) implies exists|i: int| 0 <= i < at && #[trigger] vars@[i] == k by {
                if k == vars@[n] {
                    assert(vars@[n] == k);
                } else {
                    assert(was.contains_key(k));
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert forall|k: TermId| #[trigger] map@.contains_key(k) implies vars@.contains(k) by {
            let i = choose|i: int| 0 <= i < at && #[trigger] vars@[i] == k;
            assert(vars@[i] == k);
        }
    }
    @*/
    map
}

fn instantiate(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made,
            lean::instantiate(old(terms).sig(), old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let ([quantified], [Arg::List(values)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(before.holds(premises@[0]));
        assert(before.tms(premises@)[0] == before.tm(*quantified));
        assert(args@[0] == Arg::List(*values));
        assert(before.all_held(values@));
        assert(arg_trees(before, args@)[0] == tm_list(before.tms(values@)));
    }
    @*/
    let Some((vars, body)) = forall_parts(terms, *quantified)? else {
        return Err(Why::PremisesDoNotFit);
    };
    if vars.len() != values.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    /*@
    let ghost vs = vars_of(before.tms(vars@));
    let ghost ts = before.tms(values@);
    proof {
        before.lemma_held_sorted(*quantified);
        assert(before.tm(*quantified)->Quant_1 == vs);
        assert(distinct_vars(vs));
    }
    @*/
    let mut at: usize = 0;
    while at < vars.len()
    /*@
        invariant
            terms.well(),
            *terms == before,
            before == *old(terms),
            before.all_held(vars@),
            before.all_held(values@),
            all_vars(before.tms(vars@)),
            vars@.len() == values@.len(),
            vs == vars_of(before.tms(vars@)),
            ts == before.tms(values@),
            0 <= at <= vars@.len(),
            forall|k: int| 0 <= k < at ==> sort_of(before.sig(), #[trigger] ts[k]) == Some(vs[k].sort),
        decreases vars@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        proof {
            assert(before.holds(vars@[n]));
            assert(before.holds(values@[n]));
            assert(before.tms(vars@)[n] == before.tm(vars@[n]));
            assert(before.tm(vars@[n]) is Var);
            assert(vs[n] == before.tm(vars@[n])->Var_0);
            assert(ts[n] == before.tm(values@[n]));
        }
        @*/
        if terms.sort_of(id_at(vars.as_slice(), at))? != terms.sort_of(id_at(values, at))? {
            return Err(Why::ArgumentsDoNotFit);
        }
        at = at.saturating_add(1);
    }
    /*@
    proof {
        lemma_forall_vars(before, *quantified, vars@, body);
        lemma_distinct_ids(before, vars@);
    }
    @*/
    let map = zip_map(vars.as_slice(), values.as_slice());
    /*@
    let ghost sigma = temper_step::terms::zip_subst(vs, ts);
    proof {
        before.lemma_zip_says(vars@, values@, map@);
    }
    @*/
    let depth = terms.depth();
    Ok(terms.substitute(body, &map, /*@ Ghost(sigma), @*/ depth)?)
}

fn skolemize(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::skolemize(old(terms).tms(premises@))),
@*/ {
    let [premise] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(before.holds(premises@[0]));
        assert(before.tms(premises@)[0] == before.tm(*premise));
    }
    @*/
    let Some(quantified) = terms.negated(*premise)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let Some((vars, body)) = forall_parts(terms, quantified)? else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    let ghost q = before.tm(quantified);
    let ghost vs = vars_of(before.tms(vars@));
    proof {
        lemma_forall_vars(before, quantified, vars@, body);
        lemma_distinct_ids(before, vars@);
    }
    @*/
    let mut values: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < vars.len()
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.well(),
            before.keeps(&*terms),
            before.holds(quantified),
            q == before.tm(quantified),
            0 <= at <= vars@.len(),
            values@.len() == at,
            at > 0 ==> free_vars(q).len() == 0,
            forall|k: int| 0 <= k < at ==> terms.holds(#[trigger] values@[k]) && terms.tm(values@[k]) == Tm::Witness(Box::new(q), k as nat),
        decreases vars@.len() - at,
    @*/
    {
        /*@ let ghost n = at as int; let ghost mid = *terms; let ghost was = values@; @*/
        let one = terms.witness(quantified, at)?;
        values.push(one);
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at implies terms.holds(#[trigger] values@[k]) && terms.tm(values@[k]) == Tm::Witness(Box::new(q), k as nat) by {
                if k < n {
                    assert(values@[k] == was[k]);
                    assert(mid.holds(was[k]));
                }
            }
        }
        @*/
    }
    /*@ let ghost grown = *terms; @*/
    let negated = terms.not(body)?;
    /*@
    let ghost ws = lean::witnesses_of(q, vs.len());
    let ghost sigma = temper_step::terms::zip_subst(vs, ws);
    let ghost now = *terms;
    proof {
        assert(free_vars(q).len() == 0) by {
            // A forall binds at least one variable, so a witness of it was made.
            before.lemma_held_sorted(quantified);
            temper_step::terms::lemma_quant_sorted(before.sig(), Quantifier::Forall, vs, before.tm(body));
            assert(vs.len() > 0);
        }
        before.lemma_tms_kept(&now, vars@);
        assert(now.tms(values@) =~= ws) by {
            assert forall|k: int| 0 <= k < ws.len() implies now.tm(values@[k]) == ws[k] by {
                assert(grown.holds(values@[k]));
            }
        }
        assert forall|i: int| 0 <= i < values@.len() implies now.holds(#[trigger] values@[i]) by {
            assert(grown.holds(values@[i]));
        }
    }
    @*/
    let map = zip_map(vars.as_slice(), values.as_slice());
    /*@
    proof {
        now.lemma_zip_says(vars@, values@, map@);
    }
    @*/
    let depth = terms.depth();
    Ok(terms.substitute(negated, &map, /*@ Ghost(sigma), @*/ depth)?)
}

fn skolem_intro(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::skolem_intro(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(purified)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@ proof { assert(args@[0] == Arg::Term(*purified)); assert(arg_trees(*terms, args@)[0] == terms.tm(*purified)); assert(terms.holds(*purified)); } @*/
    let Node::Purified { of } = terms.node(*purified)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let of = *of;
    Ok(terms.equals(*purified, of)?)
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// This map of ids and set of its targets say what this renaming says.
spec fn renaming_says(terms: Terms, map: Map<TermId, TermId>, targets: Set<TermId>, rho: Map<V, V>) -> bool {
    &&& forall|k: TermId| #[trigger] map.contains_key(k) ==> {
        &&& terms.holds(k)
        &&& terms.holds(map[k])
        &&& terms.tm(k) is Var
        &&& terms.tm(map[k]) is Var
        &&& rho.contains_key(terms.tm(k)->Var_0)
        &&& rho[terms.tm(k)->Var_0] == terms.tm(map[k])->Var_0
    }
    &&& forall|x: V| #[trigger] rho.contains_key(x) ==> exists|k: TermId| #[trigger] map.contains_key(k) && terms.tm(k) == Tm::Var(x)
    &&& forall|id: TermId| #[trigger] targets.contains(id) ==> terms.holds(id) && terms.tm(id) is Var
    &&& forall|x: V| rho.values().contains(x) ==> exists|id: TermId| #[trigger] targets.contains(id) && terms.tm(id) == Tm::Var(x)
}

proof fn lemma_renaming_grows(terms: Terms, after: Terms, map: Map<TermId, TermId>, targets: Set<TermId>, rho: Map<V, V>)
    requires
        terms.keeps(&after),
        renaming_says(terms, map, targets, rho),
    ensures
        renaming_says(after, map, targets, rho),
{
    assert forall|k: TermId| #[trigger] map.contains_key(k) implies {
        &&& after.holds(k)
        &&& after.holds(map[k])
        &&& after.tm(k) is Var
        &&& after.tm(map[k]) is Var
        &&& rho.contains_key(after.tm(k)->Var_0)
        &&& rho[after.tm(k)->Var_0] == after.tm(map[k])->Var_0
    } by {
        assert(terms.holds(k));
        assert(terms.holds(map[k]));
    }
    assert forall|x: V| #[trigger] rho.contains_key(x) implies exists|k: TermId| #[trigger] map.contains_key(k) && after.tm(k) == Tm::Var(x) by {
        let k = choose|k: TermId| #[trigger] map.contains_key(k) && terms.tm(k) == Tm::Var(x);
        assert(terms.holds(k));
        assert(after.tm(k) == terms.tm(k));
    }
    assert forall|id: TermId| #[trigger] targets.contains(id) implies after.holds(id) && after.tm(id) is Var by {
        assert(terms.holds(id));
    }
    assert forall|x: V| rho.values().contains(x) implies exists|id: TermId| #[trigger] targets.contains(id) && after.tm(id) == Tm::Var(x) by {
        let id = choose|id: TermId| #[trigger] targets.contains(id) && terms.tm(id) == Tm::Var(x);
        assert(terms.holds(id));
        assert(after.tm(id) == terms.tm(id));
    }
}

proof fn lemma_renamed_list(rho: Map<V, V>, ts: Seq<Tm>, rs: Seq<Tm>)
    requires
        ts.len() == rs.len(),
        forall|i: int| 0 <= i < ts.len() ==> lean::renamed(rho, #[trigger] ts[i]) == Some(rs[i]),
    ensures
        lean::renamed_list(rho, ts) == Some(rs),
    decreases ts.len(),
{
    if ts.len() > 0 {
        let (t, r) = (ts.drop_first(), rs.drop_first());
        assert forall|i: int| 0 <= i < t.len() implies lean::renamed(rho, #[trigger] t[i]) == Some(r[i]) by {
            assert(t[i] == ts[i + 1]);
            assert(r[i] == rs[i + 1]);
        }
        lemma_renamed_list(rho, t, r);
        assert(lean::renamed(rho, ts[0]) == Some(rs[0]));
        assert(seq![rs[0]] + r =~= rs);
    }
}
@*/

/// `term` with each bound occurrence of the variables in `map` renamed, their binders too. Renaming to
/// a variable bound anywhere inside `term` is refused, so nothing can be captured.
fn renamed(
    terms: &mut Terms,
    term: TermId,
    map: &BTreeMap<TermId, TermId>,
    targets: &BTreeSet<TermId>,
    /*@ Ghost(rho): Ghost<Map<V, V>>, @*/
    depth: DepthLeft,
) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).holds(term),
        renaming_says(*old(terms), map@, targets@, rho),
    ensures
        final(terms).well(),
        old(terms).keeps(final(terms)),
        made matches Ok(id) ==> final(terms).holds(id) && lean::renamed(rho, old(terms).tm(term)) == Some(final(terms).tm(id)),
    decreases
        depth.levels(),
@*/ {
    /*@
    let ghost start = *terms;
    let ghost tree = start.tm(term);
    proof {
        start.lemma_trees_tell_ids();
        temper_step::terms::term_ids_are_ordered();
    }
    @*/
    let below = depth.deeper()?;
    let node = terms.node(term)?.copied();
    /*@ proof { assert(node.same_as(start.node_at(term))); temper_step::terms::lemma_node_copy_lifts(start, node, term); } @*/
    // What a head over a list of parts has of them, renamed.
    let mut changed: Vec<TermId> = Vec::new();
    if let Node::Op { args, .. } | Node::Call { args, .. } = &node {
        /*@ let ghost ts = start.tms(args@); @*/
        let mut at: usize = 0;
        while at < args.len()
        /*@
            invariant
                terms.well(),
                start == *old(terms),
                start.well(),
                start.keeps(&*terms),
                start.all_held(args@),
                ts == start.tms(args@),
                renaming_says(*terms, map@, targets@, rho),
                0 <= at <= args@.len(),
                changed@.len() == at,
                below.levels() < depth.levels(),
                forall|k: int| 0 <= k < at ==> terms.holds(#[trigger] changed@[k]) && lean::renamed(rho, ts[k]) == Some(terms.tm(changed@[k])),
            decreases args@.len() - at,
        @*/
        {
            /*@ let ghost mid = *terms; let ghost was = changed@; proof { assert(start.holds(args@[at as int])); assert(ts[at as int] == start.tm(args@[at as int])); } @*/
            let one = renamed(
                terms,
                id_at(args.as_slice(), at),
                map,
                targets,
                /*@ Ghost(rho), @*/ below.child(),
            )?;
            changed.push(one);
            at = at.saturating_add(1);
            /*@
            proof {
                lemma_renaming_grows(mid, *terms, map@, targets@, rho);
                assert forall|k: int| 0 <= k < at implies terms.holds(#[trigger] changed@[k]) && lean::renamed(rho, ts[k]) == Some(terms.tm(changed@[k])) by {
                    if k < at - 1 {
                        assert(changed@[k] == was[k]);
                        assert(mid.holds(was[k]));
                    }
                }
            }
            @*/
        }
        /*@
        proof {
            let rs = terms.tms(changed@);
            assert forall|i: int| 0 <= i < ts.len() implies lean::renamed(rho, #[trigger] ts[i]) == Some(rs[i]) by {
                assert(rs[i] == terms.tm(changed@[i]));
            }
            lemma_renamed_list(rho, ts, rs);
        }
        @*/
    }
    Ok(match node {
        Node::Bool(_) | Node::Int(_) | Node::Witness { .. } => term,
        Node::Var { .. } => {
            /*@
            proof {
                let x = tree->Var_0;
                if rho.contains_key(x) {
                    let m = choose|m: TermId| #[trigger] map@.contains_key(m) && start.tm(m) == Tm::Var(x);
                    assert(start.holds(m));
                    assert(m == term);
                }
            }
            @*/
            match map.get(&term) {
                Some(new_name) => *new_name,
                None => term,
            }
        }
        Node::Op { op, .. } => terms.op(op, changed)?,
        Node::Call { symbol, .. } => terms.call(symbol, changed)?,
        Node::Is { constructor, of } => {
            let changed = renamed(terms, of, map, targets, /*@ Ghost(rho), @*/ below.child())?;
            /*@ proof { lemma_renamed_list(rho, seq![start.tm(of)], seq![terms.tm(changed)]); } @*/
            terms.is_built_by(constructor, changed)?
        }
        Node::Purified { of } => {
            let changed = renamed(terms, of, map, targets, /*@ Ghost(rho), @*/ below.child())?;
            /*@ proof { lemma_renamed_list(rho, seq![start.tm(of)], seq![terms.tm(changed)]); } @*/
            terms.purified(changed)?
        }
        Node::Quantified { quantifier, vars, body } => {
            /*@ let ghost vs = vars_of(start.tms(vars@)); @*/
            let mut new_vars: Vec<TermId> = Vec::new();
            let mut at: usize = 0;
            while at < vars.len()
            /*@
                invariant
                    terms.well(),
                    *terms == start,
                    start == *old(terms),
                    vstd::laws_cmp::obeys_cmp::<TermId>(),
                    start.all_held(vars@),
                    all_vars(start.tms(vars@)),
                    vs == vars_of(start.tms(vars@)),
                    renaming_says(start, map@, targets@, rho),
                    0 <= at <= vars@.len(),
                    new_vars@.len() == at,
                    forall|k: int| 0 <= k < at ==> start.holds(#[trigger] new_vars@[k]) && start.tm(new_vars@[k]) == Tm::Var(lean::rename_var(rho, vs[k])),
                    forall|k: int, x: V| 0 <= k < at && #[trigger] rho.contains_key(x) ==> rho[x] != #[trigger] vs[k],
                    forall|a: TermId, b: TermId| start.holds(a) && start.holds(b) && #[trigger] start.tm(a) == #[trigger] start.tm(b) ==> a == b,
                decreases vars@.len() - at,
            @*/
            {
                /*@
                let ghost n = at as int;
                let ghost was = new_vars@;
                proof {
                    assert(start.holds(vars@[n]));
                    assert(start.tms(vars@)[n] == start.tm(vars@[n]));
                    assert(start.tm(vars@[n]) is Var);
                    assert(vs[n] == start.tm(vars@[n])->Var_0);
                }
                @*/
                let var = id_at(vars.as_slice(), at);
                if targets.contains(&var) {
                    return Err(Why::SideConditionFails);
                }
                let new_var = match map.get(&var) {
                    Some(new_name) => *new_name,
                    None => var,
                };
                new_vars.push(new_var);
                at = at.saturating_add(1);
                /*@
                proof {
                    assert forall|x: V| #[trigger] rho.contains_key(x) implies rho[x] != vs[n] by {
                        if rho[x] == vs[n] {
                            assert(rho.values().contains(vs[n])) by {
                                assert(rho.dom().contains(x));
                            }
                            let id = choose|id: TermId| #[trigger] targets@.contains(id) && start.tm(id) == Tm::Var(vs[n]);
                            assert(start.holds(id));
                            assert(id == var);
                        }
                    }
                    let x = vs[n];
                    if rho.contains_key(x) {
                        let m = choose|m: TermId| #[trigger] map@.contains_key(m) && start.tm(m) == Tm::Var(x);
                        assert(start.holds(m));
                        assert(m == var);
                    }
                    assert forall|k: int| 0 <= k < at implies start.holds(#[trigger] new_vars@[k]) && start.tm(new_vars@[k]) == Tm::Var(lean::rename_var(rho, vs[k])) by {
                        if k < n {
                            assert(new_vars@[k] == was[k]);
                        }
                    }
                }
                @*/
            }
            /*@
            proof {
                assert(!exists|v: V, x: V| #[trigger] vs.contains(v) && #[trigger] rho.contains_key(x) && rho[x] == v) by {
                    if exists|v: V, x: V| #[trigger] vs.contains(v) && #[trigger] rho.contains_key(x) && rho[x] == v {
                        let (v, x) = choose|v: V, x: V| #[trigger] vs.contains(v) && #[trigger] rho.contains_key(x) && rho[x] == v;
                        let p = choose|p: int| 0 <= p < vs.len() && vs[p] == v;
                        assert(rho[x] != vs[p]);
                    }
                }
            }
            @*/
            let changed = renamed(terms, body, map, targets, /*@ Ghost(rho), @*/ below.child())?;
            /*@
            let ghost mid = *terms;
            let ghost new_list = new_vars@;
            proof {
                start.lemma_tms_kept(&mid, new_list);
                assert forall|k: int| 0 <= k < new_list.len() implies start.tm(new_list[k]) == Tm::Var(lean::rename_var(rho, vs[k])) by {}
                assert(vars_of(start.tms(new_list)) =~= vs.map_values(|v: V| lean::rename_var(rho, v))) by {
                    assert forall|k: int| 0 <= k < new_list.len() implies vars_of(start.tms(new_list))[k] == lean::rename_var(rho, vs[k]) by {
                        assert(start.tms(new_list)[k] == start.tm(new_list[k]));
                    }
                }
            }
            @*/
            terms.quantified(quantifier, new_vars, changed)?
        }
    })
}

/*@
/// What `fs.zip gs` says of each variable, when the first are distinct.
proof fn lemma_zip_vars(fs: Seq<V>, gs: Seq<V>)
    requires
        fs.len() == gs.len(),
        distinct_vars(fs),
    ensures
        forall|i: int| 0 <= i < fs.len() ==> #[trigger] lean::zip_vars(fs, gs).contains_key(fs[i]) && lean::zip_vars(fs, gs)[fs[i]] == gs[i],
        forall|x: V| #[trigger] lean::zip_vars(fs, gs).contains_key(x) ==> fs.contains(x),
    decreases fs.len(),
{
    if fs.len() > 0 {
        let (f, g) = (fs.drop_first(), gs.drop_first());
        assert(distinct_vars(f)) by {
            assert forall|i: int, j: int| 0 <= i < j < f.len() implies #[trigger] f[i] != #[trigger] f[j] by {
                assert(f[i] == fs[i + 1]);
                assert(f[j] == fs[j + 1]);
            }
        }
        lemma_zip_vars(f, g);
        let rest = lean::zip_vars(f, g);
        assert forall|i: int| 0 <= i < fs.len() implies #[trigger] lean::zip_vars(fs, gs).contains_key(fs[i]) && lean::zip_vars(fs, gs)[fs[i]] == gs[i] by {
            if i > 0 {
                assert(fs[i] == f[i - 1]);
                assert(gs[i] == g[i - 1]);
                assert(fs[i] != fs[0]);
            }
        }
        assert forall|x: V| #[trigger] lean::zip_vars(fs, gs).contains_key(x) implies fs.contains(x) by {
            if x == fs[0] {
                assert(fs[0] == x);
            } else {
                assert(rest.contains_key(x));
                let p = choose|p: int| 0 <= p < f.len() && f[p] == x;
                assert(fs[p + 1] == x);
            }
        }
    }
}
@*/

fn alpha_equiv(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::alpha_equiv(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(term), Arg::List(from), Arg::List(to)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if from.len() != to.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    /*@
    let ghost before = *terms;
    let ghost froms = before.tms(from@);
    let ghost tos = before.tms(to@);
    proof {
        assert(args@[0] == Arg::Term(*term));
        assert(args@[1] == Arg::List(*from));
        assert(args@[2] == Arg::List(*to));
        assert(arg_trees(before, args@)[0] == before.tm(*term));
        assert(arg_trees(before, args@)[1] == tm_list(froms));
        assert(arg_trees(before, args@)[2] == tm_list(tos));
        assert(before.holds(*term));
        assert(before.all_held(from@));
        assert(before.all_held(to@));
        before.lemma_trees_tell_ids();
        temper_step::terms::term_ids_are_ordered();
    }
    @*/
    let mut map = BTreeMap::new();
    let mut targets = BTreeSet::new();
    let mut at: usize = 0;
    while at < from.len()
    /*@
        invariant
            terms.well(),
            *terms == before,
            before == *old(terms),
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            before.holds(*term),
            before.all_held(from@),
            before.all_held(to@),
            froms == before.tms(from@),
            tos == before.tms(to@),
            from@.len() == to@.len(),
            0 <= at <= from@.len(),
            forall|k: int| 0 <= k < at ==> {
                &&& before.tm(#[trigger] from@[k]) is Var
                &&& before.tm(to@[k]) is Var
                &&& before.tm(from@[k])->Var_0.sort == before.tm(to@[k])->Var_0.sort
                &&& !has_free(before.tm(from@[k])->Var_0, before.tm(*term))
                &&& !has_free(before.tm(to@[k])->Var_0, before.tm(*term))
                &&& map@.contains_key(from@[k])
                &&& map@[from@[k]] == to@[k]
                &&& targets@.contains(to@[k])
            },
            forall|i: int, j: int| 0 <= i < j < at ==> #[trigger] from@[i] != #[trigger] from@[j],
            forall|i: int, j: int| 0 <= i < j < at ==> #[trigger] to@[i] != #[trigger] to@[j],
            forall|k: TermId| #[trigger] map@.contains_key(k) ==> exists|i: int| 0 <= i < at && #[trigger] from@[i] == k,
            forall|k: TermId| #[trigger] targets@.contains(k) ==> exists|i: int| 0 <= i < at && #[trigger] to@[i] == k,
            forall|a: TermId, b: TermId| before.holds(a) && before.holds(b) && #[trigger] before.tm(a) == #[trigger] before.tm(b) ==> a == b,
        decreases from@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost (was_map, was_targets) = (map@, targets@);
        proof {
            assert(before.holds(from@[n]));
            assert(before.holds(to@[n]));
        }
        @*/
        let old_var = id_at(from, at);
        let new_var = id_at(to, at);
        let both_vars =
            matches!(terms.node(old_var)?, Node::Var { .. }) && matches!(terms.node(new_var)?, Node::Var { .. });
        if !both_vars || terms.sort_of(old_var)? != terms.sort_of(new_var)? || !targets.insert(new_var) {
            return Err(Why::ArgumentsDoNotFit);
        }
        if map.insert(old_var, new_var).is_some() {
            return Err(Why::ArgumentsDoNotFit);
        }
        if terms.is_free_in(old_var, *term)? || terms.is_free_in(new_var, *term)? {
            return Err(Why::SideConditionFails);
        }
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|i: int, j: int| 0 <= i < j < at implies #[trigger] from@[i] != #[trigger] from@[j] by {
                if j == n && from@[i] == from@[j] {
                    assert(before.tm(from@[i]) is Var);
                    assert(was_map.contains_key(from@[i]));
                }
            }
            assert forall|i: int, j: int| 0 <= i < j < at implies #[trigger] to@[i] != #[trigger] to@[j] by {
                if j == n && to@[i] == to@[j] {
                    assert(before.tm(from@[i]) is Var);
                    assert(was_targets.contains(to@[i]));
                }
            }
            assert forall|k: int| 0 <= k < at implies {
                &&& before.tm(#[trigger] from@[k]) is Var
                &&& before.tm(to@[k]) is Var
                &&& before.tm(from@[k])->Var_0.sort == before.tm(to@[k])->Var_0.sort
                &&& !has_free(before.tm(from@[k])->Var_0, before.tm(*term))
                &&& !has_free(before.tm(to@[k])->Var_0, before.tm(*term))
                &&& map@.contains_key(from@[k])
                &&& map@[from@[k]] == to@[k]
                &&& targets@.contains(to@[k])
            } by {
                if k < n {
                    assert(from@[k] != from@[n]);
                } else {
                    assert(sort_of(before.sig(), before.tm(old_var)) == sort_of(before.sig(), before.tm(new_var)));
                }
            }
            assert forall|k: TermId| #[trigger] map@.contains_key(k) implies exists|i: int| 0 <= i < at && #[trigger] from@[i] == k by {
                if k == old_var {
                    assert(from@[n] == k);
                } else {
                    assert(was_map.contains_key(k));
                }
            }
            assert forall|k: TermId| #[trigger] targets@.contains(k) implies exists|i: int| 0 <= i < at && #[trigger] to@[i] == k by {
                if k == new_var {
                    assert(to@[n] == k);
                } else {
                    assert(was_targets.contains(k));
                }
            }
        }
        @*/
    }
    /*@
    let ghost fs = vars_of(froms);
    let ghost gs = vars_of(tos);
    let ghost rho = lean::zip_vars(fs, gs);
    proof {
        assert forall|i: int| 0 <= i < froms.len() implies #[trigger] froms[i] is Var by {
            assert(froms[i] == before.tm(from@[i]));
        }
        assert forall|i: int| 0 <= i < tos.len() implies #[trigger] tos[i] is Var by {
            assert(tos[i] == before.tm(to@[i]));
            assert(before.tm(from@[i]) is Var);
        }
        assert forall|i: int| 0 <= i < fs.len() implies #[trigger] fs[i].sort == gs[i].sort by {
            assert(fs[i] == before.tm(from@[i])->Var_0);
            assert(gs[i] == before.tm(to@[i])->Var_0);
            assert(before.tm(from@[i]) is Var);
        }
        assert forall|i: int, j: int| 0 <= i < j < fs.len() implies #[trigger] fs[i] != #[trigger] fs[j] by {
            assert(fs[i] == before.tm(from@[i])->Var_0);
            assert(fs[j] == before.tm(from@[j])->Var_0);
            assert(before.tm(from@[i]) is Var);
            assert(before.tm(from@[j]) is Var);
            assert(from@[i] != from@[j]);
            assert(before.holds(from@[i]) && before.holds(from@[j]));
        }
        assert forall|i: int, j: int| 0 <= i < j < gs.len() implies #[trigger] gs[i] != #[trigger] gs[j] by {
            assert(gs[i] == before.tm(to@[i])->Var_0);
            assert(gs[j] == before.tm(to@[j])->Var_0);
            assert(before.tm(from@[i]) is Var);
            assert(before.tm(from@[j]) is Var);
            assert(to@[i] != to@[j]);
            assert(before.holds(to@[i]) && before.holds(to@[j]));
        }
        assert forall|i: int| 0 <= i < fs.len() implies !has_free(#[trigger] fs[i], before.tm(*term)) by {
            assert(fs[i] == before.tm(from@[i])->Var_0);
            assert(before.tm(from@[i]) is Var);
        }
        assert forall|i: int| 0 <= i < gs.len() implies !has_free(#[trigger] gs[i], before.tm(*term)) by {
            assert(gs[i] == before.tm(to@[i])->Var_0);
            assert(before.tm(from@[i]) is Var);
        }
        lemma_zip_vars(fs, gs);
        assert forall|k: TermId| #[trigger] map@.contains_key(k) implies {
            &&& before.holds(k)
            &&& before.holds(map@[k])
            &&& before.tm(k) is Var
            &&& before.tm(map@[k]) is Var
            &&& rho.contains_key(before.tm(k)->Var_0)
            &&& rho[before.tm(k)->Var_0] == before.tm(map@[k])->Var_0
        } by {
            let i = choose|i: int| 0 <= i < at && #[trigger] from@[i] == k;
            assert(before.tm(from@[i]) is Var);
            assert(fs[i] == before.tm(k)->Var_0);
            assert(gs[i] == before.tm(to@[i])->Var_0);
        }
        assert forall|x: V| #[trigger] rho.contains_key(x) implies exists|k: TermId| #[trigger] map@.contains_key(k) && before.tm(k) == Tm::Var(x) by {
            assert(fs.contains(x));
            let i = choose|i: int| 0 <= i < fs.len() && fs[i] == x;
            assert(fs[i] == before.tm(from@[i])->Var_0);
            assert(before.tm(from@[i]) is Var);
            assert(map@.contains_key(from@[i]));
        }
        assert forall|id: TermId| #[trigger] targets@.contains(id) implies before.holds(id) && before.tm(id) is Var by {
            let i = choose|i: int| 0 <= i < at && #[trigger] to@[i] == id;
            assert(before.tm(from@[i]) is Var);
        }
        assert forall|x: V| rho.values().contains(x) implies exists|id: TermId| #[trigger] targets@.contains(id) && before.tm(id) == Tm::Var(x) by {
            let f = choose|f: V| #[trigger] rho.contains_key(f) && rho[f] == x;
            assert(fs.contains(f));
            let i = choose|i: int| 0 <= i < fs.len() && fs[i] == f;
            assert(gs[i] == before.tm(to@[i])->Var_0);
            assert(before.tm(from@[i]) is Var);
            assert(targets@.contains(to@[i]));
            assert(before.tm(to@[i]) == Tm::Var(x));
        }
    }
    @*/
    let depth = terms.depth();
    let other = renamed(terms, *term, &map, &targets, /*@ Ghost(rho), @*/ depth)?;
    Ok(terms.equals(*term, other)?)
}

fn exists_elim(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::exists_elim(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Quantified {
        quantifier: Quantifier::Exists,
        vars,
        body,
    } = terms.node(left)?
    else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let vars = Terms::list_of(vars.as_slice());
    let body = *body;
    let negated_body = terms.not(body)?;
    /*@ let ghost mid = *terms; proof { before.lemma_tms_kept(&mid, vars@); } @*/
    let forall = terms.quantified(Quantifier::Forall, vars, negated_body)?;
    if terms.not(forall)? != right {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    Ok(*equality)
}

fn quant_var_elim_eq(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::quant_var_elim_eq(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some((vars, body)) = forall_parts(terms, left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [var] = vars.as_slice() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let var = *var;
    /*@
    let ghost x = before.tm(var)->Var_0;
    proof {
        assert(before.holds(vars@[0]));
        assert(vars@[0] == var);
        assert(before.tms(vars@)[0] == before.tm(var));
        assert(before.tm(var) is Var);
        assert(vars_of(before.tms(vars@))[0] == x);
    }
    @*/
    let first_items = terms.op_args(body, Op::Or)?;
    let (disequality, remaining) = if let Some(items) = first_items {
        if items.is_empty() {
            (body, FALSE)
        } else {
            let first = id_at(items, 0);
            let mut rest: Vec<TermId> = Vec::new();
            let mut at: usize = 1;
            /*@
            let ghost ls = before.tms(items@);
            proof { assert(items@.skip(1).take(0) =~= rest@); }
            @*/
            while at < items.len()
            /*@
                invariant
                    1 <= at <= items@.len(),
                    rest@ == items@.skip(1).take(at - 1),
                decreases items@.len() - at,
            @*/
            {
                rest.push(id_at(items, at));
                at = at.saturating_add(1);
                /*@ proof { assert(rest@ =~= items@.skip(1).take(at - 1)); } @*/
            }
            /*@
            proof {
                assert(items@.skip(1).take(at - 1) =~= items@.skip(1));
                assert(before.tms(rest@) =~= ls.drop_first());
                assert forall|i: int| 0 <= i < rest@.len() implies before.holds(#[trigger] rest@[i]) by {
                    assert(rest@[i] == items@[i + 1]);
                }
                assert(before.holds(items@[0]));
                assert(ls[0] == before.tm(first));
            }
            @*/
            (first, clause_of(terms, rest)?)
        }
    } else {
        /*@ proof { before.lemma_truths(); } @*/
        (body, FALSE)
    };
    /*@
    let ghost now = *terms;
    proof {
        before.lemma_truths();
        assert(now.tm(FALSE) == Tm::Bool(false));
        assert(now.holds(disequality));
        assert(now.tm(disequality) == lean::first_literal(before.tm(body)).0);
        assert(now.tm(remaining) == lean::first_literal(before.tm(body)).1);
    }
    @*/
    let Some(equal) = terms.negated(disequality)? else {
        return Err(Why::SideConditionFails);
    };
    let Some((variable, value)) = terms.eq_sides(equal)? else {
        return Err(Why::SideConditionFails);
    };
    if variable != var || terms.is_free_in(var, value)? {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { temper_step::terms::term_ids_are_ordered(); } @*/
    let mut map = BTreeMap::new();
    map.insert(var, value);
    /*@
    let ghost sigma = Map::<V, Tm>::empty().insert(x, now.tm(value));
    proof {
        assert forall|k: TermId| #[trigger] map@.contains_key(k) implies {
            &&& now.holds(k)
            &&& now.holds(map@[k])
            &&& now.tm(k) is Var
            &&& sigma.contains_key(now.tm(k)->Var_0)
            &&& sigma[now.tm(k)->Var_0] == now.tm(map@[k])
        } by {
            assert(k == var);
        }
        assert forall|y: V| #[trigger] sigma.contains_key(y) implies exists|k: TermId| #[trigger] map@.contains_key(k) && now.tm(k) == Tm::Var(y) by {
            assert(y == x);
            assert(map@.contains_key(var));
        }
        now.lemma_held_sorted(disequality);
        temper_step::terms::lemma_not_sorted(now.sig(), now.tm(equal));
        temper_step::terms::lemma_eq_sorted(now.sig(), now.tm(variable), now.tm(value));
        now.lemma_var_is_sorted(var);
    }
    @*/
    let depth = terms.depth();
    let substituted = terms.substitute(remaining, &map, /*@ Ghost(sigma), @*/ depth)?;
    if substituted != right {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    Ok(*equality)
}

/// The variables under a term's own nesting of this quantifier, the outermost first, and what they bind.
fn merged_prenex(
    terms: &Terms,
    term: TermId,
    quantifier: Quantifier,
    depth: DepthLeft,
) -> Result<(Vec<TermId>, TermId), Why> /*@ named found @*/
/*@
    requires
        terms.well(),
    ensures
        found matches Ok((vars, body)) ==> {
            &&& terms.holds(term)
            &&& terms.holds(body)
            &&& terms.all_held(vars@)
            &&& lean::merged_prenex(quantifier, terms.tm(term)) == (vars_of(terms.tms(vars@)), terms.tm(body))
        },
    decreases
        depth.levels(),
@*/ {
    let Node::Quantified {
        quantifier: found,
        vars,
        body,
    } = terms.node(term)?
    else {
        /*@ proof { assert(terms.tms(Seq::<TermId>::empty()) =~= Seq::<Tm>::empty()); assert(vars_of(Seq::<Tm>::empty()) =~= Seq::<V>::empty()); } @*/
        return Ok((Vec::new(), term));
    };
    let same = match (*found, quantifier) {
        (Quantifier::Forall, Quantifier::Forall) | (Quantifier::Exists, Quantifier::Exists) => true,
        (Quantifier::Forall, Quantifier::Exists) | (Quantifier::Exists, Quantifier::Forall) => false,
    };
    if !same {
        /*@ proof { assert(terms.tms(Seq::<TermId>::empty()) =~= Seq::<Tm>::empty()); assert(vars_of(Seq::<Tm>::empty()) =~= Seq::<V>::empty()); } @*/
        return Ok((Vec::new(), term));
    }
    let below = depth.deeper()?;
    let (mut under, inner) = merged_prenex(terms, *body, quantifier, below.child())?;
    let mut all = Terms::list_of(vars.as_slice());
    /*@ let ghost (outer, more) = (all@, under@); @*/
    all.append(&mut under);
    /*@
    proof {
        assert(all@ =~= outer + more);
        assert(terms.tms(all@) =~= terms.tms(outer) + terms.tms(more));
        assert(vars_of(terms.tms(outer) + terms.tms(more)) =~= vars_of(terms.tms(outer)) + vars_of(terms.tms(more)));
        assert forall|i: int| 0 <= i < all@.len() implies terms.holds(#[trigger] all@[i]) by {
            if i < outer.len() {
                assert(all@[i] == outer[i]);
            } else {
                assert(all@[i] == more[i - outer.len()]);
            }
        }
    }
    @*/
    Ok((all, inner))
}

fn quant_merge_prenex(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::quant_merge_prenex(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Quantified { quantifier, vars, body } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let quantifier = *quantifier;
    let body = *body;
    let mut all = Terms::list_of(vars.as_slice());
    let (mut under, inner) = merged_prenex(terms, body, quantifier, terms.depth())?;
    /*@
    let ghost (outer, more) = (all@, under@);
    proof {
        assert(before.all_held(outer));
    }
    @*/
    all.append(&mut under);
    /*@
    proof {
        assert(all@ =~= outer + more);
        assert(before.tms(all@) =~= before.tms(outer) + before.tms(more));
        assert(vars_of(before.tms(outer) + before.tms(more)) =~= vars_of(before.tms(outer)) + vars_of(before.tms(more)));
    }
    @*/
    let merged = terms.quantified(quantifier, all, inner)?;
    if merged != right {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    Ok(*equality)
}

fn quant_miniscope_and(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::quant_miniscope_and(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some((vars, body)) = forall_parts(terms, left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some(found) = terms.op_args(body, Op::And)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let items = Terms::list_of(found);
    /*@
    let ghost vs = vars_of(before.tms(vars@));
    let ghost fs = before.tms(items@);
    @*/
    let mut parts: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.well(),
            before.keeps(&*terms),
            before.all_held(vars@),
            before.all_held(items@),
            vs == vars_of(before.tms(vars@)),
            fs == before.tms(items@),
            0 <= at <= items@.len(),
            parts@.len() == at,
            forall|k: int| 0 <= k < at ==> terms.holds(#[trigger] parts@[k])
                && terms.tm(parts@[k]) == Tm::Quant(Quantifier::Forall, vs, Box::new(fs[k])),
        decreases items@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost mid = *terms;
        let ghost was = parts@;
        proof {
            assert(before.holds(items@[n]));
            assert(fs[n] == before.tm(items@[n]));
            before.lemma_tms_kept(&mid, vars@);
        }
        @*/
        let one = terms.quantified(
            Quantifier::Forall,
            Terms::list_of(vars.as_slice()),
            id_at(items.as_slice(), at),
        )?;
        parts.push(one);
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at implies terms.holds(#[trigger] parts@[k])
                && terms.tm(parts@[k]) == Tm::Quant(Quantifier::Forall, vs, Box::new(fs[k])) by {
                if k < n {
                    assert(parts@[k] == was[k]);
                    assert(mid.holds(was[k]));
                }
            }
        }
        @*/
    }
    /*@ let ghost mid = *terms; proof { assert(mid.tms(parts@) =~= lean::each_forall(vs, fs)); } @*/
    if terms.op(Op::And, parts)? != right {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    Ok(*equality)
}

/*@
/// A filter one item further along.
proof fn lemma_filter_take(vs: Seq<V>, p: spec_fn(V) -> bool, n: int)
    requires
        0 <= n < vs.len(),
    ensures
        vs.take(n + 1).filter(p) == (if p(vs[n]) { vs.take(n).filter(p).push(vs[n]) } else { vs.take(n).filter(p) }),
{
    reveal(Seq::filter);
    assert(vs.take(n + 1).drop_last() =~= vs.take(n));
    assert(vs.take(n + 1).last() == vs[n]);
}
@*/

fn quant_unused_vars(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::quant_unused_vars(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
        before.lemma_trees_tell_ids();
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Quantified { quantifier, vars, body } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let quantifier = *quantifier;
    let vars = Terms::list_of(vars.as_slice());
    let body = *body;
    /*@
    let ghost vs = vars_of(before.tms(vars@));
    let ghost f = before.tm(body);
    @*/
    let mut used: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < vars.len()
    /*@
        invariant
            terms.well(),
            *terms == before,
            before == *old(terms),
            before.all_held(vars@),
            all_vars(before.tms(vars@)),
            before.holds(body),
            vs == vars_of(before.tms(vars@)),
            f == before.tm(body),
            0 <= at <= vars@.len(),
            before.all_held(used@),
            all_vars(before.tms(used@)),
            vars_of(before.tms(used@)) == vs.take(at as int).filter(lean::free_in(f)),
        decreases vars@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost was = used@;
        proof {
            assert(before.holds(vars@[n]));
            assert(before.tms(vars@)[n] == before.tm(vars@[n]));
            assert(before.tm(vars@[n]) is Var);
            assert(vs[n] == before.tm(vars@[n])->Var_0);
            lemma_filter_take(vs, lean::free_in(f), n);
        }
        @*/
        if terms.is_free_in(id_at(vars.as_slice(), at), body)? {
            used.push(id_at(vars.as_slice(), at));
            /*@
            proof {
                assert(has_free(vs[n], f));
                assert(lean::free_in(f)(vs[n]));
                assert(before.tms(used@) =~= before.tms(was).push(before.tm(vars@[n])));
                assert(vars_of(before.tms(used@)) =~= vars_of(before.tms(was)).push(vs[n]));
                assert forall|i: int| 0 <= i < used@.len() implies before.holds(#[trigger] used@[i]) by {
                    if i < was.len() {
                        assert(used@[i] == was[i]);
                    }
                }
                assert forall|i: int| 0 <= i < before.tms(used@).len() implies #[trigger] before.tms(used@)[i] is Var by {
                    if i < was.len() {
                        assert(before.tms(used@)[i] == before.tms(was)[i]);
                    } else {
                        assert(before.tms(used@)[i] == before.tm(vars@[n]));
                    }
                }
            }
            @*/
        } else {
            /*@ proof { assert(!has_free(vs[n], f)); assert(!lean::free_in(f)(vs[n])); } @*/
        }
        at = at.saturating_add(1);
    }
    /*@ proof { assert(vs.take(at as int) =~= vs); } @*/
    let expected = if used.is_empty() {
        body
    } else {
        terms.quantified(quantifier, used, body)?
    };
    if expected != right {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { terms.lemma_trees_tell_ids(); assert(terms.tm(right) == before.tm(right)); } @*/
    Ok(*equality)
}

// ---- datatypes ----

/// A constructor's selectors, by its name.
fn selectors_of(terms: &Terms, constructor: NameId) -> Result<Vec<NameId>, Why> /*@ named found @*/
/*@
    ensures
        found matches Ok(selectors) ==> lean::is_ctor(terms.sig(), constructor)
            && lean::selectors_of(terms.sig(), constructor) == selectors@,
@*/ {
    if let Some(Symbol::Constructor { selectors, .. }) = terms.symbol(constructor) {
        let mut names: Vec<NameId> = Vec::new();
        let mut at: usize = 0;
        while at < selectors.len()
        /*@
            invariant
                0 <= at <= selectors@.len(),
                names@ == selectors@.take(at as int),
            decreases selectors@.len() - at,
        @*/
        {
            let Some(selector) = selectors.as_slice().get(at) else {
                return Err(Why::SideConditionFails);
            };
            names.push(*selector);
            at = at.saturating_add(1);
            /*@ proof { assert(names@ =~= selectors@.take(at as int)); } @*/
        }
        /*@ proof { assert(selectors@.take(at as int) =~= selectors@); } @*/
        Ok(names)
    } else {
        Err(Why::ArgumentsDoNotFit)
    }
}

/// The constructor at the head of a term and its arguments, if there is one.
fn constructor_term(terms: &Terms, term: TermId) -> Result<Option<(NameId, Vec<TermId>)>, Why> /*@ named found @*/
/*@
    requires
        terms.well(),
    ensures
        found matches Ok(Some((head, fields))) ==> {
            &&& terms.holds(term)
            &&& lean::is_ctor(terms.sig(), head)
            &&& terms.all_held(fields@)
            &&& terms.tm(term) == Tm::App(Head::Symbol(head), terms.tms(fields@))
        },
@*/ {
    let Node::Call { symbol, args } = terms.node(term)? else {
        return Ok(None);
    };
    if matches!(terms.symbol(*symbol), Some(Symbol::Constructor { .. })) {
        return Ok(Some((*symbol, Terms::list_of(args.as_slice()))));
    }
    Ok(None)
}

fn dt_split(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::dt_split(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    let ghost t = before.tm(*term);
    proof {
        assert(args@[0] == Arg::Term(*term));
        assert(arg_trees(before, args@)[0] == t);
        assert(before.holds(*term));
    }
    @*/
    let sort = terms.sort_of(*term)?;
    let Some(found) = terms.constructors_of(sort) else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let mut constructors: Vec<NameId> = Vec::new();
    let mut at_name: usize = 0;
    while at_name < found.len()
    /*@
        invariant
            0 <= at_name <= found@.len(),
            constructors@ == found@.take(at_name as int),
        decreases found@.len() - at_name,
    @*/
    {
        let Some(name) = found.get(at_name) else {
            return Err(Why::SideConditionFails);
        };
        constructors.push(*name);
        at_name = at_name.saturating_add(1);
        /*@ proof { assert(constructors@ =~= found@.take(at_name as int)); } @*/
    }
    /*@
    let ghost cs = found@;
    proof {
        assert(found@.take(at_name as int) =~= found@);
        before.lemma_constructors_of_a_datatype(sort);
    }
    @*/
    let mut testers: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < constructors.len()
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.well(),
            before.keeps(&*terms),
            before.holds(*term),
            t == before.tm(*term),
            constructors@ == cs,
            0 <= at <= cs.len(),
            testers@.len() == at,
            forall|k: int| 0 <= k < at ==> terms.holds(#[trigger] testers@[k])
                && terms.tm(testers@[k]) == Tm::App(Head::Is(cs[k]), seq![t]),
        decreases cs.len() - at,
    @*/
    {
        /*@ let ghost n = at as int; let ghost mid = *terms; let ghost was = testers@; @*/
        let Some(constructor) = constructors.as_slice().get(at) else {
            return Err(Why::SideConditionFails);
        };
        let one = terms.is_built_by(*constructor, *term)?;
        testers.push(one);
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at implies terms.holds(#[trigger] testers@[k])
                && terms.tm(testers@[k]) == Tm::App(Head::Is(cs[k]), seq![t]) by {
                if k < n {
                    assert(testers@[k] == was[k]);
                    assert(mid.holds(was[k]));
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert(terms.tms(testers@) =~= cs.map_values(|c: NameId| Tm::App(Head::Is(c), seq![t])));
    }
    @*/
    clause_of(terms, testers)
}

fn dt_inst(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::dt_inst(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Is { constructor, of } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (constructor, of) = (*constructor, *of);
    let selectors = selectors_of(terms, constructor)?;
    /*@
    let ghost x = before.tm(of);
    let ghost reads = lean::field_reads(selectors@, x);
    proof {
        before.lemma_held_sorted(left);
        before.lemma_tester_sorted(constructor, of);
    }
    @*/
    let mut fields: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < selectors.len()
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.well(),
            before.keeps(&*terms),
            before.holds(of),
            x == before.tm(of),
            reads == lean::field_reads(selectors@, x),
            0 <= at <= selectors@.len(),
            fields@.len() == at,
            forall|k: int| 0 <= k < at ==> terms.holds(#[trigger] fields@[k]) && terms.tm(fields@[k]) == reads[k],
        decreases selectors@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost mid = *terms;
        let ghost was = fields@;
        @*/
        let one = Terms::list_of(&[of]);
        /*@ proof { assert(mid.tms(one@) =~= seq![x]); assert(one@[0] == of); } @*/
        let Some(selector) = selectors.as_slice().get(at) else {
            return Err(Why::SideConditionFails);
        };
        let field = terms.call(*selector, one)?;
        fields.push(field);
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at implies terms.holds(#[trigger] fields@[k]) && terms.tm(fields@[k]) == reads[k] by {
                if k < n {
                    assert(fields@[k] == was[k]);
                    assert(mid.holds(was[k]));
                }
            }
        }
        @*/
    }
    /*@ let ghost mid = *terms; proof { assert(mid.tms(fields@) =~= reads); } @*/
    let built = terms.call(constructor, fields)?;
    if terms.equals(of, built)? != right {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    Ok(*equality)
}

fn dt_collapse_selector(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::dt_collapse_selector(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*equality));
        assert(terms.holds(*equality));
        terms.lemma_trees_tell_ids();
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Call { symbol, args: read_of } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [selected] = read_of.as_slice() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let selector = *symbol;
    /*@ proof { assert(read_of@[0] == *selected); assert(terms.tms(read_of@)[0] == terms.tm(*selected)); assert(terms.holds(*selected)); } @*/
    let Some((constructor, fields)) = constructor_term(terms, *selected)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let selectors = selectors_of(terms, constructor)?;
    let mut at: usize = 0;
    while at < selectors.len() && !is_name_at(selectors.as_slice(), at, selector)
    /*@
        invariant
            0 <= at <= selectors@.len(),
        decreases selectors@.len() - at,
    @*/
    {
        at = at.saturating_add(1);
    }
    if at == selectors.len() || at >= fields.len() || id_at(fields.as_slice(), at) != right {
        return Err(Why::SideConditionFails);
    }
    /*@
    proof {
        let built = terms.tm(*selected);
        assert(built->App_1 == terms.tms(fields@));
        assert(terms.tms(fields@)[at as int] == terms.tm(fields@[at as int]));
        assert(lean::selectors_of(terms.sig(), constructor)[at as int] == selector);
    }
    @*/
    Ok(*equality)
}

fn dt_collapse_tester(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::dt_collapse_tester(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*equality));
        assert(terms.holds(*equality));
        terms.lemma_trees_tell_ids();
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Is { constructor, of } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some((head, _)) = constructor_term(terms, *of)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if terms.truth(head == *constructor) != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn dt_cons_eq(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::dt_cons_eq(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(before, args@)[0] == before.tm(*equality));
        assert(before.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some((compared_left, compared_right)) = terms.eq_sides(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some((left_head, left_fields)) = constructor_term(terms, compared_left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some((right_head, right_fields)) = constructor_term(terms, compared_right)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if left_head != right_head {
        return Err(Why::SideConditionFails);
    }
    /*@
    let ghost xs = before.tms(left_fields@);
    let ghost ys = before.tms(right_fields@);
    proof {
        before.lemma_held_sorted(compared_left);
        before.lemma_held_sorted(compared_right);
        before.lemma_constructor_call_fits(left_head, xs);
        before.lemma_constructor_call_fits(left_head, ys);
    }
    @*/
    let mut pairs: Vec<TermId> = Vec::new();
    let mut at: usize = 0;
    while at < left_fields.len() && at < right_fields.len()
    /*@
        invariant
            terms.well(),
            before == *old(terms),
            before.well(),
            before.keeps(&*terms),
            before.all_held(left_fields@),
            before.all_held(right_fields@),
            xs == before.tms(left_fields@),
            ys == before.tms(right_fields@),
            left_fields@.len() == right_fields@.len(),
            0 <= at <= left_fields@.len(),
            pairs@.len() == at,
            forall|k: int| 0 <= k < at ==> terms.holds(#[trigger] pairs@[k]) && terms.tm(pairs@[k]) == tm_eq(xs[k], ys[k]),
        decreases left_fields@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost mid = *terms;
        let ghost was = pairs@;
        proof {
            assert(before.holds(left_fields@[n]));
            assert(before.holds(right_fields@[n]));
            assert(xs[n] == before.tm(left_fields@[n]));
            assert(ys[n] == before.tm(right_fields@[n]));
        }
        @*/
        let one = terms.equals(id_at(left_fields.as_slice(), at), id_at(right_fields.as_slice(), at))?;
        pairs.push(one);
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at implies terms.holds(#[trigger] pairs@[k]) && terms.tm(pairs@[k]) == tm_eq(xs[k], ys[k]) by {
                if k < n {
                    assert(pairs@[k] == was[k]);
                    assert(mid.holds(was[k]));
                }
            }
        }
        @*/
    }
    /*@
    proof {
        lemma_equations_between(xs, ys, terms.tms(pairs@));
    }
    @*/
    if and_of(terms, pairs)? != right {
        return Err(Why::SideConditionFails);
    }
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    Ok(*equality)
}

/*@
proof fn lemma_equations_between(xs: Seq<Tm>, ys: Seq<Tm>, eqs: Seq<Tm>)
    requires
        xs.len() == ys.len(),
        eqs.len() == xs.len(),
        forall|i: int| 0 <= i < xs.len() ==> #[trigger] eqs[i] == tm_eq(xs[i], ys[i]),
    ensures
        lean::equations_between(xs, ys) == Some(eqs),
    decreases xs.len(),
{
    if xs.len() > 0 {
        let (a, b, c) = (xs.drop_first(), ys.drop_first(), eqs.drop_first());
        assert forall|i: int| 0 <= i < a.len() implies #[trigger] c[i] == tm_eq(a[i], b[i]) by {
            assert(c[i] == eqs[i + 1]);
            assert(a[i] == xs[i + 1]);
            assert(b[i] == ys[i + 1]);
        }
        lemma_equations_between(a, b, c);
        assert(seq![eqs[0]] + c =~= eqs);
    }
}
@*/

fn dt_cons_eq_clash(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::dt_cons_eq_clash(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*equality));
        assert(terms.holds(*equality));
        terms.lemma_truths();
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some((compared_left, compared_right)) = terms.eq_sides(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if right != FALSE || !are_distinct_values(terms, compared_left, compared_right, terms.depth())? {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

// ---- lemmas ----

fn lemma(terms: &mut Terms, args: &[Arg], context: &Context<'_>) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        vstd::std_specs::btree::key_obeys_cmp_spec::<alloc::string::String>(),
        forall|hash: alloc::string::String| #[trigger] context.lemmas@.contains_key(hash) ==> old(terms).all_held(context.lemmas@[hash]@),
    ensures
        gives(*old(terms), *final(terms), made,
            lean::lemma_step(context.lemmas@.map_values(|facts: Vec<TermId>| old(terms).tms(facts@)), args@)),
@*/ {
    let [Arg::Named(hash)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some(facts) = context.lemmas.get(hash) else {
        return Err(Why::LemmaNotHeld);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Named(*hash));
        assert(context.lemmas@.contains_key(*hash));
    }
    @*/
    let all = and_of(terms, Terms::list_of(facts.as_slice()))?;
    Ok(terms.not(all)?)
}

/*@ } @*/
