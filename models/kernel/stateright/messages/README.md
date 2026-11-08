# messages-model: messages between actors, as a small model

**What it is.** A Stateright model, in Rust, of one mechanism of the v2 kernel protocol
(`kernel-model/kernel-protocol.md`, 30 October 2026, under SPEC 0.2): how a message one actor
commits reaches another actor, is decided there once, and has its outcome journaled back (4.3).
Deliver, Receive, ReceiveReply and EndUnknown are written as 4.3 states them, each named check on
one marked line; the rest of the kernel (holders, takeovers, three log designs, snapshots, faults,
the control actor's version, the other app's deploys) is cut to what those steps read and what can
change it. **What it is not.** A proof: each result is "checked to" a named size, or found by random
walks; the safety core is proven for any size in Verus (`verus-proof/`). Results and arguments:
`RESULTS.md`; runs: `runs.log`; outputs: `out/<run>.txt`; `Cargo.lock` is generated, not shared.
**This copy**: power was lost on 31 October during the checks and /tmp wiped; the files were
rebuilt from the session record (the source matches it edit for edit) and every check ran again on
1 November from 15:49 UTC, compared with the earlier run (RESULTS.md, "Reruns").

## Running

Every check goes through the shared runner: offline build (stateright 0.31.0 the only dependency),
memory capped at 7G with no swap, 4 threads, 20 minutes, one of 3 slots shared by the small models:
```
../run.sh messages check --size=slice --mode=dfs --sym                 # safety, exhaustive
../run.sh messages check --size=s1 --mode=dfs --sym --check=quiescence # L-4 as quiescence
../run.sh messages check --size=slice --check=fair                     # L-4 under A-1 to A-3
./queue.sh checks.txt 3; python3 assemble.py    # every reported run, then RESULTS.md
```
`--mode=sim --runs=300000 --depth=400 --seed=11` walks at random; `--mode=shortest --show=<id>`
prints a shortest run to a failure or witness. `--set NAME=Value` sets a constant (NODES, WORK,
SKEW, WINDOW, MSG_BOUND, MAX_TIME, MAX_CRASHES, MAX_STEALS, MAX_DROPS, MAX_SKEWS, MAX_DEPLOYS,
SNAPSHOTS, START), a 2.2 choice by name, LOG_DESIGN, F5, APP_SEND, RETRY, TICK_TO or WITNESS.

## Sizes (2 nodes, MAX_TIME 2, one crash, one steal, one drop unless named)

