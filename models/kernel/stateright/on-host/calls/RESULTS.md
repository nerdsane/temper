# The calls model: results

8 November 2026. Outside calls through the egress adapter (kernel protocol section 4.6) and calling modules as durable functions (build decisions 28 to 30, SPEC S-MODULE-11), in a small Stateright model of their own. README.md says what is in it and how to run it. The fence at the reply is the main case: FENCE = `RecheckOwnerBeforeReply`, the sizes named `reply-*`. Nothing here is proven: every result is "checked to" the size it names. Every run went through `run.sh`, and its line is in `runs.log`, which stays out of git; the table at the end is built from those lines by `results`. A stopped run is no result, never a pass, and every stopped run is named here. Times come from a machine other checks were sharing, with a load of 30 to 115, so they are upper bounds.

## In short

- **Under the fence at the reply every property holds at every fast size, except X-3.** That is SC-1 to SC-5(b) over `restore(b)`, S-1(a), S-2, S-4, LS-1, E-1 to E-6, L-5 as quiescence and under A-1 to A-3, X-1, and the five rules of decision 29 as D29-1 to D29-5. Largest fast sizes: `reply-d` 9,486,447 states, `reply-module-d` 7,249,247, `reply-two-calls` 6,160,721. Where a property is vacuous at a size, the size cannot reach its witness, and the table says so; each of them is non-vacuous at some size.
- **The five rules hold, and each can fail.** D29-1 to D29-5 are checked at `reply-module-d` with CALL_TRIES 2 and a crash and a steal, 6,594,992 states, with a run going on under a later epoch from replies an earlier epoch journaled, an unknown egress call put to the status query, and both spec moves reached. Each rule also has a race model that fails when the rule is removed.
- **The protocol's newer text holds as modelled.** The key from the actor and log position (R-13), the last attempt's unknown going to the status query, and `Unsettled(q)` ending a call unknown (R-23): E-6, D29-2c and L-5 hold. R-22's accepted late send is still reached under the fence at the reply.
- **Three findings are new (F3, F4, F5), and F1 changes.** F3: two effects of one record need not start in log order, against S-WORK-07, shortest run 8 steps. F4: an effect can end unknown with no request ever sent, against S-DOOR-12's first words, shortest run 9 steps. F5: a replaced holder's egress call can leave after its run's final outcome, which SPEC does not say, shortest run 18 steps to the point where the send is enabled. F1 now reaches CALL_TRIES 2, since R-23 gives the last attempt a query: 24 steps under the fence at the reply.
- **All 19 race models behave as required.** Each holds with its rule, with its witnesses reached, and fails with its rule removed, in at most 7 steps, in less than a second.
- **One thing the main model cannot show:** with a new owner's listing and its `Snap` as one store call, removing G-RECHECK's read of the epoch record fails nothing there (345,732 states). That read is shown needed by a race model and by the log model. README, reduction 14, gives the argument for the cut.
- **The other log designs, at the fence at the store, as a comparison:** the same result under each of PerNodeLogSealed, ZoneFollowers and Raft at every fast size. ZoneFollowers and Raft give equal counts, as before.

## Findings

Each is a place where SPEC or a build decision asks more than the protocol's steps do, or says less than they do. SPEC wins, so each is reported and not modelled around. No refuter has tried F3, F4 or F5 yet.

### F1. A replaced holder can send an attempt after the done answer is journaled (R-22, S-DOOR-12): kept, and now at CALL_TRIES 2

R-22 and S-DOOR-12, as SPEC 0.3 words it, keep this run: no attempt is begun after `Settle(q)`, and an attempt a replaced holder journaled before it may still be sent once, with the same key. X-1 now checks those words and holds. S-DOOR-12's status asks for R-7, R-22 and R-23 to be rerun with the fence at the reply, and here they are: the run is still there. New: R-23 gives the last attempt a query, so the run needs CALL_TRIES 2, where it used to need 3.

The witness Z-LATE-SEND, `reply-d` with no crash, drop or lapse (BFS, 14,389 states), 24 steps to the state where the send is enabled. q is k1's call; n0 is the holder, n1 steals:

```
 1. Request(n0, k1)        2. StoreReceive Call(q)      3. Recheck(n0)
 4. Begin(n0, q)           5. StoreReceive Begin(q, 1)  6. Recheck(n0)     7. SendCall(n0, q, 1)
 8. Perform, answered      9. Perform of the same copy, transient
10. EndCall(n0, q, 1, transient)  11. StoreReceive  12. Recheck(n0)
13. Begin(n0, q)          14. StoreReceive Begin(q, 2) 15. Recheck(n0): (q, 2) is in began[n0]; n0 now stalls
16. Acquire(n1)           17. Recover(n1)
18. EndCall(n1, q, 2, unknown)    19. StoreReceive  20. Recheck(n1)
21. Query(n1, q)          22. AnswerStatus: done       23. GotStatus(n1, q, done)
24. StoreReceive Settle(q): the done answer is journaled, and SendCall(n0, q, 2) is enabled
```

The same witness: 19 steps at the fence at the store (`slice-d`, CALL_TRIES 2). Not reached by a crash alone, since a crash loses `began` (`reply-d`, 5,285 states, exhaustive), nor at CALL_TRIES 1 (4,894 states, exhaustive): with one attempt, nothing can be done before the replaced holder sends. Race: `no_attempt_begins_after_the_done_answer`. R-22's other run, with no fault and no replaced holder, was argued and is now run: Z-DONE-UNREAD, a holder goes ahead with the next attempt past a done answer it has not read, 15 steps (`reply-d`, 76 states).

