//! Applies a schema row of the rule table: matches its premises and arguments against what a step
//! gives, then builds its conclusion through the sorted constructors. What a row says is all it does.
//!
//! `checks/49-core-proofs` proves `apply_row`, which is what `apply_schema` does once it has read a row's text:
//! what it gives is what `row_apply` in `lean.rs`, which is Lean's `Row.apply`, gives on the row that text says.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_step::terms::{BOOL, FALSE, INT, Node, Op, SortNode, TRUE, TermId, Terms, id_at};

use super::text::{Sexp, read_sexps};
use super::{Arg, Why};

/*@ use super::lean; @*/
/*@ use super::lean::{RowKind, Shape, arg_trees, gives, may_run}; @*/
/*@ use temper_step::terms::{Head, Tm, op_named}; @*/

/*@ verus! { @*/

/// What a row's variable may hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bool,
    Int,
    /// Any sort that fits how the row uses it. `Element` is this too, and says what the row reads it as, for a
    /// reader and for `instances_of_row`.
    Any,
    /// Any sort that is a map.
    Array,
    /// Any sort that keys a map.
    Index,
    Element,
    /// A list of Booleans, given as the operator's own list or its identity.
    List,
}

/*@
/// What Lean's `Kind` this is.
spec fn row_kind(kind: Kind) -> RowKind {
    match kind {
        Kind::Bool => RowKind::Bool,
        Kind::Int => RowKind::Int,
        Kind::Any | Kind::Element => RowKind::Any,
        Kind::Array => RowKind::Array,
        Kind::Index => RowKind::Index,
        Kind::List => RowKind::List,
    }
}
@*/

fn kind_named(word: &str) -> Result<Kind, Why> /*@ named kind @*/
/*@
    ensures
        kind matches Ok(k) ==> lean::kind_named(word@) == Some(row_kind(k)),
@*/ {
    if word == "Bool" {
        Ok(Kind::Bool)
    } else if word == "Int" {
        Ok(Kind::Int)
    } else if word == "Any" {
        Ok(Kind::Any)
    } else if word == "Array" {
        Ok(Kind::Array)
    } else if word == "Index" {
        Ok(Kind::Index)
    } else if word == "Element" {
        Ok(Kind::Element)
    } else if word == "List" {
        Ok(Kind::List)
    } else {
        Err(Why::Malformed)
    }
}

struct Vars<'r> {
    kinds: BTreeMap<&'r str, Kind>,
    bound: BTreeMap<&'r str, TermId>,
}

/*@
/// A row's words are text. BTreeMap's lookups say what they do only of a key whose order is lawful, which rustc
/// derives on text, and in the table a word read twice is one key.
pub open spec fn words_are_keys() -> bool {
    vstd::std_specs::btree::key_obeys_cmp_spec::<&'static str>()
}

/// What these variables hold, as Lean's `Matching`.
spec fn matching_of<'r>(terms: Terms, bound: Map<&'r str, TermId>) -> Map<&'r str, Tm> {
    Map::new(bound.dom(), |x: &'r str| terms.tm(bound[x]))
}

/// What this arena holds.
spec fn bound_held<'r>(terms: Terms, bound: Map<&'r str, TermId>) -> bool {
    forall|x: &'r str| #[trigger] bound.contains_key(x) ==> terms.holds(bound[x])
}

/// These kinds say what these variables of the row do.
spec fn kinds_say<'r>(kinds: Map<&'r str, Kind>, vs: Seq<(&'r str, RowKind)>) -> bool {
    &&& forall|x: &'r str| #[trigger] kinds.contains_key(x) ==> lean::is_row_var(vs, x)
    &&& forall|i: int| 0 <= i < vs.len() ==> #[trigger] kinds.contains_key(vs[i].0)
    &&& forall|i: int| 0 <= i < vs.len() ==> row_kind(kinds[#[trigger] vs[i].0]) == vs[i].1
}

proof fn lemma_matching_grows<'r>(terms: Terms, after: Terms, bound: Map<&'r str, TermId>)
    requires
        terms.keeps(&after),
        bound_held(terms, bound),
    ensures
        bound_held(after, bound),
        matching_of(after, bound) == matching_of(terms, bound),
{
    assert forall|x: &'r str| #[trigger] bound.contains_key(x) implies after.holds(bound[x]) by {
        assert(terms.holds(bound[x]));
    }
    assert(matching_of(after, bound) =~= matching_of(terms, bound)) by {
        assert forall|x: &'r str| #[trigger] bound.contains_key(x) implies after.tm(bound[x]) == terms.tm(bound[x]) by {
            assert(terms.holds(bound[x]));
        }
    }
}

proof fn lemma_sexps_step<'r>(es: Seq<Sexp<'r>>, at: int)
    requires
        0 <= at < es.len(),
    ensures
        es.skip(at)[0] == es[at],
        es.skip(at).drop_first() == es.skip(at + 1),
{
    assert(es.skip(at).drop_first() =~= es.skip(at + 1));
}

/// One step of a chain of matches.
proof fn lemma_match_chain<'r>(
    shape_sexps: Seq<Sexp<'r>>,
    vs: Seq<(&'r str, RowKind)>,
    ts: Seq<Tm>,
    n: int,
    read: Shape<'r>,
    before: Map<&'r str, Tm>,
    after: Map<&'r str, Tm>,
)
    requires
        0 <= n < ts.len(),
        ts.len() == shape_sexps.len(),
        lean::shape_of(shape_sexps[n], vs) == Some(read),
        lean::match_shape(read, ts[n], before) == Some(after),
    ensures
        lean::shapes_of(shape_sexps.skip(n + 1), vs) is Some ==> {
            &&& lean::shapes_of(shape_sexps.skip(n), vs) is Some
            &&& lean::match_shapes(lean::shapes_of(shape_sexps.skip(n), vs)->0, ts.skip(n), before)
                == lean::match_shapes(lean::shapes_of(shape_sexps.skip(n + 1), vs)->0, ts.skip(n + 1), after)
        },
{
    lemma_sexps_step(shape_sexps, n);
    if lean::shapes_of(shape_sexps.skip(n + 1), vs) is Some {
        let tail = lean::shapes_of(shape_sexps.skip(n + 1), vs)->0;
        let spine = seq![read] + tail;
        assert(lean::shapes_of(shape_sexps.skip(n), vs) == Some(spine));
        assert(spine[0] == read);
        assert(spine.drop_first() =~= tail);
        assert(ts.skip(n)[0] == ts[n]);
        assert(ts.skip(n).drop_first() =~= ts.skip(n + 1));
    }
}

/// The end of a chain of matches.
proof fn lemma_match_end<'r>(shape_sexps: Seq<Sexp<'r>>, vs: Seq<(&'r str, RowKind)>, ts: Seq<Tm>, sigma: Map<&'r str, Tm>)
    requires
        ts.len() == shape_sexps.len(),
    ensures
        lean::shapes_of(shape_sexps.skip(shape_sexps.len() as int), vs) == Some(Seq::<Shape<'r>>::empty()),
        lean::match_shapes(Seq::<Shape<'r>>::empty(), ts.skip(ts.len() as int), sigma) == Some(sigma),
{
    assert(shape_sexps.skip(shape_sexps.len() as int) =~= Seq::<Sexp<'r>>::empty());
    assert(ts.skip(ts.len() as int) =~= Seq::<Tm>::empty());
}
@*/

