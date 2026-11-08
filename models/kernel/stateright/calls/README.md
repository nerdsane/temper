# The calls model

## What it is, and what it is not

A small Stateright model of one mechanism of the Temper v2 kernel: outside calls through the egress door, section 4.6 of `kernel-model/kernel-protocol.md`. It is one of four small models (barrier, messages, claims, calls), one per mechanism, as Sesh ruled on 31 October. 4.6's steps are modelled as the protocol states them, guards included. The rest of the kernel is cut down to what those steps read and what can change it. Where the protocol and SPEC 0.2 differ, SPEC wins, and the difference is reported, never modelled around.

It is not a proof. Every result is "checked to" a stated size. The safety core is proven for any size in Verus; this model checks the mechanism itself. It does not cover messages, claims, the barrier or the program's own traces.

## Running it

Every check goes through the shared runner, which builds offline and caps memory (7G), threads (4) and time (20 minutes):

```sh
kernel-model/small/run.sh calls check --size=slice-d --mode=dfs --sym               # safety, exhaustive
kernel-model/small/run.sh calls check --size=slice-d --check=quiescence --mode=dfs --sym
kernel-model/small/run.sh calls check --size=slice-d --check=fair                    # L-5 under A-1 to A-3
kernel-model/small/run.sh calls check --size=target --mode=sim --runs=200000 --depth=200 --seed=7
kernel-model/small/run.sh calls check --size=slice-d --set MAX_CRASHES=0 --set MAX_DROPS=0 \
    --set MAX_LAPSES=0 --mode=shortest --stop=X-1                                    # shortest failing run
```

`--set NAME=Value` takes the named choices (`OUTSIDE_CALL`, `CALL_UNKNOWN`, `TAKEOVER`, `LOG_DESIGN`), the constants `NODES`, `CALL_TRIES`, `MAX_CRASHES`, `MAX_STEALS`, `MAX_FENCES`, `MAX_DROPS`, `MAX_LAPSES`, the workload `CALLS` (for example `d,d,d1`) and `START=Holder|Empty`. A run prints each property's result and label, the states, and each witness, and appends one line to `runs.log`. `batch.sh <name> <list>` runs a list through the runner and keeps each output in `out/<name>-<line>.txt`; `lists/R1.txt` to `R6.txt` hold every run behind RESULTS.md, and `lists/Q.sh` the self-checks and the replay below. `target/release/results <first UTC time>` rebuilds RESULTS.md from `RESULTS.in.md` and `runs.log`.

Files: `src/model.rs` (state, steps, reduction), `src/props.rs` (properties, witnesses), `src/main.rs` (sizes, searches, labels), `src/fair.rs` (liveness under fairness), `src/bin/results.rs` (the results table). Beside it, `small/calls-replay/` replays one given run of finding F1 on these same steps, and `small/calls-selfcheck-pos/` and `-epoch/` are copies with one named check weakened. `Cargo.lock` is build metadata; leave it out of a shared copy.

## Sizes

`d` honours keys and has a status query; `d1` is at most once; S1's `d` only honours keys. Every size has one actor b, WINDOW none, MAX_FENCES 0 unless named, and starts from 4.10's first cut. RESULTS.md gives each size's states.

