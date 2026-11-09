//! The arithmetic of the computed rules: evaluation, polynomial normal form, and the rules over them.
//! Numbers are exact and a number past what `i128` holds is refused, never wrapped.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::limits::{Count, DepthLeft, Limit};
use temper_step::terms::{FALSE, INT, NameId, Node, Op, Symbol, TRUE, TermId, Terms, id_at};

use super::{Arg, Why};

/*@ use super::lean; @*/
/*@ use super::coefficients::*; @*/
/*@ use super::lean::{Poly, arg_trees, args_held, gives, is_perm, may_run}; @*/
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
        let Some(held) = values.get(at) else {
            return Err(Why::SideConditionFails);
        };
        let value = truth(*held)?;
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
        let Some(held) = values.get(at) else {
            return Err(Why::SideConditionFails);
        };
        let value = truth(*held)?;
        /*@ proof { assert(ls[at as int] == literal(values@[at as int])); lemma_any_true_take(ls, at as int); } @*/
        any = any || value;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(ls.take(at as int) =~= ls); } @*/
    Ok(any)
}

/// These numbers added, or multiplied, each being a number.
fn gathered(values: &[Value], multiply: bool) -> Result<i128, Why> /*@ named read @*/
/*@
    ensures
        read matches Ok(n) ==> if multiply {
            lean::product_of(literals_of_values(values@)) == Some(n as int)
        } else {
            lean::sum_of(literals_of_values(values@)) == Some(n as int)
        },
@*/ {
    /*@ let ghost ls = literals_of_values(values@); proof { assert(ls.take(0) =~= Seq::<lean::Literal>::empty()); } @*/
    let mut total: i128 = if multiply { 1 } else { 0 };
    let mut at: usize = 0;
    while at < values.len()
    /*@
        invariant
            ls == literals_of_values(values@),
            0 <= at <= values@.len(),
            multiply ==> lean::product_of(ls.take(at as int)) == Some(total as int),
            !multiply ==> lean::sum_of(ls.take(at as int)) == Some(total as int),
        decreases values@.len() - at,
    @*/
    {
        let Some(held) = values.get(at) else {
            return Err(Why::SideConditionFails);
        };
        let value = number(*held)?;
        /*@
        proof {
            assert(ls[at as int] == literal(values@[at as int]));
            if multiply {
                lemma_product_take(ls, at as int);
            } else {
                lemma_sum_take(ls, at as int);
            }
        }
        @*/
        let next = if multiply {
            total.checked_mul(value)
        } else {
            total.checked_add(value)
        };
        let Some(next) = next else {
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
        let value = evaluate_term(terms, id_at(args, at), below.child())?;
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
        Op::Add => Value::Int(gathered(values.as_slice(), false)?),
        Op::Mul => Value::Int(gathered(values.as_slice(), true)?),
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

/*@ verus! { @*/

/// A sum of monomials: each is its atoms, sorted, with a coefficient that is not zero.
type Polynomial = BTreeMap<Vec<TermId>, i128>;

/*@
/// An atom list is in order.
spec fn atoms_sorted(atoms: Seq<TermId>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < atoms.len() ==> #[trigger] atoms[i].at() <= #[trigger] atoms[j].at()
}

/// A polynomial here says what this one of Lean's says, monomial by monomial.
spec fn says(terms: Terms, poly: Map<Vec<TermId>, i128>, q: Poly) -> bool {
    &&& forall|key: Vec<TermId>| #[trigger] poly.contains_key(key) ==> {
        &&& atoms_sorted(key@)
        &&& terms.all_held(key@)
        &&& poly[key] != 0
        &&& coef(q, terms.tms(key@)) == poly[key] as int
    }
    &&& forall|m: Seq<Tm>| coef(q, m) != 0 ==> #[trigger] names_monomial(terms, poly, m)
}

/// Some key of this map is these atoms, in some order.
spec fn names_monomial(terms: Terms, poly: Map<Vec<TermId>, i128>, m: Seq<Tm>) -> bool {
    exists|key: Vec<TermId>| #[trigger] poly.contains_key(key) && is_perm(terms.tms(key@), m)
}

/// Saying one polynomial says any that is one with it.
proof fn lemma_says_same(terms: Terms, poly: Map<Vec<TermId>, i128>, q: Poly, q2: Poly)
    requires
        says(terms, poly, q),
        same_coef(q, q2),
    ensures
        says(terms, poly, q2),
{
    assert forall|key: Vec<TermId>| #[trigger] poly.contains_key(key) implies coef(q2, terms.tms(key@)) == poly[key] as int by {
        assert(coef(q, terms.tms(key@)) == coef(q2, terms.tms(key@)));
    }
    assert forall|m: Seq<Tm>| coef(q2, m) != 0 implies #[trigger] names_monomial(terms, poly, m) by {
        assert(coef(q, m) == coef(q2, m));
    }
}

proof fn lemma_count_trees(terms: Terms, k: Seq<TermId>, id: TermId)
    requires
        terms.well(),
        terms.all_held(k),
        terms.holds(id),
    ensures
        k.to_multiset().count(id) == terms.tms(k).to_multiset().count(terms.tm(id)),
    decreases k.len(),
{
    broadcast use vstd::seq_lib::group_to_multiset_ensures;
    broadcast use vstd::multiset::group_multiset_axioms;
    terms.lemma_trees_tell_ids();
    if k.len() > 0 {
        let front = k.drop_last();
        let last = k.last();
        assert(k =~= front.push(last));
        assert forall|i: int| 0 <= i < front.len() implies terms.holds(#[trigger] front[i]) by {
            assert(front[i] == k[i]);
        }
        lemma_count_trees(terms, front, id);
        assert(terms.tms(k) =~= terms.tms(front).push(terms.tm(last)));
        assert(terms.holds(last));
    } else {
        assert(terms.tms(k) =~= Seq::<Tm>::empty());
    }
}

/// Two sorted lists of atoms that are one in any order are one list, so one key of a map.
proof fn lemma_sorted_perm(terms: Terms, a: Vec<TermId>, b: Vec<TermId>)
    requires
        terms.well(),
        terms.all_held(a@),
        terms.all_held(b@),
        atoms_sorted(a@),
        atoms_sorted(b@),
        is_perm(terms.tms(a@), terms.tms(b@)),
    ensures
        a == b,
{
    broadcast use vstd::seq_lib::group_to_multiset_ensures;
    broadcast use vstd::multiset::group_multiset_axioms;
    assert(a@.to_multiset() =~= b@.to_multiset()) by {
        assert forall|id: TermId| #[trigger] a@.to_multiset().count(id) == b@.to_multiset().count(id) by {
            if terms.holds(id) {
                lemma_count_trees(terms, a@, id);
                lemma_count_trees(terms, b@, id);
            } else {
                if a@.to_multiset().count(id) > 0 {
                    assert(a@.contains(id));
                    let i = choose|i: int| 0 <= i < a@.len() && a@[i] == id;
                    assert(terms.holds(a@[i]));
                }
                if b@.to_multiset().count(id) > 0 {
                    assert(b@.contains(id));
                    let i = choose|i: int| 0 <= i < b@.len() && b@[i] == id;
                    assert(terms.holds(b@[i]));
                }
            }
        }
    }
    let leq = |x: TermId, y: TermId| x.at() <= y.at();
    temper_step::terms::term_ids_read_as_numbers();
    assert(vstd::relations::total_ordering(leq)) by {
        reveal(vstd::relations::total_ordering);
        assert(vstd::relations::reflexive(leq));
        assert(vstd::relations::antisymmetric(leq));
        assert(vstd::relations::transitive(leq));
        assert(vstd::relations::strongly_connected(leq));
    }
    assert(vstd::relations::sorted_by(a@, leq)) by {
        assert forall|i: int, j: int| 0 <= i < j < a@.len() implies leq(a@[i], a@[j]) by {
            assert(a@[i].at() <= a@[j].at());
        }
    }
    assert(vstd::relations::sorted_by(b@, leq)) by {
        assert forall|i: int, j: int| 0 <= i < j < b@.len() implies leq(b@[i], b@[j]) by {
            assert(b@[i].at() <= b@[j].at());
        }
    }
    vstd::seq_lib::lemma_sorted_unique(a@, b@, leq);
    assert(temper_step::terms::same_ids(a, b));
    terms.lemma_keys_lawful();
}

/// What a monomial's coefficient is after one more is put in front.
proof fn lemma_coef_cons(t: Seq<Tm>, k: int, q: Poly, m: Seq<Tm>)
    ensures
        coef(seq![(t, k)] + q, m) == (if is_perm(t, m) { k } else { 0 }) + coef(q, m),
{
    let whole = seq![(t, k)] + q;
    assert(whole[0] == (t, k));
    assert(whole.drop_first() =~= q);
    assert(class_of(m)(t) == (if is_perm(t, m) { 1int } else { 0int }));
    assert(k * 1 == k && k * 0 == 0) by (nonlinear_arith);
}

proof fn lemma_coef_perm(q: Poly, a: Seq<Tm>, b: Seq<Tm>)
    requires
        is_perm(a, b),
    ensures
        coef(q, a) == coef(q, b),
    decreases q.len(),
{
    if q.len() > 0 {
        lemma_coef_perm(q.drop_first(), a, b);
        assert(class_of(a)(q[0].0) == class_of(b)(q[0].0));
    }
}
@*/

/// Adds a monomial of these atoms, which are in order.
fn add_monomial(
    polynomial: &mut Polynomial,
    atoms: Vec<TermId>,
    coefficient: i128,
    limit: Limit<Count>,
    /*@ Ghost(terms): Ghost<Terms>, @*/
    /*@ Ghost(q): Ghost<Poly>, @*/
) -> Result<(), Why> /*@ named done @*/
/*@
    requires
        terms.well(),
        terms.all_held(atoms@),
        atoms_sorted(atoms@),
        says(terms, old(polynomial)@, q),
    ensures
        done is Ok ==> says(terms, final(polynomial)@, seq![(terms.tms(atoms@), coefficient as int)] + q),
@*/ {
    /*@
    proof { terms.lemma_keys_lawful(); }
    let ghost before = polynomial@;
    let ghost t = terms.tms(atoms@);
    let ghost whole = seq![(t, coefficient as int)] + q;
    let ghost key = atoms;
    @*/
    let total = match polynomial.get(&atoms) {
        Some(existing) => {
            let Some(total) = existing.checked_add(coefficient) else {
                return Err(Why::NumberTooLarge);
            };
            total
        }
        None => coefficient,
    };
    /*@
    proof {
        lemma_coef_cons(t, coefficient as int, q, t);
        if !before.contains_key(key) {
            if coef(q, t) != 0 {
                assert(names_monomial(terms, before, t));
                let other = choose|other: Vec<TermId>| #[trigger] before.contains_key(other) && is_perm(terms.tms(other@), t);
                lemma_sorted_perm(terms, other, key);
            }
        }
        assert(coef(whole, t) == total as int);
    }
    @*/
    if total == 0 {
        polynomial.remove(&atoms);
    } else {
        polynomial.insert(atoms, total);
    }
    /*@
    proof {
        let after = polynomial@;
        assert forall|other: Vec<TermId>| #[trigger] after.contains_key(other) implies {
            &&& atoms_sorted(other@)
            &&& terms.all_held(other@)
            &&& after[other] != 0
            &&& coef(whole, terms.tms(other@)) == after[other] as int
        } by {
            if other == key {
                assert(total != 0);
            } else {
                assert(before.contains_key(other));
                lemma_coef_cons(t, coefficient as int, q, terms.tms(other@));
                if is_perm(t, terms.tms(other@)) {
                    lemma_sorted_perm(terms, key, other);
                }
            }
        }
        assert forall|m: Seq<Tm>| coef(whole, m) != 0 implies #[trigger] names_monomial(terms, after, m) by {
            lemma_coef_cons(t, coefficient as int, q, m);
            if is_perm(t, m) {
                lemma_coef_perm(whole, t, m);
                assert(after.contains_key(key));
            } else {
                assert(coef(q, m) != 0);
                assert(names_monomial(terms, before, m));
                let other = choose|other: Vec<TermId>| #[trigger] before.contains_key(other) && is_perm(terms.tms(other@), m);
                assert(other != key);
                assert(after.contains_key(other));
            }
        }
    }
    @*/
    limit.within(Count(u64::try_from(polynomial.len()).ok().unwrap_or(u64::MAX)))?;
    Ok(())
}

/*@
/// A polynomial here as a list of Lean's.
spec fn raw(terms: Terms, entries: Seq<(Vec<TermId>, i128)>) -> Poly {
    entries.map_values(|e: (Vec<TermId>, i128)| (terms.tms(e.0@), e.1 as int))
}

/// This list holds each key of the map once.
spec fn lists_map(entries: Seq<(Vec<TermId>, i128)>, poly: Map<Vec<TermId>, i128>) -> bool {
    &&& forall|i: int| 0 <= i < entries.len() ==> #[trigger] poly.contains_key(entries[i].0) && poly[entries[i].0] == entries[i].1
    &&& forall|key: Vec<TermId>| #[trigger] poly.contains_key(key) ==> exists|i: int| 0 <= i < entries.len() && #[trigger] entries[i].0 == key
    &&& forall|i: int, j: int| 0 <= i < j < entries.len() ==> #[trigger] entries[i].0 != #[trigger] entries[j].0
}

/// A monomial's coefficient in a list whose monomials differ, one of which is it.
proof fn lemma_coef_one_entry(q: Poly, i: int, m: Seq<Tm>)
    requires
        0 <= i < q.len(),
        is_perm(q[i].0, m),
        forall|j: int| 0 <= j < q.len() && j != i ==> !is_perm(#[trigger] q[j].0, m),
    ensures
        coef(q, m) == q[i].1,
    decreases q.len(),
{
    let rest = q.drop_first();
    assert(q =~= seq![q[0]] + rest);
    lemma_coef_cons(q[0].0, q[0].1, rest, m);
    if i == 0 {
        lemma_coef_zero(rest, m);
    } else {
        assert forall|j: int| 0 <= j < rest.len() && j != i - 1 implies !is_perm(#[trigger] rest[j].0, m) by {
            assert(rest[j] == q[j + 1]);
        }
        assert(rest[i - 1] == q[i]);
        lemma_coef_one_entry(rest, i - 1, m);
    }
    assert forall|j: int| 0 <= j < rest.len() implies !is_perm(#[trigger] rest[j].0, m) || i != 0 by {
        if i == 0 {
            assert(rest[j] == q[j + 1]);
        }
    }
}

proof fn lemma_coef_zero(q: Poly, m: Seq<Tm>)
    requires
        forall|j: int| 0 <= j < q.len() ==> !is_perm(#[trigger] q[j].0, m),
    ensures
        coef(q, m) == 0,
    decreases q.len(),
{
    if q.len() > 0 {
        let rest = q.drop_first();
        assert forall|j: int| 0 <= j < rest.len() implies !is_perm(#[trigger] rest[j].0, m) by {
            assert(rest[j] == q[j + 1]);
        }
        lemma_coef_zero(rest, m);
        assert(!is_perm(q[0].0, m));
        assert(q =~= seq![q[0]] + rest);
        lemma_coef_cons(q[0].0, q[0].1, rest, m);
    }
}

/// A map's list says what the map says.
proof fn lemma_raw_is_same(terms: Terms, entries: Seq<(Vec<TermId>, i128)>, poly: Map<Vec<TermId>, i128>, q: Poly)
    requires
        terms.well(),
        lists_map(entries, poly),
        says(terms, poly, q),
    ensures
        same_coef(raw(terms, entries), q),
{
    let r = raw(terms, entries);
    assert forall|m: Seq<Tm>| #[trigger] coef(r, m) == coef(q, m) by {
        if names_monomial(terms, poly, m) {
            let key = choose|key: Vec<TermId>| #[trigger] poly.contains_key(key) && is_perm(terms.tms(key@), m);
            let i = choose|i: int| 0 <= i < entries.len() && #[trigger] entries[i].0 == key;
            assert(r[i] == (terms.tms(key@), poly[key] as int));
            assert forall|j: int| 0 <= j < r.len() && j != i implies !is_perm(#[trigger] r[j].0, m) by {
                assert(r[j].0 == terms.tms(entries[j].0@));
                assert(poly.contains_key(entries[j].0));
                if is_perm(r[j].0, m) {
                    lemma_sorted_perm(terms, entries[j].0, key);
                    if j < i {
                        assert(entries[j].0 != entries[i].0);
                    } else {
                        assert(entries[i].0 != entries[j].0);
                    }
                }
            }
            lemma_coef_one_entry(r, i, m);
            lemma_coef_perm(q, terms.tms(key@), m);
        } else {
            assert forall|j: int| 0 <= j < r.len() implies !is_perm(#[trigger] r[j].0, m) by {
                assert(r[j].0 == terms.tms(entries[j].0@));
                assert(poly.contains_key(entries[j].0));
                if is_perm(r[j].0, m) {
                    assert(names_monomial(terms, poly, m));
                }
            }
            lemma_coef_zero(r, m);
            assert(!(coef(q, m) != 0));
        }
    }
}

/// A list with one more at its end.
proof fn lemma_pair_push(q: Poly, e: (Seq<Tm>, int), f: spec_fn(Seq<Tm>) -> int)
    ensures
        pair(q.push(e), f) == pair(q, f) + e.1 * f(e.0),
{
    lemma_pair_concat(q, seq![e], f);
    assert(q.push(e) =~= q + seq![e]);
    let one = seq![e];
    assert(one[0] == e);
    assert(one.drop_first() =~= Seq::<(Seq<Tm>, int)>::empty());
    assert(pair(Seq::<(Seq<Tm>, int)>::empty(), f) == 0);
}
@*/

/// A list of what a polynomial holds, so that a walk over it can say what it has walked.
fn entries_of(polynomial: &Polynomial) -> Vec<(Vec<TermId>, i128)> /*@ named out @*/
/*@
    requires
        temper_step::terms::keys_are_lawful(),
    ensures
        lists_map(out@, polynomial@),
@*/ {
    let mut out: Vec<(Vec<TermId>, i128)> = Vec::new();
    let walk = polynomial.iter();
    /*@
    proof {
        let seen = vstd::std_specs::iter::IteratorSpec::remaining(&walk);
        assert forall|i: int, j: int| 0 <= i < j < seen.len() implies *(#[trigger] seen[i]).0 != *(#[trigger] seen[j]).0 by {
            if *seen[i].0 == *seen[j].0 {
                assert(polynomial@[*seen[i].0] == *seen[i].1);
                assert(polynomial@[*seen[j].0] == *seen[j].1);
                assert(seen[i] == seen[j]);
                assert(!seen.no_duplicates());
            }
        }
    }
    @*/
    for (atoms, coefficient) in /*@ it: @*/ walk
    /*@
        invariant
            temper_step::terms::keys_are_lawful(),
            out@.len() == it.index@,
            it.index@ <= it.seq().len(),
            forall|i: int| 0 <= i < out@.len() ==> #[trigger] polynomial@.contains_key(out@[i].0) && polynomial@[out@[i].0] == out@[i].1,
            forall|i: int, j: int| 0 <= i < j < out@.len() ==> #[trigger] out@[i].0 != #[trigger] out@[j].0,
            forall|i: int| 0 <= i < it.index@ ==> out@[i].0 == *(#[trigger] it.seq()[i]).0 && out@[i].1 == *it.seq()[i].1,
            forall|i: int| 0 <= i < it.seq().len() ==> polynomial@.contains_key(*(#[trigger] it.seq()[i]).0)
                && polynomial@[*it.seq()[i].0] == *it.seq()[i].1,
            forall|key: Vec<TermId>| #[trigger] polynomial@.contains_key(key) ==> exists|i: int| 0 <= i < it.seq().len() && #[trigger] it.seq()[i] == (&key, &polynomial@[key]),
            forall|i: int, j: int| 0 <= i < j < it.seq().len() ==> *(#[trigger] it.seq()[i]).0 != *(#[trigger] it.seq()[j]).0,
    @*/
    {
        /*@ let ghost was = out@; let ghost n = out@.len() as int; @*/
        let copy = atoms.clone();
        /*@ proof { assert(copy@ =~= atoms@); assert(temper_step::terms::same_ids(copy, *atoms)); } @*/
        out.push((copy, *coefficient));
        /*@
        proof {
            assert forall|i: int| 0 <= i < n + 1 implies out@[i].0 == *(#[trigger] it.seq()[i]).0 && out@[i].1 == *it.seq()[i].1 by {
                if i < n {
                    assert(out@[i] == was[i]);
                }
            }
            assert forall|i: int| 0 <= i < out@.len() implies #[trigger] polynomial@.contains_key(out@[i].0) && polynomial@[out@[i].0] == out@[i].1 by {
                assert(out@[i].0 == *it.seq()[i].0);
            }
            assert forall|i: int, j: int| 0 <= i < j < out@.len() implies #[trigger] out@[i].0 != #[trigger] out@[j].0 by {
                assert(out@[i].0 == *it.seq()[i].0);
                assert(out@[j].0 == *it.seq()[j].0);
            }
        }
        @*/
    }
    /*@
    proof {
        assert forall|key: Vec<TermId>| #[trigger] polynomial@.contains_key(key) implies exists|i: int| 0 <= i < out@.len() && #[trigger] out@[i].0 == key by {
        }
    }
    @*/
    out
}

/*@
/// One takes a part as it is and minus one takes it away.
spec fn sign_of(negate: bool) -> int {
    if negate { -1 } else { 1 }
}

/// A map with nothing in it says the polynomial with nothing in it.
proof fn lemma_says_nothing(terms: Terms)
    ensures
        says(terms, Map::<Vec<TermId>, i128>::empty(), Seq::<(Seq<Tm>, int)>::empty()),
{
    assert forall|m: Seq<Tm>| coef(Seq::<(Seq<Tm>, int)>::empty(), m) == 0 by {
    }
}

/// One step of walking a part: what is held so far has one more of the part in it.
proof fn lemma_part_step(q: Poly, s: int, e: Poly, at: int, acc: Poly, m: Seq<Tm>)
    requires
        0 <= at < e.len(),
        coef(acc, m) == coef(q, m) + s * coef(e.take(at), m),
    ensures
        coef(seq![(e[at].0, s * e[at].1)] + acc, m) == coef(q, m) + s * coef(e.take(at + 1), m),
{
    let c = e[at].1;
    lemma_coef_cons(e[at].0, s * c, acc, m);
    assert(e.take(at + 1) =~= e.take(at).push(e[at]));
    lemma_pair_push(e.take(at), e[at], class_of(m));
    let x = coef(e.take(at), m);
    if is_perm(e[at].0, m) {
        assert(class_of(m)(e[at].0) == 1);
        assert(s * (x + c * 1) == s * x + s * c) by (nonlinear_arith);
    } else {
        assert(class_of(m)(e[at].0) == 0);
        assert(s * (x + c * 0) == s * x) by (nonlinear_arith);
    }
}

/// One step of multiplying: one more monomial of the right, against this one of the left.
proof fn lemma_product_step(el: Poly, l: int, er: Poly, r: int, acc: Poly, t: Seq<Tm>, m: Seq<Tm>)
    requires
        0 <= l < el.len(),
        0 <= r < er.len(),
        is_perm(t, el[l].0 + er[r].0),
        coef(acc, m) == pair(el.take(l), lift(er, class_of(m))) + el[l].1 * pair(er.take(r), shift(class_of(m), el[l].0)),
    ensures
        coef(seq![(t, el[l].1 * er[r].1)] + acc, m) == pair(el.take(l), lift(er, class_of(m)))
            + el[l].1 * pair(er.take(r + 1), shift(class_of(m), el[l].0)),
{
    let (a, b) = (el[l].1, er[r].1);
    let f = shift(class_of(m), el[l].0);
    lemma_coef_cons(t, a * b, acc, m);
    assert(er.take(r + 1) =~= er.take(r).push(er[r]));
    lemma_pair_push(er.take(r), er[r], f);
    let x = pair(er.take(r), f);
    assert(f(er[r].0) == class_of(m)(el[l].0 + er[r].0));
    if is_perm(t, m) {
        assert(f(er[r].0) == 1);
        assert(a * (x + b * 1) == a * x + a * b) by (nonlinear_arith);
    } else {
        assert(f(er[r].0) == 0);
        assert(a * (x + b * 0) == a * x) by (nonlinear_arith);
    }
}

/// When a monomial of the left has met all of the right, it is one more of the left.
proof fn lemma_product_row(el: Poly, l: int, er: Poly, acc: Poly, m: Seq<Tm>)
    requires
        0 <= l < el.len(),
        coef(acc, m) == pair(el.take(l), lift(er, class_of(m))) + el[l].1 * pair(er, shift(class_of(m), el[l].0)),
    ensures
        coef(acc, m) == pair(el.take(l + 1), lift(er, class_of(m))),
{
    assert(el.take(l + 1) =~= el.take(l).push(el[l]));
    lemma_pair_push(el.take(l), el[l], lift(er, class_of(m)));
    assert(lift(er, class_of(m))(el[l].0) == pair(er, shift(class_of(m), el[l].0)));
}

/// One more list of atoms read.
proof fn lemma_tms_push(terms: Terms, ids: Seq<TermId>, id: TermId)
    ensures
        terms.tms(ids.push(id)) == terms.tms(ids).push(terms.tm(id)),
        terms.tms(ids.push(id)).to_multiset() == terms.tms(ids).to_multiset().insert(terms.tm(id)),
{
    broadcast use vstd::seq_lib::group_to_multiset_ensures;
    assert(terms.tms(ids.push(id)) =~= terms.tms(ids).push(terms.tm(id)));
}

/// Two polynomials one map says are one polynomial.
proof fn lemma_says_one(terms: Terms, poly: Map<Vec<TermId>, i128>, q: Poly, q2: Poly)
    requires
        says(terms, poly, q),
        says(terms, poly, q2),
    ensures
        same_coef(q, q2),
{
    assert forall|m: Seq<Tm>| #[trigger] coef(q, m) == coef(q2, m) by {
        if names_monomial(terms, poly, m) {
            let key = choose|key: Vec<TermId>| #[trigger] poly.contains_key(key) && is_perm(terms.tms(key@), m);
            lemma_coef_perm(q, terms.tms(key@), m);
            lemma_coef_perm(q2, terms.tms(key@), m);
        } else {
            assert(!(coef(q, m) != 0));
            assert(!(coef(q2, m) != 0));
        }
    }
}
@*/

/// These atoms and those, in order, each list being in order already.
fn merged_atoms(left: &[TermId], /*@ Ghost(terms): Ghost<Terms>, @*/ right: &[TermId]) -> Vec<TermId> /*@ named out @*/
/*@
    requires
        terms.all_held(left@),
        terms.all_held(right@),
        atoms_sorted(left@),
        atoms_sorted(right@),
    ensures
        terms.all_held(out@),
        atoms_sorted(out@),
        is_perm(terms.tms(out@), terms.tms(left@) + terms.tms(right@)),
@*/ {
    /*@
    proof {
        assert(terms.tms(Seq::<TermId>::empty()) =~= Seq::<Tm>::empty());
        assert(left@.take(0) =~= Seq::<TermId>::empty());
        assert(right@.take(0) =~= Seq::<TermId>::empty());
        broadcast use vstd::seq_lib::group_to_multiset_ensures;
        broadcast use vstd::multiset::group_multiset_axioms;
        assert(Seq::<Tm>::empty().to_multiset().add(Seq::<Tm>::empty().to_multiset()) =~= Seq::<Tm>::empty().to_multiset());
    }
    @*/
    let mut out: Vec<TermId> = Vec::new();
    /*@ proof { assert(out@ =~= Seq::<TermId>::empty()); } @*/
    let mut at_left: usize = 0;
    let mut at_right: usize = 0;
    while at_left < left.len() || at_right < right.len()
    /*@
        invariant
            terms.all_held(left@),
            terms.all_held(right@),
            atoms_sorted(left@),
            atoms_sorted(right@),
            0 <= at_left <= left@.len(),
            0 <= at_right <= right@.len(),
            terms.all_held(out@),
            atoms_sorted(out@),
            forall|i: int, j: int| 0 <= i < out@.len() && at_left <= j < left@.len()
                ==> #[trigger] out@[i].at() <= #[trigger] left@[j].at(),
            forall|i: int, j: int| 0 <= i < out@.len() && at_right <= j < right@.len()
                ==> #[trigger] out@[i].at() <= #[trigger] right@[j].at(),
            terms.tms(out@).to_multiset()
                == terms.tms(left@.take(at_left as int)).to_multiset().add(terms.tms(right@.take(at_right as int)).to_multiset()),
        decreases left@.len() - at_left + right@.len() - at_right,
    @*/
    {
        /*@ let ghost before = out@; let ghost (was_left, was_right) = (at_left as int, at_right as int); @*/
        let take_left = at_right >= right.len()
            || (at_left < left.len() && id_at(left, at_left).comes_before(id_at(right, at_right)));
        if take_left {
            let id = id_at(left, at_left);
            /*@
            proof {
                assert(left@[was_left] == id);
                assert forall|j: int| was_right <= j < right@.len() implies id.at() <= #[trigger] right@[j].at() by {
                    assert(right@[was_right].at() <= right@[j].at());
                }
                assert forall|j: int| was_left <= j < left@.len() implies id.at() <= #[trigger] left@[j].at() by {
                    assert(left@[was_left].at() <= left@[j].at());
                }
            }
            @*/
            out.push(id);
            at_left = at_left.saturating_add(1);
            /*@
            proof {
                broadcast use vstd::multiset::group_multiset_axioms;
                assert(out@ == before.push(id));
                lemma_tms_push(terms, before, id);
                assert(left@.take(at_left as int) =~= left@.take(was_left).push(id));
                lemma_tms_push(terms, left@.take(was_left), id);
                let (a, b) = (terms.tms(left@.take(was_left)).to_multiset(), terms.tms(right@.take(was_right)).to_multiset());
                assert(a.insert(terms.tm(id)).add(b) =~= a.add(b).insert(terms.tm(id)));
                assert forall|i: int| 0 <= i < out@.len() implies terms.holds(#[trigger] out@[i]) by {
                    if i < before.len() {
                        assert(out@[i] == before[i]);
                    }
                }
                assert forall|i: int, j: int| 0 <= i <= j < out@.len() implies #[trigger] out@[i].at() <= #[trigger] out@[j].at() by {
                    if i < before.len() && j < before.len() {
                        assert(out@[i] == before[i] && out@[j] == before[j]);
                    } else if i < before.len() {
                        assert(out@[i] == before[i]);
                        assert(before[i].at() <= left@[was_left].at());
                    }
                }
                assert forall|i: int, j: int| 0 <= i < out@.len() && at_left <= j < left@.len()
                    implies #[trigger] out@[i].at() <= #[trigger] left@[j].at() by {
                    if i < before.len() {
                        assert(out@[i] == before[i]);
                        assert(before[i].at() <= left@[j].at());
                    }
                }
                assert forall|i: int, j: int| 0 <= i < out@.len() && at_right <= j < right@.len()
                    implies #[trigger] out@[i].at() <= #[trigger] right@[j].at() by {
                    if i < before.len() {
                        assert(out@[i] == before[i]);
                        assert(before[i].at() <= right@[j].at());
                    }
                }
            }
            @*/
        } else {
            let id = id_at(right, at_right);
            /*@
            proof {
                assert(right@[was_right] == id);
                assert forall|j: int| was_left <= j < left@.len() implies id.at() <= #[trigger] left@[j].at() by {
                    assert(left@[was_left].at() <= left@[j].at());
                }
                assert forall|j: int| was_right <= j < right@.len() implies id.at() <= #[trigger] right@[j].at() by {
                    assert(right@[was_right].at() <= right@[j].at());
                }
            }
            @*/
            out.push(id);
            at_right = at_right.saturating_add(1);
            /*@
            proof {
                broadcast use vstd::multiset::group_multiset_axioms;
                assert(out@ == before.push(id));
                lemma_tms_push(terms, before, id);
                assert(right@.take(at_right as int) =~= right@.take(was_right).push(id));
                lemma_tms_push(terms, right@.take(was_right), id);
                let (a, b) = (terms.tms(left@.take(was_left)).to_multiset(), terms.tms(right@.take(was_right)).to_multiset());
                assert(a.add(b.insert(terms.tm(id))) =~= a.add(b).insert(terms.tm(id)));
                assert forall|i: int| 0 <= i < out@.len() implies terms.holds(#[trigger] out@[i]) by {
                    if i < before.len() {
                        assert(out@[i] == before[i]);
                    }
                }
                assert forall|i: int, j: int| 0 <= i <= j < out@.len() implies #[trigger] out@[i].at() <= #[trigger] out@[j].at() by {
                    if i < before.len() && j < before.len() {
                        assert(out@[i] == before[i] && out@[j] == before[j]);
                    } else if i < before.len() {
                        assert(out@[i] == before[i]);
                        assert(before[i].at() <= right@[was_right].at());
                    }
                }
                assert forall|i: int, j: int| 0 <= i < out@.len() && at_left <= j < left@.len()
                    implies #[trigger] out@[i].at() <= #[trigger] left@[j].at() by {
                    if i < before.len() {
                        assert(out@[i] == before[i]);
                        assert(before[i].at() <= left@[j].at());
                    }
                }
                assert forall|i: int, j: int| 0 <= i < out@.len() && at_right <= j < right@.len()
                    implies #[trigger] out@[i].at() <= #[trigger] right@[j].at() by {
                    if i < before.len() {
                        assert(out@[i] == before[i]);
                        assert(before[i].at() <= right@[j].at());
                    }
                }
            }
            @*/
        }
    }
    /*@
    proof {
        assert(left@.take(left@.len() as int) =~= left@);
        assert(right@.take(right@.len() as int) =~= right@);
        vstd::seq_lib::lemma_multiset_commutative(terms.tms(left@), terms.tms(right@));
    }
    @*/
    out
}

/// Adds each monomial of a part to a polynomial, or takes each one away.
fn add_part(
    polynomial: &mut Polynomial,
    part: &Polynomial,
    negate: bool,
    limit: Limit<Count>,
    /*@ Ghost(terms): Ghost<Terms>, @*/
    /*@ Ghost(q): Ghost<Poly>, @*/
    /*@ Ghost(p): Ghost<Poly>, @*/
) -> Result<(), Why> /*@ named done @*/
/*@
    requires
        terms.well(),
        says(terms, old(polynomial)@, q),
        says(terms, part@, p),
    ensures
        done is Ok ==> says(terms, final(polynomial)@, lean::poly_add(q, lean::poly_scale(sign_of(negate), p))),
@*/ {
    /*@ proof { terms.lemma_keys_lawful(); } @*/
    let entries = entries_of(part);
    /*@
    let ghost e = raw(terms, entries@);
    let ghost s = sign_of(negate);
    let ghost mut acc: Poly = q;
    proof {
        assert(e.take(0) =~= Seq::<(Seq<Tm>, int)>::empty());
        assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) == coef(q, m) + s * coef(e.take(0), m) by {
            assert(coef(e.take(0), m) == 0);
            assert(s * 0 == 0) by (nonlinear_arith);
        }
    }
    @*/
    let mut at: usize = 0;
    while at < entries.len()
    /*@
        invariant
            terms.well(),
            temper_step::terms::keys_are_lawful(),
            says(terms, part@, p),
            lists_map(entries@, part@),
            e == raw(terms, entries@),
            s == sign_of(negate),
            0 <= at <= entries@.len(),
            says(terms, polynomial@, acc),
            forall|m: Seq<Tm>| #[trigger] coef(acc, m) == coef(q, m) + s * coef(e.take(at as int), m),
        decreases entries@.len() - at,
    @*/
    {
        let Some((atoms, coefficient)) = entries.as_slice().get(at) else {
            return Err(Why::SideConditionFails);
        };
        let amount = if negate {
            0_i128.checked_sub(*coefficient)
        } else {
            Some(*coefficient)
        };
        let Some(amount) = amount else {
            return Err(Why::NumberTooLarge);
        };
        let copy = atoms.clone();
        /*@
        let ghost i = at as int;
        proof {
            assert(entries@[i].0 == *atoms);
            assert(copy@ =~= atoms@);
            assert(temper_step::terms::same_ids(copy, *atoms));
            assert(part@.contains_key(*atoms));
            assert(e[i] == (terms.tms(atoms@), *coefficient as int));
            assert(amount as int == s * e[i].1);
        }
        @*/
        add_monomial(
            polynomial, copy, amount, limit, /*@ Ghost(terms), @*/ /*@ Ghost(acc), @*/
        )?;
        at = at.saturating_add(1);
        /*@
        proof {
            let next = seq![(e[i].0, s * e[i].1)] + acc;
            assert forall|m: Seq<Tm>| #[trigger] coef(next, m) == coef(q, m) + s * coef(e.take(at as int), m) by {
                lemma_part_step(q, s, e, i, acc, m);
            }
            acc = next;
        }
        @*/
    }
    /*@
    proof {
        assert(e.take(at as int) =~= e);
        lemma_raw_is_same(terms, entries@, part@, p);
        let whole = lean::poly_add(q, lean::poly_scale(s, p));
        assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) == coef(whole, m) by {
            lemma_coef_add(q, lean::poly_scale(s, p), m);
            lemma_coef_scale(s, p, m);
            assert(coef(e, m) == coef(p, m));
        }
        lemma_says_same(terms, polynomial@, acc, whole);
    }
    @*/
    Ok(())
}

/// Two polynomials multiplied.
fn multiply(
    left: &Polynomial,
    right: &Polynomial,
    limit: Limit<Count>,
    /*@ Ghost(terms): Ghost<Terms>, @*/
    /*@ Ghost(ql): Ghost<Poly>, @*/
    /*@ Ghost(qr): Ghost<Poly>, @*/
) -> Result<Polynomial, Why> /*@ named out @*/
/*@
    requires
        terms.well(),
        says(terms, left@, ql),
        says(terms, right@, qr),
    ensures
        out matches Ok(product) ==> says(terms, product@, lean::poly_mul(ql, qr)),
@*/ {
    /*@ proof { terms.lemma_keys_lawful(); } @*/
    let left_entries = entries_of(left);
    let right_entries = entries_of(right);
    let mut product = Polynomial::new();
    /*@
    let ghost el = raw(terms, left_entries@);
    let ghost er = raw(terms, right_entries@);
    let ghost mut acc: Poly = Seq::empty();
    proof {
        lemma_says_nothing(terms);
        assert(product@ =~= Map::<Vec<TermId>, i128>::empty());
        assert(el.take(0) =~= Seq::<(Seq<Tm>, int)>::empty());
        assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) == pair(el.take(0), lift(er, class_of(m))) by {
            assert(coef(acc, m) == 0);
        }
    }
    @*/
    let mut at_left: usize = 0;
    while at_left < left_entries.len()
    /*@
        invariant
            terms.well(),
            temper_step::terms::keys_are_lawful(),
            says(terms, left@, ql),
            says(terms, right@, qr),
            lists_map(left_entries@, left@),
            lists_map(right_entries@, right@),
            el == raw(terms, left_entries@),
            er == raw(terms, right_entries@),
            0 <= at_left <= left_entries@.len(),
            says(terms, product@, acc),
            forall|m: Seq<Tm>| #[trigger] coef(acc, m) == pair(el.take(at_left as int), lift(er, class_of(m))),
        decreases left_entries@.len() - at_left,
    @*/
    {
        let Some((left_atoms, left_coefficient)) = left_entries.as_slice().get(at_left) else {
            return Err(Why::SideConditionFails);
        };
        /*@
        let ghost l = at_left as int;
        let ghost lv = el[l].1;
        let ghost tl = el[l].0;
        proof {
            assert(left_entries@[l].0 == *left_atoms);
            assert(left_entries@[l].1 == *left_coefficient);
            assert(left@.contains_key(*left_atoms));
            assert(el[l] == (terms.tms(left_atoms@), *left_coefficient as int));
            assert(er.take(0) =~= Seq::<(Seq<Tm>, int)>::empty());
            assert forall|m: Seq<Tm>| #[trigger] coef(acc, m)
                == pair(el.take(l), lift(er, class_of(m))) + lv * pair(er.take(0), shift(class_of(m), tl)) by {
                assert(pair(er.take(0), shift(class_of(m), tl)) == 0);
                assert(lv * 0 == 0) by (nonlinear_arith);
            }
        }
        @*/
        let mut at_right: usize = 0;
        while at_right < right_entries.len()
        /*@
            invariant
                terms.well(),
                temper_step::terms::keys_are_lawful(),
                says(terms, left@, ql),
                says(terms, right@, qr),
                lists_map(left_entries@, left@),
                lists_map(right_entries@, right@),
                el == raw(terms, left_entries@),
                er == raw(terms, right_entries@),
                0 <= l < el.len(),
                l == at_left,
                at_left < left_entries@.len(),
                left_entries@[l].0 == *left_atoms,
                left@.contains_key(*left_atoms),
                lv == *left_coefficient as int,
                lv == el[l].1,
                tl == el[l].0,
                tl == terms.tms(left_atoms@),
                0 <= at_right <= right_entries@.len(),
                says(terms, product@, acc),
                forall|m: Seq<Tm>| #[trigger] coef(acc, m)
                    == pair(el.take(l), lift(er, class_of(m))) + lv * pair(er.take(at_right as int), shift(class_of(m), tl)),
            decreases right_entries@.len() - at_right,
        @*/
        {
            let Some((right_atoms, right_coefficient)) = right_entries.as_slice().get(at_right) else {
                return Err(Why::SideConditionFails);
            };
            /*@
            let ghost r = at_right as int;
            proof {
                assert(right_entries@[r].0 == *right_atoms);
                assert(right_entries@[r].1 == *right_coefficient);
                assert(right@.contains_key(*right_atoms));
                assert(er[r] == (terms.tms(right_atoms@), *right_coefficient as int));
            }
            @*/
            let atoms = merged_atoms(left_atoms.as_slice(), /*@ Ghost(terms), @*/ right_atoms.as_slice());
            let Some(coefficient) = left_coefficient.checked_mul(*right_coefficient) else {
                return Err(Why::NumberTooLarge);
            };
            /*@ let ghost t = terms.tms(atoms@); @*/
            add_monomial(
                &mut product,
                atoms,
                coefficient,
                limit, /*@ Ghost(terms), @*/ /*@ Ghost(acc), @*/
            )?;
            at_right = at_right.saturating_add(1);
            /*@
            proof {
                let next = seq![(t, lv * er[r].1)] + acc;
                assert(coefficient as int == lv * er[r].1);
                assert forall|m: Seq<Tm>| #[trigger] coef(next, m)
                    == pair(el.take(l), lift(er, class_of(m))) + lv * pair(er.take(at_right as int), shift(class_of(m), tl)) by {
                    lemma_product_step(el, l, er, r, acc, t, m);
                }
                acc = next;
            }
            @*/
        }
        at_left = at_left.saturating_add(1);
        /*@
        proof {
            assert(er.take(at_right as int) =~= er);
            assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) == pair(el.take(at_left as int), lift(er, class_of(m))) by {
                lemma_product_row(el, l, er, acc, m);
            }
        }
        @*/
    }
    /*@
    proof {
        assert(el.take(at_left as int) =~= el);
        lemma_raw_is_same(terms, left_entries@, left@, ql);
        lemma_raw_is_same(terms, right_entries@, right@, qr);
        lemma_mul_congruent(el, ql, er, qr);
        let whole = lean::poly_mul(ql, qr);
        assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) == coef(whole, m) by {
            lemma_class_respects(m);
            lemma_pair_mul(el, er, class_of(m));
            assert(coef(lean::poly_mul(el, er), m) == coef(whole, m));
        }
        lemma_says_same(terms, product@, acc, whole);
    }
    @*/
    Ok(product)
}

/// A term's polynomial normal form. Anything not arithmetic is an atom, whatever is inside it.
fn normal_form(terms: &Terms, term: TermId, limit: Limit<Count>, depth: DepthLeft) -> Result<Polynomial, Why> /*@ named out @*/
/*@
    requires
        terms.well(),
    ensures
        out matches Ok(p) ==> terms.holds(term) && says(*terms, p@, lean::normal_form(terms.tm(term))),
    decreases
        depth.levels(),
@*/ {
    let mut polynomial = Polynomial::new();
    /*@
    let ghost none: Poly = Seq::empty();
    proof {
        lemma_says_nothing(*terms);
        assert(polynomial@ =~= Map::<Vec<TermId>, i128>::empty());
    }
    @*/
    let (op, args) = match terms.node(term)? {
        Node::Op { op, args } => (*op, args),
        Node::Int(value) => {
            let nothing: Vec<TermId> = Vec::new();
            /*@
            proof {
                assert(nothing@ =~= Seq::<TermId>::empty());
                assert(terms.tms(nothing@) =~= Seq::<Tm>::empty());
            }
            @*/
            add_monomial(
                &mut polynomial,
                nothing,
                *value,
                limit, /*@ Ghost(*terms), @*/ /*@ Ghost(none), @*/
            )?;
            /*@ proof { assert(seq![(Seq::<Tm>::empty(), *value as int)] + none =~= lean::normal_form(terms.tm(term))); } @*/
            return Ok(polynomial);
        }
        Node::Bool(_)
        | Node::Var { .. }
        | Node::Call { .. }
        | Node::Is { .. }
        | Node::Quantified { .. }
        | Node::Purified { .. }
        | Node::Witness { .. } => {
            return atom_of(polynomial, term, /*@ Ghost(*terms), @*/ limit);
        }
    };
    if !matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Neg) {
        return atom_of(polynomial, term, /*@ Ghost(*terms), @*/ limit);
    }
    let below = depth.deeper()?;
    /*@ let ghost ts = terms.tms(args@); @*/
    let mut parts: Vec<Polynomial> = Vec::new();
    let mut at: usize = 0;
    while at < args.len()
    /*@
        invariant
            terms.well(),
            terms.all_held(args@),
            ts == terms.tms(args@),
            below.levels() < depth.levels(),
            0 <= at <= args@.len(),
            parts@.len() == at,
            forall|k: int| 0 <= k < at ==> says(*terms, #[trigger] parts@[k]@, lean::normal_form(ts[k])),
        decreases args@.len() - at,
    @*/
    {
        /*@ proof { assert(ts[at as int] == terms.tm(args@[at as int])); } @*/
        let part = normal_form(terms, id_at(args, at), limit, below.child())?;
        /*@ let ghost before = parts@; @*/
        parts.push(part);
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at implies says(*terms, #[trigger] parts@[k]@, lean::normal_form(ts[k])) by {
                if k < at - 1 {
                    assert(parts@[k] == before[k]);
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert(terms.tm(term) == Tm::App(Head::Op(op), ts));
    }
    @*/
    match (op, parts.as_slice()) {
        (Op::Neg, [part]) => {
            /*@
            proof {
                let (nf, whole) = (lean::normal_form(ts[0]), lean::poly_add(none, lean::poly_scale(-1, lean::normal_form(ts[0]))));
                assert(parts@[0] == *part);
            }
            @*/
            add_part(
                &mut polynomial,
                part,
                true,
                limit, /*@ Ghost(*terms), @*/ /*@ Ghost(none), @*/ /*@ Ghost(lean::normal_form(ts[0])), @*/
            )?;
            /*@
            proof {
                let nf = lean::poly_scale(-1, lean::normal_form(ts[0]));
                assert forall|m: Seq<Tm>| #[trigger] coef(lean::poly_add(none, nf), m) == coef(nf, m) by {
                    lemma_coef_add(none, nf, m);
                    assert(coef(none, m) == 0);
                }
                lemma_says_same(*terms, polynomial@, lean::poly_add(none, nf), nf);
            }
            @*/
        }
        (Op::Sub, [left, right]) => {
            /*@
            proof {
                assert(parts@[0] == *left);
                assert(parts@[1] == *right);
            }
            let ghost first = lean::poly_add(none, lean::poly_scale(1, lean::normal_form(ts[0])));
            @*/
            add_part(
                &mut polynomial,
                left,
                false,
                limit, /*@ Ghost(*terms), @*/ /*@ Ghost(none), @*/ /*@ Ghost(lean::normal_form(ts[0])), @*/
            )?;
            add_part(
                &mut polynomial,
                right,
                true,
                limit, /*@ Ghost(*terms), @*/ /*@ Ghost(first), @*/ /*@ Ghost(lean::normal_form(ts[1])), @*/
            )?;
            /*@
            proof {
                let (nf0, nf1) = (lean::normal_form(ts[0]), lean::normal_form(ts[1]));
                let got = lean::poly_add(first, lean::poly_scale(-1, nf1));
                let want = lean::poly_add(nf0, lean::poly_scale(-1, nf1));
                assert forall|m: Seq<Tm>| #[trigger] coef(got, m) == coef(want, m) by {
                    lemma_coef_add(first, lean::poly_scale(-1, nf1), m);
                    lemma_coef_add(none, lean::poly_scale(1, nf0), m);
                    lemma_coef_scale(1, nf0, m);
                    lemma_coef_add(nf0, lean::poly_scale(-1, nf1), m);
                    assert(coef(none, m) == 0);
                }
                lemma_says_same(*terms, polynomial@, got, want);
            }
            @*/
        }
        (Op::Add, list) => {
            /*@
            let ghost mut acc: Poly = none;
            proof {
                assert(ts.skip(0) =~= ts);
                assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) + coef(lean::sum_form(ts.skip(0)), m) == coef(lean::sum_form(ts), m) by {
                    assert(coef(acc, m) == 0);
                }
            }
            @*/
            let mut next: usize = 0;
            while next < list.len()
            /*@
                invariant
                    terms.well(),
                    ts.len() == list@.len(),
                    forall|k: int| 0 <= k < list@.len() ==> says(*terms, #[trigger] list@[k]@, lean::normal_form(ts[k])),
                    0 <= next <= list@.len(),
                    says(*terms, polynomial@, acc),
                    forall|m: Seq<Tm>| #[trigger] coef(acc, m) + coef(lean::sum_form(ts.skip(next as int)), m) == coef(lean::sum_form(ts), m),
                decreases list@.len() - next,
            @*/
            {
                /*@ let ghost i = next as int; let ghost nf = lean::normal_form(ts[i]); @*/
                let Some(part) = list.get(next) else {
                    return Err(Why::SideConditionFails);
                };
                add_part(
                    &mut polynomial,
                    part,
                    false,
                    limit, /*@ Ghost(*terms), @*/ /*@ Ghost(acc), @*/ /*@ Ghost(nf), @*/
                )?;
                next = next.saturating_add(1);
                /*@
                proof {
                    let grown = lean::poly_add(acc, lean::poly_scale(1, nf));
                    let rest = ts.skip(i);
                    assert(rest[0] == ts[i]);
                    assert(rest.drop_first() =~= ts.skip(i + 1));
                    assert forall|m: Seq<Tm>| #[trigger] coef(grown, m) + coef(lean::sum_form(ts.skip(i + 1)), m) == coef(lean::sum_form(ts), m) by {
                        lemma_coef_add(acc, lean::poly_scale(1, nf), m);
                        lemma_coef_scale(1, nf, m);
                        lemma_coef_add(nf, lean::sum_form(ts.skip(i + 1)), m);
                        assert(lean::sum_form(rest) == lean::poly_add(nf, lean::sum_form(ts.skip(i + 1))));
                        assert(coef(acc, m) + coef(lean::sum_form(rest), m) == coef(lean::sum_form(ts), m));
                    }
                    acc = grown;
                }
                @*/
            }
            /*@
            proof {
                assert(ts.skip(next as int) =~= Seq::<Tm>::empty());
                assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) == coef(lean::sum_form(ts), m) by {
                    assert(coef(lean::sum_form(ts.skip(next as int)), m) == 0);
                }
                lemma_says_same(*terms, polynomial@, acc, lean::sum_form(ts));
            }
            @*/
        }
        (Op::Mul, list) => {
            let nothing: Vec<TermId> = Vec::new();
            /*@
            let ghost one: Poly = seq![(Seq::<Tm>::empty(), 1int)];
            proof {
                assert(nothing@ =~= Seq::<TermId>::empty());
                assert(terms.tms(nothing@) =~= Seq::<Tm>::empty());
            }
            @*/
            add_monomial(
                &mut polynomial,
                nothing,
                1,
                limit, /*@ Ghost(*terms), @*/ /*@ Ghost(none), @*/
            )?;
            /*@
            let ghost mut acc: Poly = one;
            proof {
                assert(seq![(Seq::<Tm>::empty(), 1int)] + none =~= one);
                assert(ts.skip(0) =~= ts);
                lemma_mul_one(lean::product_form(ts));
            }
            @*/
            let mut next: usize = 0;
            while next < list.len()
            /*@
                invariant
                    terms.well(),
                    ts.len() == list@.len(),
                    forall|k: int| 0 <= k < list@.len() ==> says(*terms, #[trigger] list@[k]@, lean::normal_form(ts[k])),
                    0 <= next <= list@.len(),
                    says(*terms, polynomial@, acc),
                    same_coef(lean::poly_mul(acc, lean::product_form(ts.skip(next as int))), lean::product_form(ts)),
                decreases list@.len() - next,
            @*/
            {
                /*@ let ghost i = next as int; let ghost nf = lean::normal_form(ts[i]); @*/
                let Some(part) = list.get(next) else {
                    return Err(Why::SideConditionFails);
                };
                polynomial = multiply(
                    &polynomial,
                    part,
                    limit, /*@ Ghost(*terms), @*/ /*@ Ghost(acc), @*/ /*@ Ghost(nf), @*/
                )?;
                next = next.saturating_add(1);
                /*@
                proof {
                    let rest = ts.skip(i);
                    let after = lean::product_form(ts.skip(i + 1));
                    assert(rest[0] == ts[i]);
                    assert(rest.drop_first() =~= ts.skip(i + 1));
                    assert(lean::product_form(rest) == lean::poly_mul(nf, after));
                    lemma_mul_assoc(acc, nf, after);
                    let grown = lean::poly_mul(acc, nf);
                    assert forall|m: Seq<Tm>| #[trigger] coef(lean::poly_mul(grown, after), m) == coef(lean::product_form(ts), m) by {
                        assert(coef(lean::poly_mul(grown, after), m) == coef(lean::poly_mul(acc, lean::product_form(rest)), m));
                    }
                    acc = grown;
                }
                @*/
            }
            /*@
            proof {
                assert(ts.skip(next as int) =~= Seq::<Tm>::empty());
                assert(lean::product_form(ts.skip(next as int)) == one);
                lemma_mul_one(acc);
                assert forall|m: Seq<Tm>| #[trigger] coef(acc, m) == coef(lean::product_form(ts), m) by {
                    assert(coef(lean::poly_mul(acc, one), m) == coef(acc, m));
                    assert(coef(lean::poly_mul(acc, one), m) == coef(lean::product_form(ts), m));
                }
                lemma_says_same(*terms, polynomial@, acc, lean::product_form(ts));
            }
            @*/
        }
        _ => return Err(Why::SideConditionFails),
    }
    Ok(polynomial)
}

/// A term as a monomial of itself.
fn atom_of(
    mut polynomial: Polynomial,
    term: TermId,
    /*@ Ghost(terms): Ghost<Terms>, @*/ limit: Limit<Count>,
) -> Result<Polynomial, Why> /*@ named out @*/
/*@
    requires
        terms.well(),
        terms.holds(term),
        polynomial@ == Map::<Vec<TermId>, i128>::empty(),
    ensures
        out matches Ok(p) ==> says(terms, p@, lean::poly_atom(terms.tm(term))),
@*/ {
    /*@
    let ghost none: Poly = Seq::empty();
    proof { lemma_says_nothing(terms); }
    @*/
    let atoms = Terms::list_of(&[term]);
    /*@
    proof {
        assert(atoms@ =~= seq![term]);
        assert(terms.tms(atoms@) =~= seq![terms.tm(term)]);
        assert(atoms_sorted(atoms@));
        assert(terms.all_held(atoms@));
    }
    @*/
    add_monomial(
        &mut polynomial,
        atoms,
        1,
        limit, /*@ Ghost(terms), @*/ /*@ Ghost(none), @*/
    )?;
    /*@ proof { assert(seq![(seq![terms.tm(term)], 1int)] + none =~= lean::poly_atom(terms.tm(term))); } @*/
    Ok(polynomial)
}

/// Whether every monomial of one polynomial is in another with its coefficient.
fn holds_each(small: &Polynomial, big: &Polynomial) -> bool /*@ named all @*/
/*@
    requires
        temper_step::terms::keys_are_lawful(),
    ensures
        all ==> forall|key: Vec<TermId>| #[trigger] small@.contains_key(key) ==> big@.contains_key(key) && big@[key] == small@[key],
@*/ {
    let entries = entries_of(small);
    let mut at: usize = 0;
    while at < entries.len()
    /*@
        invariant
            temper_step::terms::keys_are_lawful(),
            lists_map(entries@, small@),
            0 <= at <= entries@.len(),
            forall|i: int| 0 <= i < at ==> #[trigger] big@.contains_key(entries@[i].0) && big@[entries@[i].0] == entries@[i].1,
        decreases entries@.len() - at,
    @*/
    {
        let Some((atoms, coefficient)) = entries.as_slice().get(at) else {
            return false;
        };
        /*@ let ghost place = at as int; proof { assert(entries@[place].0 == *atoms); assert(entries@[place].1 == *coefficient); } @*/
        match big.get(atoms) {
            Some(found) if *found == *coefficient => {}
            _ => return false,
        }
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|i: int| 0 <= i < at implies #[trigger] big@.contains_key(entries@[i].0) && big@[entries@[i].0] == entries@[i].1 by {
                if i == place {
                    assert(big@.contains_key(*atoms));
                }
            }
        }
        @*/
    }
    true
}

/// `arith_poly_norm`: (= a b) for integer terms with one normal form.
pub fn arith_poly_norm(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::arith_poly_norm(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*equality));
        assert(terms.holds(*equality));
    }
    @*/
    let Some((left, right)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if terms.sort_of(left)? != INT {
        return Err(Why::ArgumentsDoNotFit);
    }
    /*@
    proof {
        terms.lemma_held_sorted(*equality);
        temper_step::terms::lemma_eq_sorted(terms.sig(), terms.tm(left), terms.tm(right));
    }
    @*/
    let left_form = normal_form(terms, left, terms.monomials(), terms.depth())?;
    let right_form = normal_form(terms, right, terms.monomials(), terms.depth())?;
    /*@ proof { terms.lemma_keys_lawful(); } @*/
    if !holds_each(&left_form, &right_form) || !holds_each(&right_form, &left_form) {
        return Err(Why::SideConditionFails);
    }
    /*@
    proof {
        assert(left_form@ =~= right_form@);
        let (a, b) = (terms.tm(left), terms.tm(right));
        lemma_says_one(*terms, left_form@, lean::normal_form(a), lean::normal_form(b));
        lemma_difference_is_zero(a, b);
    }
    @*/
    Ok(*equality)
}

/*@ } @*/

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
        let Node::Op { op, args } = terms.node(id_at(premises, at))? else {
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

/// The two sides of a term, if it is this operator over two.
fn sides_of(terms: &Terms, term: TermId, op: Op) -> Result<Option<(TermId, TermId)>, Why> /*@ named found @*/
/*@
    requires
        terms.well(),
    ensures
        found matches Ok(Some((a, b))) ==> {
            &&& terms.holds(term)
            &&& terms.holds(a)
            &&& terms.holds(b)
            &&& terms.tm(term) == Tm::App(Head::Op(op), seq![terms.tm(a), terms.tm(b)])
        },
        found matches Ok(None) ==> terms.holds(term) && !lean::is_binary(terms.tm(term), op),
@*/ {
    let Some(sides) = terms.op_args(term, op)? else {
        return Ok(None);
    };
    let [left, right] = sides else {
        /*@ proof { assert(terms.tms(sides@).len() == sides@.len()); } @*/
        return Ok(None);
    };
    /*@
    proof {
        assert(sides@[0] == *left);
        assert(sides@[1] == *right);
        assert(terms.holds(sides@[0]));
        assert(terms.holds(sides@[1]));
        assert(terms.tms(sides@) =~= seq![terms.tm(*left), terms.tm(*right)]);
    }
    @*/
    Ok(Some((*left, *right)))
}

/// The relation a literal says does not hold of two terms: `(not (r a b))` says `r` doesn't, for `=`, `<` or `>`,
/// `(>= a b)` says `<` doesn't, and `(<= a b)` says `>` doesn't.
fn relation_denied(terms: &Terms, literal: TermId) -> Result<Option<(Op, TermId, TermId)>, Why> /*@ named found @*/
/*@
    requires
        terms.well(),
    ensures
        found matches Ok(Some((r, a, b))) ==> {
            &&& terms.holds(literal)
            &&& terms.holds(a)
            &&& terms.holds(b)
            &&& lean::relation_denied(terms.tm(literal)) == Some((r, terms.tm(a), terms.tm(b)))
        },
@*/ {
    if let Some((a, b)) = sides_of(terms, literal, Op::Ge)? {
        /*@ proof { assert(lean::is_binary(terms.tm(literal), Op::Ge)); } @*/
        return Ok(Some((Op::Lt, a, b)));
    }
    if let Some((a, b)) = sides_of(terms, literal, Op::Le)? {
        /*@ proof { assert(lean::is_binary(terms.tm(literal), Op::Le)); } @*/
        return Ok(Some((Op::Gt, a, b)));
    }
    let Some(under) = terms.negated(literal)? else {
        return Ok(None);
    };
    /*@
    proof {
        assert(!lean::is_binary(terms.tm(literal), Op::Ge));
        assert(!lean::is_binary(terms.tm(literal), Op::Le));
        assert(lean::is_op(terms.tm(literal), Op::Not));
        assert(terms.tm(literal)->App_1.len() == 1);
        assert(lean::under_not(terms.tm(literal)) == terms.tm(under));
    }
    @*/
    if let Some((a, b)) = sides_of(terms, under, Op::Eq)? {
        return Ok(Some((Op::Eq, a, b)));
    }
    if let Some((a, b)) = sides_of(terms, under, Op::Lt)? {
        return Ok(Some((Op::Lt, a, b)));
    }
    if let Some((a, b)) = sides_of(terms, under, Op::Gt)? {
        return Ok(Some((Op::Gt, a, b)));
    }
    Ok(None)
}

/// `arith_trichotomy`: two literals denying two of `=`, `<` and `>` of the same terms, in that order, give the third.
pub fn arith_trichotomy(terms: &mut Terms, premises: &[TermId]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        old(terms).all_held(premises@),
    ensures
        gives(*old(terms), *final(terms), made, lean::arith_trichotomy(old(terms).tms(premises@))),
@*/ {
    let [first, second] = premises else {
        return Err(Why::PremisesDoNotFit);
    };
    /*@
    let ghost before = *terms;
    proof {
        assert(premises@[0] == *first);
        assert(premises@[1] == *second);
        assert(before.tms(premises@)[0] == before.tm(*first));
        assert(before.tms(premises@)[1] == before.tm(*second));
    }
    @*/
    let Some((r, a, b)) = relation_denied(terms, *first)? else {
        return Err(Why::PremisesDoNotFit);
    };
    let Some((s, c, d)) = relation_denied(terms, *second)? else {
        return Err(Why::PremisesDoNotFit);
    };
    if a != c || b != d {
        return Err(Why::SideConditionFails);
    }
    let third = match (r, s) {
        (Op::Eq, Op::Lt) => Op::Gt,
        (Op::Eq, Op::Gt) => Op::Lt,
        (Op::Lt, Op::Gt) => Op::Eq,
        _ => return Err(Why::SideConditionFails),
    };
    let parts = Terms::list_of(&[a, b]);
    /*@
    proof {
        assert(lean::third_relation(r, s) == Some(third));
        assert(before.tms(parts@) =~= seq![before.tm(a), before.tm(b)]);
    }
    @*/
    Ok(terms.op(third, parts)?)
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

/// `int_geq_scaled`: over integers, `(>= (* c x) k)` for a literal `c` is `(>= x n)`, for the least `n` whose multiple by
/// `c` reaches `k`. That one is the least, of `n` and the number before it, says `c` is positive.
pub fn int_geq_scaled(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::int_geq_scaled(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*equality));
        assert(arg_trees(*terms, args@).len() == 1);
    }
    @*/
    let Some((scaled, plain)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let (Some(scaled_sides), Some(plain_sides)) = (terms.op_args(scaled, Op::Ge)?, terms.op_args(plain, Op::Ge)?)
    else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let ([product, bound], [variable, least]) = (scaled_sides, plain_sides) else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(scaled_sides@[0] == *product);
        assert(scaled_sides@[1] == *bound);
        assert(plain_sides@[0] == *variable);
        assert(plain_sides@[1] == *least);
        assert(terms.tms(scaled_sides@) =~= seq![terms.tm(*product), terms.tm(*bound)]);
        assert(terms.tms(plain_sides@) =~= seq![terms.tm(*variable), terms.tm(*least)]);
    }
    @*/
    let Some(factors) = terms.op_args(*product, Op::Mul)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [coefficient, times] = factors else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(factors@[0] == *coefficient);
        assert(factors@[1] == *times);
        assert(terms.tms(factors@) =~= seq![terms.tm(*coefficient), terms.tm(*times)]);
    }
    @*/
    let (Node::Int(coefficient), Node::Int(bound), Node::Int(least)) =
        (terms.node(*coefficient)?, terms.node(*bound)?, terms.node(*least)?)
    else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if *times != *variable || terms.sort_of(*times)? != INT {
        return Err(Why::SideConditionFails);
    }
    let Some(below) = least.checked_sub(1) else {
        return Err(Why::NumberTooLarge);
    };
    let (Some(reached), Some(short)) = (coefficient.checked_mul(*least), coefficient.checked_mul(below)) else {
        return Err(Why::NumberTooLarge);
    };
    if reached < *bound || short >= *bound {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
}

/// `int_eq_scaled`: over integers, `(= (* c x) k)` is false when `c` is a literal and `k` lies strictly between the
/// multiples of `c` by `n` and by `n + 1`, for the `n` a proof gives, which says `c` is positive.
pub fn int_eq_scaled(terms: &mut Terms, args: &[Arg]) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        args_held(*old(terms), args@),
    ensures
        gives(*old(terms), *final(terms), made, lean::int_eq_scaled(old(terms).sig(), arg_trees(*old(terms), args@))),
@*/ {
    let [Arg::Term(equality), Arg::Term(between)] = args else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(args@[0] == Arg::Term(*equality));
        assert(args@[1] == Arg::Term(*between));
        assert(arg_trees(*terms, args@)[0] == terms.tm(*equality));
        assert(arg_trees(*terms, args@)[1] == terms.tm(*between));
        assert(arg_trees(*terms, args@).len() == 2);
    }
    @*/
    let Some((said, is_false)) = terms.eq_sides(*equality)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let Some(sides) = terms.op_args(said, Op::Eq)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [product, value] = sides else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(sides@[0] == *product);
        assert(sides@[1] == *value);
        assert(terms.tms(sides@) =~= seq![terms.tm(*product), terms.tm(*value)]);
    }
    @*/
    let Some(factors) = terms.op_args(*product, Op::Mul)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    let [coefficient, times] = factors else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@
    proof {
        assert(factors@[0] == *coefficient);
        assert(factors@[1] == *times);
        assert(terms.tms(factors@) =~= seq![terms.tm(*coefficient), terms.tm(*times)]);
    }
    @*/
    let (Node::Bool(false), Node::Int(coefficient), Node::Int(value), Node::Int(between)) = (
        terms.node(is_false)?,
        terms.node(*coefficient)?,
        terms.node(*value)?,
        terms.node(*between)?,
    ) else {
        return Err(Why::ArgumentsDoNotFit);
    };
    if terms.sort_of(*times)? != INT {
        return Err(Why::SideConditionFails);
    }
    let Some(above) = between.checked_add(1) else {
        return Err(Why::NumberTooLarge);
    };
    let (Some(lower), Some(upper)) = (coefficient.checked_mul(*between), coefficient.checked_mul(above)) else {
        return Err(Why::NumberTooLarge);
    };
    if lower >= *value || *value >= upper {
        return Err(Why::SideConditionFails);
    }
    Ok(*equality)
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
                if are_distinct_values(terms, id_at(left_args, at), id_at(right_args, at), below.child())? {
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
