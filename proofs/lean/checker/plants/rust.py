#!/usr/bin/env python3
"""Plants bugs in the Rust checker. Each must be seen by what `check.sh` runs before it reaches Lean: the
stale check of the generated rows, and `translate/both.py`, which stops on a verdict that moved.

So this holds the cases to account, as `run.py` holds the Lean proofs. A plant is one text edit of the Rust.
It is caught only if the edit applies once, the gate's program still builds, and what `check.sh` compares
then differs or stops. The first 102 are the independent check's of these proofs, and the rest the agent's
that wrote the fixes, so those want another reader, as AGENTS.md asks. The gate's own plant for S-VERIFY-03
is under `plants/`.

usage: plants/rust.py [--workers n] [plant name ...]      (writes plants_rust.out when run on all of them)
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
T = "crates/temper-step/src/terms.rs"
X = "crates/temper-check/src/checker/text.rs"
S = "crates/temper-check/src/checker/schema.rs"
TB = "crates/temper-check/src/checker/table.rs"
GENERATED_ROWS = ("Checker/Rules/Rows.lean", "Checker/RuleTable.lean", "Axioms.lean")

PLANTS = [
    ("trans-no-middle",A,"        if left != end {\n            return Err(Why::SideConditionFails);\n        }\n        end = right;","        let _ = left;\n        end = right;"),
    ("cong-no-left-check",A,"        if left != *child {\n            return Err(Why::SideConditionFails);\n        }\n        replaced.push(right);","        let _ = left;\n        replaced.push(right);"),
    ("cong-ignores-open-scopes",A,"                    if terms.is_free_in(*var, *assumption)? {\n                        return Err(Why::SideConditionFails);\n                    }","                    let _ = (var, assumption);"),
    ("distinct-elim-no-compare",A,"    if and_of(terms, pairs)? != right {\n        return Err(Why::SideConditionFails);\n    }\n    Ok(*equality)\n}\n\nfn distinct_values","    let _ = and_of(terms, pairs)?;\n    let _ = right;\n    Ok(*equality)\n}\n\nfn distinct_values"),
    ("distinct-values-no-check",A,"    if !are_distinct_values(terms, *left, *right, DepthLeft::of(RECURSION))? {\n        return Err(Why::SideConditionFails);\n    }\n    let equal","    let equal"),
    ("aci-any",A,"            return if same {","            return if same || true {"),
    ("instantiate-no-sort",A,"        if terms.sort_of(*var)? != terms.sort_of(*value)? {\n            return Err(Why::ArgumentsDoNotFit);\n        }\n        map.insert(*var, *value);","        map.insert(*var, *value);"),
    ("instantiate-no-length",A,"    if vars.len() != values.len() {\n        return Err(Why::ArgumentsDoNotFit);\n    }\n    let mut map","    let mut map"),
    ("rename-no-capture-check",A,"                if map.values().any(|target| *target == var) {\n                    return Err(Why::SideConditionFails);\n                }\n","" ),
    ("alpha-no-free-check",A,"        if terms.is_free_in(*old, *term)? || terms.is_free_in(*new, *term)? {\n            return Err(Why::SideConditionFails);\n        }\n",""),
    ("alpha-no-sort-check",A,"if !both_vars || terms.sort_of(*old)? != terms.sort_of(*new)? || !targets.insert(*new) {","if !both_vars || !targets.insert(*new) {"),
    ("exists-elim-no-compare",A,"    if terms.not(forall)? != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (forall, right);\n"),
    ("var-elim-occurs",A,"if variable != *var || terms.is_free_in(*var, value)? {","if variable != *var {"),
    ("var-elim-other-var",A,"if variable != *var || terms.is_free_in(*var, value)? {","if terms.is_free_in(*var, value)? {"),
    ("var-elim-no-compare",A,"    if terms.substitute(remaining, &map, DepthLeft::of(RECURSION))? != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (remaining, map, right);\n"),
    ("miniscope-no-compare",A,"    if terms.op(Op::And, parts)? != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (parts, right);\n"),
    ("unused-no-compare",A,"    if expected != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (expected, right);\n"),
    ("dt-inst-no-compare",A,"    if terms.equals(of, built)? != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (of, built, right);\n"),
    ("dt-sel-no-compare",A,"    if fields.get(at) != Some(&right) {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (fields, at, right);\n"),
    ("dt-test-no-compare",A,"    if terms.truth(head == *constructor) != right {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (head, right);\n"),
    ("dt-cons-any-head",A,"    if left_head != right_head {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (left_head, right_head);\n"),
    ("dt-cons-no-compare",A,"    if and_of(terms, pairs)? != right {\n        return Err(Why::SideConditionFails);\n    }\n    Ok(*equality)\n}\n\nfn dt_cons_eq_clash","    let _ = (pairs, right);\n    Ok(*equality)\n}\n\nfn dt_cons_eq_clash"),
    ("clash-right-any",A,"if right != FALSE || !are_distinct_values(","if !are_distinct_values("),
    ("clash-no-distinct",A,"if right != FALSE || !are_distinct_values(terms, compared_left, compared_right, DepthLeft::of(RECURSION))? {","if right != FALSE || (false && !are_distinct_values(terms, compared_left, compared_right, DepthLeft::of(RECURSION))?) {"),
    ("reorder-no-check",A,"        if !held.contains(&literal) {\n            return Err(Why::SideConditionFails);\n        }\n","        let _ = (&held, literal);\n"),
    ("chain-no-subset",A,"    if !only_itself && !result.is_subset(&held) {\n        return Err(Why::SideConditionFails);\n    }\n","    let _ = (only_itself, held);\n"),
    ("chain-no-length",A,"    if rest.len() != polarities.len() || rest.len() != pivots.len() {\n        return Err(Why::ArgumentsDoNotFit);\n    }\n",""),
    ("res-pivot-swapped",A,"    Ok(if polarity(polarity_term)? {\n        (pivot, negated)\n    } else {\n        (negated, pivot)\n    })","    Ok(if polarity(polarity_term)? {\n        (negated, pivot)\n    } else {\n        (pivot, negated)\n    })"),
    ("not-or-elim-no-not",A,"    let item = nth_item(terms, disjunction, Op::Or, *index)?;\n    Ok(terms.not(item)?)","    let item = nth_item(terms, disjunction, Op::Or, *index)?;\n    Ok(item)"),
    ("skolemize-no-not",A,"    let negated = terms.not(body)?;\n    Ok(terms.substitute(negated, &map, DepthLeft::of(RECURSION))?)","    Ok(terms.substitute(body, &map, DepthLeft::of(RECURSION))?)"),
    ("dt-split-loses-one",A,"    clause_of(terms, testers)\n","    testers.pop();\n    clause_of(terms, testers)\n"),
    ("process-scope-any",A,"    if *concluded == FALSE {\n        return Ok(terms.not(antecedent)?);\n    }\n","    if *concluded == FALSE || true {\n        return Ok(terms.not(antecedent)?);\n    }\n"),
    ("lemma-not-negated",A,"    let all = and_of(terms, facts.clone())?;\n    Ok(terms.not(all)?)","    let all = and_of(terms, facts.clone())?;\n    Ok(all)"),
    ("eval-lt-as-le",AR,"(Op::Lt, _, [left, right]) => Value::Bool(number(*left)? < number(*right)?)","(Op::Lt, _, [left, right]) => Value::Bool(number(*left)? <= number(*right)?)"),
    ("eval-ge-as-gt",AR,"(Op::Ge, _, [left, right]) => Value::Bool(number(*left)? >= number(*right)?)","(Op::Ge, _, [left, right]) => Value::Bool(number(*left)? > number(*right)?)"),
    ("eval-xor-or",AR,"(Op::Xor, _, [left, right]) => Value::Bool(truth(*left)? != truth(*right)?)","(Op::Xor, _, [left, right]) => Value::Bool(truth(*left)? || truth(*right)?)"),
    ("poly-norm-any",AR,"    if left != right {\n        return Err(Why::SideConditionFails);\n    }\n    Ok(*equality)\n}\n\n/// A non-zero","    let _ = (left, right);\n    Ok(*equality)\n}\n\n/// A non-zero"),
    ("poly-neg-keeps-sign",AR,"let negative = coefficient.checked_neg().ok_or(Why::NumberTooLarge)?;\n                        add_monomial(&mut polynomial, atoms.clone(), negative)?;\n                    }\n                }\n                (Op::Sub,","let negative = coefficient.checked_add(0).ok_or(Why::NumberTooLarge)?;\n                        add_monomial(&mut polynomial, atoms.clone(), negative)?;\n                    }\n                }\n                (Op::Sub,"),
    ("poly-rel-zero-scale",AR,"    if *scale == 0 {\n        return Err(Why::SideConditionFails);\n    }\n",""),
    ("poly-rel-no-sign",AR,"if op != same || (needs_one_sign && left_scale.signum() != right_scale.signum()) {","if op != same {"),
    ("poly-rel-no-args",AR,"    if left_args.as_slice() != [x1, x2] || right_args.as_slice() != [y1, y2] {\n        return Err(Why::SideConditionFails);\n    }\n",""),
    ("mult-neg-no-turn",AR,"(Op::Lt, false) => Op::Gt,","(Op::Lt, false) => Op::Lt,"),
    ("tight-wrong-way",AR,"        bound.checked_sub(1)\n","        bound.checked_add(1)\n"),
    ("sum-always-strict",AR,"let relation = if strict { Op::Lt } else { Op::Le };","let relation = if strict || true { Op::Lt } else { Op::Le };"),
    ("distinct-any-call",AR,"            if !is_constructor(*left_symbol) || !is_constructor(*right_symbol) {\n                return Ok(false);\n            }\n",""),
    ("assume-any",M,"                if !self.facts.contains(&fact) {\n                    return Err(Why::AssumptionNotInQuestion);\n                }\n",""),
    ("scope-names-stay",M,"        for gone in &scope.names {\n            self.visible.remove(gone);\n        }\n","        let _ = &scope.names;\n"),
    ("discharge-no-implication",M,"        let implication = self.terms.op(\n            temper_step::terms::Op::Implies,\n            alloc::vec![scope.assumption, concluded],\n        )?;\n        self.conclude(name, implication)","        let _ = scope.assumption;\n        self.conclude(name, concluded)"),
    ("no-end-check",M,"ends_on_false: run.last_at_top == Some(FALSE),","ends_on_false: true,"),
    ("no-scope-check",M,"no_scope_open: run.scopes.is_empty(),","no_scope_open: true,"),
    ("no-hash-check",M,"Some([Sexp::Word(\"proves\"), Sexp::Word(hash)]) => *hash == read.obligation.hex(),","Some([Sexp::Word(\"proves\"), Sexp::Word(_)]) => true,"),
    ("stated-ignored",M,"                if self.term(stated)? != concluded {\n                    return Err(Why::ConclusionDiffers);\n                }\n","                let _ = self.term(stated)?;\n"),
    ("subst-may-capture",T,"                                return Err(TermError::WouldCapture);","                                let _ = TermError::WouldCapture;"),
    ("subst-under-binder",T,"                for var in &vars {\n                    inner.remove(var);\n                }\n",""),
    ("witness-of-open",T,"        if !self.free_vars(of)?.is_empty() {\n            return Err(TermError::WitnessOfOpenFormula);\n        }\n",""),
    ("binder-repeat",T,"if !matches!(self.node(*var)?, Node::Var { .. }) || !distinct.insert(*var) {","if !matches!(self.node(*var)?, Node::Var { .. }) || (!distinct.insert(*var) && false) {"),
    ("binder-empty",T,"if vars.is_empty() || self.sort_of(body)? != BOOL {","if self.sort_of(body)? != BOOL {"),
    ("witness-keeps-frees-wrong",T,"            .filter(|free| !distinct.contains(free))\n",""),
    ("ite-branches-any",T,"let ok = self.sort_of(*condition)? == BOOL && self.sort_of(*otherwise)? == sort;","let ok = self.sort_of(*condition)? == BOOL;"),
    ("eq-any-sorts",T,"(Op::Eq, [left, right]) => fits(self.sort_of(*left)? == self.sort_of(*right)?, BOOL),","(Op::Eq, [_, _]) => Ok(BOOL),"),
    ("select-any-index",T,"fits(self.sort_of(*index)? == *index_sort, *element)","{ let _ = index_sort; let _ = index; Ok(*element) }"),
    ("question-may-say-var",X,"[Sexp::Word(\"var\"), Sexp::Word(name), sort] if !self.in_question => {","[Sexp::Word(\"var\"), Sexp::Word(name), sort] => {"),
    ("question-may-purify",X,"[Sexp::Word(\"purify\"), of] if !self.in_question => {","[Sexp::Word(\"purify\"), of] => {"),
    ("question-may-witness",X,"[Sexp::Word(\"witness\"), of, Sexp::Word(index)] if !self.in_question => {","[Sexp::Word(\"witness\"), of, Sexp::Word(index)] => {"),
    ("reserved-free",X,"    if is_reserved(name) {\n        return Err(Why::ReservedName);\n    }\n","    let _ = (name, is_reserved(name));\n"),
    ("row-var-rebinds",S,"                    Some(bound) if *bound != term => Err(Why::DoesNotMatch),\n",""),
    ("row-literal-matches-all",S,"            if literal == term {\n                Ok(())\n            } else {\n                Err(Why::DoesNotMatch)\n            }","            let _ = (literal, term);\n            Ok(())"),
    ("row-kind-any",S,"                if !fits {\n                    return Err(Why::DoesNotMatch);\n                }\n","                let _ = fits;\n"),
    ("row-bool-wrong",TB,'rewrite("bool-xor-false", "(x Bool)", "x", "(= (xor x false) x)"),','rewrite("bool-xor-false", "(x Bool)", "x", "(= (xor x false) (not x))"),'),
    ("list-row-de-morgan-wrong",TB,'"(= (not (or x y zs)) (and (not x) (not (singleton_elim (or y zs)))))"','"(= (not (or x y zs)) (and x (not (singleton_elim (or y zs)))))"'),
    ("list-row-distrib-wrong",TB,'"(= (=> (or y w ys) z) (and (=> y z) (=> (singleton_elim (or w ys)) z)))"','"(= (=> (or y w ys) z) (and (=> y z) (=> z (singleton_elim (or w ys)))))"'),
    ("list-spread-keeps-identity",S,"    if list == identity {\n        return Ok(());\n    }\n",""),
    ("eval-gt-as-ge",AR,"(Op::Gt, _, [left, right]) => Value::Bool(number(*left)? > number(*right)?)","(Op::Gt, _, [left, right]) => Value::Bool(number(*left)? >= number(*right)?)"),
    ("eval-le-as-lt",AR,"(Op::Le, _, [left, right]) => Value::Bool(number(*left)? <= number(*right)?)","(Op::Le, _, [left, right]) => Value::Bool(number(*left)? < number(*right)?)"),
    ("eval-implies-or",AR,"Value::Bool(!truth(*left)? || truth(*right)?)","Value::Bool(truth(*left)? || truth(*right)?)"),
    ("eval-or-as-and",AR,"any |= truth(*value)?;","any &= truth(*value)?;"),
    ("eval-and-as-or",AR,"all &= truth(*value)?;","all |= truth(*value)?;"),
    ("eval-not-id",AR,"(Op::Not, _, [value]) => Value::Bool(!truth(*value)?),","(Op::Not, _, [value]) => Value::Bool(truth(*value)?),"),
    ("eval-ite-swap",AR,"            let chosen = if truth(evaluate_term(terms, *condition, below.child())?)? {\n                then\n            } else {\n                otherwise\n            };","            let chosen = if truth(evaluate_term(terms, *condition, below.child())?)? {\n                otherwise\n            } else {\n                then\n            };"),
    ("eval-eq-neq",AR,"(Op::Eq, _, [left, right]) => Value::Bool(left == right),","(Op::Eq, _, [left, right]) => Value::Bool(left != right),"),
    ("eval-sub-rev",AR,"Value::Int(number(*left)?.checked_sub(number(*right)?).ok_or(overflow)?)","Value::Int(number(*right)?.checked_sub(number(*left)?).ok_or(overflow)?)"),
    ("eval-neg-id",AR,"(Op::Neg, _, [value]) => Value::Int(number(*value)?.checked_neg().ok_or(overflow)?),","(Op::Neg, _, [value]) => Value::Int(number(*value)?),"),
    ("poly-sub-keeps-sign",AR,"                    for (atoms, coefficient) in right {\n                        let negative = coefficient.checked_neg().ok_or(Why::NumberTooLarge)?;","                    for (atoms, coefficient) in right {\n                        let negative = coefficient.checked_add(0).ok_or(Why::NumberTooLarge)?;"),
    ("poly-mul-drops-sort",AR,"            atoms.sort_unstable();\n",""),
    ("factoring-drops-all-repeats",A,".filter(|literal| seen.insert(*literal))\n        .collect();",".filter(|literal| seen.insert(*literal))\n        .skip(1)\n        .collect();"),
    ("and-elim-off-by-one",A,"        .get(index_of(terms, index)?)\n","        .get(index_of(terms, index)?.saturating_add(1))\n"),
    ("not-and-as-and",A,"    let items = each_negated(terms, conjunction)?;\n    Ok(terms.op(Op::Or, items)?)","    let items = each_negated(terms, conjunction)?;\n    Ok(terms.op(Op::And, items)?)"),
    ("cnf-and-neg-no-conj",A,"    let mut items = alloc::vec![*conjunction];\n","    let mut items = alloc::vec![];\n"),
    ("cnf-or-pos-no-not",A,"let mut clause = alloc::vec![terms.not(*disjunction)?];","let mut clause = alloc::vec![*disjunction];"),
    ("cnf-or-neg-no-not",A,"    let negated = terms.not(item)?;\n    Ok(terms.op(Op::Or, alloc::vec![*disjunction, negated])?)","    let _ = terms.not(item)?;\n    Ok(terms.op(Op::Or, alloc::vec![*disjunction, item])?)"),
    ("without-removes-all",A,"    if let Some(at) = items.iter().position(|item| *item == literal) {\n        items.remove(at);\n    }\n    Ok(items)","    items.clear();\n    let _ = literal;\n    Ok(items)"),
    ("aci-flatten-drops",A,"        found.extend(flattened(terms, *item, op, identity, below.child())?);\n    }","        found.extend(flattened(terms, *item, op, identity, below.child())?);\n        break;\n    }"),
    ("symm-loses-not",A,"    let turned = terms.equals(right, left)?;\n    Ok(terms.not(turned)?)","    let turned = terms.equals(right, left)?;\n    Ok(turned)"),
    ("skolem-intro-other",A,"    let of = *of;\n    Ok(terms.equals(*purified, of)?)","    let of = *of;\n    let _ = of;\n    Ok(terms.equals(*purified, *purified)?)"),
    ("mult-pos-condition-negative",AR,"let sign = if positive { Op::Gt } else { Op::Lt };","let sign = if positive { Op::Ge } else { Op::Lt };"),
    ("sum-ub-eq-any",AR,"} else if !matches!(op, Op::Le | Op::Eq) {","} else if !matches!(op, Op::Le | Op::Eq | Op::Ge) {"),
    ("question-facts-any-sort",X,"                if reader.terms.sort_of(fact)? != temper_step::terms::BOOL {\n                    return Err(Why::Term(temper_step::terms::TermError::IllSorted));\n                }\n",""),
    ("suppose-any-sort",M,"                if self.terms.sort_of(supposed)? != BOOL {\n                    return Err(Why::Term(TermError::IllSorted));\n                }\n",""),
    ("lemma-any-checker",M,"        if read.obligation != lemma.accepted.obligation || lemma.accepted.checker != this_checker() {","        if read.obligation != lemma.accepted.obligation {"),
    ("datatype-redeclare-any",T,"        if let Some(existing) = self.constructors.get(&datatype)\n            && *existing != names\n        {\n            return Err(TermError::DeclaredTwice);\n        }\n",""),
    ("declare-any-twice",T,"            return if *existing == symbol {\n                Ok(())\n            } else {\n                Err(TermError::DeclaredTwice)\n            };","            return Ok(());"),
    ("tester-any-sort",T,"Some(Symbol::Constructor { datatype, .. }) if *datatype == self.sort_of(of)? => {}","Some(Symbol::Constructor { .. }) => {}"),
    # ---- A signature Lean can't say, or that has no model ----
    ("a-selector-said-twice", T, """                if !names.insert(field.selector.as_str()) {
                    return Err(TermError::BadDatatype);
                }
