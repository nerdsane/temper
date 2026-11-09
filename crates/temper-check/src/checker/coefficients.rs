//! Why Lean's polynomial normal form is one function of its monomials, whichever order a sum and a product are
//! worked out in. `arith.rs` keeps a polynomial as a sorted map and folds a product from the left, and Lean keeps a
//! list and folds it from the right, so what `arith::arith_poly_norm` proves of them goes through what is here: two
//! polynomials are one if each monomial has one coefficient in both (`same_coef`), and every operation Lean has
//! says what it does to that. It holds no code: rustc reads this file as comments.

/*@ verus! { @*/

/*@
use super::lean::*;
use temper_step::terms::{Head, Op, Tm};

/// A polynomial as a sum over its monomials of what `f` says of each.
pub open spec fn pair(p: Poly, f: spec_fn(Seq<Tm>) -> int) -> int
    decreases p.len(),
{
    if p.len() == 0 {
        0
    } else {
        p[0].1 * f(p[0].0) + pair(p.drop_first(), f)
    }
}

/// `f` can't tell the order of a monomial's atoms.
pub open spec fn respects(f: spec_fn(Seq<Tm>) -> int) -> bool {
    forall|a: Seq<Tm>, b: Seq<Tm>| #[trigger] is_perm(a, b) ==> f(a) == f(b)
}

/// One for a monomial of `m`'s atoms, and none for any other.
pub open spec fn class_of(m: Seq<Tm>) -> spec_fn(Seq<Tm>) -> int {
    |a: Seq<Tm>| if is_perm(a, m) { 1int } else { 0int }
}

/// A monomial's coefficient in a polynomial.
pub open spec fn coef(p: Poly, m: Seq<Tm>) -> int {
    pair(p, class_of(m))
}

/// Two polynomials are one polynomial.
pub open spec fn same_coef(p: Poly, q: Poly) -> bool {
    forall|m: Seq<Tm>| #[trigger] coef(p, m) == coef(q, m)
}

/// `f` with these atoms in front of what it reads.
pub open spec fn shift(f: spec_fn(Seq<Tm>) -> int, a: Seq<Tm>) -> spec_fn(Seq<Tm>) -> int {
    |b: Seq<Tm>| f(a + b)
}

/// What a monomial of `a` multiplied by `q` is worth to `f`.
pub open spec fn lift(q: Poly, f: spec_fn(Seq<Tm>) -> int) -> spec_fn(Seq<Tm>) -> int {
    |a: Seq<Tm>| pair(q, shift(f, a))
}

pub proof fn lemma_class_respects(m: Seq<Tm>)
    ensures
        respects(class_of(m)),
{
}

proof fn lemma_shift_respects(f: spec_fn(Seq<Tm>) -> int, a: Seq<Tm>)
    requires
        respects(f),
    ensures
        respects(shift(f, a)),
{
    broadcast use vstd::seq_lib::lemma_multiset_commutative;
    assert forall|b: Seq<Tm>, c: Seq<Tm>| #[trigger] is_perm(b, c) implies shift(f, a)(b) == shift(f, a)(c) by {
        assert((a + b).to_multiset() =~= a.to_multiset().add(b.to_multiset()));
        assert((a + c).to_multiset() =~= a.to_multiset().add(c.to_multiset()));
        assert(is_perm(a + b, a + c));
    }
}

proof fn lemma_pair_functions(p: Poly, f: spec_fn(Seq<Tm>) -> int, g: spec_fn(Seq<Tm>) -> int)
    requires
        forall|a: Seq<Tm>| #[trigger] f(a) == g(a),
    ensures
        pair(p, f) == pair(p, g),
    decreases p.len(),
{
    if p.len() > 0 {
        lemma_pair_functions(p.drop_first(), f, g);
        assert(f(p[0].0) == g(p[0].0));
    }
}

pub proof fn lemma_pair_add_monomial(p: Poly, a: Seq<Tm>, k: int, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
    ensures
        pair(add_monomial(p, a, k), f) == pair(p, f) + k * f(a),
    decreases p.len(),
{
    let added = add_monomial(p, a, k);
    if p.len() == 0 {
        assert(added[0] == (a, k));
        assert(added.drop_first() =~= Seq::<(Seq<Tm>, int)>::empty());
        assert(pair(Seq::<(Seq<Tm>, int)>::empty(), f) == 0);
    } else if is_perm(a, p[0].0) {
        assert(added[0] == (p[0].0, p[0].1 + k));
        assert(added.drop_first() =~= p.drop_first());
        assert(f(a) == f(p[0].0));
        let (j, x) = (p[0].1, f(p[0].0));
        assert((j + k) * x == j * x + k * x) by (nonlinear_arith);
    } else {
        lemma_pair_add_monomial(p.drop_first(), a, k, f);
        assert(added[0] == p[0]);
        assert(added.drop_first() =~= add_monomial(p.drop_first(), a, k));
    }
}

pub proof fn lemma_pair_add(p: Poly, q: Poly, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
    ensures
        pair(poly_add(p, q), f) == pair(p, f) + pair(q, f),
    decreases q.len(),
{
    if q.len() > 0 {
        lemma_pair_add_monomial(p, q[0].0, q[0].1, f);
        lemma_pair_add(add_monomial(p, q[0].0, q[0].1), q.drop_first(), f);
    }
}

pub proof fn lemma_pair_scale(k: int, p: Poly, f: spec_fn(Seq<Tm>) -> int)
    ensures
        pair(poly_scale(k, p), f) == k * pair(p, f),
    decreases p.len(),
{
    if p.len() > 0 {
        let scaled = poly_scale(k, p);
        assert(scaled[0] == (p[0].0, k * p[0].1));
        assert(scaled.drop_first() =~= poly_scale(k, p.drop_first()));
        lemma_pair_scale(k, p.drop_first(), f);
        let (j, x, r) = (p[0].1, f(p[0].0), pair(p.drop_first(), f));
        assert((k * j) * x + k * r == k * (j * x + r)) by (nonlinear_arith);
    }
}

pub proof fn lemma_pair_concat(p: Poly, q: Poly, f: spec_fn(Seq<Tm>) -> int)
    ensures
        pair(p + q, f) == pair(p, f) + pair(q, f),
    decreases p.len(),
{
    if p.len() > 0 {
        assert((p + q)[0] == p[0]);
        assert((p + q).drop_first() =~= p.drop_first() + q);
        lemma_pair_concat(p.drop_first(), q, f);
    } else {
        assert(p + q =~= q);
    }
}

proof fn lemma_pair_add_product(acc: Poly, a: Seq<Tm>, k: int, q: Poly, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
    ensures
        pair(add_product(acc, a, k, q), f) == pair(acc, f) + k * pair(q, shift(f, a)),
    decreases q.len(),
{
    if q.len() > 0 {
        let (b, j) = q[0];
        lemma_pair_add_monomial(acc, a + b, k * j, f);
        lemma_pair_add_product(add_monomial(acc, a + b, k * j), a, k, q.drop_first(), f);
        let (x, r) = (f(a + b), pair(q.drop_first(), shift(f, a)));
        assert(shift(f, a)(b) == x);
        assert((k * j) * x + k * r == k * (j * x + r)) by (nonlinear_arith);
    }
}

proof fn lemma_pair_mul_from(acc: Poly, p: Poly, q: Poly, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
    ensures
        pair(mul_from(acc, p, q), f) == pair(acc, f) + pair(p, lift(q, f)),
    decreases p.len(),
{
    if p.len() > 0 {
        lemma_pair_add_product(acc, p[0].0, p[0].1, q, f);
        lemma_pair_mul_from(add_product(acc, p[0].0, p[0].1, q), p.drop_first(), q, f);
        assert(lift(q, f)(p[0].0) == pair(q, shift(f, p[0].0)));
    }
}

/// What a product is worth is what each monomial of the left is worth against the right.
pub proof fn lemma_pair_mul(p: Poly, q: Poly, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
    ensures
        pair(poly_mul(p, q), f) == pair(p, lift(q, f)),
{
    lemma_pair_mul_from(seq![], p, q, f);
    assert(pair(Seq::<(Seq<Tm>, int)>::empty(), f) == 0);
}

/// A monomial's coefficient in a sum is the sum of its coefficients.
pub proof fn lemma_coef_add(p: Poly, q: Poly, m: Seq<Tm>)
    ensures
        coef(poly_add(p, q), m) == coef(p, m) + coef(q, m),
{
    lemma_class_respects(m);
    lemma_pair_add(p, q, class_of(m));
}

/// A monomial's coefficient in a multiple is that multiple of its coefficient.
pub proof fn lemma_coef_scale(k: int, p: Poly, m: Seq<Tm>)
    ensures
        coef(poly_scale(k, p), m) == k * coef(p, m),
{
    lemma_pair_scale(k, p, class_of(m));
}

/// `p` without any monomial of `a`'s atoms.
pub open spec fn without(p: Poly, a: Seq<Tm>) -> Poly
    decreases p.len(),
{
    if p.len() == 0 {
        p
    } else if is_perm(p[0].0, a) {
        without(p.drop_first(), a)
    } else {
        seq![p[0]] + without(p.drop_first(), a)
    }
}

proof fn lemma_without(p: Poly, a: Seq<Tm>, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
    ensures
        pair(p, f) == f(a) * coef(p, a) + pair(without(p, a), f),
        without(p, a).len() <= p.len(),
        forall|m: Seq<Tm>| #[trigger] coef(without(p, a), m) == (if is_perm(m, a) { 0 } else { coef(p, m) }),
    decreases p.len(),
{
    if p.len() > 0 {
        let rest = p.drop_first();
        lemma_without(rest, a, f);
        let (j, x, c) = (p[0].1, f(a), coef(rest, a));
        assert(class_of(a)(p[0].0) == (if is_perm(p[0].0, a) { 1int } else { 0int }));
        if is_perm(p[0].0, a) {
            assert(f(p[0].0) == x);
            assert(coef(p, a) == j * 1 + c);
            assert(j * x + x * c == x * (j * 1 + c)) by (nonlinear_arith);
        } else {
            assert(coef(p, a) == j * 0 + c);
            let spine = seq![p[0]] + without(rest, a);
            assert(spine[0] == p[0]);
            assert(spine.drop_first() =~= without(rest, a));
            assert(x * (j * 0 + c) == x * c) by (nonlinear_arith);
        }
        assert forall|m: Seq<Tm>| #[trigger] coef(without(p, a), m) == (if is_perm(m, a) { 0 } else { coef(p, m) }) by {
            assert(class_of(m)(p[0].0) == (if is_perm(p[0].0, m) { 1int } else { 0int }));
            assert(coef(without(rest, a), m) == (if is_perm(m, a) { 0 } else { coef(rest, m) }));
            if is_perm(p[0].0, a) {
                if !is_perm(m, a) {
                    assert(!is_perm(p[0].0, m));
                    assert(p[0].1 * 0 == 0) by (nonlinear_arith);
                }
            } else {
                let spine = seq![p[0]] + without(rest, a);
                assert(spine[0] == p[0]);
                assert(spine.drop_first() =~= without(rest, a));
                if is_perm(m, a) {
                    assert(!is_perm(p[0].0, m));
                    assert(p[0].1 * 0 == 0) by (nonlinear_arith);
                }
            }
        }
    } else {
        assert forall|m: Seq<Tm>| #[trigger] coef(without(p, a), m) == (if is_perm(m, a) { 0 } else { coef(p, m) }) by {
        }
    }
}

proof fn lemma_zero_pairs(p: Poly, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
        forall|m: Seq<Tm>| #[trigger] coef(p, m) == 0,
    ensures
        pair(p, f) == 0,
    decreases p.len(),
{
    if p.len() > 0 {
        let a = p[0].0;
        lemma_without(p, a, f);
        lemma_without_shrinks(p, a);
        assert(coef(p, a) == 0);
        assert(f(a) * 0 == 0) by (nonlinear_arith);
        assert forall|m: Seq<Tm>| #[trigger] coef(without(p, a), m) == 0 by {
            assert(coef(p, m) == 0);
        }
        lemma_zero_pairs(without(p, a), f);
    }
}

proof fn lemma_without_shrinks(p: Poly, a: Seq<Tm>)
    requires
        p.len() > 0,
        is_perm(p[0].0, a),
    ensures
        without(p, a).len() < p.len(),
{
    lemma_without(p.drop_first(), a, class_of(a));
    lemma_class_respects(a);
}

/// Two polynomials that are one are worth the same to whatever can't tell the order of atoms.
pub proof fn lemma_same_pairs(p: Poly, q: Poly, f: spec_fn(Seq<Tm>) -> int)
    requires
        same_coef(p, q),
        respects(f),
    ensures
        pair(p, f) == pair(q, f),
{
    let d = p + poly_scale(-1, q);
    assert forall|m: Seq<Tm>| #[trigger] coef(d, m) == 0 by {
        lemma_pair_concat(p, poly_scale(-1, q), class_of(m));
        lemma_pair_scale(-1, q, class_of(m));
        assert(coef(p, m) == coef(q, m));
    }
    lemma_zero_pairs(d, f);
    lemma_pair_concat(p, poly_scale(-1, q), f);
    lemma_pair_scale(-1, q, f);
}

/// A product doesn't depend on how its sides are held.
pub proof fn lemma_mul_congruent(p: Poly, p2: Poly, q: Poly, q2: Poly)
    requires
        same_coef(p, p2),
        same_coef(q, q2),
    ensures
        same_coef(poly_mul(p, q), poly_mul(p2, q2)),
{
    assert forall|m: Seq<Tm>| #[trigger] coef(poly_mul(p, q), m) == coef(poly_mul(p2, q2), m) by {
        let f = class_of(m);
        lemma_class_respects(m);
        lemma_pair_mul(p, q, f);
        lemma_pair_mul(p2, q2, f);
        let (l, l2) = (lift(q, f), lift(q2, f));
        assert forall|a: Seq<Tm>| #[trigger] l(a) == l2(a) by {
            lemma_shift_respects(f, a);
            lemma_same_pairs(q, q2, shift(f, a));
        }
        lemma_pair_functions(p2, l, l2);
        lemma_lift_respects(q, f);
        lemma_same_pairs(p, p2, l);
    }
}

proof fn lemma_lift_respects(q: Poly, f: spec_fn(Seq<Tm>) -> int)
    requires
        respects(f),
    ensures
        respects(lift(q, f)),
{
    broadcast use vstd::seq_lib::lemma_multiset_commutative;
    assert forall|a: Seq<Tm>, a2: Seq<Tm>| #[trigger] is_perm(a, a2) implies lift(q, f)(a) == lift(q, f)(a2) by {
        assert forall|b: Seq<Tm>| #[trigger] shift(f, a)(b) == shift(f, a2)(b) by {
            assert((a + b).to_multiset() =~= a.to_multiset().add(b.to_multiset()));
            assert((a2 + b).to_multiset() =~= a2.to_multiset().add(b.to_multiset()));
            assert(is_perm(a + b, a2 + b));
        }
        lemma_pair_functions(q, shift(f, a), shift(f, a2));
    }
}

/// A product can be gathered either way.
pub proof fn lemma_mul_assoc(p: Poly, q: Poly, r: Poly)
    ensures
        same_coef(poly_mul(poly_mul(p, q), r), poly_mul(p, poly_mul(q, r))),
{
    assert forall|m: Seq<Tm>| #[trigger] coef(poly_mul(poly_mul(p, q), r), m) == coef(poly_mul(p, poly_mul(q, r)), m) by {
        let f = class_of(m);
        lemma_class_respects(m);
        lemma_lift_respects(r, f);
        lemma_pair_mul(poly_mul(p, q), r, f);
        lemma_pair_mul(p, q, lift(r, f));
        lemma_pair_mul(p, poly_mul(q, r), f);
        let (one, two) = (lift(q, lift(r, f)), lift(poly_mul(q, r), f));
        assert forall|a: Seq<Tm>| #[trigger] one(a) == two(a) by {
            lemma_shift_respects(f, a);
            lemma_pair_mul(q, r, shift(f, a));
            assert forall|b: Seq<Tm>| #[trigger] shift(lift(r, f), a)(b) == lift(r, shift(f, a))(b) by {
                assert forall|c: Seq<Tm>| #[trigger] shift(f, a + b)(c) == shift(shift(f, a), b)(c) by {
                    assert((a + b) + c =~= a + (b + c));
                }
                lemma_pair_functions(r, shift(f, a + b), shift(shift(f, a), b));
            }
            lemma_pair_functions(q, shift(lift(r, f), a), lift(r, shift(f, a)));
        }
        lemma_pair_functions(p, one, two);
    }
}

proof fn lemma_pair_single(a: Seq<Tm>, k: int, f: spec_fn(Seq<Tm>) -> int)
    ensures
        pair(seq![(a, k)], f) == k * f(a),
{
    let one = seq![(a, k)];
    assert(one[0] == (a, k));
    assert(one.drop_first() =~= Seq::<(Seq<Tm>, int)>::empty());
    assert(pair(Seq::<(Seq<Tm>, int)>::empty(), f) == 0);
}

proof fn lemma_unique_single(a: Seq<Tm>, k: int)
    ensures
        unique(seq![(a, k)]),
{
    let one = seq![(a, k)];
    assert(one.drop_first() =~= Seq::<(Seq<Tm>, int)>::empty());
    assert(unique(Seq::<(Seq<Tm>, int)>::empty()));
}

/// One is what a product starts from, on either side.
pub proof fn lemma_mul_one(p: Poly)
    ensures
        same_coef(poly_mul(seq![(Seq::<Tm>::empty(), 1int)], p), p),
        same_coef(poly_mul(p, seq![(Seq::<Tm>::empty(), 1int)]), p),
{
    let one = seq![(Seq::<Tm>::empty(), 1int)];
    assert(one[0] == (Seq::<Tm>::empty(), 1int));
    assert(one.drop_first() =~= Seq::<(Seq<Tm>, int)>::empty());
    assert forall|m: Seq<Tm>| #[trigger] coef(poly_mul(one, p), m) == coef(p, m) by {
        let f = class_of(m);
        lemma_class_respects(m);
        lemma_pair_mul(one, p, f);
        assert forall|b: Seq<Tm>| #[trigger] shift(f, Seq::<Tm>::empty())(b) == f(b) by {
            assert(Seq::<Tm>::empty() + b =~= b);
        }
        lemma_pair_functions(p, shift(f, Seq::<Tm>::empty()), f);
        lemma_pair_single(Seq::<Tm>::empty(), 1, lift(p, f));
        let x = lift(p, f)(Seq::<Tm>::empty());
        assert(1 * x == x) by (nonlinear_arith);
    }
    assert forall|m: Seq<Tm>| #[trigger] coef(poly_mul(p, one), m) == coef(p, m) by {
        let f = class_of(m);
        lemma_class_respects(m);
        lemma_pair_mul(p, one, f);
        assert forall|a: Seq<Tm>| #[trigger] lift(one, f)(a) == f(a) by {
            assert(a + Seq::<Tm>::empty() =~= a);
            lemma_pair_single(Seq::<Tm>::empty(), 1, shift(f, a));
            let x = shift(f, a)(Seq::<Tm>::empty());
            assert(1 * x == x) by (nonlinear_arith);
        }
        lemma_pair_functions(p, lift(one, f), f);
    }
}

/// No two monomials of a polynomial have one set of atoms.
pub open spec fn unique(p: Poly) -> bool
    decreases p.len(),
{
    p.len() == 0 || (fresh(p.drop_first(), p[0].0) && unique(p.drop_first()))
}

/// No monomial here has these atoms.
pub open spec fn fresh(p: Poly, a: Seq<Tm>) -> bool {
    forall|i: int| 0 <= i < p.len() ==> !is_perm(#[trigger] p[i].0, a)
}

proof fn lemma_add_monomial_fresh(p: Poly, a: Seq<Tm>, k: int, b: Seq<Tm>)
    requires
        fresh(p, b),
        !is_perm(a, b),
    ensures
        fresh(add_monomial(p, a, k), b),
    decreases p.len(),
{
    let added = add_monomial(p, a, k);
    if p.len() > 0 && !is_perm(a, p[0].0) {
        let rest = p.drop_first();
        assert(fresh(rest, b)) by {
            assert forall|i: int| 0 <= i < rest.len() implies !is_perm(#[trigger] rest[i].0, b) by {
                assert(rest[i] == p[i + 1]);
            }
        }
        lemma_add_monomial_fresh(rest, a, k, b);
        assert forall|i: int| 0 <= i < added.len() implies !is_perm(#[trigger] added[i].0, b) by {
            if i > 0 {
                assert(added[i] == add_monomial(rest, a, k)[i - 1]);
            } else {
                assert(added[0] == p[0]);
            }
        }
    } else if p.len() > 0 {
        assert forall|i: int| 0 <= i < added.len() implies !is_perm(#[trigger] added[i].0, b) by {
            if i > 0 {
                assert(added[i] == p[i]);
            } else {
                assert(added[0].0 == p[0].0);
            }
        }
    } else {
        assert forall|i: int| 0 <= i < added.len() implies !is_perm(#[trigger] added[i].0, b) by {
            assert(added[i] == (a, k));
        }
    }
}

proof fn lemma_add_monomial_unique(p: Poly, a: Seq<Tm>, k: int)
    requires
        unique(p),
    ensures
        unique(add_monomial(p, a, k)),
    decreases p.len(),
{
    let added = add_monomial(p, a, k);
    if p.len() == 0 {
        lemma_unique_single(a, k);
    } else if is_perm(a, p[0].0) {
        assert(added.drop_first() =~= p.drop_first());
        assert(added[0].0 == p[0].0);
    } else {
        let rest = p.drop_first();
        lemma_add_monomial_unique(rest, a, k);
        lemma_add_monomial_fresh(rest, a, k, p[0].0);
        assert(added.drop_first() =~= add_monomial(rest, a, k));
        assert(added[0] == p[0]);
    }
}

proof fn lemma_add_unique(p: Poly, q: Poly)
    requires
        unique(p),
    ensures
        unique(poly_add(p, q)),
    decreases q.len(),
{
    if q.len() > 0 {
        lemma_add_monomial_unique(p, q[0].0, q[0].1);
        lemma_add_unique(add_monomial(p, q[0].0, q[0].1), q.drop_first());
    }
}

proof fn lemma_scale_unique(k: int, p: Poly)
    requires
        unique(p),
    ensures
        unique(poly_scale(k, p)),
    decreases p.len(),
{
    if p.len() > 0 {
        let scaled = poly_scale(k, p);
        assert(scaled.drop_first() =~= poly_scale(k, p.drop_first()));
        lemma_scale_unique(k, p.drop_first());
        assert forall|i: int| 0 <= i < scaled.drop_first().len() implies !is_perm(#[trigger] scaled.drop_first()[i].0, scaled[0].0) by {
            assert(scaled.drop_first()[i].0 == p.drop_first()[i].0);
            assert(!is_perm(p.drop_first()[i].0, p[0].0));
        }
    }
}

proof fn lemma_add_product_unique(acc: Poly, a: Seq<Tm>, k: int, q: Poly)
    requires
        unique(acc),
    ensures
        unique(add_product(acc, a, k, q)),
    decreases q.len(),
{
    if q.len() > 0 {
        lemma_add_monomial_unique(acc, a + q[0].0, k * q[0].1);
        lemma_add_product_unique(add_monomial(acc, a + q[0].0, k * q[0].1), a, k, q.drop_first());
    }
}

proof fn lemma_mul_unique(acc: Poly, p: Poly, q: Poly)
    requires
        unique(acc),
    ensures
        unique(mul_from(acc, p, q)),
    decreases p.len(),
{
    if p.len() > 0 {
        lemma_add_product_unique(acc, p[0].0, p[0].1, q);
        lemma_mul_unique(add_product(acc, p[0].0, p[0].1, q), p.drop_first(), q);
    }
}

/// A normal form holds each monomial once.
pub proof fn lemma_normal_form_unique(t: Tm)
    ensures
        unique(normal_form(t)),
    decreases t,
{
    match t {
        Tm::Int(n) => {
            lemma_unique_single(Seq::<Tm>::empty(), n);
        }
        Tm::App(Head::Op(Op::Add), ts) => {
            lemma_sum_form_unique(ts);
        }
        Tm::App(Head::Op(Op::Mul), ts) => {
            lemma_product_form_unique(ts);
        }
        Tm::App(Head::Op(Op::Sub), ts) => {
            if ts.len() == 2 {
                lemma_normal_form_unique(ts[0]);
                lemma_add_unique(normal_form(ts[0]), poly_scale(-1, normal_form(ts[1])));
            } else {
                lemma_unique_single(seq![t], 1);
            }
        }
        Tm::App(Head::Op(Op::Neg), ts) => {
            if ts.len() == 1 {
                lemma_normal_form_unique(ts[0]);
                lemma_scale_unique(-1, normal_form(ts[0]));
            } else {
                lemma_unique_single(seq![t], 1);
            }
        }
        _ => {
            lemma_unique_single(seq![t], 1);
        }
    }
}

proof fn lemma_sum_form_unique(ts: Seq<Tm>)
    ensures
        unique(sum_form(ts)),
    decreases ts,
{
    if ts.len() > 0 {
        lemma_normal_form_unique(ts[0]);
        lemma_add_unique(normal_form(ts[0]), sum_form(ts.drop_first()));
    } else {
        assert(unique(Seq::<(Seq<Tm>, int)>::empty()));
    }
}

proof fn lemma_product_form_unique(ts: Seq<Tm>)
    ensures
        unique(product_form(ts)),
    decreases ts,
{
    assert(unique(Seq::<(Seq<Tm>, int)>::empty()));
    if ts.len() > 0 {
        lemma_mul_unique(Seq::<(Seq<Tm>, int)>::empty(), normal_form(ts[0]), product_form(ts.drop_first()));
    } else {
        lemma_unique_single(Seq::<Tm>::empty(), 1);
    }
}

/// In a polynomial that holds each monomial once, a monomial's coefficient is what its entry says.
proof fn lemma_coef_at(p: Poly, i: int)
    requires
        unique(p),
        0 <= i < p.len(),
    ensures
        coef(p, p[i].0) == p[i].1,
    decreases p.len(),
{
    let a = p[i].0;
    let rest = p.drop_first();
    if i == 0 {
        lemma_coef_none(rest, a);
        assert(class_of(a)(p[0].0) == 1);
        assert(p[0].1 * 1 == p[0].1) by (nonlinear_arith);
    } else {
        assert(rest[i - 1] == p[i]);
        lemma_coef_at(rest, i - 1);
        assert(!is_perm(rest[i - 1].0, p[0].0));
        assert(class_of(a)(p[0].0) == 0);
        assert(p[0].1 * 0 == 0) by (nonlinear_arith);
    }
}

proof fn lemma_coef_none(p: Poly, a: Seq<Tm>)
    requires
        fresh(p, a),
    ensures
        coef(p, a) == 0,
    decreases p.len(),
{
    if p.len() > 0 {
        let rest = p.drop_first();
        assert(fresh(rest, a)) by {
            assert forall|i: int| 0 <= i < rest.len() implies !is_perm(#[trigger] rest[i].0, a) by {
                assert(rest[i] == p[i + 1]);
            }
        }
        lemma_coef_none(rest, a);
        assert(!is_perm(p[0].0, a));
        assert(class_of(a)(p[0].0) == 0);
        assert(p[0].1 * 0 == 0) by (nonlinear_arith);
    }
}

/// Two normal forms that are one have no difference, as Lean's `isZero` asks.
pub proof fn lemma_difference_is_zero(a: Tm, b: Tm)
    requires
        same_coef(normal_form(a), normal_form(b)),
    ensures
        poly_is_zero(poly_add(normal_form(a), poly_scale(-1, normal_form(b)))),
{
    let (na, nb) = (normal_form(a), normal_form(b));
    let r = poly_add(na, poly_scale(-1, nb));
    lemma_normal_form_unique(a);
    lemma_add_unique(na, poly_scale(-1, nb));
    assert forall|i: int| 0 <= i < r.len() implies #[trigger] r[i].1 == 0 by {
        let m = r[i].0;
        lemma_class_respects(m);
        lemma_coef_at(r, i);
        lemma_pair_add(na, poly_scale(-1, nb), class_of(m));
        lemma_pair_scale(-1, nb, class_of(m));
        assert(coef(na, m) == coef(nb, m));
    }
}
@*/

/*@ } @*/
