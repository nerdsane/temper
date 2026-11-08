#!/usr/bin/env bash
# Checks the translation proof in a scratch copy, inside a memory-limited box, so the tree stays as
# it is unless --keep is given.
#
#   ./check.sh           build, banned words, axioms, kernel replay and every planted bug
#   ./check.sh --proof   the same without the planted bugs
#   ./check.sh --keep    the whole check, and rewrite AXIOMS.txt and plants/RESULTS.txt from this run
#
# Lean must be on PATH, or in LEAN_BIN. Its version must match lean-toolchain.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
mode=${1:-all}
case "$mode" in all | --proof | --keep) ;; *) echo "usage: $0 [--proof | --keep]" >&2; exit 2 ;; esac

# The same box the gate's checks run in: a spike kills this job and nothing else.
if [[ -z ${TRANSLATION_CHECK_BOXED:-} ]] &&
  systemd-run --user --scope --quiet --collect -- true 2>/dev/null; then
  export TRANSLATION_CHECK_BOXED=1
  exec systemd-run --user --scope --quiet --collect \
    "--property=MemoryMax=${TEMPER_V2_MEM:-16G}" --property=MemorySwapMax=0 -- "$0" "$@"
fi

[[ -n ${LEAN_BIN:-} ]] && export PATH="$LEAN_BIN:$PATH"
want=$(sed 's/.*:v//' "$here/lean-toolchain")
got=$(lean --version | sed -E 's/^Lean \(version ([^,]+),.*/\1/')
if [[ $got != "$want" ]]; then
  echo "lean-toolchain pins $want but lean is $got" >&2
  exit 2
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/lean-translation.XXXXXX")
trap 'rm -rf "$work"' EXIT
clean=$work/clean
mkdir -p "$clean"
(cd "$here" && tar --exclude=.lake -cf - .) | tar -xf - -C "$clean"

fail() {
  echo "FAILED: $1" >&2
  exit 1
}

echo "lean $got"
cd "$clean"

# The proof builds, with no warning left in it.
lake build --wfail >"$work/build.log" 2>&1 || {
  cat "$work/build.log" >&2
  fail "the proof does not build"
}
echo "build: ok"

# Nothing that would let a proof skip its work, in the proof or in the witnesses.
if grep -nE '\b(sorry|admit|native_decide|unsafe|partial|opaque|implemented_by|extern)\b|^[[:space:]]*axiom\b' \
  $(find Translation plants/Witness Translation.lean Axioms.lean -name '*.lean'); then
  fail "a banned word is in the proof"
fi
echo "banned words: none"

# Only Lean's three standard axioms. The kept output must match this run's.
lake env lean Axioms.lean >"$work/AXIOMS.txt" 2>&1 || {
  cat "$work/AXIOMS.txt" >&2
  fail "the axiom report does not build"
}
theorems=$(grep -c '^#print axioms' Axioms.lean)
reported=$(grep -cE "^'[^']+' (depends on axioms|does not depend on any axioms)" "$work/AXIOMS.txt")
[[ $theorems == "$reported" ]] || fail "$theorems theorems but $reported axiom reports"
others=$(tr -d '\n' <"$work/AXIOMS.txt" | grep -oE "\[[^]]*\]" | tr -d '[] ' | tr ',' '\n' |
  grep -vE '^(propext|Classical\.choice|Quot\.sound)$' || true)
[[ -z $others ]] || fail "axioms beyond the standard three: $others"
if [[ $mode != --keep ]] && ! diff "$work/AXIOMS.txt" AXIOMS.txt >&2; then
  fail "AXIOMS.txt is not this run's output"
fi
echo "axioms: only the standard three, on all $theorems main theorems"

# Lean's kernel checks every declaration of every module again from the built files.
modules=$(find Translation -name '*.lean' | sed -e 's/\.lean$//' -e 's#/#.#g' | sort)
lake env leanchecker $modules >"$work/replay.log" 2>&1 || {
  cat "$work/replay.log" >&2
  fail "the kernel replay refused something"
}
echo "kernel replay: ok"

if [[ $mode == --proof ]]; then
  echo "proof checked; planted bugs not run"
  exit 0
fi

# Each planted bug must break what PLANTS.txt says. A witness then shows no other proof could exist.
results=$work/results
mkdir -p "$results"
# Where a build broke: its first error in the order Translation.lean imports the modules. A parallel
# build prints in whatever order its jobs end, so which error it printed first means nothing.
import_order=$(sed -n 's#^import Translation\.\(.*\)$#Translation/\1.lean#p' Translation.lean)
first_error() {
  local module
  for module in $import_order; do
    grep -oE "error: $module:[0-9]+" "$1" | sed 's/error: //' | sort -t: -k2,2n | head -1 | grep . && return 0
  done
  return 0
}