### F2. The last attempt's unknown outcome is never put to the status query (R-23, S-WORK-07): closed

This build takes R-23: an unknown End on the last attempt at a destination with a status query waits for that query, and `Unsettled(q)` ends the call if the query does not say done. D29-2c, which was X-2, and E-6 now hold at every size. The new ending, W-X2, takes 22 steps with no fault (`reply-d`, 181 states). With R-23 taken out of a temporary copy, D29-2c fails in 17 steps (`reply-d`), and with Unsettled taking no query, E-6 fails in 20. Race: `last_unknown_goes_to_the_status_query`. At a destination that declares both a status query and at most once, the query is not asked: W-E4 in 9 steps at `reply-d2`, which R-23 had as argued. Race: `at_most_once_wins_over_the_status_query`.

### F3. Two effects of one record can start out of log order (X-3, S-WORK-07): new

S-WORK-07: "at most one effect per record is in flight, a calling module's whole run counting as one and a second effect waiting as a durable intent in log order". 4.6's Begin has only G-ONE: any idle call may start. So with two Call moves committed, the later one can start first, and the earlier one then waits for it. X-3 fails at `reply-two-calls`, `reply-run-and-call` and every comparison size with two effects, under every log design, with no fault.

`reply-two-calls` with no fault (BFS, 43 states), 8 steps, 6 at the fence at the store:

```
1. Request(n0, k1)   2. StoreReceive Call(d, q1)   3. Recheck(n0)
4. Request(n0, k2)   5. StoreReceive Call(d1, q2)  6. Recheck(n0)
7. Begin(n0, q2)     8. StoreReceive Begin(q2, 1): q2 started while q1, earlier in the log, has not ended
```

| Option | What changes | Cost |
|---|---|---|
| **A (recommended, since SPEC wins).** valid's `Begin(q, 1)`, and a run's first egress call, also need that no effect earlier in the log has not ended. | one clause of valid | an effect waits behind an earlier one that has not begun. A temporary copy holds X-3 and L-5 as quiescence at `reply-two-calls` (4,883,569 states) and `reply-run-and-call` (778,143 states), complete, with the same properties vacuous as without it. |
| B. SPEC drops "in log order". | SPEC text | an app sees effects in an order its log does not give. |

Race: `second_effect_waits_in_log_order`.

### F4. An effect can end unknown with no request ever sent (S-DOOR-12's first words): new

S-DOOR-12 opens: "Every outside effect a committed move asks for reaches the egress adapter at least once". A new holder that finds a start with no end never sends that attempt (R-7), and the attempts are bounded, so the journaled starts can all be lost before their sends, and the effect ends with nothing sent. At an at-most-once destination one takeover does it. It needs a checked property that section 5 does not have, so it is run on a temporary copy of the model with one more ghost list and a property X-4; the list would split states, so X-4 is not kept in the model.

X-4 at `reply-d1` with one steal (BFS, 185 states), 9 steps. This is also one of the host's two routes for a late write, with no failure at all:

```
1. Request(n0, k1)   2. StoreReceive Call(d1, q)   3. Recheck(n0)
4. Begin(n0, q)                                    its part is on the wire
5. Acquire(n1)       6. StoreReceive Begin(q, 1)   the late write lands in the old area; n0's Recheck will fail
7. Recover(n1)                                     its Snap holds the Begin, whose go-ahead never came
8. EndCall(n1, q, 1, unknown)  9. StoreReceive     final at an at-most-once destination; nothing was sent
```

With a crash in place of the steal: 10 steps. At a destination that retries, every attempt must be lost: `reply-d` at CALL_TRIES 2 with a crash and a steal, 24 steps (200,510 states); 21 steps at the fence at the store. With a crash alone at `reply-d`, X-4 does not fail (5,285 states, exhaustive).

Nothing false is journaled: the outcome is unknown, and the replaced holder may still send. The race `a_start_with_no_end_is_journaled_unknown` shows why a new holder must say unknown, and not failed. Proposed wording: "reaches the egress adapter at least once, unless every attempt it may make was journaled by a holder lost before its send, when it ends unknown". The other way is that a new holder resends a found start, which breaks E-4 (the race `a_new_holder_never_sends_an_attempt_it_did_not_begin`). This run also needs a word in S-WORK-07's "delivery is at least once".

### F5. A replaced holder's egress call can leave after its run's final outcome (S-MODULE-11): new

R-22's run, for a run. A holder that journaled an egress call's start can be replaced before it sends. The new holder journals unknown, the query does not say done, the function gets unknown and returns, and the spec's move commits. The old holder's one send is still enabled, with the journaled key. S-MODULE-11 and S-DOOR-12 say this of a done answer, not of a run's result. No property fails, and none says otherwise; the witness is Z-LATE-SEND-RUN.

`reply-module-d` with one steal (BFS, 7,212 states), 18 steps:

```
 1. Request(n0, k1)              2. StoreReceive Run(d, r)            3. Recheck(n0)
 4. StartEgressCall(n0, r)         5. StoreReceive EgressCall(r.1)        6. Recheck(n0): (r.1, 1) is in began[n0]; n0 stalls
 7. Acquire(n1)                  8. Recover(n1)
 9. EndCall(n1, r.1, 1, unknown) 10. StoreReceive                     11. Recheck(n1)
12. Query(n1, r.1)              13. QueryTimeout(n1, r.1)
14. Begin(n1, r.1)              15. StoreReceive Unsettled(r.1)       16. Recheck(n1)
17. FinishRun(n1, r)            18. StoreReceive RunEnd(r, incomplete, the failure path): SendCall(n0, r.1, 1) is enabled
```