/// Reads a row's variables.
fn read_vars<'r>(var_sexps: &[Sexp<'r>]) -> Result<Vec<(&'r str, Kind)>, Why> /*@ named read @*/
/*@
    ensures
        read matches Ok(vars) ==> lean::vars_of_row(var_sexps@) == Some(row_vars(vars@)),
@*/ {
    let mut vars: Vec<(&'r str, Kind)> = Vec::new();
    let mut at: usize = 0;
    /*@ proof { assert(var_sexps@.skip(0) =~= var_sexps@); assert(row_vars(vars@) =~= Seq::<(&'r str, RowKind)>::empty()); assert(Seq::<(&'r str, RowKind)>::empty() + lean::vars_of_row(var_sexps@)->0 =~= lean::vars_of_row(var_sexps@)->0); } @*/
    while at < var_sexps.len()
    /*@
        invariant
            0 <= at <= var_sexps@.len(),
            match lean::vars_of_row(var_sexps@.skip(at as int)) {
                Some(rest) => lean::vars_of_row(var_sexps@) == Some(row_vars(vars@) + rest),
                None => lean::vars_of_row(var_sexps@) is None,
            },
        decreases var_sexps@.len() - at,
    @*/
    {
        /*@ let ghost was = vars@; proof { lemma_sexps_step(var_sexps@, at as int); } @*/
        let Some(Sexp::List(items)) = var_sexps.get(at) else {
            return Err(Why::Malformed);
        };
        let [Sexp::Word(name), Sexp::Word(kind)] = items.as_slice() else {
            return Err(Why::Malformed);
        };
        /*@ proof { assert(items@[0] == Sexp::Word(*name)); assert(items@[1] == Sexp::Word(*kind)); } @*/
        let kind = kind_named(kind)?;
        vars.push((*name, kind));
        at = at.saturating_add(1);
        /*@
        proof {
            assert(row_vars(vars@) =~= row_vars(was).push((*name, row_kind(kind))));
            if lean::vars_of_row(var_sexps@.skip(at as int)) is Some {
                let rest = lean::vars_of_row(var_sexps@.skip(at as int))->0;
                assert(row_vars(was) + (seq![(*name, row_kind(kind))] + rest) =~= row_vars(vars@) + rest);
            }
        }
        @*/
    }
    /*@
    proof {
        assert(var_sexps@.skip(at as int) =~= Seq::<Sexp<'r>>::empty());
        assert(row_vars(vars@) + Seq::<(&'r str, RowKind)>::empty() =~= row_vars(vars@));
    }
    @*/
    Ok(vars)
}

/*@
/// A row's variables, with what Lean's `Kind` each is.
spec fn row_vars<'r>(vars: Seq<(&'r str, Kind)>) -> Seq<(&'r str, RowKind)> {
    vars.map_values(|v: (&'r str, Kind)| (v.0, row_kind(v.1)))
}
@*/

/// Whether this term may fill a variable of this kind.
fn fits(terms: &Terms, kind: Kind, term: TermId) -> Result<bool, Why> /*@ named fit @*/
/*@
    requires
        terms.well(),
    ensures
        fit matches Ok(true) ==> terms.holds(term) && lean::kind_fits(terms.sig(), terms.tm(term), row_kind(kind)),
@*/ {
    let sort = terms.sort_of(term)?;
    Ok(match kind {
        Kind::Bool | Kind::List => sort == BOOL,
        Kind::Int => sort == INT,
        Kind::Any | Kind::Element => true,
        Kind::Array => matches!(terms.sort_node(sort)?, SortNode::Array { .. }),
        Kind::Index => terms.keys_a_map(sort),
    })
}

/// Binds the row's variables so that `shape` is `term`, or says it can't be.
fn match_shape<'r>(
    terms: &Terms,
    shape: &Sexp<'r>,
    term: TermId,
    vars: &mut Vars<'r>,
    /*@ Ghost(vs): Ghost<Seq<(&'r str, RowKind)>>, @*/
    depth: DepthLeft,
) -> Result<(), Why> /*@ named done @*/
/*@
    requires
        terms.well(),
        words_are_keys(),
        kinds_say(old(vars).kinds@, vs),
        bound_held(*terms, old(vars).bound@),
        bound_within_kinds(*terms, old(vars)),
    ensures
        final(vars).kinds == old(vars).kinds,
        done is Ok ==> {
            &&& terms.holds(term)
            &&& bound_held(*terms, final(vars).bound@)
            &&& bound_within_kinds(*terms, &*final(vars))
            &&& lean::shape_of(*shape, vs) is Some
            &&& lean::match_shape(lean::shape_of(*shape, vs)->0, terms.tm(term), matching_of(*terms, old(vars).bound@))
                == Some(matching_of(*terms, final(vars).bound@))
        },
    decreases
        depth.levels(),
@*/ {
    /*@
    let ghost sigma = matching_of(*terms, vars.bound@);
    proof { terms.lemma_trees_tell_ids(); terms.lemma_truths(); }
    @*/
    match shape {
        Sexp::Word(word) => {
            if let Some(kind) = vars.kinds.get(word) {
                if !fits(terms, *kind, term)? {
                    return Err(Why::DoesNotMatch);
                }
                if let Some(bound) = vars.bound.get(word) {
                    if *bound != term {
                        return Err(Why::DoesNotMatch);
                    }
                    /*@ proof { assert(lean::is_row_var(vs, *word)); assert(sigma.contains_key(*word)); assert(sigma[*word] == terms.tm(term)); } @*/
                    return Ok(());
                }
                /*@ let ghost was = vars.bound@; @*/
                vars.bound.insert(word, term);
                /*@
                proof {
                    assert(lean::is_row_var(vs, *word));
                    assert(!sigma.contains_key(*word));
                    assert(matching_of(*terms, vars.bound@) =~= sigma.insert(*word, terms.tm(term)));
                    assert forall|x: &'r str| #[trigger] vars.bound@.contains_key(x) implies terms.holds(vars.bound@[x]) by {
                        if x != *word {
                            assert(was.contains_key(x));
                        }
                    }
                }
                @*/
                return Ok(());
            }
            /*@ proof { assert(!lean::is_row_var(vs, *word)) by { if lean::is_row_var(vs, *word) { let i = choose|i: int| 0 <= i < vs.len() && #[trigger] vs[i].0 == *word; assert(vars.kinds@.contains_key(vs[i].0)); } } } @*/
            let is_true = *word == "true";
            if !is_true && *word != "false" {
                return Err(Why::Malformed);
            }
            let literal = if is_true { TRUE } else { FALSE };
            if literal == term {
                Ok(())
            } else {
                Err(Why::DoesNotMatch)
            }
        }
        Sexp::List(items) => {
            if items.is_empty() {
                return Err(Why::Malformed);
            }
            let Some(Sexp::Word(head)) = items.as_slice().first() else {
                return Err(Why::Malformed);
            };
            if *head == "singleton_elim" {
                return Err(Why::Malformed);
            }
            let Some(op) = Op::named(head) else {
                return Err(Why::Malformed);
            };
            let Node::Op { op: found, args } = terms.node(term)? else {
                return Err(Why::DoesNotMatch);
            };
            if *found != op || args.len() != items.len().saturating_sub(1) {
                return Err(Why::DoesNotMatch);
            }
            let below = depth.deeper()?;
            /*@
            let ghost ts = terms.tms(args@);
            let ghost shape_sexps = items@.drop_first();
            let ghost kinds_before = vars.kinds;
            proof {
                assert(ts.skip(0) =~= ts);
                assert(shape_sexps.skip(0) =~= shape_sexps);
            }
            @*/
            let mut at: usize = 0;
            while at < args.len()
            /*@
                invariant
                    terms.well(),
                    words_are_keys(),
                    0 <= at <= args@.len(),
                    args@.len() == shape_sexps.len(),
                    items@.len() == args@.len() + 1,
                    shape_sexps == items@.drop_first(),
                    kinds_before == old(vars).kinds,
                    terms.all_held(args@),
                    ts == terms.tms(args@),
                    below.levels() < depth.levels(),
                    vars.kinds == kinds_before,
                    kinds_say(vars.kinds@, vs),
                    bound_held(*terms, vars.bound@),
                    bound_within_kinds(*terms, &*vars),
                    lean::shapes_of(shape_sexps.skip(at as int), vs) is Some ==> {
                        &&& lean::shapes_of(shape_sexps, vs) is Some
                        &&& lean::match_shapes(lean::shapes_of(shape_sexps, vs)->0, ts, sigma)
                            == lean::match_shapes(lean::shapes_of(shape_sexps.skip(at as int), vs)->0, ts.skip(at as int), matching_of(*terms, vars.bound@))
                    },
                decreases args@.len() - at,
            @*/
            {
                /*@
                let ghost n = at as int;
                let ghost before = matching_of(*terms, vars.bound@);
                proof {
                    assert(terms.holds(args@[n]));
                    assert(ts[n] == terms.tm(args@[n]));
                    assert(items@[n + 1] == shape_sexps[n]);
                }
                @*/
                let Some(shape) = items.as_slice().get(at.saturating_add(1)) else {
                    return Err(Why::Malformed);
                };
                match_shape(
                    terms,
                    shape,
                    id_at(args, at),
                    vars,
                    /*@ Ghost(vs), @*/ below.child(),
                )?;
                /*@
                proof {
                    lemma_match_chain(shape_sexps, vs, ts, n, lean::shape_of(shape_sexps[n], vs)->0, before, matching_of(*terms, vars.bound@));
                }
                @*/
                at = at.saturating_add(1);
            }
            /*@
            proof {
                lemma_match_end(shape_sexps, vs, ts, matching_of(*terms, vars.bound@));
                let read = lean::shapes_of(shape_sexps, vs)->0;
                assert(lean::shape_of(*shape, vs) == Some(Shape::App(op, read)));
                assert(terms.tm(term) == Tm::App(Head::Op(op), ts));
            }
            @*/
            Ok(())
        }
        Sexp::Quoted(_) => Err(Why::Malformed),
    }
}

/// What a list of no items of this operator is: `and`'s and `or`'s identity, and no other has one.
fn identity_of(op: Op) -> Option<TermId> /*@ named found @*/
/*@
    ensures
        found matches Some(id) ==> id == (if op == Op::And { TRUE } else { FALSE }) && (op == Op::And || op == Op::Or),
@*/ {
    if op == Op::And {
        Some(TRUE)
    } else if op == Op::Or {
        Some(FALSE)
    } else {
        None
    }
}

/// A list variable's items: the operator's identity holds none, its own list holds its items, and
/// anything else is no list of this operator.
fn spread(terms: &Terms, op: Op, list: TermId, args: &mut Vec<TermId>) -> Result<(), Why> /*@ named done @*/
/*@
    requires
        terms.well(),
        terms.holds(list),
        terms.all_held(old(args)@),
    ensures
        terms.all_held(final(args)@),
        done is Ok ==> lean::list_items(op, terms.tm(list)) is Some
            && terms.tms(final(args)@) == terms.tms(old(args)@) + lean::list_items(op, terms.tm(list))->0,
@*/ {
    /*@ proof { terms.lemma_truths(); terms.lemma_trees_tell_ids(); } @*/
    let Some(identity) = identity_of(op) else {
        return Err(Why::Malformed);
    };
    if list == identity {
        /*@ proof { assert(terms.tms(args@) + Seq::<Tm>::empty() =~= terms.tms(args@)); } @*/
        return Ok(());
    }
    let Some(items) = terms.op_args(list, op)? else {
        return Err(Why::ArgumentsDoNotFit);
    };
    /*@ let ghost was = args@; @*/
    let mut more = Terms::list_of(items);
    args.append(&mut more);
    /*@
    proof {
        assert(args@ =~= was + items@);
        assert(terms.tms(args@) =~= terms.tms(was) + terms.tms(items@));
        assert forall|i: int| 0 <= i < args@.len() implies terms.holds(#[trigger] args@[i]) by {
            if i < was.len() {
                assert(args@[i] == was[i]);
            } else {
                assert(args@[i] == items@[i - was.len()]);
            }
        }
    }
    @*/
    Ok(())
}

/// Builds what a row says, from what its variables hold.
fn build<'r>(
    terms: &mut Terms,
    shape: &Sexp<'r>,
    vars: &Vars<'r>,
    /*@ Ghost(vs): Ghost<Seq<(&'r str, RowKind)>>, @*/
    depth: DepthLeft,
) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        words_are_keys(),
        kinds_say(vars.kinds@, vs),
        bound_held(*old(terms), vars.bound@),
        forall|x: &'r str| #[trigger] vars.bound@.contains_key(x) ==> vars.kinds@.contains_key(x),
        forall|i: int| 0 <= i < vs.len() ==> #[trigger] vars.bound@.contains_key(vs[i].0),
    ensures
        gives(*old(terms), *final(terms), made, match lean::shape_of(*shape, vs) {
            Some(read) => lean::build_shape(matching_of(*old(terms), vars.bound@), vs, read),
            None => None,
        }),
    decreases
        depth.levels(),
