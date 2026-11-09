#!/usr/bin/env python3
"""Plants bugs in the Rust checker. Each must be seen by what `check.sh` runs before it reaches Lean: the
stale check of the generated rows, and `translate/both.py`, which stops on a verdict that moved.

So this holds the cases to account, as `run.py` holds the Lean proofs. A plant is one text edit of the Rust.
It is caught only if the edit applies once, the gate's program still builds, and what `check.sh` compares
then differs or stops. The first 102 are the independent check's of these proofs, and the rest the agent's
that wrote the fixes, so those want another reader, as AGENTS.md asks. The gate's own plant for S-VERIFY-03
is under `plants/`.

With `--gate` a plant is held to the gate instead: what `checks/43-small-checker` runs must see it, with no Lean
and no `check.sh`, which no gate check runs. It takes TEMPER_V2_SOLVERS as that check does.

usage: plants/rust.py [--gate] [--workers n] [plant name ...]
(writes plants_rust.out, or plants_gate.out with --gate, when run on all of them)
Run it on committed work: it builds a copy of HEAD, one for each worker, and never the checkout.
"""
import concurrent.futures
import filecmp
import os
import queue
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
ROOT = HERE.parent.parent.parent
A = "crates/temper-check/src/checker/apply.rs"
AR = "crates/temper-check/src/checker/arith.rs"
M = "crates/temper-check/src/checker/mod.rs"
J = "crates/temper-check/src/checker/judge.rs"
T = "crates/temper-step/src/terms.rs"
X = "crates/temper-check/src/checker/text.rs"
S = "crates/temper-check/src/checker/schema.rs"
ST = "crates/temper-check/src/checker/steps.rs"
TB = "crates/temper-check/src/checker/table.rs"
GENERATED_ROWS = ("Checker/Rules/Rows.lean", "Checker/RuleTable.lean", "Axioms.lean")

