# claims-model: unique keys and grant uses

**What it is.** A small Stateright model of one mechanism of the Temper v2 kernel protocol (`../../kernel-protocol.md`, 4.4): claims. A move that gives a record the value of a unique key first claims the value from the registry actor `reg`; a move that spends a use of a one-time grant first claims the use from the control actor `c`. The claim steps are modelled exactly as 4.4 states them. The rest of the kernel is reduced to what those steps read and what can change it. Results and traces are in `RESULTS.md`; every run is a line of `runs.log`.

**The main case is a fence at the reply.** The kernel runs as actors on a host with one handler at a time, atomic writes and sends, and replies that leave only once durable and still owned. In the protocol's terms that is FENCE's second value, `RecheckOwnerBeforeReply`, with NEW_OWNER_SNAPSHOT's second value, `BeforeFirstReply` (2.2, 4.9): the store takes any epoch's write into that epoch's area, an actor's history is `restore(a)`, and a holder answers, replies or sends only once a read of the epoch record finds its own epoch. Every size has a form with this fence, `reply-<size>`, and every property runs under it. The three log designs refine a store that fences, so LOG_DESIGN does not apply there; they run at the fast sizes as a comparison.

**What it is not.** Not a proof: every result is "checked to" a named size. It does not check how claims combine with other mechanisms: the safety core (SC-1 to SC-6, S-1(a), S-2(a), S-3, S-6) is proven for any size in Verus (`verus-proof/kernel/kernel_core_proof.rs`), and the combination is the simulator's. It says nothing about whether the program does what the model does.

## Running

Every check goes through `../run.sh`, which builds, caps memory (7G), threads (4) and time (20 minutes), and waits for one of 3 shared slots:

```
../run.sh claims check [--size=<name>] [--set NAME=Value ...] [--mode=bfs|dfs|sim|replay] [--sym] [--depth=N]
                       [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
                       [--replay=FILE] [--until-failure]
../run.sh claims/races check [--race=NAME]    # one tiny model per finding, with its rule and without
./gen_runs.py > runs.txt                      # the list of runs behind RESULTS.md
./batch.sh runs.txt [name pattern]            # those runs, three at a time; a printout per run under $SM_STATE/out/claims
./table.py [name pattern]                     # a table row per printout
```

With no `--size` a run checks the default, `reply-gonly`. For example, the attempt number's shortest run under the main case: `../run.sh claims check --size=reply-slice --set STEALS=0 --set DROPS=0 --set ATTEMPT_TAKEN=off --mode=bfs --threads=1 --until-failure`. `--until-failure` ends a search at its first failure, so a run that is meant to fail costs little; with BFS on one thread the failure it prints is a shortest one. A search a limit stopped is no result, never a pass, and its printout says so. `--set` takes the bounds `NODES CRASHES STEALS DROPS LAPSES ADOPTS RELOADS SKEWS MAX_LOG WINDOW SKEW MAX_TIME USES VALUES OPEN START_HELD SENDS ROUNDS`, the named choices below, and the switches below. Each printout ends with `label:`, the result's label as section 6 asks; its first line names the binary's hash, which each `runs.log` line repeats. `--mode=replay --replay=FILE` is not a search: it takes the steps FILE lists (one per line, as a trace prints them) from each start state in turn, and says how far the model can take them and what each property says along the run. A trace prints the names in `src/state.rs`.

