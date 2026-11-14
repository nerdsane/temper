# Messages between actors: results of the small model

8 November 2026. The model is `messages-model` (this folder; README.md says what it is, how to run it
and the sizes). The protocol is `../../kernel-protocol.md`, section 4.3. The main case is the host's: the
fence at the reply, FENCE = `RecheckOwnerBeforeReply` with NEW_OWNER_SNAPSHOT = `BeforeFirstReply` (2.2,
4.9), the sizes named `reply-*`. Nothing here is proven: every result is "checked to" a named size, or
found by random simulation with its walks named, as protocol section 6 asks. Every run went through
`../run.sh`, and its line is in `runs.log`, which git ignores. Each run's command is its line of
`checks.txt`. These runs were all made on one source; the earlier results, for the store that fences, are
in this file's history (commit 8bdbce6).

## In short

- **With the fence at the reply every property holds at every size that finished**: M-1 to M-6, the repeated-message reply (S-2m) and L-4. Complete searches: `reply-slice`, `reply-o0`, `reply-c3`, `reply-w0m1`, `reply-s1` (15,094,178 states), `reply-snap` (12,168,801), `reply-self` (42,243,815) and `reply-n3` (48,461,874), and `reply-e4` and window sizes short of their last fault (below). L-4 as quiescence at `reply-slice`, `reply-o0`, `reply-s1` and `reply-snap`, and under A-1 to A-3 at `reply-slice` (22,561,528 states) and `reply-o0`. By 300,000 random walks each: w0, w1, o1, three messages with faults, e4 and full.
- **The default size, `reply-slice`, finishes a complete search in about a minute**: 5,684,209 states, 71 s on a machine with a load near 3 times its cores. That is about as many states as the store that fences (5,557,779 at `slice`).
- **Two new failures, both of 4.3's text under FENCE's second value.** Deliver and a repeat's answer have no test of the epoch, and a replaced holder's Load can read a stored record no holder answered. M-4 fails in 19 steps at `reply-slice` and 14 at `reply-o0` (F-M9). S-2m fails in 28 and 18 steps, and M-3 after it (F-M10). The FENCE row's words and the host's seam both already say every reply and send is checked, so the model takes that as its main case and each property holds with it; the text of 4.3, 4.2 and R-14 needs to follow. Proposed text is under Findings.
- **The four places the model lagged the text are closed.** A message's id comes from the actor and the commit's position (F-M4): the runs that failed M-1 and M-3 now hold. A node re-reads a compacted position from the copy (F-M6). The test app lets a Send to another actor commit under cp 1 (F-M1). Tick runs as 2.1 now writes it (F-M2). Two of those rules turn out not to act on the host: with the fence at the reply no Send commits late, and no re-read reaches a compacted position.
- **The comparison holds.** Every row of the stateright BASELINE for these sizes gives the same state count and the same results under the three log designs, so the changes moved nothing they should not.
- **All 12 race models behave as required**, one or two per finding: each holds with its rule, with its witnesses reached, and fails with its rule removed.
- **Stopped, so no result**: `r-self-q`, `r-w0-nofail`, `r-w0`, `r-e4` and `r-e4-merged`. Each stopped at the 1,140 s limit, on a machine other checks were sharing, and found no failure before it stopped. A stopped run is not a pass.

## Results

Each row is one run of `checks.txt`, by its name there. `reply-<size>` is the fence at the reply.

- **Results**: `checked` (no state of the search breaks it, and every witness it needs was reached),
  `checked*` (the same, and it assumes every clock within SKEW: M-1 with a finite WINDOW), `FAILS`,
  `vacuous` (no state breaks it, and a witness it needs was not reached, or cannot occur at the size).
- **Search**: "DFS+sym, complete" is every reachable state up to node symmetry (R17). "BFS, complete" has
  no symmetry. "simulation" is that many random walks of at most 400 steps, seed 11: no walk failing is
  all it says. "fair-cycle search" is L-4 under A-1 to A-3 over the whole graph, no symmetry. "shortest
  run" is the one-thread BFS that stops at the first failure or witness.
- **Times** come from a machine other agents' checks were sharing, with a load near 3 times its cores for
  most of these runs, so they are upper bounds.
- **The label** of each result is: "<result> messages <size> (<search>), <fence or LOG_DESIGN>; other second
  values: <named>", with L-4 "checked as quiescence" (rows ending `-q`) or "under A-1, A-2, A-3" (rows ending
  `-fair`), and the cuts: MAX_BATCH 1 with no Flush; START=held where the size has it. Each `runs.log` line
  has it whole.

### The main case: the fence at the reply