PLANTS = [
    ("int-eq-not-above",AR,"    if lower >= *value || *value >= upper {","    if *value >= upper {"),
    ("int-eq-not-below",AR,"    if lower >= *value || *value >= upper {","    if lower >= *value {"),
    ("ite-neg-branch-any-sides",TB,"        \"(= (not y) x)\",\n        \"c x y\",\n        \"(= (ite c x y) (= c x))\",","        \"(= y x)\",\n        \"c x y\",\n        \"(= (ite c x y) (= c x))\","),
    ("int-geq-any-variable",AR,"    if *times != *variable || terms.sort_of(*times)? != INT {","    if terms.sort_of(*times)? != INT {"),
    ("int-geq-bound-too-low",AR,"    if reached < *bound || short >= *bound {","    if short >= *bound {"),
    ("int-geq-bound-too-high",AR,"    if reached < *bound || short >= *bound {","    if reached < *bound {"),
    ("trans-no-middle",A,"        if left != end {\n            return Err(Why::SideConditionFails);\n        }\n","        let _ = left;\n"),
    ("cong-no-left-check",A,"        if left != id_at(children, place) {\n            return Err(Why::SideConditionFails);\n        }\n","        let _ = (left, place);\n"),
    ("cong-ignores-open-scopes",A,"                    if terms.is_free_in(id_at(vars.as_slice(), at_var), id_at(context.open_assumptions, at_open))? {\n                        return Err(Why::SideConditionFails);\n                    }\n",""),
    ("distinct-elim-no-compare",A,"    if and_of(terms, pairs)? != right {\n        return Err(Why::SideConditionFails);\n    }\n    /*@\n    proof {\n        terms.lemma_trees_tell_ids();\n    }\n    @*/\n    Ok(*equality)\n}\n\nfn distinct_values","    let _ = and_of(terms, pairs)?;\n    let _ = right;\n    Ok(*equality)\n}\n\nfn distinct_values"),
    ("distinct-values-no-check",A,"    if !are_distinct_values(terms, *left, *right, terms.depth())? {\n        return Err(Why::SideConditionFails);\n    }\n",""),
    ("aci-any",A,"    if !all_among(one.as_slice(), other.as_slice()) || !all_among(other.as_slice(), one.as_slice()) {\n        return Ok(false);\n    }\n","    let _ = (&one, &other);\n"),
    ("instantiate-no-sort",A,"        if terms.sort_of(id_at(vars.as_slice(), at))? != terms.sort_of(id_at(values, at))? {\n            return Err(Why::ArgumentsDoNotFit);\n        }\n",""),
    ("instantiate-no-length",A,"    if vars.len() != values.len() {\n        return Err(Why::ArgumentsDoNotFit);\n    }\n",""),
    ("rename-no-capture-check",A,"                if targets.contains(&var) {\n                    return Err(Why::SideConditionFails);\n                }\n",""),
    ("alpha-no-free-check",A,"        if terms.is_free_in(old_var, *term)? || terms.is_free_in(new_var, *term)? {\n            return Err(Why::SideConditionFails);\n        }\n",""),
    ("alpha-no-sort-check",A,"if !both_vars || terms.sort_of(old_var)? != terms.sort_of(new_var)? || !targets.insert(new_var) {","if !both_vars || !targets.insert(new_var) {"),
    ("exists-elim-no-compare",A,"    if terms.not(forall)? != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (forall, right);\n"),
    ("var-elim-occurs",A,"if variable != var || terms.is_free_in(var, value)? {","if variable != var {"),
    ("var-elim-other-var",A,"if variable != var || terms.is_free_in(var, value)? {","if terms.is_free_in(var, value)? {"),
    ("var-elim-no-compare",A,"    if substituted != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (substituted, right);\n"),
    ("miniscope-no-compare",A,"    if terms.op(Op::And, parts)? != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (parts, right);\n"),
    ("unused-no-compare",A,"    if expected != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (expected, right);\n"),
    ("dt-inst-no-compare",A,"    if terms.equals(of, built)? != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (of, built, right);\n"),
    ("dt-sel-no-compare",A,"    if at == selectors.len() || at >= fields.len() || id_at(fields.as_slice(), at) != right {","    let _ = right;\n    if at == selectors.len() || at >= fields.len() {"),
    ("dt-test-no-compare",A,"    if terms.truth(head == *constructor) != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (head, right);\n"),
    ("dt-cons-any-head",A,"    if left_head != right_head {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (left_head, right_head);\n"),
    ("dt-cons-no-compare",A,"    if and_of(terms, pairs)? != right {\n        return Err(Why::SideConditionFails);\n    }\n    /*@ proof { terms.lemma_trees_tell_ids(); } @*/\n    Ok(*equality)\n}\n\n/*@\nproof fn lemma_equations_between","    let _ = (pairs, right);\n    Ok(*equality)\n}\n\n/*@\nproof fn lemma_equations_between"),
    ("clash-right-any",A,"if right != FALSE || !are_distinct_values(","if !are_distinct_values("),
    ("clash-no-distinct",A,"if right != FALSE || !are_distinct_values(terms, compared_left, compared_right, terms.depth())? {","if right != FALSE || (false && !are_distinct_values(terms, compared_left, compared_right, terms.depth())?) {"),
    ("reorder-no-check",A,"        if !held.contains(&id_at(items.as_slice(), at)) {\n            return Err(Why::SideConditionFails);\n        }\n","        let _ = &held;\n"),
    ("chain-no-subset",A,"    if !only_itself && any_missing {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (only_itself, any_missing);\n"),
    ("chain-no-length",A,"    if count != polarities.len() || count != pivots.len() {\n        return Err(Why::ArgumentsDoNotFit);\n    }\n",""),
    ("res-pivot-swapped",A,"    Ok(if side { (pivot, negated) } else { (negated, pivot) })","    Ok(if side { (negated, pivot) } else { (pivot, negated) })"),
    ("not-or-elim-no-not",A,"    let item = nth_item(terms, disjunction, Op::Or, *index)?;\n    Ok(terms.not(item)?)","    let item = nth_item(terms, disjunction, Op::Or, *index)?;\n    Ok(item)"),
    ("skolemize-no-not",A,"    Ok(terms.substitute(negated, &map, /*@ Ghost(sigma), @*/ depth)?)","    let _ = negated;\n    Ok(terms.substitute(body, &map, /*@ Ghost(sigma), @*/ depth)?)"),
    ("dt-split-loses-one",A,"    clause_of(terms, testers)\n","    testers.pop();\n    clause_of(terms, testers)\n"),
    ("process-scope-any",A,"    if *concluded == FALSE {\n        return Ok(terms.not(antecedent)?);\n    }\n","    if *concluded == FALSE || true {\n        return Ok(terms.not(antecedent)?);\n    }\n"),
    ("lemma-not-negated",A,"    let all = and_of(terms, Terms::list_of(facts.as_slice()))?;\n    Ok(terms.not(all)?)","    let all = and_of(terms, Terms::list_of(facts.as_slice()))?;\n    Ok(all)"),
    ("eval-lt-as-le",AR,"Op::Lt => left < right,","Op::Lt => left <= right,"),
    ("eval-ge-as-gt",AR,"Op::Ge => left >= right,","Op::Ge => left > right,"),
    ("eval-xor-or",AR,"Value::Bool(truth(*left)? != truth(*right)?)","Value::Bool(truth(*left)? || truth(*right)?)"),
    ("poly-norm-any",AR,"    if !holds_each(&left_form, &right_form) || !holds_each(&right_form, &left_form) {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (left_form, right_form);\n"),
    ("poly-neg-keeps-sign",AR,"                part,\n                true,","                part,\n                false,"),
    ("poly-rel-zero-scale",AR,"    if *scale == 0 {\n        return Err(Why::SideConditionFails);\n    }\n",""),
    ("poly-rel-no-sign",AR,"if op != same || (needs_one_sign && (left_scale > 0) != (right_scale > 0)) {","if op != same {"),
    ("poly-rel-no-args",AR,"    if *x1_read != x1 || *x2_read != x2 || *y1_read != y1 || *y2_read != y2 {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (x1_read, x2_read, y1_read, y2_read);\n"),
    ("mult-neg-no-turn",AR,"        Op::Lt => {\n            if positive {\n                Op::Lt\n            } else {\n                Op::Gt\n            }\n        }","        Op::Lt => {\n            if positive {\n                Op::Lt\n            } else {\n                Op::Lt\n            }\n        }"),
    ("tight-wrong-way",AR,"        bound.checked_sub(1)\n","        bound.checked_add(1)\n"),
    ("sum-always-strict",AR,"let relation = if strict { Op::Lt } else { Op::Le };","let relation = if strict || true { Op::Lt } else { Op::Le };"),
    ("distinct-any-call",AR,"            if !is_constructor(terms, *left_symbol) || !is_constructor(terms, *right_symbol) {\n                return Ok(false);\n            }\n",""),
    ("assume-any",J,"        if !self.facts.contains(&fact) {\n            return Err(Why::AssumptionNotInQuestion);\n        }\n",""),
    ("scope-names-stay",ST,"            self.visible.remove(gone);\n","            let _ = gone;\n"),
    ("discharge-no-implication",J,"        let implication = self.terms.op(Op::Implies, parts)?;","        let implication = { let _ = (assumption, parts); concluded };"),
    ("no-end-check",ST,"            ends_on_false,\n","            ends_on_false: { let _ = ends_on_false; true },\n"),
    ("no-scope-check",ST,"no_scope_open: self.scopes.is_empty(),","no_scope_open: true,"),
    ("no-hash-check",M,"let names_this_obligation = *named == hash.as_str();","let names_this_obligation = { let _ = (named, hash); true };"),
    ("stated-ignored",M,"        let said = self.term(stated)?;\n        if said != concluded {\n            return Err(Why::ConclusionDiffers);\n        }\n","        let _ = self.term(stated)?;\n"),
    ("subst-may-capture",T,"                                return Err(TermError::WouldCapture);","                                let _ = TermError::WouldCapture;"),
    ("subst-under-binder",T,"                    inner.remove(&id_at(vars.as_slice(), at_var));\n",""),
    ("witness-of-open",T,"        if !held.is_empty() {\n            return Err(TermError::WitnessOfOpenFormula);\n        }\n","        let _ = held;\n"),
    ("binder-repeat",T,"if !is_var || !distinct.insert(id_at(vars.as_slice(), at)) {","if !is_var || (!distinct.insert(id_at(vars.as_slice(), at)) && false) {"),
    ("binder-empty",T,"if vars.is_empty() || self.sort_of(body)? != BOOL {","if self.sort_of(body)? != BOOL {"),
    ("witness-keeps-frees-wrong",T,"            if !distinct.contains(&next) {\n                free.push(next);\n            }\n","            free.push(next);\n"),
    ("ite-branches-any",T,"if self.sort_of(*condition)? == BOOL && self.sort_of(*otherwise)? == sort {","if self.sort_of(*condition)? == BOOL && { let _ = otherwise; true } {"),
    ("eq-any-sorts",T,"                if left == right {\n","                if { let _ = (left, right); true } {\n"),
    ("select-any-index",T,"if self.sort_of(*index)? == *index_sort {","if { let _ = (index, index_sort); true } {"),
    ("question-may-say-var",X,"[Sexp::Word(word), Sexp::Word(name), sort] if *word == \"var\" && !self.in_question => {","[Sexp::Word(word), Sexp::Word(name), sort] if *word == \"var\" => {"),
    ("question-may-purify",X,"[Sexp::Word(word), of] if *word == \"purify\" && !self.in_question => {","[Sexp::Word(word), of] if *word == \"purify\" => {"),
    ("question-may-witness",X,"[Sexp::Word(word), of, Sexp::Word(index)] if *word == \"witness\" && !self.in_question => {","[Sexp::Word(word), of, Sexp::Word(index)] if *word == \"witness\" => {"),
    ("reserved-free",X,"    if is_reserved(name) {\n        return Err(Why::ReservedName);\n    }\n","    let _ = (name, is_reserved(name));\n"),
    ("row-var-rebinds",S,"                    if *bound != term {\n                        return Err(Why::DoesNotMatch);\n                    }\n","                    let _ = bound;\n"),
    ("row-literal-matches-all",S,"            if literal == term {\n                Ok(())\n            } else {\n                Err(Why::DoesNotMatch)\n            }","            let _ = (literal, term);\n            Ok(())"),
    ("row-kind-any",S,"        Kind::Bool | Kind::List => sort == BOOL,\n        Kind::Int => sort == INT,\n","        Kind::Bool | Kind::List => true,\n        Kind::Int => true,\n"),
    ("row-bool-wrong",TB,'rewrite("bool-xor-false", "(x Bool)", "x", "(= (xor x false) x)"),','rewrite("bool-xor-false", "(x Bool)", "x", "(= (xor x false) (not x))"),'),
    ("list-row-de-morgan-wrong",TB,'"(= (not (or x y zs)) (and (not x) (not (singleton_elim (or y zs)))))"','"(= (not (or x y zs)) (and x (not (singleton_elim (or y zs)))))"'),
    ("list-row-distrib-wrong",TB,'"(= (=> (or y w ys) z) (and (=> y z) (=> (singleton_elim (or w ys)) z)))"','"(= (=> (or y w ys) z) (and (=> y z) (=> z (singleton_elim (or w ys)))))"'),
    ("list-spread-keeps-identity",S,"    if list == identity {\n","    if list == identity && false {\n"),
    ("eval-gt-as-ge",AR,"Op::Gt => left > right,","Op::Gt => left >= right,"),
    ("eval-le-as-lt",AR,"Op::Le => left <= right,","Op::Le => left < right,"),
    ("eval-implies-or",AR,"Value::Bool(!left || right)","Value::Bool(left || right)"),
    ("eval-or-as-and",AR,"        any = any || value;","        any = any && value;"),
    ("eval-and-as-or",AR,"        all = all && value;","        all = all || value;"),
    ("eval-not-id",AR,"Value::Bool(!truth(*value)?)","Value::Bool(truth(*value)?)"),
    ("eval-ite-swap",AR,"        let chosen = if truth(evaluate_term(terms, *condition, below.child())?)? {\n            then\n        } else {\n            otherwise\n        };","        let chosen = if truth(evaluate_term(terms, *condition, below.child())?)? {\n            otherwise\n        } else {\n            then\n        };"),
    ("eval-eq-neq",AR,"Value::Bool(*left == *right)","Value::Bool(*left != *right)"),
    ("eval-sub-rev",AR,"let Some(difference) = number(*left)?.checked_sub(number(*right)?) else {","let Some(difference) = number(*right)?.checked_sub(number(*left)?) else {"),
    ("eval-neg-id",AR,"            let Some(negative) = 0_i128.checked_sub(number(*value)?) else {\n                return Err(Why::NumberTooLarge);\n            };\n            Value::Int(negative)","            Value::Int(number(*value)?)"),
    ("poly-sub-keeps-sign",AR,"                right,\n                true,","                right,\n                false,"),
    ("poly-mul-drops-sort",AR,"        let take_left = at_right >= right.len()\n            || (at_left < left.len() && id_at(left, at_left).comes_before(id_at(right, at_right)));\n","        let take_left = at_left < left.len();\n"),
    ("factoring-drops-all-repeats",A,"        if seen.insert(item) {\n            kept.push(item);","        if seen.insert(item) && at > 0 {\n            kept.push(item);"),
    ("and-elim-off-by-one",A,"    let at = index_of(terms, index)?;\n","    let at = index_of(terms, index)?.saturating_add(1);\n"),
    ("not-and-as-and",A,"    let items = each_negated(terms, conjunction)?;\n    Ok(terms.op(Op::Or, items)?)","    let items = each_negated(terms, conjunction)?;\n    Ok(terms.op(Op::And, items)?)"),
    ("cnf-and-neg-no-conj",A,"    let mut items = Terms::list_of(&[*conjunction]);\n","    let mut items = Terms::list_of(&[]);\n"),
    ("cnf-or-pos-no-not",A,"    let mut clause = Terms::list_of(&[negated]);\n","    let mut clause = Terms::list_of(&[*disjunction]);\n"),
    ("cnf-or-neg-no-not",A,"    let parts = Terms::list_of(&[*disjunction, negated]);","    let parts = Terms::list_of(&[*disjunction, item]);\n    let _ = negated;"),
    ("without-removes-all",A,"            items.remove(at);\n","            items.clear();\n"),
    ("aci-one-way-only",A,"    if !all_among(one.as_slice(), other.as_slice()) || !all_among(other.as_slice(), one.as_slice()) {\n        return Ok(false);\n    }\n","    if !all_among(one.as_slice(), other.as_slice()) {\n        return Ok(false);\n    }\n"),
    ("aci-or-never-tried",A,"    let under_or = is_or && same_items(terms, left, right, Op::Or, FALSE)?;\n","    let under_or = false && is_or && same_items(terms, left, right, Op::Or, FALSE)?;\n"),
    ("aci-and-never-tried",A,"    let under_and = is_and && same_items(terms, left, right, Op::And, TRUE)?;\n","    let under_and = false && is_and && same_items(terms, left, right, Op::And, TRUE)?;\n"),
    ("aci-or-keeps-its-identity",A,"    let under_or = is_or && same_items(terms, left, right, Op::Or, FALSE)?;\n","    let under_or = is_or && same_items(terms, left, right, Op::Or, TRUE)?;\n"),
    ("aci-and-keeps-its-identity",A,"    let under_and = is_and && same_items(terms, left, right, Op::And, TRUE)?;\n","    let under_and = is_and && same_items(terms, left, right, Op::And, FALSE)?;\n"),
    # ---- arith_trichotomy ----
    ("trichotomy-any-first-side",AR,"    if a != c || b != d {\n        return Err(Why::SideConditionFails);\n    }\n","    if b != d {\n        return Err(Why::SideConditionFails);\n    }\n    let _ = c;\n"),
    ("trichotomy-any-second-side",AR,"    if a != c || b != d {\n        return Err(Why::SideConditionFails);\n    }\n","    if a != c {\n        return Err(Why::SideConditionFails);\n    }\n    let _ = d;\n"),
    ("trichotomy-at-least-denies-more",AR,"        return Ok(Some((Op::Lt, a, b)));\n    }\n    if let Some((a, b)) = sides_of(terms, literal, Op::Le)?","        return Ok(Some((Op::Gt, a, b)));\n    }\n    if let Some((a, b)) = sides_of(terms, literal, Op::Le)?"),
    ("trichotomy-at-most-denies-less",AR,"        return Ok(Some((Op::Gt, a, b)));\n    }\n    let Some(under) = terms.negated(literal)?","        return Ok(Some((Op::Lt, a, b)));\n    }\n    let Some(under) = terms.negated(literal)?"),
    ("trichotomy-negation-ignored",AR,"    let Some(under) = terms.negated(literal)? else {\n        return Ok(None);\n    };\n","    let under = match terms.negated(literal)? {\n        Some(under) => under,\n        None => literal,\n    };\n"),
    ("trichotomy-gives-the-first-again",AR,"(Op::Eq, Op::Lt) => Op::Gt,","(Op::Eq, Op::Lt) => Op::Lt,"),
    ("trichotomy-gives-less-for-more",AR,"(Op::Eq, Op::Gt) => Op::Lt,","(Op::Eq, Op::Gt) => Op::Gt,"),
    ("trichotomy-gives-less-for-equal",AR,"(Op::Lt, Op::Gt) => Op::Eq,","(Op::Lt, Op::Gt) => Op::Lt,"),
    ("trichotomy-takes-either-order",AR,"(Op::Eq, Op::Lt) => Op::Gt,","(Op::Eq, Op::Lt) | (Op::Lt, Op::Eq) => Op::Gt,"),
    # ---- chain_resolution ----
    ("chain-keeps-its-own-side",A,"let takes = one_then(there, taken.as_slice());","let takes = Terms::list_of(taken.as_slice());"),
    ("chain-forgets-later-pivots",A,"let takes = one_then(there, taken.as_slice());","let takes = one_then(there, &[]);"),
    ("chain-first-keeps-its-pivots",A,"let mut kept = list_diff(/*@ Ghost(*terms), @*/ items.as_slice(), taken.as_slice());","let mut kept = list_diff(/*@ Ghost(*terms), @*/ items.as_slice(), &[]);"),
    ("chain-takes-out-every-repeat",A,"                taking.remove(place);\n","                let _ = place;\n"),
    ("chain-reads-a-literal-as-a-list",A,"        None => Err(Why::PremisesDoNotFit),\n    }\n}\n\n/// Where this id first stands in a list.","        None => Ok(Terms::list_of(&[clause])),\n    }\n}\n\n/// Where this id first stands in a list."),
    ("chain-no-unit-pivot",A,"        if clause != there {\n            let items = clause_items(terms, clause)?;","        if true {\n            let items = clause_items(terms, clause)?;"),
    ("chain-first-no-unit-pivot",A,"    if clause == first {\n        return clause_of(terms, left);\n    }\n","    let _ = first;\n"),
    ("chain-reads-the-sides-the-other-way",A,"        let (here, there) = side_at(sides.as_slice(), step);\n        let clause = id_at(premises, at);","        let (there, here) = side_at(sides.as_slice(), step);\n        let clause = id_at(premises, at);"),
    ("chain-leaves-the-last-first",A,"    let mut kept = list_diff(/*@ Ghost(*terms), @*/ items.as_slice(), taken.as_slice());\n    /*@ let ghost diff = kept@; let ghost was_left = left@; @*/\n    kept.append(&mut left);","    let mut kept = list_diff(/*@ Ghost(*terms), @*/ items.as_slice(), taken.as_slice());\n    /*@ let ghost diff = kept@; let ghost was_left = left@; @*/\n    left.append(&mut kept);\n    let mut kept = left;"),
    ("chain-takes-any-number-of-pivots",A,"    if count == 0 || count != polarities.len() || count != pivots.len() {\n        return Err(Why::ArgumentsDoNotFit);\n    }\n    /*@\n    let ghost before = *terms;\n    let ghost sig = before.sig();\n    let ghost trees = arg_trees(before, args@);\n    let ghost pols = before.tms(polarities@);\n    let ghost ls = before.tms(pivots@);\n    let ghost cs = before.tms(premises@);\n    let ghost rest","    if count == 0 || polarities.len() != pivots.len() {\n        return Err(Why::ArgumentsDoNotFit);\n    }\n    /*@\n    let ghost before = *terms;\n    let ghost sig = before.sig();\n    let ghost trees = arg_trees(before, args@);\n    let ghost pols = before.tms(polarities@);\n    let ghost ls = before.tms(pivots@);\n    let ghost cs = before.tms(premises@);\n    let ghost rest"),
    ("chain-of-no-pivots",A,"    if count == 0 || count != polarities.len() || count != pivots.len() {","    if count != polarities.len() || count != pivots.len() {"),
    ("chain-premise-read-off-by-one",A,"        let clause = id_at(premises, at);\n        /*@\n        let ghost n = step as int;","        let clause = id_at(premises, step);\n        /*@\n        let ghost n = step as int;"),
    # ---- quant-merge-prenex ----
    ("prenex-merges-any-quantifier",A,"    if !same {\n        /*@ proof { assert(terms.tms(Seq::<TermId>::empty()) =~= Seq::<Tm>::empty()); assert(vars_of(Seq::<Tm>::empty()) =~= Seq::<V>::empty()); } @*/\n        return Ok((Vec::new(), term));\n    }\n","    let _ = same;\n"),
    ("prenex-stops-at-the-first-level",A,"    let (mut under, inner) = merged_prenex(terms, *body, quantifier, below.child())?;\n","    let _ = below;\n    let (mut under, inner) = (Vec::new(), *body);\n"),
    ("prenex-no-comparison",A,"    let merged = terms.quantified(quantifier, all, inner)?;\n    if merged != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (quantifier, all, inner, right);\n"),
    ("prenex-loses-the-outer-binder",A,"    let mut all = Terms::list_of(vars.as_slice());\n    let (mut under, inner) = merged_prenex(terms, body, quantifier, terms.depth())?;","    let mut all = Vec::new();\n    let _ = vars;\n    let (mut under, inner) = merged_prenex(terms, body, quantifier, terms.depth())?;"),
    ("prenex-inner-first",A,"    let mut all = Terms::list_of(vars.as_slice());\n    /*@ let ghost (outer, more) = (all@, under@); @*/\n    all.append(&mut under);","    let mut all = Terms::list_of(vars.as_slice());\n    /*@ let ghost (outer, more) = (all@, under@); @*/\n    under.append(&mut all);\n    let mut all = under;"),
    ("prenex-keeps-the-nested-body",A,"        return Ok((Vec::new(), term));\n    };\n    let same = match (*found, quantifier) {","        return Ok((Vec::new(), TRUE));\n    };\n    let same = match (*found, quantifier) {"),
    # ---- bool-or-taut ----
    ("or-taut-no-negation",TB,'"(= (or xs w ys (not w) zs) true)"','"(= (or xs w ys w zs) true)"'),
    ("or-taut2-no-negation",TB,'"(= (or xs (not w) ys w zs) true)"','"(= (or xs w ys w zs) true)"'),
    ("or-taut-false",TB,'"(= (or xs w ys (not w) zs) true)"','"(= (or xs w ys (not w) zs) false)"'),
    ("or-taut2-the-other-way",TB,'"(= (or xs (not w) ys w zs) true)"','"(= (or xs w ys (not w) zs) true)"'),
    ("trichotomy-one-denied-twice",AR,"        _ => return Err(Why::SideConditionFails),\n    };\n    let parts = Terms::list_of(&[a, b]);\n    /*@\n    proof {\n        assert(lean::third_relation(r, s) == Some(third));","        _ => Op::Eq,\n    };\n    let parts = Terms::list_of(&[a, b]);\n    /*@\n    proof {\n        assert(lean::third_relation(r, s) == Some(third));"),
    # ---- absorb ----
    ("absorb-with-no-zero",A,"    if !all_among(&[zero], items.as_slice()) {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (&zero, &items);\n"),
    ("absorb-of-what-is-no-list",A,"    if terms.op_args(list, op)?.is_none() {\n        return Err(Why::SideConditionFails);\n    }\n",""),
    ("absorb-to-any-item",A,"    } else if zero == TRUE {\n        (Op::Or, FALSE)\n    } else {\n        return Err(Why::SideConditionFails);\n    };\n    if terms.op_args(list, op)","    } else {\n        (Op::Or, FALSE)\n    };\n    if terms.op_args(list, op)"),
    ("absorb-loses-its-zero",A,"    let (op, identity) = if zero == FALSE {\n        (Op::And, TRUE)\n","    let (op, identity) = if zero == FALSE {\n        (Op::And, FALSE)\n"),
    ("absorb-nothing-through-an-or",A,"    } else if zero == TRUE {\n        (Op::Or, FALSE)\n","    } else if zero == TRUE && false {\n        (Op::Or, FALSE)\n"),
    ("aci-flatten-drops",A,"        found.append(&mut more);\n        at = at.saturating_add(1);","        found.append(&mut more);\n        at = items.len();"),
    ("symm-loses-not",A,"    let turned = terms.equals(right, left)?;\n    Ok(terms.not(turned)?)","    let turned = terms.equals(right, left)?;\n    Ok(turned)"),
    ("skolem-intro-other",A,"    let of = *of;\n    Ok(terms.equals(*purified, of)?)","    let of = *of;\n    let _ = of;\n    Ok(terms.equals(*purified, *purified)?)"),
    ("mult-pos-condition-negative",AR,"let sign = if positive { Op::Gt } else { Op::Lt };","let sign = if positive { Op::Ge } else { Op::Lt };"),
    ("sum-ub-eq-any",AR,"} else if !(*op == Op::Le || *op == Op::Eq) {","} else if !(*op == Op::Le || *op == Op::Eq || *op == Op::Ge) {"),
    ("question-facts-any-sort",X,"        let sort = terms.sort_of(fact_read)?;\n        let of_bool = sort == BOOL;\n        if !of_bool {\n            /*@\n            proof {\n                if in_grammar {\n                    assert(says_term(command_read->List_0[1], Seq::empty(), as_a_question(), terms, terms.tm(fact_read)));\n                    assert(sort_of(terms.sig(), terms.tm(fact_read)) != Some(BOOL));\n                }\n            }\n            @*/\n            return Err(Why::Term(TermError::IllSorted));\n        }\n",""),
    ("suppose-any-sort",J,"        if self.terms.sort_of(supposed)? != BOOL {\n            return Err(Why::Term(TermError::IllSorted));\n        }\n",""),
    ("lemma-any-checker",M,"        hashes_agree(&self.hashing.hash(canonical), &lemma.accepted.obligation)\n            && is_this_checker(self.hashing, &lemma.accepted.checker)\n","        hashes_agree(&self.hashing.hash(canonical), &lemma.accepted.obligation)\n"),
    ("datatype-redeclare-any",T,"        let held = self.constructors.get(&datatype);\n        let clashes = match held {\n            Some(existing) => !same_list(existing.as_slice(), names.as_slice()),\n            None => false,\n        };\n        if clashes {\n            return Err(TermError::DeclaredTwice);\n        }\n        if held.is_none() {\n            self.constructors.insert(datatype, names);\n        }\n","        self.constructors.insert(datatype, names);\n"),
    ("declare-any-twice",T,"            return if existing.same(&symbol) {\n                Ok(())\n            } else {\n                Err(TermError::DeclaredTwice)\n            };\n","            return Ok(());\n"),
    ("tester-any-sort",T,"            *datatype == self.sort_of(of)?\n","            { let _ = datatype; true }\n"),
    # ---- A signature Lean can't say, or that has no model ----
    ("a-selector-said-twice",T,"                let selector: &str = field.selector.as_str();\n                if !names.insert(selector) {\n                    return Err(TermError::BadDatatype);\n                }\n",""),
    ("a-constructor-said-twice",T,"            let constructor_name: &str = constructor.name.as_str();\n            if !names.insert(constructor_name) {\n                return Err(TermError::BadDatatype);\n            }\n",""),
    ("a-datatype-with-no-finite-value", T, """        if has_a_value {
            Ok(())
        } else {
            Err(TermError::BadDatatype)
        }
""", """        let _ = has_a_value;
        Ok(())
"""),
    ("a-map-has-a-value-with-no-element",T,"                SortNode::Array { element, .. } => {\n                    /*@ proof { assert(self.node_fits(self.sorts@[at.0 as int], at.0 as int)); } @*/\n                    at = *element;\n                }\n","                SortNode::Array { .. } => return Ok(true),\n"),
    ("a-map-keyed-by-a-map", T, "SortNode::Array { .. } => return Err(TermError::KeyHoldsAMap),",
     "SortNode::Array { .. } => {}"),
    ("a-key-holding-a-map-in-a-record",T,"                                waiting.push(*field);\n","                                let _ = field;\n"),
    ("a-datatype-keying-a-map-by-itself", T, "let held = self.constructors.get(&sort).ok_or(TermError::KeyHoldsAMap)?;",
     "let Some(held) = self.constructors.get(&sort) else { continue };"),
    ("a-sort-named-as-a-builtin", X, """    if is_builtin_sort(name) {
        return Err(Why::ReservedName);
    }
""", "    let _ = is_builtin_sort(name);\n"),
    ("a-binder-named-as-a-reserved-word",X,"            if self.in_question {\n                refuse_reserved(name)?;\n            }\n",""),
    ("a-name-past-a-number-is-a-name", X, "        || is_number_of_any_size(word)\n", ""),
    ("a-step-concludes-what-is-no-formula",J,"is no conclusion, as Lean's checker has it.\n        if self.terms.sort_of(concluded)? != BOOL {\n            return Err(Why::Term(TermError::IllSorted));\n        }\n        Ok(concluded)","is no conclusion, as Lean's checker has it.\n        Ok(concluded)"),
    # What a solver reads otherwise, or refuses.
    ("a-bar-is-a-letter",X,"                | b'?'\n                | b'/',\n","                | b'?'\n                | b'/'\n                | b'|',\n"),
    ("a-question-holds-any-word",X,"        refuse_words_a_solver_reads_otherwise(command, DepthLeft::of(top))?;\n","        let _ = (refuse_words_a_solver_reads_otherwise, command);\n"),
    ("a-numeral-may-lead-with-a-zero",X,"        return only_digits_from(bytes, from)\n            && (!matches!(bytes.get(from), Some(b'0')) || from.saturating_add(1) == bytes.len());\n","        return only_digits_from(bytes, from);\n"),
    ("a-question-holds-any-character", X, "    if !is_plain_text(text) {\n        return Err(Why::Unsupported);\n    }\n",
     "    let _ = is_plain_text;\n"),
    ("a-no-break-space-is-plain", X, "matches!(c, ' '..='~' | '\\n' | '\\t')", "matches!(c, ' '..='~' | '\\n' | '\\t' | '\\u{a0}')"),
    ("a-question-says-a-name-twice",X,"    if said.insert(name) {\n        Ok(())\n    } else {\n        Err(Why::Term(TermError::DeclaredTwice))\n    }\n","    said.insert(name);\n    Ok(())\n"),
    ("a-question-says-a-sort-twice",X,"            said_once(sorts_said, name)?;\n            let declared = terms.declare_sort(name);\n","            let declared = terms.declare_sort(name);\n"),
    ("a-question-says-a-datatype-twice",X,"        refuse_reserved_sort(name)?;\n        said_once(sorts_said, name)?;\n","        refuse_reserved_sort(name)?;\n"),
    ("let-is-a-name",X,"        || word == \"let\"\n",""),
    ("a-dot-is-a-letter",X,"        || starts_with(word, \".\")\n",""),
    ("a-solvers-sort-is-a-name",X,"        || word == \"RoundingMode\"\n",""),
    ("a-call-of-nothing",X,"if self.in_question && items.get(1).is_none() {","if false && items.get(1).is_none() {"),
    ("a-binder-hides-no-call",X,"        if self.in_question {\n            for bound in /*@ one: @*/ scope.iter()\n","        if false {\n            for bound in /*@ one: @*/ scope.iter()\n"),
    ("a-question-may-write-is",X,"[Sexp::Word(word), Sexp::Word(constructor), of] if *word == \"is\" && !self.in_question => {","[Sexp::Word(word), Sexp::Word(constructor), of] if *word == \"is\" => {"),
    # A constructor or selector named as a solver's own function, whose reading a solver doesn't share.
    ("a-constructor-may-be-a-solvers-function", X, "        refuse_datatype_name(constructor_name)?;\n",
     "        refuse_reserved(constructor_name)?;\n"),
    ("a-selector-may-be-a-solvers-function", X, "            refuse_datatype_name(selector)?;\n",
     "            refuse_reserved(selector)?;\n"),
    ("is-dash-is-a-name",X,"    starts_with(word, \"is-\")\n        || starts_with(word, \"bv\")\n","    starts_with(word, \"bv\")\n"),
    ("a-solvers-family-is-a-name",X,"        || starts_with(word, \"str.\")\n",""),
    ("abs-is-a-name",X,"        || word == \"abs\"\n",""),
]

