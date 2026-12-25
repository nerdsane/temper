//! Verus's verification conditions as questions Temper's checker reads, so that what Verus proved of a module goes
//! through the same checkers as every other proof (C-12): cvc5's proof, translated, judged by the Rust checker, and by
//! Lean's.
//!
//! Verus, run with `-V cvc5 --log smt`, logs each function's query: the commands before its `(push)` and those inside
//! it. Each becomes one question by steps that only weaken it, so a refutation of the question refutes the query:
//!
//! 1. the declarations and assertions are kept and the rest dropped, `declare-datatypes` as one `declare-datatype`
//!    each, with each `(! t ..)` annotation dropped, each `let` written out, Z3's tester `(is-C x)` written as
//!    SMT-LIB's `((_ is C) x)`, and nested `and`/`or`/curried `=>` flattened: these say the same;
//! 2. Verus's `(= (D x y) (div x y))` and `(= (M x y) (mod x y))`, which the checker can't read, become what SMT-LIB's
//!    theory of integers says `div` and `mod` are for a `y` other than 0: `x = y * D + M` and `0 <= M < |y|`. That holds
//!    of `div` and `mod`, so the query implies it;
//! 3. only the assertions in cvc5's unsat core stay, with the declarations they mention.
//!
//! Nothing here is trusted to prove anything: a question no proof refutes is no certificate. What it is trusted with is
//! that each step only weakens the query, which the three above can be read for.

use std::collections::BTreeSet;

use temper_check::checker::Why;
use temper_check::checker::text::{Sexp, write_sexp};
use temper_io::run_with_input;
use temper_ir::limits::{DepthLeft, RECURSION};

use temper_solvers::solvers::Tools;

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
    let forms = read_verus_sexps(log)?;
    let (before, query_bodies) = split_queries(&forms)?;
    if query_bodies.is_empty() {
        return Ok(Vec::new());
    }
    let before = div_and_mod_defined(before);
    let cores = incremental_cores(&before, &query_bodies, tools)?;
    let mut found = Vec::with_capacity(query_bodies.len());
    for (body, held) in query_bodies.into_iter().zip(cores) {
        let mut kept_forms = Vec::new();
        let mut p_num = 0_usize;
        for form in &before {
            if let Some([Sexp::Word("assert"), fact]) = form.list() {
                if held.contains(&format!("{CORE_NAME}p_{p_num}")) {
                    let clean = clean_assertion(fact)?;
                    kept_forms.push(list(vec![Sexp::Word("assert"), clean]));
                }
                p_num = p_num.saturating_add(1);
            } else {
                kept_forms.push(unannotated(form));
            }
        }
        let mut q_num = 0_usize;
        for form in &body {
            if let Some([Sexp::Word("assert"), fact]) = form.list() {
                if held.contains(&format!("{CORE_NAME}q_{q_num}")) {
                    let clean = clean_assertion(fact)?;
                    kept_forms.push(list(vec![Sexp::Word("assert"), clean]));
                }
                q_num = q_num.saturating_add(1);
            } else {
                kept_forms.push(unannotated(form));
            }
        }
        let cleaned_forms = KeptQuery { forms: kept_forms };
        let expanded_queries = decompose_large_query(cleaned_forms, tools)?;
        for forms_piece in expanded_queries {
            found.push(finalize_question(forms_piece)?);
        }
    }
    Ok(found)
}

struct KeptQuery<'a> {
    forms: Vec<Sexp<'a>>,
}

