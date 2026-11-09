//! The arithmetic of the computed rules: evaluation, polynomial normal form, and the rules over them.
//! Numbers are exact and a number past what `i128` holds is refused, never wrapped.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::limits::{Count, DepthLeft, POLYNOMIAL_TERMS, RECURSION};
use temper_step::terms::{FALSE, INT, NameId, Node, Op, Symbol, TRUE, TermId, Terms};

use super::{Arg, Why};

/*@ use super::lean; @*/
/*@ use super::lean::{arg_trees, args_held, gives, may_run}; @*/
/*@ use temper_step::terms::{Head, Tm, sort_of}; @*/

/*@ verus! { @*/

/// A value `evaluate` can reach.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Bool(bool),
    Int(i128),
}

/*@
impl vstd::std_specs::cmp::PartialEqSpecImpl for Value {
    open spec fn obeys_eq_spec() -> bool { true }
    open spec fn eq_spec(&self, other: &Value) -> bool { *self == *other }
}

/// What Lean's `Literal` this is.
spec fn literal(value: Value) -> lean::Literal {
    match value {
        Value::Bool(b) => lean::Literal::Bool(b),
        Value::Int(n) => lean::Literal::Int(n as int),
    }
}

/// What Lean's `Literal`s these are.
spec fn literals_of_values(values: Seq<Value>) -> Seq<lean::Literal> {
    values.map_values(|value: Value| literal(value))
}

proof fn lemma_worked_out_list(ts: Seq<Tm>, ls: Seq<lean::Literal>)
    requires
        ts.len() == ls.len(),
        forall|i: int| 0 <= i < ts.len() ==> lean::worked_out(#[trigger] ts[i]) == Some(ls[i]),
    ensures
        lean::worked_out_list(ts) == Some(ls),
    decreases ts.len(),
{
    if ts.len() > 0 {
        let (t, l) = (ts.drop_first(), ls.drop_first());
        assert forall|i: int| 0 <= i < t.len() implies lean::worked_out(#[trigger] t[i]) == Some(l[i]) by {
            assert(t[i] == ts[i + 1]);
            assert(l[i] == ls[i + 1]);
        }
        lemma_worked_out_list(t, l);
        assert(lean::worked_out(ts[0]) == Some(ls[0]));
        assert(seq![ls[0]] + l =~= ls);
    }
}

/// `all_true` one further along.
proof fn lemma_all_true_take(ls: Seq<lean::Literal>, n: int)
    requires
        0 <= n < ls.len(),
        lean::all_true(ls.take(n)) is Some,
        ls[n] is Bool,
    ensures
        lean::all_true(ls.take(n + 1)) == Some(lean::all_true(ls.take(n))->0 && ls[n]->Bool_0),
    decreases n,
{
    assert(ls.take(n + 1)[0] == ls[0] || n < 0);
    if n > 0 {
        let rest = ls.drop_first();
        assert(rest.take(n - 1) =~= ls.take(n).drop_first());
        assert(rest.take(n) =~= ls.take(n + 1).drop_first());
        assert(rest[n - 1] == ls[n]);
        assert(ls.take(n)[0] == ls[0]);
        lemma_all_true_take(rest, n - 1);
    } else {
        assert(ls.take(0) =~= Seq::<lean::Literal>::empty());
        assert(ls.take(1).drop_first() =~= Seq::<lean::Literal>::empty());
    }
}

/// `any_true` one further along.
proof fn lemma_any_true_take(ls: Seq<lean::Literal>, n: int)
    requires
        0 <= n < ls.len(),
        lean::any_true(ls.take(n)) is Some,
        ls[n] is Bool,
    ensures
        lean::any_true(ls.take(n + 1)) == Some(lean::any_true(ls.take(n))->0 || ls[n]->Bool_0),
    decreases n,
{
    assert(ls.take(n + 1)[0] == ls[0] || n < 0);
    if n > 0 {
        let rest = ls.drop_first();
        assert(rest.take(n - 1) =~= ls.take(n).drop_first());
        assert(rest.take(n) =~= ls.take(n + 1).drop_first());
        assert(rest[n - 1] == ls[n]);
        assert(ls.take(n)[0] == ls[0]);
        lemma_any_true_take(rest, n - 1);
    } else {
        assert(ls.take(0) =~= Seq::<lean::Literal>::empty());
        assert(ls.take(1).drop_first() =~= Seq::<lean::Literal>::empty());
    }
}

/// `sum_of` one further along.
proof fn lemma_sum_take(ls: Seq<lean::Literal>, n: int)
    requires
        0 <= n < ls.len(),
        lean::sum_of(ls.take(n)) is Some,
        ls[n] is Int,
    ensures
        lean::sum_of(ls.take(n + 1)) == Some(lean::sum_of(ls.take(n))->0 + ls[n]->Int_0),
    decreases n,
{
    assert(ls.take(n + 1)[0] == ls[0] || n < 0);
    if n > 0 {
        let rest = ls.drop_first();
        assert(rest.take(n - 1) =~= ls.take(n).drop_first());
        assert(rest.take(n) =~= ls.take(n + 1).drop_first());
        assert(rest[n - 1] == ls[n]);
        assert(ls.take(n)[0] == ls[0]);
        lemma_sum_take(rest, n - 1);
    } else {
        assert(ls.take(0) =~= Seq::<lean::Literal>::empty());
        assert(ls.take(1).drop_first() =~= Seq::<lean::Literal>::empty());
    }
}

/// `product_of` one further along.
proof fn lemma_product_take(ls: Seq<lean::Literal>, n: int)
    requires
        0 <= n < ls.len(),
        lean::product_of(ls.take(n)) is Some,
        ls[n] is Int,
    ensures
        lean::product_of(ls.take(n + 1)) == Some(lean::product_of(ls.take(n))->0 * ls[n]->Int_0),
    decreases n,
{
    assert(ls.take(n + 1)[0] == ls[0] || n < 0);
    if n > 0 {
        let rest = ls.drop_first();
        assert(rest.take(n - 1) =~= ls.take(n).drop_first());
        assert(rest.take(n) =~= ls.take(n + 1).drop_first());
        assert(rest[n - 1] == ls[n]);
        assert(ls.take(n)[0] == ls[0]);
        lemma_product_take(rest, n - 1);
        let (a, b, c) = (ls[0]->Int_0, lean::product_of(rest.take(n - 1))->0, ls[n]->Int_0);
        assert(a * (b * c) == (a * b) * c) by (nonlinear_arith);
    } else {
        assert(ls.take(0) =~= Seq::<lean::Literal>::empty());
        assert(ls.take(1).drop_first() =~= Seq::<lean::Literal>::empty());
        assert(ls[0]->Int_0 * 1 == 1 * ls[0]->Int_0) by (nonlinear_arith);
    }
}
@*/