| Run | Size | Search | Results | States | s |
|---|---|---|---|---|---|
| r-slice | reply-slice | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 5,684,209 | 70.7 |
| r-slice-q | reply-slice | DFS+sym, complete | L-4 checked | 11,280,770 | 163.7 |
| r-o0 | reply-o0 WORK=SendO | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 487,691 | 7.6 |
| r-o0-exact | reply-o0 WORK=SendO WITNESS=exact | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 4,522,595 | 49.8 |
| r-o0-q | reply-o0 WORK=SendO | DFS+sym, complete | L-4 checked | 960,416 | 12.0 |
| r-o0-fair | reply-o0 WORK=SendO | fair-cycle search, complete | L-4 checked | 1,501,824 (graph) | 41.5 |
| r-c3 | reply-c3 | DFS+sym, complete | M-1 vacuous, M-2 checked, M-3 checked, M-4 vacuous, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 15,611 | 0.4 |
| r-w0m1 | reply-w0m1 | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 4,432,854 | 54.0 |
| r-w0m1-exact | reply-w0m1 WITNESS=exact | DFS+sym, complete | M-1 checked*, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-MRt | 9,008,106 | 55.1 |
| r-w0m1-q | reply-w0m1 | DFS+sym, complete | L-4 vacuous; not reached: W-L4 | 4,432,854 | 31.6 |
| r-idfix | reply-o1 WORK=SendO SKEW=0 MSG_BOUND=1 WINDOW=2 MAX_CRASHES=0 MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 vacuous, M-5 vacuous, M-6 vacuous, S-2m vacuous; not reached: W-M1, W-M1w, W-M5, W-MRt | 8,490 | 0.2 |
| r-idfix-s2 | reply-o1 WORK=SendO MAX_TIME=6 MAX_CRASHES=0 MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 vacuous, M-5 vacuous, M-6 vacuous, S-2m vacuous; not reached: W-M1, W-M1w, W-M5, W-MRt | 3,805,938 | 29.9 |
| r-slice-fair | reply-slice | fair-cycle search, complete | L-4 checked | 22,561,528 (graph) | 949.6 |
| r-s1 | reply-s1 | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 15,094,178 | 203.0 |
| r-s1-q | reply-s1 | DFS+sym, complete | L-4 checked | 29,799,716 | 585.4 |
| r-snap | reply-snap | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 vacuous, M-5 checked, S-2m checked; not reached: W-M4 | 12,168,801 | 174.4 |
| r-snap-q | reply-snap | DFS+sym, complete | L-4 checked | 24,208,410 | 223.6 |
| r-self | reply-self | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 42,243,815 | 540.0 |
| r-self-q | reply-self | DFS+sym, **stopped** | L-4 no result | > 56,930,961 | 1,140 |
| r-w0-nofail | reply-w0 MAX_CRASHES=0 MAX_STEALS=0 | DFS+sym, **stopped** | no result | > 120,895,521 | 1,140 |
| r-w0 | reply-w0 | DFS+sym, **stopped** | no result | > 53,321,184 | 1,140 |
| r-e4 | reply-e4 | DFS+sym, **stopped** | no result | > 44,860,542 | 1,140 |
| r-e4-merged | reply-e4 WITNESS=merged | DFS+sym, **stopped** | no result | > 59,202,666 | 1,140 |
| r-n3 | reply-n3 | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 48,461,874 | 1088.1 |
| r-self-nodrop | reply-self MAX_DROPS=0 | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 checked, M-4 vacuous, M-5 checked, S-2m checked | 8,955,481 | 159.3 |
| r-n3-nodrop | reply-n3 MAX_DROPS=0 | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 vacuous, M-5 checked, S-2m checked | 11,007,914 | 353.4 |
| r-e4-nodrop | reply-e4 WITNESS=merged MAX_DROPS=0 | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 vacuous, M-5 checked, S-2m checked | 23,717,725 | 687.0 |
| r-w0-nodrop | reply-w0 MAX_CRASHES=0 MAX_STEALS=0 MAX_DROPS=0 | DFS+sym, complete | M-1 vacuous, M-2 checked, M-3 vacuous, M-4 vacuous, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 64,770,456 | 1079.1 |
| r-sim-w0 | reply-w0 | simulation (300,000 walks, depth 400) | M-1 vacuous, M-2 checked, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-M1w, W-MRt, W-M1c | 7,991,388 visited | 33.6 |
| r-qsim-w0 | reply-w0 | simulation (300,000 walks, depth 400) | L-4 checked | 7,991,388 visited | 23.1 |
| r-sim-w1 | reply-w1 | simulation (300,000 walks, depth 400) | M-1 checked*, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 8,755,271 visited | 78.0 |
| r-qsim-w1 | reply-w1 | simulation (300,000 walks, depth 400) | L-4 checked | 8,755,271 visited | 63.0 |
| r-sim-o1 | reply-o1 | simulation (300,000 walks, depth 400) | M-1 vacuous, M-2 vacuous, M-3 checked, M-4 checked, M-5 checked, M-6 checked, S-2m checked; not reached: W-M1w | 10,083,435 visited | 83.8 |
| r-qsim-o1 | reply-o1 | simulation (300,000 walks, depth 400) | L-4 checked | 10,083,435 visited | 58.5 |
| r-sim-c3f | reply-c3 MAX_CRASHES=1 MAX_STEALS=1 MAX_DROPS=1 | simulation (300,000 walks, depth 400) | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 14,074,943 visited | 67.5 |
| r-sim-e4 | reply-e4 | simulation (300,000 walks, depth 400) | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 12,865,321 visited | 61.7 |
| r-sim-full | reply-full | simulation (300,000 walks, depth 400) | M-1 vacuous, M-2 checked, M-3 checked, M-4 checked, M-5 checked, M-6 checked, S-2m vacuous; not reached: W-M1w, W-MRt, W-M1c | 11,441,789 visited | 72.1 |
| r-qsim-full | reply-full | simulation (300,000 walks, depth 400) | L-4 checked | 11,354,186 visited | 66.7 |

"Stopped" rows reached the 1,140 s limit with no failure found: no result. That is `r-self-q`, `r-w0-nofail`, `r-w0`, `r-e4` and `r-e4-merged`: `reply-self` for L-4, the window size with and without faults, and epoch 4 with drops.

Where a size stopped, the row with one fault less ran as large as fit. `reply-e4` and `reply-w0` keep their takeovers or their window that way, and `r-e4-nodrop`, `r-n3-nodrop`, `r-self-nodrop` and `r-w0-nodrop` are complete. Vacuous rows: M-2 where no receiver gets two messages (self, o0, w0m1). M-3 where no message can be applied (W-M3l at w0, whose workload has no Spawn) or no Send(C, ..) is sent (o0). M-4 where no drop can happen, or at `reply-snap` and `reply-o0`, where the merged ghost hid W-M4 and the shortest run reaches it (`sh-wm4-r`; `r-o0-exact` checks M-4 with it). M-5 where no message goes to an actor of the same app. S-2m and M-1 where no takeover can happen, or at the sizes where W-M1 itself needs one. `r-idfix` and `r-idfix-s2` have no fault at all: their point is W-M1k, reached, with no state failing.

### The comparison: the store fences, at the fast sizes

P is PerNodeLogSealed, Z ZoneFollowers, F is Raft. `p-slice`, `z-slice` and `f-slice` give the same state
counts as before this version (5,557,779, 4,640,927 and 6,082,663), so at the slice the new id, app rule
and Tick rule change nothing a search can see, as they should: no key commits twice there, every Send is to
g, and no step reads time.

