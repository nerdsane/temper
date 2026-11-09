//! The arithmetic of the computed rules: evaluation, polynomial normal form, and the rules over them.
//! Numbers are exact and a number past what `i128` holds is refused, never wrapped.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::limits::{Count, DepthLeft, POLYNOMIAL_TERMS, RECURSION};
use temper_step::terms::{FALSE, INT, NameId, Node, Op, Symbol, TRUE, TermId, Terms};

use super::{Arg, Why};

/*@ use super::lean; @*/
/*@ use temper_step::terms::{Head, Tm}; @*/

/// A value `evaluate` can reach.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Bool(bool),
    Int(i128),
}

fn truth(value: Value) -> Result<bool, Why> {
    match value {
        Value::Bool(truth) => Ok(truth),
        Value::Int(_) => Err(Why::SideConditionFails),
    }
}

fn number(value: Value) -> Result<i128, Why> {
    match value {
        Value::Int(number) => Ok(number),
        Value::Bool(_) => Err(Why::SideConditionFails),
    }
}

/// The value of a term that holds only literals. Anything else fails the rule.
fn evaluate_term(terms: &Terms, term: TermId, depth: DepthLeft) -> Result<Value, Why> {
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
    let mut values = Vec::new();
    // `ite` takes only the branch its condition names, as the rule's meaning does.
    if op != Op::Ite {
        for arg in args {
            values.push(evaluate_term(terms, *arg, below.child())?);
        }
    }
    let overflow = Why::NumberTooLarge;
    let sum = |values: &[Value]| -> Result<i128, Why> {
        let mut total: i128 = 0;
        for value in values {
            total = total.checked_add(number(*value)?).ok_or(overflow)?;
        }
        Ok(total)
    };
    let product = |values: &[Value]| -> Result<i128, Why> {
        let mut total: i128 = 1;
        for value in values {
            total = total.checked_mul(number(*value)?).ok_or(overflow)?;
        }
        Ok(total)
    };
    Ok(match (op, args.as_slice(), values.as_slice()) {
        (Op::Not, _, [value]) => Value::Bool(!truth(*value)?),
        (Op::And, _, values) => {
            let mut all = true;
            for value in values {
                all &= truth(*value)?;
            }
            Value::Bool(all)
        }
        (Op::Or, _, values) => {
            let mut any = false;
            for value in values {
                any |= truth(*value)?;
            }
            Value::Bool(any)
        }
        (Op::Implies, _, [left, right]) => Value::Bool(!truth(*left)? || truth(*right)?),
        (Op::Xor, _, [left, right]) => Value::Bool(truth(*left)? != truth(*right)?),
        (Op::Eq, _, [left, right]) => Value::Bool(left == right),
        (Op::Ite, [condition, then, otherwise], _) => {
            let chosen = if truth(evaluate_term(terms, *condition, below.child())?)? {
                then
            } else {
                otherwise
            };
            evaluate_term(terms, *chosen, below.child())?
        }
        (Op::Add, _, values) => Value::Int(sum(values)?),
        (Op::Mul, _, values) => Value::Int(product(values)?),
        (Op::Neg, _, [value]) => Value::Int(number(*value)?.checked_neg().ok_or(overflow)?),
        (Op::Sub, _, [left, right]) => Value::Int(number(*left)?.checked_sub(number(*right)?).ok_or(overflow)?),
        (Op::Lt, _, [left, right]) => Value::Bool(number(*left)? < number(*right)?),
        (Op::Le, _, [left, right]) => Value::Bool(number(*left)? <= number(*right)?),
        (Op::Gt, _, [left, right]) => Value::Bool(number(*left)? > number(*right)?),
        (Op::Ge, _, [left, right]) => Value::Bool(number(*left)? >= number(*right)?),
        _ => return Err(Why::SideConditionFails),
    })
}

