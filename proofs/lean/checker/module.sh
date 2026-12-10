#!/bin/bash
# What Verus proved of a module, checked by Lean's kernel through the same checker as every stored proof (C-12):
#   1. `proof-gate export-module` has Verus prove the module's proof file with cvc5, makes each query it logged a
#      question (crates/temper-admission/src/verus_vc.rs), and needs the Rust checker to accept cvc5's translated proof
#      of each;
#   2. translate/module_to_lean.py writes them over Lean's checker, with `verification_condition_holds` for each;
#   3. Lean builds that file, which may use no sorry and rest on no more than Lean's three standard axioms.
#
#   module.sh <proof.rs> <out.lean>
#
# VERUS and CVC5 name the tools, or they are found on PATH; LEAN_BIN is read as check.sh reads it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
[ $# -eq 2 ] || { echo "usage: module.sh <proof.rs> <out.lean>" >&2; exit 2; }
proof=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
out=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
if [ -n "${LEAN_BIN:-}" ]; then export PATH="$LEAN_BIN:$PATH"; fi
verus=$(command -v "${VERUS:-verus}") || { echo "no verus: set VERUS" >&2; exit 2; }
cvc5=$(command -v "${CVC5:-cvc5}") || { echo "no cvc5: set CVC5" >&2; exit 2; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(cd "$here/../../.." && cargo build -q --locked -p temper-admission --bin proof-gate)
gate="${CARGO_TARGET_DIR:-$here/../../../target}/debug/proof-gate"
"$gate" export-module "$proof" --out "$work/module" --verus "$verus" --cvc5 "$cvc5"
python3 -I "$here/translate/module_to_lean.py" "$work/module" "$out"

if grep -nE '\b(sorry|admit|native_decide|axiom|unsafe|implemented_by|extern)\b' "$out" | grep -v 'print axioms'; then
  echo "a proof may not use these" >&2
  exit 1
fi
cd "$here"
lake build Checker
lake env lean "$out" > "$work/axioms.out"
flat=$(tr -s ' \n' ' ' < "$work/axioms.out")
sets=$(grep -oE 'depends on axioms: \[[^]]*\]' <<< "$flat" | sed 's/.*: //' | sort -u)
if grep -vE '^\[(propext|Classical\.choice|Quot\.sound)(, (propext|Classical\.choice|Quot\.sound))*\]$' <<< "$sets"; then
  echo "a theorem rests on more than Lean's three standard axioms" >&2
  exit 1
fi
wanted=$(grep -c '^#print axioms' "$out")
got=$(grep -oE "(depends on axioms|does not depend on any axioms)" <<< "$flat" | wc -l | tr -d ' ')
[ "$wanted" -gt 0 ] && [ "$wanted" = "$got" ] || { echo "$wanted theorems asked about, $got answers" >&2; exit 1; }
grep -oE "'[^']*verification_condition_holds' depends on axioms: \[[^]]*\]" <<< "$flat"
echo "$got verification conditions of $1 hold, by Lean's kernel, on no more than propext, Classical.choice and Quot.sound"
