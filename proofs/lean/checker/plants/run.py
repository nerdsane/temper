#!/usr/bin/env python3
"""Plants bugs in the rule table and the checker. Each must break the proof it names.

A plant is an edit to the Lean source: a rule made wrong, or a condition or case dropped. Each is a
real bug: there is a formula the planted version would prove and should not. It is caught only if
the definition still compiles and the named theorem no longer does, so a typo in a plant counts as
a failure of the plant and not as a catch. A rule's check of a sort the conclusion's own sort check
already implies gets no plant for dropping it, since that breaks a proof without making a bug.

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
          ("| _, [.not (.eq a b)], [] => some (.not (.eq b a))",
           "| _, [.not (.eq a b)], [] => some (.eq b a)")),
    plant("modus-ponens-backwards", ROWS, "modusPonens_valid",
          ("""  name := "modus_ponens"
  vars := [("F", .bool), ("G", .bool)]
  premises := [(rowVar "F"), (.implies (rowVar "F") (rowVar "G"))]""",
           """  name := "modus_ponens"
  vars := [("F", .bool), ("G", .bool)]
  premises := [(rowVar "F"), (.implies (rowVar "G") (rowVar "F"))]""")),
    plant("not-and-gives-all-negated", RULES + "Boolean.lean", "notAnd_is_sound",
          ("| _, [.not (.and fs)], [] => some (.or (fs.map .not))",
           "| _, [.not (.and fs)], [] => some (.and (fs.map .not))")),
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
          ("| _, [c], [] => some (clauseOf (literalsOf c).eraseDups)",
           "| _, [c], [] => some (clauseOf (literalsOf c).eraseDups.tail)")),
    plant("sum-of-bounds-claims-strict", RULES + "Arithmetic.lean", "sumOfBounds_value",
          ("| .le a b, some (s, as, bs) => some (s, a :: as, b :: bs)",
           "| .le a b, some (_, as, bs) => some (true, a :: as, b :: bs)")),
    plant("negative-scale-keeps-the-relation", RULES + "Arithmetic.lean", "holds_scaled_neg",
          ("some (if pos then .lt (.mul [k, a]) (.mul [k, b]) else .gt (.mul [k, a]) (.mul [k, b]))",
           "some (.lt (.mul [k, a]) (.mul [k, b]))")),
    plant("tight-bound-off-by-one", RULES + "Arithmetic.lean", "intTightUb_is_sound",
          ("| _, [.lt s (.int t)], [] => some (.le s (.int (t - 1)))",
           "| _, [.lt s (.int t)], [] => some (.le s (.int (t - 2)))")),
    plant("linear-form-adds-a-subtraction", RULES + "Arithmetic.lean", "differenceForm_value",
          ("| a :: rest => (onlyForm rest).map fun g => (linearForm a).add (g.scale (-1))",
           "| a :: rest => (onlyForm rest).map fun g => (linearForm a).add g")),
    plant("evaluate-less-than-as-at-most", RULES + "Evaluate.lean", "applyToLiterals_value",
          ("| .lt, [.int a, .int b] => some (.bool (decide (a < b)))",
           "| .lt, [.int a, .int b] => some (.bool (decide (a ≤ b)))")),
    plant("de-morgan-keeps-and", RULES + "Lists.lean", "boolAndDeMorgan_is_sound",
          (".eq (.not (.and (x :: y :: zs))) (.or [.not x, .not (andOfList (y :: zs))])",
           ".eq (.not (.and (x :: y :: zs))) (.and [.not x, .not (andOfList (y :: zs))])")),
    plant("elim-lt-flips-the-sides", ROWS, "arithElimLt_valid",
          ("conclusion := (.eq (.lt (rowVar \"t\") (rowVar \"s\")) (.not (.ge (rowVar \"t\") (rowVar \"s\"))))",
           "conclusion := (.eq (.lt (rowVar \"t\") (rowVar \"s\")) (.not (.ge (rowVar \"s\") (rowVar \"t\"))))")),
    plant("map-read-swaps-its-branches", ROWS, "arrayReadOverWriteSplit_valid",
          ("(.ite (.eq (rowVar \"i\") (rowVar \"j\")) (rowVar \"e\") (.app .select [(rowVar \"a\"), (rowVar \"i\")]))",
           "(.ite (.eq (rowVar \"i\") (rowVar \"j\")) (.app .select [(rowVar \"a\"), (rowVar \"i\")]) (rowVar \"e\"))")),
    plant("skolem-picks-the-wrong-witness", RULES + "Quantifiers.lean", "skolemize_is_sound",
          ("(Term.subst x (.bind .choose x (.not g)) g).map .not",
           "(Term.subst x (.bind .choose x g) g).map .not")),
    plant("exists-is-forall", RULES + "Quantifiers.lean", "existsElim_is_sound",
          ("if r = .not (.forall_ x (.not f)) then some (.eq (.exists_ x f) r) else none",
           "if r = .forall_ x f then some (.eq (.exists_ x f) r) else none")),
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
    plant("relation-kept-whatever-the-signs", RULES + "Arithmetic.lean", "arithPolyNormRel_is_sound",
          ("(cx > 0 && cy > 0) || (cx < 0 && cy < 0)", "cx != 0 && cy != 0")),
    plant("relation-kept-by-a-zero", RULES + "Arithmetic.lean", "arithPolyNormRel_is_sound",
          ("| .eq, cx, cy => cx != 0 && cy != 0", "| .eq, _, _ => true")),
    plant("distinct-values-any-two-constructors", RULES + "Evaluate.lean", "scalars_differ",
          ("| .ctor _ c, .ctor _ c' => c != c' || areDistinctList as bs",
           "| .ctor _ _, .ctor _ _ => true")),
    plant("distinct-forgets-the-later-pairs", RULES + "Evaluate.lean", "allDifferent_iff",
          ("| x :: xs => xs.map (fun y => .not (.eq x y)) ++ differingPairs xs",
           "| x :: xs => xs.map (fun y => .not (.eq x y))")),
    plant("var-elim-with-the-variable-in-its-term", RULES + "Quantifiers.lean",
          "quantVarElimEq_is_sound",
          ("""          if y = x ∧ Term.hasFree x t = false ∧ sortOf sig t = some x.ty ∧
              Term.subst x t (clauseOf rest) = some r then""",
           """          if y = x ∧ sortOf sig t = some x.ty ∧
              Term.subst x t (clauseOf rest) = some r then""")),
    plant("rename-to-a-variable-of-the-body", RULES + "Quantifiers.lean", "alphaEquiv_is_sound",
          ("if x' = x ∧ y.ty = x.ty ∧ Term.hasFree y body = false then",
           "if x' = x ∧ y.ty = x.ty then")),
    plant("dropping-a-variable-the-body-uses", RULES + "Quantifiers.lean", "quantUnusedVars_is_sound",
          ("""          if Term.hasFree x f then
            if r = .bind q x f then some (.eq (.bind q x f) r) else none
          else if r = f""",
           """          if r = f""")),
    plant("selector-of-another-constructor", RULES + "Datatypes.lean",
          "dtCollapseSelector_is_sound",
          ("if args[i]? = some a ∧ c' = c ∧ (sortOf sig a).any Ty.isScalar then",
           "if args[i]? = some a ∧ (sortOf sig a).any Ty.isScalar then")),
    plant("tester-answers-whatever-it-is-told", RULES + "Datatypes.lean",
          "dtCollapseTester_is_sound",
          ("if b = decide (k = c) then", "if b = b then")),
    plant("constructors-equal-across-names", RULES + "Datatypes.lean", "dtConsEq_is_sound",
          ("if d' = d ∧ c' = c ∧ (sortOf sig (.app (.ctor d c) as)).isSome ∧",
           "if d' = d ∧ (sortOf sig (.app (.ctor d c) as)).isSome ∧")),
    plant("split-forgets-a-constructor", RULES + "Datatypes.lean", "dtSplit_is_sound",
          ("some (clauseOf ((sig.ctorsOf d).map fun c => .app (.isCtor d c.1) [t]))",
           "some (clauseOf ((sig.ctorsOf d).tail.map fun c => .app (.isCtor d c.1) [t]))")),
    plant("substitution-may-capture", "Checker/Substitution.lean", "eval_subst",
          ("else if hasFree v r then none\n", "")),
    # ---- A wrong meaning, or a wrong sort check ----
    plant("implies-means-or", "Checker/Meaning.lean", "eval_implies",
          ("| .implies, [a, b] => .ofBool (!a.asBool || b.asBool)",
           "| .implies, [a, b] => .ofBool (a.asBool || b.asBool)")),
    plant("forall-reaches-past-its-sort", "Checker/Meaning.lean", "holds_forall",
          ("| .forall_, v, f => .ofBool (decide (∀ x, HasSort sig x v.ty → (f x).asBool = true))",
           "| .forall_, _, f => .ofBool (decide (∀ x, (f x).asBool = true))")),
    plant("equation-between-two-sorts", "Checker/Sorts.lean", "sortOf_eq_inv",
          ("| .eq, [a, b] => if a = b then some .bool else none", "| .eq, [_, _] => some .bool")),
    plant("ite-with-branches-of-two-sorts", "Checker/Sorts.lean", "meaning_sorted",
          ("| .ite, [.bool, a, b] => if a = b then some a else none", "| .ite, [.bool, a, _] => some a")),
    # ---- A dropped case in the checker ----
    plant("a-row-with-no-theorem", "Checker/RuleTable.lean", "every_rule_is_sound",
          ("  | dtConsEqClash\n  deriving", "  | dtConsEqClash\n  | trustMe\n  deriving"),
          ("  | .dtConsEqClash => Checker.dtConsEqClash\n",
           "  | .dtConsEqClash => Checker.dtConsEqClash\n  | .trustMe => fun _ _ args => args.head?\n"),
          ('  | .dtConsEqClash => "dt-cons-eq-clash"\n',
           '  | .dtConsEqClash => "dt-cons-eq-clash"\n  | .trustMe => "trust"\n')),
    plant("a-row-dropped-from-the-theorem", "Checker/RuleTable.lean", "every_rule_is_sound",
          ("  | .dtConsEqClash => dtConsEqClash_is_sound\n", "")),
    plant("a-line-forgets-what-it-rests-on", "Checker/Proof.lean", "checkLine_good",
          ("if sortOf sig c = some .bool then some ⟨ps.flatMap (·.hyps), c⟩ else none",
           "if sortOf sig c = some .bool then some ⟨[], c⟩ else none")),
    plant("a-conclusion-need-not-be-sorted", "Checker/Proof.lean", "checkLine_good",
          ("if sortOf sig c = some .bool then some ⟨ps.flatMap (·.hyps), c⟩ else none",
           "some ⟨ps.flatMap (·.hyps), c⟩")),
    plant("scope-drops-the-implication", "Checker/Proof.lean", "checkLine_good",
          ("let c := Term.implies f p.concl\n", "let c := p.concl\n")),
    plant("congruence-under-a-binder-ignores-assumptions", "Checker/Proof.lean", "checkLine_good",
          ("if hyps.all (fun h => !Term.hasFree x h) ∧ sortOf sig c = some .bool then",
           "if sortOf sig c = some .bool then")),
    plant("a-lemma-nobody-proved", "Checker/Proof.lean", "checkLine_good",
          ("if known.contains facts ∧ sortOf sig c = some .bool then some ⟨[], c⟩ else none",
           "if sortOf sig c = some .bool then some ⟨[], c⟩ else none")),
    plant("a-proof-cut-short-is-accepted", "Checker/Proof.lean",
          "accepted_proof_means_the_claim_holds",
          ("| some last => last.concl == claim && last.hyps.all (assumptions.contains ·)",
           "| some last => last.hyps.all (assumptions.contains ·)")),
    plant("a-proof-may-add-an-assumption", "Checker/Proof.lean",
          "accepted_proof_means_the_claim_holds",
          ("| some last => last.concl == claim && last.hyps.all (assumptions.contains ·)",
           "| some last => last.concl == claim")),
]


DECL = re.compile(r"^\s*(?:@\[[^\]]*\]\s*)?(?:private\s+)?(?:noncomputable\s+)?"
                  r"(theorem|def|abbrev|structure|inductive|instance)\s+(\S+)?")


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
        if re.search(r"^\s*(?:@\[[^\]]*\]\s*)?theorem " + re.escape(must_break) + r"\b", path.read_text(), re.M):
            return module_of(str(path.relative_to(root)))
    raise SystemExit(f"no theorem named {must_break}")


def run_plant(p, env):
    with tempfile.TemporaryDirectory(prefix="lean-checker-plant-") as tmp:
        root = Path(tmp) / "proofs/lean/checker"
        root.mkdir(parents=True)
        for item in ("Checker", "Checker.lean", "lakefile.toml", "lake-manifest.json",
                     "lean-toolchain"):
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

        source = root / p["file"]
        text = source.read_text()
        for old, new in p["edits"]:
            if text.count(old) != 1:
                return p["name"], False, f"its text is there {text.count(old)} times, not once"
            text = text.replace(old, new)
        source.write_text(text)

        module = module_holding(root, p["must_break"])
        result = subprocess.run(["lake", "build", module], cwd=root, env=env,
                                capture_output=True, text=True)
        output = result.stdout + result.stderr
        if result.returncode == 0:
            return p["name"], False, f"{p['must_break']} still proves"
        hits = []
        for file, line in re.findall(r"error: (\S+?\.lean):(\d+):\d+", output):
            hits.append(declaration_at(root / file, int(line)))
        if not hits:
            return p["name"], False, "the build failed with no error in a file"
        names = {name for _, name in hits}
        not_proofs = {name for kind, name in hits if kind != "theorem"}
        if not_proofs:
            return p["name"], False, f"it does not compile: errors in {sorted(map(str, not_proofs))}"
        if p["must_break"] not in names:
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
