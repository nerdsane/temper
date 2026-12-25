#!/usr/bin/env bash
# run.sh <log|timers> [NAME=value ...]: one TLC run directly on `quint compile --target tlaplus`
# output, with 4 workers, at most 10G of memory and 20 minutes. Prints one line and appends it to
# runs.log. A run that stops early is no result, and its line says so.
#
#   INVARIANT="a b"    the invariants to check (default: every property of the model)
#   PROPERTY=<name>    a temporal property to check as well, under its own fairness
#   REMOVED=<rule>     a rule to remove, by the name its guard tests (default none)
#   DEADLOCK=on|off    whether a state with no enabled step is an error (default: each model's)
#   any other NAME     a constant of the model, as a TLC config writes it: KEYS='{"k1"}'
#
# Compiled modules and TLC's own output go to $QUINT_STATE, not into this folder.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
model="$1"; shift
state="${QUINT_STATE:-$HOME/.local/state/kernel-models/quint}"
mkdir -p "$state/$model"

removed=none temporal=""
case "$model" in
  log)
    deadlock=off
    constants=('NODE_NAMES={"n1","n2"}' CRASHES=1 STEALS=1 'KEYS={"k1","k2"}' 'MOVES={"a","b"}')
    invariant="one_holder_per_actor_and_epoch an_answered_commit_survives_every_later_restore"
    invariant+=" a_replaced_holders_unanswered_write_never_becomes_visible one_commit_per_key"
    invariant+=" a_repeat_gets_its_first_receipt"
    ;;
  log_port)
    deadlock=on
    constants=('NODES={0,1}' 'KEYS={0,1}' MAX_CRASHES=1 MAX_STEALS=1 MAX_DROPS=1 MAX_READS=1 MAX_UNLOADS=1)
    invariant="one_holder_per_epoch an_answered_commit_is_in_every_later_restore"
    invariant+=" a_write_stored_after_a_later_snap_is_never_restored one_commit_per_key"
    invariant+=" a_holder_has_loaded_everything_before_it_serves a_read_sees_every_earlier_answer"
    ;;
  timers_port)
    deadlock=on
    constants=(NODE_COUNT=2 LAST_NODE_RUNS_BEHIND=FALSE 'WORKLOAD="all"' MAX_CRASHES=1 MAX_STEALS=1 MAX_UNLOADS=1 MAX_FAILURES=1 LAST_TIME=2)
    invariant="a_fire_applies_once_and_only_while_its_arming_is_live a_fire_is_never_early_against_stored_time"
    invariant+=" each_commit_stores_the_next_due_time_after_it a_holders_timer_is_the_next_due_time"
    ;;
  timers)
    deadlock=on
    constants=('NODE_NAMES={"n1","n2"}' CRASHES=1 STEALS=1 TIME_LIMIT=2 FIRE_RETRIES=1 HOLD_FROM=0 SERVE_AT=0)
    invariant="a_fire_applies_once a_cancelled_or_replaced_timer_never_fires a_replace_leaves_one_timer_live"
    invariant+=" no_fire_before_its_due_time a_give_up_is_recorded_after_every_retry no_fire_while_held"
    ;;
  *) echo "no model named $model" >&2; exit 2 ;;
esac
for setting in "$@"; do
  case "$setting" in
    INVARIANT=*) invariant="${setting#*=}" ;;
    PROPERTY=*)  temporal="${setting#*=}" ;;
    REMOVED=*)   removed="${setting#*=}" ;;
    DEADLOCK=*)  deadlock="${setting#*=}" ;;
    *)           constants+=("$setting") ;;
  esac
done

# The rule to remove and every size is a TLC constant, so one compile serves all of them.
compiled="$state/$model/$(cat "$here/kernel.qnt" "$here/$model.qnt" | sha256sum | cut -c1-16).tla"
if [ ! -f "$compiled" ]; then
  work="$(mktemp -d)"
  (cd "$work" && quint compile --target tlaplus "$here/$model.qnt" > compiled.tla 2> errors) \
    || { cat "$work/errors"; rm -rf "$work"; exit 1; }
  mv "$work/compiled.tla" "$compiled"
  rm -rf "$work"
fi

# Each run has its own folder. The compiled module extends two modules that TLC does not ship,
# and that come in the compiler's own jar; TLC finds them beside the module.
run_dir="$(mktemp -d "$state/$model/run.XXXXXX")"
trap 'rm -rf "$run_dir"' EXIT
cp "$compiled" "$run_dir/$model.tla"
unzip -o -q -j "$(find "$HOME/.quint" -name '*.jar' | sort | tail -1)" \
  'tla2sany/StandardModules/[AV]*.tla' -d "$run_dir" || exit 1
{
  echo "INIT q_init"
  echo "NEXT q_step"
  echo "INVARIANT $invariant"
  if [ -n "$temporal" ]; then echo "PROPERTY $temporal"; fi
  case "$model" in log|timers) echo "CONSTANT RULE_REMOVED = \"$removed\"" ;; esac
  declare -A last_setting=()
  for setting in "${constants[@]}"; do last_setting["${setting%%=*}"]="${setting#*=}"; done
  for name in "${!last_setting[@]}"; do echo "CONSTANT $name = ${last_setting[$name]}"; done
} > "$run_dir/$model.cfg"

deadlock_flag=()
if [ "$deadlock" = off ]; then deadlock_flag=(-deadlock); fi
what="$invariant"
case "$invariant" in *" "*) what=every_property ;; esac
label="$model invariant=$what${temporal:+ property=$temporal} removed=$removed deadlock=$deadlock"
label+=" $(sed -n 's/^CONSTANT //p' "$run_dir/$model.cfg" | grep -v RULE_REMOVED | sort | tr -d ' ' | tr '\n' ' ')"
output="$run_dir/tlc.out"
(
  cd "$run_dir" || exit 1
  /usr/bin/time -o time -f '%e s, %U+%S s CPU' \
    systemd-run --user --scope -q -p MemoryMax=10G -- timeout 1200 \
    "$HOME/.local/bin/tlc" -workers 4 "${deadlock_flag[@]}" "$model.tla" > "$output" 2>&1
)
code=$?
measured="$(tail -1 "$run_dir/time")"
cp "$output" "$state/$model/last-$what-$removed.out"

# TLC exits 0 on a complete pass, and 10 to 13 when it finds a violation or a deadlock.
states="$(grep -E '[0-9,]+ states generated, [0-9,]+ distinct states found' "$output" | tail -1 | sed 's/^.*: \([0-9,]* states generated\)/\1/' | cut -d, -f1-3)"
depth="$(grep -oE 'depth of the complete state graph search is [0-9]+' "$output" | grep -oE '[0-9]+$')"
found="$(grep -E '^Error: (Invariant .* is violated|Temporal property .* was violated|Deadlock reached)' "$output" | head -1)"
steps="$(grep -cE '^State [0-9]+:' "$output")"
case "$code" in
  0) verdict="complete pass" ;;
  10|11|12|13) verdict="found in $steps states of trace: ${found:-exit $code}" ;;
  124) verdict="stopped by the 20-minute timeout: no result" ;;
  137) verdict="stopped by the memory cap: no result" ;;
  *) verdict="stopped with exit $code: no result" ;;
esac
line="$(date -u +%Y-%m-%dT%H:%M:%SZ) | $label| $verdict | ${states:-states unknown} | depth ${depth:-none} | $measured"
echo "$line" | tee -a "$here/runs.log"
exit "$code"