/// `evaluate`: (= t v), where t evaluates to the literal v.
pub fn evaluate(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> {
    let [Arg::Term(term)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let value = match evaluate_term(terms, *term, DepthLeft::of(RECURSION))? {
        Value::Bool(value) => terms.truth(value),
        Value::Int(value) => terms.int(value),
    };
    Ok(terms.equals(*term, value)?)
}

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

/// A non-zero literal, and the difference it scales, read from `(* c (- x y))`.
fn scaled_difference(terms: &Terms, term: TermId) -> Result<(i128, TermId, TermId), Why> {
    let args = terms.op_args(term, Op::Mul)?.ok_or(Why::PremisesDoNotFit)?;
    let (scale, difference) = match args {
        [scale, difference] => (*scale, *difference),
        [scale, difference, one] if matches!(terms.node(*one)?, Node::Int(1)) => (*scale, *difference),
        _ => return Err(Why::PremisesDoNotFit),
    };
    let Node::Int(scale) = terms.node(scale)? else {
        return Err(Why::PremisesDoNotFit);
    };
    if *scale == 0 {
        return Err(Why::SideConditionFails);
    }
    match terms.op_args(difference, Op::Sub)? {
        Some([left, right]) => Ok((*scale, *left, *right)),
        _ => Err(Why::PremisesDoNotFit),
    }
}

/// `arith_poly_norm_rel`: a relation between two differences, one a scale of the other.
pub fn arith_poly_norm_rel(terms: &mut Terms, premises: &[TermId], args: &[Arg]) -> Result<TermId, Why> {
    let ([premise], [Arg::Term(equality)]) = (premises, args) else {
        return Err(Why::PremisesDoNotFit);
    };
    let (scaled_left, scaled_right) = terms.eq_sides(*premise)?.ok_or(Why::PremisesDoNotFit)?;
    let (left_scale, x1, x2) = scaled_difference(terms, scaled_left)?;
    let (right_scale, y1, y2) = scaled_difference(terms, scaled_right)?;
    let (left, right) = terms.eq_sides(*equality)?.ok_or(Why::ArgumentsDoNotFit)?;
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
    if op != same || (needs_one_sign && left_scale.signum() != right_scale.signum()) {
        return Err(Why::SideConditionFails);
    }
    if left_args.as_slice() != [x1, x2] || right_args.as_slice() != [y1, y2] {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

/// `arith_sum_ub`: premises added side by side.
pub fn arith_sum_ub(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> {
    let mut lefts = Vec::new();
    let mut rights = Vec::new();
    let mut strict = false;
    for premise in premises {
        let Node::Op { op, args } = terms.node(*premise)? else {
            return Err(Why::PremisesDoNotFit);
        };
        let [left, right] = args.as_slice() else {
            return Err(Why::PremisesDoNotFit);
        };
        if *op == Op::Lt {
            strict = true;
        } else if !matches!(op, Op::Le | Op::Eq) {
            return Err(Why::PremisesDoNotFit);
        }
        if terms.sort_of(*left)? != INT {
            return Err(Why::PremisesDoNotFit);
        }
        lefts.push(*left);
        rights.push(*right);
    }
    let left = terms.op(Op::Add, lefts)?;
    let right = terms.op(Op::Add, rights)?;
    let relation = if strict { Op::Lt } else { Op::Le };
    Ok(terms.op(relation, alloc::vec![left, right])?)
}

/// `arith_mult_pos` and `arith_mult_neg`: an integer relation, both sides multiplied by `m`.
pub fn arith_multiply(terms: &mut Terms, args: &[Arg], positive: bool) -> Result<TermId, Why> {
    let [Arg::Term(scale), Arg::Term(relation)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Node::Op { op, args: sides } = terms.node(*relation)?.clone() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [left, right] = sides.as_slice() else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let turned = match (op, positive) {
        (Op::Eq | Op::Lt | Op::Le | Op::Gt | Op::Ge, true) => op,
        (Op::Eq, false) => Op::Eq,
        (Op::Lt, false) => Op::Gt,
        (Op::Le, false) => Op::Ge,
        (Op::Gt, false) => Op::Lt,
        (Op::Ge, false) => Op::Le,
        _ => return Err(Why::ArgumentsDoNotFit),
    };
    if terms.sort_of(*left)? != INT {
        return Err(Why::ArgumentsDoNotFit);
    }
    let zero = terms.int(0);
    let sign = if positive { Op::Gt } else { Op::Lt };
    let sign = terms.op(sign, alloc::vec![*scale, zero])?;
    let condition = terms.op(Op::And, alloc::vec![sign, *relation])?;
    let left = terms.op(Op::Mul, alloc::vec![*scale, *left])?;
    let right = terms.op(Op::Mul, alloc::vec![*scale, *right])?;
    let result = terms.op(turned, alloc::vec![left, right])?;
    Ok(terms.op(Op::Implies, alloc::vec![condition, result])?)
}

/// `int_tight_ub` and `int_tight_lb`: over integers, `(< s c)` is `(<= s (c - 1))`, and `(> s c)` is
/// `(>= s (c + 1))`.
pub fn int_tighten(terms: &mut Terms, premises: &[TermId], upper: bool) -> Result<TermId, Why> {
    let [premise] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    let from = if upper { Op::Lt } else { Op::Gt };
    let Some([left, right]) = terms.op_args(*premise, from)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let (left, right) = (*left, *right);
    let Node::Int(bound) = terms.node(right)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let tightened = if upper {
        bound.checked_sub(1)
    } else {
        bound.checked_add(1)
    };
    let bound = terms.int(tightened.ok_or(Why::NumberTooLarge)?);
    let relation = if upper { Op::Le } else { Op::Ge };
    Ok(terms.op(relation, alloc::vec![left, bound])?)
}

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
