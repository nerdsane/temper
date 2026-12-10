# The calls model

## What it is, and what it is not

A small Stateright model of one mechanism of the Temper v2 kernel: outside calls through the egress adapter, section 4.6 of `../../kernel-protocol.md`, with a calling module run as a durable function (build decisions 28 to 30, SPEC S-MODULE-11). 4.6's steps are modelled as the protocol states them, guards included. The rest of the kernel is cut down to what those steps read and what can change it. Where the protocol and SPEC differ, SPEC wins, and the difference is reported, never modelled around.

The main case is the runtime's fence: the kernel runs as actors on a host with one handler at a time, atomic writes and sends, durable replies, and ownership checked at the reply. That is FENCE = `RecheckOwnerBeforeReply` with NEW_OWNER_SNAPSHOT = `BeforeFirstReply` (protocol 2.2): the store takes any epoch's write, and a holder rechecks ownership before it replies. Every size named `reply-*` runs it, and a run with no `--size` is `reply-d`. The sizes without that prefix keep FENCE = `AtAppend` under each LOG_DESIGN, as a comparison.

It is not a proof. Every result is "checked to" a stated size. It does not cover messages, claims, the barrier or the program's own traces. RESULTS.md says what each run found.

## Running it

Every check goes through the shared runner, which builds offline and caps memory (7G), threads (4) and time (20 minutes), in one of 3 shared slots. A stopped run is no result, never a pass.

```sh
cd models/kernel/stateright
./run.sh calls check --mode=dfs --sym                                   # the default size, reply-d: about a minute on a quiet machine
./run.sh calls check --size=reply-module-d --mode=dfs --sym             # one calling module's run
./run.sh calls check --check=all --mode=dfs --sym                       # safety and L-5 as quiescence, in one search
./run.sh calls check --size=reply-s1 --check=fair                       # L-5 under A-1 to A-3
./run.sh calls check --size=reply-two-calls --mode=shortest --stop=X-3  # shortest failing run
./run.sh calls check --size=reply-d --mode=shortest --stop=Z-LATE-SEND  # shortest run to a witness
./run.sh calls check --size=slice-d --set LOG_DESIGN=Raft --mode=dfs --sym
./run.sh calls/races check                                              # every race model, with its rule and without
./run.sh calls/races check --race=the_go_ahead_rechecks_after_the_store
```

`--set NAME=Value` takes the named choices (`OUTSIDE_CALL`, `CALL_UNKNOWN`, `TAKEOVER`, `FENCE`, `LOG_DESIGN`), the constants `NODES`, `CALL_TRIES`, `MAX_CRASHES`, `MAX_STEALS`, `MAX_FENCES`, `MAX_DROPS`, `MAX_LAPSES`, the workload `CALLS` (for example `d,d1` or `run:d,d1`) and `START=Holder|Empty`. A run prints each property's result and label, the states, and each witness, and appends one line to `runs.log`, which stays out of git. `results <first UTC time>`, built beside the model, rebuilds RESULTS.md from `RESULTS.in.md` and `runs.log`.

Files: `src/model.rs` (state, guards, steps), `src/calling_module.rs` (the module, its replay, its two steps: a reversal of decision 28 deletes this file and the arms that name it), `src/search_machinery.rs` (ghost state, failed-property bits, pruning, renaming nodes), `src/properties.rs` (properties, witnesses), `src/fairness.rs` (liveness under fairness), `src/main.rs` (sizes, searches, labels), `src/bin/results.rs` (the results table), `races/` (the race models). `Cargo.lock` is build metadata.

## Sizes

`d` honours keys and has a status query. `d1` is at most once. `d2` declares both a status query and at most once, where at most once wins (R-23). S1's `d` only honours keys. Every size has one actor b, WINDOW none, MAX_FENCES 0 unless named, and starts from 4.10's first cut. RESULTS.md gives each size's states. A run's workload is at most two client moves, as 4.10 says, unless named.

The fast sizes, each a complete search in about a minute or less on a quiet machine:

| Size (fence at the reply) | Comparison (fence at the store) | NODES | Workload | CALL_TRIES | Crashes, steals, drops, lapses |
|---|---|---|---|---|---|
| `reply-s1` | `slice-s1` | 2 | k1 Call(B, S1's d) | 2 | 1, 1, 1, 1 |
| `reply-d1` | `slice-d1` | 2 | k1 Call(B, d1) | 3 | 1, 1, 1, 1 |
| `reply-d2` | `slice-d2` | 2 | k1 Call(B, d2) | 3 | 1, 1, 1, 1 |
| `reply-d` (the default) | `slice-d` | 2 | k1 Call(B, d) | 2 (`slice-d`: 3) | 1, 1, 1, 1 |
| `reply-module-d1` | `module-d1` | 2 | k1 Run(B, paging module on d1) | 1 | 1, 1, 1, 1 |
| `reply-module-d` | `module-d` | 2 | k1 Run(B, paging module on d) | 1 | 1, 1, 1, 1 |
| `reply-two-calls` | `two-calls` | 2 | k1 Call(B, d), k2 Call(B, d1) | 1 | 1, 1, 0, 0 |
| `reply-run-and-call` | `run-and-call` | 2 | k1 Run(B, paging module on d), k2 Call(B, d1) | 1 | 0, 1, 0, 0 |

The larger sizes go as far as fits under the run limit, by `--set` on those or by name: `reply-t2` (as `reply-two-calls`, CALL_TRIES 2 and every fault), `reply-slice` (4.10's CALL slice at S2's constants, CALL_TRIES 3), `reply-n3-d`, `reply-n3-d1` (3 nodes), `reply-e4-d`, `reply-e4-d1`, `reply-e4-s1`, `reply-e4-n2` (epochs reach 4), `reply-e3` (three Call moves) and `reply-target` (random simulation), with the same names without `reply-` at the store's fence. Their constants are in `src/main.rs`, `config_of_size`, and RESULTS.md lists what each run set.

## The reduction, and why each cut is safe

The rule: the cut-down rest must allow every behaviour the full protocol allows at the mechanism's edge, and may allow more. A behaviour is ruled out only by a property the Verus proof proves, or by a guarantee of the protocol's own steps. Where a cut below rests on an argument, it says so.

1. **One actor b, holding record B; no messages, claims or control actor.** 4.10's CALL slice is b and DESTS. A Call move needs no claim (4.4). With no control actor, `adopted` and every `cp` are 0, so G-CP, G-ADOPT and G-CATCHUP always hold; each is only a guard, so this adds behaviours. A change removes only Send (3.1).
2. **MAX_BATCH 1, and stage sends its own Append.** 4.10's second named cut.
3. **The lease is one flag per node.** Renew sets it; Lapse, a fault counted by MAX_LAPSES, clears it. G-LEASE is the only clock read in these steps, and only as a guard (4.1 Serving and stage). With MAX_LAPSES 0, Acquire sets it.
4. **No time.** No guard of 4.6 reads a clock (QueryTimeout: "the clock decides only when"). WINDOW is none. Requests and faults are bounded by counters only, which allows more than MAX_TIME does. A finite WINDOW is checked by one race model only.
5. **A view is a length.** S-3 ViewsAreConfirmed, proven in Verus for the fence at the store. Under the fence at the reply, cuts 14 and 15 keep it true here. Recover loads the store before any read (G-LOAD, 4.1), so the disk is not needed.
6. **A crash restarts the node at once.** A down node takes no step, and a crashed node is a Follower either way (4.1, 4.8).
7. **Unload then Load is one step, Reload**: while Serving, with no call or run in its view that has not ended, a Holder reloads the store's log and stays Holder with no epoch check (4.2).
8. **No snapshot, copy or compaction.** `load(b)` is the whole log: SC-6 CompactionKeepsFacts, proven in Verus. A cached snapshot under the fence at the reply belongs to the log model.
9. **Takeovers of other actors.** At the store's fence under PerNodeLogSealed, taking another actor from b's owner seals the owner's stream and moves b to an epoch granted to no one (4.9). That is the step `fence`, bounded by MAX_FENCES and costing nothing else, which allows more than the protocol's charge. Under ZoneFollowers a takeover fences nothing beyond its actor, and under Raft AcquireAll is Acquire here (4.9). Under the fence at the reply there is no seal (4.9), so no such step and no LOG_DESIGN: the three designs refine a store that fences, and this one does not.
10. **The start.** n0 Holder of b at epoch 1, loaded and leased, with Create(B) committed under k0: 4.10's first cut plus one create that 3.9 reaches. `START=Empty` starts at 3.9.
11. **The destination keeps `done[d]` only.** No step or property reads `performed[d][key]` (3.6, section 5).
12. **One principal and a fixed workload,** delivered to any node any number of times (3.5). A Call on an absent B is dropped, not answered Refused; nothing here reads Refused.
13. **`forget_what_nothing_reads`** clears what no later step or property reads, and `--sym` renames nodes. A part is dropped from the wire only when G-POS or G-EPOCH, called as the same functions StoreReceive uses, refuses it at every reachable length or epoch; a `began` entry only when G-BEGIN refuses it. So a plant of one of those checks also changes `forget_what_nothing_reads`.
14. **Under the fence at the reply, a new owner's listing, its `Snap` and the read that finds its epoch current are one store call, and `log` is `restore(b)`.** `highest_snap_epoch` names the highest area that starts with a `Snap`. A part of that area lands at its next position. A part of an older area lands where no restore reads it, which changes nothing, so here it is refused. So a replaced owner's late write is in `restore(b)` if it lands before the next owner's `Snap`, with or without that owner's crash first, and is dropped if it lands after. This rests on an argument, not a run: on the host a write can land between a listing and its `Snap`. If that owner still holds the epoch when its `Snap` lands, only a replaced holder's Reload could have read that write, and every reply it makes passes the recheck, and its request handler can send only what `began` already holds, so it maps to a run here where the write lands after the `Snap`. If that owner has lost the epoch by then it never served, so it maps to a run here where it took no Recover step. What this hides: with the listing and the `Snap` one call, a write stored in `restore(b)` stays there, so G-RECHECK's read of the epoch record cannot be removed here and fail: only `record_is_stored` carries weight in this model. The race `the_go_ahead_rechecks_after_the_store` keeps them separate and shows that read is needed, the log model's own runs check the gap at the log's level, and its F-L2 is the run where a replaced holder's Reload holds such a write.
15. **Under the fence at the reply, a holder's slot stays taken until its Recheck,** so it stages its next record only after the last one's Recheck, and StoreReceive's reply carries nothing it needs: Recheck reads the area and the epoch record. The protocol's Serving does not wait for Recheck, so a run there can stage r2 with r1 unanswered. This rests on an argument: such a run differs from one here only in that r1 is unanswered, not in what the store holds or what the egress adapter may send, and here r1's answer and go-ahead are given, which allows more at the egress adapter. Section 7 leaves pipelining beyond one part out of the model too, and with this cut EndCall cannot journal unknown for the holder's own attempt while its go-ahead is pending.
16. **A calling module's instance has no memory of its own.** Its function is a function of its journal alone (decision 29's fifth rule), so an instance is the same computation run again: `replay_the_function` runs it from its first line over the view's journal at each step it takes. A crash then costs nothing to model beyond what 4.8 does, and a fresh instance after a crash is the next step. What a live instance with memory could get wrong is the race `lost_ownership_stops_the_runner`.
17. **One module, one destination, at most two egress calls, and the paging loop of decision 30.** Replies are more pages, the last page, failed and unknown. Refused is left out, since no policy is modelled: the egress adapter's refusal, its secrets and its declared destinations are the race `every_call_uses_egress`. One commit holding a call's end and the next call's start (S-MODULE-11) is here two commits with nothing between them, which the steps allow. Limits, the journal's byte bound, sealing and erasure, and S-WORK-17's moves on a run are out of scope.

