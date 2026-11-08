#!/usr/bin/env bash
# run.sh <model> <checker arguments>: one checker run of the small model in ./<model>/.
# At most 4 threads, 7G of memory and no swap, 20 minutes, in one of 3 slots shared by
# every small model, so their runs together stay near 21G. The binary appends its own
# line to <model>/runs.log; a run the timeout or the memory cap stops gets its line here.
# Slots and build output live in $SM_STATE (default ~/.local/state/kernel-models), so every
# copy of this script shares the same 3 slots and the model folders stay free of target/.
set -u
small="$(cd "$(dirname "$0")" && pwd)"
model="$1"; shift
dir="$small/$model"
export PATH="$HOME/.cargo/bin:$PATH"
state="${SM_STATE:-$HOME/.local/state/kernel-models}"; mkdir -p "$state"
export CARGO_TARGET_DIR="$state/target/$model"
cd "$dir" || exit 1
cargo build --release --offline -q || exit 1
bin="$CARGO_TARGET_DIR/release/$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)"
case " $* " in *" --threads="*) ;; *) set -- "$@" --threads=4 ;; esac
while :; do
  for i in 1 2 3; do
    exec {fd}>"$state/.slot$i"
    if flock -n "$fd"; then break 2; fi
    exec {fd}>&-
  done
  sleep 5
done
export SM_CMD="run.sh $model $*" SM_LOG="$dir/runs.log"
out=$(mktemp); start=$(date +%s)
systemd-run --user --scope -q -p MemoryMax=7G -p MemorySwapMax=0 -- timeout 1200 "$bin" "$@" 2>&1 | tee "$out"
code=${PIPESTATUS[0]}
if [ "$code" -ne 0 ]; then
  last=$(grep -oE '[0-9]+ (unique|visited)' "$out" | tail -1)
  printf '%s | %s | stopped with exit %s (124: the 20-minute timeout; 137: the memory cap): no result | states > %s | %s s | no label: incomplete run\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$SM_CMD" "$code" "${last:-unknown}" "$(( $(date +%s) - start ))" >> "$SM_LOG"
fi
rm -f "$out"
exit "$code"