""", ""),
    ("a-constructor-said-twice", T, """            if !names.insert(constructor.name.as_str()) {
                return Err(TermError::BadDatatype);
            }
""", ""),
    ("a-datatype-with-no-finite-value", T, """        if has_a_value {
            Ok(())
        } else {
            Err(TermError::BadDatatype)
        }
""", """        let _ = has_a_value;
        Ok(())
"""),
    ("a-map-has-a-value-with-no-element", T, "SortNode::Array { element, .. } => sort = *element,",
     "SortNode::Array { .. } => return Ok(true),"),
    ("a-map-keyed-by-a-map", T, "SortNode::Array { .. } => return Err(TermError::KeyHoldsAMap),",
     "SortNode::Array { .. } => {}"),
    ("a-key-holding-a-map-in-a-record", T, """                        if let Some(Symbol::Constructor { fields, .. }) = self.symbols.get(name) {
                            waiting.extend(fields.iter().copied());
                        }
""", "                        let _ = name;\n"),
    ("a-datatype-keying-a-map-by-itself", T, "let held = self.constructors.get(&sort).ok_or(TermError::KeyHoldsAMap)?;",
     "let Some(held) = self.constructors.get(&sort) else { continue };"),
    ("a-sort-named-as-a-builtin", X, """    if is_builtin_sort(name) {
        return Err(Why::ReservedName);
    }
