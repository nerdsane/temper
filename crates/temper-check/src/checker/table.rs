//! The rule table: every rule the small checker applies, one row each, and nothing else counts as a
//! proof step (S-VERIFY-03). C-12 takes the Lean proof of these rules' soundness and the Verus proof
//! that the Rust applies exactly them from this one table.
//!
//! A row is of one of two forms.
//!
//! - A schema row states its rule as data, and `schema.rs` applies it by matching and building what the
//!   row says: its variables with their kinds, the shapes of its premises and arguments, and its
//!   conclusion. Reading a row is reading the rule.
//! - A computed row names code in `apply.rs` or `arith.rs`, for what a schema can't say, such as a list
//!   of any length or a polynomial's normal form, with its statement in words.
//!
//! A schema's variable kinds are `Bool`, `Int`, `Any` (any one sort, which the row's terms must fit, and
//! `Element` is this too), `Array` (a map), `Index` (a sort that keys a map) and `List` (a list of Booleans). A
//! `List` variable's value
//! is the operator's own list, or its identity for none (`true` under `and`, `false` under `or`), and it
//! spreads into the list it is written in. `singleton_elim` takes a list of one back to its one item.
//!
//! The names are those of the solver's proof rules where they mean the same, which keeps translating a
//! solver's proof a matter of little more than syntax. A rule a solver has and this table lacks is
//! refused as unknown, and the verdict is true but not yet proven.

use super::hash::{Hash, sha256};

/*@ verus! { @*/

/// The computed rules, each one named by a row below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Computed {
    Resolution,
    ChainMResolution,
    ChainResolution,
    Factoring,
    Reordering,
    AndElim,
    AndIntro,
    NotOrElim,
    NotAnd,
    CnfAndPos,
    CnfAndNeg,
    CnfOrPos,
    CnfOrNeg,
    Symm,
    Trans,
    Cong,
    NaryCong,
    ProcessScope,
    DistinctElim,
    DistinctValues,
    AciNorm,
    Absorb,
    Evaluate,
    ArithSumUb,
    ArithMultPos,
    ArithMultNeg,
    ArithPolyNorm,
    ArithPolyNormRel,
    ArithTrichotomy,
    IntTightUb,
    IntTightLb,
    IntGeqScaled,
    IntEqScaled,
    Instantiate,
    Skolemize,
    SkolemIntro,
    AlphaEquiv,
    ExistsElim,
    QuantVarElimEq,
    QuantMiniscopeAnd,
    QuantUnusedVars,
    QuantMergePrenex,
    DtSplit,
    DtInst,
    DtCollapseSelector,
    DtCollapseTester,
    DtConsEq,
    DtConsEqClash,
    Lemma,
}

/*@ } @*/

/*@ verus! { @*/

/// How a row's rule is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Schema {
        vars: &'static str,
        premises: &'static str,
        args: &'static str,
        conclusion: &'static str,
    },
    Computed {
        rule: Computed,
        statement: &'static str,
    },
}

/// One rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: &'static str,
    pub form: Form,
}

/// The row of that name, if these rows have one.
pub fn row_among<'a>(rows: &'a [Row], name: &str) -> Option<&'a Row> /*@ named found @*/
/*@
    ensures
        found matches Some(row) ==> row.name@ == name@ && exists|at: int| 0 <= at < rows@.len() && rows@[at] == *row,
@*/ {
    let mut at: usize = 0;
    while at < rows.len()
    /*@
        invariant
            0 <= at <= rows@.len(),
        decreases rows@.len() - at,
    @*/
    {
        let row = rows.get(at)?;
        if row.name == name {
            return Some(row);
        }
        at = at.saturating_add(1);
    }
    None
}

/*@ } @*/

const fn schema(
    name: &'static str,
    vars: &'static str,
    premises: &'static str,
    args: &'static str,
    conclusion: &'static str,
) -> Row {
    Row {
        name,
        form: Form::Schema {
            vars,
            premises,
            args,
            conclusion,
        },
    }
}

const fn computed(name: &'static str, rule: Computed, statement: &'static str) -> Row {
    Row {
        name,
        form: Form::Computed { rule, statement },
    }
}

/// A rewrite: a schema with no premises whose arguments are its variables.
const fn rewrite(name: &'static str, vars: &'static str, args: &'static str, conclusion: &'static str) -> Row {
    schema(name, vars, "", args, conclusion)
}

