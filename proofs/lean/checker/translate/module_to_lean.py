#!/usr/bin/env python3
"""Writes what `proof-gate export-module` kept of a Verus module into one Lean file over Lean's checker: for each
query, its question and the proof the Rust checker accepted, as both.py writes every accepted proof, with the theorem
that the question's facts, and so the verification condition they weaken, have no model.

usage: module_to_lean.py <directory export-module wrote> <out.lean>
"""
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from both import ROOT, accepted_module, module_name  # noqa: E402
from rows_from_table import read_rows  # noqa: E402

directory, out = Path(sys.argv[1]), Path(sys.argv[2])
rule_names = {row["name"] for row in read_rows(ROOT / "crates/temper-check/src/checker/table.rs")}
parts = ["import Checker.Proof", ""]
questions = sorted(directory.glob("*.smt2"))
if not questions:
    raise SystemExit(f"{directory}: no question")
for question in questions:
    proof = question.with_suffix(".proof")
    if not proof.exists():
        raise SystemExit(f"{question.stem}: no proof the Rust checker accepted")
    module = module_name(question.stem)
    text = accepted_module(question.stem, module, question.read_text(), proof.read_text(), rule_names)
    parts.append(text.split("\n", 1)[1])
    parts.append(f"""namespace Checker.Replay.{module}

/-- No values of the question's symbols make all its facts true, so the verification condition, which implies them,
has no model either: what Verus asked of this query holds. -/
theorem verification_condition_holds : Refuted signature facts :=
  accepted_proof_refutes_the_facts (known := []) (by simp) accepted

#print axioms verification_condition_holds

end Checker.Replay.{module}
""")
out.write_text("\n".join(parts))
print(f"{out}: {len(questions)} queries")