| Run | Size | Search | Results | States | s |
|---|---|---|---|---|---|
| p-slice | slice | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 5,557,779 | 106.3 |
| z-slice | slice | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 4,640,927 | 78.9 |
| f-slice | slice | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 6,082,663 | 119.2 |
| p-slice-q | slice | DFS+sym, complete | L-4 checked | 11,115,558 | 229.7 |
| z-slice-q | slice | DFS+sym, complete | L-4 checked | 9,281,854 | 200.1 |
| f-slice-q | slice | DFS+sym, complete | L-4 checked | 12,165,326 | 309.0 |
| p-o0 | o0 WORK=SendO | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 479,170 | 15.8 |
| z-o0 | o0 WORK=SendO | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 343,883 | 4.2 |
| f-o0 | o0 WORK=SendO | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 523,817 | 14.5 |
| p-o0-exact | o0 WORK=SendO WITNESS=exact | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 9,389,589 | 192.9 |
| z-o0-exact | o0 WORK=SendO WITNESS=exact | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 3,189,992 | 59.5 |
| f-o0-exact | o0 WORK=SendO WITNESS=exact | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 6,201,337 | 142.9 |
| p-o0-q | o0 WORK=SendO | DFS+sym, complete | L-4 checked | 958,339 | 27.3 |
| z-o0-q | o0 WORK=SendO | DFS+sym, complete | L-4 checked | 687,765 | 15.3 |
| f-o0-q | o0 WORK=SendO | DFS+sym, complete | L-4 checked | 1,047,633 | 31.7 |
| p-o0-fair | o0 WORK=SendO | fair-cycle search, complete | L-4 checked | 1,329,927 (graph) | 81.3 |
| z-o0-fair | o0 WORK=SendO | fair-cycle search, complete | L-4 checked | 906,453 (graph) | 31.2 |
| f-o0-fair | o0 WORK=SendO | fair-cycle search, complete | L-4 checked | 1,429,525 (graph) | 78.0 |
| p-c3 | c3 | DFS+sym, complete | M-1 vacuous, M-2 checked, M-3 checked, M-4 vacuous, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 9,885 | 0.4 |
| z-c3 | c3 | DFS+sym, complete | M-1 vacuous, M-2 checked, M-3 checked, M-4 vacuous, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 9,885 | 0.4 |
| f-c3 | c3 | DFS+sym, complete | M-1 vacuous, M-2 checked, M-3 checked, M-4 vacuous, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 9,885 | 0.8 |
| p-w0m1 | w0m1 | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 2,214,795 | 22.7 |
| z-w0m1 | w0m1 | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-M1, W-MRt | 2,291,115 | 32.8 |
| f-w0m1 | w0m1 | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-M1, W-M1w, W-MRt | 1,107,666 | 12.9 |
| p-w0m1-exact | w0m1 WITNESS=exact | DFS+sym, complete | M-1 checked*, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-MRt | 5,206,365 | 62.9 |
| z-w0m1-exact | w0m1 WITNESS=exact | DFS+sym, complete | M-1 checked*, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-MRt | 5,282,685 | 59.6 |
| f-w0m1-exact | w0m1 WITNESS=exact | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 checked, S-2m vacuous; not reached: W-M1w, W-MRt | 2,583,960 | 34.1 |
| p-idfix | o1 WORK=SendO SKEW=0 MSG_BOUND=1 WINDOW=2 MAX_CRASHES=0 MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 | DFS+sym, complete | M-1 vacuous, M-2 vacuous, M-3 vacuous, M-4 vacuous, M-5 vacuous, M-6 vacuous, S-2m vacuous; not reached: W-M1, W-M1w, W-M5, W-MRt | 4,853 | 0.2 |
| z-tailfix | o1 WORK=SendO MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 | BFS, complete | L-4 checked | 5,746,665 | 90.7 |
| f-tailfix | o1 WORK=SendO MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 | BFS, complete | L-4 checked | 2,476,197 | 43.5 |

Every state count above that a row of the stateright BASELINE names is the same as there, and so are the results: `slice`, `o0`, `o0` with the exact ghost, and each as quiescence, under each design, and `o0` under fairness. `p-idfix` is the run that failed M-3 in 11 steps before this version.

### The findings' shortest runs

