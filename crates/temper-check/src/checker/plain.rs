//! Why a question's facts are what Lean's `isPlainFact` asks: no free variable and no solver's skolem. The reader
//! promises each fact is the term its text says, and what a question's text can say has neither. It holds no code:
//! rustc reads this file as comments.

/*@ verus! { @*/

/*@
use alloc::boxed::Box;
use alloc::string::String;
use super::lean::*;
use super::text::*;
use temper_step::terms::*;
use vstd::utf8::decode_utf8;

/// A scope of binders binds only variables.
spec fn scope_is_vars(scope: Seq<(Seq<char>, Tm)>) -> bool {
    forall|at: int| 0 <= at < scope.len() ==> #[trigger] scope[at].1 is Var
}

/// A binder of this scope binds this variable.
spec fn in_scope(scope: Seq<(Seq<char>, Tm)>, x: V) -> bool {
    exists|at: int| 0 <= at < scope.len() && #[trigger] scope[at].1 == Tm::Var(x)
}

/// Each variable free in this term a binder of this scope binds.
spec fn frees_in_scope(tree: Tm, scope: Seq<(Seq<char>, Tm)>) -> bool {
    forall|x: V| #[trigger] free_vars(tree).contains(x) ==> in_scope(scope, x)
}

proof fn bound_is_a_binder(scope: Seq<(Seq<char>, Tm)>, word: Seq<char>, upto: int)
    requires
        upto <= scope.len(),
        bound_below(scope, word, upto) is Some,
    ensures
        exists|at: int| 0 <= at < scope.len() && #[trigger] scope[at].1 == bound_below(scope, word, upto)->0,
    decreases upto,
{
    if scope[upto - 1].0 != word {
        bound_is_a_binder(scope, word, upto - 1);
    } else {
        assert(scope[upto - 1].1 == bound_below(scope, word, upto)->0);
    }
}

proof fn no_skolem_in_list(ts: Seq<Tm>)
    requires
        forall|at: int| 0 <= at < ts.len() ==> no_skolem(#[trigger] ts[at]),
    ensures
        no_skolem_list(ts),
    decreases ts,
{
    if ts.len() > 0 {
        let rest = ts.drop_first();
        assert(no_skolem(ts[0]));
        assert forall|at: int| 0 <= at < rest.len() implies no_skolem(#[trigger] rest[at]) by {
            assert(rest[at] == ts[at + 1]);
        }
        no_skolem_in_list(rest);
    }
}

proof fn frees_of_a_list(ts: Seq<Tm>, scope: Seq<(Seq<char>, Tm)>)
    requires
        forall|at: int| 0 <= at < ts.len() ==> frees_in_scope(#[trigger] ts[at], scope),
    ensures
        forall|x: V| #[trigger] free_vars_list(ts).contains(x) ==> in_scope(scope, x),
    decreases ts,
{
    if ts.len() > 0 {
        let rest = ts.drop_first();
        assert(frees_in_scope(ts[0], scope));
        assert forall|at: int| 0 <= at < rest.len() implies frees_in_scope(#[trigger] rest[at], scope) by {
            assert(rest[at] == ts[at + 1]);
        }
        frees_of_a_list(rest, scope);
        assert forall|x: V| #[trigger] free_vars_list(ts).contains(x) implies in_scope(scope, x) by {
            let whole = free_vars(ts[0]) + free_vars_list(rest);
            assert(free_vars_list(ts) == whole);
            let at = choose|at: int| 0 <= at < whole.len() && whole[at] == x;
            if at < free_vars(ts[0]).len() {
                assert(free_vars(ts[0])[at] == x);
                assert(free_vars(ts[0]).contains(x));
            } else {
                assert(free_vars_list(rest)[at - free_vars(ts[0]).len()] == x);
                assert(free_vars_list(rest).contains(x));
            }
        }
    } else {
        assert forall|x: V| #[trigger] free_vars_list(ts).contains(x) implies in_scope(scope, x) by {
            assert(free_vars_list(ts) =~= Seq::<V>::empty());
        }
    }
}

/// An application of a head that is no skolem to terms that are plain under a scope.
proof fn plain_application(head: Head, ts: Seq<Tm>, scope: Seq<(Seq<char>, Tm)>)
    requires
        !(head is Purify),
        !(head is List),
        forall|at: int| 0 <= at < ts.len() ==> no_skolem(#[trigger] ts[at]) && frees_in_scope(ts[at], scope),
    ensures
        no_skolem(Tm::App(head, ts)),
        frees_in_scope(Tm::App(head, ts), scope),
{
    no_skolem_in_list(ts);
    frees_of_a_list(ts, scope);
    assert(free_vars(Tm::App(head, ts)) == free_vars_list(ts));
    assert forall|x: V| #[trigger] free_vars(Tm::App(head, ts)).contains(x) implies in_scope(scope, x) by {
        assert(free_vars_list(ts).contains(x));
    }
}

/// What a question's text says of a term has no skolem, and only what a binder above it binds is free in it.
proof fn plain_term(read: Read, scope: Seq<(Seq<char>, Tm)>, terms: &Terms, tree: Tm)
    requires
        says_term(read, scope, as_a_question(), terms, tree),
        scope_is_vars(scope),
    ensures
        no_skolem(tree),
        frees_in_scope(tree, scope),
    decreases read, 0int,
{
    match read {
        Read::Word(word) => {
            let text = decode_utf8(word);
            if text != "true"@ && text != "false"@ && !number_word(word) {
                if bound_below(scope, text, scope.len() as int) is Some {
                    bound_is_a_binder(scope, text, scope.len() as int);
                    let at = choose|at: int| 0 <= at < scope.len() && #[trigger] scope[at].1 == bound_below(scope, text, scope.len() as int)->0;
                    assert(scope[at].1 is Var);
                    assert(tree == scope[at].1);
                    assert forall|x: V| #[trigger] free_vars(tree).contains(x) implies in_scope(scope, x) by {
                        assert(free_vars(tree) == seq![tree->Var_0]);
                        assert(x == tree->Var_0);
                        assert(scope[at].1 == Tm::Var(x));
                    }
                } else {
                    assert(as_a_question().lets =~= Map::<String, Tm>::empty());
                    assert(shared_as(as_a_question().lets, text) is None);
                    plain_application(tree->App_0, Seq::empty(), scope);
                }
            } else {
                assert(free_vars(tree) =~= Seq::<V>::empty());
            }
        }
        Read::Quoted(_) => {}
        Read::List(items) => {
            if items.len() == 3 && (says(items[0], "forall"@) || says(items[0], "exists"@)) && items[1] is List {
                let bindings = items[1]->List_0;
                let vars = tree->Quant_1;
                let body = *tree->Quant_2;
                let bound = bound_by(bindings, vars);
                let inner = scope + bound;
                assert forall|at: int| 0 <= at < inner.len() implies #[trigger] inner[at].1 is Var by {
                    if at < scope.len() {
                        assert(inner[at] == scope[at]);
                    } else {
                        assert(inner[at] == bound[at - scope.len()]);
                    }
                }
                plain_term(items[2], inner, terms, body);
                assert forall|x: V| #[trigger] free_vars(tree).contains(x) implies in_scope(scope, x) by {
                    assert(tree == Tm::Quant(tree->Quant_0, vars, Box::new(body)));
                    assert(has_free(x, tree));
                    lemma_has_free_quant(x, tree->Quant_0, vars, body);
                    assert(free_vars(body).contains(x));
                    assert(!vars.contains(x));
                    assert(in_scope(inner, x));
                    let at = choose|at: int| 0 <= at < inner.len() && #[trigger] inner[at].1 == Tm::Var(x);
                    if at < scope.len() {
                        assert(inner[at] == scope[at]);
                        assert(scope[at].1 == Tm::Var(x));
                    } else {
                        let j = at - scope.len();
                        assert(inner[at] == bound[j]);
                        assert(bound[j].1 == Tm::Var(vars[j]));
                        assert(vars[j] == x);
                        assert(vars.contains(x));
                    }
                }
            } else if items.len() == 2 && items[0] is List {
                let arg = tree->App_1[0];
                plain_term(items[1], scope, terms, arg);
                let ts = tree->App_1;
                assert forall|at: int| 0 <= at < ts.len() implies no_skolem(#[trigger] ts[at]) && frees_in_scope(ts[at], scope) by {
                    assert(at == 0);
                }
                plain_application(tree->App_0, ts, scope);
            } else {
                let head = text_of_word(items[0]);
                let trees = arguments_of(head, items.len() - 1, tree);
                plain_terms(items, 1, scope, terms, trees);
                assert forall|at: int| 0 <= at < trees.len() implies no_skolem(#[trigger] trees[at]) && frees_in_scope(trees[at], scope) by {
                    assert(1 <= at + 1);
                }
                if head == "-"@ && trees.len() == 1 {
                    if trees[0] is Int && trees[0]->Int_0 >= 0 {
                        assert(free_vars(tree) =~= Seq::<V>::empty());
                    } else {
                        assert(tree->App_1 =~= seq![trees[0]]);
                        let ts = seq![trees[0]];
                        assert forall|at: int| 0 <= at < ts.len() implies no_skolem(#[trigger] ts[at]) && frees_in_scope(ts[at], scope) by {
                            assert(at == 0);
                            assert(ts[0] == trees[0]);
                        }
                        plain_application(Head::Op(Op::Neg), ts, scope);
                    }
                } else {
                    plain_application(tree->App_0, trees, scope);
                }
            }
        }
    }
}

proof fn plain_terms(items: Seq<Read>, from: int, scope: Seq<(Seq<char>, Tm)>, terms: &Terms, trees: Seq<Tm>)
    requires
        terms_say(items, from, scope, as_a_question(), terms, trees),
        scope_is_vars(scope),
        from >= 1,
    ensures
        forall|at: int| from - 1 <= at < items.len() - 1 ==> no_skolem(#[trigger] trees[at]) && frees_in_scope(trees[at], scope),
    decreases items, items.len() - from,
{
    if from < items.len() {
        plain_term(items[from], scope, terms, trees[from - 1]);
        plain_terms(items, from + 1, scope, terms, trees);
    }
}

/// Each fact of a question is plain, as Lean's `isQuestion` asks.
pub proof fn facts_are_plain(facts: Seq<TermId>, reads: Seq<Read>, terms: &Terms)
    requires
        are_the_facts_of(facts, reads, terms),
    ensures
        forall|at: int| 0 <= at < facts.len() ==> is_plain_fact(terms.tm(#[trigger] facts[at])),
{
    let said = facts_said(reads, reads.len() as int);
    let nothing = Seq::<(Seq<char>, Tm)>::empty();
    assert forall|at: int| 0 <= at < facts.len() implies is_plain_fact(terms.tm(#[trigger] facts[at])) by {
        let tree = terms.tm(facts[at]);
        assert(says_term(said[at], nothing, as_a_question(), terms, tree));
        plain_term(said[at], nothing, terms, tree);
        if free_vars(tree).len() > 0 {
            assert(free_vars(tree).contains(free_vars(tree)[0]));
            assert(in_scope(nothing, free_vars(tree)[0]));
        }
    }
}
@*/

/*@ } @*/
