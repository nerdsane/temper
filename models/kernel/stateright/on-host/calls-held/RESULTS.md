# The calls model, held: results

10 November 2026. What `calls-held` (README.md) found: every fast size `../calls` lists, at the fence at the reply and at the store under each LOG_DESIGN, its two larger sizes that finished, L-5 under fairness at the fast sizes, the new size `reply-d-hang`, the 21 race models, and the second plant round's plants aimed at this model. Every run below ran on workspace-temper-v2-4, through `run/ws-run` (its run slots), under `ulimit -v 12000000`, at commit `692f34a60` (`work/models-held-c-ct`; the model's source is the same at every later commit of this folder), from 08:19:14 to 09:04:59 UTC. Each search is one search of safety and L-5 as quiescence (`--check=all --mode=dfs --sym`, four threads), complete, as `../calls`'s RESULTS.md runs its sizes; "fair" is L-5 under A-1 to A-3 over the whole graph, one thread. A stopped search or a memory cap is no result, and none is counted as a catch.

## In short

- **Every property holds at every size but X-3, which fails where it fails in `../calls` (finding F3, two effects), and every count is `../calls`'s own.** E-5's and D29-5's new readings and X-4 add no state while they hold, and MAX_HANGS is 0 at every size `../calls` has. The properties vacuous at a size and the witnesses not reached there are the ones `../calls` gives; X-4 is checked, not vacuous, at every size that calls an at-most-once destination (`reply-d1`, `reply-d2`, `reply-module-d1`, `reply-two-calls`, `reply-run-and-call`, `reply-e4-d1` and their comparisons).
- **`reply-d-hang` holds**, 212,009 states, with L-5 checked as quiescence and under fairness.
- **All 21 race models are as required**, the two new ones failing in 3 and 2 steps with their rule out.
- **Every plant of the round is caught but the one it explained.** The four it found uncaught are caught by what K-1 to K-4 added: `end-more-pages-with-no-answer` by E-5 (8 steps), `hand-back-unknown-as-more-pages` by D29-5 (12), `unload-mid-call` by X-4 (9, at `reply-d1` with its steal and crash, and with neither), `query-timeout-taken-out` by L-5 (15) at `reply-d-hang`. `go-ahead-before-the-store` stays explained: the model panics, as the round found.

## Sizes

### Fast sizes, fence at the reply

| Size | States | `../calls` | Time | Result |
|---|---:|---:|---:|---|
| `reply-d1` | 218,584 | 218,584 | 1.8 s | X-4 checked; E-3, E-5, X-3, L-5 vacuous |
| `reply-d2` | 253,451 | 253,451 | 2.2 s | X-4 checked; E-3, E-5, X-3, L-5 vacuous |
| `reply-s1` | 1,557,354 | 1,557,354 | 13.6 s | E-3, X-3 vacuous |
| `reply-module-d1` | 1,929,660 | 1,929,660 | 17.8 s | X-4, D29-4, D29-5 checked; E-3, E-5, X-3, L-5 vacuous |
| `reply-run-and-call` | 941,757 | 941,757 | 13.4 s | **X-3 FAILS (F3)**; X-4 checked; LS-1, E-5, E-6, L-5 vacuous |
| `reply-two-calls` | 6,160,721 | 6,160,721 | 64.9 s | **X-3 FAILS (F3)**; X-4 checked; LS-1, E-5, E-6, L-5 vacuous |
| `reply-module-d` | 7,249,247 | 7,249,247 | 76.5 s | E-3, E-5, E-6, X-3, L-5 vacuous |
| `reply-d` | 9,486,447 | 9,486,447 | 94.1 s | E-3, X-3 vacuous |
| `reply-d-hang` (new) | 212,009 | | 2.4 s | LS-1, E-3, X-3 vacuous; E-5, E-6, D29-2c, X-1 and L-5 checked |

### Fast sizes, fence at the store