| Run | Size | Search | Results | States | s |
|---|---|---|---|---|---|
| sh-tail-z | o1 WORK=SendO MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 TICK_TO=first-bound | shortest run | L-4 FAILS in 17 steps | 2,661,314 | 95.2 |
| sh-tail-f | o1 WORK=SendO MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 TICK_TO=first-bound | shortest run | L-4 FAILS in 16 steps | 1,067,712 | 34.7 |
| sh-tail-r | reply-o1 WORK=SendO MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 TICK_TO=first-bound | shortest run, complete | L-4: none found | 9,418,857 | 524.0 |
| sh-late-z | o1 WORK=SendO MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 WITNESS=exact | shortest run | W-L4t reached in 7 steps | 28,810 | 0.5 |
| sh-cp1-r | reply-slice WITNESS=exact | shortest run | W-M5 reached in 18 steps | 1,472,493 | 50.0 |
| sh-cp1-p | slice WITNESS=exact | shortest run | W-M5 reached in 11 steps | 278,943 | 7.1 |
| sh-record-r | reply-snap START=held WORK=SendC MAX_CRASHES=0 MAX_STEALS=0 REPEAT_ANSWER=FromRecord | shortest run | L-4 FAILS in 11 steps | 487 | 0.0 |
| sh-record-p | snap START=held WORK=SendC MAX_CRASHES=0 MAX_STEALS=0 REPEAT_ANSWER=FromRecord | shortest run | L-4 FAILS in 9 steps | 513 | 0.0 |
| sh-recommit-r | reply-o1 WORK=SendO SKEW=0 MSG_BOUND=1 WINDOW=2 MAX_CRASHES=0 MAX_STEALS=0 MAX_DROPS=0 MAX_DEPLOYS=0 MAX_SKEWS=0 WITNESS=exact | shortest run | W-M1k reached in 7 steps | 391 | 0.0 |
| sh-unsent-r | reply-w0 START=held MAX_CRASHES=0 MAX_STEALS=0 WITNESS=exact | shortest run | W-U2 reached in 12 steps | 1,441,388 | 23.9 |
| sh-unsent2-r | reply-w0 START=held MAX_CRASHES=0 MAX_STEALS=0 WITNESS=exact | shortest run | W-U3 reached in 13 steps | 2,491,917 | 52.9 |
| sh-unsent-p | w0 START=held MAX_CRASHES=0 MAX_STEALS=0 WITNESS=exact | shortest run | W-U2 reached in 10 steps | 970,378 | 19.5 |
| sh-unsent2-p | w0 START=held MAX_CRASHES=0 MAX_STEALS=0 WITNESS=exact | shortest run | W-U3 reached in 11 steps | 1,826,169 | 43.7 |
| sh-compacted-p | snap START=held WORK=SendC WITNESS=exact | shortest run | W-BB reached in 9 steps | 45,987 | 0.9 |
| sh-replaced-p | slice WITNESS=exact | shortest run | W-SD reached in 6 steps | 3,843 | 0.1 |
| sh-amo-r | reply-slice START=held MAX_CRASHES=0 MAX_STEALS=0 MAX_DROPS=0 MSG_SEND=AtMostOnce | shortest run | M-2 FAILS in 11 steps | 22,252 | 0.5 |
| sh-amo-p | slice START=held MAX_CRASHES=0 MAX_STEALS=0 MAX_DROPS=0 MSG_SEND=AtMostOnce | shortest run | M-2 FAILS in 8 steps | 5,491 | 0.1 |
| sh-refusal3-r | reply-s1 MSG_REFUSAL=AppliedIdsOnly | shortest run | M-3 FAILS in 12 steps | 277,990 | 7.7 |
| sh-refusal2-r | reply-s1 MSG_REFUSAL=AppliedIdsOnly | shortest run | M-2 FAILS in 20 steps | 4,214,676 | 215.9 |
| sh-refusal3-p | s1 MSG_REFUSAL=AppliedIdsOnly | shortest run | M-3 FAILS in 10 steps | 195,217 | 5.7 |
| sh-refusal2-p | s1 MSG_REFUSAL=AppliedIdsOnly | shortest run | M-2 FAILS in 15 steps | 2,139,369 | 95.0 |
| sh-send-gate | reply-slice REPLY_CHECK=CommittedRecordsOnly | shortest run | M-4 FAILS in 19 steps | 1,879,749 | 47.8 |
| sh-send-gate-o0 | reply-o0 WORK=SendO REPLY_CHECK=CommittedRecordsOnly | shortest run | M-4 FAILS in 14 steps | 237,584 | 7.7 |
| sh-repeat-gate | reply-slice REPLY_CHECK=CommittedRecordsOnly | shortest run | S-2m FAILS in 28 steps | 13,365,349 | 497.7 |
| sh-repeat-gate-o0 | reply-o0 WORK=SendO REPLY_CHECK=CommittedRecordsOnly | shortest run | S-2m FAILS in 18 steps | 637,420 | 36.3 |
| sh-repeat-gate-m3 | reply-slice REPLY_CHECK=CommittedRecordsOnly | shortest run | M-3 FAILS in 30 steps | 18,281,285 | 920.4 |
| sh-wm4-r | reply-o0 WORK=SendO WITNESS=exact | shortest run | W-M4 reached in 6 steps | 4,578 | 0.1 |
| sh-carry-r | reply-slice WITNESS=exact | shortest run | W-CARRY reached in 9 steps | 40,931 | 0.5 |
| sh-cut-r | reply-slice WITNESS=exact | shortest run | W-CUT reached in 10 steps | 71,521 | 0.7 |
| sh-again-r | reply-slice WITNESS=exact | shortest run | W-M1c reached in 23 steps | 5,693,875 | 224.2 |
| sh-mr-r | reply-snap WITNESS=exact | shortest run | W-MR reached in 20 steps | 2,708,745 | 184.7 |

### Second values of the named choices, with the fence at the reply

Each choice of 2.2 that acts in 4.3's steps, alone. "Expected" is what its row says should fail.

| Run | Size | Search | Results | States | s |
|---|---|---|---|---|---|
| v-order | reply-slice MSG_ORDER=Unordered | DFS+sym, complete | M-1 checked, M-2 **FAILS**, M-3 checked, M-4 vacuous, M-5 checked, S-2m checked; not reached: W-M4 | 14,544,263 | 340.4 |
| v-rejection | reply-o0 WORK=SendO REJECTION=DroppedIfUndeclared | DFS+sym, complete | M-1 checked, M-2 vacuous, M-3 vacuous, M-4 checked, M-5 vacuous, M-6 checked, S-2m checked; not reached: W-M5 | 487,691 | 7.3 |
| v-rejection-q | reply-o0 WORK=SendO REJECTION=DroppedIfUndeclared | DFS+sym, complete | L-4 checked | 960,416 | 20.2 |
| v-kept | reply-w0 DEDUP_MEMORY=KeptForever | DFS+sym, complete | M-1 checked, M-2 checked, M-3 checked, M-4 checked, M-5 checked, S-2m checked | 11,368,423 | 254.2 |
| v-kept-q | reply-w0 DEDUP_MEMORY=KeptForever | DFS+sym, complete | L-4 checked | 22,561,545 | 797.3 |
| v-takeover-fair | reply-o0 WORK=SendO TAKEOVER=WhenNextNeeded | fair-cycle search, complete | L-4 **FAILS** | 1,501,824 (graph) | 75.2 |
| v-refusal-s1 | reply-s1 MSG_REFUSAL=AppliedIdsOnly | DFS+sym, complete | M-1 checked, M-2 **FAILS**, M-3 **FAILS**, M-4 checked, M-5 checked, S-2m checked | 39,298,430 | 867.0 |
| v-refusal-sim | reply-w1 MSG_REFUSAL=AppliedIdsOnly | simulation (300,000 walks, depth 400) | M-1 vacuous, M-2 **FAILS**, M-3 **FAILS**, M-4 checked, M-5 checked, S-2m checked; not reached: W-M1w | 8,744,941 visited | 69.5 |
| v-amo-sim | reply-w1 MSG_SEND=AtMostOnce | simulation (300,000 walks, depth 400) | M-1 vacuous, M-2 **FAILS**, M-3 checked, M-4 checked, M-5 checked, S-2m vacuous, AMO-1 checked; not reached: W-M1w, W-MRt | 10,406,705 visited | 111.0 |
| v-amo-qsim | reply-w1 MSG_SEND=AtMostOnce | simulation (300,000 walks, depth 400) | L-4 checked | 10,406,705 visited | 86.5 |
| v-poll-sim | reply-w1 CHANGE_TAKES_EFFECT=WithinPollPeriod | simulation (300,000 walks, depth 400) | M-1 checked*, M-2 checked, M-3 checked, M-4 checked, M-5 **FAILS**, S-2m checked | 16,295,455 visited | 111.5 |