/// A clause or fact read off the shape of one premise.
const fn from_premise(name: &'static str, vars: &'static str, premise: &'static str, conclusion: &'static str) -> Row {
    schema(name, vars, premise, "", conclusion)
}

/// Every rule there is.
pub const RULES: [Row; 160] = [
    // ---- logic: one premise's shape gives a clause or a fact ----
    rewrite("split", "(F Bool)", "F", "(or F (not F))"),
    schema("eq_resolve", "(F Bool) (G Bool)", "F (= F G)", "", "G"),
    schema("modus_ponens", "(F Bool) (G Bool)", "F (=> F G)", "", "G"),
    schema("contra", "(F Bool)", "F (not F)", "", "false"),
    from_premise("not_not_elim", "(F Bool)", "(not (not F))", "F"),
    from_premise("implies_elim", "(F Bool) (G Bool)", "(=> F G)", "(or (not F) G)"),
    from_premise("not_implies_elim1", "(F Bool) (G Bool)", "(not (=> F G))", "F"),
    from_premise("not_implies_elim2", "(F Bool) (G Bool)", "(not (=> F G))", "(not G)"),
    from_premise("equiv_elim1", "(F Bool) (G Bool)", "(= F G)", "(or (not F) G)"),
    from_premise("equiv_elim2", "(F Bool) (G Bool)", "(= F G)", "(or F (not G))"),
    from_premise("not_equiv_elim1", "(F Bool) (G Bool)", "(not (= F G))", "(or F G)"),
    from_premise(
        "not_equiv_elim2",
        "(F Bool) (G Bool)",
        "(not (= F G))",
        "(or (not F) (not G))",
    ),
    from_premise("xor_elim1", "(F Bool) (G Bool)", "(xor F G)", "(or F G)"),
    from_premise("xor_elim2", "(F Bool) (G Bool)", "(xor F G)", "(or (not F) (not G))"),
    from_premise(
        "not_xor_elim1",
        "(F Bool) (G Bool)",
        "(not (xor F G))",
        "(or F (not G))",
    ),
    from_premise(
        "not_xor_elim2",
        "(F Bool) (G Bool)",
        "(not (xor F G))",
        "(or (not F) G)",
    ),
    from_premise(
        "ite_elim1",
        "(C Bool) (F Bool) (G Bool)",
        "(ite C F G)",
        "(or (not C) F)",
    ),
    from_premise("ite_elim2", "(C Bool) (F Bool) (G Bool)", "(ite C F G)", "(or C G)"),
    from_premise(
        "not_ite_elim1",
        "(C Bool) (F Bool) (G Bool)",
        "(not (ite C F G))",
        "(or (not C) (not F))",
    ),
    from_premise(
        "not_ite_elim2",
        "(C Bool) (F Bool) (G Bool)",
        "(not (ite C F G))",
        "(or C (not G))",
    ),
    // ---- logic: the clauses of a formula's shape ----
    rewrite(
        "cnf_implies_pos",
        "(F Bool) (G Bool)",
        "(=> F G)",
        "(or (not (=> F G)) (not F) G)",
    ),
    rewrite("cnf_implies_neg1", "(F Bool) (G Bool)", "(=> F G)", "(or (=> F G) F)"),
    rewrite(
        "cnf_implies_neg2",
        "(F Bool) (G Bool)",
        "(=> F G)",
        "(or (=> F G) (not G))",
    ),
    rewrite(
        "cnf_equiv_pos1",
        "(F Bool) (G Bool)",
        "(= F G)",
        "(or (not (= F G)) (not F) G)",
    ),
    rewrite(
        "cnf_equiv_pos2",
        "(F Bool) (G Bool)",
        "(= F G)",
        "(or (not (= F G)) F (not G))",
    ),
    rewrite("cnf_equiv_neg1", "(F Bool) (G Bool)", "(= F G)", "(or (= F G) F G)"),
    rewrite(
        "cnf_equiv_neg2",
        "(F Bool) (G Bool)",
        "(= F G)",
        "(or (= F G) (not F) (not G))",
    ),
    rewrite(
        "cnf_xor_pos1",
        "(F Bool) (G Bool)",
        "(xor F G)",
        "(or (not (xor F G)) F G)",
    ),
    rewrite(
        "cnf_xor_pos2",
        "(F Bool) (G Bool)",
        "(xor F G)",
        "(or (not (xor F G)) (not F) (not G))",
    ),
    rewrite(
        "cnf_xor_neg1",
        "(F Bool) (G Bool)",
        "(xor F G)",
        "(or (xor F G) (not F) G)",
    ),
    rewrite(
        "cnf_xor_neg2",
        "(F Bool) (G Bool)",
        "(xor F G)",
        "(or (xor F G) F (not G))",
    ),
    rewrite(
        "cnf_ite_pos1",
        "(C Bool) (F Bool) (G Bool)",
        "(ite C F G)",
        "(or (not (ite C F G)) (not C) F)",
    ),
    rewrite(
        "cnf_ite_pos2",
        "(C Bool) (F Bool) (G Bool)",
        "(ite C F G)",
        "(or (not (ite C F G)) C G)",
    ),
    rewrite(
        "cnf_ite_pos3",
        "(C Bool) (F Bool) (G Bool)",
        "(ite C F G)",
        "(or (not (ite C F G)) F G)",
    ),
    rewrite(
        "cnf_ite_neg1",
        "(C Bool) (F Bool) (G Bool)",
        "(ite C F G)",
        "(or (ite C F G) (not C) (not F))",
    ),
    rewrite(
        "cnf_ite_neg2",
        "(C Bool) (F Bool) (G Bool)",
        "(ite C F G)",
        "(or (ite C F G) C (not G))",
    ),
    rewrite(
        "cnf_ite_neg3",
        "(C Bool) (F Bool) (G Bool)",
        "(ite C F G)",
        "(or (ite C F G) (not F) (not G))",
    ),
    // ---- equality ----
    rewrite("refl", "(t Any)", "t", "(= t t)"),
    from_premise("true_intro", "(F Bool)", "F", "(= F true)"),
    schema(
        "ite-neg-branch",
        "(c Bool) (x Bool) (y Bool)",
        "(= (not y) x)",
        "c x y",
        "(= (ite c x y) (= c x))",
    ),
    from_premise("true_elim", "(F Bool)", "(= F true)", "F"),
    from_premise("false_intro", "(F Bool)", "(not F)", "(= F false)"),
    from_premise("false_elim", "(F Bool)", "(= F false)", "(not F)"),
    rewrite(
        "ite_eq",
        "(C Bool) (t Any) (s Any)",
        "(ite C t s)",
        "(ite C (= (ite C t s) t) (= (ite C t s) s))",
    ),
    // ---- rewrites of logic ----
    rewrite("bool-double-not-elim", "(t Bool)", "t", "(= (not (not t)) t)"),
    from_premise("bool-not-true", "(t Bool)", "(= t false)", "(= (not t) true)"),
    from_premise("bool-not-false", "(t Bool)", "(= t true)", "(= (not t) false)"),
    rewrite("bool-eq-true", "(t Bool)", "t", "(= (= t true) t)"),
    rewrite("bool-eq-false", "(t Bool)", "t", "(= (= t false) (not t))"),
    rewrite("bool-eq-nrefl", "(t Bool)", "t", "(= (= t (not t)) false)"),
    rewrite("bool-impl-false1", "(t Bool)", "t", "(= (=> t false) (not t))"),
    rewrite("bool-impl-false2", "(t Bool)", "t", "(= (=> false t) true)"),
    rewrite("bool-impl-true1", "(t Bool)", "t", "(= (=> t true) true)"),
    rewrite("bool-impl-true2", "(t Bool)", "t", "(= (=> true t) t)"),
    rewrite(
        "bool-impl-elim",
        "(t Bool) (s Bool)",
        "t s",
        "(= (=> t s) (or (not t) s))",
    ),
    rewrite(
        "bool-dual-impl-eq",
        "(t Bool) (s Bool)",
        "t s",
        "(= (and (=> t s) (=> s t)) (= t s))",
    ),
    rewrite(
        "bool-or-de-morgan",
        "(x Bool) (y Bool) (zs List)",
        "x y zs",
        "(= (not (or x y zs)) (and (not x) (not (singleton_elim (or y zs)))))",
    ),
    rewrite(
        "bool-and-de-morgan",
        "(x Bool) (y Bool) (zs List)",
        "x y zs",
        "(= (not (and x y zs)) (or (not x) (not (singleton_elim (and y zs)))))",
    ),
    rewrite(
        "bool-implies-de-morgan",
        "(x Bool) (y Bool)",
        "x y",
        "(= (not (=> x y)) (and x (not y)))",
    ),
    rewrite(
        "bool-or-and-distrib",
        "(y Bool) (w Bool) (ys List) (z Bool) (zs List)",
        "y w ys z zs",
        "(= (or (and y w ys) z zs) (and (or y z zs) (or (singleton_elim (and w ys)) z zs)))",
    ),
    rewrite(
        "bool-implies-or-distrib",
        "(y Bool) (w Bool) (ys List) (z Bool)",
        "y w ys z",
        "(= (=> (or y w ys) z) (and (=> y z) (=> (singleton_elim (or w ys)) z)))",
    ),
    rewrite(
        "bool-or-taut",
        "(xs List) (w Bool) (ys List) (zs List)",
        "xs w ys zs",
        "(= (or xs w ys (not w) zs) true)",
    ),
    rewrite(
        "bool-or-taut2",
        "(xs List) (w Bool) (ys List) (zs List)",
        "xs w ys zs",
        "(= (or xs (not w) ys w zs) true)",
    ),
    rewrite("bool-xor-refl", "(x Bool)", "x", "(= (xor x x) false)"),
    rewrite("bool-xor-nrefl", "(x Bool)", "x", "(= (xor x (not x)) true)"),
    rewrite("bool-xor-false", "(x Bool)", "x", "(= (xor x false) x)"),
    rewrite("bool-xor-true", "(x Bool)", "x", "(= (xor x true) (not x))"),
    rewrite("bool-xor-comm", "(x Bool) (y Bool)", "x y", "(= (xor x y) (xor y x))"),
    rewrite(
        "bool-xor-elim",
        "(x Bool) (y Bool)",
        "x y",
        "(= (xor x y) (= (not x) y))",
    ),
    rewrite(
        "bool-not-xor-elim",
        "(x Bool) (y Bool)",
        "x y",
        "(= (not (xor x y)) (= x y))",
    ),
    rewrite(
        "bool-not-eq-elim1",
        "(x Bool) (y Bool)",
        "x y",
        "(= (not (= x y)) (= (not x) y))",
    ),
    rewrite(
        "bool-not-eq-elim2",
        "(x Bool) (y Bool)",
        "x y",
        "(= (not (= x y)) (= x (not y)))",
    ),
    rewrite(
        "bool-not-ite-elim",
        "(c Bool) (x Bool) (y Bool)",
        "c x y",
        "(= (not (ite c x y)) (ite c (not x) (not y)))",
    ),
    rewrite(
        "ite-then-true",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c true x) (or c x))",
    ),
    rewrite(
        "ite-else-false",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c x false) (and c x))",
    ),
    rewrite(
        "ite-then-false",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c false x) (and (not c) x))",
    ),
    rewrite(
        "ite-else-true",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c x true) (or (not c) x))",
    ),
    rewrite(
        "ite-then-lookahead-self",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c c x) (ite c true x))",
    ),
    rewrite(
        "ite-else-lookahead-self",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c x c) (ite c x false))",
    ),
    rewrite(
        "ite-then-lookahead-not-self",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c (not c) x) (ite c false x))",
    ),
    rewrite(
        "ite-else-lookahead-not-self",
        "(c Bool) (x Bool)",
        "c x",
        "(= (ite c x (not c)) (ite c x true))",
    ),
    rewrite(
        "ite-expand",
        "(c Bool) (x Bool) (y Bool)",
        "c x y",
        "(= (ite c x y) (and (or (not c) x) (or c y)))",
    ),
    rewrite("ite-true-cond", "(x Any) (y Any)", "x y", "(= (ite true x y) x)"),
    rewrite("ite-false-cond", "(x Any) (y Any)", "x y", "(= (ite false x y) y)"),
    rewrite(
        "ite-not-cond",
        "(c Bool) (x Any) (y Any)",
        "c x y",
        "(= (ite (not c) x y) (ite c y x))",
    ),
    rewrite("ite-eq-branch", "(c Bool) (x Any)", "c x", "(= (ite c x x) x)"),
    rewrite(
        "ite-then-lookahead",
        "(c Bool) (x Any) (y Any) (z Any)",
        "c x y z",
        "(= (ite c (ite c x y) z) (ite c x z))",
    ),
    rewrite(
        "ite-else-lookahead",
        "(c Bool) (x Any) (y Any) (z Any)",
        "c x y z",
        "(= (ite c x (ite c y z)) (ite c x z))",
    ),
    rewrite("eq-refl", "(t Any)", "t", "(= (= t t) true)"),
    rewrite("eq-symm", "(t Any) (s Any)", "t s", "(= (= t s) (= s t))"),
    rewrite(
        "eq-ite-lift",
        "(c Bool) (t Any) (s Any) (r Any)",
        "c t s r",
        "(= (= (ite c t s) r) (ite c (= t r) (= s r)))",
    ),
    rewrite(
        "distinct-binary-elim",
        "(t Any) (s Any)",
        "t s",
        "(= (distinct t s) (not (= t s)))",
    ),
    // ---- rewrites of integers ----
    rewrite("arith-elim-gt", "(t Int) (s Int)", "t s", "(= (> t s) (not (>= s t)))"),
    rewrite("arith-elim-lt", "(t Int) (s Int)", "t s", "(= (< t s) (not (>= t s)))"),
    rewrite(
        "arith-elim-int-gt",
        "(t Int) (s Int)",
        "t s",
        "(= (> t s) (>= t (+ s 1)))",
    ),
    rewrite(
        "arith-elim-int-lt",
        "(t Int) (s Int)",
        "t s",
        "(= (< t s) (>= s (+ t 1)))",
    ),
    rewrite("arith-elim-leq", "(t Int) (s Int)", "t s", "(= (<= t s) (>= s t))"),
    rewrite(
        "arith-leq-norm",
        "(t Int) (s Int)",
        "t s",
        "(= (<= t s) (not (>= t (+ s 1))))",
    ),
    rewrite(
        "arith-geq-tighten",
        "(t Int) (s Int)",
        "t s",
        "(= (not (>= t s)) (>= s (+ t 1)))",
    ),
    rewrite(
        "arith-geq-norm1-int",
        "(t Int) (s Int)",
        "t s",
        "(= (>= t s) (>= (- t s) 0))",
    ),
    rewrite(
        "arith-eq-elim-int",
        "(t Int) (s Int)",
        "t s",
        "(= (= t s) (and (>= t s) (<= t s)))",
    ),
    rewrite(
        "arith-geq-ite-lift",
        "(c Bool) (t Int) (s Int) (r Int)",
        "c t s r",
        "(= (>= (ite c t s) r) (ite c (>= t r) (>= s r)))",
    ),
    rewrite(
        "arith-leq-ite-lift",
        "(c Bool) (t Int) (s Int) (r Int)",
        "c t s r",
        "(= (<= (ite c t s) r) (ite c (<= t r) (<= s r)))",
    ),
    // ---- arrays ----
    rewrite(
        "array-read-over-write",
        "(a Array) (i Index) (e Element)",
        "a i e",
        "(= (select (store a i e) i) e)",
    ),
    schema(
        "array-read-over-write2",
        "(a Array) (i Index) (j Index) (e Element)",
        "(= (= i j) false)",
        "a i j e",
        "(= (select (store a i e) j) (select a j))",
    ),
    rewrite(
        "array-read-over-write-split",
        "(a Array) (i Index) (e Element) (j Index)",
        "a i e j",
        "(= (select (store a j e) i) (ite (= i j) e (select a i)))",
    ),
    rewrite(
        "array-store-overwrite",
        "(a Array) (i Index) (e Element) (f Element)",
        "a i e f",
        "(= (store (store a i e) i f) (store a i f))",
    ),
    rewrite(
        "array-store-self",
        "(a Array) (i Index)",
        "a i",
        "(= (store a i (select a i)) a)",
    ),
    schema(
        "arrays_read_over_write",
        "(a Array) (i Index) (e Element) (j Index)",
        "(not (= i j))",
        "(select (store a i e) j)",
        "(= (select (store a i e) j) (select a j))",
    ),
    from_premise(
        "arrays_read_over_write_contra",
        "(a Array) (i Index) (e Element) (j Index)",
        "(not (= (select (store a i e) j) (select a j)))",
        "(= j i)",
    ),
    rewrite(
        "arrays_read_over_write_1",
        "(a Array) (i Index) (e Element)",
        "(select (store a i e) i)",
        "(= (select (store a i e) i) e)",
    ),
    // ---- clauses ----
    computed(
        "resolution",
        Computed::Resolution,
        "from clauses C1 and C2, a polarity and a pivot L: C1 without L (or without not L, if the polarity is \
         false), then C2 without not L (or without L), as a clause",
    ),
    computed(
        "chain_m_resolution",
        Computed::ChainMResolution,
        "from clauses C1 to Cn and n-1 polarities and pivots: resolving them in order, as sets, gives literals all \
         of which the given clause holds, so the given clause follows",
    ),
    computed(
        "chain_resolution",
        Computed::ChainResolution,
        "from clauses C1 to Cn and n-1 polarities and pivots, n at least 2, where a pivot L's taken side is L if its \
         polarity is true and not L if false, and its other side is the other: resolving as cvc5 does, from Cn back. \
         A clause after C1 that is its pivot's other side leaves nothing. Any other, which must be an or or false, \
         gives up that other side and the taken side of each later pivot, once each. C1 likewise, if it is the first \
         pivot's taken side, and otherwise it gives up the taken side of every pivot. What is left, C1's first, is \
         the clause",
    ),
    computed(
        "factoring",
        Computed::Factoring,
        "from a clause: the same clause with each literal kept at its first place",
    ),
    computed(
        "reordering",
        Computed::Reordering,
        "from a clause: any clause holding all its literals",
    ),
    computed("and_elim", Computed::AndElim, "from (and F0 .. Fn) and i: Fi"),
    computed("and_intro", Computed::AndIntro, "from F0 .. Fn: (and F0 .. Fn)"),
    computed(
        "not_or_elim",
        Computed::NotOrElim,
        "from (not (or F0 .. Fn)) and i: (not Fi)",
    ),
    computed(
        "not_and",
        Computed::NotAnd,
        "from (not (and F0 .. Fn)): (or (not F0) .. (not Fn))",
    ),
    computed(
        "cnf_and_pos",
        Computed::CnfAndPos,
        "for (and F0 .. Fn) and i: (or (not (and F0 .. Fn)) Fi)",
    ),
    computed(
        "cnf_and_neg",
        Computed::CnfAndNeg,
        "for (and F0 .. Fn): (or (and F0 .. Fn) (not F0) .. (not Fn))",
    ),
    computed(
        "cnf_or_pos",
        Computed::CnfOrPos,
        "for (or F0 .. Fn): (or (not (or F0 .. Fn)) F0 .. Fn)",
    ),
    computed(
        "cnf_or_neg",
        Computed::CnfOrNeg,
        "for (or F0 .. Fn) and i: (or (or F0 .. Fn) (not Fi))",
    ),
    // ---- equalities ----
    computed(
        "symm",
        Computed::Symm,
        "from (= a b): (= b a), and from (not (= a b)): (not (= b a))",
    ),
    computed(
        "trans",
        Computed::Trans,
        "from (= a0 a1), (= a1 a2) .. (= an-1 an): (= a0 an)",
    ),
    computed(
        "cong",
        Computed::Cong,
        "from (= ai bi) for the last arguments of a term not an n-ary operator: (= term term-with-bi). Under a \
         quantifier, only if no open assumption has one of its variables free",
    ),
    computed(
        "nary_cong",
        Computed::NaryCong,
        "from (= ai bi) for every item of an and, or, + or * list: (= list list-with-bi)",
    ),
    computed(
        "process_scope",
        Computed::ProcessScope,
        "from (=> F1 (=> .. (=> Fn C))) and C: (=> (and F1 .. Fn) C), or (not (and F1 .. Fn)) when C is false, and \
         for n = 1, F1 alone in place of the and",
    ),
    computed(
        "distinct-elim",
        Computed::DistinctElim,
        "(= (distinct x0 .. xn) D) where D is every (not (= xi xj)), i < j, as an and, or alone if there is one",
    ),
    computed(
        "distinct_values",
        Computed::DistinctValues,
        "(not (= t s)) where t and s are distinct literals, or constructor terms whose heads or arguments differ \
         as values",
    ),
    computed(
        "aci_norm",
        Computed::AciNorm,
        "(= a b) where a or b is an and and the two, flattened through and and dropping true, hold the same items, or \
         a or b is an or and the two, flattened through or and dropping false, do",
    ),
    computed(
        "absorb",
        Computed::Absorb,
        "(= t false) where t is an and holding false, or (= t true) where t is an or holding true, through its own \
         nesting",
    ),
    computed(
        "evaluate",
        Computed::Evaluate,
        "(= t v) where t has no names and evaluates to the literal v",
    ),
    computed(
        "arith_sum_ub",
        Computed::ArithSumUb,
        "from (r0 a0 b0) .. (rn an bn), each r one of <, <= or =: (r (+ a0 .. an) (+ b0 .. bn)), where r is < if \
         any is, and otherwise <=",
    ),
    computed(
        "arith_mult_pos",
        Computed::ArithMultPos,
        "for m and (r a b): (=> (and (> m 0) (r a b)) (r (* m a) (* m b)))",
    ),
    computed(
        "arith_mult_neg",
        Computed::ArithMultNeg,
        "for m and (r a b): (=> (and (< m 0) (r a b)) (r' (* m a) (* m b))), r' being r with its sides turned round",
    ),
    computed(
        "arith_poly_norm",
        Computed::ArithPolyNorm,
        "(= a b) for integer terms a and b with one polynomial normal form",
    ),
    computed(
        "arith_poly_norm_rel",
        Computed::ArithPolyNormRel,
        "from (= (* cx (- x1 x2)) (* cy (- y1 y2))), cx and cy non-zero literals: (= (r x1 x2) (r y1 y2)), where \
         for r other than = the literals have one sign",
    ),
    computed(
        "arith_trichotomy",
        Computed::ArithTrichotomy,
        "from two literals over a and b denying two of =, < and >, in that order: the third. (not (r a b)) denies r, \
         (>= a b) denies < and (<= a b) denies >",
    ),
    computed(
        "int_tight_ub",
        Computed::IntTightUb,
        "from (< s c), c a literal: (<= s (c - 1))",
    ),
    computed(
        "int_tight_lb",
        Computed::IntTightLb,
        "from (> s c), c a literal: (>= s (c + 1))",
    ),
    computed(
        "int_geq_scaled",
        Computed::IntGeqScaled,
        "(= (>= (* c x) k) (>= x n)) over integers, where c is a literal and n the least number whose multiple by c \
         reaches k: (* c n) is at least k and (* c (- n 1)) is less",
    ),
    computed(
        "int_eq_scaled",
        Computed::IntEqScaled,
        "for (= (= (* c x) k) false) and n, over integers: it holds, where c is a literal and k lies strictly between \
         (* c n) and (* c (+ n 1)), so no integer's multiple by c is k",
    ),
    // ---- quantifiers ----
    computed(
        "instantiate",
        Computed::Instantiate,
        "from (forall xs F) and ts of the same sorts: F with xs replaced by ts, where no t's variable would be \
         captured",
    ),
    computed(
        "skolemize",
        Computed::Skolemize,
        "from (not (forall xs F)), closed: (not F) with each x replaced by its witness of that forall",
    ),
    computed(
        "skolem_intro",
        Computed::SkolemIntro,
        "for (purify t): (= (purify t) t)",
    ),
    computed(
        "alpha_equiv",
        Computed::AlphaEquiv,
        "for t and distinct variables vs and ws of the same sorts, none of them free in t and none of ws bound in \
         it: (= t t-with-bound-vs-renamed-ws)",
    ),
    computed(
        "exists-elim",
        Computed::ExistsElim,
        "(= (exists xs F) (not (forall xs (not F))))",
    ),
    computed(
        "quant-var-elim-eq",
        Computed::QuantVarElimEq,
        "(= (forall (x) (or (not (= x t)) F)) F-with-x-replaced-by-t), x not free in t, with (forall (x) (not (= x \
         t))) being false",
    ),
    computed(
        "quant-miniscope-and",
        Computed::QuantMiniscopeAnd,
        "(= (forall xs (and F0 .. Fn)) (and (forall xs F0) .. (forall xs Fn)))",
    ),
    computed(
        "quant-unused-vars",
        Computed::QuantUnusedVars,
        "(= (Q xs F) (Q ys F)) with ys the xs that F has free, or (= (Q xs F) F) when it has none free",
    ),
    computed(
        "quant-merge-prenex",
        Computed::QuantMergePrenex,
        "(= (Q xs (Q ys .. F)) (Q (xs ys ..) F)) through all of Q's own nesting in the body, no variable bound twice",
    ),
    // ---- datatypes ----
    computed(
        "dt_split",
        Computed::DtSplit,
        "for x of a datatype: (or (is c0 x) .. (is cn x)) over its constructors, or the one tester alone",
    ),
    computed(
        "dt-inst",
        Computed::DtInst,
        "(= (is c x) (= x (c (s0 x) .. (sn x)))) over c's selectors",
    ),
    computed(
        "dt-collapse-selector",
        Computed::DtCollapseSelector,
        "(= (s (c t0 .. tn)) ti) where s is c's ith selector",
    ),
    computed(
        "dt-collapse-tester",
        Computed::DtCollapseTester,
        "(= (is c (d t0 .. tn)) b) where b is whether c and d are one constructor",
    ),
    computed(
        "dt-cons-eq",
        Computed::DtConsEq,
        "(= (= (c s0 .. sn) (c t0 .. tn)) E) where E is every (= si ti) as an and, or alone if there is one, or \
         true if c has no fields",
    ),
    computed(
        "dt-cons-eq-clash",
        Computed::DtConsEqClash,
        "(= (= t s) false) where t and s are constructor terms that differ as values",
    ),
    // ---- lemmas ----
    computed(
        "lemma",
        Computed::Lemma,
        "for the hash of a question this checker accepted a refutation of, proved in this run or held as a stored \
         proof: (not (and F0 .. Fn)) over its facts, or (not F0) if it has one",
    ),
];

