# The log model: results

8 November 2026. One actor's log on the host as it is: a fence at the reply and a `Snap` before the first reply (protocol 2.2's FENCE and NEW_OWNER_SNAPSHOT at their second values, with the bucket as the only copy, CONFIRM's second value). LOG_DESIGN does not apply: its three designs refine a store that fences, and this one does not. README.md says what is in the model. Nothing here is proven: every result is "checked to" the size it names. Every run went through `run.sh`, and its line is in `runs.log`, which git ignores.

## In short

- **Every protocol property holds at every size that finished**: SC-1, the replaced SC-5 and SC-2 (2.2's FENCE row), SC-3, S-4, the recheck on reads, and L-1 and L-2 as quiescence.
- **The seam's words fail.** "A replaced holder's work never becomes visible" is false as worded: X-1 fails at every size, shortest run 11 steps with one steal and no crash (F-L1).
- **All 20 race models behave as required**: each holds with its rule, with its witnesses reached, and fails with its rule removed.
- **Four findings** for the protocol's owner, below. None changes a step of the model.

## Findings

### F-L1: a replaced holder's unanswered write can become visible

The seam says "a replaced holder's work never becomes visible". 4.9 says a restore "skips them once a later owner's `Snap` is stored, and includes them if the owner after it failed before storing its `Snap`". Both miss a route with no failure in it: a late write that lands after the epoch moved and before the new owner's load is in that owner's own `Snap`.

`X-1`, `--size=two-nodes --mode=shortest` (BFS, 17,303 states), and the same 11 steps at `default`:

```
 1. Acquire(0)            n0 wins epoch 1
 2. Recover(0)
 3. StoreReceive(1, 0)    n0's Snap
 4. Recheck(0)            n0 is Holder
 5. Request(0, 0)         n0's handler writes key 0; the write is on the wire
 6. Acquire(1)            n1 steals: epoch 2
 7. StoreReceive(1, 1)    the write lands in area 1, after the epoch moved
 8. Recover(1)            n1 reads restore(a), which holds it, and stages its Snap
 9. StoreReceive(2, 0)
10. Recheck(1)            n1 is Holder
11. Read(1)               a client reads a write that n0's recheck will refuse
```

n0's reply is refused for good, so no client was told it committed, and a retry of key 0 gets the first receipt from n1. What holds, checked at every size: no restore holds a write stored after a later owner's `Snap` (SC-2r), and every answered commit is in every later restore (SC-5r). So a write's fate stays unknown until the next owner's load decides it, and it can go either way. A fence at the reply cannot do better with one write per commit, by argument: the store takes the write, and the new owner cannot tell it from one that was answered.

Way forward, for the protocol's owner: the seam should read "work stored after the next owner's `Snap` never becomes visible", and 4.9 should name this route. The barrier needs it most: a record decided under replaced rules becomes visible this way with no crash at all (BR-1, for the barrier's redesign).

### F-L2: a replaced holder's load holds a write that no one answered

4.2 says Load has no epoch check, and that this is safe because a replaced holder's "receipts and repeat answers come from confirmed records". With a fence at the reply that is false, and S-3 ViewsAreConfirmed is false with it: a load reads what is in the restore now, which can hold a stored write that no recheck released and that the next owner's pending `Snap` drops. So a repeat's reply must pass the recheck too, and so must every reply from a handler that wrote nothing.

The model takes the recheck, and holds. With the recheck removed from a repeat's reply, a temporary one-line copy of the model fails SC-5r (`--size=two-nodes --mode=shortest`, BFS, 435,040 states), 18 steps:

```
 1. Acquire(0)  2. Recover(0)  3. StoreReceive(1, 0)  4. Recheck(0)   n0 holds epoch 1
 5. Unload(0)                                                         n0 stays holder, unloaded
 6. Acquire(1)  7. Recover(1)  8. StoreReceive(2, 0)  9. Recheck(1)   n1 steals: epoch 2
10. Request(1, 0)                                                     n1's write of key 0 is on the wire
11. Crash(1)  12. Restart(1)  13. Acquire(1)  14. Recover(1)          n1's next life: epoch 3, list empty
15. StoreReceive(2, 1)                                                the write lands in area 2
16. Load(0)                                                           n0's load holds it
17. Request(0, 0)                                                     n0 answers a repeat of key 0
18. StoreReceive(3, 0)                                                the Snap drops it: the answer is lost
```

The race `repeat_reply_rechecks_owner` is the same rule in 4 steps. The race `read_reply_rechecks_owner` is the same rule for a read: 3 steps. Way forward: 4.2's reason changes to "every reply passes the recheck"; S-3 is restated for a fence at the reply; and a conformance scenario checks that the host's ownership check covers a handler that wrote nothing.

### F-L3: 4.7's snapshot and compaction need their rules restated for areas

3.3 keeps one `snapPos` and `snapState` per actor, and 4.7 lets any holder raise them while `snapPos < j`. With no fence at the store a replaced holder still can, and its view can be longer than its successor's. Compaction has the same gap: G-SNAPCOVER says nothing of an earlier epoch's area. Two races show it, each from its own start; the main model has no cached snapshot.

- `snapshot_belongs_to_its_area`, removed: from a replaced holder with two late writes and a new owner with one answered commit, `ReplacedHolderTakesASnapshot` alone fails `an_answered_commit_is_in_every_load`. 1 step.
- `old_area_deleted_behind_a_stored_snap`, removed: `NewOwnerWinsTheEpoch`, `DeleteTheOldArea` fails `an_answered_commit_is_in_every_later_restore`. 2 steps.

Way forward: a cached snapshot belongs to its own area, and a restore reads only the snapshot of the area it takes; an earlier area is deleted only behind a later owner's stored `Snap`.

### F-L4: a write can be restored while its send is dropped

The seam says a handler's writes and sends take effect together, and that a reply and its sends leave only if the holder still owns the actor. F-L1's route splits them: the replaced holder's recheck drops the send, and the write is restored. The race `restored_commit_sends_its_messages`, removed, ends at rest with the restored commit's message never sent:

```
1. HandlerWritesAndSends  2. WriteLands  3. NewOwnerWinsTheEpoch  4. GateRefusesTheSend  5. NewOwnerLoads
```

4.3 already keeps messages in the commit (`out` in the fold) and has each holder send them, which is the rule in place here, so the protocol holds as written. Way forward: the kernel must never rely on the host's send as the only copy of a message; a conformance scenario for the actor machine should plant that.

## Results by size

BFS unless named, exhaustive, no symmetry reduction, 4 threads, with other agents' runs on the machine, so the times are upper bounds. "All" means SC-1, SC-5r, SC-2r, SC-3, S-4, R-1 and L-2q hold; X-1 fails at each.

| Size | Result | States | Time | Witnesses |
|---|---|---|---|---|
| `default` | all hold | 10,653,431 | 89.3 s | all reached |
| `two-nodes` | all hold | 1,864,604 | 11.4 s | all reached |
| `two-crashes`, DFS | all hold | 62,581,532 | 387.6 s | all reached |
| `three-keys`, DFS | all hold | 21,436,386 | 83.1 s | all reached |
| `two-steals` | all hold | 608,153 | 4.4 s | W-failed not reached, as it has no crash: vacuous there for that witness |
| `small` | all hold | 22,046 | 0.1 s | W-reload not reached, as it has no unload: vacuous there for that witness |

Stopped, so no result: `--size=crashes2` (the size now named `two-crashes`) by BFS, killed by the memory cap at 28 s; `--size=keys3` (now `three-keys`) by BFS, stopped at its 150 s limit, with X-1 already failing and nothing else decided. Both finished by DFS, above.

## The race models

`run.sh log/races check`: 20 of 20 as required, each search exhaustive at the race's own size, which is 4 to 19 states with the rule in place. Each row's run is the shortest with the rule removed.

| Race | Rule | Fails with the rule removed | Steps |
|---|---|---|---|
| `takeover_is_one_conditional_write` | G-BUMP | one_holder_per_epoch | 4 |
| `reclaim_raises_the_epoch` | OPEN-1 | a_write_stored_after_a_later_snap_is_never_restored | 5 |
| `reply_waits_for_the_store` | G-ACK | an_answered_commit_survives_a_crash | 3 |
| `reply_waits_for_every_earlier_write` | G-ACK, with writes pipelined | an_answered_commit_is_in_every_restore_after_a_crash | 3 |
| `reply_rechecks_owner_after_the_store` | G-RECHECK | an_answered_commit_is_in_the_next_owners_load | 5 |
| `read_reply_rechecks_owner` | G-RECHECK on reads | a_read_sees_every_earlier_answer | 3 |
| `repeat_reply_rechecks_owner` | G-RECHECK on repeats | an_answered_commit_is_in_every_later_restore | 4 |
| `restored_commit_sends_its_messages` | 4.3's `out` | at_rest_a_restored_commits_message_has_been_sent | 5 |
| `load_after_winning_the_epoch` | Acquire, then Recover | an_answered_commit_is_in_the_next_owners_load | 4 |
| `restart_loads_from_the_store` | G-LOAD | a_read_returns_only_what_is_in_the_store | 4 |
| `snap_before_first_reply` | NEW_OWNER_SNAPSHOT | a_write_landing_after_the_new_owner_served_is_never_restored | 4 |
| `restore_skips_a_successor_with_no_snap` | restore(a) | an_answered_commit_is_in_every_load | 3 |
| `restore_orders_snaps_by_epoch` | restore(a) | an_answered_commit_is_in_every_later_restore | 3 |
| `resend_fills_the_same_spot` | G-POS | one_commit_per_key | 3 |
| `one_handler_at_a_time` | the host's one handler | one_commit_per_key | 4 |
| `repeat_finds_its_key_after_takeover` | G-DEDUP | one_commit_per_key | 3 |
| `compact_behind_a_durable_snapshot` | G-SNAPCOVER | every_load_gives_the_whole_log | 1 |
| `old_area_deleted_behind_a_stored_snap` | G-SNAPCOVER across areas | an_answered_commit_is_in_every_later_restore | 2 |
| `snapshot_keeps_the_dedup_index` | 4.7 | one_commit_per_key | 4 |
| `snapshot_belongs_to_its_area` | 4.7 under FENCE's second value | an_answered_commit_is_in_every_load | 1 |

## A check of the main model

The author planted one-line changes in temporary copies of the main model, and searched `two-nodes` for the shortest run. Each was caught by the property named. This is the author's own check of the properties' reach, not the independent plant round the protocol asks for (4.10), which is `../plant-round/RESULTS.md`. The copies are not in git; each change is below.

| Plant | Caught by | Shortest run |
|---|---|---|
| Recheck does not read the epoch record | SC-5r | 10 steps |
| A repeat's reply skips the recheck | SC-5r | 18 steps (F-L2) |
| A read's reply skips the recheck | R-1 | 12 steps |
| A key's check sees only this epoch's commits | SC-3 | 12 steps |
| A restore takes only the newest area | SC-5r | 8 steps |
| Recover loads nothing | SC-5r | 10 steps |

## Limits

- One actor, one write in flight, and a restore that reads atomically (README).
- L-1 and L-2 as quiescence only, never under A-1 to A-3.
- Two nodes for the sizes with more crashes, steals or keys. Three nodes only at one crash, one steal and one drop.
- The host's facts come from the seam, not from the host's code (README). A cached snapshot is only in races.
