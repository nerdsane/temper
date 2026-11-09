#!/usr/bin/env python3
"""Plants bugs in the rule table and the checker. Each must break the proof it names.

A plant is an edit to the Lean source: a rule made wrong, or a condition or case dropped. Most are real
bugs: there is a formula the planted version would prove and should not. It is caught only if the
definition still compiles and the named theorem no longer does, so a typo in a plant counts as a failure
of the plant and not as a catch. A rule's check of a sort the conclusion's own sort check already implies
gets no plant for dropping it, since that breaks a proof without making a bug. A plant naming
`Replay.Steps` changes what a rule accepts without making it false: no soundness proof can catch that, and
it must break the agreement with the Rust checker there.

usage: LEAN_BIN=<dir> plants/run.py [plant name]     (writes plants.out when run on all of them)
"""
import concurrent.futures
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
RULES = "Checker/Rules/"
ROWS = RULES + "Rows.lean"


def plant(name, file, must_break, *edits):
    return {"name": name, "file": file, "must_break": must_break, "edits": edits}


PLANTS = [
    # ---- Wrong versions of a rule ----
    plant("symm-loses-the-not", RULES + "Equality.lean", "symm_is_sound",
          ("| _, [.not (.eq a b)], _ => some (.not (.eq b a))",
           "| _, [.not (.eq a b)], _ => some (.eq b a)")),
    plant("modus-ponens-backwards", ROWS, "modusPonens_valid",
          ("""  name := "modus_ponens"
  vars := [("F", .bool), ("G", .bool)]
  premises := [(rowVar "F"), (.implies (rowVar "F") (rowVar "G"))]""",
           """  name := "modus_ponens"
  vars := [("F", .bool), ("G", .bool)]
  premises := [(rowVar "F"), (.implies (rowVar "G") (rowVar "F"))]""")),
    plant("not-and-gives-all-negated", RULES + "Boolean.lean", "notAnd_is_sound",
          ("| _, [.not (.and fs)], _ => some (.or (fs.map .not))",
           "| _, [.not (.and fs)], _ => some (.and (fs.map .not))")),
    plant("implies-elim-forgets-the-not", ROWS, "impliesElim_valid",
          ("""  name := "implies_elim"
  vars := [("F", .bool), ("G", .bool)]
  premises := [(.implies (rowVar "F") (rowVar "G"))]
  args := []
  conclusion := (.or [(.not (rowVar "F")), (rowVar "G")])""",
           """  name := "implies_elim"
  vars := [("F", .bool), ("G", .bool)]
  premises := [(.implies (rowVar "F") (rowVar "G"))]
  args := []
  conclusion := (.or [(rowVar "F"), (rowVar "G")])""")),
    plant("ite-elim-takes-the-wrong-branch", ROWS, "iteElim1_valid",
          ("""  name := "ite_elim1"
  vars := [("C", .bool), ("F", .bool), ("G", .bool)]
  premises := [(.ite (rowVar "C") (rowVar "F") (rowVar "G"))]
  args := []
  conclusion := (.or [(.not (rowVar "C")), (rowVar "F")])""",
           """  name := "ite_elim1"
  vars := [("C", .bool), ("F", .bool), ("G", .bool)]
  premises := [(.ite (rowVar "C") (rowVar "F") (rowVar "G"))]
  args := []
  conclusion := (.or [(.not (rowVar "C")), (rowVar "G")])""")),
    plant("resolution-drops-the-second-clause", RULES + "Clauses.lean", "resolution_is_sound",
          ("""some (clauseOf (withoutLiteral (pivotSides pol l).1 c₁ ++
          withoutLiteral (pivotSides pol l).2 c₂))""",
           "some (clauseOf (withoutLiteral (pivotSides pol l).1 c₁))")),
    plant("chain-may-conclude-anything", RULES + "Clauses.lean", "chainMResolution_is_sound",
          ("if (left.all (· = concluded) ∧ left ≠ []) ∨ left.all ((literalsOf concluded).contains ·)\n"
           "          then some concluded else none",
           "if left = left then some concluded else none")),
    plant("factoring-drops-a-literal", RULES + "Clauses.lean", "factoring_is_sound",
          ("| _, [c], _ => some (clauseOf (literalsOf c).eraseDups)",
           "| _, [c], _ => some (clauseOf (literalsOf c).eraseDups.tail)")),
    plant("sum-of-bounds-claims-strict", RULES + "Arithmetic.lean", "sumOfBounds_value",
          ("| .le a b, some (s, as, bs) => some (s, a :: as, b :: bs)",
           "| .le a b, some (_, as, bs) => some (true, a :: as, b :: bs)")),
    plant("negative-scale-keeps-the-relation", RULES + "Arithmetic.lean", "holds_scaled_neg",
          ("some (if pos then .lt (.mul [k, a]) (.mul [k, b]) else .gt (.mul [k, a]) (.mul [k, b]))",
           "some (.lt (.mul [k, a]) (.mul [k, b]))")),
    plant("tight-bound-off-by-one", RULES + "Arithmetic.lean", "intTightUb_is_sound",
          ("| _, [.lt s (.int t)], _ => some (.le s (.int (t - 1)))",
           "| _, [.lt s (.int t)], _ => some (.le s (.int (t - 2)))")),
    plant("normal-form-adds-a-subtraction", RULES + "Arithmetic.lean", "differenceForm_value",
          ("| a :: rest => (onlyForm rest).map fun g => (normalForm a).add (g.scale (-1))",
           "| a :: rest => (onlyForm rest).map fun g => (normalForm a).add g")),
    plant("normal-form-adds-a-product", RULES + "Arithmetic.lean", "productForm_value",
          ("| t :: ts => (normalForm t).mul (productForm ts)",
           "| t :: ts => (normalForm t).add (productForm ts)")),
    plant("monomials-of-one-length-are-one", RULES + "Arithmetic.lean", "polynomialValue_addMonomial",
          ("if a.isPerm b then (b, j + k) :: rest", "if a.length == b.length then (b, j + k) :: rest")),
    plant("a-product-loses-a-monomial", RULES + "Arithmetic.lean", "polynomialValue_addProduct",
          ("q.foldl (fun acc t => addMonomial acc (a ++ t.1) (k * t.2)) acc",
           "q.foldl (fun acc t => addMonomial acc t.1 (k * t.2)) acc")),
    plant("scaled-difference-reads-any-last-factor", RULES + "Arithmetic.lean", "scaledDifference_value",
          ("| .app .mul [.int c, .app .sub [x, y], .int 1] =>", "| .app .mul [.int c, .app .sub [x, y], .int _] =>")),
    plant("evaluate-less-than-as-at-most", RULES + "Evaluate.lean", "literalsApplied_value",
          ("| .lt, [.int a, .int b] => some (.bool (decide (a < b)))",
           "| .lt, [.int a, .int b] => some (.bool (decide (a ≤ b)))")),
    plant("evaluate-xor-as-or", RULES + "Evaluate.lean", "literalsApplied_value",
          ("| .xor, [.bool a, .bool b] => some (.bool (a != b))",
           "| .xor, [.bool a, .bool b] => some (.bool (a || b))")),
    plant("evaluate-takes-the-other-branch", RULES + "Evaluate.lean", "workedOutBranch_value",
          ("| [] => if pick then workedOut a else workedOut b",
           "| [] => if pick then workedOut b else workedOut a")),
    plant("de-morgan-keeps-and", RULES + "Lists.lean", "boolAndDeMorgan_is_sound",
          (".eq (.not (.and (x :: y :: zs))) (.or [.not x, .not (andOfList (y :: zs))])",
           ".eq (.not (.and (x :: y :: zs))) (.and [.not x, .not (andOfList (y :: zs))])")),
    plant("elim-lt-flips-the-sides", ROWS, "arithElimLt_valid",
          ("conclusion := (.eq (.lt (rowVar \"t\") (rowVar \"s\")) (.not (.ge (rowVar \"t\") (rowVar \"s\"))))",
           "conclusion := (.eq (.lt (rowVar \"t\") (rowVar \"s\")) (.not (.ge (rowVar \"s\") (rowVar \"t\"))))")),
    plant("map-read-swaps-its-branches", ROWS, "arrayReadOverWriteSplit_valid",
          ("(.ite (.eq (rowVar \"i\") (rowVar \"j\")) (rowVar \"e\") (.app .select [(rowVar \"a\"), (rowVar \"i\")]))",
           "(.ite (.eq (rowVar \"i\") (rowVar \"j\")) (.app .select [(rowVar \"a\"), (rowVar \"i\")]) (rowVar \"e\"))")),
    plant("skolem-witnesses-another-formula", RULES + "Quantifiers.lean", "skolemize_is_sound",
          ("Term.subst (vs.zip (witnessesOf (.forall_ vs g) vs)) (.not g)",
           "Term.subst (vs.zip (witnessesOf (.forall_ vs (.not g)) vs)) (.not g)")),
    plant("exists-is-forall", RULES + "Quantifiers.lean", "existsElim_is_sound",
          ("if r = .not (.forall_ vs (.not f)) then some (.eq (.exists_ vs f) r) else none",
           "if r = .forall_ vs f then some (.eq (.exists_ vs f) r) else none")),
    plant("unused-variables-turn-exists-to-forall", RULES + "Quantifiers.lean", "quantUnusedVars_is_sound",
          ("if used.isEmpty then f else .quant q used f", "if used.isEmpty then f else .quant .forall_ used f")),
    # ---- A dropped condition ----
    plant("trans-without-the-middle-term", RULES + "Equality.lean", "eval_endOfChain",
          ("| .eq l r => if l = b then endOfChain r rest else none",
           "| .eq _ r => endOfChain r rest")),
    plant("cong-does-not-match-the-arguments", RULES + "Equality.lean", "evalList_rightSides",
          ("| .eq a b => if l = a then (rightSides lefts eqs).map (b :: ·) else none",
           "| .eq _ b => (rightSides lefts eqs).map (b :: ·)")),
    plant("a-repeated-variable-need-not-match", RULES + "Schema.lean", "matchShape_spec",
          ("| some u => if u = t then some σ else none", "| some _ => some σ")),
    plant("a-literal-in-a-shape-need-not-match", RULES + "Schema.lean", "matchShape_spec",
          ("| .bool a, .bool b, σ => if a = b then some σ else none", "| .bool _, .bool _, σ => some σ")),
    plant("reordering-may-drop-a-literal", RULES + "Clauses.lean", "reordering_is_sound",
          ("if (literalsOf c₁).all (fun l => (literalsOf c₂).contains l) then some c₂ else none",
           "if (literalsOf c₂).all (fun l => (literalsOf c₁).contains l) then some c₂ else none")),
    plant("aci-norm-one-way-only", RULES + "Clauses.lean", "sameMembers_spec",
          ("as.all (bs.contains ·) && bs.all (as.contains ·)", "as.all (bs.contains ·)")),
    plant("int-eq-scaled-not-above", RULES + "Arithmetic.lean", "intEqScaled_is_sound",
          ("if c * n < k ∧ k < c * (n + 1)", "if k < c * (n + 1)")),
    plant("int-eq-scaled-not-below", RULES + "Arithmetic.lean", "intEqScaled_is_sound",
          ("if c * n < k ∧ k < c * (n + 1)", "if c * n < k")),
    plant("int-geq-scaled-another-variable", RULES + "Arithmetic.lean", "intGeqScaled_is_sound",
          ("if x' = x ∧", "if")),
    plant("int-geq-scaled-bound-too-low", RULES + "Arithmetic.lean", "intGeqScaled_is_sound",
          ("k ≤ c * n ∧ c * (n - 1) < k ∧", "c * (n - 1) < k ∧")),
    plant("int-geq-scaled-bound-too-high", RULES + "Arithmetic.lean", "intGeqScaled_is_sound",
          ("k ≤ c * n ∧ c * (n - 1) < k ∧", "k ≤ c * n ∧")),
    plant("absorb-any-and-to-false", RULES + "Clauses.lean", "absorb_is_sound",
          ("if a.isApp .and && (flattenAnd a).contains .false_ then", "if a.isApp .and then")),
    plant("absorb-any-or-to-true", RULES + "Clauses.lean", "absorb_is_sound",
          ("if a.isApp .or && (flattenOr a).contains .true_ then", "if a.isApp .or then")),
    plant("chain-takes-out-its-own-other-side", RULES + "Clauses.lean", "holds_chainBack",
          ("some (listDiff items ((pivotSides pol l).2 :: pivots) ++ left,",
           "some (listDiff items ((pivotSides pol l).1 :: pivots) ++ left,")),
    plant("chain-forgets-what-is-left", RULES + "Clauses.lean", "holds_chainBack",
          ("some (listDiff items ((pivotSides pol l).2 :: pivots) ++ left,", "some (left,")),
    plant("chain-forgets-a-pivot-it-took", RULES + "Clauses.lean", "holds_chainBack",
          ("if c = (pivotSides pol l).2 then some (left, (pivotSides pol l).1 :: pivots)", "if c = (pivotSides pol l).2 then some (left, pivots)")),
    plant("chain-unit-on-the-wrong-side", RULES + "Clauses.lean", "holds_chainBack",
          ("if c = (pivotSides pol l).2 then some (left,", "if c = (pivotSides pol l).1 then some (left,")),
    plant("chain-first-clause-gone", RULES + "Clauses.lean", "chainResolution_is_sound",
          ("| some items => some (clauseOf (listDiff items (first :: pivots) ++ left))", "| some _ => some (clauseOf left)")),
    plant("chain-first-clause-taken-for-its-pivot", RULES + "Clauses.lean", "chainResolution_is_sound",
          ("if c = first then some (clauseOf left)", "if c = c then some (clauseOf left)")),
    plant("list-diff-drops-what-it-should-keep", RULES + "Clauses.lean", "mem_listDiff",
          ("else a :: listDiff as bs", "else listDiff as bs")),
    plant("or-taut-with-no-negation", RULES + "Lists.lean", "boolOrTaut_is_sound",
          (".or (xs ++ w :: ys ++ .not w :: zs)", ".or (xs ++ w :: ys ++ w :: zs)")),
    plant("or-taut2-with-no-negation", RULES + "Lists.lean", "boolOrTaut2_is_sound",
          (".or (xs ++ .not w :: ys ++ w :: zs)", ".or (xs ++ w :: ys ++ w :: zs)")),
    plant("prenex-merges-any-quantifier", RULES + "Quantifiers.lean", "holds_mergedPrenex",
          ("      if p = q then\n        ((vs ++ (mergedPrenex q f).1), (mergedPrenex q f).2)", "      if p = p then\n        ((vs ++ (mergedPrenex q f).1), (mergedPrenex q f).2)")),
    plant("prenex-drops-the-outer-binder", RULES + "Quantifiers.lean", "quantMergePrenex_is_sound",
          ("if r = .quant q (vs ++ (mergedPrenex q f).1) (mergedPrenex q f).2 then", "if r = .quant q (mergedPrenex q f).1 (mergedPrenex q f).2 then")),
    plant("prenex-keeps-the-body-it-merged", RULES + "Quantifiers.lean", "quantMergePrenex_is_sound",
          ("if r = .quant q (vs ++ (mergedPrenex q f).1) (mergedPrenex q f).2 then", "if r = .quant q (vs ++ (mergedPrenex q f).1) f then")),
    plant("setting-two-lists-in-either-order", RULES + "Quantifiers.lean", "holds_quant_append",
          ("(∀ v ∈ vs, v ∉ ws) →\n      (env.setAll vs as).setAll ws bs", "(∀ v ∈ vs, v ∈ ws) →\n      (env.setAll vs as).setAll ws bs")),
    plant("trichotomy-of-another-pair", RULES + "Arithmetic.lean", "arithTrichotomy_is_sound",
          ("if a = c ∧ b = d then (thirdRelation r s)", "if a = c then (thirdRelation r s)")),
    plant("trichotomy-gives-what-was-denied", RULES + "Arithmetic.lean", "arithTrichotomy_is_sound",
          ("| .eq, .lt => some .gt", "| .eq, .lt => some .lt")),
    plant("trichotomy-with-one-relation-denied-twice", RULES + "Arithmetic.lean", "arithTrichotomy_is_sound",
          ("| .lt, .gt => some .eq", "| .lt, .gt | .lt, .lt => some .eq")),
    plant("at-least-denies-more", RULES + "Arithmetic.lean", "not_holds_of_relationDenied",
          ("| .ge a b => some (.lt, a, b)", "| .ge a b => some (.gt, a, b)")),
    plant("more-than-denies-at-most", RULES + "Arithmetic.lean", "not_holds_of_relationDenied",
          ("| .le a b => some (.gt, a, b)", "| .le a b => some (.gt, a, b)\n  | .gt a b => some (.gt, a, b)")),
    plant("relation-kept-whatever-the-signs", RULES + "Arithmetic.lean", "arithPolyNormRel_is_sound",
          ("(cx > 0 && cy > 0) || (cx < 0 && cy < 0)", "cx != 0 && cy != 0")),
    plant("relation-kept-by-a-zero", RULES + "Arithmetic.lean", "arithPolyNormRel_is_sound",
          ("| .app .mul [.int c, .app .sub [x, y]] => if c ≠ 0 then some (c, x, y) else none",
           "| .app .mul [.int c, .app .sub [x, y]] => some (c, x, y)"),
          ("| .eq, cx, cy => cx != 0 && cy != 0", "| .eq, _, _ => true")),
    plant("distinct-values-any-two-constructors", RULES + "Evaluate.lean", "values_differ",
          ("| .ctor _ c, .ctor _ c' => c != c' || areDistinctList as bs",
           "| .ctor _ _, .ctor _ _ => true")),
    plant("distinct-forgets-the-later-pairs", RULES + "Evaluate.lean", "allDifferent_iff",
          ("| x :: xs => xs.map (fun y => .not (.eq x y)) ++ differingPairs xs",
           "| x :: xs => xs.map (fun y => .not (.eq x y))")),
    plant("instantiate-past-a-sort", RULES + "Quantifiers.lean", "instantiate_is_sound",
          ("if fitsVars sig vs ts then Term.subst (vs.zip ts) body else none",
           "Term.subst (vs.zip ts) body")),
    plant("skolem-of-an-open-formula", RULES + "Quantifiers.lean", "skolemize_is_sound",
          ("if (Term.freeVars (.forall_ vs g)).isEmpty then", "if true then")),
    plant("var-elim-with-the-variable-in-its-term", RULES + "Quantifiers.lean",
          "quantVarElimEq_is_sound",
          ("if y = x ∧ Term.hasFree x t = false ∧ sortOf sig t = some x.ty ∧",
           "if y = x ∧ sortOf sig t = some x.ty ∧")),
    plant("rename-to-a-variable-free-in-the-term", RULES + "Quantifiers.lean", "alphaEquiv_is_sound",
          ("froms.all (!Term.hasFree · t) && tos.all (!Term.hasFree · t)",
           "froms.all (!Term.hasFree · t)")),
    plant("rename-a-variable-free-in-the-term", RULES + "Quantifiers.lean", "alphaEquiv_is_sound",
          ("froms.all (!Term.hasFree · t) && tos.all (!Term.hasFree · t)",
           "tos.all (!Term.hasFree · t)")),
    plant("rename-under-a-binder-of-its-target", RULES + "Quantifiers.lean", "eval_renamed",
          ("if vs.any fun v => ρ.any (·.2 == v) then none\n        else (renamed ρ body)",
           "(renamed ρ body)")),
    plant("dropping-a-variable-the-body-uses", RULES + "Quantifiers.lean", "quantUnusedVars_is_sound",
          ("  let used := vs.filter (Term.hasFree · f)\n  if used.isEmpty then f else .quant q used f",
           "  let used := vs.filter (fun _ => false)\n  if used.isEmpty then f else .quant q used f")),
    plant("selector-of-another-constructor", RULES + "Datatypes.lean",
          "dtCollapseSelector_is_sound",
          ("if args[i]? = some a ∧ c' = c then", "if args[i]? = some a then")),
    plant("tester-answers-whatever-it-is-told", RULES + "Datatypes.lean",
          "dtCollapseTester_is_sound",
          ("if b = decide (k = c) then", "if b = b then")),
    plant("constructors-equal-across-names", RULES + "Datatypes.lean", "dtConsEq_is_sound",
          ("if d' = d ∧ c' = c then", "if d' = d then")),
    plant("split-forgets-a-constructor", RULES + "Datatypes.lean", "dtSplit_is_sound",
          ("some (clauseOf ((sig.ctorsOf d).map fun c => .app (.isCtor d c.1) [t]))",
           "some (clauseOf ((sig.ctorsOf d).tail.map fun c => .app (.isCtor d c.1) [t]))")),
    plant("substitution-may-capture", "Checker/Substitution.lean", "eval_subst",
          ("if inner.any (fun p => hasFree p.1 body && vs.any (fun v => hasFree v p.2)) then none\n"
           "        else (subst inner body).map (.quant q vs)",
           "(subst inner body).map (.quant q vs)")),
    plant("substitution-goes-under-its-own-binder", "Checker/Substitution.lean", "eval_subst",
          ("let inner := σ.filter fun p => !vs.contains p.1", "let inner := σ")),
    plant("a-key-may-hold-a-map", "Checker/Syntax.lean", "isKey_of_field",
          ("| .data d => sig.keyDatatypes.contains d", "| .data _ => true")),
    # ---- A wrong meaning, or a wrong sort check ----
    plant("implies-means-or", "Checker/Meaning.lean", "eval_implies",
          ("| .implies, [a, b] => .ofBool (!a.asBool || b.asBool)",
           "| .implies, [a, b] => .ofBool (a.asBool || b.asBool)")),
    plant("forall-reaches-past-its-sorts", "Checker/Meaning.lean", "holds_forall",
          (".ofBool (decide (∀ as, m.AllSorted as (vs.map (·.ty)) → (f as).asBool = true))",
           ".ofBool (decide (∀ as, (f as).asBool = true))")),
    plant("a-witness-makes-its-formula-true", "Checker/Meaning.lean", "witnesses_value",
          ("if h : ∃ as, m.AllSorted as (vs.map (·.ty)) ∧ (f as).asBool = false then",
           "if h : ∃ as, m.AllSorted as (vs.map (·.ty)) ∧ (f as).asBool = true then")),
    plant("a-map-may-differ-where-no-key-reads", "Checker/Meaning.lean",
          "maps_that_read_alike_are_one_map",
          ("(∀ k, ¬ KeyHasSort sig k key → entries k = .unread) →",
           "(∀ k, ¬ KeyHasSort sig k key → entries k = entries k) →"),
          ("Checker/Sorts.lean", "simpa [hne] using hrest x hx", "rfl")),
    plant("a-wrong-read-is-one-value-per-model", "Checker/Meaning.lean", "sameWrongRead_is_not_sound",
          ("""      if k = c then (fs[i]?).getD (m.wrongField d c i (.data k fs))
      else m.wrongField d c i (.data k fs)""",
           """      if k = c then (fs[i]?).getD (m.someValue (((sig.fieldsOf d c).bind (·[i]?)).getD .bool))
      else m.someValue (((sig.fieldsOf d c).bind (·[i]?)).getD .bool)"""),
          ("Checker/Sorts.lean",
           "exact m.wrongField_sorted _ _ _ _ _ (.data hk hfields) hfield hdecl",
           "rw [hfield]; exact m.someValue_sorted _ hdecl")),
    plant("equation-between-two-sorts", "Checker/Sorts.lean", "sortOf_eq_inv",
          ("| .eq, [a, b] => if a = b then some .bool else none", "| .eq, [_, _] => some .bool")),
    plant("ite-with-branches-of-two-sorts", "Checker/Sorts.lean", "meaning_sorted",
          ("| .ite, [.bool, a, b] => if a = b then some a else none", "| .ite, [.bool, a, _] => some a")),
    plant("a-read-at-a-key-of-any-sort", "Checker/Sorts.lean", "meaning_sorted",
          ("| .select, [.map k v, i] => if sig.isKey k ∧ i = k then some v else none",
           "| .select, [.map _ v, _] => some v")),
    # ---- Which signatures the checker takes ----
    plant("a-constructor-said-twice-counts", "Checker/Syntax.lean", "constructor_said_twice_is_refused",
          ("| n :: ns => !ns.contains n && noRepeats ns", "| n :: ns => noRepeats ns")),
    # What the Rust checker did with one selector over two fields: both of them read the first. Lean can't say
    # such a datatype, and the rule made to read that way is false.
    plant("dt-inst-reads-the-first-field-twice", RULES + "Datatypes.lean", "dtInst_is_sound",
          ("(List.range n).map fun i => .app (.field d c i) [x]",
           "(List.range n).map fun _ => .app (.field d c 0) [x]")),
    plant("a-datatype-with-no-finite-value-counts", "Checker/Syntax.lean", "value_of_declared",
          ("!(sig.ctorsOf d.1).isEmpty && sig.datatypesWithValues.contains d.1 &&",
           "!(sig.ctorsOf d.1).isEmpty &&")),
    plant("a-symbol-of-an-undeclared-sort", "Checker/Syntax.lean", "declared_of_symbol",
          ("sig.symbols.all fun s => s.2.1.all sig.declared && sig.declared s.2.2",
           "sig.symbols.all fun s => s.2.1.all sig.declared")),
    plant("a-record-holding-a-map-has-no-value", "Checker/Syntax.lean", "record_holding_a_map_has_a_model",
          ("((sig.ctorsOf d.1).all fun c => c.2.all sig.declared)",
           "((sig.ctorsOf d.1).all fun c => c.2.all fun t => sig.declared t && sig.isKey t)")),
    plant("no-check-of-the-signature", "Checker/Proof.lean", "accepted_signature_has_a_model",
          ("sig.wellFormed && facts.all fun f =>", "facts.all fun f =>")),
    # ---- A dropped case in the checker ----
    plant("a-row-with-no-theorem", "Checker/RuleTable.lean", "every_rule_is_sound",
          ("  | dtConsEqClash\n  deriving", "  | dtConsEqClash\n  | trustMe\n  deriving"),
          ("  | .dtConsEqClash => Checker.dtConsEqClash\n",
           "  | .dtConsEqClash => Checker.dtConsEqClash\n  | .trustMe => fun _ _ args => args.head?\n"),
          ('  | .dtConsEqClash => "dt-cons-eq-clash"\n',
           '  | .dtConsEqClash => "dt-cons-eq-clash"\n  | .trustMe => "trust"\n')),
    plant("a-row-dropped-from-the-theorem", "Checker/RuleTable.lean", "every_rule_is_sound",
          ("  | .dtConsEqClash => dtConsEqClash_is_sound\n", "")),
    plant("a-step-in-a-scope-rests-on-nothing", "Checker/Proof.lean", "conclude",
          ("      { s with frames := { f with lines := (s.next, c) :: f.lines } :: rest, next := s.next + 1 }",
           "      { s with top := (s.next, c) :: s.top, lastAtTop := some c, next := s.next + 1 }")),
    plant("a-closed-scope-leaves-its-steps", "Checker/Proof.lean", "checkCommand_good",
          ("some (State.conclude { s with frames := rest } implication)",
           "some (State.conclude { s with frames := rest, top := f.lines ++ s.top } implication)")),
    plant("a-conclusion-need-not-be-sorted", "Checker/Proof.lean", "checkCommand_good",
          ("if sortOf sig c = some .bool ∧ (stated = none ∨ stated = some c) then some c else none",
           "if stated = none ∨ stated = some c then some c else none")),
    plant("discharge-drops-the-implication", "Checker/Proof.lean", "checkCommand_good",
          ("let implication := Term.implies f.assumption c\n", "let implication := c\n")),
    plant("assume-what-is-no-fact", "Checker/Proof.lean", "checkCommand_good",
          ("| .assume f => if facts.contains f then some (s.conclude f) else none",
           "| .assume f => some (s.conclude f)")),
    plant("a-lemma-says-what-nobody-refuted", "Checker/Proof.lean", "checkCommand_good",
          ("(checkedConclusion sig stated (.not (andOf refuted))).map s.conclude",
           "(checkedConclusion sig stated (.not (andOf []))).map s.conclude")),
    plant("congruence-under-a-quantifier-ignores-open-scopes", "Checker/Proof.lean", "congUnderQuantifier_spec",
          ("if a = body ∧ vs.all (fun v => opens.all (!Term.hasFree v ·)) then", "if a = body then")),
    plant("a-fact-may-have-free-variables", "Checker/Proof.lean", "accepted_proof_refutes_the_facts",
          ("fun f => sortOf sig f == some .bool && f.isPlainFact", "fun f => sortOf sig f == some .bool")),
    plant("a-proof-cut-short-is-accepted", "Checker/Proof.lean", "accepted_proof_refutes_the_facts",
          ("| some s => s.frames.isEmpty && s.lastAtTop == some .false_", "| some s => s.frames.isEmpty")),
    # ---- A rule that says other than the Rust row, sound or not: the cases both checkers run catch it ----
    plant("and-elim-reads-a-negative-index", RULES + "Common.lean", "Replay.Steps",
          ("if i < 0 then none else fs[i.toNat]?", "if i < -1 then none else fs[i.toNat]?")),
    plant("aci-norm-with-neither-and-nor-or", RULES + "Clauses.lean", "Replay.Steps",
          ("((a.isApp .or || b.isApp .or) && sameMembers (flattenOr a) (flattenOr b))",
           "((a.isApp .or || b.isApp .or || true) && sameMembers (flattenOr a) (flattenOr b))")),
    plant("trichotomy-takes-either-order", RULES + "Arithmetic.lean", "Replay.Steps",
          ("| .eq, .lt => some .gt", "| .eq, .lt | .lt, .eq => some .gt")),
    plant("chain-reads-a-literal-as-a-list", RULES + "Clauses.lean", "holds_of_clauseList",
          ("  | .bool false => some []\n  | _ => none\n\ntheorem holds_of_clauseList",
           "  | .bool false => some []\n  | t => some [t]\n\ntheorem holds_of_clauseList")),
    plant("chain-takes-out-every-repeat", RULES + "Clauses.lean", "mem_listDiff",
          ("if bs.contains a then listDiff as (bs.erase a) else", "if bs.contains a then listDiff as bs else")),
    plant("taut-takes-a-literal-for-a-list", RULES + "Lists.lean", "Replay.Steps",
          ("  | .bool false => some []\n  | _ => none\n\n/-- The list an argument stands for under `and`",
           "  | .bool false => some []\n  | t => some [t]\n\n/-- The list an argument stands for under `and`")),
    plant("prenex-stops-at-the-first-level", RULES + "Quantifiers.lean", "holds_mergedPrenex",
          ("((vs ++ (mergedPrenex q f).1), (mergedPrenex q f).2)", "(vs, f)")),
    plant("aci-norm-tries-only-the-and", RULES + "Clauses.lean", "Replay.Steps",
          ("((a.isApp .or || b.isApp .or) && sameMembers (flattenOr a) (flattenOr b))",
           "((a.isApp .or || b.isApp .or) && !(a.isApp .and || b.isApp .and) && sameMembers (flattenOr a) (flattenOr b))")),
    plant("absorb-of-what-is-no-list", RULES + "Clauses.lean", "absorb_is_sound",
          ("if a.isApp .and && (flattenAnd a).contains .false_ then", "if (flattenAnd a).contains .false_ then")),
    plant("trichotomy-knows-less-of-at-most", RULES + "Arithmetic.lean", "not_holds_of_relationDenied",
          ("  | .le a b => some (.gt, a, b)\n", "")),
    plant("evaluate-knows-less-of-xor", RULES + "Evaluate.lean", "Replay.Steps",
          ("| .xor, [.bool a, .bool b] => some (.bool (a != b))", "| .xor, [.bool a, .bool true] => some (.bool (!a))")),
    plant("scaled-difference-knows-less-of-a-last-factor", RULES + "Arithmetic.lean", "Replay.Steps",
          ("| .app .mul [.int c, .app .sub [x, y], .int 1] => if c ≠ 0 then some (c, x, y) else none",
           "| .app .mul [.int c, .app .sub [x, y], .int 1] => if c = 7 then some (c, x, y) else none")),
    plant("resolution-on-a-pivot-that-is-no-formula", RULES + "Clauses.lean", "Replay.Steps",
          ("""      if sortOf sig l = some .bool then
        some (clauseOf""", """      if (sortOf sig l).isSome then
        some (clauseOf""")),
    plant("a-reading-of-a-witness-of-an-open-formula", "Checker/Sorts.lean", "Replay.Steps",
          ("""        if bindsWell sig vs ∧ sortOf sig body = some .bool ∧
            (Term.freeVars (.quant .forall_ vs body)).isEmpty then""",
           "        if bindsWell sig vs ∧ sortOf sig body = some .bool then")),
    plant("a-binder-may-repeat-a-variable", "Checker/Sorts.lean", "quantMergePrenex_is_sound",
          ("!vs.isEmpty && distinctVars vs && vs.all (sig.declared ·.ty)",
           "!vs.isEmpty && vs.all (sig.declared ·.ty)")),
    plant("cong-on-a-purified-term", RULES + "Equality.lean", "Replay.Steps",
          ("| .and | .or | .add | .mul | .distinct | .purify | .list => true",
           "| .and | .or | .add | .mul | .distinct | .list => true")),
]


