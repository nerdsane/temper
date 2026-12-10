//! Verus's verification conditions as questions Temper's checker reads, so that what Verus proved of a module goes
//! through the same checkers as every other proof (C-12): cvc5's proof, translated, judged by the Rust checker, and by
//! Lean's.
//!
//! Verus, run with `-V cvc5 --log smt`, logs each function's query: the commands before its `(push)` and those inside
//! it. Each becomes one question by steps that only weaken it, so a refutation of the question refutes the query:
//!
//! 1. the declarations and assertions are kept and the rest dropped, `declare-datatypes` as one `declare-datatype`
//!    each, with each `(! t ..)` annotation dropped, each `let` written out and Z3's tester `(is-C x)` written as
//!    SMT-LIB's `((_ is C) x)`: these say the same;
//! 2. Verus's `(= (D x y) (div x y))` and `(= (M x y) (mod x y))`, which the checker can't read, become what SMT-LIB's
//!    theory of integers says `div` and `mod` are for a `y` other than 0: `x = y * D + M` and `0 <= M < |y|`. That holds
//!    of `div` and `mod`, so the query implies it;
//! 3. only the assertions in cvc5's unsat core stay, with the declarations they mention.
//!
//! Nothing here is trusted to prove anything: a question no proof refutes is no certificate. What it is trusted with is
//! that each step only weakens the query, which the three above can be read for.

use std::collections::BTreeSet;

use temper_check::checker::Why;
use temper_check::checker::text::{Sexp, read_sexps, write_sexp};
use temper_io::run_with_input;
use temper_ir::limits::{DepthLeft, RECURSION};

use crate::solvers::Tools;

/// What a query couldn't be made a question for.
#[derive(Debug)]
pub enum NoQuestion {
    /// The log can't be read, or has a shape Verus doesn't write.
    Unreadable(Why),
    /// cvc5 gave no unsat core: what it said.
    NoCore(String),
}

impl From<Why> for NoQuestion {
    fn from(why: Why) -> Self {
        Self::Unreadable(why)
    }
}

/// What cvc5 calls each assertion when asked for its unsat core.
const CORE_NAME: &str = "temper_core_";

/// The questions of each query in a Verus SMT log, in the log's order.
pub fn questions(log: &str, tools: &Tools) -> Result<Vec<String>, NoQuestion> {
    let mut found = Vec::new();
    for query in queries(&read_sexps(log)?)? {
        found.push(core_of(&query, tools)?);
    }
    Ok(found)
}

/// Each query's declarations and assertions, after steps 1 and 2.
fn queries<'a>(forms: &[Sexp<'a>]) -> Result<Vec<Vec<Sexp<'a>>>, Why> {
    let mut before = Vec::new();
    let mut inside: Option<Vec<Sexp<'a>>> = None;
    let mut found = Vec::new();
    for form in forms {
        match (form.list(), inside.as_mut()) {
            (Some([Sexp::Word("push"), ..]), None) => inside = Some(Vec::new()),
            (Some([Sexp::Word("pop"), ..]), Some(query)) => {
                let mut whole = before.clone();
                whole.append(query);
                found.push(div_and_mod_defined(whole));
                inside = None;
            }
            (Some([Sexp::Word("push" | "pop"), ..]), _) => return Err(Why::Unsupported),
            (_, Some(query)) => kept(form, query)?,
            (_, None) => kept(form, &mut before)?,
        }
    }
    Ok(found)
}

/// Step 1 of one command.
fn kept<'a>(form: &Sexp<'a>, into: &mut Vec<Sexp<'a>>) -> Result<(), Why> {
    match form.list() {
        Some([Sexp::Word("declare-sort" | "declare-const" | "declare-fun"), ..]) => into.push(unannotated(form)),
        Some([Sexp::Word("assert"), fact]) => into.push(list(vec![
            Sexp::Word("assert"),
            said_plainly(&unannotated(fact), &[], DepthLeft::of(RECURSION))?,
        ])),
        Some([Sexp::Word("declare-datatypes"), Sexp::List(names), Sexp::List(cases)]) if names.len() == cases.len() => {
            for (named, cases) in names.iter().zip(cases) {
                let Some([name, _arity]) = named.list() else {
                    return Err(Why::Unsupported);
                };
                into.push(list(vec![
                    Sexp::Word("declare-datatype"),
                    name.clone(),
                    unannotated(cases),
                ]));
            }
        }
        Some([Sexp::Word("declare-datatypes" | "assert"), ..]) => return Err(Why::Unsupported),
        Some(_) | None => {}
    }
    Ok(())
}

fn list(items: Vec<Sexp<'_>>) -> Sexp<'_> {
    Sexp::List(items)
}

/// Without `(! t ..)` annotations: `t`.
fn unannotated<'a>(sexp: &Sexp<'a>) -> Sexp<'a> {
    match sexp {
        Sexp::List(items) => match items.as_slice() {
            [Sexp::Word("!"), inner, ..] => unannotated(inner),
            _ => list(items.iter().map(unannotated).collect()),
        },
        Sexp::Word(_) | Sexp::Quoted(_) => sexp.clone(),
    }
}

