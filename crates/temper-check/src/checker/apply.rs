//! The computed rows of the rule table: logic over clauses, equalities, quantifiers and datatypes. Each
//! function is one row, and what the row says is what it does. Any shape it does not expect fails the
//! step.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_step::terms::{FALSE, NameId, Node, Op, Quantifier, Symbol, TRUE, TermId, Terms};

use super::arith::{self, are_distinct_values, index_of, polarity};
use super::table::Computed;
use super::{Arg, Why};

/// What a rule can read of where the step stands, besides its premises and arguments.
pub struct Context<'a> {
    /// The assumptions of the scopes open at this step.
    pub open_assumptions: &'a [TermId],
    /// The facts of each lemma this step may cite, by the text of its hash.
    pub lemmas: &'a BTreeMap<alloc::string::String, Vec<TermId>>,
}

/// The conclusion of a computed rule on these premises and arguments.
pub fn apply_computed(
    terms: &mut Terms,
    rule: Computed,
    premises: &[TermId],
    args: &[Arg],
    context: &Context<'_>,
) -> Result<TermId, Why> {
    match rule {
        Computed::Resolution => resolution(terms, premises, args),
        Computed::ChainMResolution => chain_m_resolution(terms, premises, args),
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
        Computed::Evaluate => arith::evaluate(terms, args),
        Computed::ArithSumUb => arith::arith_sum_ub(terms, premises),
        Computed::ArithMultPos => arith::arith_multiply(terms, args, true),
        Computed::ArithMultNeg => arith::arith_multiply(terms, args, false),
        Computed::ArithPolyNorm => arith::arith_poly_norm(terms, args),
        Computed::ArithPolyNormRel => arith::arith_poly_norm_rel(terms, premises, args),
        Computed::IntTightUb => arith::int_tighten(terms, premises, true),
        Computed::IntTightLb => arith::int_tighten(terms, premises, false),
        Computed::Instantiate => instantiate(terms, premises, args),
        Computed::Skolemize => skolemize(terms, premises),
        Computed::SkolemIntro => skolem_intro(terms, args),
        Computed::AlphaEquiv => alpha_equiv(terms, args),
        Computed::ExistsElim => exists_elim(terms, args),
        Computed::QuantVarElimEq => quant_var_elim_eq(terms, args),
        Computed::QuantMiniscopeAnd => quant_miniscope_and(terms, args),
        Computed::QuantUnusedVars => quant_unused_vars(terms, args),
        Computed::DtSplit => dt_split(terms, args),
        Computed::DtInst => dt_inst(terms, args),
        Computed::DtCollapseSelector => dt_collapse_selector(terms, args),
        Computed::DtCollapseTester => dt_collapse_tester(terms, args),
        Computed::DtConsEq => dt_cons_eq(terms, args),
        Computed::DtConsEqClash => dt_cons_eq_clash(terms, args),
        Computed::Lemma => lemma(terms, args, context),
    }
}

// ---- clauses ----

/*@ verus! { @*/