The app has taken its failure path, and then the request reaches the destination. The key keeps a destination that honours keys from performing it twice (the race `a_late_egress_call_keeps_its_key`), but here it performs it once, after the app moved on. The same is so of a plain call ended unknown, which is what unknown means. Proposed: S-MODULE-11 says it plainly: "a call a replaced log holder journaled may still be sent once, with the same key, after the run's final outcome".

## Proposals for the protocol's owner

None of these is made: the protocol's text is unchanged.

1. **FENCE's values (2.2).** "v2's value first" no longer fits: decisions 9 and 10 make `RecheckOwnerBeforeReply` with `BeforeFirstReply` the runtime's. Swap the order of both rows, and say in 4.9 that LOG_DESIGN does not apply under it: the three designs refine a store that fences, and there is no seal.
2. **A run in the protocol.** The protocol has no text for a calling module; section 7 still sends "module calls" to S-MODULE-09. The model reads S-MODULE-11 onto 4.6 as follows, for 3.1, 3.2 and 4.6:
   - `Run(x, d)`: a client move, rule as `Call`. It stores the run's key r, as `Call` stores q. Fold: `runs[r] := (d, running)`.
   - `EgressCall(q, h)`: key `digest(q, 1, begin)`, with q = `digest(r, k)` for place k and h the request's digest. Fold: `calls[q] := (d, q, x, 1, started(1), none)`, with h beside it. Valid: r is running, k is one past the run's journaled calls, each of them has ended, and G-ONE.
   - `RunEnd(r, res, move)`: key `digest(r, end)`. Fold: `runs[r] := res`. Valid: r is running and each of its calls has ended.
   - `StartEgressCall(n, a, r)`, when Serving: replay r's function over `fold(view[n][a])`, handing back each call's reply by place; if it reaches an egress call with no journal entry, stage `EgressCall`. `FinishRun(n, a, r)`, when Serving: the same replay; if the function returns, or a request's digest differs from the journal's, stage `RunEnd` with the move the spec's table gives.
   - `confirmed`: `EgressCall(q, _)` adds (q, 1) to `began[n]`. Then SendCall, EndCall, Query, GotStatus, Settle and Unsettled act on q unchanged.
   - G-ONE and E-3: a run is in flight from its first `EgressCall` until its `RunEnd`, and counts as one. E-5: one final outcome per run. L-5: every run ends too. OPEN-2: a node unloads no actor with a run that has no final outcome (the race `unload_waits_for_a_runs_final_outcome`). New properties: D29-1 to D29-5.
3. **X-3 (F3).** Add to valid's `Begin(q, 1)` and `EgressCall`: no effect earlier in the log has not ended. A temporary copy with this rule holds X-3 and L-5 at `reply-two-calls` and `reply-run-and-call` (F3). Or SPEC drops "in log order".
4. **Recheck and Serving (4.9, 4.6).** State that a holder's slot stays taken until its Recheck, or else exclude a Begin whose Recheck is pending from EndCall's branch "(q, j) is in neither `began[n]` nor `called[n]`". As written, a holder whose own Begin is stored but not rechecked looks to itself like one that found another node's start, and can journal End(q, j, unknown) for an attempt its own go-ahead has not yet reached. No property fails: the attempt is then not sent, and one try is spent. The host's "each handler sees its holder's own earlier writes before they are durable" makes this reachable there, so the model's reading needs words.
5. **R-22's numbers.** Its runs of 20 and 21 steps were at CALL_TRIES 3 with a final last unknown. With R-23 the run exists at CALL_TRIES 2: 19 steps at the store's fence, 24 at the reply's. RESULTS before this one said it cannot happen at CALL_TRIES 2; that is no longer so. 15 steps with no fault for the done answer left unread (`Z-DONE-UNREAD`), which R-22 states as argued, is now run.
6. **S-DOOR-12's first words (F4), and S-MODULE-11 (F5):** wording in the findings above, for the SPEC writer.
7. **E-4 with a finite WINDOW.** E-4's "that is argued: no model has run calls with a finite WINDOW" can cite the race `key_names_the_actor_and_the_position`, at its tiny size.
8. **R-23's reading for a destination that declares both.** "8 steps, argued" is now run: `reply-d2` reaches W-E4 in 9 steps under the fence at the reply, E-4 holds at 253,451 states, and the query is never asked.

## What changed from the baseline, and why

`../BASELINE.md` holds the counts before any change. Each row below is the same command.

| Run | Baseline | Key rule only | Now | Why it moved |
|---|---|---:|---:|---|
| `slice-s1`, PerNodeLogSealed | 644,097 | 644,097 | 644,097 | no status query at this size, so R-23 changes nothing |
| `slice-s1`, ZoneFollowers and Raft | 1,060,361 | 1,060,361 | 1,060,361 | as above |
| `slice-d1`, PerNodeLogSealed | 90,846 | 90,846 | 90,846 | at most once: as above |
| `slice-d1`, ZoneFollowers and Raft | 189,280 | 189,280 | 189,280 | as above |
| `slice-d`, PerNodeLogSealed | 8,837,070 | 8,837,070 | 17,058,292 | R-23: the last unknown goes to the query, and X-1 and X-2 no longer fail, so their bits no longer split states |
| `slice-s1 --check=fair`, PerNodeLogSealed | 642,925 | not run | 642,925 | as `slice-s1` |
| `slice-s1 --check=fair`, ZoneFollowers and Raft | 1,058,489 | not run | 1,058,489 | as `slice-s1` |

So the key rule moved no count, as it should not: with WINDOW none a client key commits at one position.