The Verus citations hold for the Verus model, whose fit to 4.3 to 4.6 is argued, not proved (K4).

## Steps and properties

Steps are functions in `src/model.rs` and `src/calling_module.rs`, each named for its protocol step, with its doc comment citing the section.

| Step | Function | Protocol | | Step | Function | Protocol |
|---|---|---|---|---|---|---|
| Request (Call and Run moves) | `request` | 4.1, 3.10 | | Begin, Unsettled (G-QUERY) | `begin` | 4.6 |
| StoreReceive (G-EPOCH, G-POS) | `store_receive` | 4.1, 4.9 | | SendCall (G-BEGIN, G-KEY) | `send_call` | 4.6 |
| Recheck (G-RECHECK) | `recheck` | 4.9 | | Perform | `perform` | 4.6 |
| Sync (G-ACK, G-SETTLE) | `sync` | 4.1 | | EndCall | `end_call` | 4.6 |
| Acquire (G-BUMP) | `acquire` | 4.1 | | Query | `query` | 4.6 |
| Fence | `fence` | 4.9 | | AnswerStatus | `answer_status` | 4.6 |
| Reload (Unload, Load) | `reload` | 4.2 | | GotStatus | `got_status` | 4.6 |
| Recover (G-LOAD, its Snap, recoverTail) | `recover`, `recover_tail` | 4.1, 4.9 | | QueryTimeout | `query_timeout` | 4.6 |
| fold, End's fold | `FoldedLog::apply`, `phase_after_end` | 3.2 | | LateAnswer (second value) | `late_answer` | 3.10 |
| valid (G-DEDUP, G-ONE) | `record_is_valid` | 3.2 | | Renew, Lapse (the lease) | `renew`, `lapse` | 4.5 |
| Serving, stage (G-LEASE) | `is_serving`, `stage` | 4 | | Crash (with Restart), Drop | `crash`, `drop_message` | 4.8 |
| A run's next egress call | `start_egress_call` | S-MODULE-11 | | A run's final outcome | `finish_run` | S-MODULE-11 |

