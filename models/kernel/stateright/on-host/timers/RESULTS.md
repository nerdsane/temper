# The timers model: results

8 November 2026. One actor's timers on the host as it is: a fence at the reply, a `Snap` before the first reply, one timer row per actor, delivered at least once while set (README.md). LOG_DESIGN does not apply, as in the log model. Nothing here is proven: every result is "checked to" the size it names, and L-3 names the fairness it assumes. Every run went through `run.sh`, and its line is in `runs.log`, which git ignores.

## In short

- **Every property holds at every size that finished**: SC-4, S-5(a), the stored `next` and the holder's timer row, and L-3 as quiescence at each safety size.
- **L-3 holds under A-1, A-2 and A-3** at `default` (10,379,543-state graph), `two-armings`, `three-nodes` and `wide-clocks`, and fails under TAKEOVER = `WhenNextNeeded`, as that choice's row says.
- **All 15 race models behave as required**: each holds with its rule, with its witnesses reached, and fails with its rule removed.
- **Three findings**, below.
- **Client moves stop before the last tick**, as 2.1 and 5.3 say, since 8 November, so a pending one cannot keep a state from being at rest and hide a lost wake. That moved the counts below. `--set CLIENTS_STOP=0` gives the earlier graph, the one `../../COMPARISON.md` counts, and its counts are exact: 13,083,717 at `default`, 2,899,602 at `three-nodes`, 19,134 at `small`.

## Findings

### F-T1: the protocol has no record for a host's give-up

The seam says "a give-up is recorded". Under v2's FIRE_FAILS value the protocol has no such record: `DropArming` exists only under the second value, and L-3 names no third ending. A host that stops delivering leaves a live arming with no timer, for good. A temporary one-line copy of the model does that, with the row cleared and nothing written, and fails NX-2 (`--mode=shortest`, BFS, 1,843 states), 9 steps:

```
1. Acquire(0)  2. Recover(0)  3. StoreReceive(1, 0)  4. Recheck(0)    n0 holds epoch 1
5. Request(0, 0)  6. StoreReceive(1, 1)  7. Recheck(0)                Arm(1) is committed; the row says 1
8. DeliveryFails(0)                                                   nothing applies
9. GiveUp(0, 0)                                                       the row is gone and the arming is live
```

The same copy fails L-3 as quiescence in 20 steps. The model adds `GiveUp(j)`, in one commit with the change of the row: it consumes its arming, and it is L-3's third ending, as `DropArming` is under the second value. With it, all of the above hold, and a shortest recorded give-up takes 10 steps (`W-giveup`). The races `give_up_is_recorded_with_its_row` and `a_given_up_arming_never_fires` show why it is one commit and why it consumes the arming: 3 steps each.

Way forward, for Sesh to confirm: add `GiveUp(j)` to 3.2, with key `digest(a, j, give-up)`, and name it in L-3; and a conformance scenario checks that the host's give-up can be made one commit in the actor's own log. If the host records it elsewhere, the kernel needs a step that reads the record and commits this one, and NX-2 holds only after that step.

### F-T2: a fire can take effect with no holder passing its gate

This is the log model's F-L1 for timers. A replaced holder's fire can reach the store after the epoch moved and before the next owner's load, and be restored (`W-late`, `--mode=shortest`, BFS, 3,256 states), 10 steps with one steal and no crash:

```
1. Acquire(0)  2. Recover(0)  3. StoreReceive(1, 0)  4. Recheck(0)    n0 holds epoch 1
5. Request(0, 0)  6. StoreReceive(1, 1)  7. Recheck(0)                Arm(1) is committed
8. Deliver(0, 0)                                                      n0 fires; the Fire is on the wire
9. Acquire(1)                                                         n1 steals: epoch 2
10. StoreReceive(1, 2)                                                the Fire lands and is in restore(a)
```

