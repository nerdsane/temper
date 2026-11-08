# barrier-model: the control actor and the barrier

**What it is.** A small Stateright model of one mechanism of the Temper v2 kernel: how an
authority change (a deploy or a revocation) commits on the control actor c, and how the barrier
answers it only once no node can still act under the old rules. It follows the kernel protocol
(`kernel-model/kernel-protocol.md` 4.5) step for step; where SPEC 0.2 differs, SPEC wins and the
difference is reported. Sesh ruled on 31 October 2026 that each mechanism gets its own small
model; safety across mechanisms is the Verus proof's, the rest the simulator's. **It is not** a
proof (each result is "checked to" a size, or a sample, a partial search or a replayed run), nor
the whole kernel. Results: `RESULTS.md`; every run is a line of `runs.log` and `out/<run>.txt`.

## How to run

Every check goes through the shared runner (offline build; 7G, no swap; 4 threads; 20 minutes;
3 run slots shared with the other small models):

```
../run.sh barrier check --size=<name> [--set NAME=Value ...] [--mode=bfs|dfs|sim] [--sym]
    [--depth=N] [--runs=N] [--seed=N] [--time=S] [--threads=N] [--check=safety|quiescence|fair]
../run.sh barrier replay --size=<name> [--set NAME=Value ...] --script=runs/<file>.txt
./results.sh <part>    # b1 ... b33, s14, s16, s22: each one batch (one slot) of the runs
./results.sh table     # RESULTS.md's table, from out/
```

`--set` takes a constant, a named choice by its protocol name, `ADOPT_SLOT`, `CLOCKS=exact|free`,
`EAGER`, `KEYS`, `HELD`, `FLUSH`, `OFF0`, `OFFSETS=a:b` or a candidate fix. A failure prints its
run, shortened until no block of steps can be removed. Only a finished search prints "checked
to"; a sample, a depth-bounded search and a stopped one say so. Sizes (RESULTS.md section 1) are
words joined by `-` that change `slice`, 4.10's BARRIER slice (2 nodes, c and b, one change and
one move, SKEW 0, one crash, steal and drop): `read` (SKEW 1), `held` (n0 starts as Holder of all,
a cut 4.10 does not license for this failover slice), `batch`, `g`, `reg`, `two`, `n3`, `e4`, `big`.

## Steps and properties (file:line, protocol section)