@*/ {
    /*@
    let ghost start = *terms;
    let ghost sigma = matching_of(start, vars.bound@);
    proof { start.lemma_truths(); }
    @*/
    match shape {
        Sexp::Word(word) => {
            if let Some(bound) = vars.bound.get(word) {
                /*@ proof { assert(vars.kinds@.contains_key(*word)); assert(lean::is_row_var(vs, *word)); } @*/
                return Ok(*bound);
            }
            /*@ proof { lemma_not_bound_is_no_var(vars, vs, *word); } @*/
            if *word == "true" {
                Ok(TRUE)
            } else if *word == "false" {
                Ok(FALSE)
            } else if *word == "0" {
                Ok(terms.int(0))
            } else if *word == "1" {
                Ok(terms.int(1))
            } else {
                Err(Why::Malformed)
            }
        }
        Sexp::List(items) => {
            let below = depth.deeper()?;
            if items.is_empty() {
                return Err(Why::Malformed);
            }
            let Some(Sexp::Word(head)) = items.as_slice().first() else {
                return Err(Why::Malformed);
            };
            if *head == "singleton_elim" {
                let [_, inner] = items.as_slice() else {
                    return Err(Why::Malformed);
                };
                /*@ proof { assert(items@[1] == *inner); } @*/
                let built = build(terms, inner, vars, /*@ Ghost(vs), @*/ below.child())?;
                /*@ let ghost now = *terms; @*/
                if let Some(only) = single_item(terms, built, Op::And)? {
                    return Ok(only);
                }
                if let Some(only) = single_item(terms, built, Op::Or)? {
                    return Ok(only);
                }
                /*@
                proof {
                    let t = now.tm(built);
                    assert(lean::singleton_elim(t) == t);
                }
                @*/
                return Ok(built);
            }
            let Some(op) = Op::named(head) else {
                return Err(Why::Malformed);
            };
            /*@ let ghost shape_sexps = items@.drop_first(); @*/
            let mut args: Vec<TermId> = Vec::new();
            let mut at: usize = 1;
            /*@
            proof {
                assert(terms.tms(args@) =~= Seq::<Tm>::empty());
                lemma_build_start(sigma, vs, op, shape_sexps);
            }
            @*/
            while at < items.len()
            /*@
                invariant
                    terms.well(),
                    words_are_keys(),
                    start == *old(terms),
                    start.well(),
                    start.keeps(&*terms),
                    bound_held(start, vars.bound@),
                    bound_held(*terms, vars.bound@),
                    kinds_say(vars.kinds@, vs),
                    forall|i: int| 0 <= i < vs.len() ==> #[trigger] vars.bound@.contains_key(vs[i].0),
                    forall|x: &'r str| #[trigger] vars.bound@.contains_key(x) ==> vars.kinds@.contains_key(x),
                    sigma == matching_of(start, vars.bound@),
                    1 <= at <= items@.len(),
                    shape_sexps == items@.drop_first(),
                    below.levels() < depth.levels(),
                    terms.all_held(args@),
                    build_prefix(sigma, vs, op, shape_sexps, at - 1, terms.tms(args@)),
                decreases items@.len() - at,
            @*/
            {
                /*@
                let ghost n = at - 1;
                let ghost was = terms.tms(args@);
                let ghost was_args = args@;
                let ghost mid = *terms;
                proof {
                    assert(items@[at as int] == shape_sexps[n]);
                    lemma_sexps_step(shape_sexps, n);
                    lemma_matching_grows(start, mid, vars.bound@);
                }
                @*/
                let Some(shape) = items.as_slice().get(at) else {
                    return Err(Why::Malformed);
                };
                let spreads = match shape {
                    Sexp::Word(word) => {
                        matches!(vars.kinds.get(word), Some(Kind::List))
                    }
                    Sexp::Quoted(_) | Sexp::List(_) => false,
                };
                if spreads {
                    let Sexp::Word(word) = shape else {
                        return Err(Why::Malformed);
                    };
                    let Some(list) = vars.bound.get(word) else {
                        return Err(Why::ArgumentsDoNotFit);
                    };
                    spread(terms, op, *list, &mut args)?;
                    /*@
                    proof {
                        assert(vars.kinds@.contains_key(*word));
                        assert(lean::is_row_var(vs, *word));
                        let j = choose|j: int| 0 <= j < vs.len() && #[trigger] vs[j].0 == *word;
                        assert(row_kind(vars.kinds@[vs[j].0]) == vs[j].1);
                        assert(vs[j].1 == RowKind::List);
                        assert(lean::is_list_var(vs, *word));
                        assert(items@[at as int] == Sexp::Word(*word));
                        let s = Shape::Var(*word);
                        assert(lean::shape_of(shape_sexps[n], vs) == Some(s));
                        assert(sigma.contains_key(*word));
                        assert(sigma[*word] == terms.tm(*list));
                        lemma_build_step(sigma, vs, op, shape_sexps, n, was, lean::list_items(op, terms.tm(*list))->0, s);
                    }
                    @*/
                } else {
                    let one = build(terms, shape, vars, /*@ Ghost(vs), @*/ below.child())?;
                    args.push(one);
                    /*@
                    proof {
                        lemma_matching_grows(start, *terms, vars.bound@);
                        mid.lemma_tms_kept(&*terms, was_args);
                        assert(terms.tms(args@) =~= was.push(terms.tm(one)));
                        assert forall|i: int| 0 <= i < args@.len() implies terms.holds(#[trigger] args@[i]) by {
                            if i < was_args.len() {
                                assert(args@[i] == was_args[i]);
                            }
                        }
                        let s = lean::shape_of(shape_sexps[n], vs)->0;
                        assert(seq![terms.tm(one)][0] == terms.tm(one));
                        assert(was + seq![terms.tm(one)] =~= terms.tms(args@));
                        if let Shape::Var(x) = s {
                            assert(items@[at as int] == Sexp::Word(x));
                            if lean::is_list_var(vs, x) {
                                let j = choose|j: int| 0 <= j < vs.len() && #[trigger] vs[j].0 == x && vs[j].1 == RowKind::List;
                                assert(row_kind(vars.kinds@[vs[j].0]) == vs[j].1);
                                assert(vars.kinds@[x] == Kind::List);
                            }
                        }
                        lemma_build_step(sigma, vs, op, shape_sexps, n, was, seq![terms.tm(one)], s);
                    }
                    @*/
                }
                at = at.saturating_add(1);
            }
            /*@
            proof {
                let n = at - 1;
                assert(n == shape_sexps.len());
                lemma_build_end(sigma, vs, op, shape_sexps, terms.tms(args@));
            }
            @*/
            if args.is_empty() {
                /*@ let ghost none = args@; @*/
                let Some(identity) = identity_of(op) else {
                    return Err(Why::Malformed);
                };
                return Ok(identity);
            }
            /*@ let ghost list = args@; let ghost mid = *terms; @*/
            Ok(terms.op(op, args)?)
        }
        Sexp::Quoted(_) => Err(Why::Malformed),
    }
}