/// Finalizes one question's declarations and assertions: abstracts any integers outside `i128` via
/// `temper_big_scale`, trims unmentioned declarations, and serializes within `RECURSION`.
fn finalize_question(kept_forms: Vec<Sexp<'_>>) -> Result<String, Why> {
    let mut bigs: BTreeSet<&str> = BTreeSet::new();
    for form in &kept_forms {
        collect_big_ints(form, &mut bigs);
    }
    let mut ordered_bigs: Vec<&str> = bigs.into_iter().collect();
    ordered_bigs.sort_by(|a, b| cmp_unsigned_decimal(a, b));
    let big_names: Vec<String> = (0..ordered_bigs.len()).map(|idx| format!("temper_big_{idx}")).collect();
    // Every abstracted big literal is >= 2^127 ≈ 1.7e38. Bounding via `temper_big_scale >= 10^18` and
    // `temper_big_0 >= 100 * temper_big_scale` soundly asserts `temper_big_0 >= 10^20` while keeping all
    // numerals <= 10^18 so `arith_poly_norm` never overflows `i128` (`(10^18)^2 = 10^36 < i128::MAX`).
    let mut replaced_forms = Vec::with_capacity(
        kept_forms
            .len()
            .saturating_add(ordered_bigs.len().saturating_mul(2))
            .saturating_add(4),
    );
    if !big_names.is_empty() {
        if kept_forms.iter().any(|form| has_word_prefix(form, "temper_big_")) {
            return Err(Why::Unsupported);
        }
        replaced_forms.push(list(vec![
            Sexp::Word("declare-const"),
            Sexp::Word("temper_big_scale"),
            Sexp::Word("Int"),
        ]));
    }
    for name in &big_names {
        replaced_forms.push(list(vec![
            Sexp::Word("declare-const"),
            Sexp::Word(name.as_str()),
            Sexp::Word("Int"),
        ]));
    }
    if let Some(first_name) = big_names.first() {
        replaced_forms.push(list(vec![
            Sexp::Word("assert"),
            list(vec![
                Sexp::Word(">="),
                Sexp::Word("temper_big_scale"),
                Sexp::Word("1000000000000000000"),
            ]),
        ]));
        replaced_forms.push(list(vec![
            Sexp::Word("assert"),
            list(vec![
                Sexp::Word(">="),
                Sexp::Word(first_name.as_str()),
                list(vec![Sexp::Word("*"), Sexp::Word("100"), Sexp::Word("temper_big_scale")]),
            ]),
        ]));
        for pair in big_names.windows(2) {
            replaced_forms.push(list(vec![
                Sexp::Word("assert"),
                list(vec![
                    Sexp::Word("<"),
                    Sexp::Word(pair[0].as_str()),
                    Sexp::Word(pair[1].as_str()),
                ]),
            ]));
        }
    }
    for form in &kept_forms {
        replaced_forms.push(replace_big_ints(form, &ordered_bigs, &big_names));
    }
    let refs: Vec<&Sexp<'_>> = replaced_forms.iter().collect();
    let mut text = String::new();
    for form in mentioned(&refs) {
        write_sexp(form, &mut text, DepthLeft::of(RECURSION))?;
        text.push('\n');
    }
    Ok(text)
}