`src/model.rs`: stage 317 (4: G-CP, G-LEASE), Move 407 and Refuse 414 (stand-ins, A6 and A8),
Change 420 (4.1 Request at c), Flush 438, StoreReceive 449 (G-EPOCH 457, G-POS 458), Sync 478
(G-SETTLE 488), Load 497, Acquire 506 (G-BUMP 513, G-SEAL 518), AcquireAll 529 (4.9 Raft), Recover
544 (G-LOAD 548, G-ADOPT 554, recoverTail 762), Adopt 570 (F4's reading 581), Ack 587 (G-DRAIN 593),
BarrierScan 607, LapseScan 619 (G-REVOKE 623), Barrier 627 (G-RECHECK 630, G-BARRIER 632 and 635,
F6 637), ReadDecide 654, ReadAnswer 670 (G-LEASE 672), Renew 678 (G-CATCHUP 684), StoreRenew 692
(all 4.5), Poll 709 (CHANGE_TAKES_EFFECT's second value), Crash 716, Restart 728, Drop 737, Skew
746 (4.8). `src/props.rs` (5.2 unless named): BR-0 29, BR-1 34 (moves and refusals), BR-2 41 (as
worded), BR-2s 46 (SPEC's form, S-POLICY-04: reads decided after the answer), LS-1 50, SC-5(b) 58
(5.1, the barrier's receipts), M-5 63 (its first sentence), S-4 69 (all three clauses), and the
second values' promises NOS-1 87, CR-1 97, PP-1 103 (2.2). L-7 (5.3) as quiescence at 266, and
under A-1 and A-2 by the fair-cycle search of `src/fair.rs` (build 121, check 307). Each property
has its section 6 witness or an added one marked so; a result whose witness was not reached is
"vacuous".

## The reduction and its assumptions

The rest of the kernel may allow more than the protocol, never less; whatever it rules out cites a
Verus property or a protocol step (RESULTS.md section 4, rows A1 to A17). A record keeps epoch, cp,
kind and the ghost `leased`; steps that read more are folded into `Move` (stage's exact guard) or
`Refuse` (the weaker of its two guards) with those guards dropped, so they allow more. A record's
sender is its epoch's grantee (SC-1(b)); a view is a prefix length (S-3); no disks (Crash makes a
node a Follower of all, 4.8); no snapshots or compaction (SC-6): these Verus citations hold for
v2's values with F4 option A, and are argued under the text as written and under second values.
Unload and Load are one step; claims, messages, timers and calls are not modelled (no 4.5 step
reads them). The workload (4.10, "named with the result"): Change keys k1..kKEYS, at most MOVES
other stagings (none at c, GRANT_USES 0), reads of any actor. Search cuts that lose no behaviour:
merges of states no step tells apart, no dropped acks in safety checks, canonical symmetry over
nodes, EAGER (a partial-order reduction). `CLOCKS=free` over-approximates the clock-free
properties; its failures are mapped onto the protocol before they count.

## Named choices

| Constant (DIFF) | v2's value / the other | What switching changes | Result at the second value |
|---|---|---|---|
| CHANGE_TAKES_EFFECT (DIFF-25) | BarrierBeforeAnswer / WithinPollPeriod | no barrier, G-CP, G-ADOPT, G-CATCHUP; Poll | PP-1 FAILS, as the row expects; S-4 FAILS too (P6, not in the row) |
| FENCE (DIFF-03) | AtAppend / RecheckOwnerBeforeReply | one area per epoch, restore, G-RECHECK, no seal | BR-1 FAILS, as the row expects, and also through a dropped change (P4) |
| NEW_OWNER_SNAPSHOT (DIFF-05) | OffAnswerPath / BeforeFirstReply | Recover stages a Snap first | every property holds and NOS-1 holds, as the row says |
| BATCH (DIFF-04) | ManyActorsPerWrite / OneActorPerWrite | Flush sends one part | every property holds, as the row says |
| CLIENT_RETRY (DIFF-08) | KeyedRepeatGetsFirstReceipt / UnkeyedErrorMayHaveApplied | Change by send id, no dedup | CR-1 holds; BR-0 vacuous (no keyed repeat) |
| TAKEOVER (DIFF-28) | WhenOwnerLost / WhenNextNeeded | fairness of Acquire (A-2) | L-7 FAILS (P5), which the row does not name |
| LOG_DESIGN | PerNodeLogSealed, ZoneFollowers, Raft | seal, election, recoverTail (4.9) | each family of checks runs under each |

CONFIRM and COMPACTION act in no step here; the rest act only in 4.2 to 4.4, 4.6, 4.7. Switches
that are not choices, and not protocol text: `ADOPT_SLOT` (default `OnlyDroppedPart`, F4's option
A; `AsWritten` is the text) and the candidate fixes `FIX_*`, off by default.

## Results (each run's full label is in RESULTS.md section 3)

- **F4, the text as written, FAILS BR-1**: "FAILS at slice-held-batch + MOVES=2 + MAX_CRASHES=0 +
  ADOPT_SLOT=AsWritten + LOG_DESIGN=PerNodeLogSealed" (exact, 16 steps); also under ZoneFollowers
  with a crash (14 steps), and clock-free under all three designs, at MAX_BATCH 2 and 1.
- **BR-1, v2's values, F4 option A: no failure found anywhere.** Checked to `slice`,
  `slice-batch`, `slice-n3` under all three designs (clock-free, no held cut); clock-free with the
  held cut up to 3 nodes and epochs to 4, 3 nodes and g, reg, two changes, MAX_BATCH 2 with two
  changes (ZoneFollowers and Raft; several PerNodeLogSealed searches stopped); exact, under
  ZoneFollowers: checked to `slice + MAX_DROPS=0` (no held cut), `slice-held` and
  `slice-held-batch + MOVES=2 + MAX_CRASHES=0`. BR-0, LS-1,
  SC-5(b), S-4 hold wherever checked (BR-0 and SC-5(b) by construction under v2's values).
- **BR-2 as worded FAILS** (P1, 6 steps); **BR-2s FAILS** at SKEW 0 (P2, 14 steps) and at SKEW 1
  with P2 mended (P3, 13 steps). With FIX_ADOPT_READS and FIX_LEASE_RECORD both are checked to
  `slice-held + MOVES=0 + MAX_CRASHES=0` under all three designs, and at SKEW 1 to its smallest
  cut size under Raft, where P3 occurs without the fix (the ZoneFollowers size that finished
  cannot show P3; under PerNodeLogSealed every SKEW 1 search stopped).
- **L-7 holds** at `slice-held` under A-1 and A-2 and as quiescence (with a move under
  ZoneFollowers only); FAILS under TAKEOVER's second value (P5).
- **Every complete search** that also ran on 31 October gave the same state count.

## Checks of the 1 November protocol defaults

The protocol now takes G-LEASE in ReadDecide (FIX_DECIDE_LEASE, P2's fix) and G-LATER in
StoreRenew (FIX_LEASE_RECORD, P3's) as its text, not FIX_ADOPT_READS, and restates BR-2 in SPEC's
form, which is this model's BR-2s; this model's BR-2 keeps the old wording, so its failures (P1)
are expected. Runs with those defaults (`DFLT` in results.sh, parts b34 to b36, s37 and b38 to
b42; RESULTS.md section 11, with every label):

- **P2's and P3's runs are closed**, by replay (`runs/p2-sealed-held.txt`, `runs/p3-sealed-read.txt`,
  `runs/p3-raft-read.txt`): each breaks BR-2s as found, and with the defaults stops at a step
  whose guard is false (P2's at ReadDecide's lease check, P3's at LapseScan, which G-LATER keeps
  disabled). P3's run still breaks BR-2s with FIX_DECIDE_LEASE alone, under PerNodeLogSealed and
  Raft: it needs G-LATER.
- **SKEW 0**: BR-2s checked to `slice-held + MOVES=0 + MAX_CRASHES=0` under all three designs, and
  under ZoneFollowers to `slice-held` (119.5 million states, BR-1 checked too).
- **SKEW 1**: BR-2s checked under Raft to `slice-held-read + MOVES=0 + MAX_CRASHES=0 +
  MAX_DROPS=0 + MAX_TIME=0 + OFFSETS=0:1` (A-r0f-dflt-long-Raft, 129.5 million states in 499 s;
  at the earlier 480 s limit it stopped), a size where P3 occurs with P2's fix in place. Under
  PerNodeLogSealed the same size stopped at 480 s and at 1,100 s with no failure met; under
  ZoneFollowers it finishes but shows neither P2 nor P3. The big-read sample (400,000 walks per
  design) met no BR-2s failure.
- **W-BR2d** (added: ReadDecide's lease check refusing a read that would break BR-2s) is reached
  in every search under PerNodeLogSealed and Raft, under ZoneFollowers only at `slice-held`, and in
  the sample only under Raft. W-BR2r, the protocol's new BR-2 witness, is reached everywhere.
- **The control actor never unloaded** (4.2, OPEN-2) changes nothing here: `Load` at c only allows
  more than the protocol now does, and is not fair in the L-7 search.
- **Model changes** (no step changed): W-BR2 tests ReadDecide's whole guard; W-BR2d and W-BR2r;
  `replay` takes Skew, ReadAnswer and OFFSETS; labels name F4 option A, G-LATER and G-LEASE in
  ReadDecide as protocol text since 1 November. L-7's quiescence form is now props.rs 266.

## Planted bugs

Ten plants, chosen and run by agents that write no model on the code before the audit fixes, were
all caught: P9, R1, D1 by BR-1; A1, E1 by BR-1 and S-4; R2 by BR-1 only with a third actor; V1,
L1, C1 by BR-2s and BR-2; L2 by LS-1. Partial catches point to thin coverage: BR-1 at two actors
(R2), BR-1 and S-4 under PerNodeLogSealed (E1 missed there), BR-2s under ZoneFollowers with one
steal (V1, L1, C1 needed two), LS-1 under PerNodeLogSealed at v2's values (L2). The plants were
not rerun on the fixed code.

## Audit findings, and what was done

RESULTS.md section 6 has each row. High: BR-1 fails in the exact model under FENCE's second value;
P4 is now a protocol finding about that value, with three written runs that replay (`runs/`) and
a candidate fix. Medium: S-4's third clause added; samples and partial searches no longer print
"checked to"; LS-1's ghost is read from state, not from G-LEASE's function; labels say the default
Adopt is F4 option A, not the text; SKEW 1 cut further, every cut named, and L-7 checked with a
move. Low: recoverTail under FENCE's second value, a KEYS constant, reads of any actor, citations
restated; SC-5(b) checked in every state under FENCE's second value; a canonical symmetry
representative; the unlicensed held cut said so; S-4 kept under CHANGE_TAKES_EFFECT's second
value; BR-0 and SC-5(b) labelled "by construction"; pruning narrowed; dead options and eight
scripts removed. Not fixed: the code is over the size aim. Found while rerunning, and fixed:
recoverTail under FENCE's second value could stage one found part without end.

## Protocol findings (each tried by an independent refuter)

- **P1** (confirmed; wording): BR-2 as worded fails; SPEC asks only about reads decided after the
  answer. Restate BR-2 as BR-2s, or add FIX_ADOPT_READS.
- **P2** (confirmed): ReadDecide checks no lease, so a node counted lost decides a read after the
  answer. Add G-LEASE to ReadDecide (FIX_DECIDE_LEASE, SPEC's wording) or FIX_ADOPT_READS.
- **P3** (confirmed): two crossing renewals after a backward clock step leave the lease record
  earlier than the node's lease. StoreRenew should keep the later time (FIX_LEASE_RECORD).
- **F4** (confirmed, corrected: it needs only an outbox): Adopt clears the slot of a part on the
  wire. Take option A into the text; 4.10's MAX_BATCH 1 cut hides F4 as written.
- **P4** (confirmed; the other design's value): a restore can drop a change that nodes adopted,
  acked and counted, and the barrier answers a new change from the old counts. The first report
  called this not a protocol finding; that was wrong.
- **P5, P6** (not tried by a refuter): TAKEOVER's second value also breaks L-7;
  CHANGE_TAKES_EFFECT's second value also breaks S-4. Also: Barrier should repeat 4.9's Recheck
  rule, and SC-5(a) over restore fails under FENCE's second value.

## Compared with the big model

Its two barrier failures are this model's P1 (BR-2 as worded) and P2 (ReadDecide has no lease
check; its `read_decide` has none either): faults of the protocol, not of either model. Its
renewal cut ("a renewal that writes no later lease is not taken") rules out the renewal P3 needs,
so its SKEW 1 "checked" results do not cover P3. Its Adopt is the text as written, but its slice
runs used 4.10's MAX_BATCH 1 cut, under which F4 cannot show. Its result files did not survive the
power loss; this comparison rests on its source and on the first report's reading of them.

## Open

Nothing is proven. The exact model is checked without the held cut only at `slice + MAX_DROPS=0`
under ZoneFollowers; the exact held slice was not rerun under PerNodeLogSealed and Raft. The SKEW 1 fix is checked exhaustively only at one cut size
under Raft. FENCE's fix is checked only clock-free. L-7 with a move is checked only
under ZoneFollowers (the fair search did not fit in memory under PerNodeLogSealed). Snapshots,
compaction, the unloaded interval, other mechanisms, two control actors and the other app are not
modelled. Every fix and reading here is a proposal for the protocol owner. RESULTS.md section 10.
