#!/usr/bin/env bash
# Stage demo: Self-Fixing Loop v8 (missing guard caught) -> v9 (all 8 rules proved by Temper's Rust
# checker and independently re-checked by stock Lean 4's kernel, 0 sorry, standard axioms only).
#
# Usage:
#   proofs/lean/link/demo-self-fixing-lean.sh
#
# Optional overrides:
#   PROOF_GATE=<path>   Pre-built release `proof-gate` binary
#   CVC5=<path>         Path to cvc5 binary
#   LEAN_BIN=<dir>      Directory containing `lake` and `lean` (defaults to ~/.elan/bin if on disk)
#   DEMO_CACHE=<dir>    Parent folder for the script's scratch cache (self-fixing-lean) of pre-built Link .olean files
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
v8="$here/demo/self-fixing-v8-buggy.qnt"
v9="$here/demo/self-fixing-v9-fixed.qnt"

if [ -n "${LEAN_BIN:-}" ]; then
  export PATH="$LEAN_BIN:$PATH"
elif [ -d "$HOME/.elan/bin" ]; then
  export PATH="$HOME/.elan/bin:$PATH"
fi

find_cvc5() {
  if [ -n "${CVC5:-}" ] && [ -x "$CVC5" ]; then
    echo "$CVC5"
    return 0
  fi
  for candidate in \
    "$(command -v cvc5 2>/dev/null || true)" \
    "$HOME/opt/bin/cvc5" \
    "$HOME/opt/solvers/cvc5"
  do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
      echo "$candidate"
      return 0
    fi
  done
  echo "error: cvc5 not found (set CVC5=/path/to/cvc5)" >&2
  exit 1
}

cvc5_bin="$(find_cvc5)"
command -v lake >/dev/null 2>&1 || { echo "error: lake not found (set LEAN_BIN=/path/to/elan/bin)" >&2; exit 1; }

if [ -n "${PROOF_GATE:-}" ] && [ -x "$PROOF_GATE" ]; then
  gate="$PROOF_GATE"
else
  target_dir="${CARGO_TARGET_DIR:-$repo/target}"
  gate="$target_dir/release/proof-gate"
  if [ ! -x "$gate" ]; then
    echo "Building release proof-gate..."
    (cd "$repo" && CARGO_TARGET_DIR="$target_dir" cargo build --locked --release -p temper-lean --bin proof-gate)
  fi
fi

cache="${DEMO_CACHE:-${TMPDIR:-/tmp}/temper-lean-demo-cache}/self-fixing-lean"
lean_link="$cache/proofs/lean/link"
if [ ! -f "$lean_link/.built-stamp" ]; then
  echo "Preparing warm Lean Link cache in $cache (one-time build)..."
  rm -rf -- "$cache"
  mkdir -p "$cache/proofs/lean"
  for pkg in checker translation link; do
    (cd "$here/.." && tar --exclude=.lake --exclude=demo -cf - "$pkg") | tar -xf - -C "$cache/proofs/lean"
  done
  (cd "$lean_link" && lake build Link)
  date -u > "$lean_link/.built-stamp"
fi

now_ms() {
  python3 -c 'import time; print(int(time.monotonic() * 1000))'
}

fmt_s() {
  python3 -c "print(f'{($2 - $1) / 1000:.2f}s')"
}

out_v8="$lean_link/SelfFixingV8Buggy.lean"
out_v9="$lean_link/SelfFixingV9Fixed.lean"
rm -f "$out_v8" "$out_v9"

echo "========================================================================"
echo "Temper V2 -> Lean 4 Live Verification Demo (Self-Fixing Loop v8 -> v9)"
echo "========================================================================"
echo
echo "--- The 1-line fix between v8 (buggy) and v9 (fixed) ---"
diff -u "$v8" "$v9" || true
echo

echo "--- Step 1: Buggy v8 (missing guard in still_over) ---"
t0="$(now_ms)"
set +e
v8_out="$("$gate" export-lean "$v8" --out "$out_v8" --cvc5 "$cvc5_bin" --name SelfFixingV8Buggy 2>&1)"
v8_code=$?
set -e
t1="$(now_ms)"
echo "$v8_out"
if ! printf '%s\n' "$v8_out" | grep -q 'COUNTEREXAMPLE on action [A-Za-z_]*\.still_over'; then
  echo "ERROR: expected v8 to report COUNTEREXAMPLE on action <Record>.still_over (exit=$v8_code)" >&2
  exit 1
fi
v8_time="$(fmt_s "$t0" "$t1")"
echo "=> Step 1 result: BUGGY v8 CAUGHT in $v8_time"
echo

echo "--- Step 2: Fixed v9 (Temper Rust checker + Lean 4 certificate export) ---"
t2="$(now_ms)"
v9_out="$("$gate" export-lean "$v9" --out "$out_v9" --cvc5 "$cvc5_bin" --name SelfFixingV9Fixed 2>&1)"
t3="$(now_ms)"
echo "$v9_out"
v9_rust_time="$(fmt_s "$t2" "$t3")"
cert_lines="$(wc -l < "$out_v9" | tr -d ' ')"
echo "=> Step 2 result: ALL 8 RULES PROVED & CHECKED BY RUST in $v9_rust_time ($cert_lines lines emitted -> $out_v9)"
echo

echo "--- Step 3: Independent re-check by stock Lean 4 kernel ---"
if grep -nE '\b(sorry|admit|native_decide|axiom|unsafe|implemented_by|extern)\b' "$out_v9" | grep -v 'print axioms'; then
  echo "ERROR: forbidden Lean construct found in generated certificate" >&2
  exit 1
fi
t4="$(now_ms)"
axioms_out="$(cd "$lean_link" && lake env lean "$out_v9" 2>&1)"
t5="$(now_ms)"
echo "$axioms_out"
lean_time="$(fmt_s "$t4" "$t5")"

axiom_sets="$(printf '%s\n' "$axioms_out" | tr -s ' \n' ' ' | grep -oE 'depends on axioms: \[[^]]*\]' | sed 's/.*: //' | sort -u)"
if printf '%s\n' "$axiom_sets" | grep -qvE '^\[(propext|Classical\.choice|Quot\.sound)(, (propext|Classical\.choice|Quot\.sound))*\]$'; then
  echo "ERROR: theorem depends on non-standard axioms:" >&2
  echo "$axiom_sets" >&2
  exit 1
fi
theorem_count="$(printf '%s\n' "$axioms_out" | grep -c 'depends on axioms:')"
echo "=> Step 3 result: LEAN 4 KERNEL VERIFIED $theorem_count THEOREMS in $lean_time (0 sorry, standard axioms only)"
echo
echo "========================================================================"
echo "Summary:"
echo "  1. Buggy v8 rejected (COUNTEREXAMPLE on still_over): $v8_time"
echo "  2. Fixed v9 proved + Rust-checked (8 rules):         $v9_rust_time"
echo "  3. Stock Lean 4 kernel re-check ($theorem_count theorems):        $lean_time"
echo "========================================================================"