The same result as at the reply, at each size under each design, and the same counts as `../calls`. `slice-d` at CALL_TRIES 2, as `reply-d` is.

| Size | PerNodeLogSealed | ZoneFollowers | Raft |
|---|---:|---:|---:|
| `slice-d1` | 90,846 | 189,280 | 189,280 |
| `slice-d2` | 109,466 | 231,178 | 231,178 |
| `slice-s1` | 644,097 | 1,060,361 | 1,060,361 |
| `module-d1` | 821,125 | 1,359,002 | 1,359,002 |
| `run-and-call` | 488,895 | 515,364 | 515,364 |
| `two-calls` | 2,101,666 | 2,747,277 | 2,747,277 |
| `module-d` | 3,267,533 | 4,482,710 | 4,482,710 |
| `slice-d` + CALL_TRIES=2 | 4,122,943 | 5,510,998 | 5,510,998 |

### Larger sizes, fence at the reply

| Size | States | `../calls` | Result |
|---|---:|---:|---|
| `reply-module-d` + CALL_TRIES=2, MAX_DROPS=0, MAX_LAPSES=0 | 6,594,992 (101.5 s) | 6,594,992 | LS-1, E-3, X-3 vacuous |
| `reply-e4-d1` | 8,703,095 (75.7 s) | 8,703,095 | X-4 checked; E-3, E-5, X-3, L-5 vacuous |

### L-5 under fairness

Graphs as `../calls`'s: `reply-d1` 217,890, `reply-d2` 252,597, `reply-s1` 1,554,650, `reply-module-d1` 1,926,802, `reply-run-and-call` 941,757, `reply-two-calls` 6,146,201, `reply-module-d` 7,243,201, `reply-d` 9,478,127 states, and `reply-d-hang` 212,009. L-5 is checked at `reply-s1`, `reply-d` and `reply-d-hang`, and vacuous at the rest where no call can be answered after a retry, as `../calls` labels it.

## Race models

`races/`, 21 of 21 as required, each exhaustive at its own size. `../calls`'s 19 fail with their rule out in the shortest runs its RESULTS.md gives. The two new:

| Race | About | States, rule in | Fails with the rule removed | Steps |
|---|---|---:|---|---:|
| `an_unload_waits_for_every_call_to_end` | K-3, OPEN-2 for calls, S-DOOR-12's at least once, X-4 | 4 | `an_unknown_end_with_no_takeover_follows_a_send` | 3 |
| `a_hung_status_query_times_out` | K-4, QueryTimeout, S-DOOR-12, L-5 | 7 | `at_rest_the_call_has_gone_on` | 2 |

## The second plant round's plants

`plants.py`, the round's harness and the round's own judge for this model, each plant an exact edit to a scratch copy, 08:49:47 to 09:04:59 UTC. Each full search is DFS with symmetry on four threads; its printed run is an upper bound, given as "DFS". Each catch was searched again with this model's `--mode=shortest --stop=<id>` (BFS, one thread, no symmetry), and that is the number before it. Every plant text is the round's.