DECL = re.compile(r"^\s*(?:@\[[^\]]*\]\s*)?(?:private\s+)?(?:noncomputable\s+)?"
                  r"(theorem|example|def|abbrev|structure|inductive|instance)\s+(\S+)?")


def declaration_at(path, line):
    """The kind and name of the declaration holding a line of a file."""
    lines = Path(path).read_text().splitlines()
    for i in range(min(line, len(lines)) - 1, -1, -1):
        m = DECL.match(lines[i])
        if m:
            return m.group(1), m.group(2)
    return None, None


def module_of(file):
    return file[:-len(".lean")].replace("/", ".")


def module_holding(root, must_break):
    """The module whose source states a theorem."""
    for path in sorted((root / "Checker").rglob("*.lean")):
        if re.search(r"^\s*(?:@\[[^\]]*\]\s*)?(?:noncomputable\s+)?(?:theorem|def) " +
                     re.escape(must_break.split(".")[-1]) + r"\b",
                     path.read_text(), re.M):
            return module_of(str(path.relative_to(root)))
    raise SystemExit(f"no theorem named {must_break}")


def run_plant(p, env):
    with tempfile.TemporaryDirectory(prefix="lean-checker-plant-") as tmp:
        root = Path(tmp) / "proofs/lean/checker"
        root.mkdir(parents=True)
        for item in ("Checker", "Replay", "Checker.lean", "Replay.lean", "lakefile.toml",
                     "lake-manifest.json", "lean-toolchain"):
            source = HERE / item
            if source.is_dir():
                shutil.copytree(source, root / item)
            else:
                shutil.copy(source, root / item)
        # The checker's own build, so a plant only rebuilds what it touches.
        built = HERE.parent.parent.parent / "target/lean-checker"
        target = Path(tmp) / "target"
        target.mkdir()
        shutil.copytree(built, target / "lean-checker")

        for edit in p["edits"]:
            file, old, new = edit if len(edit) == 3 else (p["file"], *edit)
            source = root / file
            text = source.read_text()
            if text.count(old) != 1:
                return p["name"], False, f"its text is there {text.count(old)} times, not once"
            source.write_text(text.replace(old, new))

        agreement = p["must_break"].startswith("Replay.")
        module = p["must_break"] if agreement else module_holding(root, p["must_break"])
        result = subprocess.run(["lake", "build", module], cwd=root, env=env,
                                capture_output=True, text=True)
        output = result.stdout + result.stderr
        if result.returncode == 0:
            return p["name"], False, f"{p['must_break']} still proves"
        hits = []
        for file, line in re.findall(r"error: (\S+?\.lean):(\d+):\d+", output):
            hits.append((file,) + declaration_at(root / file, int(line)))
        if not hits:
            return p["name"], False, "the build failed with no error in a file"
        if agreement:
            wanted = p["must_break"].replace(".", "/") + ".lean"
            if any(file != wanted for file, _, _ in hits):
                return p["name"], False, f"it broke {sorted({h[0] for h in hits})} and not only {wanted}"
            return p["name"], True, f"disagrees with the Rust checker in {p['must_break']}"
        names = {name.split(".")[-1] for _, _, name in hits if name}
        not_proofs = {name for _, kind, name in hits if kind not in ("theorem", "example")}
        if not_proofs:
            return p["name"], False, f"it does not compile: errors in {sorted(map(str, not_proofs))}"
        if p["must_break"].split(".")[-1] not in names:
            return p["name"], False, f"it broke {sorted(names)} and not {p['must_break']}"
        return p["name"], True, f"breaks {p['must_break']}"


def main():
    env = dict(os.environ)
    if env.get("LEAN_BIN"):
        env["PATH"] = env["LEAN_BIN"] + os.pathsep + env["PATH"]
    chosen = sys.argv[1:]
    plants = [p for p in PLANTS if not chosen or p["name"] in chosen]
    subprocess.run(["lake", "build", "Checker"], cwd=HERE, env=env, check=True,
                   stdout=subprocess.DEVNULL)
    with concurrent.futures.ThreadPoolExecutor(max_workers=int(env.get("PLANT_WORKERS", "6"))) as pool:
        results = list(pool.map(lambda p: run_plant(p, env), plants))
    lines = [f"{'caught' if ok else 'NOT CAUGHT'}  {name}: {why}" for name, ok, why in results]
    caught = sum(1 for _, ok, _ in results if ok)
    lines.append(f"{caught} of {len(results)} plants caught")
    print("\n".join(lines))
    if not chosen:
        (HERE / "plants.out").write_text("\n".join(lines) + "\n")
    sys.exit(0 if caught == len(results) else 1)


if __name__ == "__main__":
    main()
