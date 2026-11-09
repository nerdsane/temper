#!/usr/bin/env python3
"""Writes the Lean statement of the rule table from the Rust table, so both say one thing (C-12).

Schema rows are data in the Rust table, and become data here: Checker/Rules/Rows.lean holds each with
its validity theorem. Computed rows are code on the Rust side and are written by hand here, in
Checker/Rules/, each under the row's name. Checker/RuleTable.lean lists every row. A row with no
theorem stops it compiling, so this script can't add a row that isn't proved.

usage: rows_from_table.py <path to the Rust table.rs> [output directory]
"""
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent

# A row whose variable spreads into a list has no shape to match, so it is written by hand.
OPS = {"not": ".not", "and": ".and", "or": ".or", "=>": ".implies", "xor": ".xor", "=": ".eq",
       "distinct": ".distinct", "ite": ".ite", "+": ".add", "-": ".sub", "*": ".mul", "<": ".lt",
       "<=": ".le", ">": ".gt", ">=": ".ge", "select": ".select", "store": ".store"}
KINDS = {"Bool": "bool", "Int": "int", "Any": "any", "Array": "array", "Element": "any",
         "Index": "index"}

# Proofs a row needs beyond the usual case split, by its Rust name.
INT_RELATION = """  apply holds_eq_of_iff rfl rfl
  simp only [holds_not, holds_lt, holds_le, holds_gt, holds_ge, holds_and, holds_eq, eval_var, eval_add,
    eval_sub, eval_int, Value.asInt_ofInt, Head.sumOf, List.map_cons, List.map_nil, List.foldr_cons,
    List.foldr_nil, List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq,
    Value.int.injEq, HI]
  omega"""
READS = "  simp_all [holds_ite, HI]"
SPECIAL = {
    "eq-symm": "  apply holds_eq_of_iff rfl rfl\n  simp [eq_comm]",
    "distinct-binary-elim": "  simp [Head.allDifferent]",
    "arith-elim-gt": INT_RELATION,
    "arith-elim-lt": INT_RELATION,
    "arith-leq-norm": INT_RELATION,
    "arith-geq-tighten": INT_RELATION,
    "arith-eq-elim-int": INT_RELATION,
    "array-read-over-write": READS,
    "array-read-over-write2": READS + " <;> grind",
    "array-read-over-write-split": """  simp only [holds_eq, eval_ite, eval_eq, eval_select, eval_store]
  have ha' : eval m (.var ⟨"a", .bool⟩) ρ = .map va := by simp [hva]
  have hi' : eval m (.var ⟨"i", .bool⟩) ρ = vi.toValue := by simp [hvi]
  have hj' : eval m (.var ⟨"j", .bool⟩) ρ = vj.toValue := by simp [hvj]
  rw [ha', hi', hj']
  simp only [Value.read_map, Key.asKey_toValue, Value.asBool_ofBool]
  by_cases hij : vi = vj
  · subst hij; simp
  · have hne : vi.toValue ≠ vj.toValue := fun he => hij (by
      have := congrArg Value.asKey he
      simpa only [Key.asKey_toValue] using this)
    simp [hij, hne]""",
    "arrays_read_over_write": READS + " <;> grind",
    "arrays_read_over_write_contra": READS,
    "arrays_read_over_write_1": READS,
    "array-store-overwrite": """  simp only [holds_eq, eval_store, eval_var, hvi]
  simp only [Value.read_map, Key.asKey_toValue]
  congr 1
  funext k
  by_cases hk' : k = vi <;> simp_all""",
    "array-store-self": """  simp only [holds_eq, eval_store, eval_select]
  have ha' : eval m (.var ⟨"a", .bool⟩) ρ = .map va := by simp [hva]
  have hi' : eval m (.var ⟨"i", .bool⟩) ρ = vi.toValue := by simp [hvi]
  rw [ha', hi']
  simp only [Value.read_map, Key.asKey_toValue, eval_var, hva]
  congr 1
  funext k
  by_cases hk' : k = vi
  · subst hk'; simp
  · simp [hk']""",
}


def camel(name):
    words = re.split(r"[-_]", name)
    return words[0] + "".join(w[:1].upper() + w[1:] for w in words[1:])


def rust_strings(text):
    """The string literals of a Rust call, a `\\` at a line's end joining it to the next."""
    found = []
    for m in re.finditer(r'"((?:[^"\\]|\\.)*)"', text, re.S):
        found.append(re.sub(r"\\\n\s*", "", m.group(1)))
    return found