/*@
use super::lean;
use super::lean::{args_held, arg_tree, arg_trees, gives, may_run};
use temper_step::terms::{Head, Tm, V, free_vars, has_free, sort_of, tm_and, tm_eq, tm_list, tm_not, tm_or, tm_purify};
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
        Ok(literals[0])
    } else {
        Ok(terms.op(Op::Or, literals)?)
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
        if items[at] == literal {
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

fn chain_m_resolution(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(concluded), Arg::List(polarities), Arg::List(pivots)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [first, rest @ ..] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    if rest.len() != polarities.len() || rest.len() != pivots.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    let mut sides = Vec::new();
    for (polarity_term, pivot) in polarities.iter().zip(pivots) {
        sides.push(pivot_sides(terms, *polarity_term, *pivot)?);
    }
    let reading = |terms: &Terms, clause: TermId, pivot: Option<TermId>| {
        if pivot == Some(clause) {
            Ok(alloc::vec![clause])
        } else {
            literals(terms, clause)
        }
    };
    let first_pivot = sides.first().map(|(here, _)| *here);
    let mut result: BTreeSet<TermId> = reading(terms, *first, first_pivot)?.into_iter().collect();
    for (clause, (here, there)) in rest.iter().zip(&sides) {
        result.remove(here);
        let mut added: BTreeSet<TermId> = reading(terms, *clause, Some(*there))?.into_iter().collect();
        added.remove(there);
        result.extend(added);
    }
    // The given clause must hold every literal left, read as a clause or as the one literal it is.
    let held: BTreeSet<TermId> = literals(terms, *concluded)?.into_iter().collect();
    let only_itself = result.len() == 1 && result.contains(concluded);
    if !only_itself && !result.is_subset(&held) {
        return Err(Why::SideConditionFails);
    }
    Ok(*concluded)
}

fn factoring(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> {
    let [clause] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    let mut seen = BTreeSet::new();
    let kept: Vec<TermId> = literals(terms, *clause)?
        .into_iter()
        .filter(|literal| seen.insert(*literal))
        .collect();
    clause_of(terms, kept)
}

fn reordering(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let ([clause], [Arg::Term(reordered)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    let held: BTreeSet<TermId> = literals(terms, *reordered)?.into_iter().collect();
    for literal in literals(terms, *clause)? {
        if !held.contains(&literal) {
            return Err(Why::SideConditionFails);
        }
    }
    Ok(*reordered)
}

fn nth_item(terms: &Terms, list: TermId, op: Op, index: TermId) -> Result<TermId, Why> {
    let items = terms.op_args(list, op)?.ok_or(Why::ArgumentsDoNotFit)?;
    items
        .get(index_of(terms, index)?)
        .copied()
        .ok_or(Why::ArgumentsDoNotFit)
}

fn and_elim(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let ([conjunction], [Arg::Term(index)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    nth_item(terms, *conjunction, Op::And, *index)
}

fn and_intro(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> {
    Ok(terms.op(Op::And, premises.to_vec())?)
}

fn not_or_elim(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let ([negated], [Arg::Term(index)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    let disjunction = terms.negated(*negated)?.ok_or(Why::PremisesDoNotFit)?;
    let item = nth_item(terms, disjunction, Op::Or, *index)?;
    Ok(terms.not(item)?)
}

/// `(not l0) .. (not ln)` for the items of an `and`.
fn each_negated(terms: &mut Terms, conjunction: TermId) -> Result<Vec<TermId>, Why> {
    let items = terms
        .op_args(conjunction, Op::And)?
        .ok_or(Why::PremisesDoNotFit)?
        .to_vec();
    let mut negated = Vec::new();
    for item in items {
        negated.push(terms.not(item)?);
    }
    Ok(negated)
}

fn not_and(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> {
    let [negated] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    let conjunction = terms.negated(*negated)?.ok_or(Why::PremisesDoNotFit)?;
    let items = each_negated(terms, conjunction)?;
    Ok(terms.op(Op::Or, items)?)
}

fn cnf_and_pos(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(conjunction), Arg::Term(index)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let item = nth_item(terms, *conjunction, Op::And, *index)?;
    let negated = terms.not(*conjunction)?;
    Ok(terms.op(Op::Or, alloc::vec![negated, item])?)
}

fn cnf_and_neg(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(conjunction)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let mut items = alloc::vec![*conjunction];
    items.extend(each_negated(terms, *conjunction).map_err(|_| Why::ArgumentsDoNotFit)?);
    Ok(terms.op(Op::Or, items)?)
}

fn cnf_or_pos(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(disjunction)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let items = terms
        .op_args(*disjunction, Op::Or)?
        .ok_or(Why::ArgumentsDoNotFit)?
        .to_vec();
    let mut clause = alloc::vec![terms.not(*disjunction)?];
    clause.extend(items);
    Ok(terms.op(Op::Or, clause)?)
}

fn cnf_or_neg(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(disjunction), Arg::Term(index)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let item = nth_item(terms, *disjunction, Op::Or, *index)?;
    let negated = terms.not(item)?;
    Ok(terms.op(Op::Or, alloc::vec![*disjunction, negated])?)
}

// ---- equalities ----

fn symm(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> {
    let [premise] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    if let Some((left, right)) = terms.eq_sides(*premise)? {
        return Ok(terms.equals(right, left)?);
    }
    let equality = terms.negated(*premise)?.ok_or(Why::PremisesDoNotFit)?;
    let (left, right) = terms.eq_sides(equality)?.ok_or(Why::PremisesDoNotFit)?;
    let turned = terms.equals(right, left)?;
    Ok(terms.not(turned)?)
}

fn trans(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> {
    let [first, rest @ ..] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    let (start, mut end) = terms.eq_sides(*first)?.ok_or(Why::PremisesDoNotFit)?;
    for premise in rest {
        let (left, right) = terms.eq_sides(*premise)?.ok_or(Why::PremisesDoNotFit)?;
        if left != end {
            return Err(Why::SideConditionFails);
        }
        end = right;
    }
    Ok(terms.equals(start, end)?)
}

/// `children` with its last items replaced by the right sides of `premises`, whose left sides they are.
fn with_last_replaced(terms: &Terms, children: &[TermId], premises: &[TermId]) -> Result<Vec<TermId>, Why> {
    let kept = children
        .len()
        .checked_sub(premises.len())
        .ok_or(Why::PremisesDoNotFit)?;
    let mut replaced: Vec<TermId> = children.iter().copied().take(kept).collect();
    for (child, premise) in children.iter().skip(kept).zip(premises) {
        let (left, right) = terms.eq_sides(*premise)?.ok_or(Why::PremisesDoNotFit)?;
        if left != *child {
            return Err(Why::SideConditionFails);
        }
        replaced.push(right);
    }
    Ok(replaced)
}

fn cong(terms: &mut Terms, premises: &[TermId], args: &[Arg], context: &Context<'_>) -> Result<TermId, Why> {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let replaced = match terms.node(*term)?.clone() {
        // An n-ary list has `nary_cong`, and `distinct` compares all its items with each other.
        Node::Op {
            op: Op::And | Op::Or | Op::Add | Op::Mul | Op::Distinct,
            ..
        } => return Err(Why::ArgumentsDoNotFit),
        Node::Op { op, args: children } => {
            let changed = with_last_replaced(terms, &children, premises)?;
            terms.op(op, changed)?
        }
        Node::Call { symbol, args: children } => {
            let changed = with_last_replaced(terms, &children, premises)?;
            terms.call(symbol, changed)?
        }
        Node::Is { constructor, of } => {
            let changed = with_last_replaced(terms, &[of], premises)?;
            let [of] = changed.as_slice() else {
                return Err(Why::PremisesDoNotFit);
            };
            terms.is_built_by(constructor, *of)?
        }
        Node::Quantified { quantifier, vars, body } => {
            // An equality under a binder must hold for every value of its variables, and one that
            // rests on an assumption about a variable holds only for the values that assumption allows.
            for var in &vars {
                for assumption in context.open_assumptions {
                    if terms.is_free_in(*var, *assumption)? {
                        return Err(Why::SideConditionFails);
                    }
                }
            }
            let changed = with_last_replaced(terms, &[body], premises)?;
            let [body] = changed.as_slice() else {
                return Err(Why::PremisesDoNotFit);
            };
            terms.quantified(quantifier, vars, *body)?
        }
        Node::Bool(_) | Node::Int(_) | Node::Var { .. } | Node::Purified { .. } | Node::Witness { .. } => {
            return Err(Why::ArgumentsDoNotFit);
        }
    };
    Ok(terms.equals(*term, replaced)?)
}

fn nary_cong(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Op {
        op: op @ (Op::And | Op::Or | Op::Add | Op::Mul),
        args: children,
    } = terms.node(*term)?.clone()
    else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if premises.len() != children.len() {
        return Err(Why::PremisesDoNotFit);
    }
    let changed = with_last_replaced(terms, &children, premises)?;
    let replaced = terms.op(op, changed)?;
    Ok(terms.equals(*term, replaced)?)
}

fn process_scope(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let ([implication], [Arg::Term(concluded)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    let mut antecedents = Vec::new();
    let mut at = *implication;
    while at != *concluded {
        let Some([antecedent, consequent]) = terms.op_args(at, Op::Implies)? else {
            return Err(Why::SideConditionFails);
        };
        antecedents.push(*antecedent);
        at = *consequent;
    }
    // One antecedent stands for itself; several are an `and`.
    let antecedent = match antecedents.as_slice() {
        [] => return Err(Why::SideConditionFails),
        [only] => *only,
        _ => terms.op(Op::And, antecedents)?,
    };
    if *concluded == FALSE {
        return Ok(terms.not(antecedent)?);
    }
    Ok(terms.op(Op::Implies, alloc::vec![antecedent, *concluded])?)
}

/// A list of one is its item, and a longer list is an `and`.
fn and_of(terms: &mut Terms, items: Vec<TermId>) -> Result<TermId, Why> {
    match items.as_slice() {
        [] => Ok(TRUE),
        [only] => Ok(*only),
        _ => Ok(terms.op(Op::And, items)?),
    }
}

fn distinct_elim(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let items = terms
        .op_args(left, Op::Distinct)?
        .ok_or(Why::ArgumentsDoNotFit)?
        .to_vec();
    let mut pairs = Vec::new();
    for (index, item) in items.iter().enumerate() {
        for other in items.iter().skip(index.saturating_add(1)) {
            let equal = terms.equals(*item, *other)?;
            pairs.push(terms.not(equal)?);
        }
    }
    if and_of(terms, pairs)? != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn distinct_values(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(left), Arg::Term(right)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if !are_distinct_values(terms, *left, *right, DepthLeft::of(RECURSION))? {
        return Err(Why::SideConditionFails);
    }
    let equal = terms.equals(*left, *right)?;
    Ok(terms.not(equal)?)
}

/// A term's items under an associative, idempotent operator with an identity, as a set.
fn flattened(terms: &Terms, term: TermId, op: Op, identity: TermId, depth: DepthLeft) -> Result<BTreeSet<TermId>, Why> {
    if term == identity {
        return Ok(BTreeSet::new());
    }
    let Some(items) = terms.op_args(term, op)? else {
        return Ok(core::iter::once(term).collect());
    };
    let below = depth.deeper()?;
    let mut found = BTreeSet::new();
    for item in items {
        found.extend(flattened(terms, *item, op, identity, below.child())?);
    }
    Ok(found)
}

fn aci_norm(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    for (op, identity) in [(Op::And, TRUE), (Op::Or, FALSE)] {
        if terms.op_args(left, op)?.is_some() || terms.op_args(right, op)?.is_some() {
            let same = flattened(terms, left, op, identity, DepthLeft::of(RECURSION))?
                == flattened(terms, right, op, identity, DepthLeft::of(RECURSION))?;
            return if same {
                Ok(*equality)
            } else {
                Err(Why::SideConditionFails)
            };
        }
    }
    Err(Why::ArgumentsDoNotFit)
}

// ---- quantifiers ----

/// `forall`'s variables and body, if `term` is one.
fn forall_parts(terms: &Terms, term: TermId) -> Result<Option<(Vec<TermId>, TermId)>, Why> {
    if let Node::Quantified {
        quantifier: Quantifier::Forall,
        vars,
        body,
    } = terms.node(term)?
    {
        return Ok(Some((vars.clone(), *body)));
    }
    Ok(None)
}

fn instantiate(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let ([quantified], [Arg::List(values)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    let (vars, body) = forall_parts(terms, *quantified)?.ok_or(Why::PremisesDoNotFit)?;
    if vars.len() != values.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    let mut map = BTreeMap::new();
    for (var, value) in vars.iter().zip(values) {
        if terms.sort_of(*var)? != terms.sort_of(*value)? {
            return Err(Why::ArgumentsDoNotFit);
        }
        map.insert(*var, *value);
    }
    Ok(terms.substitute(body, &map, DepthLeft::of(RECURSION))?)
}

fn skolemize(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> {
    let [premise] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    let quantified = terms.negated(*premise)?.ok_or(Why::PremisesDoNotFit)?;
    let (vars, body) = forall_parts(terms, quantified)?.ok_or(Why::PremisesDoNotFit)?;
    let mut map = BTreeMap::new();
    for (index, var) in vars.iter().enumerate() {
        map.insert(*var, terms.witness(quantified, index)?);
    }
    let negated = terms.not(body)?;
    Ok(terms.substitute(negated, &map, DepthLeft::of(RECURSION))?)
}

fn skolem_intro(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(purified)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Purified { of } = terms.node(*purified)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let of = *of;
    Ok(terms.equals(*purified, of)?)
}

/// `term` with each bound occurrence of the variables in `map` renamed, their binders too. Renaming to
/// a variable bound anywhere inside `term` is refused, so nothing can be captured.
fn renamed(terms: &mut Terms, term: TermId, map: &BTreeMap<TermId, TermId>, depth: DepthLeft) -> Result<TermId, Why> {
    let below = depth.deeper()?;
    let node = terms.node(term)?.clone();
    Ok(match node {
        Node::Bool(_) | Node::Int(_) | Node::Witness { .. } => term,
        Node::Var { .. } => map.get(&term).copied().unwrap_or(term),
        Node::Op { op, args } => {
            let mut changed = Vec::new();
            for arg in args {
                changed.push(renamed(terms, arg, map, below.child())?);
            }
            terms.op(op, changed)?
        }
        Node::Call { symbol, args } => {
            let mut changed = Vec::new();
            for arg in args {
                changed.push(renamed(terms, arg, map, below.child())?);
            }
            terms.call(symbol, changed)?
        }
        Node::Is { constructor, of } => {
            let of = renamed(terms, of, map, below.child())?;
            terms.is_built_by(constructor, of)?
        }
        Node::Purified { of } => {
            let of = renamed(terms, of, map, below.child())?;
            terms.purified(of)?
        }
        Node::Quantified { quantifier, vars, body } => {
            let mut new_vars = Vec::new();
            for var in vars {
                if map.values().any(|target| *target == var) {
                    return Err(Why::SideConditionFails);
                }
                new_vars.push(map.get(&var).copied().unwrap_or(var));
            }
            let body = renamed(terms, body, map, below.child())?;
            terms.quantified(quantifier, new_vars, body)?
        }
    })
}

fn alpha_equiv(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(term), Arg::List(from), Arg::List(to)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if from.len() != to.len() {
        return Err(Why::ArgumentsDoNotFit);
    }
    let mut map = BTreeMap::new();
    let mut targets = BTreeSet::new();
    for (old, new) in from.iter().zip(to) {
        let both_vars = matches!(terms.node(*old)?, Node::Var { .. }) && matches!(terms.node(*new)?, Node::Var { .. });
        if !both_vars || terms.sort_of(*old)? != terms.sort_of(*new)? || !targets.insert(*new) {
            return Err(Why::ArgumentsDoNotFit);
        }
        if map.insert(*old, *new).is_some() {
            return Err(Why::ArgumentsDoNotFit);
        }
        if terms.is_free_in(*old, *term)? || terms.is_free_in(*new, *term)? {
            return Err(Why::SideConditionFails);
        }
    }
    let other = renamed(terms, *term, &map, DepthLeft::of(RECURSION))?;
    Ok(terms.equals(*term, other)?)
}

fn exists_elim(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let Node::Quantified {
        quantifier: Quantifier::Exists,
        vars,
        body,
    } = terms.node(left)?.clone()
    else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let negated_body = terms.not(body)?;
    let forall = terms.quantified(Quantifier::Forall, vars, negated_body)?;
    if terms.not(forall)? != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn quant_var_elim_eq(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let (vars, body) = forall_parts(terms, left)?.ok_or(Why::ArgumentsDoNotFit)?;
    let [var] = vars.as_slice() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (disequality, remaining) = match terms.op_args(body, Op::Or)? {
        Some([first, rest @ ..]) => {
            let rest = rest.to_vec();
            (*first, clause_of(terms, rest)?)
        }
        _ => (body, FALSE),
    };
    let equal = terms.negated(disequality)?.ok_or(Why::SideConditionFails)?;
    let (variable, value) = terms.eq_sides(equal)?.ok_or(Why::SideConditionFails)?;
    if variable != *var || terms.is_free_in(*var, value)? {
        return Err(Why::SideConditionFails);
    }
    let map = BTreeMap::from([(*var, value)]);
    if terms.substitute(remaining, &map, DepthLeft::of(RECURSION))? != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn quant_miniscope_and(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let (vars, body) = forall_parts(terms, left)?.ok_or(Why::ArgumentsDoNotFit)?;
    let items = terms.op_args(body, Op::And)?.ok_or(Why::ArgumentsDoNotFit)?.to_vec();
    let mut parts = Vec::new();
    for item in items {
        parts.push(terms.quantified(Quantifier::Forall, vars.clone(), item)?);
    }
    if terms.op(Op::And, parts)? != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn quant_unused_vars(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let Node::Quantified { quantifier, vars, body } = terms.node(left)?.clone() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let mut used = Vec::new();
    for var in vars {
        if terms.is_free_in(var, body)? {
            used.push(var);
        }
    }
    let expected = if used.is_empty() {
        body
    } else {
        terms.quantified(quantifier, used, body)?
    };
    if expected != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

// ---- datatypes ----

/// A constructor's selectors, by its name.
fn selectors_of(terms: &Terms, constructor: NameId) -> Result<Vec<NameId>, Why> {
    match terms.symbol(constructor) {
        Some(Symbol::Constructor { selectors, .. }) => Ok(selectors.clone()),
        _ => Err(Why::ArgumentsDoNotFit),
    }
}

/// The constructor at the head of a term and its arguments, if there is one.
fn constructor_term(terms: &Terms, term: TermId) -> Result<Option<(NameId, Vec<TermId>)>, Why> {
    if let Node::Call { symbol, args } = terms.node(term)?
        && matches!(terms.symbol(*symbol), Some(Symbol::Constructor { .. }))
    {
        return Ok(Some((*symbol, args.clone())));
    }
    Ok(None)
}

fn dt_split(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let sort = terms.sort_of(*term)?;
    let constructors = terms.constructors_of(sort).ok_or(Why::ArgumentsDoNotFit)?.to_vec();
    let mut testers = Vec::new();
    for constructor in constructors {
        testers.push(terms.is_built_by(constructor, *term)?);
    }
    clause_of(terms, testers)
}

fn dt_inst(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let Node::Is { constructor, of } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (constructor, of) = (*constructor, *of);
    let mut fields = Vec::new();
    for selector in selectors_of(terms, constructor)? {
        fields.push(terms.call(selector, alloc::vec![of])?);
    }
    let built = terms.call(constructor, fields)?;
    if terms.equals(of, built)? != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn dt_collapse_selector(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let Node::Call { symbol, args: selected } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [selected] = selected.as_slice() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let selector = *symbol;
    let (constructor, fields) = constructor_term(terms, *selected)?.ok_or(Why::ArgumentsDoNotFit)?;
    let selectors = selectors_of(terms, constructor)?;
    let at = selectors
        .iter()
        .position(|name| *name == selector)
        .ok_or(Why::SideConditionFails)?;
    if fields.get(at) != Some(&right) {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn dt_collapse_tester(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let Node::Is { constructor, of } = terms.node(left)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (head, _) = constructor_term(terms, *of)?.ok_or(Why::ArgumentsDoNotFit)?;
    if terms.truth(head == *constructor) != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn dt_cons_eq(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let (compared_left, compared_right) = terms.eq_sides(left)?.ok_or(Why::ArgumentsDoNotFit)?;
    let (left_head, left_fields) = constructor_term(terms, compared_left)?.ok_or(Why::ArgumentsDoNotFit)?;
    let (right_head, right_fields) = constructor_term(terms, compared_right)?.ok_or(Why::ArgumentsDoNotFit)?;
    if left_head != right_head {
        return Err(Why::SideConditionFails);
    }
    let mut pairs = Vec::new();
    for (left_field, right_field) in left_fields.iter().zip(&right_fields) {
        pairs.push(terms.equals(*left_field, *right_field)?);
    }
    if and_of(terms, pairs)? != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

fn dt_cons_eq_clash(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    let (compared_left, compared_right) = terms.eq_sides(left)?.ok_or(Why::ArgumentsDoNotFit)?;
    if right != FALSE || !are_distinct_values(terms, compared_left, compared_right, DepthLeft::of(RECURSION))? {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

// ---- lemmas ----

fn lemma(terms: &mut Terms, args: &[Arg], context: &Context<'_>) -> Result<TermId, Why> {
    let [Arg::Named(hash)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let facts = context.lemmas.get(hash).ok_or(Why::LemmaNotHeld)?;
    let all = and_of(terms, facts.clone())?;
    Ok(terms.not(all)?)
}
