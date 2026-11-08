#!/bin/bash
# Builds the link between the proof checker's proof and the translation's, in a scratch copy, in a
# memory-limited scope, and keeps what its theorems rest on in axioms.out. Lean is found by LEAN_BIN, or on
# PATH. It leaves nothing behind in the tree but that file.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
if [ -n "${LEAN_BIN:-}" ]; then export PATH="$LEAN_BIN:$PATH"; fi
box=()
if systemd-run --user --scope --quiet --collect -- true 2>/dev/null; then
  box=(systemd-run --user --scope --quiet --collect "--property=MemoryMax=${TEMPER_V2_MEM:-16G}"
    --property=MemorySwapMax=0 --)
fi
if grep -rnE '\b(sorry|admit|native_decide|axiom|unsafe|implemented_by|extern)\b' \
    --include="*.lean" "$here/Link" "$here/Link.lean" | grep -v 'print axioms'; then
  echo "a proof may not use these" >&2
  exit 1
fi
work=$(mktemp -d "${TMPDIR:-/tmp}/lean-link.XXXXXX")
trap 'rm -rf "$work"' EXIT
# The Rust checker judges each stored proof here, and what it reads must be what is stored.
(cd "$here/../../.." && "${box[@]}" cargo build -q --locked -p temper-admission --bin proof-gate)
gate="${CARGO_TARGET_DIR:-$here/../../../target}/debug/proof-gate"
python3 -I "$here/billing.py" "$gate" "$work/Billing.lean"
cmp -s "$work/Billing.lean" "$here/Link/Billing.lean" || { echo "Link/Billing.lean is stale" >&2; exit 1; }
mkdir -p "$work/proofs/lean"
for package in checker translation link; do
  (cd "$here/.." && tar --exclude=.lake -cf - "$package") | tar -xf - -C "$work/proofs/lean"
done
cd "$work/proofs/lean/link"
"${box[@]}" lake build Link Translation.Example
mkdir -p "$work/printed"
"${box[@]}" lake env lean --run Link/PrintQuestions.lean "$work/printed"
for f in "$work"/printed/*; do
  cmp -s "$f" "$here/billing/$(basename "$f")" || { echo "billing/$(basename "$f") is stale" >&2; exit 1; }
done
"${box[@]}" lake env lean Axioms.lean > axioms.out
cp axioms.out "$here/axioms.out"
flat=$(tr -s ' \n' ' ' < axioms.out)
sets=$(grep -oE 'depends on axioms: \[[^]]*\]' <<< "$flat" | sed 's/.*: //' | sort -u)
if grep -vE '^\[(propext|Classical\.choice|Quot\.sound)(, (propext|Classical\.choice|Quot\.sound))*\]$' <<< "$sets"; then
  echo "a theorem rests on more than Lean's three standard axioms" >&2
  exit 1
fi
echo "$(grep -c 'depends on axioms' <<< "$(tr -s ' \n' ' ' < axioms.out | sed 's/depends on axioms/\n&/g')") theorems, each resting on no more than propext, Classical.choice and Quot.sound"
