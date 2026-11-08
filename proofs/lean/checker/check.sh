#!/bin/bash
# Builds every proof, keeps what the theorems rest on in axioms.out, and runs every stored proof through
# both checkers. Fails on a sorry, an extra axiom, a stale generated file, or a disagreement between the
# checkers. It finds Lean by LEAN_BIN, or on PATH, and runs in a memory-limited scope as the gate's checks
# do, because the gate has no command for it yet.
set -euo pipefail
cd "$(dirname "$0")"
if [ -n "${LEAN_BIN:-}" ]; then export PATH="$LEAN_BIN:$PATH"; fi
[ "$(lean --version | grep -o 'version [0-9.]*')" = "version $(sed 's/.*:v//' lean-toolchain)" ] ||
  { echo "lean is not the version lean-toolchain pins" >&2; exit 2; }
box=()
if systemd-run --user --scope --quiet --collect -- true 2>/dev/null; then
  box=(systemd-run --user --scope --quiet --collect "--property=MemoryMax=${TEMPER_V2_MEM:-16G}"
    --property=MemorySwapMax=0 --)
fi

if grep -rnE '\b(sorry|admit|native_decide|axiom|unsafe|implemented_by|extern)\b' \
    --include="*.lean" Checker Replay Checker.lean Replay.lean | grep -v 'print axioms'; then
  echo "a proof may not use these" >&2
  exit 1
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

python3 -I translate/rows_from_table.py ../../../crates/temper-check/src/checker/table.rs "$tmp/rows" > /dev/null
for f in Checker/Rules/Rows.lean Checker/RuleTable.lean Axioms.lean; do
  cmp -s "$tmp/rows/$f" "$f" || { echo "$f is stale against the Rust table" >&2; exit 1; }
done

# Every stored proof through both: what the Rust checker says now is written into Lean's, and Lean's build
# must agree. If the Rust verdict on any proof or case has moved, what this writes differs.
"${box[@]}" cargo build -q --locked -p temper-admission --bin proof-gate
python3 -I translate/both.py "${CARGO_TARGET_DIR:-../../../target}/debug/proof-gate" "$tmp/both" > /dev/null
for f in "$tmp"/both/Replay/*; do
  cmp -s "$f" "Replay/$(basename "$f")" || { echo "Replay/$(basename "$f") is stale: a checker's verdict moved" >&2; exit 1; }
done
cmp -s "$tmp/both/both.out" both.out || { echo "both.out is stale" >&2; exit 1; }

"${box[@]}" lake build Checker Replay
"${box[@]}" lake env lean Axioms.lean > axioms.out
# Lean wraps a long list over several lines, so read the output as one line.
flat=$(tr -s ' \n' ' ' < axioms.out)
sets=$(grep -oE 'depends on axioms: \[[^]]*\]' <<< "$flat" | sed 's/.*: //' | sort -u)
if grep -vE '^\[(propext|Classical\.choice|Quot\.sound)(, (propext|Classical\.choice|Quot\.sound))*\]$' <<< "$sets"; then
  echo "a theorem rests on more than Lean's three standard axioms" >&2
  exit 1
fi
wanted=$(grep -c '^#print axioms' Axioms.lean)
got=$(grep -oE "(depends on axioms|does not depend on any axioms)" <<< "$flat" | wc -l)
[ "$wanted" = "$got" ] || { echo "$wanted theorems asked about, $got answers" >&2; exit 1; }
echo "$got theorems, each resting on no more than propext, Classical.choice and Quot.sound"
echo "$(grep -c '^accepted' both.out) proofs accepted by both checkers, $(grep -c '^refused' both.out) refused by both, $(grep -cE '^(ok|no) ' both.out) step cases, $(grep -c '^whole ' both.out) whole proofs, $(grep -c '^signature ' both.out) signatures"
