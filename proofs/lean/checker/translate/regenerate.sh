#!/bin/bash
# Writes <Question>.lean from each proof in census/proofs, and Proofs.lean to import them, into the
# given directory, which is Replay/ unless another is named.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-Replay}"
mkdir -p "$out"
imports=""
for q in census/questions/*.smt2; do
  b=$(basename "$q" .smt2)
  module=$(python3 -c "print(''.join(w.capitalize() for w in '$b'.split('_')))")
  python3 -I translate/cpc_to_lean.py "$q" "census/proofs/$b.proof" "$module" > "$out/$module.lean"
  imports+="import Replay.$module"$'\n'
done
printf '%s' "$imports" > "$out/Proofs.lean"