fn truth(value: Value) -> Result<bool, Why> /*@ named read @*/
/*@ ensures read matches Ok(b) ==> value == Value::Bool(b), @*/ {
    match value {
        Value::Bool(truth) => Ok(truth),
        Value::Int(_) => Err(Why::SideConditionFails),
    }
}

fn number(value: Value) -> Result<i128, Why> /*@ named read @*/
/*@ ensures read matches Ok(n) ==> value == Value::Int(n), @*/ {
    match value {
        Value::Int(number) => Ok(number),
        Value::Bool(_) => Err(Why::SideConditionFails),
    }
}

/// Every one of these values is true, and each is a truth value.
fn all_true(values: &[Value]) -> Result<bool, Why> /*@ named read @*/
/*@
    ensures
        read matches Ok(b) ==> lean::all_true(literals_of_values(values@)) == Some(b),
@*/ {
    /*@ let ghost ls = literals_of_values(values@); proof { assert(ls.take(0) =~= Seq::<lean::Literal>::empty()); } @*/
    let mut all = true;
    let mut at: usize = 0;
    while at < values.len()
    /*@
        invariant
            ls == literals_of_values(values@),
            0 <= at <= values@.len(),
            lean::all_true(ls.take(at as int)) == Some(all),
        decreases values@.len() - at,
    @*/
    {
        let value = truth(values[at])?;
        /*@ proof { assert(ls[at as int] == literal(values@[at as int])); lemma_all_true_take(ls, at as int); } @*/
        all = all && value;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(ls.take(at as int) =~= ls); } @*/
    Ok(all)
}

/// One of these values is true, and each is a truth value.
fn any_true(values: &[Value]) -> Result<bool, Why> /*@ named read @*/
/*@
    ensures
        read matches Ok(b) ==> lean::any_true(literals_of_values(values@)) == Some(b),
@*/ {
    /*@ let ghost ls = literals_of_values(values@); proof { assert(ls.take(0) =~= Seq::<lean::Literal>::empty()); } @*/
    let mut any = false;
    let mut at: usize = 0;
    while at < values.len()
    /*@
        invariant
            ls == literals_of_values(values@),
            0 <= at <= values@.len(),
            lean::any_true(ls.take(at as int)) == Some(any),
        decreases values@.len() - at,
    @*/
    {
        let value = truth(values[at])?;
        /*@ proof { assert(ls[at as int] == literal(values@[at as int])); lemma_any_true_take(ls, at as int); } @*/
        any = any || value;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(ls.take(at as int) =~= ls); } @*/
    Ok(any)
}

fn sum(values: &[Value]) -> Result<i128, Why> /*@ named read @*/
/*@
    ensures
        read matches Ok(n) ==> lean::sum_of(literals_of_values(values@)) == Some(n as int),
@*/ {
    /*@ let ghost ls = literals_of_values(values@); proof { assert(ls.take(0) =~= Seq::<lean::Literal>::empty()); } @*/
    let mut total: i128 = 0;
    let mut at: usize = 0;
    while at < values.len()
    /*@
        invariant
            ls == literals_of_values(values@),
            0 <= at <= values@.len(),
            lean::sum_of(ls.take(at as int)) == Some(total as int),
        decreases values@.len() - at,
    @*/
    {
        let value = number(values[at])?;
        /*@ proof { assert(ls[at as int] == literal(values@[at as int])); lemma_sum_take(ls, at as int); } @*/
        let Some(next) = total.checked_add(value) else {
            return Err(Why::NumberTooLarge);
        };
        total = next;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(ls.take(at as int) =~= ls); } @*/
    Ok(total)
}