| Size | NODES | Workload | CALL_TRIES | Crashes, steals, drops, lapses |
|---|---|---|---|---|
| `slice-s1` (4.10's CALL slice, S1 constants) | 2 | k1 Call(B, d) | 2 | 1, 1, 1, 1 |
| `slice` (4.10's CALL slice, S2 constants) | 2 | k1 Call(B, d), k2 Call(B, d1) | 3 | 1, 1, 1, 1, checked split by faults |
| `slice-d`, `slice-d1`, `slice-t2` | 2 | k1 to d; k1 to d1; as `slice` | 3; 3; 2 | 1, 1, 1, 1 |
| `n3-d`, `n3-d1` | 3 | as `slice-d`, `slice-d1` | 3 | 1, 1, 1, 1 |
| `e4-d`, `e4-d1` (epochs reach 4) | 3 | k1 to d; k1 to d1 | 3 | 2, 1, 2, 1 |
| `e4-s1`, `e4-n2` (epochs reach 4) | 2 | as `slice-s1`; k1 to d | 2; 3 | 2, 1, 1, 1; 2, 1, 1, 0 |
| `e3` | 2 | k1, k2 Call(B, d), k3 Call(B, d1) | 3 | 1, 1, 1, 1 |
| `target` (random simulation) | 3 | as `e3` | 3 | 2, 1, 2, 1 |

## The reduction, and why each cut is safe

The rule: the cut-down rest must allow every behaviour the full protocol allows at the mechanism's edge, and may allow more. A behaviour is ruled out only by a property the Verus proof proves, or by a guarantee of the protocol's own steps.

1. **One actor b, holding record B; no messages, claims or control actor.** 4.10's CALL slice is b and DESTS. A Call move needs no claim (4.4). With no control actor, `adopted` and every `cp` are 0, so G-CP, G-ADOPT and G-CATCHUP always hold; each is only a guard, so this adds behaviours. A change removes only Send (3.1).
2. **MAX_BATCH 1, and stage sends its own Append.** 4.10's second named cut.
3. **The lease is one flag per node.** Renew sets it; Lapse, a fault counted by MAX_LAPSES, clears it. G-LEASE is the only clock read in these steps, and only as a guard (4.1 Serving and stage). With MAX_LAPSES 0, Acquire sets it.
4. **No time.** No guard of 4.6 reads a clock (QueryTimeout: "the clock decides only when"). WINDOW is none. Requests and faults are bounded by counters only, which allows more than MAX_TIME does.
5. **A view is a length.** S-3 ViewsAreConfirmed, proven in Verus (`theorem_other`). Recover loads the store before any read (G-LOAD, 4.1), so the disk is not needed.
6. **A crash restarts the node at once.** A down node takes no step, and a crashed node is a Follower either way (4.1, 4.8).
7. **Unload then Load is one step, Reload** (model.rs:398): while Serving, with no call in its view that has not ended, a Holder reloads the store's log and stays Holder with no epoch check (4.2).
8. **No snapshot, copy or compaction.** `load(b)` is the whole log: SC-6 CompactionKeepsFacts, proven in Verus (`theorem_core`).
9. **Takeovers of other actors.** Under PerNodeLogSealed, taking another actor from b's owner seals the owner's stream and moves b to an epoch granted to no one (4.9). That is Fence (model.rs:386), bounded by MAX_FENCES and costing nothing else. The protocol charges such a takeover a steal while b's owner holds the other actor, or nothing when the owner lost it in an earlier crash and then took b again (from 3.9: n0 takes g, crashes, takes b; another node takes g), so a free fence allows more. MAX_FENCES is 0 unless a size names it: then b is alone on its stream, as in 4.10's slice, and the label says MAX_FENCES 0. A fence multiplies the states fifteen to twenty times, so it is checked at the smaller sizes (results). Under ZoneFollowers a takeover fences nothing beyond its actor (4.9). Under Raft every actor on the log changes epoch and owner together (AcquireAll, 4.9), and a node is demoted for one actor only on an epoch mismatch (4.1 Recover, Sync) or for all of them by a crash (4.8). So AcquireAll by b's current holder is never enabled, and AcquireAll is Acquire here. recoverTail is in full.
10. **The start.** n0 Holder of b at epoch 1, loaded and leased, with Create(B) committed under k0: 4.10's first cut plus one create that 3.9 reaches. `START=Empty` starts at 3.9.
11. **The destination keeps `done[d]` only.** No step or property reads `performed[d][key]` (3.6, section 5).
12. **One principal and a fixed workload,** delivered to any node any number of times (3.5). A Call on an absent B is dropped, not answered Refused; nothing here reads Refused.
13. **`forget`** (model.rs:560) clears what no later step or property reads, and `--sym` renames nodes. A part is dropped from the wire only when G-POS or G-EPOCH, called as the same functions StoreReceive uses (model.rs:192, 194), refuses it at every reachable length or epoch; a `began` entry only when G-BEGIN (model.rs:196) refuses it. So a plant of one of those checks also changes `forget`.

The Verus citations hold for the Verus model. Its header says that 4.3 to 4.6 fitting its abstract steps is argued, not proved (K4), and that it applies protocol findings F4 to F6, which are not in the protocol text. With one actor and no Adopt, F4 to F6 do not touch this slice.

## Steps and properties

Steps, in `src/model.rs`. Each named check is one marked line; G-EPOCH, G-POS and G-BEGIN are the functions at 192-196.

| Step | Protocol | Line | | Step | Protocol | Line |
|---|---|---|---|---|---|---|
| Request (Call moves) | 4.1, 3.10 | 328 | | SendCall (G-BEGIN, G-KEY) | 4.6 | 430 |
| StoreReceive (G-EPOCH, G-POS) | 4.1 | 340 | | Perform | 4.6 | 441 |
| Sync (G-ACK, G-SETTLE) | 4.1 | 354 | | EndCall | 4.6 | 452 |
| Acquire (G-BUMP) | 4.1 | 370 | | Query | 4.6 | 458 |
| Fence | 4.9 | 386 | | AnswerStatus | 4.6 | 468 |
| Reload (Unload, Load) | 4.2 | 398 | | GotStatus | 4.6 | 478 |
| Recover (G-LOAD, recoverTail) | 4.1, 4.9 | 407 | | QueryTimeout | 4.6 | 486 |
| Begin (G-QUERY) | 4.6 | 423 | | LateAnswer (second value) | 3.10 | 492 |
| fold, End's fold | 3.2 | 97, 252 | | Renew, Lapse (the lease) | 4.5 | 499 |
| valid (G-DEDUP, G-ONE) | 3.2 | 124 | | Crash (with Restart) | 4.8 | 506 |
| Serving, stage (G-LEASE) | 4 | 264, 270 | | Drop | 4.8 | 512 |

Properties, in `src/props.rs`: each is checked at the step that can break it (`observe`, line 37), or read off the state. Witnesses are at 172-232.

| Property | Section | Line | | Property | Section | Line |
|---|---|---|---|---|---|---|
| SC-1(a), SC-1(b) | 5.1 | 137, 41 | | E-1 CallAfterConfirm | 5.2 | 88 |
| SC-2, SC-3 | 5.1 | 44, 45 | | E-2 StoredKey | 5.2 | 85 |
| SC-5(b) | 5.1 | 73 | | E-3 OneInFlightPerRecord | 5.2 | 49 |
| S-1(a), its own copy of valid | 5.2 | 46, 111 | | E-4 AtMostOnceDestination | 5.2 | 98 |
| S-2(a), S-2(c) | 5.2 | 74, 76 | | E-5 CallOutcomeTrue | 5.2 | 61 |
| S-4 | 5.2 | 140 | | E-6 QueryBeforeResend | 5.2 | 64 |
| LS-1 | 5.2 | 47 | | L-5 CallEnds: quiescence; fairness | 5.3 | 252; fair.rs:328 |
| X-1 DoneNeverSentAgain | SPEC S-DOOR-12 | 89 | | H-1a, H-1b (FromHandlerCode's promise) | 2.2 | 91, 253 |
| X-2 UnknownPutToQuery | SPEC S-WORK-07 | 52 | | | | |

X-1 and X-2 are not in section 5: they check two SPEC sentences the protocol does not promise, because SPEC wins. S-1(a), LS-1 and H-1a cannot fail unless a step is changed; they are kept to catch such a change. Liveness is checked as quiescence (no state with no step enabled has a call that has not ended; 5.3) and by `fair.rs` under A-1 to A-3, as its header states.

## Named choices

Each choice of protocol 2.2 that acts in 4.6's steps, or names L-5, is a Rust enum with v2's value first (model.rs:17-31), switchable on its own.

| Constant (DIFF) | v2's value | Other value | What switching changes | Result |
|---|---|---|---|---|
| OUTSIDE_CALL (DIFF-19) | KernelAfterConfirm | FromHandlerCode | the node sends the call during Request's check, under a key derived from the client key, and journals no attempt; H-1a and H-1b replace E-1, E-3 to E-6 and L-5 | as expected: H-1b fails after one dropped CallReq and holds with none; H-1a and E-2 hold |
| CALL_UNKNOWN (DIFF-20) | StaysUnknown | FailureAtTimeout | no destination is at most once; no status query; retries to CALL_TRIES, then failed; LateAnswer | as expected: all hold |
| TAKEOVER (DIFF-28) | WhenOwnerLost | WhenNextNeeded | Acquire is fair only while a request is retried | as expected: L-5 fails |
| LOG_DESIGN | PerNodeLogSealed | ZoneFollowers, Raft | recoverTail; Fence only under PerNodeLogSealed | the same results under each |

The other rows act in 4.1, 4.2, 4.5 and 4.7 (StoreReceive's fence and confirm, Flush, snapshots, Compact, Request's dedup), which here are the cut-down rest, and their "if switched" columns name log, message, claim and barrier properties. Two could still change what the door does, and no model switches them yet: FENCE's second value (a Recheck before `began` fills; the log is `restore(a)`) and CLIENT_RETRY's (a repeat of a Call move may commit a second call).

## Results

Every label reads "checked to the calls model at the CALL slice (b and DESTS), size <size> (<constants>; cuts: ...) (<search>), LOG_DESIGN=<value>, <switched choices or v2's design>"; liveness labels add "under A-1, A-2, A-3" or "liveness checked as quiescence". A run where some property fails or is vacuous is labelled "results per property", and each property carries its own result. RESULTS.md lists every run. A power loss on 31 October wiped every output, so every check was run again on 1 November on the same build: each exhaustive search, fair-cycle check and shortest run gave the state count and results of 31 October, and only the time-bounded runs differ (RESULTS.md, "The rerun of 1 November").

- **Holds at every size checked, under every LOG_DESIGN:** E-1 to E-6, L-5 (as quiescence and under A-1 to A-3), SC-1, SC-2, SC-3, SC-5(b), S-1(a), S-2(a), S-2(c), S-4 and LS-1. Largest exhaustive runs: `slice-t2` 118.7M states (157.7M under ZoneFollowers and Raft); `slice` with every set of three fault kinds (largest 138.5M) and every pair; `slice-d` with MAX_FENCES 1, 175.8M; `e3` with CALL_TRIES 1 and no drop or lapse, 112.7M. L-5 under fairness up to a 28.3M-state graph (`n3-d`).
- **Vacuous, and labelled so,** where a size cannot reach the witness: E-3 with one call, E-5 and L-5 with `d1` alone, LS-1 with no lapse, the safety core with no steal.
- **Fails:** X-1 and X-2, the two SPEC sentences the protocol does not promise (findings F1, F2).
- **Not exhaustive:** `slice` with all four faults at once (stopped at 212.8M states), `e3` with retries and a steal (164.9M), and `target`, checked by random simulation only (4.61M walks of at most 200 states). Simulation never found X-1, so it deserves little weight here.

## Planted bugs

Plants are chosen and run by agents that write no model; the writer has not read them. They ran on the build before the audit's fixes. 9 of 11 were caught: P10 and K1 by E-2; P11 and P12 by E-1 (and E-4 at `slice-d1`); O1, O2 and O3 by E-3; Q1 and Q2 by E-6. Two were not:

- **Q3** (X-1 turned vacuous at `slice-t2`) suggests thin coverage of the status query's done answer: no property requires that a done answer settles the call; E-5 only checks a Settle that happens.
- **B1** (only X-1 and X-2 failed, as in the base model) suggests thin coverage of the sends of an attempt: nothing bounds the sends per journaled Begin at a destination that is not at most once (5.4's fact 11 is not a property). Also, on that build `forget` hid plants of G-POS, G-EPOCH and G-BEGIN (audit finding 1). Both should be run again on this build.

## The audit, and what changed

An independent audit re-ran 13 checks (all matched) and found four medium and ten low problems. All are fixed or answered; RESULTS.md has the full table.

- **`forget` hid three named checks** (medium). G-EPOCH, G-POS and G-BEGIN are now functions that the steps and `forget` share. Self-check copies (`small/calls-selfcheck-pos/`, `-epoch/`): a G-POS that accepts an earlier position is caught by S-1(a) and SC-3, and a G-EPOCH that accepts an older epoch by SC-2, each in 3 steps; before, neither showed.
- **Other actors' takeovers were missing** (medium). Added as Fence under PerNodeLogSealed, bounded by MAX_FENCES (reduction 9). Under Raft it is no gap: AcquireAll moves every actor at once, cited. A fence multiplies the states fifteen to twenty times, so MAX_FENCES is 1 only at `slice-s1`, `slice-d1` and `slice-d`; with it, F1 needs no steal.
- **The S2 CALL slice was never exhaustive** (medium). Now checked split by faults: every pair of fault kinds and all four sets of three, each to the end.
- **Labels** (medium). W-L5b is now evaluated by the fair check; "checked to" only when every property is checked; slice and cuts named; KEYS lists k0; shortest runs say their witnesses were not evaluated.
- **Low:** `queried` pruning made exact; Reload (Unload then Load) added; S-1(a) checks its own copy of valid; simulation checks each walk's last state; every check re-run on the final build; F1 and F2 citations; the Verus caveat (reductions); the named-choice reason; a person's name and the helper scripts removed; size noted. Reload and the exact pruning grew the states 1.3 to 2.1 times.

## Protocol findings

Both were tried by an independent refuter, who mapped every step onto section 4 over the full state of section 3, and both are **confirmed**. RESULTS.md has the traces and the options.

- **F1 (X-1, SPEC S-DOOR-12: "an effect the destination reports done is never sent again").** SendCall needs only that the node is Holder, began the attempt, and sees it started in its own view (4.6; R-7). So a replaced holder can send its journaled attempt after the new holder's status query reported done and Settle was journaled. Shortest run 20 steps with one steal (`out/R2-2.txt`), or 21 with a fence and no steal (`out/R3-2.txt`); none with a crash alone (`out/R1-3.txt`). A 21-step run that needs no duplicated request is replayed on these steps by `small/calls-replay/`. It also breaks the letter of S-WORK-07 ("by its actor's current log holder"), which R-7 already reads as the holder that journaled the start. Recommended: reword S-DOOR-12 to R-7's reading, and require a destination with a status query to honour keys or be labelled "may repeat". A protocol fix needs a lease fence on SendCall, which rests on clocks.
- **F2 (X-2, SPEC S-WORK-07: "an unknown outcome is first put to the destination's status query").** End's fold makes the last attempt's unknown final, and Query runs only while the call is idle, so that unknown is never put to the query. Shortest run 19 steps, no fault (`out/R1-2.txt`). Recommended, since SPEC wins: the last unknown folds to idle; the query runs; done gives Settle, anything else a new GiveUp(q) record that ends the call unknown. The refuter checked that fix in a copy: X-2 then holds at `slice-d`. The alternative, rewording S-WORK-07, would reverse a rule Sesh adopted (prep/ANSWERS.md:420), so it needs Sesh.

## Comparison with the big model

None to compare. The big model's `runs.log` holds 187 runs of the LOG, MSG, BARRIER and ALL slices, and none reports E-1 to E-6 or L-5. These are the first results for 4.6.

## What is open

- Not exhaustive: `slice` with all four faults at once, `e3` with retries and a steal, `target`; simulation never found X-1.
- MAX_FENCES 1 only at `slice-s1`, `slice-d1` and `slice-d`; every other size has b alone on its stream.
- FENCE's and CLIENT_RETRY's second values; a finite WINDOW (a repeat after the window gives an at-most-once destination the same key twice, so E-4 as worded would fail; worth checking); what destinations perform (`performed` is dropped); clocks and backoff; fairness only where the graph fits in memory; plants Q3 and B1 to re-run.
- Out of scope: messages, claims, the barrier (the other small models), batches of two or more, snapshots, more than one principal, Conflict and Refused answers, stuck-work moves (S-WORK-17), and the program's traces (C-11).
