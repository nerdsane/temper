#!/bin/bash
# Builds every proof and keeps what the theorems rest on in axioms.out. Fails on a sorry, an extra
# axiom or a stale generated file. It finds Lean by LEAN_BIN, or on PATH, and runs in a memory-limited
# scope as the gate's checks do, because the gate has no command for it yet.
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
translate/regenerate.sh "$tmp/generated"
for f in "$tmp"/generated/*; do
  cmp -s "$f" "Replay/$(basename "$f")" || { echo "Replay/$(basename "$f") is stale" >&2; exit 1; }
done

table=../../../crates/temper-check/src/checker/table.rs
if [ -f "$table" ]; then
  python3 -I translate/rows_from_table.py "$table" "$tmp/rows" > /dev/null
  for f in Checker/Rules/Rows.lean Checker/RuleTable.lean Axioms.lean; do
    cmp -s "$tmp/rows/$f" "$f" || { echo "$f is stale against the Rust table" >&2; exit 1; }
  done
else
  echo "the Rust rule table is not on this tree, so the rows are as last generated"
fi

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