/// If a cleaned query contains a large (> 64 KiB) Verus AIR weakest-precondition assertion joined by
/// `%%switch_label%%` variables, splits it into independent sub-VCs using the propositional tautology
/// `(other ∧ (fall → rest)) → ((other ∧ (fall → sw)) ∨ (¬sw ∧ rest))`, plus `¬(P → Q) ≡ P ∧ ¬Q` and
/// `¬(A ∧ B) ≡ ¬A ∨ ¬B`, and runs an incremental unsat-core pass on the sub-VCs to keep each one tiny.
fn decompose_large_query<'a>(kept: KeptQuery<'a>, tools: &Tools) -> Result<Vec<Vec<Sexp<'a>>>, NoQuestion> {
    const SPLIT_THRESHOLD_BYTES: usize = 65_536;
    let mut target_idx: Option<usize> = None;
    for (idx, form) in kept.forms.iter().enumerate() {
        if let Some([Sexp::Word("assert"), Sexp::List(not_items)]) = form.list()
            && let [Sexp::Word("not"), inner] = not_items.as_slice()
            && has_switch_label(inner)
        {
            let mut probe = String::new();
            write_verus_sexp(inner, &mut probe);
            if probe.len() >= SPLIT_THRESHOLD_BYTES {
                target_idx = Some(idx);
                break;
            }
        }
    }
    let Some(t_idx) = target_idx else {
        return Ok(vec![kept.forms]);
    };
    let Some([Sexp::Word("assert"), Sexp::List(not_items)]) = kept.forms[t_idx].list() else {
        return Ok(vec![kept.forms]);
    };
    let [Sexp::Word("not"), inner] = not_items.as_slice() else {
        return Ok(vec![kept.forms]);
    };
    let sub_pairs = decompose_neg(Vec::new(), inner.clone());
    if sub_pairs.len() <= 1 {
        return Ok(vec![kept.forms]);
    }
    let base: Vec<Sexp<'a>> = kept
        .forms
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != t_idx)
        .map(|(_, f)| f.clone())
        .collect();
    let sub_bodies: Vec<Vec<Sexp<'a>>> = sub_pairs
        .into_iter()
        .map(|(ctx, goal)| {
            let mut body = Vec::with_capacity(ctx.len().saturating_add(1));
            for c in ctx {
                body.push(list(vec![Sexp::Word("assert"), c]));
            }
            body.push(list(vec![Sexp::Word("assert"), list(vec![Sexp::Word("not"), goal])]));
            body
        })
        .collect();
    let cores = incremental_cores(&base, &sub_bodies, tools)?;
    let mut out = Vec::with_capacity(sub_bodies.len());
    for (body, held) in sub_bodies.into_iter().zip(cores) {
        let mut forms = Vec::new();
        let mut p_num = 0_usize;
        for form in &base {
            if let Some([Sexp::Word("assert"), _]) = form.list() {
                if held.contains(&format!("{CORE_NAME}p_{p_num}")) {
                    forms.push(form.clone());
                }
                p_num = p_num.saturating_add(1);
            } else {
                forms.push(form.clone());
            }
        }
        let mut q_num = 0_usize;
        for form in body {
            if let Some([Sexp::Word("assert"), _]) = form.list() {
                if held.contains(&format!("{CORE_NAME}q_{q_num}")) {
                    forms.push(form);
                }
                q_num = q_num.saturating_add(1);
            } else {
                forms.push(form);
            }
        }
        out.push(forms);
    }
    Ok(out)
}

fn is_switch_label(sexp: &Sexp<'_>) -> bool {
    matches!(sexp, Sexp::Word(w) if w.starts_with("%%switch_label%%"))
}

fn has_switch_label(sexp: &Sexp<'_>) -> bool {
    if is_switch_label(sexp) {
        return true;
    }
    match sexp {
        Sexp::List(items) => items.iter().any(has_switch_label),
        Sexp::Word(_) | Sexp::Quoted(_) => false,
    }
}