""", "    let _ = is_builtin_sort(name);\n"),
    ("a-binder-named-as-a-reserved-word", X, """                            if self.in_question {
                                refuse_reserved(name)?;
                            }
""", ""),
    ("a-name-past-a-number-is-a-name", X, "        || is_number_of_any_size(word)\n", ""),
    ("a-step-concludes-what-is-no-formula", M, """        if self.terms.sort_of(concluded)? != BOOL {
            return Err(Why::Term(TermError::IllSorted));
        }
        self.steps.push""", "        self.steps.push"),
    # What a solver reads otherwise, or refuses.
    ("a-bar-is-a-letter", X, '"~!@$%^&*_-+=<>.?/".contains(c)', '"~!@$%^&*_-+=<>.?/|".contains(c)'),
    ("a-question-holds-any-word", X, "    refuse_words_a_solver_reads_otherwise(&commands)?;\n",
     "    let _ = refuse_words_a_solver_reads_otherwise;\n"),
    ("a-numeral-may-lead-with-a-zero", X, ' && (unsigned == "0" || !unsigned.starts_with(\'0\'))', ""),
    ("a-question-holds-any-character", X, "    if !is_plain_text(text) {\n        return Err(Why::Unsupported);\n    }\n",
     "    let _ = is_plain_text;\n"),
    ("a-no-break-space-is-plain", X, "matches!(c, ' '..='~' | '\\n' | '\\t')", "matches!(c, ' '..='~' | '\\n' | '\\t' | '\\u{a0}')"),
    ("a-question-says-a-name-twice", X, """    if said.insert(name) {
        Ok(())
    } else {
        Err(Why::Term(temper_step::terms::TermError::DeclaredTwice))
    }