| Choice (DIFF) | Second value | Row's expectation | Seen |
|---|---|---|---|
| MSG_ORDER (DIFF-13) | Unordered | M-2 is dropped | M-2 FAILS, as expected; all else holds (`v-order`) |
| MSG_REFUSAL (new row) | AppliedIdsOnly | a late copy of a refused message applied after its sender journaled refused (M-3), and M-2 | M-3 and M-2 FAIL, as expected (`v-refusal-s1`, `v-refusal-sim`; shortest 12 and 20 steps, `sh-refusal3-r`, `sh-refusal2-r`) |
| REJECTION (DIFF-15) | DroppedIfUndeclared | L-4 with `ended` | no failure, as expected (`v-rejection`, `v-rejection-q`) |
| DEDUP_MEMORY (DIFF-14) | KeptForever | M-1 with no clock assumption; L-4 without unknown | no failure, as expected (`v-kept`, `v-kept-q`) |
| MSG_SEND (DIFF-12) | AtMostOnce | the kernel sends each message once (AMO-1); M-1 counts Apply only; M-2 dropped | AMO-1, M-3 to M-5 and L-4 hold; M-2 FAILS, as expected (`v-amo-sim`, `v-amo-qsim`; shortest 11 steps, `sh-amo-r`); M-1 and S-2m are vacuous in the walks, as their witnesses need a repeat through the kernel's index or a window the walks did not reach |
| CHANGE_TAKES_EFFECT (DIFF-25) | WithinPollPeriod | M-5 replaced by the poll promise | M-5 FAILS, as expected (`v-poll-sim`). POLL-1 is not checked under the fence at the reply (What is not covered) |
| TAKEOVER (DIFF-28) | WhenNextNeeded | L-4 fails: pending work nothing outside asks for is never resumed | L-4 FAILS, as expected (`v-takeover-fair`) |

## Findings

Each finding has its shortest run: `--mode=shortest`, a breadth-first search on one thread that stops at the first state where the property fails or the witness holds, so no shorter run of the model shows it. Nodes are named as the output prints them, n0 and n1, and n0 starts as Holder at a held size. F-M1 to F-M8 were each read against the protocol's text as it now stands; section 9 of the protocol has each change. F-M9 and F-M10 are new, and no refuter has tried them.

| Finding | Where it stands |
|---|---|
| F-M1 no message carries a control position | in the protocol and the model |
| F-M2 Tick's bound is too short after a late recoverTail | in the protocol and the model; no such route with the fence at the reply |
| F-M3 a repeat after a snapshot cannot be answered | in the protocol and the model |
| F-M4 a key committed again reuses its message's id | in the protocol, and now run in the model, where it holds |
| F-M5 a message can end unknown unsent while its receiver serves | R-8 keeps way (a), for Sesh to confirm or choose (b) |
| F-M6 Sync re-reads a compacted position | in the protocol and the model; not reachable with the fence at the reply |
| F-M7 two rows of 2.2 leave out M-2 | in the protocol; both failures repeat |
| F-M8 a replaced holder may deliver | in the protocol, as R-14, for the store that fences |
| **F-M9** a send from a replaced holder needs the reply check | **new: M-4 fails as 4.3 is written. For the protocol's owner** |
| **F-M10** a repeat's answer needs the reply check | **new: S-2m and M-3 fail as 4.3 is written. For the protocol's owner** |

### New: F-M9 and F-M10

**F-M9. A send from a replaced holder needs the reply check, and 4.3 says it has none (4.3 Deliver, 4.2 Load, 4.9, R-14; M-4).** FENCE's row says a holder "answers, replies or sends anything for a record only after a separate Recheck step". But 4.9's Recheck is defined only for a part the node has in flight, and 4.3 says "Deliver has no epoch test", and that after an Unload and a Load the view "may hold messages committed after it lost the actor", which is safe because "each copy is of a confirmed commit". With the fence at the reply that last clause is false: a Load reads `restore(a)`, which can hold a stored Send that no holder rechecked and that a pending `Snap` leaves out. The message is then on the wire from a commit no later restore holds, and M-4 fails. A receiver can decide it, and the sender's log never holds it. `REPLY_CHECK=CommittedRecordsOnly` is 4.3 and 4.9's Recheck as written.

Shortest run: `sh-send-gate-o0` (`reply-o0`, WORK=SendO, REPLY_CHECK=CommittedRecordsOnly): 14 steps, 237,584 states. At `reply-slice`, from a free start, 19 steps (`sh-send-gate`, 1,879,749 states): the same run after n0 first takes b.

```
 1. Acquire(1, b)     n1 steals b from n0, its Holder since the start: epoch 2. n0 does not know
 2. Recover(1, b)     n1 reads the restore, empty, and stages its Snap
 3. StoreReceive      n1's Snap
 4. Recheck(1, b)
 5. Recover(1, b)     n1 is Holder
 6. Request(1, k1)    n1 stages a Send. The part is on the wire
 7. Crash(1)          the part stays on the wire
 8. Restart(1)
 9. Acquire(1, b)     n1's next life: epoch 3. A reclaim raises the epoch (OPEN-1)
10. Recover(1, b)     n1 reads the restore, still empty, and stages its Snap
11. StoreReceive      the Send lands in epoch 2's area, so restore(b) holds it, and no one answered it
12. Reload(0, b)      n0, replaced and still Holder, loads it: Load has no epoch check (4.2)
13. Deliver(0, m)     n0 sends m: Deliver has no epoch test (4.3), and m is pending in n0's view
14. StoreReceive      epoch 3's Snap lands, and restore(b) is empty. Msg(m) is on the wire from no commit: M-4 fails
```

