# The calls model: results

31 October 2026, after the audit; every check run again on 1 November. Outside calls through the egress door (kernel protocol section 4.6), checked in a small Stateright model of their own; README.md says what is in it and how to run it. Nothing here is proven: every result is "checked to" the size it names, under the log design and switched choices it names.

A power loss on 31 October stopped this work while its last runs waited for a slot, and wiped every run's output. So on 1 November every check behind a result here was run again through `small/run.sh`, on the final build (its sources are unchanged since 2026-10-31T16:07:31Z; `lists/final-build.sha256`). Every number below comes from those runs (2026-11-01T15:52:33Z on); "The rerun of 1 November" compares them with 31 October's, and the table at the end lists each one.

## In short

- **Every property of section 5 that these steps can break holds at every size checked, under every log design**: E-1 to E-6, L-5 (as quiescence and under A-1 to A-3), and SC-1, SC-2, SC-3, SC-5(b), S-1(a), S-2(a), S-2(c), S-4 and LS-1 for call records and Call moves.
- **The full CALL slice at the S2 constants is now covered exhaustively**, split by faults: every pair of fault kinds and all four sets of three, each to the end (largest 138.5M states). All four faults at once still stop at the 1150 s limit (212.8M states).
- **Two protocol findings, both confirmed by an independent refuter.** Both are places where SPEC promises more than the protocol does.
  - **F1 (X-1, SPEC S-DOOR-12).** A replaced holder can send an attempt after the status query reported the effect done and the kernel journaled it. Shortest run 20 steps with one steal, or 21 with another actor's takeover and no steal.
  - **F2 (X-2, SPEC S-WORK-07).** The last attempt's unknown outcome ends the call without being put to the status query. Shortest run 19 steps, no fault.
- **Each named choice's second value behaves as its row says**: FromHandlerCode fails H-1b after one dropped request and holds with none; FailureAtTimeout holds; WhenNextNeeded fails L-5.
- **The audit's four medium findings are fixed**, and the low ones too (section "The audit"). A self-check now shows a weakened G-POS or G-EPOCH caught in 3 steps; before the fix, `forget` hid both.

## Sizes

Every size has one actor b, WINDOW none, and no clock read but the lease (README, reductions 3 and 4). `d` honours keys and has a status query; `d1` is at most once; S1's `d` only honours keys. Each run starts with n0 Holder of b at epoch 1 and Create(B) committed under k0 (4.10's first cut), except `START=Empty`, which starts at 3.9. MAX_FENCES is 0 unless named. States are PerNodeLogSealed's, with ZoneFollowers and Raft (always equal) in brackets.

| Size | NODES | Workload | CALL_TRIES | Crashes, steals, drops, lapses | Epochs reach | Exhaustive: states |
|---|---|---|---|---|---|---|
| `slice-s1` | 2 | k1 Call(B, d), S1's d | 2 | 1, 1, 1, 1 | 3 | 0.64M (1.06M); `START=Empty` 1.19M; `MAX_FENCES=1` 11.3M |
| `slice-d1` | 2 | k1 Call(B, d1) | 3 | 1, 1, 1, 1 | 3 | 0.09M (0.19M); `MAX_FENCES=1` 1.39M |
| `slice-d` | 2 | k1 Call(B, d) | 3 | 1, 1, 1, 1 | 3 | 8.84M (11.9M); `START=Empty` 15.4M; `MAX_FENCES=1` 175.8M |
| `slice` | 2 | k1 Call(B, d), k2 Call(B, d1) | 3 | split by faults | 3 | crash, steal and drop: 138.5M; crash, steal and lapse: 106.7M; steal, drop and lapse: 27.7M; crash, drop and lapse: 2.35M; crash and steal: 25.9M; steal and drop: 6.96M (7.24M); steal and lapse: 5.00M; crash and drop: 0.77M; crash and lapse: 0.55M; drop and lapse: 0.09M; all four: stopped at 212.8M |
| `slice-t2` | 2 | as `slice` | 2 | 1, 1, 1, 1 | 3 | 118.7M (157.7M) |
| `n3-d1`, `n3-d` | 3 | as `slice-d1`, `slice-d` | 3 | 1, 1, 1, 1 | 3 | 0.14M (0.30M); 14.3M (19.8M) |
| `e4-d1` | 3 | k1 Call(B, d1) | 3 | 2, 1, 2, 1 | 4 | 2.93M (11.1M) |
| `e4-s1` | 2 | as `slice-s1` | 2 | 2, 1, 1, 1 | 4 | 4.87M (11.2M) |
| `e4-n2` | 2 | k1 Call(B, d) | 3 | 2, 1, 1, 0 | 4 | 17.7M (28.9M) |
| `e4-d` | 3 | k1 Call(B, d) | 3 | 2, 1, 2, 1 | 4 | split: 2, 1, 0, 0 gives 8.73M (epoch 4); 1, 1, 2, 0 gives 9.20M |
| `e3` | 2 | k1, k2 Call(B, d), k3 Call(B, d1) | 3 | 1, 1, 1, 1 | 3 | with CALL_TRIES 1, a crash and a steal: 112.7M; with CALL_TRIES 2 and one crash: 21.5M, one drop: 2.74M, no fault: 0.63M; with CALL_TRIES 3 and no fault: 5.06M; with CALL_TRIES 2 and a steal: stopped at 164.9M |
| `target` | 3 | as `e3` | 3 | 2, 1, 2, 1 | 4 | random simulation only: 4.61M walks (4.13M under ZoneFollowers) of at most 200 states in 400 s, seed 7; 2.64M walks for quiescence |

`slice` is protocol 4.10's CALL slice (two nodes, b and the destinations, at most two client requests, one crash, one steal, one drop) with the S2 constants b uses, and `slice-s1` the same with S1's. With all four faults at once it does not finish within the cap (it stopped at its 1150 s limit at 212.8M states; the first build at 188.1M), so it is checked split by faults, and `slice-d`, `slice-d1` and `slice-t2` split it by workload. The others push past it one dimension at a time: three nodes (`n3-`), epochs to 4 with two crashes and a steal (`e4-`), three Call moves with KEYS {k0, k1, k2, k3} (`e3`), and all of them at once (`target`). A `+ NAME=Value` is a `--set` on that run.

## Results by property

v2's design. "Exhaustive" names the largest sizes whose search finished; the table at the end has every run.

