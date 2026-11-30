# The messages model, held: results

10 November 2026. `README.md` says what this model adds to `../messages`; `../messages/RESULTS.md` holds every result of that model, all of which this one keeps. Every run here was on workspace-temper-v2-7 through `run/ws-run` (its run slots), under `ulimit -v 12000000`, from branch `work/models-held-c-mc` and its two run checkouts: the first sizes at `115d2c8b0` (08:16 UTC; MF-1, and MF-2's merges reading the rules' definitions), every run after at `41dd35405` or later (08:50 to 11:14 UTC), whose model source is this folder's as landed (the merges asking the steps). A stopped search or a memory cap is no result: a property it found failing before it stopped is a result, and the row says so.

## With no plant

DFS with symmetry over nodes on four threads, as check 75 runs it. Every count is `../messages`'s at that size, at both commits: MU-1's ghosts add no state where no unknown is journaled, and the merges that ask the steps fire where they fired.

| Size | States | s | What it says |
|---|---:|---:|---|
| `reply-slice` (check 75's row) | 5,684,209 | 35.2 | M-1 to M-5 and S-2m checked, as `../messages`'s row; MU-1 doesn't apply (MSG_BOUND none) |
| `reply-o0` WORK=SendO, quiescence (check 75's row) | 960,416 | 7.2 | L-4 checked, W-L4 reached |
| `reply-w0m1` WITNESS=exact | 9,008,106 | 37.5 | M-1 and **MU-1 checked, assuming every clock within SKEW**; **W-MU reached**; M-2, M-3, S-2m vacuous, as `../messages`'s |
| `reply-w0m1` | 4,432,854 | 18.7 | MU-1 checked, W-MU reached; M-1 vacuous there, as `../messages`'s (W-M1 needs the exact ghost) |
| `reply-o0` WORK=SendO | 487,691 | 2.8 | M-1, M-4, M-6, S-2m checked; W-M5 not reached, as `../messages`'s |
| `reply-c3` | 15,611 | 0.2 | M-2, M-3, M-5 checked, as `../messages`'s |
| `reply-s1` | 15,094,178 | - | every property checked, as `../messages`'s |
| `reply-slice` MAX_AREA=8; `reply-o0` MAX_AREA=8; `reply-c3` MAX_AREA=8 | 5,684,209; 487,691; 15,611 | - | the bound cuts nothing with G-POS in |
| `reply-o0` WORK=SendO G_RECHECK=out | 1,759,994 | 11.0 | M-3, M-4 and S-2m FAIL, complete: MF-2's rule taken out by name, as a check row can pin it |

Races (`races/`, `../messages/races` renamed, four threads): 12 of 12 as required.

## The round's plants, aimed at this model

`plants.py` runs every plant of `../../plant-round-2/plants/on-host-messages.py` with the round's own judge, the probe rows of MF-1 left out since MU-1 is this model's own; and this model's own rows for MF-2's two rules. Each full search is DFS with symmetry on four threads, so its length is an upper bound; a row named `<plant>@<id>` is the model's own breadth-first `--mode=shortest`, on one thread with no symmetry, a shortest run.

### What MF-1 and MF-2 are about

| Plant | Size | Caught by (steps) | The round's |
|---|---|---|---|
| **`unknown-without-twice-the-skew`** | `reply-w0m1` exact | **MU-1 (23, upper bound; shortest 20)**; 10,896,948 states, complete | NOT CAUGHT (MF-1) |
| `unknown-without-twice-the-skew-w0m1` (new) | `reply-w0m1`, the ghost out of identity | MU-1 (23, upper bound) | |
| **`recheck-without-the-epoch`** (the round's line, at its call here) | `reply-slice` | **M-2 (52), M-3 (51), M-4 (25), S-2m (52)**, upper bounds, found before the search stopped at 136,467,126 states | NOT CAUGHT, masked: the control's count exactly (MF-2) |
| `recheck-without-the-epoch-in-its-definition` (new) | `reply-slice` | M-2 (59), M-3 (56), M-4 (45), S-2m (59), found before the stop at 114,220,875 | |
| `recheck-without-the-epoch-o0` (new), `-in-its-definition-o0` (new), `rule-g-recheck-out-o0` (new, `--set G_RECHECK=out`) | `reply-o0` | each M-3 (25), M-4 (16), S-2m (21), upper bounds, each search complete (1,759,994 states); shortest M-4 13 | |
| `recheck-without-the-epoch-merges-off`, `-r13-r18-off` | `reply-o0` | M-3 (25), M-4 (16), S-2m (21); and M-3 (25), M-4 (16), S-2m (19) | S-2m (20), M-3 (27), with R13 and R18 out whole; masked with R18 half out |
| `recheck-without-the-epoch-merges-off-slice` | `reply-slice` | M-2 (47), M-3 (48), M-4 (48), S-2m (43), found before the stop at 88,883,411 | masked |
| **`area-position-unchecked`** (the round's line, at the rule's definition here) | `reply-slice` MAX_AREA=8 | **M-1 (48), M-3 (48)**, found before the stop at 126,017,503 | NOT CAUGHT, masked (MF-2) |
| `area-position-unchecked-o0` (new), `-at-its-call-o0` (new), `rule-g-pos-out-o0` (new, `--set G_POS=out`) | `reply-o0` MAX_AREA=8 | M-1 (45), M-3 (45), M-5 (43); M-1 (39), M-3 (39), M-5 (49); M-1 (46), M-3 (46), M-5 (50): each found before the stop at 112 to 118 million states; shortest M-1 7 | |
| `area-position-unchecked-r11-off` | `reply-o0` MAX_AREA=8 | M-1 (47), M-3 (44), M-5 (44), found before the stop at 75,484,459 | no result: the memory cap, with no bound on an area |
| `control-o0-r11-filled-off` | `reply-o0` MAX_AREA=8 | holds, 952,356 states, the round's count | holds, 952,356 |
| `control-o0-merges-off`, `control-slice-merges-off` (R13 and R18's demotion out, the rule in) | each named | hold: 920,811 and 19,670,313 states | panicked, from the round's own edit (R18 half out, its area forgotten under a holder); here the area stays while a node is at it |
| `control-o0-r13-r18-off` | `reply-o0` | holds, 1,672,687 states, the round's count | the same |

With G-POS out a part lands each time it is taken, so even bounded at eight records an area makes the space hundreds of millions of states at `reply-slice` and `reply-o0`, and no full search of a G-POS plant ends: not there, and not at `reply-c3` either, three messages and no fault, where `control-c3-max-area` holds at 15,611 states (the control's), `area-position-unchecked-c3` fails M-1 (47) and M-3 (47) and `rule-g-pos-out-c3` M-1 (36) and M-3 (36), each found before the stop at 155 and 164 million states. Each G-POS catch above is a failure found before a stop, and the shortest run (`area-position-unchecked-o0@M-1`) is 7 steps. So no check row can pin G-POS's removal with a complete search; G-RECHECK's can (`reply-o0` with G_RECHECK=out, 1,759,994 states, complete).

### The rest of the round's plants

| Plant | Size | Caught by (steps) | The round's |
|---|---|---|---|
| `delivers-in-any-order` | `reply-c3`; `reply-slice` | M-2 (23); M-2 (29), upper bounds; shortest M-2 13 | the same |
| `refuses-without-committing` | `reply-s1` AppliedIdsOnly | M-2 (30), M-3 (30), upper bounds | the same |
| `receive-takes-a-copy-past-its-bound` | `reply-w0m1` exact | M-1 (26, upper bound; shortest 24) | the same |
| `resends-past-the-bound-and-stale-taken` | `reply-w0m1` exact | M-1 (26, upper bound; shortest 24) | the same |
| `other-app-applies-past-its-schema` | `reply-o0` | M-6 (14, upper bound; shortest 7) | the same |
| `snap-leaves-out-the-newest-record` | `reply-slice` | M-2 (55), M-3 (34), M-4 (19), S-2m (28), upper bounds; shortest M-4 12, S-2m 20 | the same shortest |
| `applies-a-redelivered-copy-without-dedup` | `reply-slice` | M-1, M-3, S-2m, found before the stop at 34,588,796 (runs thousands of steps long; no shortest run taken) | the same |
| `message-only-in-the-hosts-send` | `reply-slice` quiescence, exact | L-4 (30, upper bound; shortest 16) | the same shortest |
| `repeat-left-unanswered` | `reply-slice` quiescence | L-4 (30, upper bound; shortest 19) | the same shortest |
| **`serves-before-its-snap-is-stored`**, and `-merges-off` | `reply-slice` | **M-1 (40), M-2 (38), M-3 (32), M-4 (17), S-2m (28)**, upper bounds; with R13 and R18's demotion out, M-1 (41), M-2 (43), M-3 (33), M-4 (17), S-2m (29) | no result: the model panicked (MF-3). Here R18 keeps an area while a node views it, so the plant can be said and is caught |
| `recheck-before-the-record-is-stored` | `reply-slice` | no result: the model panics (`src/state.rs:87`), as in the round: a view past what its area stores can't be said here (R3), and the log model holds this defect | the same (MF-3), explained |
| `delivers-from-the-part-on-its-way` | `reply-slice` | M-4 (13, upper bound; shortest 7) | M-4 (15; shortest 7) |
| `next-waits-only-for-the-earlier-reply` | `reply-slice` | NOT CAUGHT (8,948,483), explained as the round: under the fence at the reply the earlier decision is in every later restore before the next message is sent | the same |
| `outcome-journaled-for-a-settled-message` | `reply-slice` | NOT CAUGHT (5,684,209, the control's), explained: `valid`'s G-DEDUP refuses the second outcome | the same |
| `serves-before-adopting` | `reply-slice` | NOT CAUGHT (8,485,281), explained: four G-CP checks keep M-5; what G-ADOPT is for is the barrier's | the same |
| `stage-without-the-cp-check`, `stage-and-valid-without-the-cp-check`, `adopt-and-both-cp-checks-out` | `reply-slice` | NOT CAUGHT (5,684,209, 5,684,209, 8,485,281), explained: `is_serving`'s G-CP backs them | the same |
| `resends-past-the-bound` | `reply-w0m1` exact | NOT CAUGHT (11,410,278), explained: the receiver's G-STALE drops a copy past the bound | the same |
| `control-c3`, `control-s1`, `control-slice-quiescence`, `control-slice-two-steals` | each named | hold: 15,611, 15,094,178, 11,280,770 and 31,636,315 states | the same |

## What did not run

`--check=fair`; random walks; `reply-n3`, `reply-e4`, `reply-self` and `reply-snap` with or without a plant (the README's larger sizes, which `../messages` ran: 42 to 48 million states each, past an hour on a shared machine); the comparison designs under the fence at the store; `control-c3-with-faults` and `control-slice-quiescence-exact`, each no result in the round at the 1,140 s limit, the same search here.