fn subst_bool<'a>(sexp: &Sexp<'a>, var: &str, val: &'static str) -> Sexp<'a> {
    match sexp {
        Sexp::Word(w) if *w == var => Sexp::Word(val),
        Sexp::Word(_) | Sexp::Quoted(_) => sexp.clone(),
        Sexp::List(items) => {
            if let [Sexp::Word("forall" | "exists"), Sexp::List(binders), body] = items.as_slice() {
                if binders
                    .iter()
                    .any(|b| matches!(b.list(), Some([Sexp::Word(name), ..]) if *name == var))
                {
                    return sexp.clone();
                }
                return Sexp::List(vec![items[0].clone(), items[1].clone(), subst_bool(body, var, val)]);
            }
            let mut ne: Vec<Sexp<'a>> = items.iter().map(|x| subst_bool(x, var, val)).collect();
            match ne.as_slice() {
                [Sexp::Word("not"), Sexp::Word("true")] => Sexp::Word("false"),
                [Sexp::Word("not"), Sexp::Word("false")] => Sexp::Word("true"),
                [Sexp::Word("=>"), Sexp::Word("false"), _] | [Sexp::Word("=>"), _, Sexp::Word("true")] => {
                    Sexp::Word("true")
                }
                [Sexp::Word("=>"), Sexp::Word("true"), _] => ne.pop().unwrap_or(Sexp::Word("true")),
                [Sexp::Word("=>"), _, Sexp::Word("false")] => {
                    let _ = ne.pop();
                    let lhs = ne.pop().unwrap_or(Sexp::Word("true"));
                    Sexp::List(vec![Sexp::Word("not"), lhs])
                }
                [Sexp::Word("and"), ..] => {
                    let mut ks = Vec::with_capacity(ne.len());
                    ks.push(Sexp::Word("and"));
                    for x in ne.into_iter().skip(1) {
                        if matches!(x, Sexp::Word("false")) {
                            return Sexp::Word("false");
                        }
                        if !matches!(x, Sexp::Word("true")) {
                            ks.push(x);
                        }
                    }
                    if ks.len() == 1 {
                        Sexp::Word("true")
                    } else if ks.len() == 2 {
                        ks.pop().unwrap_or(Sexp::Word("true"))
                    } else {
                        Sexp::List(ks)
                    }
                }
                [Sexp::Word("or"), ..] => {
                    let mut ks = Vec::with_capacity(ne.len());
                    ks.push(Sexp::Word("or"));
                    for x in ne.into_iter().skip(1) {
                        if matches!(x, Sexp::Word("true")) {
                            return Sexp::Word("true");
                        }
                        if !matches!(x, Sexp::Word("false")) {
                            ks.push(x);
                        }
                    }
                    if ks.len() == 1 {
                        Sexp::Word("false")
                    } else if ks.len() == 2 {
                        ks.pop().unwrap_or(Sexp::Word("false"))
                    } else {
                        Sexp::List(ks)
                    }
                }
                _ => Sexp::List(ne),
            }
        }
    }
}

fn sexp_byte_len(sexp: &Sexp<'_>) -> usize {
    let mut buf = String::new();
    write_verus_sexp(sexp, &mut buf);
    buf.len()
}

fn decompose_neg<'a>(ctx: Vec<Sexp<'a>>, f: Sexp<'a>) -> Vec<(Vec<Sexp<'a>>, Sexp<'a>)> {
    if matches!(f, Sexp::Word("true")) {
        return Vec::new();
    }
    let Sexp::List(items) = &f else {
        return vec![(ctx, f)];
    };
    if let [Sexp::Word("=>"), p, q] = items.as_slice() {
        let mut next_ctx = ctx;
        if let Some([Sexp::Word("and"), kids @ ..]) = p.list() {
            next_ctx.extend(kids.iter().cloned());
        } else {
            next_ctx.push(p.clone());
        }
        return decompose_neg(next_ctx, q.clone());
    }
    if let [Sexp::Word("and"), kids @ ..] = items.as_slice()
        && !kids.is_empty()
        && (has_switch_label(&f) || sexp_byte_len(&f) > 8_000)
    {
        let mut out = Vec::new();
        for kid in kids {
            out.extend(decompose_neg(ctx.clone(), kid.clone()));
        }
        return out;
    }
    if let [Sexp::Word("or"), a, b] = items.as_slice()
        && let Some([Sexp::Word("and"), b_kids @ ..]) = b.list()
        && b_kids.len() >= 2
        && let Some((sw_idx, sw_name)) = b_kids.iter().enumerate().find_map(|(i, x)| {
            if let Some([Sexp::Word("not"), inner]) = x.list()
                && is_switch_label(inner)
                && let Some(w) = inner.word()
            {
                Some((i, w))
            } else {
                None
            }
        })
    {
        let rest_kids: Vec<Sexp<'a>> = b_kids
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != sw_idx)
            .map(|(_, x)| x.clone())
            .collect();
        let rest = if rest_kids.len() == 1 {
            rest_kids[0].clone()
        } else {
            let mut v = Vec::with_capacity(rest_kids.len().saturating_add(1));
            v.push(Sexp::Word("and"));
            v.extend(rest_kids);
            Sexp::List(v)
        };
        // Exact Shannon expansion on `sw_name`:
        //   ¬(A ∨ (¬sw ∧ REST)) ⟺ (sw ∧ ¬A[sw:=true]) ∨ (¬sw ∧ ¬A[sw:=false] ∧ ¬REST)
        // Refuting both disjuncts refutes the original with zero side conditions.
        let a_true = subst_bool(a, sw_name, "true");
        let a_false = subst_bool(a, sw_name, "false");
        let mut out = Vec::new();
        if !matches!(a_true, Sexp::Word("true")) {
            let mut ctx_true = ctx.clone();
            ctx_true.push(Sexp::Word(sw_name));
            out.extend(decompose_neg(ctx_true, a_true));
        }
        let mut ctx_false = ctx;
        ctx_false.push(list(vec![Sexp::Word("not"), Sexp::Word(sw_name)]));
        ctx_false.push(list(vec![Sexp::Word("not"), a_false]));
        out.extend(decompose_neg(ctx_false, rest));
        return out;
    }
    vec![(ctx, f)]
}