/// `build`, where what it builds is no more than a term.
fn build_any<'r>(terms: &mut Terms, shape: &Sexp<'r>, vars: &Vars<'r>) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        old(terms).well(),
        words_are_keys(),
        exists|vs: Seq<(&'r str, RowKind)>| {
            &&& kinds_say(vars.kinds@, vs)
            &&& bound_held(*old(terms), vars.bound@)
            &&& forall|x: &'r str| #[trigger] vars.bound@.contains_key(x) ==> vars.kinds@.contains_key(x)
            &&& forall|i: int| 0 <= i < vs.len() ==> #[trigger] vars.bound@.contains_key(vs[i].0)
        },
@*/ {
    /*@
    let ghost vs = choose|vs: Seq<(&'r str, RowKind)>| {
        &&& kinds_say(vars.kinds@, vs)
        &&& bound_held(*terms, vars.bound@)
        &&& forall|x: &'r str| #[trigger] vars.bound@.contains_key(x) ==> vars.kinds@.contains_key(x)
        &&& forall|i: int| 0 <= i < vs.len() ==> #[trigger] vars.bound@.contains_key(vs[i].0)
    };
    @*/
    let depth = terms.depth();
    build(terms, shape, vars, /*@ Ghost(vs), @*/ depth)
}

/// The one item of this operator, if it holds one.
fn single_item(terms: &Terms, term: TermId, op: Op) -> Result<Option<TermId>, Why> /*@ named found @*/
/*@
    requires
        terms.well(),
    ensures
        found matches Ok(Some(only)) ==> terms.holds(only) && terms.holds(term)
            && lean::is_op(terms.tm(term), op) && terms.tm(term)->App_1 == seq![terms.tm(only)],
        found matches Ok(None) ==> terms.holds(term) && !(lean::is_op(terms.tm(term), op) && terms.tm(term)->App_1.len() == 1),
@*/ {
    let Some(items) = terms.op_args(term, op)? else {
        return Ok(None);
    };
    let [only] = items else {
        /*@ proof { assert(terms.tms(items@).len() == items@.len()); } @*/
        return Ok(None);
    };
    /*@ proof { assert(items@[0] == *only); assert(terms.tms(items@) =~= seq![terms.tm(*only)]); } @*/
    Ok(Some(*only))
}