## Sizes and results

States, and seconds on the loaded machine. Each `reply-*` row and each comparison row is one search of safety and L-5 as quiescence (`--check=all --mode=dfs --sym`), complete. "Fair" is L-5 under A-1 to A-3, a graph with no symmetry reduction, complete. Under "Result", every property holds but those named.

### Fast sizes

| Size | Fence at the reply | Result | Fair | At the store: PerNodeLogSealed | ZoneFollowers | Raft |
|---|---:|---|---:|---:|---:|---:|
| `reply-d1` | 218,584 (11 s) | E-3, E-5, X-3, L-5 vacuous | 217,890 (11 s) | 90,846 (4 s) | 189,280 (3 s) | 189,280 (5 s) |
| `reply-d2` | 253,451 (9 s) | E-3, E-5, X-3, L-5 vacuous | 252,597 (11 s) | 109,466 (5 s) | 231,178 (6 s) | 231,178 (4 s) |
| `reply-s1` | 1,557,354 (88 s) | E-3, X-3 vacuous | 1,554,650 (82 s) | 644,097 (28 s) | 1,060,361 (31 s) | 1,060,361 (22 s) |
| `reply-module-d1` | 1,929,660 (98 s) | E-3, E-5, X-3, L-5 vacuous | 1,926,802 (98 s) | 821,125 (36 s) | 1,359,002 (34 s) | 1,359,002 (22 s) |
| `reply-run-and-call` | 941,757 (38 s) | **X-3 FAILS**; LS-1, E-5, E-6, L-5 vacuous | 941,757 (41 s) | 488,895 (15 s) | 515,364 (18 s) | 515,364 (14 s) |
| `reply-two-calls` | 6,160,721 (331 s) | **X-3 FAILS**; LS-1, E-5, E-6, L-5 vacuous | 6,146,201 (339 s) | 2,101,666 (79 s) | 2,747,277 (80 s) | 2,747,277 (57 s) |
| `reply-module-d` | 7,249,247 (227 s) | E-3, E-5, E-6, X-3, L-5 vacuous | 7,243,201 (554 s) | 3,267,533 (86 s) | 4,482,710 (168 s) | 4,482,710 (115 s) |
| `reply-d` | 9,486,447 (383 s) | E-3, X-3 vacuous | 9,478,127 (345 s) | 4,122,943 (144 s) | 5,510,998 (138 s) | 5,510,998 (147 s) |

The comparison gives the same result at each size under each design: the column "Result" holds for it too. `reply-d`'s comparison is `slice-d` at CALL_TRIES 2. `slice-d` at CALL_TRIES 3 under PerNodeLogSealed: 17,058,292 (672 s). Under A-1 to A-3 at the store, `slice-s1`: 642,925 (47 s), 1,058,489 (33 s), 1,058,489 (25 s), L-5 checked. The fence at the reply costs 1.9 to 2.9 times the states of PerNodeLogSealed, and ZoneFollowers and Raft cost 1.05 to 2.1 times.

"Fair" is at the same size. L-5 is labelled vacuous under fairness where no call can be answered after a retry, as under "Result"; it is checked at `reply-s1` and `reply-d`.

### Larger sizes, fence at the reply

Each is complete, as safety and quiescence in one search, unless the row says it stopped.

| Size | States | Result |
|---|---:|---|
| `reply-module-d` + CALL_TRIES=2, MAX_DROPS=0, MAX_LAPSES=0 | 6,594,992 (174 s) | LS-1, E-3, X-3 vacuous |
| `reply-module-d1` + CALL_TRIES=2 | not run | no result: it did not get a run slot |
| `reply-run-and-call` + CALL_TRIES=2 | not run | no result: it did not get a run slot |
| `reply-n3-d1` | not run | no result: it did not get a run slot |
| `reply-n3-d` + CALL_TRIES=2 | not run | no result: it did not get a run slot |
| `reply-e4-s1` | not run | no result: it did not get a run slot |
| `reply-e4-d1` | 8,703,095 (296 s) | E-3, E-5, X-3, L-5 vacuous |
| `reply-e4-n2` + CALL_TRIES=2 | not run | no result: it did not get a run slot |
| `reply-two-calls` + MAX_DROPS=1, MAX_LAPSES=1 | stopped at 31,328,743 | no result: the run limit |

## Results by property

Under the fence at the reply. "Largest" is the largest complete search that reached the property's witness.

| Property | Largest, complete | Result |
|---|---|---|
| SC-1a, SC-1b, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1 | `reply-d` | holds |
| SC-2, as FENCE's row replaces it | `reply-d` | holds. It says little here, by reduction 14. |
| E-1, E-2, E-5, E-6, X-1 | `reply-d` | holds. E-5 and E-6 are vacuous at CALL_TRIES 1, and at `d1`. |
| E-3 | `reply-two-calls`, `reply-run-and-call` with a run | holds; vacuous at one effect |
| E-4 | `reply-two-calls`, `reply-d2`, `reply-d1` | holds |
| L-5, as quiescence | `reply-d`, and `reply-module-d` at CALL_TRIES 2 | holds; vacuous where no call can be answered after a retry |
| L-5, under A-1 to A-3 | `reply-d` (9,478,127-state graph), `reply-module-d` (7,243,201), `reply-two-calls` (6,146,201) | holds; vacuous as above. Labelled checked at `reply-d` and `reply-s1`. |
| D29-1, D29-2a, D29-2b, D29-2c, D29-3 | `reply-d`, and `reply-module-d` | holds |
| D29-4, D29-5 | `reply-module-d` (7,249,247), and at CALL_TRIES 2 (6,594,992) | holds |
| X-3 | every size with two effects | **FAILS: finding F3** |