GATE = "crates/temper-admission/src/bin/proof_gate.rs"
SOLVERS = "crates/temper-admission/src/solvers.rs"
BASIS = "crates/temper-check/src/checker/basis.rs"
# What only the gate holds, each from an audit of it: `check.sh` has no reason to see these.
GATE_PLANTS = [
    ("ethos-is-handed-no-proof", SOLVERS,
     'let text = format!("(include \\"{}\\")\\n{solver_proof}\\n", tools.calculus);',
     'let _ = solver_proof;\n    let text = format!("(include \\"{}\\")\\n", tools.calculus);'),
    ("logos-always-says-yes", SOLVERS,
     'let finished = run_with_input(&tools.logos, &[path], "")?;\n    Ok(first_word(&finished.output) == "correct" && finished.code == Some(0))',
     'let _ = run_with_input(&tools.logos, &[path], "")?;\n    Ok(true)'),
    ("basis-drops-the-bounds", BASIS, "            bounds,\n        }\n    }\n}\n\n/// A verdict as admission",
     "            bounds: {\n                let _ = bounds;\n                Vec::new()\n            },\n        }\n    }\n}\n\n/// A verdict as admission"),
    ("basis-names-a-fixed-solver", BASIS, "        Basis {\n            solver,\n",
     '        let _ = solver;\n        Basis {\n            solver: String::from("cvc5"),\n'),
    ("basis-keeps-one-kernel-fact", BASIS, "kernel_facts: kernel_facts.into_iter().map(",
     "kernel_facts: kernel_facts.into_iter().take(1).map("),
    ("coordination-suggests-helper-facts", BASIS,
     '"the rule reads across actors with nothing covering it: put the records in one entity group, or, for \\\n             a unique key or a grant budget, use a claim",',
     '"add helper facts or proof steps in the proof language; the checker checks everything",'),
    ("a-lemmas-facts-are-the-questions", M, "        self.lemma_facts.insert(key, read.facts);",
     "        self.judge.facts.extend(read.facts.iter().copied());\n        self.lemma_facts.insert(key, read.facts);"),
    ("the-translate-command-prints-no-proof", GATE, "say(translated.trim_end());",
     'let _ = translated;\n    say("");'),
    ("the-judge-command-accepts-whatever-it-reads", GATE,
     'Err(refusal) => say(&format!("refused {} {}", refusal.command, reason_word(refusal.why))),',
     'Err(_) => say("accepted"),'),
    ("token-for-any-checker", M, "(self.obligation == obligation && self.checker == this_checker()).then_some(self.token)",
     "(self.obligation == obligation).then_some(self.token)"),
]