fn product(values: &[Value]) -> Result<i128, Why> /*@ named read @*/
/*@
    ensures
        read matches Ok(n) ==> lean::product_of(literals_of_values(values@)) == Some(n as int),
@*/ {
    /*@ let ghost ls = literals_of_values(values@); proof { assert(ls.take(0) =~= Seq::<lean::Literal>::empty()); } @*/
    let mut total: i128 = 1;
    let mut at: usize = 0;
    while at < values.len()
    /*@
        invariant
            ls == literals_of_values(values@),
            0 <= at <= values@.len(),
            lean::product_of(ls.take(at as int)) == Some(total as int),
        decreases values@.len() - at,
    @*/
    {
        let value = number(values[at])?;
        /*@ proof { assert(ls[at as int] == literal(values@[at as int])); lemma_product_take(ls, at as int); } @*/
        let Some(next) = total.checked_mul(value) else {
            return Err(Why::NumberTooLarge);
        };
        total = next;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(ls.take(at as int) =~= ls); } @*/
    Ok(total)
}

/// The value of a term that holds only literals. Anything else fails the rule.
fn evaluate_term(terms: &Terms, term: TermId, depth: DepthLeft) -> Result<Value, Why> /*@ named worked @*/
/*@
    requires
        terms.well(),
    ensures
        worked matches Ok(value) ==> terms.holds(term) && lean::worked_out(terms.tm(term)) == Some(literal(value)),
    decreases
        depth.levels(),
@*/ {
    let (op, args) = match terms.node(term)? {
        Node::Bool(value) => return Ok(Value::Bool(*value)),
        Node::Int(value) => return Ok(Value::Int(*value)),
        Node::Op { op, args } => (*op, args),
        Node::Var { .. }
        | Node::Call { .. }
        | Node::Is { .. }
        | Node::Quantified { .. }
        | Node::Purified { .. }
        | Node::Witness { .. } => return Err(Why::SideConditionFails),
    };
    let below = depth.deeper()?;
    /*@ let ghost ts = terms.tms(args@); @*/
    // `ite` takes only the branch its condition names, as the rule's meaning does.
    if op == Op::Ite {
        let [condition, then, otherwise] = args.as_slice() else {
            return Err(Why::SideConditionFails);
        };
        /*@
        proof {
            assert(ts[0] == terms.tm(*condition));
            assert(ts[1] == terms.tm(*then));
            assert(ts[2] == terms.tm(*otherwise));
        }
        @*/
        let chosen = if truth(evaluate_term(terms, *condition, below.child())?)? {
            then
        } else {
            otherwise
        };
        return evaluate_term(terms, *chosen, below.child());
    }
    let mut values: Vec<Value> = Vec::new();
    let mut at: usize = 0;
    while at < args.len()
    /*@
        invariant
            terms.well(),
            terms.all_held(args@),
            ts == terms.tms(args@),
            below.levels() < depth.levels(),
            0 <= at <= args@.len(),
            values@.len() == at,
            forall|k: int| 0 <= k < at ==> lean::worked_out(ts[k]) == Some(literal(#[trigger] values@[k])),
        decreases args@.len() - at,
    @*/
    {
        /*@ proof { assert(ts[at as int] == terms.tm(args@[at as int])); } @*/
        let value = evaluate_term(terms, args[at], below.child())?;
        values.push(value);
        at = at.saturating_add(1);
    }
    /*@
    let ghost ls = literals_of_values(values@);
    proof {
        assert forall|i: int| 0 <= i < ts.len() implies lean::worked_out(#[trigger] ts[i]) == Some(ls[i]) by {
            assert(ls[i] == literal(values@[i]));
        }
        lemma_worked_out_list(ts, ls);
        assert(terms.tm(term) == Tm::App(Head::Op(op), ts));
    }
    @*/
    let result = match op {
        Op::Not => {
            let [value] = values.as_slice() else {
                return Err(Why::SideConditionFails);
            };
            /*@ proof { assert(ls[0] == literal(*value)); } @*/
            Value::Bool(!truth(*value)?)
        }
        Op::And => Value::Bool(all_true(values.as_slice())?),
        Op::Or => Value::Bool(any_true(values.as_slice())?),
        Op::Implies => {
            let [left, right] = values.as_slice() else {
                return Err(Why::SideConditionFails);
            };
            /*@ proof { assert(ls[0] == literal(*left)); assert(ls[1] == literal(*right)); } @*/
            let left = truth(*left)?;
            let right = truth(*right)?;
            Value::Bool(!left || right)
        }
        Op::Xor => {
            let [left, right] = values.as_slice() else {
                return Err(Why::SideConditionFails);
            };
            /*@ proof { assert(ls[0] == literal(*left)); assert(ls[1] == literal(*right)); } @*/
            Value::Bool(truth(*left)? != truth(*right)?)
        }
        Op::Eq => {
            let [left, right] = values.as_slice() else {
                return Err(Why::SideConditionFails);
            };
            /*@ proof { assert(ls[0] == literal(*left)); assert(ls[1] == literal(*right)); } @*/
            Value::Bool(*left == *right)
        }
        Op::Add => Value::Int(sum(values.as_slice())?),
        Op::Mul => Value::Int(product(values.as_slice())?),
        Op::Neg => {
            let [value] = values.as_slice() else {
                return Err(Why::SideConditionFails);
            };
            /*@ proof { assert(ls[0] == literal(*value)); } @*/
            let Some(negative) = 0_i128.checked_sub(number(*value)?) else {
                return Err(Why::NumberTooLarge);
            };
            Value::Int(negative)
        }
        Op::Sub => {
            let [left, right] = values.as_slice() else {
                return Err(Why::SideConditionFails);
            };
            /*@ proof { assert(ls[0] == literal(*left)); assert(ls[1] == literal(*right)); } @*/
            let Some(difference) = number(*left)?.checked_sub(number(*right)?) else {
                return Err(Why::NumberTooLarge);
            };
            Value::Int(difference)
        }
        Op::Lt | Op::Le | Op::Gt | Op::Ge => {
            let [left, right] = values.as_slice() else {
                return Err(Why::SideConditionFails);
            };
            /*@ proof { assert(ls[0] == literal(*left)); assert(ls[1] == literal(*right)); } @*/
            let left = number(*left)?;
            let right = number(*right)?;
            Value::Bool(match op {
                Op::Lt => left < right,
                Op::Le => left <= right,
                Op::Gt => left > right,
                Op::Ge => left >= right,
                Op::Not
                | Op::And
                | Op::Or
                | Op::Implies
                | Op::Xor
                | Op::Eq
                | Op::Distinct
                | Op::Ite
                | Op::Add
                | Op::Sub
                | Op::Neg
                | Op::Mul
                | Op::Select
                | Op::Store => return Err(Why::SideConditionFails),
            })
        }
        Op::Distinct | Op::Ite | Op::Select | Op::Store => return Err(Why::SideConditionFails),
    };
    /*@
    proof {
        assert(lean::literals_applied(Head::Op(op), ls) == Some(literal(result)));
        assert(lean::worked_out(terms.tm(term)) == lean::literals_applied(Head::Op(op), ls));
    }
    @*/
    Ok(result)
}