fn clean_assertion<'a>(fact: &Sexp<'a>) -> Result<Sexp<'a>, Why> {
    let flat = flatten_logic(unannotated(fact));
    Ok(flatten_logic(said_plainly(&flat, &[], DepthLeft::of(RECURSION))?))
}

fn has_word_prefix(sexp: &Sexp<'_>, prefix: &str) -> bool {
    match sexp {
        Sexp::Word(w) => w.starts_with(prefix),
        Sexp::Quoted(_) => false,
        Sexp::List(items) => items.iter().any(|item| has_word_prefix(item, prefix)),
    }
}

fn is_big_unsigned_int(word: &str) -> bool {
    !word.starts_with('0')
        && word.len() >= 39
        && word.as_bytes().iter().all(u8::is_ascii_digit)
        && word.parse::<i128>().is_err()
}

fn cmp_unsigned_decimal(a: &str, b: &str) -> core::cmp::Ordering {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

fn collect_big_ints<'a>(sexp: &Sexp<'a>, out: &mut BTreeSet<&'a str>) {
    match sexp {
        Sexp::Word(w) if is_big_unsigned_int(w) => {
            out.insert(w);
        }
        Sexp::List(items) => {
            for item in items {
                collect_big_ints(item, out);
            }
        }
        Sexp::Word(_) | Sexp::Quoted(_) => {}
    }
}

fn replace_big_ints<'a>(sexp: &Sexp<'a>, ordered: &[&str], names: &'a [String]) -> Sexp<'a> {
    match sexp {
        Sexp::Word(w) if is_big_unsigned_int(w) => {
            if let Ok(idx) = ordered.binary_search_by(|cand| cmp_unsigned_decimal(cand, w)) {
                Sexp::Word(names[idx].as_str())
            } else {
                Sexp::Word(w)
            }
        }
        Sexp::List(items) => Sexp::List(
            items
                .iter()
                .map(|item| replace_big_ints(item, ordered, names))
                .collect(),
        ),
        other @ (Sexp::Word(_) | Sexp::Quoted(_)) => other.clone(),
    }
}

/// Splits a Verus SMT log into preamble commands (`before`) and per-query `(push)...(pop)` bodies,
/// keeping `:pattern` triggers intact for fast unsat-core extraction.
fn split_queries<'a>(forms: &[Sexp<'a>]) -> Result<(Vec<Sexp<'a>>, Vec<Vec<Sexp<'a>>>), Why> {
    let mut before = Vec::new();
    let mut inside: Option<Vec<Sexp<'a>>> = None;
    let mut found = Vec::new();
    for form in forms {
        match (form.list(), inside.as_mut()) {
            (Some([Sexp::Word("push"), ..]), None) => inside = Some(Vec::new()),
            (Some([Sexp::Word("pop"), ..]), Some(query)) => {
                found.push(core::mem::take(query));
                inside = None;
            }
            (Some([Sexp::Word("push" | "pop"), ..]), _) => return Err(Why::Unsupported),
            (_, Some(query)) => kept_for_core(form, query)?,
            (_, None) => kept_for_core(form, &mut before)?,
        }
    }
    Ok((before, found))
}