| Property | Exhaustive, largest sizes | Simulation | Result |
|---|---|---|---|
| E-1 CallAfterConfirm, E-2 StoredKey | `slice-t2` (118.7M; 157.7M under ZoneFollowers and Raft), `slice` split by faults, `e3` with CALL_TRIES 1, `n3-d`, `e4-n2`, `e4-d` split | `target` | holds |
| E-3 OneInFlightPerRecord | `slice-t2`, `slice` split, `e3` with CALL_TRIES 1 (three Call moves) | `target` | holds; vacuous at one-call sizes, which cannot reach its witness |
| E-4 AtMostOnceDestination | `slice-t2`, `slice` split, `e3`, `e4-d1`, `n3-d1` | `target` | holds |
| E-5 CallOutcomeTrue | `slice-t2`, `slice` split, `n3-d`, `e4-n2`, `e4-s1` | `target` | holds; vacuous where no call can be answered after a retry (d1 alone, CALL_TRIES 1) |
| E-6 QueryBeforeResend | `slice-t2`, `slice` split, `n3-d`, `e4-n2`, `e4-d` split | `target` | holds |
| L-5 CallEnds, as quiescence | `slice-t2` (118.7M), `e4-n2`, `n3-d`, `slice-d`, `e4-s1`, `slice` with steal and drop, `slice-s1` (also with MAX_FENCES 1) | `target` (2.64M walks) | holds; vacuous at `slice-d1` (W-L5b unreachable) |
| L-5 CallEnds, under A-1, A-2, A-3 | `n3-d` (28.3M-state graph), `e4-n2` (17.6M), `slice-d` (8.8M; 11.9M under ZoneFollowers), `e4-s1`, `slice-s1` (also under Raft, and with MAX_FENCES 1: 11.3M) | none | holds; vacuous at `slice-d1`, now labelled so by the binary itself |
| SC-1, SC-2, SC-3, SC-5(b), S-1(a), S-2(a), S-2(c), S-4 | as E-1, and with MAX_FENCES 1 at `slice-d` (175.8M) | `target` | holds (the safety core is also proven for any size in Verus) |
| LS-1 DecidedUnderLease | every size with MAX_LAPSES 1, largest `slice-t2` and `slice` with crash, steal and lapse (106.7M) | `target` | holds; vacuous with MAX_LAPSES 0 |
| X-1 DoneNeverSentAgain (SPEC S-DOOR-12) | fails at every size with `d`, CALL_TRIES 3 and a steal or a fence, under every design run; holds at CALL_TRIES 2 and with no steal or fence | never found by simulation | **FAILS: finding F1** |
| X-2 UnknownPutToQuery (SPEC S-WORK-07) | fails at every size with `d` | `target` | **FAILS: finding F2** |

S-1(a), LS-1 and H-1a cannot fail unless a step is changed (props.rs header); they are there to catch such a change. Random simulation never found X-1, which exhaustive search finds at once: its run needs one particular interleaving, which says how much weight a simulation result can bear here.

## The named choices

Each choice of protocol 2.2 that acts in 4.6's steps, or names L-5, is a Rust enum with v2's value first and the default (model.rs:17-31), switched from the command line on its own. Each second value was run, and each row's expected result appeared.

| Constant (DIFF) | v2's value | Other value | What switching changes | Expected | Result |
|---|---|---|---|---|---|
| OUTSIDE_CALL (DIFF-19) | KernelAfterConfirm | FromHandlerCode | Request sends the call during the check, before the append, under a key derived from the client key; no attempt is journaled. E-1, E-3 to E-6 and L-5 are dropped; H-1a (one derived key) and H-1b (each committed call reached its destination) are checked. | H-1b fails after one dropped CallReq, and holds with none | **As expected.** H-1b fails with one drop (`slice-d` as quiescence, 1,517 states; `slice-s1` under fairness; `target` by simulation) and holds with none (`slice-d`, 7,405; `slice-s1` under fairness, 7,315). H-1a and E-2 hold (`slice-d`, 24,353). The failing run: the handler sends the call, its CallReq is dropped, the Call move commits and is answered, and nothing sends it again. |
| CALL_UNKNOWN (DIFF-20) | StaysUnknown | FailureAtTimeout | No destination is at most once; G-QUERY and Query are off; an unknown or transient End is retried up to CALL_TRIES, then the call fails; a later answer is journaled as LateAnswer. E-4 and E-6 are dropped; E-5's and L-5's endings are answered or failed. | no failure | **As expected: all hold.** E-1, E-2 and E-5 at `slice-d` (3.78M states; E-3 vacuous with one call), L-5 as quiescence there and under fairness at `slice-s1` (0.92M) and `slice-d` (3.77M), and `target` by simulation (200K walks). X-1 and X-2 do not apply: there is no status query. |
| TAKEOVER (DIFF-28) | WhenOwnerLost | WhenNextNeeded | Acquire is fair only while a request for b is retried (this slice has no messages, claims or checks). Acts only on fairness. | L-5 fails | **As expected: L-5 fails** at `slice-s1` and `slice-d` (8.83M-state graph). The run: n1 takes b, commits the Call move and crashes; with no request retried, no Acquire is fair, so the call is never begun. |
| LOG_DESIGN | PerNodeLogSealed | ZoneFollowers, Raft | recoverTail may restage a part the old holder left (4.9); Fence exists only under PerNodeLogSealed. | every property the same | **As expected**: the same results under each value, X-1 and X-2 failing in each. recoverTail adds states (`slice-t2`: 118.7M against 157.7M); ZoneFollowers and Raft give equal counts, as reduction 9 says. |

