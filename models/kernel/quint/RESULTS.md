# Results of the Quint log and timers models

Every result here is "checked to" the size named, by a complete TLC search, under FENCE = `RecheckOwnerBeforeReply` and NEW_OWNER_SNAPSHOT = `BeforeFirstReply`, with one actor, no clocks read and WINDOW none. None of it is a proof. Times are from a machine that other agents' runs shared, with a load average between 15 and 45 on its 16 cores, so a wall time here can double from one run to the next; CPU time moves less. TLC's start-up takes about a second of each run. `quint compile` takes about 8 s, once per version of the model text.

No run on this text stopped early, and none hit the memory cap.

## On every run of the checks

`checks/85-quint-models-on-tlc` runs the rows of `checks/quint-models/results.txt`, 38 TLC runs, on the modules in `tla/` (README, "On every run of the checks"): both models at their default size to a complete pass, each rule in the table below taken out and caught by what it names, each witness reached, the finding's reading still broken, and each port at the Stateright model's `small`. It ran on 9 November 2026 on workspace 4: twice at `cb7e2e741`, whose `results.txt` still had the 4-worker counts, so both ended with 2 on five counts, then at `404c2b467` and `51abedf4f`, which passed. The models and modules are the same at all three. The machine's load average was 85 to 130 on its 16 cores, so a wall time here is several times what a quiet machine takes, and CPU time is up too. Each verdict came out the same every time, and so did every count but one.

- **One worker.** A run whose trace is pinned runs on one TLC worker, so the search is breadth-first exactly. Four traces come out a state shorter than in the table below, which ran 4 workers: G-ACK in 6 states, G-POS in 8, REPLACE-CANCELS in 10 and RETRY-COUNTED in 18. The rest are the table's.
- **A temporal property's trace.** With G-WAKE out and the deadlock check off, `every_timer_ends_under_a_fair_schedule` broke every time, in 20, 19, 23 and 21 states of trace, the 20 and 19 on one commit and one worker. TLC picks the loop it prints from the graph it has, so `results.txt` pins only which property breaks.
- **The ports at `small`.** `log_port` has 22,046 distinct states at depth 24, and `timers_port` 19,134 at depth 28. Those are the Stateright models' counts at that size in `../COMPARISON.md`, so the ports still walk Stateright's graph there.
- **The compile.** At `404c2b467` and `51abedf4f` each of the four models, compiled again in a network namespace with only a loopback, came out byte for byte what `tla/` holds, and `Apalache.tla` and `Variants.tla` came out what the jar holds. Writing the modules with `--compile` took about 5 minutes of wall clock for the four in a row, at a load average of 80.
- **Cost.** At `51abedf4f` the check took 345 s of wall clock and 636 s of CPU, 601 s of it TLC's, compile included, and its largest process was 1.2 GB. Most of it is the complete passes: the timers model's, with its temporal property, 133 s of CPU, and the log model's 55 s. G-WAKE's run under the temporal property took 61 s, and each port 13 s. Each of the other 34 runs took 3 to 28 s, of which about 3 s is TLC starting and reading the module. At `404c2b467`, where that G-WAKE run was checked once on the whole graph on one worker, it took 462 s of the check's 647. With no compiler on the machine, as on the background checks' machine, which has TLC and Quint but no Apalache, the check took 449 s and 645 s of CPU at `cb7e2e741`, with two workers for each complete pass. The machine these tables ran on took 35 s and 68 s of CPU for the two complete passes that took 55 s and 133 s here.

## Complete searches
## Complete searches