/// Keeps declarations and assertions for `core_of`, stripping `:named`/`:qid` while preserving `:pattern` triggers.
fn kept_for_core<'a>(form: &Sexp<'a>, into: &mut Vec<Sexp<'a>>) -> Result<(), Why> {
    match form.list() {
        Some([Sexp::Word("declare-sort" | "declare-const" | "declare-fun"), ..]) => into.push(unannotated(form)),
        Some([Sexp::Word("assert"), fact]) => into.push(list(vec![Sexp::Word("assert"), keep_patterns_only(fact)])),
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

/// Keeps only `:pattern` attributes on `(! t ...)`, dropping `:named`, `:qid`, `:skolemid`, etc.
fn keep_patterns_only<'a>(sexp: &Sexp<'a>) -> Sexp<'a> {
    match sexp {
        Sexp::List(items) => match items.as_slice() {
            [Sexp::Word("!"), inner, attrs @ ..] => {
                let cleaned_inner = keep_patterns_only(inner);
                let mut kept_attrs = Vec::new();
                let mut idx = 0_usize;
                while idx.saturating_add(1) < attrs.len() {
                    if matches!(attrs[idx], Sexp::Word(":pattern")) {
                        kept_attrs.push(Sexp::Word(":pattern"));
                        kept_attrs.push(keep_patterns_only(&attrs[idx.saturating_add(1)]));
                    }
                    idx = idx.saturating_add(2);
                }
                if kept_attrs.is_empty() {
                    cleaned_inner
                } else {
                    let mut out = Vec::with_capacity(kept_attrs.len().saturating_add(2));
                    out.push(Sexp::Word("!"));
                    out.push(cleaned_inner);
                    out.extend(kept_attrs);
                    Sexp::List(out)
                }
            }
            _ => Sexp::List(items.iter().map(keep_patterns_only).collect()),
        },
        Sexp::Word(_) | Sexp::Quoted(_) => sexp.clone(),
    }
}

/// Writes an S-expression iteratively without hitting `RECURSION` on raw unflattened Verus queries.
fn write_verus_sexp(sexp: &Sexp<'_>, out: &mut String) {
    enum Step<'a> {
        Visit(&'a Sexp<'a>),
        Space,
        Close,
    }
    let mut stack = vec![Step::Visit(sexp)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Space => out.push(' '),
            Step::Close => out.push(')'),
            Step::Visit(Sexp::Word(w)) => out.push_str(w),
            Step::Visit(Sexp::Quoted(q)) => {
                out.push('"');
                out.push_str(q);
                out.push('"');
            }
            Step::Visit(Sexp::List(items)) => {
                out.push('(');
                stack.push(Step::Close);
                for (idx, item) in items.iter().enumerate().rev() {
                    stack.push(Step::Visit(item));
                    if idx > 0 {
                        stack.push(Step::Space);
                    }
                }
            }
        }
    }
}

/// Iterative S-expression reader for Verus's raw SMT-LIB logs: Verus's weakest-precondition chains can nest
/// past `RECURSION` before flattening, and an explicit stack reads them without growing the call stack.
fn read_verus_sexps(text: &str) -> Result<Vec<Sexp<'_>>, Why> {
    let bytes = text.as_bytes();
    let mut i = 0_usize;
    let mut out: Vec<Sexp<'_>> = Vec::new();
    let mut stack: Vec<Vec<Sexp<'_>>> = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\n' | b'\r' => i = i.saturating_add(1),
            b';' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i = i.saturating_add(1);
                }
            }
            b'(' => {
                stack.push(Vec::new());
                i = i.saturating_add(1);
            }
            b')' => {
                let Some(done) = stack.pop() else {
                    return Err(Why::Malformed);
                };
                let item = Sexp::List(done);
                if let Some(top) = stack.last_mut() {
                    top.push(item);
                } else {
                    out.push(item);
                }
                i = i.saturating_add(1);
            }
            b'"' => {
                let start = i.saturating_add(1);
                i = start;
                while i < bytes.len() && bytes[i] != b'"' {
                    i = i.saturating_add(1);
                }
                if i >= bytes.len() {
                    return Err(Why::Malformed);
                }
                let item = Sexp::Quoted(&text[start..i]);
                if let Some(top) = stack.last_mut() {
                    top.push(item);
                } else {
                    out.push(item);
                }
                i = i.saturating_add(1);
            }
            _ => {
                let start = i;
                while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | b'(' | b')' | b';' | b'"') {
                    i = i.saturating_add(1);
                }
                let item = Sexp::Word(&text[start..i]);
                if let Some(top) = stack.last_mut() {
                    top.push(item);
                } else {
                    out.push(item);
                }
            }
        }
    }
    if !stack.is_empty() {
        return Err(Why::Malformed);
    }
    Ok(out)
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