## The named choices

Each row is at the fence at the reply.

| Constant (DIFF) | Other value | Expected | Result |
|---|---|---|---|
| OUTSIDE_CALL (DIFF-19) | FromHandlerCode | H-1b fails after one dropped CallReq, and holds with none | **As expected.** `reply-s1`: H-1b fails with one drop (34,646 states), and holds with none (11,031); H-1a and E-2 hold. |
| CALL_UNKNOWN (DIFF-20) | FailureAtTimeout | no failure | **As expected.** `reply-s1` and `reply-d`: 2,197,389 states each, since neither has a status query under this value; everything holds, E-3 and X-3 vacuous with one call. |
| TAKEOVER (DIFF-28) | WhenNextNeeded | L-5 fails | **As expected.** `reply-s1`: L-5 fails under A-1 to A-3 (1,554,650-state graph, fair set of one state): a commit whose owner crashes, with no request retried, is never resumed. |
| LOG_DESIGN | ZoneFollowers, Raft, at the fence at the store | every property the same | **As expected**: see the comparison above. Under the fence at the reply there is none. |

## Race models

`../run.sh calls/races check`. One tiny model per finding and per rule, each with a field `rule` that removes it. All 19 ran on the final code: 0 not as required. Every search is exhaustive, each takes less than a second, and "States" gives the search with the rule and then without.

| Race | About | States | Shortest failing run with the rule removed |
|---|---|---:|---:|
| `no_attempt_begins_after_the_done_answer` | F1, R-22, valid's Begin, X-1 | 13, 17 | 3 |
| `last_unknown_goes_to_the_status_query` | F2, R-23, E-6, D29-2c | 12, 4 | 1 |
| `second_effect_waits_in_log_order` | F3, S-WORK-07, X-3 | 5, 9 | 1 |
| `a_start_with_no_end_is_journaled_unknown` | F4, R-7, S-DOOR-12's at least once | 9, 9 | 4 |
| `a_late_egress_call_keeps_its_key` | F5, G-KEY, E-2, D29-2a | 7, 9 | 2 |
| `key_names_the_actor_and_the_position` | R-13, E-4 with a finite WINDOW, D29-2a | 24, 12 | 2 |
| `the_go_ahead_rechecks_after_the_store` | G-RECHECK on Begin, E-1, D29-1; the new owner's listing and `Snap` apart | 20, 27 | 5 |
| `a_new_holder_never_sends_an_attempt_it_did_not_begin` | R-7, G-BEGIN, E-4, D29-2b | 7, 11 | 4 |
| `at_most_once_wins_over_the_status_query` | R-23's reading, Query's guard, E-4 | 3, 5 | 4 |
| `a_module_runs_after_its_commit` | decision 29's first rule, D29-1 | 15, 21 | 4 |
| `a_replay_hands_back_the_journal` | decision 29's second rule, D29-2b | 18, 20 | 7 |
| `unknown_call_goes_to_the_status_query` | decision 29's second rule, D29-2c, E-6 | 8, 11 | 4 |
| `every_call_uses_egress` | decision 29's third rule, D29-3 | 3, 3 | 1 |
| `the_spec_picks_the_move` | decision 29's fourth rule, D29-4 | 3, 5 | 1 |
| `a_function_reads_only_its_journal` | decision 29's fifth rule, D29-5 | 3, 3 | 2 |
| `a_differing_request_ends_the_run_with_nothing_sent` | S-MODULE-11's digest, D29-5 | 3, 3 | 1 |
| `lost_ownership_stops_the_runner` | S-MODULE-11's signal, D29-5 | 6, 6 | 5 |
| `a_run_counts_as_one_effect` | G-ONE with a run, E-3 | 14, 21 | 3 |
| `unload_waits_for_a_runs_final_outcome` | OPEN-2 with a run, L-5 | 5, 6 | 2 |

These are statements of a rule at their smallest. A few are close to the rule's own words (`every_call_uses_egress`, `the_spec_picks_the_move`): they record what the rule stops, and they are there because the main model cannot break those rules without changing a step.

## Self-checks

Small changes of the main model in temporary copies, each through `run.sh`, to see that its properties can fail. Each row is a shortest run but the last. They are the writer's own, not plants by an agent that writes no model, so they do not replace that step, and the copies are not kept.