/*@
/// A word that holds no value is no variable of the row, since each of those holds one.
proof fn lemma_not_bound_is_no_var<'r>(vars: &Vars<'r>, vs: Seq<(&'r str, RowKind)>, word: &'r str)
    requires
        forall|i: int| 0 <= i < vs.len() ==> #[trigger] vars.bound@.contains_key(vs[i].0),
        !vars.bound@.contains_key(word),
    ensures
        !lean::is_row_var(vs, word),
{
    if lean::is_row_var(vs, word) {
        let i = choose|i: int| 0 <= i < vs.len() && #[trigger] vs[i].0 == word;
        assert(vars.bound@.contains_key(vs[i].0));
    }
}

/// What has been built of a list so far, and what will be built of the rest.
spec fn build_prefix<'r>(
    sigma: Map<&'r str, Tm>,
    vs: Seq<(&'r str, RowKind)>,
    op: Op,
    shape_sexps: Seq<Sexp<'r>>,
    n: int,
    built: Seq<Tm>,
) -> bool {
    lean::shapes_of(shape_sexps.skip(n), vs) is Some ==> {
        &&& lean::shapes_of(shape_sexps, vs) is Some
        &&& match lean::build_shapes(sigma, vs, op, lean::shapes_of(shape_sexps.skip(n), vs)->0) {
            Some(rest) => lean::build_shapes(sigma, vs, op, lean::shapes_of(shape_sexps, vs)->0) == Some(built + rest),
            None => lean::build_shapes(sigma, vs, op, lean::shapes_of(shape_sexps, vs)->0) is None,
        }
    }
}
@*/