**Proposed text.** 4.3 Deliver, as 4.5's Barrier already has it: `when FENCE = AtAppend, or epoch[n][a] = store.epoch[a]  -- G-RECHECK: a's epoch record read again`. R-14 and 4.3's paragraph on Deliver then say: under FENCE's second value a replaced holder sends nothing new; a copy that passed the check may still arrive, and the receiver answers it from its index. G-RECHECK's row in 4.10 adds Deliver and Receive. With this in the model M-4 holds at every size (the tables above), and the race is `a_send_rechecks_the_owner`. The host's seam says the same ("its replies and unconfirmed sends never leave"), so what remains is a conformance scenario: a resend from the outbox passes the check.

**F-M10. So does a repeat's answer (4.3 Receive's first branch, G-MDEDUP, 4.2, 4.9; S-2 for a repeat, SC-5(b), M-3).** The same Load gives a replaced holder an index entry for a stored decision no holder rechecked. 4.3 answers the copy from it, with no epoch test. A later `Snap` leaves the decision out. The reply names a decision no restore holds, so S-2m fails, the sender journals an outcome its receiver never decided, so M-3 fails, and the next owner may decide the message the other way. 4.2's "its receipts and repeat answers come from confirmed records" is false here, as in the log model's F-L2.

Shortest runs, `REPLY_CHECK=CommittedRecordsOnly`: `sh-repeat-gate-o0` (`reply-o0`, WORK=SendO): S-2m fails in 18 steps, 637,420 states. At `reply-slice`, 28 steps (`sh-repeat-gate`, 13,365,349 states); M-3 fails two steps later, once the sender journals the reply (`sh-repeat-gate-m3`, 30 steps, 18,281,285 states).

```
 1. Request(0, k1)     n0 stages Send(O, Ping)
 2. Acquire(1, o)      n1 steals o from n0: epoch 2
 3. Recover(1, o)      n1 stages its Snap
 4. StoreReceive       the Send lands
 5. Recheck(0, b)
 6. Deliver(0, m)      m is on the wire
 7. StoreReceive       n1's Snap
 8. Recheck(1, o)
 9. Recover(1, o)      n1 is Holder of o