| Change | Size | Result |
|---|---|---|
| The egress sends an attempt while its Begin is still being committed (S-WORK-07's planted defect) | `reply-d1` | E-1 and D29-1 fail, 5 steps |
| The store's epoch check is off, so a late part lands after a later owner's `Snap` | `reply-d1` | SC-2's replacement fails, 4 steps |
| The last attempt's unknown is final (the text before R-23) | `reply-d` | D29-2c fails, 17 steps |
| `Unsettled` with no query | `reply-d` | E-6 fails, 20 steps |
| SendCall leaves the attempt in `began` | `reply-d1` | D29-2b fails, 8 steps |
| A new holder sends the attempt it found started | `reply-d1` | D29-2b fails, 8 steps |
| A key with no position | `reply-d1` | D29-2a fails, 7 steps |
| A run is not one effect | `reply-run-and-call` | E-3 fails, 16 steps |
| The function asks otherwise than its journal | `reply-module-d1` | D29-5 fails, 5 steps |
| The function picks the move | `reply-module-d1` | D29-4 fails, 12 steps |
| G-RECHECK with no read of the epoch record | `reply-d1` | **nothing fails** (345,732 states, exhaustive): README, reduction 14. The race `the_go_ahead_rechecks_after_the_store` shows the read is needed. |

A change of G-EPOCH must go in `part_epoch_is_current`, which the pruning calls too. A first try that changed only StoreReceive's line showed nothing, as reduction 13 says it will.

## What is not covered

- **Stopped, so no result:** `reply-d` at CALL_TRIES 3, safety and quiescence, at 13,920,854 states at its 1150 s limit; `reply-two-calls` with a drop and a lapse too, at 31,328,743 states at its 1150 s limit (X-3 failed, the rest no result), and at 21,725,480 states at a 500 s limit before it; `reply-run-and-call` with a crash too, cut by its list's 20 minutes before it printed a count, so that size has no crash now (at the store's fence under PerNodeLogSealed, with the crash, it finished: 9,312,195 states). No run slot before this commit, so no result: `reply-module-d1` + CALL_TRIES=2, `reply-run-and-call` + CALL_TRIES=2, `reply-n3-d1`, `reply-n3-d` + CALL_TRIES=2, `reply-e4-s1`, `reply-e4-n2` + CALL_TRIES=2..
- **G-RECHECK's read of the epoch record** in the main model (reduction 14), and a write landing between a new owner's listing and its `Snap`. Covered by a race model and the log model, and by argument.
- **More than one record in flight per holder** (reduction 15). By argument.
- **A live instance's memory, combined commits, refusals, policy, secrets, limits, sealing, erasure and S-WORK-17's moves on a run** (reductions 16 and 17). Some are race models; the rest are not modelled.
- **A finite WINDOW** in the main model. One race model only.
- **What a destination performs.** `performed` is dropped, so the model checks sends, not effects. In a race model only.
- **Clocks and backoff.** No skew, deadlines or backoff; like the protocol, the model assumes CALL_TRIES backoffs fit inside the dedup window and the destination's key time (4.6).
- **Liveness under fairness** only where the whole graph fits; above that, L-5 is checked as quiescence.
- **Two effects at the fast sizes** have one try each and no drop or lapse, and `reply-run-and-call` no crash. Larger ones are in the table where they finished.
- **CLIENT_RETRY's second value** (a repeat of a Call move may commit a second call) could change what the egress adapter does, and no model switches it.
- **Plants by an agent that writes no model** have not been run on this build. The audit's Q3 and B1 are owed reruns; D29-2b now covers what B1 asked.
- **Out of scope here:** messages, claims, the barrier and the control actor (the other small models), batches of two or more and Adopt's drop of unsent parts, snapshots and compaction, more than one principal, Conflict and Refused answers, decoding answers, and C-11's check of the program's traces.
- **`--sym`** barely helps at two nodes, since the start gives n0 a role the other lacks; it is sound, since every property is symmetric in nodes.

## Earlier builds

The results of 31 October and 1 November, with the fence at the store and the protocol before R-22 and R-23, are in this file's history (commit 4489bc6): 87 runs, the largest `slice-d` with one fence at 175.8M states, an independent audit's findings and what was done, and the plants. What still bears on this build is repeated above: F1, F2 and the two plants left open.

## The table

One row per run and result: a run's properties that share a result share a row, with their witnesses. Built from `runs.log` by `results`, from the first run of the final build. The LOG_DESIGN column reads none under the fence at the reply. Every run's label is in `runs.log`.