def read_rows(table_path):
    text = Path(table_path).read_text()
    body = text[text.index("pub const RULES"):text.index("/// What the rows say, one line each")]
    rows = []
    for m in re.finditer(r"\b(rewrite|schema|from_premise|computed)\(", body):
        depth, i = 1, m.end()
        in_string = False
        while depth:
            c = body[i]
            if c == '"' and body[i - 1] != "\\":
                in_string = not in_string
            elif not in_string and c == "(":
                depth += 1
            elif not in_string and c == ")":
                depth -= 1
            i += 1
        strings = rust_strings(body[m.end():i])
        kind = m.group(1)
        if kind == "computed":
            rows.append({"name": strings[0], "computed": True, "statement": strings[1]})
        else:
            if kind == "rewrite":
                name, vars_, args, conclusion = strings
                premises = ""
            elif kind == "from_premise":
                name, vars_, premises, conclusion = strings
                args = ""
            else:
                name, vars_, premises, args, conclusion = strings
            rows.append({"name": name, "computed": False, "vars": vars_, "premises": premises,
                         "args": args, "conclusion": conclusion})
    return rows


def sexps(text):
    stack = [[]]
    for tok in re.findall(r"\(|\)|[^\s()]+", text):
        if tok == "(":
            stack.append([])
        elif tok == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(tok)
    return stack[0]


def lean_term(e, names):
    if isinstance(e, str):
        if e in names:
            return f'(rowVar "{e}")'
        if e == "true":
            return ".true_"
        if e == "false":
            return ".false_"
        if re.fullmatch(r"-?\d+", e):
            return f"(.int {e})"
        raise ValueError(f"unknown word {e}")
    head, rest = e[0], [lean_term(a, names) for a in e[1:]]
    if head == "-" and len(rest) == 1:
        return f"(.app .neg [{rest[0]}])"
    if head in ("and", "or", "+", "*"):
        return f"({OPS[head]} [{', '.join(rest)}])"
    if head in ("xor", "not", "=", "=>", "ite", "<", "<=", ">", ">=", "-"):
        return f"({OPS[head]} {' '.join(rest)})"
    return f"(.app {OPS[head]} [{', '.join(rest)}])"


def usable(row):
    return not row["computed"] and "List" not in row["vars"]


def lean_row(row):
    variables = [v for v in sexps(row["vars"])]
    names = {v[0] for v in variables}
    camel_name = camel(row["name"])
    vars_text = ", ".join(f'("{x}", .{KINDS[k]})' for x, k in variables)
    premises = ", ".join(lean_term(e, names) for e in sexps(row["premises"]))
    args = ", ".join(lean_term(e, names) for e in sexps(row["args"]))
    conclusion = lean_term(sexps(row["conclusion"])[0], names)
    lines = [f'/-- `{row["conclusion"]}`' + (f', from `{row["premises"]}`' if row["premises"] else "")
             + " -/",
             f"def {camel_name} : Row where",
             f'  name := "{row["name"]}"',
             f"  vars := [{vars_text}]",
             f"  premises := [{premises}]",
             f"  args := [{args}]",
             f"  conclusion := {conclusion}",
             "",
             f"theorem {camel_name}_valid : {camel_name}.Valid := by",
             "  intro sig m ρ hk hp"]
    # Each Boolean or integer variable is a value of that kind.
    witnesses = []
    for x, k in variables:
        kind = KINDS[k]
        if kind in ("bool", "int", "index", "array"):
            w = "v" + x
            lines.append(f'  obtain ⟨{w}, h{w}⟩ := hk "{x}" .{kind} (by simp [{camel_name}])')
            witnesses.append((x, kind, w))
    lines.append(f"  simp only [{camel_name}, rowVar] at hp ⊢")
    if row["name"] in SPECIAL:
        rewrites = ", ".join("h" + w for _, _, w in witnesses)
        lines.append(SPECIAL[row["name"]].replace("HI", rewrites))
    else:
        rewrite = ", ".join("h" + w for _, _, w in witnesses)
        bools = [w for _, kind, w in witnesses if kind == "bool"]
        split = "".join(f"cases {w} <;> " for w in bools)
        anys = [x for x, k in variables if KINDS[k] == "any"]
        simps = "holds_ite" + (", " + rewrite if rewrite else "")
        lines.append(f"  {split}simp_all [{simps}] <;> row_arith")
    return "\n".join(lines)