| Size | What it is |
|---|---|
| slice, snap | 4.10's MSG slice: b, g, c; k1, k2 Send(C, Arm(C, 1)) on b; one Change; SKEW 0, WINDOW and MSG_BOUND none; free start. snap adds Snapshot and Compact of g (for F5) |
| s1 | slice + k3 Spawn(1) on g, so messages are applied as well as refused; START=held (4.10's cut) |
| self, o0 | held; self: Create(B), an intent from b to b, a Send(C, ..); o0: the other app's o and a DeployOther (run with WORK=SendO) |
| n3, e4, c3 | s1 with 3 nodes; s1 with 2 steals, so epochs reach 4; slice, held, with three messages to g |
| w0, w1, o1 | slice, s1, o0 with S2's window constants: SKEW 1, WINDOW 6, MSG_BOUND 3, one skew step |
| full | 3 nodes, free start, k1, k2 to g, k3 to o, Spawn, 2 steals, 2 drops, a deploy, snapshots, window constants |

## Steps and properties (protocol section, file:line)

| Protocol | Model |
|---|---|
| 4.3 Deliver (G-CONFIRMED, G-ORDER), Receive (G-CP, G-STALE, G-MDEDUP; G-SCHEMA in `decide`), ReceiveReply, EndUnknown | `src/model.rs:830` (833, 835), 846 (848, 849, 854; 478), 879, 886 |
| 4.1 Request, StoreReceive, Sync, Acquire, AcquireAll, Recover; 4.9 recoverTail's test; 3.2 fold, valid; 4 stage; 4.1 confirmed | 707, 716, 737, 756, 771, 782; `remake` 986; 403, 484, 525, 550 |
| 4.2 Unload then Load; 4.5 Change, Adopt; 4.7 Snapshot, Compact; 4.8 faults; Tick | 805; 903 to 917; 927, 932; 938 to 966; 813 |
| 5.2 M-1 to M-6, S-2m (S-2 for repeats, SC-5(b) for replies); AMO-1, POLL-1 | `src/props.rs:32` to 146; needed witnesses 175 |
| 5.3 L-4 MessageEnds and its witness; A-1 to A-3 | `src/props.rs:359`, 364; `src/fair.rs:51` |

## The reduction, and what it rests on (RESULTS.md gives each argument)

The reduced rest may allow more than the protocol at 4.3's boundary, never less, except where a
property the Verus proof proves (`verus-proof/kernel/kernel_core_proof.rs`) or a protocol step
rules a behaviour out. R1 leases taken as valid; G-LEASE is only a guard conjunct (4.10; more).
R2 unread fields of Followers and down nodes cleared (4.1 G-LOAD; exact). R3 views as prefixes of
the store's log (S-3 in `theorem_other`, SC-6 in `theorem_core`; proven). R4 no epoch or `by` in
stored records (SC-1(b), SC-2 in `theorem_core`; proven). R5 c kept as its version, a Change
requested by MAX_TIME may commit later (4.1, 4.5; exact). R6 Send under any version (more;
APP_SEND=app restores 3.2's rule). R7 the per-node seal as epoch moves (4.9; exact for 4.3). R8
Unload and Load as one step, which can leave a replaced holder serving a fresh view (4.2; exact).
R9 snapshots on receivers only (SC-6; exact under F5's default). R10 MAX_BATCH 1 without Flush,
and START=held (cuts 4.10 names). R11 dead wire entries dropped after the wire properties saw them
(G-POS, G-EPOCH, G-STALE; exact). R12 epochs as current or stale (compared only by = and <;
exact). R13 a stale holder's unlanded part emptied (exact). R14 times no step reads set to 0, all
kept when a key can commit twice; Tick stops once no step reads a clock (2.1, 3.7; exact). R15
steps that only block their node left out (dominated). R16 the app cut to what a decision reads
(3.1, 3.8; more). R17 node symmetry with one canonical representative (exact).

## Named choices (each an enum in `src/model.rs:40` to 66, v2's value first)

| Constant (DIFF) | v2 / other | What switching changes | Result of the other value |
|---|---|---|---|
| MSG_SEND (DIFF-12) | KernelRedeliversFromCommit / AtMostOnce | sent once at confirm; resends are app armings | AMO-1, M-1, M-3 to M-5, L-4 hold; M-2 FAILS (F-M7) |
| MSG_ORDER (DIFF-13) | SenderLogOrder / Unordered | G-ORDER off | M-2 FAILS, as the row expects |
| DEDUP_MEMORY (DIFF-14) | WindowWithResendBound / KeptForever | WINDOW and MSG_BOUND none | no failure, as expected |
| REJECTION (DIFF-15) | AlwaysJournaled / DroppedIfUndeclared | `ended` for an undeclared refusal | no failure, as expected |
| MSG_REFUSAL (new row) | RefusalCommitted / AppliedIdsOnly | a rule refusal commits nothing | M-3 FAILS, as expected, and M-2 (F-M7) |
| CHANGE_TAKES_EFFECT (DIFF-25) | BarrierBeforeAnswer / WithinPollPeriod | G-CP and G-ADOPT off; polls | M-5 and the poll promise FAIL, as expected |
| TAKEOVER (DIFF-28) | WhenOwnerLost / WhenNextNeeded | Acquire fair only when needed | L-4 FAILS under fairness, as expected |
| LOG_DESIGN | PerNodeLogSealed / ZoneFollowers / Raft | fence scope; recoverTail | every v2 size ran under all three; second values under the first, since each expected failure is in a 4.3 guard, which reads no design |

## Results (labels as section 6; every row, with its states, in RESULTS.md)

With F5's recommended index entry (F-M3), **no property of v2's design fails at any size, under
any log design.** Labels read "checked to messages <size> (DFS with symmetry reduction over
nodes, exhaustive), LOG_DESIGN=<each>; second values: none", with the cuts named:
- slice (4.6 to 6.1 million states), s1 (19 to 48 million), snap (25 to 48 million), self (62 to
  133 million; M-2 vacuous, one message per receiver), n3 (73 to 169 million), e4 (97 to 222
  million): M-1 to M-5, S-2m. o0: M-1, M-6, S-2m, M-4 (exact ghost). c3 without faults: M-2, M-3,
  M-5. L-4 as quiescence at slice, s1, snap (each design), o0 (PerNodeLogSealed) and self
  (ZoneFollowers); under A-1 to A-3 at the slice (each design, fair-cycle search).
- M-1 with a finite WINDOW, "assumes every clock within SKEW": w0 without crash or steal, one
  message with the exact ghost (PerNodeLogSealed, ZoneFollowers; vacuous under Raft, one clock),
  and two messages (102 million).
- 300,000 random walks of at most 400 steps per design (seed 11), no walk failing: safety at w0, w1,
  o1 (M-6 with its witness), c3 with faults, e4 and full; L-4 as quiescence at w0, w1, o1, full.
- "Vacuous" where a needed witness cannot occur or a merge hid it (an exact-ghost search then
  reaches it). "Incomplete" at the 1,100 s limit: self as quiescence under PerNodeLogSealed and
  Raft, e4 with real epoch counts under PerNodeLogSealed, snap and w0 with the exact ghost.

## Planted bugs (run by a separate agent on the model before the audit's fixes)

| Plant | Check weakened | Caught? |
|---|---|---|
| P5 | G-MDEDUP | yes: M-3 and S-2m, 8-step trace; slice exhaustive under all designs |
| P6 | G-ORDER | yes: M-2, 10 steps; all designs |
| CF1 | G-CONFIRMED | yes: M-4 and M-2, 2 steps; all designs |
| OR1 | G-ORDER past two messages | yes at three messages to g (M-2, 12 steps); no at two-message sizes, as expected |
| ST1 | G-STALE | yes: M-1 at w0 with one message, 16 steps; under Raft only with a takeover |
| SH1 | G-SCHEMA | yes: M-6 at o0 with WORK=SendO, 6 steps; all designs |
| CP1 | G-CP | yes: M-5 at the slice under PerNodeLogSealed and ZoneFollowers; no under Raft, as expected |

The misses point to thin coverage: M-2 for bugs needing three messages to one receiver (only c3),
and M-5 under Raft, where one leader holds every actor, so no receiver is behind its sender's cp.

## The audit, and what was fixed

High: R14 zeroed record times G-DEDUP reads when a key commits again after its window, hiding
F-M4's M-3 failure; fixed. Medium, all fixed: Unload and Load added (R8); replies and copies R11
dropped in the step that added them are checked inside the step; n3, snap, self and e4 run under
every design; W-E4 at e4 no longer hidden; a property whose needed witness cannot occur is
"vacuous". Low: fixed or recorded (RESULTS.md). Found in the reruns: under WITNESS=exact one ghost a
witness reads (grantedAt) was outside state identity, so exact counts varied; fixed, runs repeated.

## Protocol findings (each trace mapped onto section 4 in RESULTS.md)

| | Finding | Verdict |
|---|---|---|
| F-M1 | Under the app's rule no message carries cp 1 at any slice, so G-CP in Receive is never tested; let change 1 remove only the self-intent | confirmed, scope narrowed |
| F-M2 | 2.1's Tick bound ends checks before EndUnknown when recoverTail (ZoneFollowers, Raft) commits a message after MAX_TIME; extend it per pending message | confirmed for recoverTail; retry route refuted |
| F-M3 | 4.3 as written cannot answer a repeat whose decision is below a snapshot, so L-4 fails; keep the decision in the index entry | confirmed |
| F-M4 | A key committed again after its window reuses its message's id: M-1 and M-3 fail, at S2's constants too; ids from the commit's position (SPEC S-COMMIT-03) | confirmed for M-1, M-3, S-WORK-05 |
| F-M5 | A message can end unknown, never sent, while its receiver serves. **Sesh: (a) document it, or (b) a head-of-queue time from the log** | confirmed, stronger than written |
| F-M6 | Sync reads a compacted log position | not tried by a refuter |
| F-M7 | The MSG_SEND and MSG_REFUSAL rows of 2.2 should add that M-2 fails | not tried |
| F-M8 | Deliver has no epoch test, so a replaced holder may deliver; SPEC says the current holder does | not tried |

**The big model** (`kernel-model/stateright`): safety agrees. Its L-4 failure (MSG S2, seed 28)
comes from requests after MAX_TIME, against 2.1; this model gets it only with RETRY=1 and
TICK_TO=protocol. The real bound defect is F-M2's recoverTail route, which its traces did not take.

## Open

- Model code above the aim (`src/model.rs` 1,169 lines, `src/props.rs` 366). Past the limit: the
  incomplete runs above and the faulty window slice; n3 and e4 finish within 25 s of it.
- Not modelled: leases and LS-1, the barrier, batches of two and Adopt's drop, LD-1's streams,
  client answers, second values of choices that do not act in 4.3.
- For Sesh: F-M5's choice; F-M4's fix touches SPEC S-COMMIT-03.
