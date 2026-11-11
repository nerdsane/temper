#!/usr/bin/env bash
# results.sh gate | sizes | held | calibrate: builds this model into its own target and runs one family of checks, one after
# another, each with a 20-minute timeout and a 10G address-space cap. `../run.sh`'s systemd scope needs a user bus, which
# the workspaces don't have. Each run's whole output goes to $OUT (default /tmp/barrier-on-host-asks-held-out), its line to
# runs.log, and a summary to stdout. A stopped search is no result.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/barrier-on-host-asks-held-target}"
cd "$here" || exit 1
cargo build --release --offline --locked -q || exit 1
bin="$CARGO_TARGET_DIR/release/barrier-on-host-asks-held-model"
out="${OUT:-/tmp/barrier-on-host-asks-held-out}"
mkdir -p "$out"
export SM_LOG="$here/runs.log"
one() {
  local name="$1"
  shift
  (ulimit -v 10000000; SM_CMD="results.sh $name: $*" timeout 1200 "$bin" "$@") > "$out/$name.txt" 2>&1
  local code=$?
  echo "=== $name: $* (exit $code)"
  grep -E '^states:|^  [a-z_]+ +(holds|FAILS|no result|reached|NOT REACHED)|^every_run_ends|races, |^  without it|^  as required|^  NOT AS REQUIRED|^[a-z_]+ \(|STOPPED|^label:' "$out/$name.txt" | sed -E 's/ {2,}/ /g'
}
case "${1:-}" in
  gate)
    one default check --size=default
    one cycles cycles --size=default
    one races races
    ;;
  sizes)
    one base check --size=base --mode=dfs --time=900
    one crash check --size=base-spare --mode=dfs --time=900
    one two check --size=default-two-nohandoff --mode=dfs --time=900
    one n3 check --size=base-n3-nocrash --mode=dfs --time=900
    one g check --size=base-g-nocrash --mode=dfs --time=900
    one slow check --size=race-slow-nomove --mode=dfs --time=900
    ;;
  held)
    # barrier-on-host-asks-held: each size RESULTS.md lists, run to its end.
    one race check --size=race --mode=dfs
    one base check --size=base --mode=dfs
    one race-join check --size=race-join-nomove-notask --mode=dfs
    one race-steal2 check --size=race-steal2-notask-noread --mode=dfs
    one race-slow check --size=race-slow-nomove --mode=dfs
    one one check --size=one --mode=dfs
    ;;
  calibrate)
    one c-race check --size=race --mode=dfs --time=240
    one c-default check --size=default --mode=dfs --time=240
    one c-base check --size=base --mode=dfs --time=240
    one c-race-join check --size=race-join-nomove-notask --mode=dfs --time=120
    one c-race-steal2 check --size=race-steal2-notask-noread --mode=dfs --time=120
    one c-race-slow check --size=race-slow-nomove --mode=dfs --time=120
    one c-races races
    ;;
  *)
    echo "usage: results.sh gate | sizes | held | calibrate" >&2
    exit 2
    ;;
esac
