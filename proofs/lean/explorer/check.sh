#!/usr/bin/env bash
# Checks these proofs from nothing: the pinned Lean, no shortcuts in the source, a clean build with
# warnings as errors, Lean's three standard axioms and no others, and every planted bug caught.
#
#   ./check.sh            fails if the axioms or the plants differ from what is kept here
#   ./check.sh --update   writes them to AXIOMS.txt and plants/RESULTS.txt instead
#
# `lake` and `lean` must be on PATH. Runs in a memory-limited systemd scope where scopes work.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
update=${1:-}

if [ -z "${LEAN_EXPLORER_IN_BOX:-}" ] &&
  systemd-run --user --scope --quiet --collect -- true >/dev/null 2>&1; then
  export LEAN_EXPLORER_IN_BOX=1
  exec systemd-run --user --scope --quiet --collect \
    --property=MemoryMax="${TEMPER_V2_MEM:-16G}" --property=MemorySwapMax=0 -- "$here/check.sh" "$@"
fi

want=$(sed 's/.*:v//' lean-toolchain)
case "$(lean --version)" in
  *"version $want,"*) echo "lean $want, as lean-toolchain pins" ;;
  *) echo "FAIL: lean-toolchain pins $want, and lean is: $(lean --version)" && exit 1 ;;
esac

# Each of these could hide a claim from the kernel. They don't appear even in comments.
if grep -rnwE 'sorry|admit|axiom|native_decide|ofReduceBool|implemented_by|extern|unsafe|partial|opaque' \
  Explorer Explorer.lean; then
  echo "FAIL: a word above could hide an unproved claim"
  exit 1
fi
echo "no sorry, no axiom, no compiled evaluation in the source"

rm -rf ../../../target/lean-explorer
lake build --wfail
echo "clean build, no warnings"

axioms=$(mktemp)
results=$(mktemp)
trap 'rm -f "$axioms" "$results"' EXIT

# A long line of axioms comes wrapped: put each theorem back on one line.
lake env lean PrintAxioms.lean |
  awk '/^\047/ && NR > 1 { print line; line = "" } { line = line $0 } END { print line }' >"$axioms"
if grep -vE "does not depend on any axioms$|depends on axioms: \[((propext|Classical\.choice|Quot\.sound)(, )?)+\]$" "$axioms"; then
  echo "FAIL: a theorem above rests on something beyond Lean's three standard axioms"
  exit 1
fi
echo "$(wc -l <"$axioms") theorems rest on Lean's three standard axioms at most"

status=0
plants/run.sh >"$results" || status=$?
tail -1 "$results"
if [ "$status" -ne 0 ]; then
  grep 'NOT CAUGHT' "$results" || true
  echo "FAIL: a plant was not caught"
  exit 1
fi

if [ "$update" = "--update" ]; then
  cp "$axioms" AXIOMS.txt
  cp "$results" plants/RESULTS.txt
  echo "updated AXIOMS.txt and plants/RESULTS.txt"
else
  diff AXIOMS.txt "$axioms" || { echo "FAIL: AXIOMS.txt differs"; exit 1; }
  diff plants/RESULTS.txt "$results" || { echo "FAIL: plants/RESULTS.txt differs"; exit 1; }
fi
echo "all checked"