/*@
/// Each word bound is a word the row's kinds name, and holds what its kind says.
spec fn bound_within_kinds<'r>(terms: Terms, vars: &Vars<'r>) -> bool {
    forall|x: &'r str| #[trigger] vars.bound@.contains_key(x) ==> vars.kinds@.contains_key(x)
        && terms.holds(vars.bound@[x])
        && lean::kind_fits(terms.sig(), terms.tm(vars.bound@[x]), row_kind(vars.kinds@[x]))
}

/// What a variable the row spreads, or any other shape, adds to a list.
spec fn adds<'r>(sigma: Map<&'r str, Tm>, vs: Seq<(&'r str, RowKind)>, op: Op, s: Shape<'r>, added: Seq<Tm>) -> bool {
    match s {
        Shape::Var(x) if lean::is_list_var(vs, x) => sigma.contains_key(x) && lean::list_items(op, sigma[x]) == Some(added),
        _ => added.len() == 1 && lean::build_shape(sigma, vs, s) == Some(added[0]),
    }
}

/// One more of a list built.
proof fn lemma_build_step<'r>(
    sigma: Map<&'r str, Tm>,
    vs: Seq<(&'r str, RowKind)>,
    op: Op,
    sexps: Seq<Sexp<'r>>,
    n: int,
    built: Seq<Tm>,
    added: Seq<Tm>,
    s: Shape<'r>,
)
    requires
        0 <= n < sexps.len(),
        build_prefix(sigma, vs, op, sexps, n, built),
        lean::shape_of(sexps[n], vs) == Some(s),
        adds(sigma, vs, op, s, added),
    ensures
        build_prefix(sigma, vs, op, sexps, n + 1, built + added),
{
    lemma_sexps_step(sexps, n);
    if lean::shapes_of(sexps.skip(n + 1), vs) is Some {
        let tail = lean::shapes_of(sexps.skip(n + 1), vs)->0;
        let spine = seq![s] + tail;
        assert(lean::shapes_of(sexps.skip(n), vs) == Some(spine));
        assert(spine[0] == s);
        assert(spine.drop_first() =~= tail);
        assert(lean::shapes_of(sexps, vs) is Some);
        match lean::build_shapes(sigma, vs, op, tail) {
            Some(rest) => {
                match s {
                    Shape::Var(x) if lean::is_list_var(vs, x) => {
                        assert(lean::build_shapes(sigma, vs, op, spine) == Some(added + rest));
                    }
                    _ => {
                        assert(lean::build_shape(sigma, vs, s) == Some(added[0]));
                        assert(seq![added[0]] =~= added);
                        assert(lean::build_shapes(sigma, vs, op, spine) == Some(added + rest));
                    }
                }
                assert(built + (added + rest) =~= (built + added) + rest);
            }
            None => {
                assert(lean::build_shapes(sigma, vs, op, spine) is None);
            }
        }
    }
}

/// A list all of which is built.
proof fn lemma_build_end<'r>(
    sigma: Map<&'r str, Tm>,
    vs: Seq<(&'r str, RowKind)>,
    op: Op,
    sexps: Seq<Sexp<'r>>,
    built: Seq<Tm>,
)
    requires
        build_prefix(sigma, vs, op, sexps, sexps.len() as int, built),
    ensures
        lean::shapes_of(sexps, vs) is Some,
        lean::build_shapes(sigma, vs, op, lean::shapes_of(sexps, vs)->0) == Some(built),
{
    assert(sexps.skip(sexps.len() as int) =~= Seq::<Sexp<'r>>::empty());
    assert(lean::shapes_of(Seq::<Sexp<'r>>::empty(), vs) == Some(Seq::<Shape<'r>>::empty()));
    assert(lean::build_shapes(sigma, vs, op, Seq::<Shape<'r>>::empty()) == Some(Seq::<Tm>::empty()));
    assert(built + Seq::<Tm>::empty() =~= built);
}

/// A list none of which is built yet.
proof fn lemma_build_start<'r>(
    sigma: Map<&'r str, Tm>,
    vs: Seq<(&'r str, RowKind)>,
    op: Op,
    sexps: Seq<Sexp<'r>>,
)
    ensures
        build_prefix(sigma, vs, op, sexps, 0, Seq::<Tm>::empty()),
{
    assert(sexps.skip(0) =~= sexps);
    if lean::shapes_of(sexps, vs) is Some {
        if lean::build_shapes(sigma, vs, op, lean::shapes_of(sexps, vs)->0) is Some {
            let rest = lean::build_shapes(sigma, vs, op, lean::shapes_of(sexps, vs)->0)->0;
            assert(Seq::<Tm>::empty() + rest =~= rest);
        }
    }
}
@*/

/// Matches a list of shapes against a list of terms, one by one.
fn match_list<'r>(
    terms: &Terms,
    shapes: &[Sexp<'r>],
    items: &[TermId],
    vars: &mut Vars<'r>,
    /*@ Ghost(vs): Ghost<Seq<(&'r str, RowKind)>>, @*/
    mismatch: Why,
) -> Result<(), Why> /*@ named done @*/
/*@
    requires
        terms.well(),
        words_are_keys(),
        kinds_say(old(vars).kinds@, vs),
        bound_held(*terms, old(vars).bound@),
        bound_within_kinds(*terms, old(vars)),
        terms.all_held(items@),
    ensures
        final(vars).kinds == old(vars).kinds,
        done is Ok ==> {
            &&& bound_held(*terms, final(vars).bound@)
            &&& bound_within_kinds(*terms, &*final(vars))
            &&& lean::shapes_of(shapes@, vs) is Some
            &&& lean::match_shapes(lean::shapes_of(shapes@, vs)->0, terms.tms(items@), matching_of(*terms, old(vars).bound@))
                == Some(matching_of(*terms, final(vars).bound@))
        },
@*/ {
    if shapes.len() != items.len() {
        return Err(mismatch);
    }
    /*@
    let ghost sigma = matching_of(*terms, vars.bound@);
    let ghost ts = terms.tms(items@);
    let ghost kinds_before = vars.kinds;
    proof {
        assert(ts.skip(0) =~= ts);
        assert(shapes@.skip(0) =~= shapes@);
    }
    @*/
    let mut at: usize = 0;
    while at < shapes.len()
    /*@
        invariant
            terms.well(),
            words_are_keys(),
            0 <= at <= shapes@.len(),
            shapes@.len() == items@.len(),
            terms.all_held(items@),
            ts == terms.tms(items@),
            kinds_before == old(vars).kinds,
            vars.kinds == kinds_before,
            kinds_say(vars.kinds@, vs),
            bound_held(*terms, vars.bound@),
            bound_within_kinds(*terms, &*vars),
            lean::shapes_of(shapes@.skip(at as int), vs) is Some ==> {
                &&& lean::shapes_of(shapes@, vs) is Some
                &&& lean::match_shapes(lean::shapes_of(shapes@, vs)->0, ts, sigma)
                    == lean::match_shapes(lean::shapes_of(shapes@.skip(at as int), vs)->0, ts.skip(at as int), matching_of(*terms, vars.bound@))
            },
        decreases shapes@.len() - at,
    @*/
    {
        /*@
        let ghost n = at as int;
        let ghost before = matching_of(*terms, vars.bound@);
        proof {
            assert(terms.holds(items@[n]));
            assert(ts[n] == terms.tm(items@[n]));
        }
        @*/
        let Some(shape) = shapes.get(at) else {
            return Err(Why::Malformed);
        };
        match match_shape(
            terms,
            shape,
            id_at(items, at),
            vars,
            /*@ Ghost(vs), @*/ terms.depth(),
        ) {
            Ok(()) => {}
            Err(why) => {
                return Err(if matches!(why, Why::DoesNotMatch) {
                    mismatch
                } else {
                    why
                });
            }
        }
        /*@
        proof {
            lemma_match_chain(shapes@, vs, ts, n, lean::shape_of(shapes@[n], vs)->0, before, matching_of(*terms, vars.bound@));
        }
        @*/
        at = at.saturating_add(1);
    }
    /*@
    proof {
        lemma_match_end(shapes@, vs, ts, matching_of(*terms, vars.bound@));
    }
    @*/
    Ok(())
}