/// Flattens associative `(and ...)` / `(or ...)` and curried `(=> a (=> b c))` into `(=> (and a b) c)`,
/// preserving exact logical equivalence while collapsing Verus's deep weakest-precondition chains.
fn flatten_logic<'a>(sexp: Sexp<'a>) -> Sexp<'a> {
    let Sexp::List(items) = sexp else {
        return sexp;
    };
    let mut flat: Vec<Sexp<'a>> = items.into_iter().map(flatten_logic).collect();
    match flat.as_slice() {
        [Sexp::Word(op @ ("and" | "or")), ..] => {
            let op = *op;
            let mut merged = Vec::with_capacity(flat.len());
            merged.push(Sexp::Word(op));
            for child in flat.into_iter().skip(1) {
                match child {
                    Sexp::List(sub) if matches!(sub.first(), Some(Sexp::Word(w)) if *w == op) => {
                        merged.extend(sub.into_iter().skip(1));
                    }
                    other @ (Sexp::Word(_) | Sexp::Quoted(_) | Sexp::List(_)) => merged.push(other),
                }
            }
            if merged.len() == 2 {
                merged.pop().unwrap_or_else(|| Sexp::List(Vec::new()))
            } else {
                Sexp::List(merged)
            }
        }
        [Sexp::Word("=>"), _, _] => {
            let Some(mut cur) = flat.pop() else {
                return Sexp::List(flat);
            };
            let Some(first) = flat.pop() else {
                return cur;
            };
            let mut hyps = vec![first];
            while let Sexp::List(mut sub) = cur {
                if matches!(sub.as_slice(), [Sexp::Word("=>"), _, _])
                    && let (Some(rhs), Some(lhs)) = (sub.pop(), sub.pop())
                {
                    hyps.push(lhs);
                    cur = rhs;
                    continue;
                }
                cur = Sexp::List(sub);
                break;
            }
            if hyps.len() == 1 {
                let Some(lhs) = hyps.pop() else {
                    return cur;
                };
                return Sexp::List(vec![Sexp::Word("=>"), lhs, cur]);
            }
            let mut merged = vec![Sexp::Word("and")];
            for h in hyps {
                match h {
                    Sexp::List(sub) if matches!(sub.first(), Some(Sexp::Word("and"))) => {
                        merged.extend(sub.into_iter().skip(1));
                    }
                    other @ (Sexp::Word(_) | Sexp::Quoted(_) | Sexp::List(_)) => merged.push(other),
                }
            }
            Sexp::List(vec![Sexp::Word("=>"), Sexp::List(merged), cur])
        }
        _ => Sexp::List(flat),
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

/// Strips outer `(! inner ...)` wrappers without cloning.
fn strip_outer_annot<'b, 'a>(mut sexp: &'b Sexp<'a>) -> &'b Sexp<'a> {
    while let Some([Sexp::Word("!"), inner, ..]) = sexp.list() {
        sexp = inner;
    }
    sexp
}

/// The function a fact defines as this one of SMT-LIB's, `(forall ((x Int) (y Int)) (= (F x y) (op x y)))`: `F`.
fn defined_as<'a>(fact: &Sexp<'a>, op: &str) -> Option<&'a str> {
    let [Sexp::Word("assert"), forall] = fact.list()? else {
        return None;
    };
    let [Sexp::Word("forall"), Sexp::List(binders), body] = strip_outer_annot(forall).list()? else {
        return None;
    };
    let [x, y] = binders.as_slice() else {
        return None;
    };
    let ([Sexp::Word(x), Sexp::Word("Int")], [Sexp::Word(y), Sexp::Word("Int")]) = (x.list()?, y.list()?) else {
        return None;
    };
    let [Sexp::Word("="), defined, by] = strip_outer_annot(body).list()? else {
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
/// `y` or below `(- y)`, which with the second is below `|y|`. Keeps `:pattern` triggers for `core_of`.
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
    let body = list(vec![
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
    ]);
    let fact = list(vec![
        w("assert"),
        list(vec![
            w("forall"),
            list(vec![list(vec![w("x"), w("Int")]), list(vec![w("y"), w("Int")])]),
            list(vec![
                w("!"),
                body,
                w(":pattern"),
                list(vec![of(d)]),
                w(":pattern"),
                list(vec![of(m)]),
            ]),
        ]),
    ]);
    query[div] = fact;
    query.remove(modulo);
    query
}

