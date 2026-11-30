# The timers model, held: results

> The first `on-host/timers`, which this copy began beside, was retired on 13 November (decision 204 (b)): it missed plant round 2's TM-1, which SC-5t here catches. Where this file names `timers` or `../timers`, it means that copy as it stood at main `12d937200`.

10 November 2026. What `timers-held` (README.md) found: every size `../timers` lists, the round's three sizes, L-3 under fairness at the four sizes `../timers` ran it, the 17 race models, and the second plant round's plants aimed at this model. Every run below ran on workspace-temper-v2-5, through `run/ws-run` (its run slots), under `ulimit -v 12000000`, at commit `692f34a60` (`work/models-held-c-ct`; the model's source is the same at every later commit of this folder), from 08:18:50 to 08:50:14 UTC. Searches on four threads unless named; "at most" marks a full search's length where the shortest-run search was not taken (the round's judge takes at most three per plant). A stopped search or a memory cap is no result, and none is counted as a catch.

## In short

- **Every property holds at every size, with no plant, and every witness `../timers` reached at a size is reached here at that size.** The new witness `W-kept` is reached at every size.
- **The counts move only by the ghost.** `confirmed` grows a state's identity, so each size has more states than `../timers` (`two-armings` 1,722,965 for 1,430,003; `default` 12,336,263 for 10,379,543). G-POS moves none: at `small-two` and `two-armings` these counts are the round's own, taken with the ghost and without G-POS (`probe-holds-small-two` 176,875, `probe-holds-two-armings` 1,722,965).
- **All 17 race models are as required**, the two new ones each failing in 2 steps with their rule out.
- **Every plant of the round is caught but the one it explained.** TM-1's plant fails SC-5t in 18 steps; TM-2's plant now has a complete search and fails L-3q in 10; TM-3's lifted bound holds. `cancel-of-a-dead-arming-commits` stays explained, as the round explained it.

## Sizes

BFS unless named, complete. "Not reached" lists witnesses no state of the size reaches; each is the same list `../timers`'s RESULTS.md gives for that size.

| Size | Search | Result | States | `../timers` | Time | Witnesses not reached |
|---|---|---|---:|---:|---:|---|
| `small` | BFS | all hold | 22,490 | 19,134 | 0.2 s | W-due, W-replace, W-cancel, W-giveup |
| `small-two` | BFS | all hold | 176,875 | 145,708 (the round's) | 1.0 s | W-unload, W-replace, W-cancel, W-giveup |
| `small-replace` | BFS | all hold | 22,399 | 18,858 (the round's) | 0.2 s | W-due, W-unload, W-cancel, W-giveup |
| `small-cancel` | BFS | all hold | 366,828 | 305,605 (the round's) | 2.2 s | W-unload, W-replace, W-giveup |
| `two-armings` | BFS | all hold | 1,722,965 | 1,430,003 | 10.6 s | W-replace, W-cancel |
| `three-nodes` | BFS | all hold | 3,099,969 | 2,770,171 | 19.4 s | none |
| `wide-clocks` | BFS | all hold | 2,983,415 | 2,478,601 | 23.1 s | W-replace, W-cancel |
| `wide-clocks-cancel` | BFS | all hold | 5,719,331 | 4,825,470 | 45.5 s | W-replace |
| `wide-clocks-replace` | BFS | all hold | 12,497,511 | 10,418,201 | 78.5 s | W-cancel |
| `default` | BFS | all hold | 12,336,263 | 10,379,543 | 96.3 s | none |
| `two-steals` | DFS | all hold | 2,932,097 | 2,371,118 | 8.7 s | none |
| `wide-clocks-all` | DFS | all hold | 21,890,961 | 18,456,097 | 105.6 s | none |
| `two-crashes` | DFS | all hold | 21,211,946 | 16,974,477 | 181.9 s | W-cancel |

L-3 under A-1, A-2 and A-3 (`--check=fair`, the whole graph, one thread): holds at `two-armings` (1,722,965-state graph, 29.2 s), `three-nodes` (3,099,969, 39.8 s), `wide-clocks` (2,983,415, 29.3 s) and `default` (12,336,263, 160.5 s), the four sizes `../timers` ran it at.

## Race models

`races/`, 17 of 17 as required, each search exhaustive at its own size. `../timers`'s 15 fail with their rule out in the same number of steps as its RESULTS.md gives (2, 2, 2, 3, 2, 4, 2, 4, 2, 3, 3, 2, 3, 3, 2). The two new:

| Race | Rule | States, rule in and out | Fails with the rule removed | Steps |
|---|---|---|---|---:|
| `a_takeover_restores_from_the_bucket` | S-LOG-06's restore, S-CLUSTER-05 (TM-1) | 3, 4 | `every_confirmed_write_is_in_every_later_restore` | 2 |
| `a_write_lands_only_at_its_areas_next_spot` | G-POS (TM-2) | 3, 3 | `each_write_is_stored_at_the_spot_it_named` | 2 |

## The second plant round's plants

`plants.py`, the round's harness and judge, each plant an exact edit to a scratch copy, 08:32 to 08:50 UTC. A number is the shortest run's length from this model's `--mode=shortest --stop=<id>` (BFS, one thread), "at most" a full search's. The round's `+probe` and `probe-holds-*` rows are not run apart: SC-5t is a property here, so the controls are the round's probes.

| Plant | What it removes or weakens | Size | Caught by (steps) | The round, on `../timers` |
|---|---|---|---|---|
| `control-small-two`, `control-small-replace`, `control-small-cancel`, `control-two-armings` | nothing | each named | hold: 176,875, 22,399, 366,828, 1,722,965 states | hold |
| `control-bounds-lifted` | two steals, two crashes, an unload | `small-two` | **holds**, 11,358,393 states (TM-3) | L-3q (10) with no plant: both nodes down |
| `control-bounds-lifted-one-crash` | two steals, an unload, one crash | `small-two` | holds, 6,771,234 states | holds, 5,283,719 |
| `control-bounds-lifted-three-nodes-two-crashes` | the author's `two-crashes`, by BFS | `two-crashes` | holds, 21,211,946 states | holds, 16,974,477 |
| `reclaim-stages-its-own-memory` | a takeover stages its own memory as its Snap (TM-1) | `small-two` | **SC-5t (18)** | NOT CAUGHT; SC-5t probe 18 |
| `recover-takes-next-from-the-oldest-commit` | a takeover's row from the oldest commit | `small-two` | NX-2 (13) | NX-2 (13) |
| `next-forgets-an-earlier-epochs-arming` | `next` counts only its own epoch's armings | `small-two` | NX-1 (12), NX-2 (12), L-3q (19) | the same |
| `replace-keeps-the-old-arming-id` | a replace keeps the old id | `small-replace` | SC-4 (13), NX-1 (13), NX-2 (13), L-3q (at most 28) | the same |
| `arming-named-by-its-spot-in-its-area` | an arming named by its spot | `small-two` | SC-4 (19), NX-1 (15), NX-2 (15), L-3q (at most 31) | the same |
| `arming-named-by-its-spot-in-its-area-cancel` | the same, with a cancel | `small-cancel` | SC-4 (18), NX-1 (15), NX-2 (15), L-3q (at most 31) | the same |
| `cancel-of-a-dead-arming-commits` | a cancel of a dead arming commits | `small-cancel` | NOT CAUGHT, explained (978,032 states) | NOT CAUGHT, explained |
| `the-row-is-set-only-once-the-commit-is-stored` | the row set at the reply, not in the commit's transaction | `small-two` | NX-2 (5) | NX-2 (5) |
| `a-request-while-a-write-is-in-flight` | a client move while the holder's write is on its way (S-LOG-06's one handler) | `small-two` | **L-3q (10)**, a complete search | no result: the memory cap at 5.5M states (TM-2) |
| `unload-while-a-write-is-in-flight` | the actor unloads with its write on its way | `two-armings` | SC-4 (11), S-5a (14), NX-1 (11), NX-2 (at most 34), L-3q (at most 34) | the same |
| `a-request-while-a-write-is-in-flight-unguarded-{sc-4,nx-1,nx-2,l-3q}` | the same plant with this model's G-POS out too, so the round's space with no end; shortest-run searches only | `small-two` | SC-4 (15), NX-1 (8), NX-2 (9), L-3q (11) | SC-4 (15), NX-1 (8), NX-2 (9), L-3q (11) |
| `a-request-while-a-write-is-in-flight-unguarded-sc-5t` | the same, to SC-5t | `small-two` | no result: the memory cap (a breadth-first search over a space with no end) | not run |

`cancel-of-a-dead-arming-commits` stays explained, as the round explained it: a cancel of an arming that is not live changes nothing in the fold or the row, so nothing a property here governs moves; "a refused client move commits nothing" is the kernel's refusal, which `policy-first` and DST hold.

With G-POS in, the second client move's write can never land (its spot is filled), its holder's Recheck never passes, and the arming it was to fire stays live at rest: L-3q is what fails. The round's catches by SC-4, NX-1 and NX-2 needed the second write to land at the same spot, which G-POS now refuses, and they come back when G-POS is out too.

## What did not run

- `--check=fair` at `wide-clocks-replace`, `wide-clocks-cancel`, `wide-clocks-all`, `two-steals`, `two-crashes` and `small` (as in `../timers`), and under `TAKEOVER=WhenNextNeeded`.
- `--set CLIENTS_STOP=0`, the comparison graph.
- Any plant at `default` or a wide-clock size; the plants ran at the sizes the round ran them at.
- A shortest-run search for each L-3q "at most" length, as the round's judge takes at most three per plant.
- Nothing ran on an object store's bucket or in the simulator; the host's facts are `../timers`'s reading of the seam.