| Model | Size | Distinct states | Depth | Wall | CPU |
|---|---|---:|---:|---:|---:|
| log | default: 2 nodes, 2 keys, 2 moves, 1 crash, 1 steal | 222,708 | 27 | 13 to 16 s | 35 s |
| log | default, 3 nodes | 573,031 | 27 | 44 s | 78 s |
| log | default, 2 steals | 4,089,350 | 33 | 303 s | 533 s |
| log | default, 3 keys | 4,270,042 | 30 | 413 s | 670 s |
| log | default, 2 crashes | 5,545,873 | 34 | 314 s | 687 s |
| timers | default: 2 nodes, 3 client moves, MAX_TIME 2, FIRE_RETRIES 1, 1 crash, 1 steal | 143,141 | 35 | 14 to 24 s | 44 s |
| timers | default, with `every_timer_ends_under_a_fair_schedule` | 143,141 | 35 | 23 s | 68 s |
| timers | default, 3 nodes | 361,450 | 35 | 48 s | 102 s |
| timers | default, 2 crashes | 2,446,584 | 42 | 260 s | 643 s |
| timers | default, 2 steals | 1,985,135 | 43 | 209 s | 516 s |
| timers | default, held from time 1 and served at 2 (`HOLD_FROM=1 SERVE_AT=2`) | 109,890 | 35 | 8.6 s | 41 s |
| timers | the same, with `every_timer_ends_under_a_fair_schedule` | 109,890 | 35 | 13.7 s | 62 s |

In every one each property holds, and in each timers run the quiet check finds no deadlock. The two runs held from time 1
were measured on a warm box (job v2-k1-timers-held-1796138169-5987, at c60f07e51d), on 4 workers, with check 85's own
runner; the hold's rule removed and its witness on one worker, so each trace is the shortest.

An earlier version of the timers workload had two independent timers, a working one and a failing one, racing each other. Its complete search at the default faults passed at 5,181,148 states in 996 s. It is not kept, since one timer that a replace hands to a failing handler shows the same steps at under a thirtieth of the size.

## Rules removed

Each run stops at TLC's first violation. "Steps" counts the states of the trace, the initial state among them. With 4 workers a search is close to breadth-first, not exactly, so a run may come out one or two steps off the shortest.

| Model | Rule removed | Caught by | Steps | States | Wall |
|---|---|---|---:|---:|---:|
| log | G-BUMP | `one_holder_per_actor_and_epoch` | 3 | 18 | 1.6 s |
| log | G-RECHECK | `an_answered_commit_survives_every_later_restore` | 11 | 1,639 | 2.0 s |
| log | G-RECHECK-REPEAT | `an_answered_commit_survives_every_later_restore` | 18 | 42,411 | 3.2 s |
| log | G-ACK | `an_answered_commit_survives_every_later_restore` | 7 | 154 | 1.8 s |
| log | G-POS | `one_commit_per_key` | 9 | 449 | 1.6 s |
| log | G-DEDUP | `one_commit_per_key` | 10 | 1,060 | 1.2 s |
| log | G-FP | `a_repeat_gets_its_first_receipt` | 9 | 561 | 1.7 s |
| log | G-LOAD | `an_answered_commit_survives_every_later_restore` | 11 | 2,273 | 2.6 s |
| log | SNAP-FIRST | `an_answered_commit_survives_every_later_restore` | 6 | 140 | 2.6 s |
| log | RESTORE-NEWEST | `a_replaced_holders_unanswered_write_never_becomes_visible` | 10 | 643 | 2.0 s |
| timers | G-LIVE | `a_fire_applies_once` | 7 | 395 | 1.5 s |
| timers | G-DUE | `no_fire_before_its_due_time` | 10 | 1,398 | 1.7 s |
| timers | G-WAKE | the quiet check | 12 | 4,763 | 2.0 s |
| timers | G-WAKE, deadlock check off | `every_timer_ends_under_a_fair_schedule` | 18 | 24,746 | 4.6 s |
| timers | CANCEL-REMOVES | `a_cancelled_or_replaced_timer_never_fires` | 14 | 4,864 | 2.4 s |
| timers | REPLACE-CANCELS | `a_replace_leaves_one_timer_live` | 11 | 1,329 | 1.9 s |
| timers | GIVE-UP | the quiet check | 17 | 21,944 | 3.4 s |
| timers | RETRIES-FIRST | `a_give_up_is_recorded_after_every_retry` | 15 | 7,647 | 2.3 s |
| timers | RETRY-COUNTED | `a_give_up_is_recorded_after_every_retry` | 19 | 20,544 | 2.9 s |
| timers | G-RECHECK | `a_fire_applies_once` | 19 | 41,594 | 4.5 s |
| timers | G-LOAD | `a_fire_applies_once` | 22 | 41,284 | 4.3 s |
| timers | SNAP-FIRST | `a_fire_applies_once` | 18 | 31,646 | 3.7 s |
| timers | HOLD-WAITS, held from time 1 and served at 2 | `no_fire_while_held` | 11 | 1,443 | 1.4 s |