/// Each `let` written out, and each `(is-C x)` as `((_ is C) x)`. A quantifier's variables hide a `let`'s names.
fn said_plainly<'a>(sexp: &Sexp<'a>, lets: &[(&'a str, Sexp<'a>)], depth: DepthLeft) -> Result<Sexp<'a>, Why> {
    let below = depth.deeper()?;
    let Sexp::List(items) = sexp else {
        let named = sexp
            .word()
            .and_then(|word| lets.iter().rev().find(|(name, _)| *name == word));
        return Ok(named.map_or_else(|| sexp.clone(), |(_, term)| term.clone()));
    };
    match items.as_slice() {
        [Sexp::Word("let"), Sexp::List(bindings), body] => {
            let mut inner = lets.to_vec();
            for binding in bindings {
                let Some([Sexp::Word(name), term]) = binding.list() else {
                    return Err(Why::Unsupported);
                };
                inner.push((name, said_plainly(term, lets, below.child())?));
            }
            said_plainly(body, &inner, below.child())
        }
        [quantifier @ Sexp::Word("forall" | "exists"), Sexp::List(binders), body] => {
            let bound: Vec<&str> = binders.iter().filter_map(|b| b.list()?.first()?.word()).collect();
            let inner: Vec<(&'a str, Sexp<'a>)> =
                lets.iter().filter(|(name, _)| !bound.contains(name)).cloned().collect();
            Ok(list(vec![
                quantifier.clone(),
                Sexp::List(binders.clone()),
                said_plainly(body, &inner, below.child())?,
            ]))
        }
        [Sexp::Word(head), args @ ..] if head.starts_with("is-") => {
            let mut written = vec![list(vec![
                Sexp::Word("_"),
                Sexp::Word("is"),
                Sexp::Word(head.get(3..).unwrap_or_default()),
            ])];
            for arg in args {
                written.push(said_plainly(arg, lets, below.child())?);
            }
            Ok(list(written))
        }
        _ => items
            .iter()
            .map(|item| said_plainly(item, lets, below.child()))
            .collect::<Result<Vec<_>, Why>>()
            .map(Sexp::List),
    }
}

/// The function a fact defines as this one of SMT-LIB's, `(forall ((x Int) (y Int)) (= (F x y) (op x y)))`: `F`.
fn defined_as<'a>(fact: &Sexp<'a>, op: &str) -> Option<&'a str> {
    let [Sexp::Word("assert"), forall] = fact.list()? else {
        return None;
    };
    let [Sexp::Word("forall"), Sexp::List(binders), body] = forall.list()? else {
        return None;
    };
    let [x, y] = binders.as_slice() else {
        return None;
    };
    let ([Sexp::Word(x), Sexp::Word("Int")], [Sexp::Word(y), Sexp::Word("Int")]) = (x.list()?, y.list()?) else {
        return None;
    };
    let [Sexp::Word("="), defined, by] = body.list()? else {
        return None;
    };
    let ([Sexp::Word(name), Sexp::Word(a), Sexp::Word(b)], [Sexp::Word(same), Sexp::Word(c), Sexp::Word(d)]) =
        (defined.list()?, by.list()?)
    else {
        return None;
    };
    (*same == op && (*a, *b, *c, *d) == (*x, *y, *x, *y)).then_some(*name)
}

