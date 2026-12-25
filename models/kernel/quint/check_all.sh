#!/usr/bin/env bash
# check_all.sh: both models at their default size, under each removed rule, and to each witness.
# One line per run, from run.sh, which also appends it to runs.log. RESULTS.md is built from them.
set -u
here="$(cd "$(dirname "$0")" && pwd)"

"$here/run.sh" log
for rule in G-BUMP G-RECHECK G-RECHECK-REPEAT G-ACK G-POS G-DEDUP G-FP G-LOAD SNAP-FIRST RESTORE-NEWEST; do
  "$here/run.sh" log "REMOVED=$rule"
done
for witness in witness_two_nodes_hold_at_once witness_the_fence_holds_an_answer_back \
  witness_an_answer_outlives_a_takeover witness_a_repeat_reaches_the_new_holder \
  witness_a_write_lands_after_replacement a_write_after_the_takeover_never_becomes_visible; do
  "$here/run.sh" log "INVARIANT=$witness"
done

"$here/run.sh" timers PROPERTY=every_timer_ends_under_a_fair_schedule
for rule in G-LIVE G-DUE G-WAKE CANCEL-REMOVES REPLACE-CANCELS GIVE-UP RETRIES-FIRST RETRY-COUNTED \
  G-RECHECK G-LOAD SNAP-FIRST; do
  "$here/run.sh" timers "REMOVED=$rule"
done
"$here/run.sh" timers REMOVED=G-WAKE DEADLOCK=off PROPERTY=every_timer_ends_under_a_fair_schedule
for witness in witness_an_unloaded_actor_has_a_due_timer witness_a_fire_is_in_flight_when_its_holder_is_replaced \
  witness_a_second_fire_is_written_and_stays_hidden witness_a_cancel_stops_a_due_timer \
  witness_a_replace_races_a_fire witness_a_give_up_follows_a_takeover; do
  "$here/run.sh" timers "INVARIANT=$witness"
done
# The hold (S-EVOLVE-15): held from 1 until the serve at 2, so `first`, due at 1, comes due while held.
"$here/run.sh" timers HOLD_FROM=1 SERVE_AT=2 PROPERTY=every_timer_ends_under_a_fair_schedule
"$here/run.sh" timers HOLD_FROM=1 SERVE_AT=2 REMOVED=HOLD-WAITS
"$here/run.sh" timers HOLD_FROM=1 SERVE_AT=2 INVARIANT=witness_a_timer_due_while_held_fires_once_served