The model's author chose these rules, which the build's rule against grading one's own work does not allow as a final score: a separate agent should plant bugs too.

## Witnesses

Each is reached (protocol 6), so no property above is vacuous at the default size for want of the state it names.

| Model | Witness | Steps | States |
|---|---|---:|---:|
| log | `witness_two_nodes_hold_at_once` | 3 | 15 |
| log | `witness_the_fence_holds_an_answer_back` | 5 | 83 |
| log | `witness_a_write_lands_after_replacement` | 10 | 446 |
| log | `witness_a_repeat_reaches_the_new_holder` | 11 | 1,519 |
| log | `witness_an_answer_outlives_a_takeover` | 12 | 3,894 |
| timers | `witness_an_unloaded_actor_has_a_due_timer` | 10 | 1,663 |
| timers | `witness_a_fire_is_in_flight_when_its_holder_is_replaced` | 11 | 2,051 |
| timers | `witness_a_cancel_stops_a_due_timer` | 11 | 1,987 |
| timers | `witness_a_replace_races_a_fire` | 16 | 11,396 |
| timers | `witness_a_second_fire_is_written_and_stays_hidden` | 17 | 15,632 |
| timers | `witness_a_give_up_follows_a_takeover` | 21 | 48,197 |
| timers | `witness_a_timer_due_while_held_fires_once_served`, held from time 1 and served at 2 | 12 | 2,115 |

## Finding: "never becomes visible" holds only for what 2.2 calls replaced

`a_replaced_holders_unanswered_write_never_becomes_visible` holds when "replaced" means what protocol 2.2 and 4.9 mean: a later owner's `Snap` is stored. Read as "the epoch moved on", which is how a reader may take the host's promise "a replaced holder's work never becomes visible", it is false. `a_write_after_the_takeover_never_becomes_visible` states that reading, and TLC breaks it in 8 states:

1. `acquire_lost_actor(n1)`, `recover(n1)`, its `Snap` lands, `recheck(n1)`: n1 holds epoch 1.
2. `steal(n2)`: the epoch moves to 2. n1 still believes it holds.
3. `request(n1, k1, a)`: n1 sends a write.
4. The write lands in area 1, since the store has no fence. No later `Snap` is stored, so `restore` holds it.

If n2 now runs Recover, its `Snap` carries the write, and the record stays in the log for good, though n1's client was never answered. The fence at the reply stops the answer, not the record. Nothing can close this window from the host's side: a new owner cannot tell a record that landed just after its epoch write from one that landed just before. The record is harmless to the log's order, since n1 checked it against the log's end, and a retry of its key meets it and gets its receipt. So the property as protocol 2.2 words it is the true one, and the words of the seam should use the same meaning of "replaced".

The Stateright log model, written apart from this one, finds the same thing as its X-1.

## A rule the first version could not catch

The log model as first written, from the protocol alone, had no Unload or Load, and it answered a repeat with no check of the epoch. Its argument was that a view holds only confirmed records. All its searches passed, since with no Load that argument is true. Reading the Stateright log model afterwards showed its finding F-L2: Load has no epoch check (4.2), so a holder that was replaced while unloaded can load a view that holds a record no one answered, and a later `Snap` can drop that record. So a repeat's receipt needs the fence as well, even though it writes nothing. Protocol 2.2 says as much ("answers, replies or sends anything for a record"). The model now has both steps and the check, `G-RECHECK-REPEAT` removes it, and TLC then breaks `an_answered_commit_survives_every_later_restore` in 18 states. The gap was in what this model chose to include, not in either tool.

## Reading that needs a ruling: what a give-up is

The seam says "a give-up is recorded" and names no step. Under v2's FIRE_FAILS value, `JournaledToDeclaredPath`, a refused fire commits with outcome `refused` and consumes its arming, so nothing retries. This model reads the seam's give-up through 3.10's other value, as a handler that fails: each failed delivery journals a `FireRetry`, and the last journals the give-up, which 3.10 calls `DropArming`. If v2's value is meant to stand beside the host's retries, the protocol needs both written down: a refusal by the rule, and a failure of the handler.