/// `evaluate`: (= t v), where t evaluates to the literal v.
pub fn evaluate(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::evaluate(arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*term));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*term));
        assert(terms.holds(*term));
    }
    @*/
    let value = match evaluate_term(terms, *term, terms.depth())? {
        Value::Bool(value) => terms.truth(value),
        Value::Int(value) => terms.int(value),
    };
    Ok(terms.equals(*term, value)?)
}

/*@ } @*/

/// A sum of monomials: each is its atoms, sorted, with a coefficient that is not zero.
type Polynomial = BTreeMap<Vec<TermId>, i128>;

fn add_monomial(polynomial: &mut Polynomial, atoms: Vec<TermId>, coefficient: i128) -> Result<(), Why> {
    let total = match polynomial.get(&atoms) {
        Some(existing) => existing.checked_add(coefficient).ok_or(Why::NumberTooLarge)?,
        None => coefficient,
    };
    if total == 0 {
        polynomial.remove(&atoms);
    } else {
        polynomial.insert(atoms, total);
    }
    POLYNOMIAL_TERMS.within(Count(u64::try_from(polynomial.len()).unwrap_or(u64::MAX)))?;
    Ok(())
}

fn multiply(left: &Polynomial, right: &Polynomial) -> Result<Polynomial, Why> {
    let mut product = Polynomial::new();
    for (left_atoms, left_coefficient) in left {
        for (right_atoms, right_coefficient) in right {
            let mut atoms = left_atoms.clone();
            atoms.extend_from_slice(right_atoms);
            atoms.sort_unstable();
            let coefficient = left_coefficient
                .checked_mul(*right_coefficient)
                .ok_or(Why::NumberTooLarge)?;
            add_monomial(&mut product, atoms, coefficient)?;
        }
    }
    Ok(product)
}

/// A term's polynomial normal form. Anything not arithmetic is an atom, whatever is inside it.
fn normal_form(terms: &Terms, term: TermId, depth: DepthLeft) -> Result<Polynomial, Why> {
    let mut polynomial = Polynomial::new();
    match terms.node(term)? {
        Node::Int(value) => add_monomial(&mut polynomial, Vec::new(), *value)?,
        Node::Op {
            op: Op::Add | Op::Sub | Op::Mul | Op::Neg,
            args,
        } => {
            let below = depth.deeper()?;
            let Node::Op { op, .. } = terms.node(term)? else {
                return Err(Why::SideConditionFails);
            };
            let mut parts = Vec::new();
            for arg in args {
                parts.push(normal_form(terms, *arg, below.child())?);
            }
            match (op, parts.as_slice()) {
                (Op::Neg, [part]) => {
                    for (atoms, coefficient) in part {
                        let negative = coefficient.checked_neg().ok_or(Why::NumberTooLarge)?;
                        add_monomial(&mut polynomial, atoms.clone(), negative)?;
                    }
                }
                (Op::Sub, [left, right]) => {
                    for (atoms, coefficient) in left {
                        add_monomial(&mut polynomial, atoms.clone(), *coefficient)?;
                    }
                    for (atoms, coefficient) in right {
                        let negative = coefficient.checked_neg().ok_or(Why::NumberTooLarge)?;
                        add_monomial(&mut polynomial, atoms.clone(), negative)?;
                    }
                }
                (Op::Add, parts) => {
                    for part in parts {
                        for (atoms, coefficient) in part {
                            add_monomial(&mut polynomial, atoms.clone(), *coefficient)?;
                        }
                    }
                }
                (Op::Mul, parts) => {
                    add_monomial(&mut polynomial, Vec::new(), 1)?;
                    for part in parts {
                        polynomial = multiply(&polynomial, part)?;
                    }
                }
                _ => return Err(Why::SideConditionFails),
            }
        }
        Node::Bool(_)
        | Node::Var { .. }
        | Node::Op { .. }
        | Node::Call { .. }
        | Node::Is { .. }
        | Node::Quantified { .. }
        | Node::Purified { .. }
        | Node::Witness { .. } => add_monomial(&mut polynomial, alloc::vec![term], 1)?,
    }
    Ok(polynomial)
}