# One planted bug, in a copy of its own. It leaves one line in $results only if the bug did what it must.
run_plant() {
  local name=$1 kind=$2 witness=$3 tree=$work/plant-$1 log=$work/$1.log
  cp -a "$clean" "$tree"
  cd "$tree"
  patch -p1 --quiet <"plants/$name.patch" || fail "$name: the patch does not apply"
  lake build Translation.Questions >"$log" 2>&1 || {
    cat "$log" >&2
    fail "$name: the bug's own definitions do not build, so this is no test of the proof"
  }
  local broke others source
  case "$kind" in
    refutes)
      if lake build Translation.Main >"$log" 2>&1; then
        fail "$name: the proof still builds with this bug in it"
      fi
      broke=$(first_error "$log")
      case "$broke" in
        Translation/Ir.lean* | Translation/Meaning.lean* | Translation/Logic.lean* | Translation/Questions.lean* | "")
          fail "$name: no proof broke (first error: ${broke:-none})" ;;
      esac
      lake build "$witness" >"$log" 2>&1 || {
        cat "$log" >&2
        fail "$name: the witness does not build under this bug"
      }
      source=plants/${witness//.//}.lean
      lake env lean "$source" >"$log" 2>&1 || {
        cat "$log" >&2
        fail "$name: the witness does not check"
      }
      others=$(tr -d '\n' <"$log" | grep -oE "\[[^]]*\]" | tr -d '[] ' | tr ',' '\n' |
        grep -vE '^(propext|Classical\.choice|Quot\.sound)$' || true)
      [[ -z $others ]] || fail "$name: the witness rests on $others"
      printf '%-38s proof breaks at %-40s refuted by %s\n' "$name" "$broke" "$witness" >"$results/$name"
      ;;
    real-runs)
      if lake build Translation.RealRuns >"$log" 2>&1; then
        fail "$name: the real runs still build, so nothing notices this bug"
      fi
      broke=$(first_error "$log")
      case "$broke" in
        Translation/RealRuns.lean* | Translation/Concrete.lean*) ;;
        *) fail "$name: the real runs did not break where expected (first error: ${broke:-none})" ;;
      esac
      printf '%-38s the real runs break at %s\n' "$name" "$broke" >"$results/$name"
      ;;
    survives)
      lake build Translation.Main Translation.Example >"$log" 2>&1 || {
        cat "$log" >&2
        fail "$name: this is kept as what the proof cannot catch, and now it breaks: move it"
      }
      printf '%-38s not caught: the meaning and the translation agree on the same mistake\n' "$name" >"$results/$name"
      ;;
    *) fail "$name: unknown kind $kind" ;;
  esac
  cd "$clean"
  rm -rf "$tree"
}

# Four at a time. A bug's copy shares nothing with another's, so the order they end in changes nothing.
running=0
while read -r name kind witness; do
  [[ -z $name || $name == \#* ]] && continue
  (run_plant "$name" "$kind" "$witness") &
  running=$((running + 1))
  if ((running >= 4)); then
    wait -n || true
    running=$((running - 1))
  fi
done <"$here/plants/PLANTS.txt"
wait

: >"$work/RESULTS.txt"
caught=0
survived=0
while read -r name kind witness; do
  [[ -z $name || $name == \#* ]] && continue
  [[ -f $results/$name ]] || fail "$name: this planted bug did not do what it must (see above)"
  cat "$results/$name" >>"$work/RESULTS.txt"
  if [[ $kind == survives ]]; then
    survived=$((survived + 1))
    echo "plant $name: survives, as it should"
  else
    caught=$((caught + 1))
    echo "plant $name: caught"
  fi
done <"$here/plants/PLANTS.txt"

# Each witness is about its bug: on the clean tree it must not build, as the main theorem says.
cd "$clean"
while read -r name kind witness; do
  [[ $kind == refutes ]] || continue
  if lake build "$witness" >"$work/witness.log" 2>&1; then
    fail "$name: the witness builds on the clean tree"
  fi
done <"$here/plants/PLANTS.txt"
echo "witnesses on the clean tree: all refuse to build"

if [[ $mode == --keep ]]; then
  cp "$work/AXIOMS.txt" "$here/AXIOMS.txt"
  cp "$work/RESULTS.txt" "$here/plants/RESULTS.txt"
  echo "kept AXIOMS.txt and plants/RESULTS.txt"
elif ! diff "$work/RESULTS.txt" "$here/plants/RESULTS.txt" >&2; then
  fail "plants/RESULTS.txt is not this run's output"
fi
echo "$caught planted bugs caught, and $survived kept as what this proof cannot catch"