def main():
    # `lemma` cites another proof, so here it is a kind of command, in Proof.lean.
    rows = [r for r in read_rows(sys.argv[1]) if r["name"] != "lemma"]
    out_dir = Path(sys.argv[2]) if len(sys.argv) > 2 else HERE
    (out_dir / "Checker/Rules").mkdir(parents=True, exist_ok=True)
    data = [r for r in rows if usable(r)]
    hand = [r for r in rows if not usable(r)]
    out = ["import Checker.Rules.Schema", "",
           "/-!",
           "# The rows that are data",
           "",
           "Generated by translate/rows_from_table.py from the Rust rule table. Do not edit: change the",
           "Rust table and generate this again. Each row is the Rust row's own statement, and its theorem",
           "says the row is valid. `Row.apply_is_sound` turns that into the rule's soundness.",
           "-/", "",
           "set_option linter.unusedSimpArgs false", "",
           "namespace Checker.Rows", ""]
    out += [lean_row(r) + "\n" for r in data]
    out += ["end Checker.Rows", ""]
    (out_dir / "Checker/Rules/Rows.lean").write_text("\n".join(out))

    names = [(r["name"], camel(r["name"]), usable(r)) for r in rows]
    constructors = "\n".join(f"  | {c}" for _, c, _ in names)
    conclude = "\n".join(f"  | .{c} => " + (f"Rows.{c}.apply" if u else f"Checker.{c}")
                         for _, c, u in names)
    name_of = "\n".join(f'  | .{c} => "{n}"' for n, c, _ in names)
    sound = "\n".join(f"  | .{c} => " + (f"Row.apply_is_sound Rows.{c}_valid" if u else f"{c}_is_sound")
                      for _, c, u in names)
    table = f"""import Checker.Rules.Equality
import Checker.Rules.Boolean
import Checker.Rules.Clauses
import Checker.Rules.Arithmetic
import Checker.Rules.Evaluate
import Checker.Rules.Lists
import Checker.Rules.Quantifiers
import Checker.Rules.Datatypes
import Checker.Rules.Rows

/-!
# The rule table

Generated by translate/rows_from_table.py from the Rust rule table: every row, in its order, under
its name. `every_rule_is_sound` says each is sound, so a row with no theorem stops this compiling.

`lemma` is not a row here: it cites another proof, so it is a kind of command, in `Proof.lean`, and so
are `assume`, `suppose` and `discharge`. `cong` under a quantifier needs to see the open scopes, so it is
in `Proof.lean` too, and `Rule.conclude` for `cong` gives nothing there.
-/

namespace Checker

inductive Rule where
{constructors}
  deriving DecidableEq, Repr

namespace Rule

/-- What each row of the table does. -/
def conclude : Rule → RuleFn
{conclude}

/-- The row's name in the Rust table, which is the solver's name where they mean the same. -/
def name : Rule → String
{name_of}

end Rule

/-- Every row of the table is sound. -/
theorem every_rule_is_sound : ∀ r : Rule, Sound r.conclude
{sound}

end Checker
"""
    (out_dir / "Checker/RuleTable.lean").write_text(table)
    repo = Path(sys.argv[1]).resolve().parents[4]
    accepted, agents = [], []
    for line in (repo / "proofs/checker/manifest.txt").read_text().splitlines():
        words = line.split()
        if words and words[0] == "agent":
            agents.append(words[1])
        elif len(words) == 7 and words[2] == "accepts":
            accepted.append(words[0])
    module = lambda q: "".join(w.capitalize() for w in q.split("_"))
    axioms = ["import Checker", "import Replay", "",
              "/-!", "# What the theorems rest on", "",
              "Generated by translate/rows_from_table.py. `check.sh` keeps this file's output in",
              "`axioms.out` and fails unless every line names only Lean's three standard axioms:",
              "`propext`, `Classical.choice` and `Quot.sound`.", "-/", "",
              "-- What accepting a proof means"]
    axioms += [f"#print axioms Checker.{t}" for t in (
        "accepted_proof_means_the_claim_holds", "accepted_proof_refutes_the_facts",
        "accepted_signature_has_a_model", "no_accepted_proof_of_false", "every_rule_is_sound",
        "checkCommand_good", "congUnderQuantifier_follows", "Row.apply_is_sound", "eval_sorted",
        "eval_subst", "eval_congr", "Signature.model_exists", "HasSort.key_of",
        "polynomialValue_mul", "normalForm_value", "eval_renamed", "witnesses_value")]
    axioms += ["", "-- What the models are not",
               "#print axioms Checker.Witnesses.maps_that_read_alike_are_one_map"]
    axioms += [f"#print axioms Checker.Witnesses.{t}" for t in (
        "readsAlike_is_not_sound", "sameWrongRead_is_not_sound", "neverBuiltByB_is_not_sound",
        "everyFunctionIsAnArray_is_not_sound", "record_holding_a_map_has_a_model",
        "datatype_with_no_finite_value_has_no_model", "datatype_with_no_finite_value_is_refused",
        "constructor_said_twice_is_refused")]
    axioms += ["", "-- Each row of the rule table, by hand and then as data"]
    axioms += [f"#print axioms Checker.{camel(r['name'])}_is_sound" for r in hand]
    axioms += [f"#print axioms Checker.Rows.{camel(r['name'])}_valid" for r in data]
    axioms += ["", "-- Real cvc5 proofs, as the gate translates them, that both checkers accepted"]
    axioms += [f"#print axioms Checker.Replay.{module(q)}.accepted" for q in accepted]
    axioms += ["", "-- An agent's proofs both accepted"]
    axioms += [f"#print axioms Checker.Replay.Agent{module(q)}.accepted" for q in agents]
    axioms += ["", "-- Two of them, said in plain Lean",
               "#print axioms Checker.Replay.CounterStaysInBound.counter_stays_in_bound",
               "#print axioms Checker.Replay.UniqueOwnerAnyNumberOfRecords."
               "unique_owner_for_any_number_of_records", ""]
    (out_dir / "Axioms.lean").write_text("\n".join(axioms))
    print(f"{len(rows)} rows: {len(data)} as data, {len(hand)} by hand")


if __name__ == "__main__":
    main()