def run_plant(worker_root, target, name, file, old, new):
    """What the plant comes to, in a copy of the tree no other plant is using."""
    path = worker_root / file
    text = path.read_text()
    if text.count(old) != 1:
        return name, "NOT-APPLIED", f"the text to edit occurs {text.count(old)} times"
    path.write_text(text.replace(old, new))
    try:
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        build = subprocess.run(["cargo", "build", "-q", "--locked", "-p", "temper-admission", "--bin", "proof-gate"],
                               cwd=worker_root, env=env, capture_output=True, text=True)
        if build.returncode != 0:
            return name, "NO-BUILD", build.stderr[-300:].replace("\n", " ")
        return (name, *SEES(worker_root, target))
    finally:
        path.write_text(text)


def what_the_gate_sees(worker_root, target):
    """The gate's program as `checks/43-small-checker` runs it, stopped at the first thing it says is wrong, and
    then that whole check, for what only the script reads: its floors and its own commands."""
    tools = os.environ["TEMPER_V2_SOLVERS"]
    with tempfile.TemporaryDirectory() as tmp:
        gate = subprocess.Popen(
            [f"{target}/debug/proof-gate", "run",
             "--questions", "proofs/checker/questions", "--agent", "proofs/checker/agent",
             "--refused", "proofs/checker/refused", "--manifest", "proofs/checker/manifest.txt",
             "--cases", "proofs/lean/checker", "--cvc5", f"{tools}/cvc5", "--z3", f"{tools}/z3",
             "--ethos", f"{tools}/ethos", "--logos", f"{tools}/logos", "--calculus", f"{tools}/cpc/Cpc.eo",
             "--scratch", tmp, "--every", "1", "--audit", "no"],
            cwd=worker_root, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        try:
            for line in gate.stdout:
                if line.startswith("FAIL "):
                    return "caught", "the gate: " + line.strip()[:200]
        finally:
            gate.kill()
            gate.wait()
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    check = subprocess.run(["checks/43-small-checker"], cwd=worker_root, env=env, capture_output=True, text=True)
    last = (check.stderr or check.stdout).strip().splitlines()[-1:] or [""]
    if check.returncode == 0:
        return "UNSEEN", ""
    if check.returncode == 1:
        return "caught", "the check: " + last[0][:200]
    return "NO-RESULT", f"the check exits {check.returncode}: {last[0][:200]}"


def what_check_sh_sees(worker_root, target):
    here = worker_root / "proofs/lean/checker"
    with tempfile.TemporaryDirectory() as tmp:
        stale = []
        rows = subprocess.run(["python3", "-I", "translate/rows_from_table.py",
                               "../../../crates/temper-check/src/checker/table.rs", f"{tmp}/rows"],
                              cwd=here, capture_output=True, text=True)
        if rows.returncode == 0:
            stale += [g for g in GENERATED_ROWS if not filecmp.cmp(f"{tmp}/rows/{g}", here / g, shallow=False)]
        both = subprocess.run(["python3", "-I", "translate/both.py", f"{target}/debug/proof-gate", f"{tmp}/both"],
                              cwd=here, capture_output=True, text=True)
        if both.returncode != 0:
            return "caught", "both.py: " + (both.stderr or both.stdout)[-160:].replace("\n", " ")
        for written in Path(f"{tmp}/both/Replay").iterdir():
            if not filecmp.cmp(written, here / "Replay" / written.name, shallow=False):
                stale.append(f"Replay/{written.name}")
        if not filecmp.cmp(f"{tmp}/both/both.out", here / "both.out", shallow=False):
            stale.append("both.out")
    return ("caught", "stale: " + ", ".join(stale)) if stale else ("UNSEEN", "")


SEES = what_check_sh_sees


def main():
    global SEES
    args = sys.argv[1:]
    out = "plants_rust.out"
    if args[:1] == ["--gate"]:
        SEES = what_the_gate_sees
        out = "plants_gate.out"
        args = args[1:]
    workers = 1
    if args[:1] == ["--workers"]:
        workers = int(args[1])
        args = args[2:]
    plants = PLANTS + GATE_PLANTS if SEES is what_the_gate_sees else PLANTS
    chosen = [p for p in plants if not args or p[0] in args]
    if len({p[0] for p in plants}) != len(plants):
        raise SystemExit("two plants of one name")
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        trees = queue.Queue()
        for i in range(workers):
            tree = scratch / f"tree{i}"
            tree.mkdir()
            archive = subprocess.run(["git", "-C", str(ROOT), "archive", "HEAD"], capture_output=True, check=True)
            subprocess.run(["tar", "-x", "-C", str(tree)], input=archive.stdout, check=True)
            trees.put((tree, scratch / f"target{i}"))

        def one(plant):
            tree, target = trees.get()
            try:
                return run_plant(tree, target, *plant)
            finally:
                trees.put((tree, target))

        # On the tree as it stands the comparison must see nothing, or a catch would mean nothing.
        tree, target = trees.get()
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        subprocess.run(["cargo", "build", "-q", "--locked", "-p", "temper-admission", "--bin", "proof-gate"],
                       cwd=tree, env=env, check=True)
        clean = SEES(tree, target)
        trees.put((tree, target))
        if clean[0] != "UNSEEN":
            raise SystemExit(f"on the clean tree: {clean}")

        lines, missed = [], 0
        with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
            for name, result, why in pool.map(one, chosen):
                lines.append(f"{result:11} {name}: {why}")
                print(lines[-1], flush=True)
                missed += result != "caught"
    summary = f"{len(chosen) - missed} of {len(chosen)} Rust plants caught"
    print(summary)
    if not args:
        (HERE / out).write_text("\n".join(lines) + f"\n{summary}\n")
    sys.exit(1 if missed else 0)


if __name__ == "__main__":
    main()