| Plant | Size | Caught by: shortest (DFS) | The round, on `../calls` |
|---|---|---|---|
| `control-d1`, `control-d`, `control-d-drops`, `control-run-and-call`, `control-module-d1`, `control-nofault-d1` | each named | hold: 218,584, 516,761, 112,926, 941,757 (X-3 as pinned), 1,929,660, 306 states | the same counts |
| `control-d1-bounds-lifted` (two steals, two crashes) | `reply-d1` | holds, 9,506,525 states | holds, 9,506,525 |
| `control-d-hang` | `reply-d-hang` | holds, 212,009 states | (the round's probe, 45,698 at its size with every query unanswered) |
| `send-without-the-go-ahead` | `reply-d1` | E-4 8 (14), D29-2b 8 (16); E-1, D29-1, D29-2a (14) | E-4 8, D29-2b 8 |
| `end-answered-with-no-answer` | `reply-d1` | E-5 8 (16) | E-5 8 |
| `end-more-pages-with-no-answer` (K-1) | `reply-module-d1` | **E-5 8 (16)** | NOT CAUGHT; probe E-5 8 |
| `settle-on-not-done` | `reply-d`, no drop or lapse | E-5 14 (21) | E-5 14 |
| `query-timeout-with-no-query-asked` | `reply-d`, no drop or lapse | E-6 13 (18) | E-6 13 |
| `decide-without-a-lease` | `reply-d1` | LS-1 3 (12) | LS-1 3 |
| `g-one-out-of-valid` | `reply-run-and-call` | S-1a 11 (17), E-3 (17) | S-1a 11 |
| `g-one-out-of-the-protocol` | `reply-run-and-call` | E-3 11 (13) | E-3 11 |
| `unload-mid-call` (K-3) | `reply-d1` | **X-4 9 (15)** | NOT CAUGHT |
| `unload-mid-call-no-fault` (K-3) | `reply-d1`, no steal or crash | **X-4 9 (10)** | NOT CAUGHT; probe 9 |
| `go-ahead-used-twice` | `reply-d1` | E-4 8 (14), D29-2b 8 (14) | E-4 8, D29-2b 8 |
| `query-timeout-taken-out` (K-4) | `reply-d-hang` | **L-5 15 (21)** | NOT CAUGHT at `reply-d` with a drop; probe L-5 14 |
| `query-timeout-taken-out-at-the-rounds-size` | `reply-d`, no crash or lapse, MAX_HANGS 0 | NOT CAUGHT (64,668 states), as the round: no query hangs there | NOT CAUGHT (64,668) |
| `go-ahead-before-the-store` | `reply-d1` | no result: the model panics (index out of range), explained | the same |
| `send-with-a-key-of-the-attempt` | `reply-d`, no drop or lapse | E-2 7 (16), D29-2a (16) | E-2 7 |
| `hand-back-unknown-as-more-pages` (K-2) | `reply-module-d1` | **D29-5 12 (22)** | NOT CAUGHT; probe D29-5 12 |

The round's `query-timeout-taken-out+status-query-never-answers` took every status answer out and failed L-5 in 14 steps; here the query hangs by a fault step, so the run is one step longer (15).

`go-ahead-before-the-store` stays explained, as the round explained it: with Recheck's "stored" read out, the go-ahead sets the view one past a log the part hasn't reached, and the model panics, since a view here is a length over the store's log (reduction 5). The rule is the race `the_go_ahead_rechecks_after_the_store`'s, which fails without it.

X-4 at `reply-d1` with a steal and a crash: F4's route, where a takeover comes between the start and its send, is reached there (`Z-MID`) and X-4 holds, since it is excused in F4's words; the unload plant's route has no takeover, so X-4 fails it, 9 steps either way. Its shortest run, with no fault: Request, its store and Recheck; Begin, its store and Recheck (the go-ahead is in n0's memory); the planted Reload, which loses it; EndCall(unknown) with nothing sent, under the same epoch as the start; its store.

## What did not run

- Every size `../calls`'s RESULTS.md lists as not run or stopped (`reply-d` at CALL_TRIES 3, `reply-two-calls` with a drop and a lapse, `reply-module-d1` + CALL_TRIES=2, `reply-run-and-call` + CALL_TRIES=2, `reply-n3-d1`, `reply-n3-d` + CALL_TRIES=2, `reply-e4-s1`, `reply-e4-n2` + CALL_TRIES=2), the named choices' other values, `reply-t2`, `reply-slice`, `reply-e3`, `reply-target`.
- `d-hang` at the fence at the store, and MAX_HANGS at any size but `reply-d-hang`.
- Any plant at `reply-d` with drops and lapses together, at `reply-two-calls` or `reply-module-d`, or at the comparison sizes, as the round.
- Nothing ran against the egress adapter's code or in the simulator.