/// `arith_poly_norm`: (= a b) for integer terms with one normal form.
pub fn arith_poly_norm(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
    if terms.sort_of(left)? != INT {
        return Err(Why::ArgumentsDoNotFit);
    }
    let left = normal_form(terms, left, DepthLeft::of(RECURSION))?;
    let right = normal_form(terms, right, DepthLeft::of(RECURSION))?;
    if left != right {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

/*@ verus! { @*/

/*@
/// A bound that stands where one more of a chain of bounds stands.
proof fn lemma_bounds_unfold(ps: Seq<Tm>, n: int)
    requires
        0 <= n < ps.len(),
    ensures
        ps.skip(n)[0] == ps[n],
        ps.skip(n).drop_first() == ps.skip(n + 1),
{
    assert(ps.skip(n).drop_first() =~= ps.skip(n + 1));
}
@*/

/// `arith_sum_ub`: premises added side by side.
pub fn arith_sum_ub(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::arith_sum_ub(old(terms).tms(premises@))),
@*/ {
    /*@
    let ghost before = *terms;
    let ghost ps = before.tms(premises@);
    proof { assert(ps.skip(0) =~= ps); }
    @*/
    let mut lefts: Vec<TermId> = Vec::new();
    let mut rights: Vec<TermId> = Vec::new();
    let mut strict = false;
    let mut at: usize = 0;
    while at < premises.len()
    /*@
        invariant
            terms.well(),
            *terms == before,
            before == *old(terms),
            before.all_held(premises@),
            ps == before.tms(premises@),
            0 <= at <= premises@.len(),
            before.all_held(lefts@),
            before.all_held(rights@),
            match lean::sum_of_bounds(ps.skip(at as int)) {
                Some((s, ls, rs)) => lean::sum_of_bounds(ps) == Some((strict || s, before.tms(lefts@) + ls, before.tms(rights@) + rs)),
                None => lean::sum_of_bounds(ps) is None,
            },
        decreases premises@.len() - at,
    @*/
    {
        /*@ let ghost n = at as int; proof { assert(ps[n] == before.tm(premises@[n])); lemma_bounds_unfold(ps, n); } @*/
        let Node::Op { op, args } = terms.node(premises[at])? else {
            return Err(Why::PremisesDoNotFit);
        };
        let [left, right] = args.as_slice() else {
            return Err(Why::PremisesDoNotFit);
        };
        /*@
        let ghost (was_lefts, was_rights, was_strict) = (lefts@, rights@, strict);
        proof {
            assert(before.tms(args@)[0] == before.tm(*left));
            assert(before.tms(args@)[1] == before.tm(*right));
            assert(args@[0] == *left);
            assert(args@[1] == *right);
        }
        @*/
        if *op == Op::Lt {
            strict = true;
        } else if !(*op == Op::Le || *op == Op::Eq) {
            return Err(Why::PremisesDoNotFit);
        }
        if terms.sort_of(*left)? != INT {
            return Err(Why::PremisesDoNotFit);
        }
        lefts.push(*left);
        rights.push(*right);
        at = at.saturating_add(1);
        /*@
        proof {
            let (a, b) = (before.tm(*left), before.tm(*right));
            assert(ps[n]->App_1 == before.tms(args@));
            assert(before.tms(lefts@) =~= before.tms(was_lefts).push(a));
            assert(before.tms(rights@) =~= before.tms(was_rights).push(b));
            assert forall|i: int| 0 <= i < lefts@.len() implies before.holds(#[trigger] lefts@[i]) by {
                if i < was_lefts.len() {
                    assert(lefts@[i] == was_lefts[i]);
                }
            }
            assert forall|i: int| 0 <= i < rights@.len() implies before.holds(#[trigger] rights@[i]) by {
                if i < was_rights.len() {
                    assert(rights@[i] == was_rights[i]);
                }
            }
            if lean::sum_of_bounds(ps.skip(n + 1)) is Some {
                let (s, ls, rs) = lean::sum_of_bounds(ps.skip(n + 1))->0;
                assert(before.tms(was_lefts) + (seq![a] + ls) =~= before.tms(lefts@) + ls);
                assert(before.tms(was_rights) + (seq![b] + rs) =~= before.tms(rights@) + rs);
            }
        }
        @*/
    }
    /*@
    proof {
        assert(ps.skip(at as int) =~= Seq::<Tm>::empty());
        assert(before.tms(lefts@) + Seq::<Tm>::empty() =~= before.tms(lefts@));
        assert(before.tms(rights@) + Seq::<Tm>::empty() =~= before.tms(rights@));
    }
    @*/
    /*@ let ghost (left_list, right_list) = (lefts@, rights@); @*/
    let left = terms.op(Op::Add, lefts)?;
    /*@ let ghost after_left = *terms; proof { before.lemma_tms_kept(&after_left, right_list); } @*/
    let right = terms.op(Op::Add, rights)?;
    let relation = if strict { Op::Lt } else { Op::Le };
    let parts = Terms::list_of(&[left, right]);
    /*@
    proof {
        assert(terms.tms(parts@) =~= seq![terms.tm(left), terms.tm(right)]);
        assert(parts@[0] == left);
        assert(parts@[1] == right);
        assert(terms.tm(left) == after_left.tm(left));
        assert(terms.tm(left) == lean::tm_add(before.tms(left_list)));
        assert(terms.tm(right) == lean::tm_add(before.tms(right_list)));
    }
    @*/
    Ok(terms.op(relation, parts)?)
}

/// `arith_mult_pos` and `arith_mult_neg`: an integer relation, both sides multiplied by `m`.
pub fn arith_multiply(terms: &mut Terms, args: &[Arg], positive: bool) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::arith_mult(positive, arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(scale), Arg::Term(relation)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(args@[0] == Arg::Term(*scale));
        assert(args@[1] == Arg::Term(*relation));
        assert(arg_trees(before, args@)[0] == before.tm(*scale));
        assert(arg_trees(before, args@)[1] == before.tm(*relation));
        assert(before.holds(*scale));
    }
    @*/
    let Node::Op { op, args: sides } = terms.node(*relation)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let op = *op;
    let [left, right] = sides.as_slice() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (left, right) = (*left, *right);
    /*@
    proof {
        assert(before.tms(sides@)[0] == before.tm(left));
        assert(before.tms(sides@)[1] == before.tm(right));
        assert(sides@[0] == left);
        assert(sides@[1] == right);
    }
    @*/
    let turned = match op {
        Op::Eq => Op::Eq,
        Op::Lt => {
            if positive {
                Op::Lt
            } else {
                Op::Gt
            }
        }
        Op::Le => {
            if positive {
                Op::Le
            } else {
                Op::Ge
            }
        }
        Op::Gt => {
            if positive {
                Op::Gt
            } else {
                Op::Lt
            }
        }
        Op::Ge => {
            if positive {
                Op::Ge
            } else {
                Op::Le
            }
        }
        Op::Not
        | Op::And
        | Op::Or
        | Op::Implies
        | Op::Xor
        | Op::Distinct
        | Op::Ite
        | Op::Add
        | Op::Sub
        | Op::Neg
        | Op::Mul
        | Op::Select
        | Op::Store => return Err(Why::ArgumentsDoNotFit),
    };
    if terms.sort_of(left)? != INT {
        return Err(Why::ArgumentsDoNotFit);
    }
    let zero = terms.int(0);
    let sign = if positive { Op::Gt } else { Op::Lt };
    let sign_parts = Terms::list_of(&[*scale, zero]);
    /*@ proof { assert(terms.tms(sign_parts@) =~= seq![before.tm(*scale), Tm::Int(0)]); assert(sign_parts@[0] == *scale); assert(sign_parts@[1] == zero); } @*/
    let sign = terms.op(sign, sign_parts)?;
    let condition_parts = Terms::list_of(&[sign, *relation]);
    /*@ proof { assert(terms.tms(condition_parts@) =~= seq![terms.tm(sign), before.tm(*relation)]); assert(condition_parts@[0] == sign); assert(condition_parts@[1] == *relation); } @*/
    let condition = terms.op(Op::And, condition_parts)?;
    let left_parts = Terms::list_of(&[*scale, left]);
    /*@ proof { assert(terms.tms(left_parts@) =~= seq![before.tm(*scale), before.tm(left)]); assert(left_parts@[0] == *scale); assert(left_parts@[1] == left); } @*/
    let left = terms.op(Op::Mul, left_parts)?;
    let right_parts = Terms::list_of(&[*scale, right]);
    /*@ proof { assert(terms.tms(right_parts@) =~= seq![before.tm(*scale), before.tm(right)]); assert(right_parts@[0] == *scale); assert(right_parts@[1] == right); } @*/
    let right = terms.op(Op::Mul, right_parts)?;
    let result_parts = Terms::list_of(&[left, right]);
    /*@ proof { assert(terms.tms(result_parts@) =~= seq![terms.tm(left), terms.tm(right)]); assert(result_parts@[0] == left); assert(result_parts@[1] == right); } @*/
    let result = terms.op(turned, result_parts)?;
    let whole = Terms::list_of(&[condition, result]);
    /*@ proof { assert(terms.tms(whole@) =~= seq![terms.tm(condition), terms.tm(result)]); assert(whole@[0] == condition); assert(whole@[1] == result); } @*/
    Ok(terms.op(Op::Implies, whole)?)
}

/// `int_tight_ub` and `int_tight_lb`: over integers, `(< s c)` is `(<= s (c - 1))`, and `(> s c)` is
/// `(>= s (c + 1))`.
pub fn int_tighten(terms: &mut Terms, premises: &[TermId], upper: bool) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::int_tight(upper, old(terms).tms(premises@))),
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
    let from = if upper { Op::Lt } else { Op::Gt };
    let Some(sides) = terms.op_args(*premise, from)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let [left, right] = sides else {
        return Err(Why::PremisesDoNotFit);
    };
    let (left, right) = (*left, *right);
    /*@
    proof {
        assert(before.tms(sides@)[0] == before.tm(left));
        assert(before.tms(sides@)[1] == before.tm(right));
        assert(sides@[0] == left);
        assert(sides@[1] == right);
    }
    @*/
    let Node::Int(bound) = terms.node(right)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let tightened = if upper {
        bound.checked_sub(1)
    } else {
        bound.checked_add(1)
    };
    let Some(tightened) = tightened else {
        return Err(Why::NumberTooLarge);
    };
    let bound = terms.int(tightened);
    let relation = if upper { Op::Le } else { Op::Ge };
    let parts = Terms::list_of(&[left, bound]);
    /*@ proof { assert(terms.tms(parts@) =~= seq![before.tm(left), Tm::Int(tightened as int)]); assert(parts@[0] == left); assert(parts@[1] == bound); } @*/
    Ok(terms.op(relation, parts)?)
}