/// What a row's text says, on these premises and arguments: Lean's `Row.apply`.
pub fn apply_row<'r>(
    terms: &mut Terms,
    var_sexps: &[Sexp<'r>],
    premise_shapes: &[Sexp<'r>],
    arg_shapes: &[Sexp<'r>],
    conclusions: &[Sexp<'r>],
    given_premises: &[TermId],
    given_args: &[Arg],
) -> Result<TermId, Why> /*@ named made @*/
/*@
    requires
        may_run(*old(terms), given_premises@, given_args@),
        words_are_keys(),
    ensures
        gives(*old(terms), *final(terms), made, lean::row_text_apply(
            var_sexps@,
            premise_shapes@,
            arg_shapes@,
            conclusions@,
            old(terms).sig(),
            old(terms).tms(given_premises@),
            arg_trees(*old(terms), given_args@),
        )),
@*/ {
    /*@ let ghost start = *terms; proof { assert(vstd::laws_cmp::obeys_cmp::<&'r str>()); } @*/
    let listed = read_vars(var_sexps)?;
    /*@ let ghost vs = row_vars(listed@); @*/
    let mut read = Vars {
        kinds: BTreeMap::new(),
        bound: BTreeMap::new(),
    };
    let mut at: usize = 0;
    while at < listed.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<&'r str>(),
            words_are_keys(),
            terms.well(),
            *terms == start,
            start == *old(terms),
            vs == row_vars(listed@),
            0 <= at <= listed@.len(),
            read.bound@ == Map::<&'r str, TermId>::empty(),
            forall|x: &'r str| #[trigger] read.kinds@.contains_key(x) ==> exists|i: int| 0 <= i < at && #[trigger] vs[i].0 == x,
            forall|i: int| 0 <= i < at ==> #[trigger] read.kinds@.contains_key(vs[i].0) && row_kind(read.kinds@[vs[i].0]) == vs[i].1,
        decreases listed@.len() - at,
    @*/
    {
        /*@ let ghost n = at as int; let ghost was = read.kinds@; proof { assert(vs[n] == (listed@[n].0, row_kind(listed@[n].1))); } @*/
        let Some(entry) = listed.as_slice().get(at) else {
            return Err(Why::Malformed);
        };
        let (name, kind) = *entry;
        if read.kinds.insert(name, kind).is_some() {
            return Err(Why::Malformed);
        }
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|x: &'r str| #[trigger] read.kinds@.contains_key(x) implies exists|i: int| 0 <= i < at && #[trigger] vs[i].0 == x by {
                if x == name {
                    assert(vs[n].0 == x);
                } else {
                    assert(was.contains_key(x));
                }
            }
            assert forall|i: int| 0 <= i < at implies #[trigger] read.kinds@.contains_key(vs[i].0) && row_kind(read.kinds@[vs[i].0]) == vs[i].1 by {
                if i < n {
                    assert(was.contains_key(vs[i].0));
                    assert(vs[i].0 != name);
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert forall|x: &'r str| #[trigger] read.kinds@.contains_key(x) implies lean::is_row_var(vs, x) by {
            let i = choose|i: int| 0 <= i < at && #[trigger] vs[i].0 == x;
            assert(vs[i].0 == x);
        }
        assert(vs.len() == at);
        assert forall|i: int| 0 <= i < vs.len() implies #[trigger] read.kinds@.contains_key(vs[i].0) by {
            assert(read.kinds@.contains_key(vs[i].0));
        }
        assert forall|i: int| 0 <= i < vs.len() implies row_kind(read.kinds@[#[trigger] vs[i].0]) == vs[i].1 by {
            assert(read.kinds@.contains_key(vs[i].0));
        }
        assert(kinds_say(read.kinds@, vs));
        assert(matching_of(*terms, read.bound@) =~= Map::<&'r str, Tm>::empty());
        assert(bound_within_kinds(*terms, &read));
        assert(bound_held(*terms, read.bound@));
    }
    @*/
    match_list(
        terms,
        premise_shapes,
        given_premises,
        &mut read,
        /*@ Ghost(vs), @*/ Why::PremisesDoNotFit,
    )?;
    /*@ let ghost after_premises = matching_of(*terms, read.bound@); let ghost premises_read = lean::shapes_of(premise_shapes@, vs)->0; @*/
    let mut given: Vec<TermId> = Vec::new();
    let mut at_arg: usize = 0;
    while at_arg < given_args.len()
    /*@
        invariant
            terms.well(),
            start == *old(terms),
            *terms == start,
            may_run(start, given_premises@, given_args@),
            0 <= at_arg <= given_args@.len(),
            given@.len() == at_arg,
            forall|k: int| 0 <= k < at_arg ==> given_args@[k] == Arg::Term(#[trigger] given@[k]) && start.holds(given@[k]),
        decreases given_args@.len() - at_arg,
    @*/
    {
        /*@ let ghost was = given@; @*/
        let Some(Arg::Term(arg)) = given_args.get(at_arg) else {
            return Err(Why::ArgumentsDoNotFit);
        };
        /*@ proof { assert(given_args@[at_arg as int] == Arg::Term(*arg)); assert(start.holds(*arg)); } @*/
        given.push(*arg);
        at_arg = at_arg.saturating_add(1);
        /*@
        proof {
            assert forall|k: int| 0 <= k < at_arg implies given_args@[k] == Arg::Term(#[trigger] given@[k]) && start.holds(given@[k]) by {
                if k < at_arg - 1 {
                    assert(given@[k] == was[k]);
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert(start.tms(given@) =~= arg_trees(start, given_args@)) by {
            assert forall|k: int| 0 <= k < given@.len() implies start.tms(given@)[k] == arg_trees(start, given_args@)[k] by {
                assert(given_args@[k] == Arg::Term(given@[k]));
            }
        }
        assert forall|k: int| 0 <= k < given@.len() implies start.holds(#[trigger] given@[k]) by {
            assert(given_args@[k] == Arg::Term(given@[k]));
        }
    }
    @*/
    match_list(
        terms,
        arg_shapes,
        given.as_slice(),
        &mut read,
        /*@ Ghost(vs), @*/ Why::ArgumentsDoNotFit,
    )?;
    /*@ let ghost args_read = lean::shapes_of(arg_shapes@, vs)->0; @*/
    let mut at_kind: usize = 0;
    while at_kind < listed.len()
    /*@
        invariant
            terms.well(),
            *terms == start,
            start == *old(terms),
            may_run(start, given_premises@, given_args@),
            vstd::laws_cmp::obeys_cmp::<&'r str>(),
            vs == row_vars(listed@),
            kinds_say(read.kinds@, vs),
            bound_within_kinds(start, &read),
            0 <= at_kind <= listed@.len(),
            forall|k: int| 0 <= k < at_kind ==> {
                &&& read.bound@.contains_key(#[trigger] vs[k].0)
                &&& start.holds(read.bound@[vs[k].0])
                &&& lean::kind_fits(start.sig(), start.tm(read.bound@[vs[k].0]), vs[k].1)
            },
        decreases listed@.len() - at_kind,
    @*/
    {
        /*@ proof { assert(vs[at_kind as int] == (listed@[at_kind as int].0, row_kind(listed@[at_kind as int].1))); } @*/
        let Some(entry) = listed.as_slice().get(at_kind) else {
            return Err(Why::Malformed);
        };
        let (name, _) = *entry;
        if !read.bound.contains_key(&name) {
            return Err(Why::Malformed);
        }
        /*@
        proof {
            assert(row_kind(read.kinds@[vs[at_kind as int].0]) == vs[at_kind as int].1);
            assert(read.bound@.contains_key(name));
        }
        @*/
        at_kind = at_kind.saturating_add(1);
    }
    let [conclusion] = conclusions else {
        return Err(Why::Malformed);
    };
    /*@
    let ghost sigma = matching_of(start, read.bound@);
    proof {
        assert(conclusions@[0] == *conclusion);
        assert forall|k: int| 0 <= k < vs.len() implies sigma.contains_key(#[trigger] vs[k].0) && lean::kind_fits(start.sig(), sigma[vs[k].0], vs[k].1) by {
            assert(read.bound@.contains_key(vs[k].0));
        }
        assert forall|k: int| 0 <= k < vs.len() implies #[trigger] read.bound@.contains_key(vs[k].0) by {
            assert(read.bound@.contains_key(vs[k].0));
        }
    }
    @*/
    let depth = terms.depth();
    let made = build(terms, conclusion, &read, /*@ Ghost(vs), @*/ depth);
    /*@
    proof {
        if made is Ok {
            let read_conclusion = lean::shape_of(*conclusion, vs)->0;
            let row = lean::RowText { vars: vs, premises: premises_read, args: args_read, conclusion: read_conclusion };
            assert(lean::row_of(var_sexps@, premise_shapes@, arg_shapes@, conclusions@) == Some(row));
            assert(lean::match_shapes(row.premises, start.tms(given_premises@), Map::empty()) == Some(after_premises));
            assert(lean::match_shapes(row.args, arg_trees(start, given_args@), after_premises) == Some(sigma));
            assert(lean::kinds_fit(vs, start.sig(), sigma));
        }
    }
    @*/
    made
}

/*@ } @*/

/// The conclusion of a schema row on these premises and arguments.
pub fn apply_schema(
    terms: &mut Terms,
    vars: &str,
    premises: &str,
    args: &str,
    conclusion: &str,
    given_premises: &[TermId],
    given_args: &[Arg],
) -> Result<TermId, Why> {
    let var_sexps = read_sexps(vars)?;
    let premise_shapes = read_sexps(premises)?;
    let arg_shapes = read_sexps(args)?;
    let conclusions = read_sexps(conclusion)?;
    apply_row(
        terms,
        &var_sexps,
        &premise_shapes,
        &arg_shapes,
        &conclusions,
        given_premises,
        given_args,
    )
}

/// One use of a schema row on variables of its own: what its premises are, and what it concluded.
pub struct RowInstance {
    pub premises: Vec<TermId>,
    pub conclusion: TermId,
}

/// Uses a schema row on fresh variables, through the same code as a proof's step, once for each size of
/// list its list variables can stand for. If a conclusion does not follow from its premises here, the row
/// is wrong, whichever proof reaches it, and a gate can ask a solver that with no trust in this code.
pub fn instances_of_row(
    terms: &mut Terms,
    vars: &str,
    premises: &str,
    args: &str,
    conclusion: &str,
) -> Result<Vec<RowInstance>, Why> {
    let var_sexps = read_sexps(vars)?;
    let conclusion_shapes = read_sexps(conclusion)?;
    let has_lists = var_sexps
        .iter()
        .any(|var| matches!(var.list(), Some([_, Sexp::Word("List")])));
    let sizes: &[usize] = if has_lists { &[0, 1, 1 + 1] } else { &[0] };
    let mut instances = Vec::new();
    for size in sizes {
        let mut fresh = Vars {
            kinds: BTreeMap::new(),
            bound: BTreeMap::new(),
        };
        for var in &var_sexps {
            let Some([Sexp::Word(name), Sexp::Word(kind)]) = var.list() else {
                return Err(Why::Malformed);
            };
            let kind = kind_named(kind)?;
            let value = match kind {
                Kind::Bool => terms.var(name, BOOL),
                Kind::Int | Kind::Any | Kind::Index | Kind::Element => terms.var(name, INT),
                Kind::Array => {
                    let sort = terms.sort(SortNode::Array {
                        index: INT,
                        element: INT,
                    });
                    terms.var(name, sort)
                }
                Kind::List => list_of_size(terms, name, &conclusion_shapes, *size)?,
            };
            fresh.kinds.insert(name, kind);
            fresh.bound.insert(name, value);
        }
        let built_premises = built_list(terms, premises, &fresh)?;
        let built_args: Vec<Arg> = built_list(terms, args, &fresh)?.into_iter().map(Arg::Term).collect();
        let concluded = apply_schema(terms, vars, premises, args, conclusion, &built_premises, &built_args)?;
        instances.push(RowInstance {
            premises: built_premises,
            conclusion: concluded,
        });
    }
    Ok(instances)
}

/// A list variable's value at a size: the identity of the operator the row spreads it into, or that
/// operator over this many fresh variables.
fn list_of_size(terms: &mut Terms, name: &str, shapes: &[Sexp<'_>], size: usize) -> Result<TermId, Why> {
    let op = shapes
        .iter()
        .find_map(|shape| spread_into(shape, name, DepthLeft::of(RECURSION)))
        .ok_or(Why::Malformed)?;
    let mut items = Vec::new();
    for index in 0..size {
        items.push(terms.var(&alloc::format!("{name}_{index}"), BOOL));
    }
    if items.is_empty() {
        return identity_of(op).ok_or(Why::Malformed);
    }
    Ok(terms.op(op, items)?)
}

/// The operator that a variable is written directly under in a shape.
fn spread_into(shape: &Sexp<'_>, name: &str, depth: DepthLeft) -> Option<Op> {
    let [Sexp::Word(head), rest @ ..] = shape.list()? else {
        return None;
    };
    if rest.iter().any(|item| item.word() == Some(name)) {
        return Op::named(head);
    }
    let below = depth.deeper().ok()?;
    rest.iter().find_map(|item| spread_into(item, name, below.child()))
}

fn built_list(terms: &mut Terms, shapes: &str, vars: &Vars<'_>) -> Result<Vec<TermId>, Why> {
    let shapes = read_sexps(shapes)?;
    let mut built = Vec::new();
    for shape in &shapes {
        built.push(build_any(terms, shape, vars)?);
    }
    Ok(built)
}