Properties, in `src/properties.rs`: each is checked at the step that can break it (`check_at_this_step`), or read off the state. Under the fence at the reply each names `restore(b)` where section 5 names `store.log[b]`.

| Property | Section | | Property | Section |
|---|---|---|---|---|
| SC-1a, SC-1b OneHolderPerEpoch | 5.1 | | E-1 CallAfterConfirm | 5.2 |
| SC-2 CommitOnlyUnderCurrentEpoch; under the fence at the reply, its replacement: no restore that follows a later owner's `Snap` holds a record the replaced owner wrote after it | 5.1, 2.2 | | E-2 StoredKey | 5.2 |
| SC-3 OneCommitPerMove | 5.1 | | E-3 OneInFlightPerRecord, a whole run counting as one | 5.2, S-WORK-07 |
| SC-5b NoLostConfirmedMove | 5.1 | | E-4 AtMostOnceDestination | 5.2 |
| S-1a CheckedAtItsPosition, its own copy of valid | 5.2 | | E-5 CallOutcomeTrue, and one final outcome per run | 5.2 |
| S-2a, S-2c FirstReceipt | 5.2 | | E-6 QueryBeforeResend, with its `Unsettled` half | 5.2 |
| S-4 RecoveredBeforeServe | 5.2 | | L-5 CallEnds, every run ending too: quiescence; fairness | 5.3 |
| LS-1 DecidedUnderLease | 5.2 | | H-1a, H-1b (FromHandlerCode's promise) | 2.2 |

The five rules of decision 29, as properties, on plain calls and runs alike unless named:

| Property | The rule | What it checks |
|---|---|---|
| D29-1 NoEffectBeforeTheCommit | No effect before the commit. | At a send, the sender's view, which only rechecked replies extend, holds the call's move and the attempt's start. |
| D29-2a JournaledWithItsKey | Every call journaled with a key, | At a send, its start is in the log and its key names its move's client key and log position (R-13). |
| D29-2b ReplayedFromTheRecord | replayed from the record, | At a send, the sender held the attempt in `began` and had not sent it: one send per journaled start, none on a replay. This is 5.4's fact 11. |
| D29-2c UnknownPutToTheQuery | an unknown outcome recorded and put to the status query. | No unknown End ends a call at a destination with a status query that is not at most once (X-2 before R-23). E-6 holds its other half. |
| D29-3 OneEgressPath | One egress adapter: policy, kernel-attached secrets, declared destinations. | A request new on the wire was sent by the egress adapter's step, to the destination its move declared, within the contract's most calls. Policy and secrets are the race model's. |
| D29-4 SpecPicksTheMove, runs only | Code never chooses the move. | A run's final record holds the move the spec's table gives for its result, by a second copy of that table. |
| D29-5 DeterministicGivenItsJournal, runs only | Code that calls out is deterministic given its journal. | Each egress call and final outcome is what the function does when run again on the journal it extends, and each earlier request matches the journal. |

Two more check SPEC sentences the protocol's steps do not all keep:

| Property | SPEC | What it checks |
|---|---|---|
| X-1 NoAttemptBegunAfterDone | S-DOOR-12, as SPEC 0.3 words it | A send after `Settle(q)` is of an attempt journaled before it. R-22 keeps such a send, and the witness Z-LATE-SEND shows it. Before SPEC 0.3 X-1 checked "never sent again", which is finding F1. |
| X-3 EffectsStartInLogOrder | S-WORK-07 | An effect starts only when every effect earlier in the log has ended. 4.6 has G-ONE only, so X-3 fails: finding F3. |

S-1(a), LS-1, H-1a, D29-3, D29-4 and D29-5 cannot fail unless a step is changed; they are kept to catch such a change, and the race models show what each of those rules stops. Liveness is checked as quiescence (no state with no step enabled has a call or run that has not ended; 5.3) and by `fairness.rs` under A-1 to A-3, as its header states.

## Named choices

Each choice of protocol 2.2 that acts in 4.6's steps, or names L-5, is a Rust enum with the protocol's first value first, switchable on its own.

| Constant (DIFF) | First value | Other value | What switching changes |
|---|---|---|---|
| FENCE (DIFF-03) | AtAppend | RecheckOwnerBeforeReply, the main case | the store takes any epoch's write; the new owner's `Snap`; Recheck before an answer or a go-ahead; SC-2's replacement; no seal and no LOG_DESIGN |
| OUTSIDE_CALL (DIFF-19) | KernelAfterConfirm | FromHandlerCode | the node sends the call during Request's check, under a key derived from the client key, and journals no attempt; H-1a and H-1b replace E-1, E-3 to E-6, L-5 and decision 29's rules |
| CALL_UNKNOWN (DIFF-20) | StaysUnknown | FailureAtTimeout | no destination is at most once; no status query; retries to CALL_TRIES, then failed; LateAnswer |
| TAKEOVER (DIFF-28) | WhenOwnerLost | WhenNextNeeded | Acquire is fair only while a request is retried |
| LOG_DESIGN | PerNodeLogSealed | ZoneFollowers, Raft | recoverTail; Fence only under PerNodeLogSealed; none of it under the fence at the reply |

The other rows of 2.2 act in steps that here are the cut-down rest. CLIENT_RETRY's second value (a repeat of a Call move may commit a second call) could change what the egress adapter does, and no model switches it yet.

## Race models

`races/` has one tiny model per finding in RESULTS.md and per rule of decision 29, each with a field `rule` that removes it. With the rule in place every property must hold and every witness be reached. With it removed some property must fail, and the run prints the shortest run. Each runs in seconds. RESULTS.md has the table.

## Comparison with the big model, and what is open

No other model reports E-1 to E-6 or L-5. RESULTS.md, "What is not covered", lists what is open.