/// A non-zero literal, and the difference it scales, read from `(* c (- x y))`.
fn scaled_difference(terms: &Terms, term: TermId) -> Result<(i128, TermId, TermId), Why> /*@ named read @*/
/*@
    requires
        terms.well(),
    ensures
        read matches Ok((scale, left, right)) ==> {
            &&& terms.holds(term)
            &&& terms.holds(left)
            &&& terms.holds(right)
            &&& lean::scaled_difference(terms.tm(term)) == Some((scale as int, terms.tm(left), terms.tm(right)))
            &&& exists|difference: TermId| #[trigger] terms.holds(difference) && terms.tm(difference) == Tm::App(Head::Op(Op::Sub), seq![terms.tm(left), terms.tm(right)])
        },
@*/ {
    let Some(args) = terms.op_args(term, Op::Mul)? else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@ let ghost ts = terms.tms(args@); @*/
    let (scale, difference) = match args {
        [scale, difference] => {
            /*@ proof { assert(args@[0] == *scale); assert(args@[1] == *difference); } @*/
            (*scale, *difference)
        }
        [scale, difference, one] => {
            /*@ proof { assert(args@[0] == *scale); assert(args@[1] == *difference); assert(args@[2] == *one); assert(ts[2] == terms.tm(*one)); assert(terms.holds(*one)); } @*/
            if !matches!(terms.node(*one)?, Node::Int(1)) {
                return Err(Why::PremisesDoNotFit);
            }
            (*scale, *difference)
        }
        _ => return Err(Why::PremisesDoNotFit),
    };
    /*@ proof { assert(ts[0] == terms.tm(scale)); assert(ts[1] == terms.tm(difference)); assert(terms.holds(scale)); assert(terms.holds(difference)); } @*/
    let Node::Int(scale) = terms.node(scale)? else {
        return Err(Why::PremisesDoNotFit);
    };
    if *scale == 0 {
        return Err(Why::SideConditionFails);
    }
    let Some(sides) = terms.op_args(difference, Op::Sub)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let [left, right] = sides else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    proof {
        assert(sides@[0] == *left);
        assert(sides@[1] == *right);
        assert(terms.tms(sides@) =~= seq![terms.tm(*left), terms.tm(*right)]);
        assert(terms.holds(*left));
        assert(terms.holds(*right));
    }
    @*/
    Ok((*scale, *left, *right))
}