/// Step 3: runs cvc5 incrementally over all queries in a Verus SMT log with `:pattern` triggers intact,
/// returning each query's unsat-core assertion names.
fn incremental_cores(
    before: &[Sexp<'_>],
    query_bodies: &[Vec<Sexp<'_>>],
    tools: &Tools,
) -> Result<Vec<BTreeSet<String>>, NoQuestion> {
    let mut asked = String::from("(set-logic ALL)\n(set-option :incremental true)\n");
    let mut p_num = 0_usize;
    for form in before {
        match form.list() {
            Some([Sexp::Word("assert"), fact]) => {
                asked.push_str("(assert (! ");
                write_verus_sexp(fact, &mut asked);
                asked.push_str(&format!(" :named {CORE_NAME}p_{p_num}))\n"));
                p_num = p_num.saturating_add(1);
            }
            Some(_) | None => {
                write_verus_sexp(form, &mut asked);
                asked.push('\n');
            }
        }
    }
    for body in query_bodies {
        asked.push_str("(push 1)\n");
        let mut q_num = 0_usize;
        for form in body {
            match form.list() {
                Some([Sexp::Word("assert"), fact]) => {
                    asked.push_str("(assert (! ");
                    write_verus_sexp(fact, &mut asked);
                    asked.push_str(&format!(" :named {CORE_NAME}q_{q_num}))\n"));
                    q_num = q_num.saturating_add(1);
                }
                Some(_) | None => {
                    write_verus_sexp(form, &mut asked);
                    asked.push('\n');
                }
            }
        }
        asked.push_str("(check-sat)\n(get-unsat-core)\n(pop 1)\n");
    }
    let args = [
        "--lang=smt2".to_string(),
        "--produce-unsat-cores".to_string(),
        "--unsat-cores-mode=sat-proof".to_string(),
    ];
    let said =
        run_with_input(&tools.cvc5, &args, &asked).map_err(|failure| NoQuestion::NoCore(format!("{failure:?}")))?;
    let parsed = read_verus_sexps(&said.output).map_err(|why| NoQuestion::NoCore(format!("{why:?}")))?;
    let mut cores = Vec::with_capacity(query_bodies.len());
    let mut iter = parsed.iter();
    for _ in 0..query_bodies.len() {
        let Some(Sexp::Word("unsat")) = iter.next() else {
            return Err(NoQuestion::NoCore(said.output.chars().take(300).collect()));
        };
        let Some(Sexp::List(names)) = iter.next() else {
            return Err(NoQuestion::NoCore(said.output.chars().take(300).collect()));
        };
        let mut held = BTreeSet::new();
        for n in names {
            if let Some(w) = n.word() {
                held.insert(w.to_string());
            }
        }
        cores.push(held);
    }
    Ok(cores)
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