/// What the rows say, one line each, for a reader outside this crate: the Lean statement of the rules
/// is taken from this text (C-12), and a change to any row changes the checker's identity below.
pub fn table_text() -> alloc::string::String {
    let mut text = alloc::string::String::new();
    for row in &RULES {
        text.push_str(row.name);
        match row.form {
            Form::Schema {
                vars,
                premises,
                args,
                conclusion,
            } => {
                for (field, value) in [
                    ("vars", vars),
                    ("premises", premises),
                    ("args", args),
                    ("conclusion", conclusion),
                ] {
                    text.push_str(" | ");
                    text.push_str(field);
                    text.push_str(": ");
                    text.push_str(value);
                }
            }
            Form::Computed { statement, .. } => {
                text.push_str(" | computed: ");
                text.push_str(statement);
            }
        }
        text.push('\n');
    }
    text
}

/*@ data { @*/

/// Which checker this is: its code's version and the hash of its table. A stored proof counts only
/// under the checker that accepted it (S-VERIFY-03), so changing either re-checks every stored proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckerId {
    pub version: &'static str,
    pub table: Hash,
}

/*@ } @*/

/// This checker. Its version moves whenever what the code accepts changes without the table changing.
pub fn this_checker() -> CheckerId {
    CheckerId {
        version: "small-checker-6",
        table: sha256(table_text().as_bytes()),
    }
}

/// How many rows a table has, counted as a limit counts. A loop, since a constant's evaluation stops at 128 calls deep.
const fn rows(table: &[Row]) -> u64 {
    let mut counted: u64 = 0;
    let mut left = table;
    while let [_, rest @ ..] = left {
        counted = counted.saturating_add(1);
        left = rest;
    }
    counted
}

// A table with a row added or taken out is another checker, which this release's key doesn't name, and admission
// refuses every bundle under it. So the build stops here, on an array of none where one is wanted, until the key moves
// with the table (S-EVOLVE-12): the next `PROOF_CHECKER_VERSION`, this table's rows in `PROOF_CHECKER_ROWS` and its hash
// in `PROOF_CHECKER_TABLE`, in `temper-ir`; that number in `this_checker` above; and the new pair as a new row of
// `CHECKER_RELEASES` in `checks/admission-binary/fixtures.rs`, where `checks/44-admission-no-modes` prints the hash. An
// old row never changes, since a verdict stored under it must still mean what it meant.
const _: [(); 1] = [(); if rows(&RULES) == temper_ir::limits::PROOF_CHECKER_ROWS.value().0 {
    1
} else {
    0
}];