/// `arith_poly_norm_rel`: a relation between two differences, one a scale of the other.
pub fn arith_poly_norm_rel(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), premises@, args@),
    ensures
        gives(*old(terms), *final(terms), made,
            lean::arith_poly_norm_rel(old(terms).sig(), old(terms).tms(premises@), arg_trees(*old(terms), args@))),
@*/ {
    let ([premise], [Arg::Term(equality)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    proof {
        assert(terms.holds(premises@[0]));
        assert(terms.tms(premises@)[0] == terms.tm(*premise));
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*equality));
    }
    @*/
    let Some((scaled_left, scaled_right)) = terms.eq_sides(*premise)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let (left_scale, x1, x2) = scaled_difference(terms, scaled_left)?;
    let (right_scale, y1, y2) = scaled_difference(terms, scaled_right)?;
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (
        Node::Op { op, args: left_args },
        Node::Op {
            op: same,
            args: right_args,
        },
    ) = (terms.node(left)?, terms.node(right)?)
    else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let needs_one_sign = matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge);
    if !needs_one_sign && *op != Op::Eq {
        return Err(Why::ArgumentsDoNotFit);
    }
    if op != same || (needs_one_sign && (left_scale > 0) != (right_scale > 0)) {
        return Err(Why::SideConditionFails);
    }
    let ([x1_read, x2_read], [y1_read, y2_read]) = (left_args.as_slice(), right_args.as_slice()) else {
        return Err(Why::SideConditionFails);
    };
    if *x1_read != x1 || *x2_read != x2 || *y1_read != y1 || *y2_read != y2 {
        return Err(Why::SideConditionFails);
    }
    /*@
    proof {
        assert(left_args@[0] == x1);
        assert(left_args@[1] == x2);
        assert(right_args@[0] == y1);
        assert(right_args@[1] == y2);
        assert(terms.tms(left_args@) =~= seq![terms.tm(x1), terms.tm(x2)]);
        assert(terms.tms(right_args@) =~= seq![terms.tm(y1), terms.tm(y2)]);
        lemma_difference_of_ints(*terms, x1, x2);
        lemma_difference_of_ints(*terms, y1, y2);
    }
    @*/
    Ok(*equality)
}

/*@
/// The sides of a held difference are integers.
proof fn lemma_difference_of_ints(terms: Terms, left: TermId, right: TermId)
    requires
        terms.well(),
        exists|difference: TermId| #[trigger] terms.holds(difference) && terms.tm(difference) == Tm::App(Head::Op(Op::Sub), seq![terms.tm(left), terms.tm(right)]),
    ensures
        sort_of(terms.sig(), terms.tm(left)) == Some(temper_step::terms::INT),
        sort_of(terms.sig(), terms.tm(right)) == Some(temper_step::terms::INT),
{
    let difference = choose|difference: TermId| #[trigger] terms.holds(difference) && terms.tm(difference) == Tm::App(Head::Op(Op::Sub), seq![terms.tm(left), terms.tm(right)]);
    terms.lemma_held_sorted(difference);
    let ts = seq![terms.tm(left), terms.tm(right)];
    temper_step::terms::lemma_parts_sorted(terms.sig(), Head::Op(Op::Sub), ts);
    assert(ts[0] == terms.tm(left));
    assert(ts[1] == terms.tm(right));
    let tys = temper_step::terms::sorts_of(terms.sig(), ts)->0;
    assert(tys =~= seq![temper_step::terms::INT, temper_step::terms::INT]);
    assert(tys[0] == temper_step::terms::INT);
    assert(tys[1] == temper_step::terms::INT);
}
@*/

