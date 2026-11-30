#!/usr/bin/env bash
# check_all.sh [sizes|rules|big]: each size in full; each rule removed, where it matters; the bigger sizes. One line
# per run, its results as the model's log line gives them, which RESULTS.md is built from. A search the time limit
# stops is no result, and its line says so. Set BIN to a built binary, or this builds one.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
if [ -z "${BIN:-}" ]; then
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.local/state/kernel-models/target/index-chain}"
  (cd "$here" && nice -n 10 cargo build --release --offline --locked -q) || exit 1
  BIN="$CARGO_TARGET_DIR/release/index-chain-model"
fi
ulimit -v 7000000
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

run() {
  : > "$log"
  SM_LOG="$log" SM_CMD="check $*" timeout 1200 nice -n 10 "$BIN" check "$@" --threads=4 > "$log.out" 2>&1
  code=$?
  if [ -s "$log" ]; then cut -d'|' -f2-5 "$log"; else echo "check $* | stopped with exit $code: no result"; fi
  rm -f "$log.out"
}

what="${1:-sizes}"
if [ "$what" = sizes ]; then
  for size in group actors due heads deploy chain; do run "--size=$size"; done
fi
if [ "$what" = rules ]; then
  while read -r size rule; do run "--size=$size" "--without=$rule"; done <<'RULES'
group G-CONFIRMED
group G-ORDER
group G-POSITION
group G-TOMBSTONE
due G-NEWEST
group G-FRESH
group G-FRESH-MERGES
group G-OUTCOME-NO-FEED
due G-OWN-WAKE
heads G-HEAD-MOVED
group G-READ-GATE
actors G-PER-ACTOR
deploy G-MAP
deploy G-FILL
chain G-CHAIN-PREV
heads G-ANCHOR-ALL
chain G-PREV-IN-READ
chain G-SEALED-CHAIN
RULES
fi
if [ "$what" = big ]; then
  run --size=full
  run --size=group --set LOSSES=2 --set UNKNOWNS=2
  run --size=due --set UNKNOWNS=2
  run --size=heads --set UNKNOWNS=2
fi