The other rows of 2.2 act in steps of 4.1, 4.2, 4.5 and 4.7 (StoreReceive's fence and confirm, Flush, Recover's snapshot, Compact, Request's dedup, timers, messages, claims, the barrier), which here are the cut-down rest, and their "if switched" columns name properties of the log, messages, claims and the barrier, not E-1 to E-6 or L-5. Two of them could still change what the door does, and neither is switched here or, yet, in any model: FENCE's second value delays `began` until a Recheck step and makes the log `restore(a)`; CLIENT_RETRY's second value lets a repeat of a Call move commit a second call. Both are open.

## Protocol findings

Both are places where SPEC promises more than the protocol does. SPEC wins, so each is reported, not modelled around. Each was tried by an independent refuter, who mapped its traces onto section 4 over the full state of section 3; both are **confirmed**.

### F1. A replaced holder can send an attempt after the effect was reported done (X-1; SPEC S-DOOR-12)

SPEC S-DOOR-12: the status query is called "to settle an unknown outcome before any resend, journaling an answer that the effect was done as the effect's outcome (S-WORK-07), so an effect the destination reports done is never sent again". In the protocol, SendCall (4.6) needs only `Holder(n, a)`, the attempt in `began[n]` and the node's own view showing it started. It reads no lease, epoch, seal or store. So a holder that journaled `Begin(q, j)` and was then replaced can still send attempt j after the new holder's status query reported done and `Settle(q)` was journaled.

It needs CALL_TRIES of at least 3, a destination with a status query, and the holder replaced while up: by a steal, or, since the audit, by another actor's takeover (Fence, PerNodeLogSealed) with no steal. In the full kernel that second way needs one crash and no steal: from 3.9, n0 takes g, crashes, restarts and takes b, commits the Call and journals a Begin; another node then takes g, which is no steal since n0 no longer holds g, and the seal of n0's stream fences b while n0 is up and Holder. At CALL_TRIES 2 it cannot happen: the done report must come before the last attempt, which leaves no later journaled attempt to send.

Shortest runs: 20 steps at `slice-d + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0`, with one steal (`out/R2-2.txt`); 21 steps at `slice-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_FENCES=1 + MAX_DROPS=0 + MAX_LAPSES=0`, the same run with Fence and then Acquire in place of the steal (`out/R3-2.txt`); and none with one crash and no steal or fence (`out/R1-3.txt`, 4,455 states), since a crash loses the node's `began`. The 20-step run uses a duplicate copy of a request: d performs attempt 1, then answers a copy of it transient, so n0 resends without a status query and stalls after journaling attempt 2.

The 21-step run below needs no duplicate. It came from the first build, and the refuter mapped it onto section 4; its printout was lost with the power loss. So `small/calls-replay/` replays it, step by step, on this build's own steps (it compiles `calls/src/model.rs` and `props.rs` as they are): every step is enabled where the run takes it, and X-1 fails at step 21 and nothing else fails, under each LOG_DESIGN (`calls-replay/out-PerNodeLogSealed.txt`, `-ZoneFollowers.txt`, `-Raft.txt`).

The 21-step run, which needs no duplicated request (q is k1's call to d; every step is a section 4 step with its guards):

| # | Step | Guards that hold, and what changes |
|---|---|---|
| 1-2 | Request(n0, k1, Call(B, d)); StoreReceive (4.1) | Serving; k1 unseen; B open. G-EPOCH, G-POS; the reply is delivered: Receipt |
| 3-4 | Begin(n0, b, q); StoreReceive | j = 1, G-QUERY, valid (G-ONE, 1 ≤ 3); confirmed adds (q, 1) to began[n0]. n0 now stalls |
| 5 | Acquire(n1, b) (4.1) | epoch 2, owner n1; n0 is up and Holder, so this is the one steal. n0's own state is unchanged |
| 6 | Recover(n1, b) | load(b); the epoch matches; no tail: Holder |
| 7-8 | EndCall(n1, b, q, 1, unknown); StoreReceive | (q, 1) is in neither began[n1] nor called[n1]. End folds: idle, tries 1, last unknown |
| 9-10 | Query(n1, b, q); QueryTimeout(n1, b, q) | StatusReq(d, key, 1) is sent; queried[n1][q] := 1 |
| 11-13 | Begin(n1, b, q); StoreReceive; SendCall(n1, b, q, 2) | G-QUERY holds through queried; CallReq(d, key, 2) with the stored key |
| 14-15 | EndCall(n1, b, q, 2, unknown); StoreReceive | (q, 2) in called[n1], no CallAns: idle, tries 2, last unknown |
| 16 | Query(n1, b, q) | StatusReq(d, key, 2) |
| 17 | Perform(d, CallReq(d, key, 2)) | performed: key into done[d] |
| 18 | AnswerStatus(d, StatusReq(d, key, 2)) | StatusAns(key, 2, done): **the destination reports the effect done** |
| 19-20 | GotStatus(n1, b, q, done); StoreReceive | Settle(q) is journaled: the call is answered |
| 21 | SendCall(n0, b, q, 1) | n0 is up and still Holder; (q, 1) in began[n0]; its view ends at Begin(q, 1), so G-BEGIN holds. **CallReq(d, key, 1) goes out after the done report: X-1 fails** |

d honours keys, so no second effect happens here. A destination that declares a status query but does not honour keys would perform the effect twice. The same send also breaks the letter of S-WORK-07 ("by its actor's current log holder"), which section 8 R-7 and prep/SETTLED.md:302 already read as "the holder that journaled the start". So one decision covers both sentences.

| Option | What changes | Cost |
|---|---|---|
| **A (recommended).** Reword S-DOOR-12 to R-7's reading: after the status query reports done, the kernel never begins another attempt; an attempt a replaced holder already journaled may still be sent once, with the same key. Add one declaration rule: a destination that declares a status query honours keys, or is labelled "may repeat". This also confirms R-7's reading of S-WORK-07. | SPEC text only | none in the protocol |
| B. Keep S-DOOR-12 as written, with a lease fence (the refuter's design): Begin records its node; SendCall adds G-LEASE; EndCall's "begun by another node" branch waits until that node's lease has run out by 2 * SKEW and raises its lease version (as LapseScan does); a renewal after a lapse empties `began`. | four guards in 4.6 and 4.5 | a fourth property that rests on clocks (section 1) |
| C. SendCall re-reads the store first | one guard | narrows the window but cannot close it: a holder can stall between the read and the send (4.8) |

### F2. The last attempt's unknown outcome is never put to the status query (X-2; SPEC S-WORK-07)

SPEC S-WORK-07: "an unknown outcome is first put to the destination's status query where it declares one (S-DOOR-12), and a typed transient failure, or an unknown outcome the query does not settle as done, is retried ... up to a stated bound ..., after which the effect ends unknown". In the protocol, End's fold (3.2) makes an unknown End at j = CALL_TRIES final (`unknown`), and Query, GotStatus and QueryTimeout (4.6) run only while the call is idle with last unknown. So the last attempt's unknown outcome ends the call without the query, although its CallReq is still on the wire and the destination may perform it and then report it done. It needs no fault.

Shortest run 19 steps at `slice-d` with no fault (`out/R1-2.txt`, 204 states).

The 19-step run, all by n0 under epoch 1: Request and StoreReceive (the Call commits); Begin(q, 1), StoreReceive, SendCall, Perform (transient), EndCall(q, 1, transient), StoreReceive: idle, tries 1; the same for attempt 2; Begin(q, 3), StoreReceive, SendCall; EndCall(q, 3, unknown), since (q, 3) is in called[n0] and no CallAns for attempt 3 is on the wire; StoreReceive: End folds to `unknown` because j = CALL_TRIES. **X-2 fails.** The refuter reproduced it in a copy (19 steps, 204 states).

| Option | What changes | Cost |
|---|---|---|
| **A (recommended, since SPEC wins).** At a destination with a status query, the last unknown End folds to idle with last unknown; Query, GotStatus and QueryTimeout run as for any attempt; done gives Settle; otherwise Begin, at j0 = CALL_TRIES, stages a new record `GiveUp(q)` (key `digest(q, give up)`, valid when idle at CALL_TRIES with last unknown) that folds to `unknown`. E-5 counts GiveUp as the outcome unknown. | 3.2's fold, one record kind, one Begin branch | one more status query per call that ends unknown |
| B. Reword S-WORK-07 to S-DOOR-12's "before any resend" | SPEC text | **reverses a rule Sesh adopted** (S-WORK-07's Why and prep/ANSWERS.md:420: "an unknown outcome is first put to a destination's status query where it declares one"); S-WORK-17 ("an outside call already sent ends unknown unless the destination's status query settles it") reads the same way. Needs Sesh. |

The refuter put option A into a copy (`small/calls-verify-2/`): X-2 then holds at `slice-d` (8,202,927 states, exhaustive), with its witness and a new one (a call ended by GiveUp after its last query) reached, and E-5 and E-6 still hold. Its liveness (L-5) was not run.

## The reduction's assumptions, with their citations

The rest of the kernel is cut down to what 4.6's steps read and what can change it. Each line either allows more than the protocol does, or rules a behaviour out by citing a property the Verus proof proves or a guarantee of the protocol's own steps. README.md gives each in full.

| # | Assumption | Citation |
|---|---|---|
| 1 | One actor b; no messages, claims or control actor; `adopted` and every `cp` are 0, so G-CP, G-ADOPT and G-CATCHUP hold | 4.10 (the CALL slice is b and DESTS); 4.4 (a Call move claims nothing); each of the three is only a guard (4 Serving and stage, 4.1 Recover, 4.5 Renew), so dropping it adds behaviours; 3.1 (a change removes only Send) |
| 2 | MAX_BATCH 1, and stage sends its own Append | 4.10's second named cut |
| 3 | The lease is one flag per node, set by Renew and cleared by Lapse (a counted fault); with MAX_LAPSES 0, Acquire sets it | G-LEASE is the only clock read in these steps (4 Serving and stage), and only as a guard |
| 4 | No time, SKEW or MAX_TIME; requests and faults are bounded by counters only | no guard of 4.6 reads a clock (QueryTimeout: "the clock decides only when"); WINDOW none; allows more than MAX_TIME |
| 5 | A view is a length; no disk or LoseDisk | S-3 ViewsAreConfirmed, proven in Verus (`theorem_other`); 4.1 Recover loads the store before any read (G-LOAD) |
| 6 | A crash restarts the node at once, as a Follower with its memory lost | 4.1, 4.8: a down node takes no step, and a crashed node is a Follower either way |
| 7 | Unload then Load is one step, Reload | 4.2: Unload needs Serving and no call that has not ended; Load needs only Holder; the two in a row are Reload |
| 8 | No snapshot, copy or compaction; `load(b)` is the whole log | SC-6 CompactionKeepsFacts, proven in Verus (`theorem_core`) |
| 9 | Another actor's takeover is Fence under PerNodeLogSealed, up to MAX_FENCES of them at no other cost (0 unless a size names it: b alone on its stream); none under ZoneFollowers; under Raft AcquireAll is Acquire | 4.9's table; a free fence allows more than the protocol's charge (a steal, or an earlier crash); with MAX_FENCES 0 the result is labelled as such; under Raft, AcquireAll moves every actor on the log at once (4.9), and a node is demoted for one actor only on an epoch mismatch (4.1 Recover, Sync) or for all by a crash (4.8) |
| 10 | Start with n0 Holder of b at epoch 1, loaded and leased, with Create(B) committed | 4.10's first named cut, plus one create that 3.9 reaches by 4.1's steps; compared with `START=Empty` below |
| 11 | Only `done[d]` is kept, not `performed[d][key]` | 3.6 and section 5: no step and no property reads `performed` |
| 12 | One principal, a fixed workload, each request deliverable to any node any number of times; a Call on an absent B is dropped, not answered Refused | 3.5; no property here reads Refused (S-1(c) is the log's) |
| 13 | `forget` clears what no later step and no property reads; `--sym` renames nodes | exact given the named checks it calls (G-POS, G-EPOCH, G-BEGIN as functions); every property is symmetric in nodes |

The Verus citations (5 and 8) hold for the Verus model. Its header says that 4.3 to 4.6 fitting its abstract steps is argued, not proved (K4), and that it applies protocol findings F4 to F6, which are not yet in the protocol text; with one actor and no Adopt, F4 to F6 do not touch this slice.

No trace needed the reduction tightened: both finding traces map step by step onto section 4, guards included.

## Planted bugs

Plants are chosen and run by agents that write no model; the writer has not read them. They ran on the build before the audit's fixes, and the results below are theirs, as reported. 9 of 11 were caught.

| Plant | Caught | By | At |
|---|---|---|---|
| P10 | yes | E-2 StoredKey | `slice-s1`, exhaustive |
| P11 | yes | E-1 CallAfterConfirm (and E-4 at `slice-d1`) | `slice-s1`, exhaustive |
| P12 | yes | E-1 CallAfterConfirm (and E-4 at `slice-d1` with no fault) | `slice-s1`, exhaustive |
| K1 | yes | E-2 StoredKey | `slice-s1`, exhaustive |
| O1, O2 | yes | E-3 OneInFlightPerRecord | shortest run at `slice-t2` |
| O3 | yes | E-3 OneInFlightPerRecord | `slice` with no fault, exhaustive |
| Q1, Q2 | yes | E-6 QueryBeforeResend | `slice-d`, exhaustive |
| Q3 | **no** | none: X-1 turned vacuous at `slice-t2` (its witness, a call settled by its status query, was not reached), X-2 failed as in the base model | `slice-t2` |
| B1 | **no** | none: only X-1 and X-2 failed, as in the base model | `slice-d` |

What the two misses suggest, without looking at them:

- **Q3: the status query's done answer.** No property of section 5 requires that a done answer settles the call. E-5 only checks a Settle that happens, E-6 only that a query was asked, and L-5 holds whether the call ends answered or unknown. So a change that stops settling shows only as a vacuous X-1. A property such as "a call whose last attempt's status query answered done ends answered" would catch it.
- **B1: the sends of an attempt.** E-1 checks that the sender journaled a Begin, E-2 the key, and E-4 one send per key, but only at an at-most-once destination. Nothing bounds the sends per journaled Begin at `d`, or checks that a send happens while the sender's view shows the attempt started (5.4's fact 11, "each Begin is sent at most once", is not a property). Also, on the build B1 ran on, `forget` re-implemented G-POS, G-EPOCH and G-BEGIN, so a plant of one of them could not show (audit finding 1, now fixed). B1 and Q3 should be run again on this build.

## The audit, and what was done

An independent audit read the model and re-ran 13 of its checks; each matched. Its findings, most severe first, and what changed. Every check was then run again on the final build.

| # | Finding (severity) | What was done |
|---|---|---|
| 1 | `forget` re-implemented G-EPOCH, G-POS and G-BEGIN, so a plant of one of them changed nothing, and W-SC1's refusal was never taken under PerNodeLogSealed (medium) | **Fixed.** The three checks are functions (model.rs:192-196) that StoreReceive, SendCall and `forget` all call. `forget` drops a part only if G-POS or G-EPOCH refuses it at every length or epoch a run can reach, and a `began` entry only if G-BEGIN refuses it. W-SC1 asks G-EPOCH whether the older node's part is refused. Self-check copies `small/calls-selfcheck-pos/` and `small/calls-selfcheck-epoch/`, each with one of those lines weakened, run at `slice-s1`: a G-POS that accepts an earlier position fails S-1(a) and SC-3 in 3 steps (a copy of a landed Append lands again; 156 states); a G-EPOCH that accepts an older epoch fails SC-2 in 3 steps (the old holder's part lands after a steal; 165 states). Shortest runs in `calls-selfcheck-*/out-shortest-*.txt`; a DFS of each at `slice-s1` also fails E-5 in the first (stopped at its 300 s limit, 60.5M states) and S-4 in the second (5.50M states, exhaustive). The audit found that before the fix such a change altered nothing. |
| 2 | Other actors' takeovers were missing: under PerNodeLogSealed a seal of b's owner's stream moves b to an epoch granted to no one, and the audit read Raft's AcquireAll as able to re-elect b's holder (medium) | **Fixed for PerNodeLogSealed** with a Fence step (model.rs:386), bounded by its own MAX_FENCES and costing no steal or crash, which allows more than the protocol (it charges a steal, or an earlier crash of b's owner). A fence multiplies the states fifteen to twenty times (`slice-d`: 8.84M to 175.8M), so MAX_FENCES is 1 at `slice-s1`, `slice-d1` and `slice-d` and 0 elsewhere, named in every label; with 1 it gives F1 with no steal. A first version charged each fence as a steal; it grew every size five to eight times and was dropped before the final build. **Not a gap under Raft, with a citation**: AcquireAll moves every actor on the log at once (4.9), and a node is demoted for one actor only on an epoch mismatch (4.1) or for all by a crash (4.8), so b's current holder is never "not Recovering or Holder of them all". README reduction 9. |
| 3 | The full CALL slice at the S2 constants was never exhaustive (medium) | **Fixed.** `slice` is checked split by faults: every pair of fault kinds and all four sets of three, each exhaustive (sizes table). All four at once still does not fit the cap (stopped at 212.8M states). |
| 4 | Labels: the fair check never evaluated W-L5b; a run whose property fails was labelled "checked to"; the slice and its cuts were not named; KEYS left out k0; shortest runs said "not reached" for witnesses they never evaluate (medium) | **Fixed.** fair.rs records W-L5b; the run label is "checked to" only when every property is checked, and otherwise "results per property"; every label names "the CALL slice (b and DESTS)" and both cuts; KEYS lists k0; shortest runs say "witnesses not evaluated". |
| 5 | Pruning of `queried` was not exact for a replaced Holder (low) | **Fixed**: an entry is dropped only once its attempt is past for good (model.rs:618). |
| 6 | Unload then Load lets a replaced Holder refresh its view without demotion, which the model could not do (low) | **Fixed** by a Reload step (model.rs:398). |
| 7 | H-1a, LS-1 and S-1(a) cannot fail unless a step is changed (low) | **Marked** as such here and in props.rs; S-1(a) now checks its own copy of valid (props.rs:111). |
| 8 | Random simulation did not check a walk's last state (low) | **Fixed** (main.rs `run_sim`). |
| 9 | The table's "final build" began before the last source change (low) | **Fixed**: every check was re-run on the final build, and again on 1 November after the power loss; the table holds only the 1 November runs. |
| 10 | F1 and F2 lacked citations (low) | **Added**: F2's option B reverses a rule Sesh adopted; F1's option A confirms R-7's reading of S-WORK-07. |
| 11 | The Verus citations lacked the K4 and F4 to F6 caveat (low) | **Added** (README, reductions). |
| 12 | The stated reason for leaving out the other named choices was wrong (low) | **Corrected** (named choices, above). |
| 13 | Naming: one person's name in a comment; helper scripts in an outside language; Cargo.lock names outside crates (low) | **Fixed**: the comment is gone; the helpers are replaced by `src/bin/results.rs`; Cargo.lock is build metadata to leave out of a shared copy. |
| 14 | Size (low) | model.rs and props.rs are 989 lines together (model.rs 721, props.rs 268), under the aim of 1,000 but not well under it; main.rs, the command line, is 515 more, and fair.rs 352. Kept, with reasons: `Decl.keys` (the label names the declarations run), H-1a (the other design's promise), the Z- witnesses (they show what a size reached), `--mode=shortest` (finding traces). |

## Comparison with earlier results

None to compare for 4.6. The big kernel model's `runs.log` holds 187 runs, of the LOG, MSG and BARRIER slices and of ALL, and none reports E-1 to E-6 or L-5. Against this model's own first report: every property has the same result, X-1 and X-2 fail at the same sizes with the same shortest runs (20 and 19 steps), and the named choices behave as before. The state counts are higher, by 1.3 to 2.1 times, from Reload and the exact pruning of `queried`.

## The rerun of 1 November

87 runs of the model (`lists/R1.txt` to `R6.txt`), 3 replays and 5 self-check runs (`lists/Q.sh`), all through `small/run.sh` on the final build. 31 October's `runs.log` was lost, so they are compared with that session's own record of its runs on the same build:

- **80 runs gave the same state count**: every exhaustive search, fair-cycle check and shortest-run search, and the two simulations bounded by walks (200K each). Every property and witness has the same result wherever the record kept it.
- **3 simulations are bounded by 400 s, not by walks**, so they made a different number of walks: 4,605,323 against 3,854,758 (`target`), 4,129,957 against 4,127,888 (ZoneFollowers), 2,639,023 against 2,599,208 (quiescence). Their results are the same: X-2 fails, X-1 is not found, the rest hold.
- **1 run stops at its 1150 s limit**: `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` at 164.9M states against 154.0M. X-2 fails in both; the rest is incomplete.
- **3 runs are new**: the two sets of three fault kinds that were waiting for a slot when the power went, `slice + MAX_CRASHES=0` (steal, drop and lapse; 27.7M states; only X-1 and X-2 fail) and `slice + MAX_STEALS=0` (crash, drop and lapse; 2.35M; X-2 fails, X-1 holds, and the properties whose witness needs a steal are vacuous), and `slice` with all four faults, stopped at 212.8M states.
- **Self-checks**: the shortest runs are 3 steps, as before (156 and 165 states; on 31 October the G-EPOCH copy's shortest run had not finished on the final build, and took 232 states on the build before). The replay of F1's 21-step run is new.

Run times differ with the machine's load: the largest, `slice-t2` under Raft, took 803 s against 996 s.

## What is not covered

- **Exhaustive at the biggest sizes.** `slice` with all four faults at once (stopped at its 1150 s limit at 212.8M states), `e3` with CALL_TRIES 2 and a steal (stopped at 164.9M), and `target`. These are covered by their exhaustive parts and by random simulation, which is not exhaustive and never found X-1.
- **Fences at the bigger sizes.** MAX_FENCES 1 is checked at `slice-s1` (safety, quiescence, fairness), `slice-d1` (safety, quiescence) and `slice-d` (safety, 175.8M states), and in the shortest X-1 run; every other size has MAX_FENCES 0 (b alone on its stream, as in 4.10's slice), as its label says.
- **The other named choices.** FENCE's second value (a Recheck step before `began` fills, and the log as `restore(a)`) and CLIENT_RETRY's (a repeat of a Call move may commit a second call) could change what the door does; no model switches them yet.
- **A finite WINDOW.** Every size has WINDOW none. A client's repeat of a Call move after the window commits a second Call move whose derived key equals the first's (3.1), so an at-most-once destination would get that key twice and E-4, stated per key, would fail, although SPEC allows a repeat after the window (S-COMMIT-03). Worth checking next; it may be a wording issue in E-4.
- **What a destination performs.** `performed` is dropped, so the model checks sends, not effects. It does not check, for example, that a call journaled `failed` at an at-most-once destination after a transient answer was not performed by a duplicate copy of the request.
- **Clocks and backoff.** No skew, deadlines or backoff; like the protocol, the model assumes CALL_TRIES backoffs fit inside the dedup window and the destination's key time (4.6).
- **Liveness under fairness** only where the whole graph fits (`fair.rs` keeps it, without symmetry); above that, L-5 is checked as quiescence.
- **Thin coverage the plants suggest**: the status query's done branch (Q3) and the sends per journaled Begin at a destination that is not at most once (B1). See "Planted bugs".
- **Out of scope here**: messages, claims, the barrier and the control actor (the other small models), batches of two or more and Adopt's drop of unsent parts, snapshots and compaction (SC-6, proven), more than one principal, Conflict and Refused answers, S-WORK-17's moves on stuck work, decoding answers, and C-11's check of the program's traces.
- **`--sym`** barely helps at two nodes, since the start gives n0 a role the other lacks; it is sound, since every property is symmetric in nodes.

## The table

One row per run and result: a run's properties that share a result share a row, with their witnesses. Every check of the 1 November rerun is here, built from `runs.log` by `target/release/results 2026-11-01T15:52:33Z`; `out/` holds each run's whole output, traces included (`out/R<stream>-<line>.txt` for line <line> of `lists/R<stream>.txt`). Each row's label is "checked to the calls model at the CALL slice (b and DESTS), size <Size> (<Check>), LOG_DESIGN=<LOG_DESIGN>" with its switched choices, its constants as the sizes table gives them, and "+ NAME=Value" for each `--set`; a FAILS row's result is its label, and a vacuous row is "vacuous at <Size>". A run the runner's 20-minute or memory cap stopped has a "no result" line in `runs.log` and no row. The size witnesses (Z-) are in `runs.log`. The replay and the self-checks log to `small/calls-replay/runs.log` and `small/calls-selfcheck-*/runs.log`. The 31 October runs and outputs were lost with the power loss; `small/calls-prev/` keeps the first build's sources and the 31 October run lists.

| Properties | Size | LOG_DESIGN | Switched | Check | Result | Witnesses | States | Seconds |
|---|---|---|---|---|---|---|---|---|
| X-2 | `slice-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | shortest failing run (BFS, one thread); witnesses not evaluated | **FAILS**, shortest run 19 steps | not evaluated | 204 unique | 0.0 |
| X-1 | `slice-d + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | shortest failing run (BFS, one thread); witnesses not evaluated | no-failure | not evaluated | 4455 unique | 0.0 |
| H-1b | `slice-s1 + MAX_DROPS=0` | PerNodeLogSealed | OUTSIDE_CALL=FromHandlerCode | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-H1b reached | 7315 (graph) | 0.0 |
| H-1b | `slice-d` | PerNodeLogSealed | OUTSIDE_CALL=FromHandlerCode | liveness as quiescence, DFS, symmetry, exhaustive | **FAILS** | W-H1b reached | 1517 unique | 0.2 |
| H-1b | `slice-d + MAX_DROPS=0` | PerNodeLogSealed | OUTSIDE_CALL=FromHandlerCode | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-H1b reached | 7405 unique | 0.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-2a, S-2c, S-4, E-1, E-2 | `slice + MAX_CRASHES=0 + MAX_STEALS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-SC3, W-SC5, W-E1 not reached | 92229 unique | 0.8 |
| S-1a, LS-1, E-3, E-4, E-5, E-6, X-1 | `slice + MAX_CRASHES=0 + MAX_STEALS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-LS1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 92229 unique | 0.8 |
| X-2 | `slice + MAX_CRASHES=0 + MAX_STEALS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 92229 unique | 0.8 |
| X-1 | `slice-d + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | shortest failing run (BFS, one thread); witnesses not evaluated | **FAILS**, shortest run 20 steps | not evaluated | 9266 unique | 0.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-2, H-1a | `slice-d` | PerNodeLogSealed | OUTSIDE_CALL=FromHandlerCode | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-H1a reached | 24353 unique | 0.2 |
| H-1b | `slice-s1` | PerNodeLogSealed | OUTSIDE_CALL=FromHandlerCode | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | **FAILS** | W-H1b reached | 24057 (graph) | 0.2 |
| L-5 | `slice-d1` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | vacuous | W-L5 reached; W-L5b not reached | 90582 (graph) | 0.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `slice-d1` | Raft | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 189280 unique | 0.8 |
| E-3, E-5 | `slice-d1` | Raft | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 189280 unique | 0.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `n3-d1` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 299854 unique | 1.2 |
| E-3, E-5 | `n3-d1` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 299854 unique | 1.2 |
| SC-1a, SC-1b, SC-2, S-4, LS-1, E-1, E-2 | `slice + MAX_STEALS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-LS1, W-E1 not reached | 769574 unique | 3.6 |
| SC-3, SC-5b, S-1a, S-2a, S-2c, E-3, E-4, E-5, E-6, X-1 | `slice + MAX_STEALS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC3, W-SC5, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 769574 unique | 3.6 |
| X-2 | `slice + MAX_STEALS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 769574 unique | 3.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `slice-s1` | Raft | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 1060361 unique | 4.8 |
| E-3 | `slice-s1` | Raft | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 1060361 unique | 4.8 |
| L-5 | `slice-d1 + MAX_FENCES=1` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-L5b not reached | 1391379 unique | 6.2 |
| H-1b | `target` | PerNodeLogSealed | OUTSIDE_CALL=FromHandlerCode | liveness as quiescence, simulation, 200000 walks of at most 200 states, seed 1 | **FAILS** | W-H1b reached | 4767251 visited in 200000 walks | 10.2 |
| L-5 | `slice-s1` | PerNodeLogSealed | CALL_UNKNOWN=FailureAtTimeout | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 920239 (graph) | 9.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `e4-s1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 4865901 unique | 20.8 |
| E-3 | `e4-s1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 4865901 unique | 20.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-2a, S-2c, S-4, LS-1, E-1, E-2 | `e3 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-SC3, W-SC5, W-LS1, W-E1 not reached | 5063992 unique | 25.0 |
| S-1a, E-3, E-4, E-5, E-6, X-1 | `e3 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-E3, W-E4, W-E5, W-E6, W-X1 reached | 5063992 unique | 25.0 |
| X-2 | `e3 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 5063992 unique | 25.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-5 | `target` | PerNodeLogSealed | CALL_UNKNOWN=FailureAtTimeout | simulation, 200000 walks of at most 200 states, seed 1 | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E5 reached | 12470179 visited in 200000 walks | 28.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 6961444 unique | 46.8 |
| LS-1 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-LS1 not reached | 6961444 unique | 46.8 |
| X-1, X-2 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 6961444 unique | 46.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 7242377 unique | 49.0 |
| LS-1 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-LS1 not reached | 7242377 unique | 49.0 |
| X-1, X-2 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | ZoneFollowers | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 7242377 unique | 49.0 |
| L-5 | `slice-d` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 8837070 unique | 51.6 |
| X-1 | `slice-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_FENCES=1 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | shortest failing run (BFS, one thread); witnesses not evaluated | **FAILS**, shortest run 21 steps | not evaluated | 10639 unique | 0.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `slice-d1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 90846 unique | 0.6 |
| E-3, E-5 | `slice-d1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 90846 unique | 0.6 |
| L-5 | `slice-d1` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | vacuous | W-L5 reached; W-L5b not reached | 90846 unique | 0.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `n3-d1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 139445 unique | 0.8 |
| E-3, E-5 | `n3-d1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 139445 unique | 0.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `slice-d1` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 189280 unique | 0.8 |
| E-3, E-5 | `slice-d1` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 189280 unique | 0.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-2a, S-2c, S-4, LS-1, E-1, E-2 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-SC3, W-SC5, W-LS1, W-E1 not reached | 629236 unique | 3.0 |
| S-1a, E-3, E-4, E-5, E-6, X-1 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-E3, W-E4, W-E5, W-E6, W-X1 reached | 629236 unique | 3.0 |
| X-2 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 629236 unique | 3.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `slice-s1` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 1060361 unique | 4.0 |
| E-3 | `slice-s1` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 1060361 unique | 4.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `slice-s1 + START=Empty` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 1188076 unique | 4.4 |
| E-3 | `slice-s1 + START=Empty` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 1188076 unique | 4.4 |
| L-5 | `slice-s1` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 642925 (graph) | 6.7 |
| SC-1a, SC-1b, SC-2, S-4, E-1, E-2 | `slice + MAX_STEALS=0 + MAX_DROPS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-E1 not reached | 550500 unique | 2.2 |
| SC-3, SC-5b, S-1a, S-2a, S-2c, LS-1, E-3, E-4, E-5, E-6, X-1 | `slice + MAX_STEALS=0 + MAX_DROPS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC3, W-SC5, W-LS1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 550500 unique | 2.2 |
| X-2 | `slice + MAX_STEALS=0 + MAX_DROPS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 550500 unique | 2.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `slice-s1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 644097 unique | 2.6 |
| E-3 | `slice-s1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 644097 unique | 2.6 |
| L-5 | `slice-s1` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 644097 unique | 2.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `slice-d1 + MAX_FENCES=1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 1391379 unique | 4.8 |
| E-3, E-5 | `slice-d1 + MAX_FENCES=1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 1391379 unique | 4.8 |
| L-5 | `slice-s1` | PerNodeLogSealed | TAKEOVER=WhenNextNeeded | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | **FAILS** | W-L5, W-L5b reached | 642925 (graph) | 7.5 |
| L-5 | `e4-s1` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 4851106 (graph) | 50.1 |
| L-5 | `slice-s1` | Raft | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 1058489 (graph) | 13.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-2a, S-2c, S-4, LS-1, E-1, E-2 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-SC3, W-SC5, W-LS1, W-E1 not reached | 2738122 unique | 13.8 |
| S-1a, E-3, E-4, E-5, E-6, X-1 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-E3, W-E4, W-E5, W-E6, W-X1 reached | 2738122 unique | 13.8 |
| X-2 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 2738122 unique | 13.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `slice-d` | PerNodeLogSealed | CALL_UNKNOWN=FailureAtTimeout | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 3779401 unique | 18.6 |
| E-3 | `slice-d` | PerNodeLogSealed | CALL_UNKNOWN=FailureAtTimeout | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 3779401 unique | 18.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-5, E-6 | `e4-d + MAX_CRASHES=1 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E5, W-E6 reached | 9203556 unique | 51.8 |
| LS-1, E-3 | `e4-d + MAX_CRASHES=1 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-LS1, W-E3 not reached | 9203556 unique | 51.8 |
| X-1, X-2 | `e4-d + MAX_CRASHES=1 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 9203556 unique | 51.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `e4-d1` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 11128230 unique | 41.8 |
| E-3, E-5 | `e4-d1` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 11128230 unique | 41.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | Raft | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 7242377 unique | 49.6 |
| LS-1 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | Raft | none | DFS, symmetry, exhaustive | vacuous | W-LS1 not reached | 7242377 unique | 49.6 |
| X-1, X-2 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | Raft | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 7242377 unique | 49.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | `slice-d + START=Empty` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6 reached | 15443625 unique | 88.7 |
| E-3 | `slice-d + START=Empty` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 15443625 unique | 88.7 |
| X-1, X-2 | `slice-d + START=Empty` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 15443625 unique | 88.7 |
| L-5 | `slice + MAX_CRASHES=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 6961444 unique | 48.6 |
| L-5 | `slice-s1 + MAX_FENCES=1` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 11281190 unique | 52.0 |
| L-5 | `e4-n2` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 17689324 unique | 102.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | `slice-d` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6 reached | 8837070 unique | 53.2 |
| E-3 | `slice-d` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 8837070 unique | 53.2 |
| X-1, X-2 | `slice-d` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 8837070 unique | 53.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | `n3-d` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6 reached | 19810865 unique | 110.3 |
| E-3 | `n3-d` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 19810865 unique | 110.3 |
| X-1, X-2 | `n3-d` | ZoneFollowers | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 19810865 unique | 110.3 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | `slice-d` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6 reached | 11880280 unique | 67.2 |
| E-3 | `slice-d` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 11880280 unique | 67.2 |
| X-1, X-2 | `slice-d` | ZoneFollowers | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 11880280 unique | 67.2 |
| L-5 | `n3-d` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 14253161 unique | 77.6 |
| L-5 | `slice-d` | PerNodeLogSealed | TAKEOVER=WhenNextNeeded | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | **FAILS** | W-L5, W-L5b reached | 8828974 (graph) | 125.0 |
| SC-1a, SC-1b, SC-2, S-4, LS-1, E-1, E-2 | `e3 + CALL_TRIES=2 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-LS1, W-E1 not reached | 21545263 unique | 70.2 |
| SC-3, SC-5b, S-1a, S-2a, S-2c, E-3, E-4, E-5, E-6, X-1 | `e3 + CALL_TRIES=2 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC3, W-SC5, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 21545263 unique | 70.2 |
| X-2 | `e3 + CALL_TRIES=2 + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 21545263 unique | 70.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-5, E-6 | `e4-n2` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E5, W-E6 reached | 17689324 unique | 82.8 |
| LS-1, E-3 | `e4-n2` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-LS1, W-E3 not reached | 17689324 unique | 82.8 |
| X-1, X-2 | `e4-n2` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 17689324 unique | 82.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-5, E-6 | `e4-n2` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E5, W-E6 reached | 28902699 unique | 122.4 |
| LS-1, E-3 | `e4-n2` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-LS1, W-E3 not reached | 28902699 unique | 122.4 |
| X-1, X-2 | `e4-n2` | ZoneFollowers | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 28902699 unique | 122.4 |
| L-5 | `e4-n2` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 17628739 (graph) | 248.4 |
| L-5 | `slice-d` | ZoneFollowers | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 11869652 (graph) | 201.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6, X-1 | `target` | ZoneFollowers | none | simulation, 20000000 walks of at most 200 states, seed 7 | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 225669408 visited in 4129957 walks | 400.0 |
| X-2 | `target` | ZoneFollowers | none | simulation, 20000000 walks of at most 200 states, seed 7 | **FAILS** | W-X2 reached | 225669408 visited in 4129957 walks | 400.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6, X-1 | `target` | PerNodeLogSealed | none | simulation, 20000000 walks of at most 200 states, seed 7 | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 252739388 visited in 4605323 walks | 400.0 |
| X-2 | `target` | PerNodeLogSealed | none | simulation, 20000000 walks of at most 200 states, seed 7 | **FAILS** | W-X2 reached | 252739388 visited in 4605323 walks | 400.0 |
| L-5 | `n3-d` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 28266321 (graph) | 423.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4 | `e3 + CALL_TRIES=1 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4 reached | 112651761 unique | 577.6 |
| LS-1, E-5, E-6, X-1 | `e3 + CALL_TRIES=1 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-LS1, W-E5, W-E6, W-X1 not reached | 112651761 unique | 577.6 |
| X-2 | `e3 + CALL_TRIES=1 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 112651761 unique | 577.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | `e4-d1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E4 reached | 2927617 unique | 10.4 |
| E-3, E-5 | `e4-d1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3, W-E5 not reached | 2927617 unique | 10.4 |
| L-5 | `slice-d` | PerNodeLogSealed | CALL_UNKNOWN=FailureAtTimeout | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 3779401 unique | 18.8 |
| L-5 | `e4-s1` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 4865901 unique | 20.8 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_CRASHES=0 + MAX_DROPS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 5002472 unique | 32.4 |
| X-1, X-2 | `slice + MAX_CRASHES=0 + MAX_DROPS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 5002472 unique | 32.4 |
| L-5 | `slice-t2` | PerNodeLogSealed | none | liveness as quiescence, DFS, symmetry, exhaustive | checked | W-L5, W-L5b reached | 118708189 unique | 670.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `e4-s1` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 11182877 unique | 43.2 |
| E-3 | `e4-s1` | ZoneFollowers | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 11182877 unique | 43.2 |
| L-5 | `slice-d` | PerNodeLogSealed | CALL_UNKNOWN=FailureAtTimeout | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 3772381 (graph) | 43.5 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-5, E-6 | `e4-d + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E5, W-E6 reached | 8726539 unique | 46.0 |
| LS-1, E-3 | `e4-d + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-LS1, W-E3 not reached | 8726539 unique | 46.0 |
| X-1, X-2 | `e4-d + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 8726539 unique | 46.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | `slice-s1 + MAX_FENCES=1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5 reached | 11281190 unique | 45.0 |
| E-3 | `slice-s1 + MAX_FENCES=1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 11281190 unique | 45.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | `slice-d` | Raft | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6 reached | 11880280 unique | 60.4 |
| E-3 | `slice-d` | Raft | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 11880280 unique | 60.4 |
| X-1, X-2 | `slice-d` | Raft | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 11880280 unique | 60.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | `n3-d` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6 reached | 14253161 unique | 78.4 |
| E-3 | `n3-d` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 14253161 unique | 78.4 |
| X-1, X-2 | `n3-d` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 14253161 unique | 78.4 |
| SC-1a, SC-1b, SC-2, S-4, E-1, E-2 | `slice + MAX_STEALS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-SC1, W-E1 not reached | 2345844 unique | 9.4 |
| SC-3, SC-5b, S-1a, S-2a, S-2c, LS-1, E-3, E-4, E-5, E-6, X-1 | `slice + MAX_STEALS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC3, W-SC5, W-LS1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 2345844 unique | 9.4 |
| X-2 | `slice + MAX_STEALS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 2345844 unique | 9.4 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6, X-1 | `slice-t2` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 118708189 unique | 663.1 |
| X-2 | `slice-t2` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 118708189 unique | 663.1 |
| L-5 | `slice-s1 + MAX_FENCES=1` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 11261423 (graph) | 117.6 |
| L-5 | `slice-d` | PerNodeLogSealed | none | liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive) | checked | W-L5, W-L5b reached | 8828974 (graph) | 126.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 25931235 unique | 154.1 |
| LS-1 | `slice + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-LS1 not reached | 25931235 unique | 154.1 |
| X-1, X-2 | `slice + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 25931235 unique | 154.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6, X-1 | `slice-t2` | Raft | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 157723805 unique | 802.7 |
| X-2 | `slice-t2` | Raft | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 157723805 unique | 802.7 |
| L-5 | `target` | PerNodeLogSealed | none | liveness as quiescence, simulation, 20000000 walks of at most 200 states, seed 7 | checked | W-L5, W-L5b reached | 144820768 visited in 2639023 walks | 400.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6, X-1 | `slice-t2` | ZoneFollowers | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6, W-X1 reached | 157723805 unique | 825.1 |
| X-2 | `slice-t2` | ZoneFollowers | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 157723805 unique | 825.1 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6, X-1 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | no failure found; incomplete | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-E5, W-E6, W-X1 reached; W-LS1 not reached | 164889401 unique | 1150.2 |
| X-2 | `e3 + CALL_TRIES=2 + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X2 reached | 164889401 unique | 1150.2 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | `slice-d + MAX_FENCES=1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E5, W-E6 reached | 175821770 unique | 918.7 |
| E-3 | `slice-d + MAX_FENCES=1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-E3 not reached | 175821770 unique | 918.7 |
| X-1, X-2 | `slice-d + MAX_FENCES=1` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 175821770 unique | 918.7 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_CRASHES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 27701295 unique | 160.5 |
| X-1, X-2 | `slice + MAX_CRASHES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 27701295 unique | 160.5 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6 | `slice` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | no failure found; incomplete | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 212812976 unique | 1150.0 |
| X-1, X-2 | `slice` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 212812976 unique | 1150.0 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_DROPS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-LS1, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 106725706 unique | 392.6 |
| X-1, X-2 | `slice + MAX_DROPS=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 106725706 unique | 392.6 |
| SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, E-1, E-2, E-3, E-4, E-5, E-6 | `slice + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | checked | W-SC1, W-SC3, W-SC5, W-E1, W-E3, W-E4, W-E5, W-E6 reached | 138517070 unique | 511.6 |
| LS-1 | `slice + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | vacuous | W-LS1 not reached | 138517070 unique | 511.6 |
| X-1, X-2 | `slice + MAX_LAPSES=0` | PerNodeLogSealed | none | DFS, symmetry, exhaustive | **FAILS** | W-X1, W-X2 reached | 138517070 unique | 511.6 |