/// Step 2: Verus's definitions of a quotient and a remainder by SMT-LIB's `div` and `mod`, as the one fact SMT-LIB
/// defines both by, for every `y` other than 0: `(= x (+ (* y (D x y)) (M x y)))`, `(<= 0 (M x y))`, and `M` is below
/// `y` or below `(- y)`, which with the second is below `|y|`. A query with one and not the other keeps both as they are.
fn div_and_mod_defined(mut query: Vec<Sexp<'_>>) -> Vec<Sexp<'_>> {
    let div = query.iter().position(|fact| defined_as(fact, "div").is_some());
    let modulo = query.iter().position(|fact| defined_as(fact, "mod").is_some());
    let (Some(div), Some(modulo)) = (div, modulo) else {
        return query;
    };
    let (Some(d), Some(m)) = (defined_as(&query[div], "div"), defined_as(&query[modulo], "mod")) else {
        return query;
    };
    let w = Sexp::Word;
    let of = |f| list(vec![w(f), w("x"), w("y")]);
    let fact = list(vec![
        w("assert"),
        list(vec![
            w("forall"),
            list(vec![list(vec![w("x"), w("Int")]), list(vec![w("y"), w("Int")])]),
            list(vec![
                w("=>"),
                list(vec![w("not"), list(vec![w("="), w("y"), w("0")])]),
                list(vec![
                    w("and"),
                    list(vec![
                        w("="),
                        w("x"),
                        list(vec![w("+"), list(vec![w("*"), w("y"), of(d)]), of(m)]),
                    ]),
                    list(vec![w("<="), w("0"), of(m)]),
                    list(vec![
                        w("or"),
                        list(vec![w("<"), of(m), w("y")]),
                        list(vec![w("<"), of(m), list(vec![w("-"), w("y")])]),
                    ]),
                ]),
            ]),
        ]),
    ]);
    query[div] = fact;
    query.remove(modulo);
    query
}

/// Step 3: the assertions in cvc5's unsat core and the declarations they mention, as the question's text.
fn core_of(query: &[Sexp<'_>], tools: &Tools) -> Result<String, NoQuestion> {
    let mut asked = String::from("(set-logic ALL)\n");
    let mut number = 0_usize;
    for form in query {
        match form.list() {
            Some([Sexp::Word("assert"), fact]) => {
                let name = format!("{CORE_NAME}{number}");
                let named = list(vec![
                    Sexp::Word("!"),
                    fact.clone(),
                    Sexp::Word(":named"),
                    Sexp::Word(&name),
                ]);
                write_sexp(
                    &list(vec![Sexp::Word("assert"), named]),
                    &mut asked,
                    DepthLeft::of(RECURSION),
                )?;
                number = number.saturating_add(1);
            }
            Some(_) | None => write_sexp(form, &mut asked, DepthLeft::of(RECURSION))?,
        }
        asked.push('\n');
    }
    asked.push_str("(check-sat)\n(get-unsat-core)\n");
    let args = [
        "--lang=smt2".to_string(),
        "--produce-unsat-cores".to_string(),
        "--minimal-unsat-cores".to_string(),
    ];
    let said =
        run_with_input(&tools.cvc5, &args, &asked).map_err(|failure| NoQuestion::NoCore(format!("{failure:?}")))?;
    let mut words = said.output.split_whitespace();
    if words.next() != Some("unsat") {
        return Err(NoQuestion::NoCore(said.output.chars().take(300).collect()));
    }
    let held: BTreeSet<&str> = words.map(|word| word.trim_matches(|c| c == '(' || c == ')')).collect();
    let mut kept = Vec::new();
    let mut number = 0_usize;
    for form in query {
        if let Some([Sexp::Word("assert"), _]) = form.list() {
            if held.contains(format!("{CORE_NAME}{number}").as_str()) {
                kept.push(form);
            }
            number = number.saturating_add(1);
        } else {
            kept.push(form);
        }
    }
    let mut text = String::new();
    for form in mentioned(&kept) {
        write_sexp(form, &mut text, DepthLeft::of(RECURSION))?;
        text.push('\n');
    }
    Ok(text)
}

/// The assertions, and the declarations something kept mentions, in their order.
fn mentioned<'f, 'a>(forms: &[&'f Sexp<'a>]) -> Vec<&'f Sexp<'a>> {
    let mut used = BTreeSet::new();
    for form in forms {
        if let Some([Sexp::Word("assert"), fact]) = form.list() {
            words_in(fact, &mut used);
        }
    }
    let mut chosen = BTreeSet::new();
    let mut more = true;
    while more {
        more = false;
        for (at, form) in forms.iter().enumerate() {
            if chosen.contains(&at) || !declared(form).iter().any(|name| used.contains(name)) {
                continue;
            }
            chosen.insert(at);
            words_in(form, &mut used);
            more = true;
        }
    }
    forms
        .iter()
        .enumerate()
        .filter(|(at, form)| chosen.contains(at) || matches!(form.list(), Some([Sexp::Word("assert"), _])))
        .map(|(_, form)| *form)
        .collect()
}

/// The names a declaration declares: a datatype's constructors and selectors with it.
fn declared<'a>(form: &Sexp<'a>) -> Vec<&'a str> {
    match form.list() {
        Some(
            [
                Sexp::Word("declare-sort" | "declare-const" | "declare-fun"),
                Sexp::Word(name),
                ..,
            ],
        ) => vec![name],
        Some([Sexp::Word("declare-datatype"), Sexp::Word(name), Sexp::List(cases)]) => {
            let mut names = vec![*name];
            for case in cases {
                if let Some([Sexp::Word(constructor), fields @ ..]) = case.list() {
                    names.push(constructor);
                    names.extend(fields.iter().filter_map(|field| field.list()?.first()?.word()));
                }
            }
            names
        }
        Some(_) | None => Vec::new(),
    }
}

fn words_in<'a>(sexp: &Sexp<'a>, into: &mut BTreeSet<&'a str>) {
    match sexp {
        Sexp::Word(word) => {
            into.insert(word);
        }
        Sexp::Quoted(_) => {}
        Sexp::List(items) => items.iter().for_each(|item| words_in(item, into)),
    }
}