""", "    said.insert(name);\n    Ok(())\n"),
    ("a-question-says-a-sort-twice", X, "                said_once(&mut sorts_said, name)?;\n                terms.declare_sort(name)?;\n",
     "                terms.declare_sort(name)?;\n"),
    ("a-question-says-a-datatype-twice", X, "                said_once(&mut sorts_said, name)?;\n                declare_datatype(",
     "                declare_datatype("),
    ("let-is-a-name", X, '                | "let"\n', ""),
    ("a-dot-is-a-letter", X, "        || word.starts_with('.')\n", ""),
    ("a-solvers-sort-is-a-name", X, '            | "RoundingMode"\n', ""),
    ("a-call-of-nothing", X, "if self.in_question && arguments.is_empty() {", "if false && arguments.is_empty() {"),
    ("a-binder-hides-no-call", X, "if self.in_question && scope.iter().any(|(name, _)| *name == head) {",
     "if false && scope.iter().any(|(name, _)| *name == head) {"),
    ("a-question-may-write-is", X, '[Sexp::Word("is"), Sexp::Word(constructor), of] if !self.in_question => {',
     '[Sexp::Word("is"), Sexp::Word(constructor), of] => {'),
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
        return (name, *what_check_sh_sees(worker_root, target))
    finally:
        path.write_text(text)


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


def main():
    args = sys.argv[1:]
    workers = 1
    if args[:1] == ["--workers"]:
        workers = int(args[1])
        args = args[2:]
    chosen = [p for p in PLANTS if not args or p[0] in args]
    if len({p[0] for p in PLANTS}) != len(PLANTS):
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
        clean = what_check_sh_sees(tree, target)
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
        (HERE / "plants_rust.out").write_text("\n".join(lines) + f"\n{summary}\n")
    sys.exit(1 if missed else 0)


if __name__ == "__main__":
    main()