/*@ } @*/

/*@ verus! { @*/

/// Whether two terms are values that differ: literals that are not one, or constructor terms whose
/// heads differ or one of whose arguments differs as a value.
pub fn are_distinct_values(terms: &Terms, left: TermId, right: TermId, depth: DepthLeft) -> Result<bool, Why> /*@ named told @*/
/*@
    requires
        terms.well(),
        terms.holds(left),
        terms.holds(right),
    ensures
        told matches Ok(true) ==> lean::are_distinct(terms.sig(), terms.tm(left), terms.tm(right)),
    decreases
        depth.levels(),
@*/ {
    /*@ proof { terms.lemma_trees_tell_ids(); } @*/
    if left == right {
        return Ok(false);
    }
    match (terms.node(left)?, terms.node(right)?) {
        (Node::Int(_), Node::Int(_)) | (Node::Bool(_), Node::Bool(_)) => Ok(true),
        (
            Node::Call {
                symbol: left_symbol,
                args: left_args,
            },
            Node::Call {
                symbol: right_symbol,
                args: right_args,
            },
        ) => {
            if !is_constructor(terms, *left_symbol) || !is_constructor(terms, *right_symbol) {
                return Ok(false);
            }
            if left_symbol != right_symbol {
                return Ok(true);
            }
            let below = depth.deeper()?;
            let mut at: usize = 0;
            /*@
            let ghost xs = terms.tms(left_args@);
            let ghost ys = terms.tms(right_args@);
            @*/
            while at < left_args.len() && at < right_args.len()
            /*@
                invariant
                    terms.well(),
                    terms.holds(left),
                    terms.holds(right),
                    terms.all_held(left_args@),
                    terms.all_held(right_args@),
                    xs == terms.tms(left_args@),
                    ys == terms.tms(right_args@),
                    terms.tm(left) == Tm::App(Head::Symbol(*left_symbol), xs),
                    terms.tm(right) == Tm::App(Head::Symbol(*left_symbol), ys),
                    lean::is_ctor(terms.sig(), *left_symbol),
                    below.levels() < depth.levels(),
                    0 <= at <= left_args@.len(),
                    at <= right_args@.len(),
                decreases left_args@.len() - at,
            @*/
            {
                /*@ proof { assert(terms.holds(left_args@[at as int])); assert(terms.holds(right_args@[at as int])); } @*/
                if are_distinct_values(terms, left_args[at], right_args[at], below.child())? {
                    /*@
                    proof {
                        lemma_distinct_at(terms.sig(), xs, ys, at as int);
                    }
                    @*/
                    return Ok(true);
                }
                at = at.saturating_add(1);
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// This name is a constructor.
fn is_constructor(terms: &Terms, symbol: NameId) -> bool /*@ named is @*/
/*@ ensures is == lean::is_ctor(terms.sig(), symbol), @*/ {
    matches!(terms.symbol(symbol), Some(Symbol::Constructor { .. }))
}

/*@
/// Two lists differ as values if some pair at one place does.
proof fn lemma_distinct_at(sig: temper_step::terms::Sig, xs: Seq<Tm>, ys: Seq<Tm>, at: int)
    requires
        0 <= at < xs.len(),
        at < ys.len(),
        lean::are_distinct(sig, xs[at], ys[at]),
    ensures
        lean::are_distinct_list(sig, xs, ys),
    decreases at,
{
    if at > 0 {
        assert(xs.drop_first()[at - 1] == xs[at]);
        assert(ys.drop_first()[at - 1] == ys[at]);
        lemma_distinct_at(sig, xs.drop_first(), ys.drop_first(), at - 1);
    }
}
@*/

/*@ } @*/

/*@ verus! { @*/

/// The literals the two truth values are, for what is read off a polarity.
pub fn polarity(term: TermId) -> Result<bool, Why> /*@ named read @*/
/*@
    ensures
        read matches Ok(side) ==> term == (if side { TRUE } else { FALSE }),
@*/ {
    if term == TRUE {
        Ok(true)
    } else if term == FALSE {
        Ok(false)
    } else {
        Err(Why::ArgumentsDoNotFit)
    }
}

/// An index a rule's argument gives.
pub fn index_of(terms: &Terms, term: TermId) -> Result<usize, Why> /*@ named read @*/
/*@
    requires
        terms.well(),
    ensures
        read matches Ok(at) ==> terms.holds(term) && terms.tm(term) == Tm::Int(at as int),
@*/ {
    let Node::Int(value) = terms.node(term)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    match usize::try_from(*value) {
        Ok(at) => {
            /*@ proof { assert(at as int == *value as int) } @*/
            Ok(at)
        }
        Err(_) => Err(Why::ArgumentsDoNotFit),
    }
}

/*@ } @*/