10. Receive(1, o, m)   n1 stages Apply(m)
11. Crash(1)           the part stays on the wire
12. Restart(1)
13. Acquire(1, o)      n1's next life: epoch 3
14. Recover(1, o)      n1 reads the restore, empty, and stages its Snap
15. StoreReceive       Apply(m) lands in epoch 2's area, so restore(o) holds it, and no one answered it
16. Reload(0, o)       n0, replaced at o and still Holder, loads it
17. StoreReceive       epoch 3's Snap lands, and restore(o) is empty
18. Receive(0, o, m)   n0 answers applied from its index entry: S-2m fails
```

**Proposed text.** 4.3 Receive's first branch: `when FENCE = AtAppend, or epoch[n][a] = store.epoch[a]  -- G-RECHECK` before it adds the reply; the same for 3.10's answers from the applied ids and from memory under the second values of MSG_SEND and MSG_REFUSAL. 4.2's sentence is restated for FENCE's second value. The race is `a_repeat_answer_rechecks_the_owner`. A conformance scenario should check that the host's check covers a handler that wrote nothing.

**What did not fail.** With both in place, no property fails at any size that finished, and a replaced holder's late write is harmless in both directions: W-CARRY reaches a new owner's Snap that carries a record stored after the epoch moved, and W-M1c a stored decision that a later Snap left out, with its message decided again, and M-1 and M-3 hold through both.

### Older findings, against the current text

**F-M1. The app gives G-CP a message to check** (3.1, 3.2, 4.10; M-5). Fixed in the protocol, and now in the model: `Send(y, op2)` needs v < 1 only for y = B. R6, the model's own way round this, is gone. W-M5 (a message from a commit with cp 1, decided) is reached at the slice under both fences (`sh-cp1-r`, `sh-cp1-p`). Races: `a_send_to_another_actor_may_carry_the_new_position` and `receive_waits_for_the_senders_position`.

**F-M2. Tick's bound** (2.1, 4.9, 5.3; L-4). Now as 2.1 writes it. Under `ZoneFollowers` and `Raft` the first bound alone still fails L-4 through recoverTail: `sh-tail-z`, `sh-tail-f`. With 2.1's text they hold, and W-L4t reaches the route: `z-tailfix`, `f-tailfix`, `sh-late-z`. **With the fence at the reply the route is gone**: a new owner stages only its Snap, so no Send commits after MAX_TIME + SKEW, and the first bound is enough (`sh-tail-r`). Race: `time_runs_on_while_a_message_waits`.

**F-M3. A repeat's answer reads the index entry** (3.2, R-12, 4.7; L-4). The model's default; `REPEAT_ANSWER=FromRecord` is the old text. L-4 fails with it under both fences: `sh-record-p`, `sh-record-r`. Race: `a_repeat_is_answered_from_the_index_entry`.

**F-M4. A message's id comes from the actor and the commit's position** (3.2, R-13; M-1, M-3). Now in the model; section 9 said no model had run it. The runs that failed M-1 and M-3 now hold, with W-M1k reached (a Send whose key committed again, under a new id): `p-idfix`, `r-idfix`, and at S2's constants `r-idfix-s2`, each complete. Under the fence at the reply a commit keeps its position in every restore, since a list only grows at its end, so its id holds there too. A commit a Snap left out can share its key and position with a later commit, and so an id; that is safe only because G-RECHECK stops the first one's message from leaving (F-M9). Race: `each_commit_gets_its_own_message_id`.

**F-M5. A message can end unknown unsent while its receiver serves** (4.3, R-8). The protocol keeps way (a) and documents it; the model does the same. W-U2 and W-U3 are still reached under both fences: `sh-unsent-r`, `sh-unsent2-r`, `sh-unsent-p`, `sh-unsent2-p`. Way (b) has not been run. Race: `a_message_held_behind_its_bound_still_ends`, whose rule is that EndUnknown ends a message that was never sent.

**F-M6. Sync's re-read of a compacted position** (3.3, 4.1, SC-6's witness). Below `store.base` the read is of `store.copy`, which holds the part (G-SNAPCOVER); the model keeps every record (3.3) and takes Ship as free (R9), so both are the same array, and `sh-compacted-p` reaches the read. **With the fence at the reply the read cannot happen**: a holder's Snapshot is at most its view's length, its part in flight is at that length or past it, and only that holder writes its area, so no compaction passes its own part; a replaced holder's re-read never gets past G-RECHECK. Race: `sync_reads_a_compacted_position_from_the_copy`.

**F-M7. Two rows of 2.2 name M-2** (MSG_SEND, MSG_REFUSAL). Both failures repeat under both fences: `sh-amo-p`, `sh-amo-r`, `sh-refusal3-p`, `sh-refusal3-r`, `sh-refusal2-p`, `sh-refusal2-r`. Races: `the_next_message_waits_for_the_earlier_outcome`, `a_refusal_is_committed`.

**F-M8. A replaced holder may deliver** (4.3, R-14). Still true with the store fencing (`sh-replaced-p`), and harmless: every copy is of a confirmed commit, and the receiver dedupes. With the fence at the reply it is F-M9. Race: `a_replaced_holders_copy_meets_the_dedup_index`, whose rule is G-MDEDUP.

## The race models

`../run.sh messages/races check`: 12 of 12 as required, each search exhaustive at the race's own size, 3 to 22 states with the rule in place, under a second each. Each row's run is the shortest with the rule removed. Each has a field `rule` that removes its rule.

| Race | Rule | Fails with the rule removed | Steps |
|---|---|---|---|
| `a_send_to_another_actor_may_carry_the_new_position` | F-M1, 3.2's allowed | a_change_refuses_only_bs_intent_to_itself | 3 |
| `receive_waits_for_the_senders_position` | F-M1, G-CP, M-5 | every_decision_is_at_or_after_its_senders_position | 1 |
| `time_runs_on_while_a_message_waits` | F-M2, 2.1, L-4 | at_rest_every_committed_message_has_ended | 2 |
| `a_repeat_is_answered_from_the_index_entry` | F-M3, R-12, G-MDEDUP, L-4 | at_rest_the_message_has_its_outcome | 3 |
| `each_commit_gets_its_own_message_id` | F-M4, R-13, M-3 | each_message_has_at_most_one_outcome | 6 |
| `a_message_held_behind_its_bound_still_ends` | F-M5, R-8, L-4 | at_rest_every_message_has_ended | 1 |
| `sync_reads_a_compacted_position_from_the_copy` | F-M6, 3.3, G-ACK | a_stored_part_is_never_taken_for_lost | 3 |
| `a_refusal_is_committed` | F-M7, R-1, MSG_REFUSAL, M-3 | refused_means_the_message_never_applied | 4 |
| `the_next_message_waits_for_the_earlier_outcome` | F-M7, MSG_SEND, G-ORDER, M-2 | messages_are_decided_in_sender_log_order | 2 |
| `a_replaced_holders_copy_meets_the_dedup_index` | F-M8, R-14, G-MDEDUP, M-1 | each_message_is_decided_at_most_once | 4 |
| `a_send_rechecks_the_owner` | F-M9, G-RECHECK on Deliver, M-4 | messages_come_only_from_commits | 4 |
| `a_repeat_answer_rechecks_the_owner` | F-M10, G-RECHECK on G-MDEDUP, S-2m, M-3 | every_answer_names_a_decision_in_the_restore | 4 |

## Checks of the model itself

**The store-fencing comparison repeats the baseline.** See the note under its table. That is the check that the new ids, the app's rule and the Tick rule moved nothing at those sizes.

**The merges of the fence at the reply (R12's ranks, R13, R15's and R11's cut-off rules, R18) were switched off** in a temporary copy, not kept, and the same properties searched. The same results and witnesses: `reply-c3` 15,611 states with the merges off, the same as on; `reply-w0m1` 4,432,854, the same as on, since neither has a takeover; `reply-o0` 3,839,576 against 487,691; `reply-o0` as quiescence 7,679,152 against 960,416. `reply-slice` with the merges off stopped at its 1,140 s limit at 46,817,400 states, against 5,684,209: no result, and no failure found before it stopped.

**Plants.** The author planted one-line changes in temporary copies of the main model, and searched `reply-slice` for the shortest run. Each was caught by the property named. This is the author's own check of the properties' reach, not the independent plant round the protocol asks for (4.10). The copies are not kept; each change is below.

| Plant | Caught by | Shortest run |
|---|---|---|
PLANT_ROWS

The first row went uncaught until the plant also lifted R13, which clears a stale node's part because Recheck can never pass for it. So R13 and R18 are exact only with G-RECHECK in place, and a plant of that rule has to take them with it. PLANT_NOTE

## The reduction's assumptions

The rest of the kernel must allow every behaviour the full protocol allows at this mechanism's boundary, and may allow more. Each item says which: **exact** (the same behaviours: a bisimulation, or a field no step reads), **more** (allows more, so it can only cause false alarms), **dominated** (a step left out whose every outcome is reachable another way), **cut** (a cut the protocol itself names as sound, in the label), or **proven** (rules a behaviour out by a property the Verus proof proves). The proof's own caveat stands: that these steps fit its abstraction is argued, not proved, and its theorems are for the store that fences; under the fence at the reply R3 and R4 rest on the log model's checks instead, and on the arguments below.

- **R1 Leases (more).** G-LEASE is taken as true. 4.10 lists it only as a conjunct of guards; dropping a conjunct only allows more steps. On the host a reply passes the owner check either way.
- **R2 Followers, down nodes and disks (exact).** A Follower's epoch, view and in-flight part, and a down node's clock offset, are cleared: Acquire sets a new epoch, Recover and Sync load the view before any use, Restart sets a new offset. Disks and LoseDisk are not modelled: no step reads a disk before a load overwrites it.
- **R3 Views (proven, for the store that fences; argued for the fence at the reply).** A view is the first `length` records of what its node loaded, plus the position of the snapshot it loaded. Under the fence at the reply it names an area; an area's list only grows at its end, so the prefix stays what was read. No step reads a Recovering node's view, so it is left empty until the Snap is rechecked.
- **R4 A record's epoch and `by` fields (exact).** Stored records carry neither. `by` is ghost. A stored record's epoch is read only by Sync's test of its own part, which R13 keeps exact; under the fence at the reply an area's epoch stands for it.
- **R5 The control actor (exact for what 4.3 reads).** c is kept as its confirmed version, which only grows. Under FENCE's second value a change could drop out of a restore (4.9, R-20); the barrier on the host adopts only a change whose reply check passed, so this model takes that. The barrier and its reads are left out: they produce answers and lease writes, which no step of 4.3 reads.
- **R7 The per-node log's seal (exact for 4.3).** A takeover moves every other actor of the old owner to a new epoch granted to no one (4.9). The streams are not kept. LD-1 is not checked. No seal under the fence at the reply.
- **R8 Unload and Load (exact).** One step, Reload(n, a): Unload's guard and Load's effect, the role unchanged. Between the two the node can take no step for a but Sync and Acquire, so taking both at Load's moment loses nothing. Off once faults stop in liveness checks.
- **R9 Snapshots and compaction (exact).** Snapshot and Compact run on the actors that receive messages, in the sizes that name them; the off-path copy holds the whole log (Ship is a free store step). With the default repeat answer no step but Snapshot, Compact and Reload reads `j0`, `snapPos` or `base`, so sizes without them check the same boundary. That is why `slice` is 4.10's slice without its Snapshot, and `snap` with it. Under the fence at the reply a cached snapshot belongs to the area a load reads (the log model's F-L3), and Compact is off, since only W-BB reads `base`, and W-BB cannot occur there (F-M6).
- **R10 Two cuts 4.10 names (cut).** MAX_BATCH 1, with stage sending its own Append. Sizes past slice, snap and w0 start with n1 Holder of every actor at epoch 1 (START=held), its Snap stored. One write in flight per actor, as protocol section 7 says for pipelining.
- **R11 Dead wire entries (exact).** A part whose position is filled is dropped. So is one a store that fences refuses for good, and one in an area a later Snap cut off. A Msg copy is dropped once `now - SKEW >= m.at + MSG_BOUND`. A MsgReply is dropped once its message's outcome is in b's history, and under the fence at the reply only once the current epoch's Snap is stored, since until then the next restore can lose that outcome. The wire parts of S-2m and M-4 are checked on each step's result before R11 runs.
- **R12 Epochs by rank (exact).** Steps compare epochs only by = and <. A store that fences takes only the current epoch's parts, so each actor's epochs are current or stale. Under the fence at the reply a restore reads which area has the highest epoch, so the order counts, and the epochs in use are renumbered from 1. The original count is ghost; size e4 keeps it in state identity so W-E4 cannot be hidden by a merge.
- **R13 A stale holder's part (exact).** A part that can never be confirmed has its contents cleared: Sync can only drop it. With the fence at the reply that is every stale node's part, landed or not, since Recheck needs the current epoch.
- **R14 Time no step reads (exact).** Where no WINDOW, MSG_BOUND, resend arming or poll is in the size, clocks and record times are 0, safety checks take no Tick and liveness checks take one Tick past MAX_TIME. Elsewhere a record's at is kept where a step reads it, and every record's when some key can commit a second time after its window (`WINDOW <= MAX_TIME + 2 * SKEW`). After MAX_TIME, Tick stops once no message is pending, no copy is on the wire, no resend arming is live, and no part on the wire can still make a message pending.
- **R15 Dominated steps (dominated).** A stage whose part can neither land nor be found, or under the fence at the reply lands only in an area a later Snap cut off, is not taken: it only blocks its node until Sync. A StoreReceive whose lost reply its sender would not read is not taken with the reply lost. Under the fence at the reply no step reads the store's reply, since Recheck reads the store, so the reply is never lost.
- **R16 The app (more).** C at g (by Spawn), B at b (by Create(B)), and Ping's rule (true) at o; P is open from the start. Armings are not folded. Client answers are ghost, so a Request that would only answer changes nothing here.
- **R17 Node symmetry (exact).** DFS with `--sym` merges a state with its renamings, through one canonical representative.
- **R18 What a later Snap cut off (exact, with G-RECHECK on every reply and send).** Once a later Snap is stored, no restore reads an earlier area. A holder of that area's epoch can then pass no Recheck, send and answer nothing, and stage only into that area (R15). All that is left to it is to find out, so it is a Follower at once, and the area is forgotten unless a Snap on the way was read from it. With `REPLY_CHECK=CommittedRecordsOnly` this is not exact, and it is off.
- **R19 "Ever in the wire" (exact, with the fence at the reply).** M-4 and S-2m speak of every message and reply ever in the wire, and a restore can lose a record long after its copy left. They read the wire as it is. A run that drops a copy and later loses its commit has a twin that keeps the copy, with one Drop fewer and any resend a no-op, and that twin fails M-4 at the same step. A copy R11 drops for its age was sent while its commit was stored, and the steps that lose a commit read no clock, so they can come first. A reply R11 drops has its outcome in b's settled history, so M-3 sees the loss.

**Readings of the text.** 4.9 says StoreReceive accepts when `p = len(store.area[a][e])` and that positions in `restore(a)` are positions in that list. The model counts both in the list: a Snap has no position of its own, and an area's next position is the list's length plus the records after the Snap. A delivered store reply changes nothing here, and the view grows at Recheck, where 4.9 reads "the reply, delivered or lost, as before"; a holder has one write in flight until Recheck, as the host's one handler does. M-3's rejection-path conjunct holds by the fold's definition, as S-1(b) does. Under MSG_REFUSAL = AppliedIdsOnly M-3 reads "refused" as "no Apply" (2.2).

## What is not covered

- **No proof.** Every result is checked to a named size or found by simulation. The Verus proof's theorems are for the store that fences; its rebuild over the host's facts is other work.
- **Leases (R1)** are taken as valid. **The barrier (R5)**, claims and calls are other small models. **MAX_BATCH 1 and one write in flight**: batches, Adopt's drop of unsent parts and pipelined writes are not reached. **LD-1 and the streams (R7)** are not modelled. **Client answers** are ghost.
- **A restore is one atomic read here**, as in the log model. Whatever a read in parts misses landed after the epoch moved, so no check released it: argued, not run.
- **The host's facts come from the seam and the FENCE row**, not from the host's code (README, Open).
- **Larger sizes by simulation only**: w1, o1, three messages with faults, and full; a walk reaches far less than the state space, and its "checked" means no walk failed. At `reply-w0` and `reply-full` the walks did not reach W-M1w, W-MRt or W-M1c, so M-1 and S-2m are vacuous there, and those witnesses come from the complete searches at w0m1 and the shortest runs.
- **L-4 under fairness** only at the sizes the table names; elsewhere as quiescence.
- **Second values of choices that do not act in 4.3** (CONFIRM, BATCH, COMPACTION, CLIENT_RETRY, TIMER_FIRE, FIRE_FAILS, WAKE_INDEX, TIMER_ORDER, UNIQUE_KEY, OUTSIDE_CALL, CALL_UNKNOWN) are not run here. Under the fence at the reply POLL-1 is not checked, since `put_times` belong to one log; the barrier is the main case there.
- **Plants.** The independent plant round of 31 October (P5, P6, CF1, OR1, ST1, SH1, CP1; this file's history) was against the store that fences. No independent round has tried the fence at the reply: the table above is the author's own.