Files: `src/state.rs` (the state and the constants), `src/model.rs` (3.2's fold, allowed and valid, and the steps, one function each), `src/bookkeeping.rs` (check bounds, ghost bits and step witnesses, which a step calls in one line), `src/search.rs` (start states, the steps to try, the removal of dead messages, symmetry, the end of a run, the wiring into Stateright), `src/props.rs` (properties, witnesses, liveness goals), `src/fair.rs` (liveness under A-1 to A-3, by a fair-cycle search over the whole state graph), `src/main.rs` (sizes, command line, replay, output), `races/` (one tiny model per finding, each with a switch that removes its rule). The older evidence RESULTS.md names (`night/`, `src-fa18a111/`, `replay/`, `out/`) is outside this folder, as `../../README.md` says.

## Sizes

Every size starts with each of its actors held at epoch 1 by some node (under FENCE's second value with its Snap stored), WINDOW none and SKEW 0, and the bounds 1 crash, 1 steal (a takeover while the owner is up), 1 drop (a lost message or reply), 1 reload, 0 lapses, 0 Adopt clears, MAX_LOG 6 in safety checks, and in liveness checks one round of retries per request (ROUNDS 1: once answered, a client sends no more), unless it says otherwise. ROUNDS 2 lets a client answered with no receipt send its request again once, as a new round; L-2 and L-8 judge each round on its own.

| Size | Nodes | Actors | Workload | What it is for |
|---|---|---|---|---|
| `slice` | 2 | g, b, reg | k1 Create(P, u) on g, k1 Create(B, u) on b | the protocol's CLAIM slice (4.10): two actors race for u |
| `gonly` | 2 | g, reg | k1 Create(P, u) on g | one claimer with every fault; `STEALS=2` reaches epoch 4 |
| `gclose` | 2 | g, reg | k1 Create(P, u), k2 Close(P) on g | the GiveUp message |
| `vagain` | 2 | b, reg | k1 and k2 Create(B, u) on b | Conflict(exists); an actor's second claim |
| `v3` | 3 | g, b, reg | the slice's and k2 Close(P) | 2 steals, 1 Adopt clear: epoch 4, a takeover of reg while a claim is pending |
| `uslice` | 2 | g, b, c | k1 Spend(P, use 1), k1 Spend(B, use 1) | GRANT_USES 1; P and B open at the start |
| `u3` | 3 | g, b, c | the uslice's and k2 Spend(B, use 2) | GRANT_USES 2, 2 steals, 1 Adopt clear |
| `usame` | 2 | b, c | k1 and k2 Spend(B, use 1) | one actor spends one use twice |
| `w` | 2 | b, c | k1 Create(B), then k1 Spend(B, use 1) | S2's WINDOW 6 and SKEW 1, 1 Skew step; MAX_TIME 12 (runs named `w6` set 6): the GotClaim fallback |
| `f10` | 2 | g, b, c | k1 Spend(P, use 1), k1 Spend(B, use 1), k1 Spend(B, use 2) | GRANT_USES 2, P and B open; 1 crash, 0 steals, 0 drops: one key sent with two operations, Verus finding F10's case |
| `f10v` | 2 | g, b, reg | k1 Create(P, u), k1 Create(B, u), k1 Create(B, u2) | VALUES 2; 1 crash, 0 steals, 0 drops: one key retried with two different values, F10's case for a unique key |
| `reply-<size>` | | | the size's own | the size with FENCE's second value: the main case. The default is `reply-gonly` |

## Steps, checks and properties

Steps, one function each in `src/model.rs`, named for the protocol's step (`request`, `store_receive`, `sync`, `acquire`, `acquire_all`, `recover`, `claim_resend`, `grant_claim`, `got_claim`, `ask_check`, `answer_check`, `settle_claim`, `deliver`, `receive`, `receive_reply`, `crash`, `restart`, `drop_message`), the reduced rest (`lapse`, `renew`, `adopt`, `reload`, `tick`, `skew`), the client's second round (`retry`, ROUNDS 2 only), and under FENCE's second value `store_receive_at_any_epoch`, `recheck` and `sync_with_no_confirm` (4.9); `fold`, `allowed` and `valid` (3.2), `stage`. Each named check of 4.10 is one line of `src/model.rs` marked `// G-...`, G-RECHECK included: `may_send` is the read of the epoch record before any answer, reply or send, and `recheck` the same read before `confirmed`. R-21's test in GotClaim is the line marked `// when t2 = t`, and F10's claim id the line marked `// F10`.

Properties, one function each in `src/props.rs`, named for what it says, and given the protocol's id in the tables there. The ones of section 5 the claim steps can break: SC-1(a), SC-3, SC-5(b), S-1(a), S-1(c) (with their own reading of 3.2's valid and allowed), S-2(a) to (f), S-4, LS-1, M-1, M-3, M-4, U-1 to U-4; liveness (5.3) L-1, L-2, L-4, L-6, L-8, L-9, and quiescence. Under FENCE's second value every one of them reads `restore(a)`, which `store.log` holds there, and two more run: SC-5r, 2.2's replacement of SC-5 (every answered record is in every later restore), and NOS-1 (every epoch's first record is its Snap). SC-2's replacement (no restore after a later Snap holds what the replaced owner wrote after it) holds by the definition of `restore`, since a Snap carries a list cut at a fixed length, so it is not a property here; W-DROPPED shows the cut happen. One more is proposed and labelled so, since it is not in section 5: S-2(g), every `held by a2` answer for another actor was true during its attempt: the holder actor's log held a claim or binding for a2 on that slot at some moment since the attempt's own request. Witnesses (section 6) are in the same file; a result whose witness is not reached is "vacuous". A printout or RESULTS row from before 8 November names S-2(d) as restated `D-S2d'`, S-2(f) `D-HELD-SELF` and L-9 `X-GU`, and its `S-2d` is the old clause, which finding 2 removed.

## Named choices (2.2) and switches

Each is an enum in `src/state.rs` (lines 23 to 35), v2's value first and the default, switched with `--set NAME=Value`.

| Choice | v2's value | Other value | DIFF | What switching changes here | Result |
|---|---|---|---|---|---|
| UNIQUE_KEY | `KernelRegistryActor` | `NotEnforced` | DIFF-17 | no claim for a value; Close carries no GiveUp; U-1, U-3, U-4, S-2(d), L-8 not claimed for values | as the row says (RESULTS.md) |
| CLIENT_RETRY | `KeyedRepeatGetsFirstReceipt` | `UnkeyedErrorMayHaveApplied` | DIFF-08 | sends carry send ids, no dedup; S-2 and SC-3 for client keys dropped, "each send applied at most once" checked | as the row says |
| MSG_SEND | `KernelRedeliversFromCommit` | `AtMostOnce` | DIFF-12 | the GiveUp is sent once, at confirm, and never again | L-4 and L-9 fail: the row has no resend for a kernel-made message (finding 8) |
| TAKEOVER | `WhenOwnerLost` | `WhenNextNeeded` | DIFF-28 | Acquire is fair only while work for the actor waits; L-1 is replaced | L-4 fails, as the row expects; L-6 fails too (finding 4) |
| LOG_DESIGN | none yet | `PerNodeLogSealed`, `ZoneFollowers`, `Raft` | (4.9) | the seal, AcquireAll and recoverTail change who can stage a claim record after a takeover | run at the fast sizes as a comparison; does not apply under FENCE's second value |
| FENCE | `AtAppend` | `RecheckOwnerBeforeReply`, which brings NEW_OWNER_SNAPSHOT's `BeforeFirstReply` (2.2) | DIFF-03, DIFF-05 | the store has one area per epoch and no G-EPOCH; `restore(a)` is the history; Recover stages a Snap first; `recheck` confirms; `may_send` checks every answer, reply and send | **the main case**: RESULTS.md |

The other choices of 2.2 act in no step here (CONFIRM, BATCH, COMPACTION and WAKE_INDEX in 4.1, 4.2 and 4.7; TIMER_FIRE, FIRE_FAILS and TIMER_ORDER in timers; OUTSIDE_CALL and CALL_UNKNOWN in calls; CHANGE_TAKES_EFFECT in the barrier), or cannot change a message that is never refused and of which each sender has one (MSG_ORDER, DEDUP_MEMORY, REJECTION, MSG_REFUSAL).

Switches that are not 2.2 choices (`src/state.rs`). The default of each is the protocol as now written, and a label names only a switch away from it: `ADOPT=F4Default|AsWritten` (4.5's Adopt since 1 November, or the text before, Verus finding F4); `GOTCLAIM_SEEN=Unexpired|ExpiredOrNot` (two readings of GotClaim's key test, finding 6; the protocol says "unexpired"); `FIX=FreshRepeat|Fresh|Off` (finding 1: the protocol's GotClaim since 1 November, G-FRESH alone, or neither); `GRANT=AsWritten|WaitWhileClaimed` (a candidate fix of finding 3, not taken); `ATTEMPT_TAKEN=on|off` (R-21: a claim request carries its attempt's number and GotClaim takes a `taken` answer only for its own attempt); `CLAIM_ID=Slot|NoSlot` (Verus finding F10: the claim id names its holder actor and slot; only sizes `f10` and `f10v` tell them apart); `RECHECK=on|off` (G-RECHECK; off is not the protocol, and acts only under FENCE's second value: it shows what the fence at the reply is for).

## The reduction and its assumptions

The reduced rest allows every behaviour the full protocol allows where it meets the claim steps, and may allow more. It rules a behaviour out only on the citation given.

1. **The app.** Only g's P, b's B, reg's value u and c's uses. Spawn, Arm, Cancel, Send, Call, Change and fires are left out: no claim step reads what they write (3.2 fold), and each needs Serving, which `pend` blocks during a claim attempt (4.1, 4.2, 4.3); during an attempt only AnswerCheck's Abandon can be added to the claimer's log (4.4), which is modelled.
2. **No Change, and Adopt.** No claim outcome reads the version (3.2 allowed); G-CP, G-ADOPT and G-CATCHUP only block steps; a claim at c waits for no barrier (S-POLICY-04, 4.5). Under the cut of 4.10, Adopt's drop never arises; the step `Adopt(n, a, sent)` stands for the uncut protocol's Adopt, at any time, up to ADOPTS times. With `sent = false` it removes the in-flight part from the wire (an unsent part, dropped). With `sent = true` it clears the slot and leaves the part on the wire, where it may still land: that is F4, which in the full protocol needs an older unsent part for the actor left in the node's outbox, a committed Change, and Flush as written. Under ADOPT=F4Default only `sent = false` is allowed.
3. **Leases** are a flag: Lapse(n) clears it and Renew(n) sets it, at any time. G-LEASE only blocks steps (4: stage and Serving; 4.4: GotClaim and AnswerCheck), so runs with no lapse lose no store, wire or answer state. LS-1's witness needs a lapse while Holder, so LS-1 is vacuous where LAPSES is 0.
4. **Time** exists only where WINDOW is finite (size `w`): with WINDOW none no claim step reads a clock.
5. **Views** are a length into the store log; a view folds to `fold(store.log[a][0..len))`. This rests on S-3 and SC-6, both proven in Verus for FENCE's first value (the second value's views are reduction 16). No disk: Crash makes every role Follower (4.8) and every step loads from the store before it reads a view (G-LOAD).
6. **Unload and Load** are one step, `Reload(n, a)`: Unload's guard (Serving, but without G-LEASE, since the lease may run out between Unload and Load; no pending message; no claimed slot), then Load, which has no epoch check (4.2). While unloaded a node takes no step for the actor that this does not cover, and Load is fair while work for the actor waits (A-2). Bounded by RELOADS (1), which 5.3 allows for Unload in quiescence checks.
7. **One part per append**, sent by stage: the cut of 4.10 for MAX_BATCH 1. An append lands whole or not at all, and a refused part is resent alone (4.1 StoreReceive; Sync, G-SETTLE). S-6 is proven in Verus.
8. **No Compact, Ship or Snapshot**: no step reads `store.base` (3.3, G-SNAPCOVER) or the copy, and by item 5 a snapshot changes no folded state.
9. **No PerNodeLogSealed streams**: the seal raises the epoch of every actor the old owner held (4.9), so G-EPOCH refuses every append from a sealed stream. LD-1 is not checked.
10. **GiveUp** is always decided Apply (3.2: `allowed(GiveUp)` is true; one app, so no G-SCHEMA); MSG_BOUND is none (S1's value); one GiveUp per sender.
11. **Ghost state no property reads** is dropped: `by`, `grantee`, `grantedAt` (SC-1(b) and SC-2 are proven in Verus) and `putSeq`, replaced by a bit set at StoreReceive for U-3.
12. **The start**: every assignment of actors to nodes at epoch 1 (Raft: one leader). The first Acquire of an unowned actor is never a steal and Recover of an empty log makes its node Holder (4.1), so this is the protocol's own start up to stuttering. The use sizes start with P and B open.
13. **Dead messages and parts are removed** (`remove_what_no_step_can_use`, search.rs) only where no step can use them again: a part whose position is filled; under PerNodeLogSealed a part of a passed epoch; a ClaimAns whose attempt no node of its epoch can still be at; a ClaimReq for such an attempt once decided; a Check or CheckAns once its own slot no longer holds the claim; a GiveUp's Msg and MsgReply once its outcome is journaled. Under WhenNextNeeded, Msg, ClaimReq and Check are kept, since they make Acquire fair.
14. **Check bounds**, named in every label: crashes, steals, drops, lapses, Adopt clears, reloads, Skew steps, in safety checks MAX_LOG (repeats are unbounded, finding 3), and in liveness checks the rounds of retries per request (ROUNDS; safety checks have no such bound, since Request is enabled at any time there). A state where no step but a client's second round is enabled ends a run, so ROUNDS 2 still judges every first round where it ends (`run_ends_at`, search.rs; in the fair-cycle search Retry is covered by no fairness).
15. **R-21's attempt number** t, from `asked[n][a]` (3.4), is one bit on each `ClaimReq` and `taken` answer: whether t is the latest attempt's with that claim id. GotClaim tests only t2 = t against `pend`, whose attempt is always the latest with its claim id, and the attempts with one claim id are made one after another by the one node that holds its epoch (SC-1(a), proven in Verus; a crash, which clears `asked[n]`, ends that node's epoch). Request turns every earlier attempt's bit off, and a `taken` answer whose bit is off is removed as dead (no step reads it). Under ATTEMPT_TAKEN=off no step reads the bit, but the proposed S-2(g) does: there Request leaves a `taken` answer's bit on while the slot still names its actor, since the answer is then true of the new attempt too, and such an answer stays on the wire, so the state counts differ from the 1 November rows.
16. **FENCE's second value.** Views are a list and a length: `view_area` names the area whose list it is, a Snap carries the area and length of the list it restored, and `store.log` holds `restore(a)`, computed from the areas, so that every property reads it. Five more cuts, each with its reason. *One write at a time:* a node's slot stays taken until its Recheck, so it stages nothing on top of a stored record it has not rechecked, and a replaced holder leaves at most one late record per epoch. The protocol's `inflight` already holds one part (R-5, section 7), and a chain of late records is what a holder could have committed one by one, so it adds no log shape; what it would add is a view holding records no recheck has released, and the rules for that are race models (`repeat_after_a_load_passes_the_gate`, `bound_answer_rechecks_the_claimers_owner`, `give_up_rechecks_the_senders_owner`), while a load can still hold such a record in this model (W-LOAD-UNCHECKED). *No lost store reply:* a Recheck reads the store, so a lost reply and a delivered one lead to the same state. *The read of the epoch record and the send are one step:* the wire keeps what left, so a copy that passed the check can arrive after a takeover. *No recoverTail:* 4.9 lets it stage nothing, and on this store a late part lands in its own area, where a restore finds it or skips it. *A rechecked Snap makes its node Holder at once:* with Recover's next run a separate step, a takeover in between would only make the node a Follower sooner. As for reduction 13: a part of an area a later Snap has passed is dead, since no restore reads past that Snap's list; a record of such an area that no Snap's list, no node's view and no part on the wire reaches is removed, since nothing can read it (`remove_area_records_nothing_reads`, search.rs); and a restore can still lose its tail while a later epoch has stored no Snap, so a Claim, Bind, Release or Outcome counts for reduction 13's removals only once the log's restored area is its current epoch's.

## Results

Labels follow section 6: "checked to claims <size> (<search>), <design>; second values: <list>", with the bounds and cuts in the size's text; liveness names A-1 to A-3 or says quiescence; a property whose witness was not reached is "vacuous at <size>". `RESULTS.md` has every run, and the short of it is: under the main case every property holds at every size that finished, the largest 57,895,232 states (`reply-f10v`) and the default 1,022,423 states (`reply-gonly`, 36.0 s). The other designs agree at the fast sizes. Findings 9 to 12 are about the protocol's words, and finding 13 about the model's own check of L-8 across a restore that shrinks; no step of the main case changed for them.

### Earlier results, on the fence at the store

Those of 31 October and 1 November, with the names they then had, in sections 1 to 12 of the `runs.txt` of that time (section 12's are below, "Checks of the 1 November protocol changes"):

- **Exhaustive, every fault (1 crash, 1 steal, 1 drop, 1 reload):** `gonly` under all three designs (up to 34M states), also with 2 steals, which reaches epoch 4 (ZoneFollowers 37M, Raft 76M); `gclose` (ZoneFollowers, Raft, up to 79M); `vagain` (ZoneFollowers, 24M; under Raft the search stopped at its 600 s limit at 98M states, so it is not exhaustive); `usame` (ZoneFollowers). Liveness at `gonly` as quiescence and under fairness, all three designs; at `gclose` (ZoneFollowers).
- **Exhaustive at the CLAIM slice:** every one-fault class under ZoneFollowers and Raft, and a crash or a drop under PerNodeLogSealed (a steal alone stops at 70M states); crash with drop under all three; steal with drop and crash with steal (75M states) under ZoneFollowers; liveness with a crash under all three. The full slice is covered by simulation (84,000 to 92,000 walks of depth 400 per design).
- **Grant uses:** `uslice` with one fault class (crash under all three designs, steal under ZoneFollowers and Raft); `u3` by simulation.
- **Three nodes:** `v3` and `u3` by simulation only, reaching epoch 4, a takeover of reg while a claim is pending, a replaced holder's reload, and an Adopt that clears a sent part's slot.
- **What failed:** the old S-2(d) (finding 2) in almost every run with a `taken` answer; L-8 (finding 1) wherever a steal is allowed; the diagnostic D-HELD-SELF with it; L-4 and X-GU under MSG_SEND's second value; L-4, L-6, L-8 and X-GU under TAKEOVER's second value; and, as UNIQUE_KEY's row allows, U-1's first half (a diagnostic) under its second value. Nothing else failed.
- **Vacuous:** LS-1 except in the two lapse runs; S-2(e) except at `vagain`, `w` and under CLIENT_RETRY's second value; S-1(c) except where a Close or Spend can be refused; M-3's refused half always (GiveUp is never refused); U-1, U-3 and U-4 at the one-claimer sizes.

## Planted bugs

Run by agents that write no model, on the night's model. Caught: P8 (by U-4 and U-1), C1 (U-1, U-3), C2 (U-2, U-3), A1 (SC-5(b), U-4, U-1), and R1 where epoch 4 is reached (U-4, U-1 at `gonly` with 2 steals, or through the seal). Not caught: R1 below epoch 4 (its witness not reached, as expected), and L1, which LS-1 did not catch with W-LS1 reached. The L1 miss suggests that LS-1's coverage is thin: it reads only the `under_lease` bit of committed records, so a lease check skipped where a node answers or sends without staging is invisible here. The R1 miss says the slice's exhaustive runs never reach epoch 4; `gonly2-zf` and `gonly2-raft` do, exhaustively.

## The audit, and what was fixed

Fixed in the model: Unload and Load are now modelled (Reload); Adopt has the choice of a dropped or a sent part, and F4's default as a switch; GotClaim's key test has both readings; MSG_SEND is an enum; the candidate fixes of findings 1 and 3 are switches; S-1 has its own reading of valid and allowed; SC-5(b) reads replies when sent; L-8's excuse names the conflicting actor's claim; W-LS1 needs a lapse while Holder; M-3, the start's citation and the replaced L-1 are labelled as asked; Snapshot, `j0` and the diagnostic mode are removed; every run was repeated with one binary, whose hash every log line names. Recorded as protocol findings: the fallback is reachable (finding 5), the second route of finding 1, the key-test wording (finding 6), Load's missing epoch check (finding 7), the MSG_SEND row and the missing X-GU property (finding 8). RESULTS.md has the full list.

## Protocol findings and their verdicts

1. GotClaim's `taken` answer has no G-FRESH; L-8 fails. Refuter: confirmed. Fix: G-FRESH, then answer a repeat as Request would (G-FRESH alone needs F4's default too).
2. S-2(d)'s second clause fails for true answers. Confirmed. Restate it, together with finding 1's new property.
3. Claim logs can grow without end. Confirmed. The refuter's fix (`GRANT=WaitWhileClaimed`) keeps the slice's logs under 12 records where the protocol reaches 12.
4. TAKEOVER's row should name L-6. Confirmed.
5. The fallback is reachable with WINDOW none through Adopt as written and gives a true repeat receipt; the night's opposite claim was refuted.
6. GotClaim's key test must say "unexpired" (new, not yet tried by a refuter; the literal reading loops).
7. Load has no epoch check (new, an observation, not yet tried by a refuter).
8. No property says a given-up value is freed; MSG_SEND's row has no resend for kernel messages (new, not yet tried by a refuter).
9. G-RECHECK's row names too few steps, and 4.1's Sync confirms past it (8 November).
10. S-3 fails over `restore(a)`: a replaced holder's load can hold a record no recheck released, which a later Snap drops (8 November).
11. stage's position and 4.9's StoreReceive disagree once a restored list is not empty (8 November).
12. No safety property read a `held by` answer's truth; S-2(g) is proposed (8 November).

`RESULTS.md` has each with its run and the text it proposes. The protocol's text is unchanged.

## Checks of the 1 November protocol changes

RESULTS.md has the full section; `runs.txt` section 12 lists every run, all on binary `0b0648cf`. What was checked is R-21 of the review of 1 November (a claim request carries its attempt's number and GotClaim takes a `taken` answer only for its own attempt), with Claims 1's fix (FIX=FreshRepeat) as the protocol now has it, and Verus finding F10 (the claim id names its slot).

- **The review's run is reachable in the model.** As a replay (`replay/`), the model takes all 13 of its steps with ATTEMPT_TAKEN=off, and the run ends with L-8 false; with ATTEMPT_TAKEN=on its step 13 is not enabled. No earlier run could find it, for two model reasons and no protocol guard: once answered, the model's client never sent again (one round of retries per request, a bound no label named), and L-8's excuse lasted for good. Both are fixed: ROUNDS 2 lets a client send again after an answer with no receipt, and L-8 judges each round on its own.
- **At the review's size** (CLAIM slice, 1 crash, ROUNDS 2), with the switch off L-8 fails as quiescence under all three designs (exhaustive; the shortest run is 30 steps, under Raft) and under A-1 to A-3 under Raft and ZoneFollowers (exhaustive); it fails with FIX=Off too. With the switch on every goal holds in each of these. Under PerNodeLogSealed the fair-cycle searches stopped at their limit.
- **At the earlier sizes** (`gonly` under all three designs, `gclose` under ZoneFollowers, the slice with a crash; safety, quiescence and fairness where the earlier runs had them, all exhaustive but two PerNodeLogSealed runs with the switch on that met the memory cap), the switch changes no verdict: L-8 holds, the restated S-2(d) (D-S2d') and S-2(f) (D-HELD-SELF) hold, and the old S-2(d) fails as finding 2 says. The switch on has 27 to 45 per cent more states. S-2(f) holds under Claims 1's fix by construction in the model, so the runs check it no further than the argument.
- **F10**: at the new size `f10`, with the claim id as before (CLAIM_ID=NoSlot) U-2 and U-3 fail, a use spent twice, as in the Verus run; with the slot in the id both hold (exhaustive, PerNodeLogSealed and ZoneFollowers).
- **Earlier results reproduce** with ATTEMPT_TAKEN=off: the seven earlier runs rerun on the new binary give the same state counts, verdicts and failing-run lengths; the rest were not rerun.
- **Open**: RESULTS.md lists it; in short, the review's size under fairness with PerNodeLogSealed, a second round at other sizes, Adopt clears with R-21 beyond one simulation, F10 for liveness, and that no safety property reads a `held by` answer's truth.

## Comparison with the big model

None for claims: the big model stopped after messages and the barrier, and never reached 4.4. The Verus kernel proof abstracts the claim steps into one step (its K4); nothing here contradicts that abstraction, and finding 5 is a reachable case of the one receipt its header leaves uncovered (true here, and closed by F4's default, which the Verus model uses).

## Open

- RESULTS.md's "What remains unchecked" lists what the main case leaves open. Under the fence at the store: the full slice with all three faults; the slice with a steal, `gclose`, `gonly` with 2 steals, and `uslice` with a steal, under PerNodeLogSealed; `vagain` under Raft; `gclose` as quiescence under Raft; `w` at MAX_TIME 12. The 3-node sizes are simulation only.
- Not modelled: other messages, timers, calls, Changes and the barrier, batches of two, streams and LD-1, compaction, erasure, the second app, and a finite MSG_BOUND (so finding 8's v2 case is argued only). A cached snapshot's and a deleted area's rules, and pipelined writes, are the log model's and its race models'.
- `state.rs`, `model.rs`, `bookkeeping.rs`, `search.rs` and `props.rs` are about 2,480 lines, above the aim of well under 1,000.
- Nothing here says the program does what the model does.