| Properties | Size | LOG_DESIGN | Switched | Check | Result | Witnesses | States | Seconds |
|---|---|---|---|---|---|---|---|---|
| Z-LATE-SEND | `reply-d + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 24 steps | not evaluated | 14389 unique | 0.6 |
| Z-LATE-SEND | `slice-d + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 19 steps | not evaluated | 6961 unique | 0.3 |
| Z-LATE-SEND | `reply-d + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | not-reached | not evaluated | 5285 unique | 0.3 |
| Z-LATE-SEND | `reply-d + CALL_TRIES=1 + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | not-reached | not evaluated | 4894 unique | 0.3 |
| W-X2 | `reply-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 22 steps | not evaluated | 181 unique | 0.0 |
| Z-DONE-UNREAD | `reply-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 15 steps | not evaluated | 76 unique | 0.0 |
| Z-LATE-RESTORED | `reply-d + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 3 steps | not evaluated | 21 unique | 0.0 |
| Z-LATE-DROPPED | `reply-d + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 3 steps | not evaluated | 20 unique | 0.0 |
| W-E4 | `reply-d2 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 9 steps | not evaluated | 20 unique | 0.0 |
| W-RUN-PAGES | `reply-module-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 21 steps | not evaluated | 165 unique | 0.0 |
| W-RUN-REPLAY | `reply-module-d + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 15 steps | not evaluated | 1682 unique | 0.1 |
| Z-RUN-DONE-UNKNOWN | `reply-module-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 15 steps | not evaluated | 106 unique | 0.0 |
| Z-LATE-SEND-RUN | `reply-module-d + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | reached, shortest run 18 steps | not evaluated | 7212 unique | 0.5 |
| X-3 | `reply-two-calls + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | shortest run (BFS, one thread); witnesses not evaluated | **FAILS**, shortest run 8 steps | not evaluated | 43 unique | 0.0 |
| X-3 | `two-calls + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | shortest run (BFS, one thread); witnesses not evaluated | **FAILS**, shortest run 6 steps | not evaluated | 37 unique | 0.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-2, H-1a | `reply-s1` | none | OUTSIDE_CALL=FromHandlerCode | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-H1a reached | 34646 unique | 1.0 |
| H-1b | `reply-s1` | none | OUTSIDE_CALL=FromHandlerCode | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-H1b reached | 34646 unique | 1.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-2, H-1a, H-1b | `reply-s1 + MAX_DROPS=0` | none | OUTSIDE_CALL=FromHandlerCode | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-H1a, W-H1b reached | 11031 unique | 0.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, D29-1, D29-2a, D29-2b, D29-3, L-5 | `reply-s1` | none | CALL_UNKNOWN=FailureAtTimeout | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-L5, W-L5b reached | 2197389 unique | 67.0 |
| E-3, X-3 | `reply-s1` | none | CALL_UNKNOWN=FailureAtTimeout | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 2197389 unique | 67.0 |
| L-5 | `reply-s1` | none | TAKEOVER=WhenNextNeeded | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | **FAILS** | W-L5, W-L5b reached | 1554650 (graph) | 86.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, D29-1, D29-2a, D29-2b, D29-3 | `reply-d` | none | CALL_UNKNOWN=FailureAtTimeout | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 2197389 unique | 55.4 |
| E-3, X-3 | `reply-d` | none | CALL_UNKNOWN=FailureAtTimeout | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 2197389 unique | 55.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `slice-d1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 90846 unique | 3.8 |
| E-3, E-5, X-3, L-5 | `slice-d1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 90846 unique | 3.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `slice-d2` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 109466 unique | 4.6 |
| E-3, E-5, X-3, L-5 | `slice-d2` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 109466 unique | 4.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, D29-1, D29-2a, D29-2b, D29-3, L-5 | `slice-s1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-L5, W-L5b reached | 644097 unique | 27.9 |
| E-3, X-3 | `slice-s1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 644097 unique | 27.9 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3, D29-4, D29-5 | `module-d1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY reached | 821125 unique | 35.7 |
| E-3, E-5, X-3, L-5 | `module-d1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 821125 unique | 35.7 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1 | `two-calls` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-X1 reached | 2101666 unique | 79.2 |
| LS-1, E-5, E-6, L-5 | `two-calls` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 2101666 unique | 79.2 |
| X-3 | `two-calls` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 2101666 unique | 79.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `run-and-call + MAX_CRASHES=1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 9312195 unique | 457.4 |
| LS-1, E-5, E-6, L-5 | `run-and-call + MAX_CRASHES=1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 9312195 unique | 457.4 |
| X-3 | `run-and-call + MAX_CRASHES=1` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 9312195 unique | 457.4 |
| L-5 | `slice-s1` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 642925 (graph) | 47.3 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `reply-d1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 218584 unique | 11.3 |
| E-3, E-5, X-3, L-5 | `reply-d1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 218584 unique | 11.3 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `reply-d2` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 253451 unique | 8.8 |
| E-3, E-5, X-3, L-5 | `reply-d2` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 253451 unique | 8.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, D29-1, D29-2a, D29-2b, D29-3, L-5 | `reply-s1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-L5, W-L5b reached | 1557354 unique | 87.8 |
| E-3, X-3 | `reply-s1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 1557354 unique | 87.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3, D29-4, D29-5 | `reply-module-d1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY reached | 1929660 unique | 97.8 |
| E-3, E-5, X-3, L-5 | `reply-module-d1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 1929660 unique | 97.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1 | `reply-two-calls` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-X1 reached | 6160721 unique | 331.0 |
| LS-1, E-5, E-6, L-5 | `reply-two-calls` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 6160721 unique | 331.0 |
| X-3 | `reply-two-calls` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 6160721 unique | 331.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `reply-run-and-call` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 941757 unique | 37.9 |
| LS-1, E-5, E-6, L-5 | `reply-run-and-call` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 941757 unique | 37.9 |
| X-3 | `reply-run-and-call` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 941757 unique | 37.9 |
| L-5 | `reply-d1` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | vacuous | W-L5 reached; W-L5b not reached | 217890 (graph) | 10.9 |
| L-5 | `reply-d2` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | vacuous | W-L5 reached; W-L5b not reached | 252597 (graph) | 11.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1, L-5 | `reply-d` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6, W-X2, W-X1, W-L5, W-L5b reached | 9486447 unique | 383.1 |
| E-3, X-3 | `reply-d` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 9486447 unique | 383.1 |
| L-5 | `reply-s1` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 1554650 (graph) | 81.5 |
| L-5 | `reply-module-d1` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | vacuous | W-L5 reached; W-L5b not reached | 1926802 (graph) | 98.5 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `reply-module-d` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 7249247 unique | 226.7 |
| E-3, E-5, E-6, X-3, L-5 | `reply-module-d` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-E6, W-L5b not reached | 7249247 unique | 226.7 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `slice-d1` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 189280 unique | 3.0 |
| E-3, E-5, X-3, L-5 | `slice-d1` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 189280 unique | 3.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `slice-d2` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 231178 unique | 5.6 |
| E-3, E-5, X-3, L-5 | `slice-d2` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 231178 unique | 5.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, D29-1, D29-2a, D29-2b, D29-3, L-5 | `slice-s1` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-L5, W-L5b reached | 1060361 unique | 30.9 |
| E-3, X-3 | `slice-s1` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 1060361 unique | 30.9 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3, D29-4, D29-5 | `module-d1` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY reached | 1359002 unique | 34.3 |
| E-3, E-5, X-3, L-5 | `module-d1` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 1359002 unique | 34.3 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1 | `two-calls` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-X1 reached | 2747277 unique | 80.0 |
| LS-1, E-5, E-6, L-5 | `two-calls` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 2747277 unique | 80.0 |
| X-3 | `two-calls` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 2747277 unique | 80.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `run-and-call` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 515364 unique | 18.1 |
| LS-1, E-5, E-6, L-5 | `run-and-call` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 515364 unique | 18.1 |
| X-3 | `run-and-call` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 515364 unique | 18.1 |
| L-5 | `slice-s1` | ZoneFollowers | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 1058489 (graph) | 33.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `slice-d1` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 189280 unique | 4.6 |
| E-3, E-5, X-3, L-5 | `slice-d1` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 189280 unique | 4.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `slice-d2` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 231178 unique | 4.2 |
| E-3, E-5, X-3, L-5 | `slice-d2` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 231178 unique | 4.2 |
| L-5 | `reply-two-calls` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | vacuous | W-L5 reached; W-L5b not reached | 6146201 (graph) | 338.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, D29-1, D29-2a, D29-2b, D29-3, L-5 | `slice-s1` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-L5, W-L5b reached | 1060361 unique | 22.4 |
| E-3, X-3 | `slice-s1` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 1060361 unique | 22.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3, D29-4, D29-5 | `module-d1` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY reached | 1359002 unique | 22.1 |
| E-3, E-5, X-3, L-5 | `module-d1` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 1359002 unique | 22.1 |
| L-5 | `reply-run-and-call` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | vacuous | W-L5 reached; W-L5b not reached | 941757 (graph) | 41.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `run-and-call` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 488895 unique | 14.7 |
| LS-1, E-5, E-6, L-5 | `run-and-call` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 488895 unique | 14.7 |
| X-3 | `run-and-call` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 488895 unique | 14.7 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1 | `two-calls` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-X1 reached | 2747277 unique | 57.1 |
| LS-1, E-5, E-6, L-5 | `two-calls` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 2747277 unique | 57.1 |
| X-3 | `two-calls` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 2747277 unique | 57.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `run-and-call` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 515364 unique | 14.4 |
| LS-1, E-5, E-6, L-5 | `run-and-call` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-LS1, W-E5, W-E6, W-L5b not reached | 515364 unique | 14.4 |
| X-3 | `run-and-call` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 515364 unique | 14.4 |
| L-5 | `slice-s1` | Raft | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 1058489 (graph) | 25.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1, L-5 | `reply-module-d + CALL_TRIES=2 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E5, W-E6, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1, W-L5, W-L5b reached | 6594992 unique | 174.0 |
| LS-1, E-3, X-3 | `reply-module-d + CALL_TRIES=2 + MAX_DROPS=0 + MAX_LAPSES=0` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-LS1, W-E3 not reached | 6594992 unique | 174.0 |
| L-5 | `reply-d` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 9478127 (graph) | 344.9 |
| L-5 | `reply-module-d` | none | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | vacuous | W-L5 reached; W-L5b not reached | 7243201 (graph) | 553.7 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1, L-5 | `slice-d + CALL_TRIES=2` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6, W-X2, W-X1, W-L5, W-L5b reached | 4122943 unique | 143.7 |
| E-3, X-3 | `slice-d + CALL_TRIES=2` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 4122943 unique | 143.7 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1, L-5 | `slice-d` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6, W-X2, W-X1, W-L5, W-L5b reached | 17058292 unique | 671.7 |
| E-3, X-3 | `slice-d` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 17058292 unique | 671.7 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1, L-5 | `slice-d + CALL_TRIES=2` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6, W-X2, W-X1, W-L5, W-L5b reached | 5510998 unique | 137.8 |
| E-3, X-3 | `slice-d + CALL_TRIES=2` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 5510998 unique | 137.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1, L-5 | `slice-d + CALL_TRIES=2` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6, W-X2, W-X1, W-L5, W-L5b reached | 5510998 unique | 147.2 |
| E-3, X-3 | `slice-d + CALL_TRIES=2` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 5510998 unique | 147.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `module-d` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 3267533 unique | 86.0 |
| E-3, E-5, E-6, X-3, L-5 | `module-d` | PerNodeLogSealed | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-E6, W-L5b not reached | 3267533 unique | 86.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1, X-3, L-5 | `reply-d + CALL_TRIES=3` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | no failure found; incomplete | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6, W-X2, W-X1, W-L5, W-L5b reached; W-E3 not reached | 13920854 unique | 1151.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `module-d` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 4482710 unique | 168.4 |
| E-3, E-5, E-6, X-3, L-5 | `module-d` | ZoneFollowers | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-E6, W-L5b not reached | 4482710 unique | 168.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, D29-1, D29-2a, D29-2b, D29-2c, D29-3, D29-4, D29-5, X-1 | `module-d` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-X2, W-RUN-PAGES, W-RUN-FAILS, W-RUN-REPLAY, W-X1 reached | 4482710 unique | 115.2 |
| E-3, E-5, E-6, X-3, L-5 | `module-d` | Raft | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-E6, W-L5b not reached | 4482710 unique | 115.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6, D29-1, D29-2a, D29-2b, D29-2c, D29-3, X-1, L-5 | `reply-two-calls + MAX_DROPS=1 + MAX_LAPSES=1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | no failure found; incomplete | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-X2, W-X1, W-L5 reached; W-E5, W-E6, W-L5b not reached | 31328743 unique | 1150.3 |
| X-3 | `reply-two-calls + MAX_DROPS=1 + MAX_LAPSES=1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-E3 reached | 31328743 unique | 1150.3 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4, D29-1, D29-2a, D29-2b, D29-3 | `reply-e4-d1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 8703095 unique | 295.6 |
| E-3, E-5, X-3, L-5 | `reply-e4-d1` | none | none | safety and liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-E3, W-E5, W-L5b not reached | 8703095 unique | 295.6 |
