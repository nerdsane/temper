#!/usr/bin/env bash
# run.sh check [MOVES] [THREADS] | races [MOVES] [RULE]: builds offline, then runs the model at nice 5 with at
# most 12G of memory, no swap and 30 minutes. Build output goes to ~/.local/state/kernel-models, not here.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${SM_STATE:-$HOME/.local/state/kernel-models}/target/isolation"
cd "$here" || exit 1
nice -n 5 cargo build --release --offline -q || exit 1
exec systemd-run --user --scope -q -p MemoryMax=12G -p MemorySwapMax=0 -- \
  nice -n 5 timeout 1800 "$CARGO_TARGET_DIR/release/isolation-model" "$@"