No property breaks: SC-4 and S-5(a) read the restored list, and the arming is consumed once. But whatever a fire does must live in its commit. A send the fire's handler left with the host dies at the replaced holder's gate while the fire stays (the log model's F-L4), so a fire's follow-on messages must come from the fold. Its other side, `W-dead`, takes 16 steps: the late Fire lands behind the new holder's `Snap`, the new holder fires the arming itself, and the restore holds one fire.

### F-T3: with one live arming, G-DUE has no work to do

The first default size armed one arming at a time. A one-line copy with G-DUE removed then passed: S-5(a) found no failure in 2,946,348 states, since the timer row is the earliest due time, so with one arming a due row means a due arming. G-DUE acts only when a row is due and another arming is not. So `default` now has two armings live at once, and the witness `W-due` says when a size reaches that. With two armings the same copy fails S-5(a) in 12 steps. `small` and any size with one live arming are vacuous for that witness, and the race `fire_checks_due_on_its_own_clock` keeps the rule's other case, a stale row after a replace, at 3 steps.

## Results by size

Exhaustive, no symmetry reduction, 4 threads, with other agents' runs on the machine, so the times are upper bounds. "All" means SC-4, S-5a, NX-1, NX-2 and L-3q hold. L-3 is the fair-cycle search, on one thread, under A-1, A-2 and A-3.

| Size | Search | Safety and quiescence | States | Time | Witnesses not reached | L-3 under fairness |
|---|---|---|---|---|---|---|
| `default` | BFS | all hold | 10,379,543 | 302.6 s | none | holds, built in 198.5 s |
| `two-armings` | BFS | all hold | 1,430,003 | 52.3 s | W-replace, W-cancel | holds |
| `three-nodes` | BFS | all hold | 2,770,171 | 82.0 s | none | holds |
| `wide-clocks` | BFS | all hold | 2,478,601 | 76.4 s | W-replace, W-cancel | holds |
| `wide-clocks-replace` | BFS | all hold | 10,418,201 | 345.9 s | W-cancel | not run |
| `wide-clocks-cancel` | BFS | all hold | 4,825,470 | 122.6 s | W-replace | not run |
| `wide-clocks-all` | DFS | all hold | 18,456,097 | 225.0 s | none | not run |
| `two-steals` | DFS | all hold | 2,371,118 | 48.3 s | none | not run |
| `two-crashes` | DFS | all hold | 16,974,477 | 180.0 s | W-cancel | not run |
| `small` | BFS | all hold | 19,134 | 0.3 s | W-due, W-replace, W-cancel, W-giveup | not run |

A witness not reached makes its properties vacuous there, for that case: its size has no such move. So `small`, which does not reach W-due, does not claim S-5a (F-T3, 2.3); every other size reaches it first.

`default` with TAKEOVER = `WhenNextNeeded`, fair-cycle search: L-3 fails, as 2.2's row expects. An arming waits on a lost node's actor with nothing to ask for a takeover, 9 steps to a fair set of one state:

```
1. Tick  2. Acquire(1)  3. Recover(1)  4. StoreReceive(1, 0)  5. Recheck(1)
6. Request(1, 1)  7. Tick  8. StoreReceive(1, 1)  9. Crash(1)
```

Stopped, so no result: five earlier runs, on earlier builds with larger workloads, were killed by the memory cap under BFS (the first `two-armings`, `default`, `three-nodes` and `two-steals`, and a three-node size with two armings, in `runs.log`). Those sizes were reduced or moved to DFS, above. The three-node size with two armings has no result.

## The race models

`run.sh timers/races check`: 15 of 15 as required, each search exhaustive at the race's own size, which is 2 to 13 states with the rule in place. Rules about liveness are checked as quiescence. Each row's run is the shortest with the rule removed.

| Race | Rule | Fails with the rule removed | Steps |
|---|---|---|---|
| `fire_needs_a_live_arming` | G-LIVE, against a repeated delivery | each_arming_fires_at_most_once | 2 |
| `cancel_beats_a_late_delivery` | G-LIVE, against a cancel | a_cancelled_arming_never_fires | 2 |
| `replace_is_one_move` | 3.1's replace | a_replace_never_leaves_the_actor_without_an_arming | 2 |
| `fire_checks_due_on_its_own_clock` | G-DUE | a_fire_is_never_early_against_stored_time | 3 |
| `fire_consumes_its_arming_in_its_own_commit` | TIMER_FIRE's row | each_arming_fires_at_most_once | 2 |
| `snap_cuts_off_a_late_fire` | NEW_OWNER_SNAPSHOT | each_arming_fires_at_most_once_in_every_restore | 4 |
| `a_failed_delivery_leaves_the_timer_set` | the seam's at least once | at_rest_no_arming_is_live | 2 |
| `a_repeat_leaves_the_timer_set` | the seam's at least once | at_rest_no_arming_is_live | 4 |
| `unload_keeps_the_timer_row` | G-WAKE | at_rest_no_arming_is_live | 2 |
| `takeover_reads_next_due_from_the_newest_commit` | OPEN-5 | at_rest_no_arming_is_live | 3 |
| `every_commit_stores_the_next_due_time` | 3.2's `next` | at_rest_no_arming_is_live | 3 |
| `lost_actor_is_taken_over_with_nothing_asking` | TAKEOVER, A-2 | at_rest_no_arming_is_live | 2 |
| `give_up_is_recorded_with_its_row` | the seam's give-up | a_live_arming_never_loses_its_timer_without_a_record | 3 |
| `a_given_up_arming_never_fires` | the seam's give-up, G-LIVE | a_given_up_arming_never_fires | 3 |
| `a_refused_fire_still_commits` | FIRE_FAILS | at_rest_no_arming_is_live | 2 |

## A check of the main model

The author planted one-line changes in temporary copies of the main model, and searched `default` for the shortest run. Each was caught by the property named. This is the author's own check of the properties' reach, not the independent plant round the protocol asks for (4.10), which is `../plant-round/RESULTS.md`. The copies are not in git; each change is below. These lengths are from before client moves stopped.

| Plant | Caught by | Shortest run |
|---|---|---|
| G-DUE removed | S-5a | 12 steps (F-T3) |
| A takeover reads `next` from the oldest commit | NX-2 | 13 steps |
| A fire keeps its arming live | SC-4 | 12 steps |
| A cancel keeps its arming live | SC-4 | 15 steps |
| Unloading drops the row | NX-2 | 8 steps |
| A fire's commit clears the row | NX-2 | 11 steps |
| A give-up clears the row and writes nothing | NX-2, L-3q | 9 and 20 steps (F-T1) |

## Shortest runs to the witnesses

At `default`, `--mode=shortest`, BFS: `W-unload` 8 steps, `W-late` 10, `W-giveup` 10, `W-next` 12, `W-cancel` 13, `W-replace` 13, `W-dead` 16.

## Limits

- One actor, one write in flight, one row per actor, and the cuts README names, each by argument: no `Drop`, `Resend`, `Restart`, `Sync` or `Skew`.
- Two nodes at `default`; three only with one live arming at a time. Clocks at offset 1 and 0 at `default`; the full width, 1 and -1, only at the `wide-clocks` sizes.
- L-3 under fairness at four sizes. The largest is `default`.
- The host's facts come from the seam, not from the host's code (README).
