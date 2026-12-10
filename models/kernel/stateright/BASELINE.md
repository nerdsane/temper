# Baseline of the Stateright models

A record. The four models it baselines, `barrier`, `messages`, `claims` and `calls` for the store that fences at the append, were retired on 13 November (decision 204 (b)) and stand in git at main `12d937200`. Its section on what can change between runs, a witness a search can miss from timing alone, still holds for the models that stay.

What the four small kernel models find as they were copied in, before any change. A later change runs the same command and compares. The state count should match exactly, and so should the property results, unless the change says why they move.

Recorded on 8 November 2026 at commit 7f0d611, built offline with rustc 1.99.1 and stateright 0.31.0. The Verus proofs were not run for this baseline.

## How the rows were run

Each row is one command:

```sh
models/kernel/stateright/run.sh <model> check <arguments> --time=180
```

`<design>` in the arguments is the column's log design, and a dash in that column means the design was not run at that size. `run.sh` adds 4 threads, a 7G cap and one of 3 shared slots.

- **Complete.** Every number below comes from a search that finished under `--time=180`, so it took less than 3 minutes. The seconds are from that run, on a machine other checks were sharing, so they are only a guide.
- **Repeated.** Every state count came out the same on every complete run. 61 of the 78 rows ran at least twice on 8 November, some second runs with a longer limit because the machine was busy. The other 17 are slow rows that ran once, and each count equals the same row in that model's RESULTS.md from 1 November: barrier fence-held-nodrop (Raft); barrier fence-slice (ZoneFollowers); barrier fence-slice-fix (ZoneFollowers); barrier fence-held-nodrop-fix (Raft); calls d; calls d-quiescence; claims crash-rounds-quiescence (Raft); messages slice; messages slice-quiescence.
- **Stopped runs.** A stopped run is no result. The ones that stopped are listed at the end and are in no table.
- **Results.** "Checked" means no state broke the property and its witness, if it has one, was reached. "Vacuous" means no state broke it, but the witness was not reached at this size, so the size says little about it. "Witnesses not reached" lists every witness the run did not reach, including ones only there for information. A `--check=fair` row counts the whole state graph, with no symmetry reduction.

## What can change between runs

The state count of a row did not change between runs. One witness did. The messages model leaves ghost state that only witnesses read out of a state's identity, so when two states merge, which one the search keeps depends on timing. A witness can then look unreached, but never falsely reached.

At o0, W-M4 was reached in 6 of 8 runs under PerNodeLogSealed, 2 of 10 runs under ZoneFollowers, 5 of 8 runs under Raft, each with the same state count. M-4 is checked when it is reached and vacuous when it is not, and its table row says so. With `WITNESS=exact` the ghost is part of a state's identity, and o0-exact reached W-M4 in every run, so compare M-4 there. No other result moved between repeated runs of any row.

## Which text the defaults run

Three switches default to the protocol's text from before 1 November. The rows set them to the text since then, except where a row says otherwise:

- barrier: `FIX_LEASE_RECORD=on` (G-LATER in StoreRenew, R-18) and `FIX_DECIDE_LEASE=on` (G-LEASE in ReadDecide, R-17). They act in no step under `CLOCKS=free`, so those rows leave them off.
- claims: `FIX=FreshRepeat` (G-FRESH in GotClaim, then a repeat answered as Request would).

Only the barrier model has a switch for the fencing choice. Its second value, `FENCE=RecheckOwnerBeforeReply`, is the one where the store takes any epoch's write and a holder rechecks ownership before replying. The claims and messages documents say the choice acts in none of their steps. The calls README says it could change what the authorizer does, and that no model switches it yet. So the rows of those three models are all at the first value.

## barrier

The control actor and the barrier, protocol 4.5. `slice` is 4.10's BARRIER slice: 2 nodes, actors c and b, one change, one move, SKEW 0, and one each of crash, steal and drop.

- **free-held, free-slice:** the clock-free model (`CLOCKS=free`), where G-LEASE always passes and the barrier's read half always holds. BR-2, BR-2s and LS-1 are not in these runs. `held` starts n0 as holder of every actor. `EAGER=on` takes BarrierScan, Ack and ReadDecide as soon as they are enabled.
- **read-half:** the exact model with no move or crash, for BR-2s and LS-1. BR-1 is vacuous here because there is no move.
- **exact-batch:** the exact model at a size that reaches BR-1's witness: two moves, batches of 2, no crash. It is run only under ZoneFollowers, because this size under PerNodeLogSealed stopped at 300 s in RESULTS.md.
- **liveness-fair:** L-7 under A-1 and A-2, with one crash and no move, steal or drop.
- **fence-held, fence-held-nodrop, fence-slice:** the clock-free model at FENCE's second value, which needs `NEW_OWNER_SNAPSHOT=BeforeFirstReply`. Later work on fencing at the reply starts from these rows. fence-held has no Raft cell because that search stopped at 150 s in RESULTS.md, with BR-1 already failing.
- **fence-held-nodrop-fix, fence-slice-fix:** the same with `FIX_STABLE_VERSION=on`, R-20's rule, which the protocol does not take.

| Run | Arguments after `check` | PerNodeLogSealed | ZoneFollowers | Raft |
|---|---|---:|---:|---:|
| free-held | `--size=slice-held --set LOG_DESIGN=<design> --set CLOCKS=free --set EAGER=on --mode=dfs --sym` | 613,556 (2.3 s) | 109,110 (0.8 s) | 160,690 (0.8 s) |
| free-slice | `--size=slice --set LOG_DESIGN=<design> --set CLOCKS=free --set EAGER=on --mode=dfs --sym` | 1,139,314 (4.8 s) | 286,543 (1.3 s) | 156,949 (1.0 s) |
| read-half | `--size=slice-held --set MOVES=0 --set MAX_CRASHES=0 --set FIX_LEASE_RECORD=on --set FIX_DECIDE_LEASE=on --set LOG_DESIGN=<design> --set EAGER=on --mode=dfs --sym` | 10,126,592 (50 s) | 713,389 (3.8 s) | 1,998,653 (9.3 s) |
| exact-batch | `--size=slice-held-batch --set MOVES=2 --set MAX_CRASHES=0 --set FIX_LEASE_RECORD=on --set FIX_DECIDE_LEASE=on --set LOG_DESIGN=<design> --set EAGER=on --mode=dfs --sym` | - | 21,917,861 (135 s) | - |
| liveness-fair | `--size=slice-held --set MOVES=0 --set MAX_STEALS=0 --set MAX_DROPS=0 --set FIX_LEASE_RECORD=on --set FIX_DECIDE_LEASE=on --set LOG_DESIGN=<design> --check=fair` | 1,138,493 (9.7 s) | 742,413 (5.7 s) | 279,531 (1.9 s) |
| fence-held | `--size=slice-held --set FENCE=RecheckOwnerBeforeReply --set NEW_OWNER_SNAPSHOT=BeforeFirstReply --set LOG_DESIGN=<design> --set CLOCKS=free --set EAGER=on --mode=dfs --sym` | 1,387,508 (8.0 s) | 3,898,977 (25 s) | - |
| fence-held-nodrop | `--size=slice-held --set MAX_DROPS=0 --set FENCE=RecheckOwnerBeforeReply --set NEW_OWNER_SNAPSHOT=BeforeFirstReply --set LOG_DESIGN=<design> --set CLOCKS=free --set EAGER=on --mode=dfs --sym` | 398,967 (3.0 s) | 982,187 (6.8 s) | 15,726,256 (117 s) |
| fence-slice | `--size=slice --set FENCE=RecheckOwnerBeforeReply --set NEW_OWNER_SNAPSHOT=BeforeFirstReply --set LOG_DESIGN=<design> --set CLOCKS=free --set EAGER=on --mode=dfs --sym` | - | 20,862,451 (124 s) | - |
| fence-slice-fix | `--size=slice --set FENCE=RecheckOwnerBeforeReply --set NEW_OWNER_SNAPSHOT=BeforeFirstReply --set FIX_STABLE_VERSION=on --set LOG_DESIGN=<design> --set CLOCKS=free --set EAGER=on --mode=dfs --sym` | - | 14,854,822 (88 s) | - |
| fence-held-nodrop-fix | `--size=slice-held --set MAX_DROPS=0 --set FENCE=RecheckOwnerBeforeReply --set NEW_OWNER_SNAPSHOT=BeforeFirstReply --set FIX_STABLE_VERSION=on --set LOG_DESIGN=<design> --set CLOCKS=free --set EAGER=on --mode=dfs --sym` | - | - | 4,896,818 (41 s) |

| Run | Design | Checked | FAILS | Vacuous | Witnesses not reached |
|---|---|---|---|---|---|
| free-held | PerNodeLogSealed | BR-0, BR-1, SC-5b, S-4 | - | M-5 | W-M5 |
| free-held | ZoneFollowers, Raft | BR-0, BR-1, SC-5b, S-4 | - | M-5 | W-M5, W-EPOCH4 |
| free-slice | PerNodeLogSealed | BR-0, BR-1, SC-5b, S-4 | - | M-5 | W-M5 |
| free-slice | ZoneFollowers, Raft | BR-0, BR-1, SC-5b, S-4 | - | M-5 | W-M5, W-EPOCH4 |
| read-half | PerNodeLogSealed, Raft | BR-0, BR-2s, LS-1, SC-5b, S-4 | BR-2 | BR-1, M-5 | W-BR1, W-BR1t, W-M5, W-EPOCH4 |
| read-half | ZoneFollowers | BR-0, BR-2s, LS-1, SC-5b, S-4 | BR-2 | BR-1, M-5 | W-BR1, W-BR1t, W-BR2d, W-M5, W-EPOCH4 |
| exact-batch | ZoneFollowers | BR-0, BR-1, BR-2s, LS-1, SC-5b, M-5, S-4 | BR-2 | - | W-BR2d, W-EPOCH4 |
| liveness-fair | all three | L-7 | - | - | - |
| fence-held | PerNodeLogSealed, ZoneFollowers | BR-0, BR-1, SC-5b, NOS-1 | - | M-5, S-4 | W-M5, W-EPOCH4 |
| fence-held-nodrop | PerNodeLogSealed, ZoneFollowers | BR-0, BR-1, SC-5b, NOS-1 | - | M-5, S-4 | W-M5, W-EPOCH4 |
| fence-held-nodrop | Raft | BR-0, SC-5b, NOS-1 | BR-1 | M-5, S-4 | W-M5, W-EPOCH4 |
| fence-slice | ZoneFollowers | BR-0, SC-5b, NOS-1 | BR-1 | M-5, S-4 | W-M5, W-EPOCH4 |
| fence-slice-fix | ZoneFollowers | BR-0, BR-1, SC-5b, NOS-1 | - | M-5, S-4 | W-M5, W-EPOCH4 |
| fence-held-nodrop-fix | Raft | BR-0, BR-1, SC-5b, NOS-1 | - | M-5, S-4 | W-M5, W-EPOCH4 |

Expected failures:

- **BR-2** is the model's old wording, which finding P1 breaks by design. The protocol's BR-2 since 1 November is the model's BR-2s, which holds.
- **BR-1 under FENCE's second value** fails, as the protocol's row for that value expects, and here through a change of c that a later `Snap` drops (finding P4, R-20). It fails at fence-slice under ZoneFollowers and at fence-held-nodrop under Raft, and `FIX_STABLE_VERSION=on` closes both.

## calls

Outside calls, protocol 4.6. Each size has 2 nodes, one actor b, one call, and one each of crash, steal, drop and lapse. `MAX_FENCES` is 0.

- **s1 (`slice-s1`):** a destination that honours keys, with 2 tries. **d1 (`slice-d1`):** an at-most-once destination, with 3 tries. **d (`slice-d`):** a destination that honours keys and has a status query, with 3 tries.
- **-quiescence:** L-5 as quiescence. **-fair:** L-5 under A-1 to A-3.

| Run | Arguments after `check` | PerNodeLogSealed | ZoneFollowers | Raft |
|---|---|---:|---:|---:|
| s1 | `--size=slice-s1 --set LOG_DESIGN=<design> --mode=dfs --sym` | 644,097 (4.4 s) | 1,060,361 (6.8 s) | 1,060,361 (6.0 s) |
| d1 | `--size=slice-d1 --set LOG_DESIGN=<design> --mode=dfs --sym` | 90,846 (0.8 s) | 189,280 (1.0 s) | 189,280 (1.0 s) |
| d | `--size=slice-d --set LOG_DESIGN=<design> --mode=dfs --sym` | 8,837,070 (54 s) | 11,880,280 (71 s) | 11,880,280 (72 s) |
| s1-quiescence | `--size=slice-s1 --set LOG_DESIGN=<design> --check=quiescence --mode=dfs --sym` | 644,097 (4.0 s) | 1,060,361 (6.0 s) | 1,060,361 (5.0 s) |
| d-quiescence | `--size=slice-d --set LOG_DESIGN=<design> --check=quiescence --mode=dfs --sym` | 8,837,070 (56 s) | 11,880,280 (69 s) | 11,880,280 (66 s) |
| s1-fair | `--size=slice-s1 --set LOG_DESIGN=<design> --check=fair` | 642,925 (6.8 s) | 1,058,489 (12 s) | 1,058,489 (11 s) |

| Run | Design | Checked | FAILS | Vacuous | Witnesses not reached |
|---|---|---|---|---|---|
| s1 | all three | SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5 | - | E-3 | W-E3, Z-EPOCH4, Z-FENCE |
| d1 | all three | SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-4 | - | E-3, E-5 | W-E3, W-E5, Z-EPOCH4, Z-FENCE |
| d | all three | SC-1a, SC-1b, SC-2, SC-3, SC-5b, S-1a, S-2a, S-2c, S-4, LS-1, E-1, E-2, E-5, E-6 | X-1, X-2 | E-3 | W-E3, Z-EPOCH4, Z-FENCE |
| s1-quiescence | all three | L-5 | - | - | - |
| d-quiescence | all three | L-5 | - | - | - |
| s1-fair | all three | L-5 | - | - | - |

Expected failures:

- **X-1** and **X-2** check two SPEC sentences the protocol does not promise (findings F1 and F2). R-22 keeps the behaviour X-1 finds. R-23 changes the last attempt's unknown so that X-2 would hold, but this model has not taken R-23.

E-3 is vacuous at every size here because each has one call. E-5 is vacuous at d1 because an at-most-once destination has no retry. Witnesses named `Z-` are for information.

## claims

Unique keys and grant uses, protocol 4.4.

- **crash, crash-drop:** `slice`, the CLAIM slice, where actors g and b race for one value through the registry, on 2 nodes. It has 1 crash and 1 reload, with no steal, and crash-drop adds 1 drop. The slice with a steal is left out, because it stopped at its 600 s limit under PerNodeLogSealed in RESULTS.md.
- **gonly:** one claimer (g and reg) with 1 crash, 1 steal, 1 drop and 1 reload. U-1, U-3 and U-4 are vacuous because no second actor claims.
- **-quiescence:** the liveness goals at a state with no step enabled. **-rounds-:** adds a client's second round of retries (`ROUNDS=2`), which R-21's run needs. **-fair:** under A-1 to A-3.
- **gonly-old-text, gonly-old-text-quiescence:** the model's defaults, `FIX=Off`, the text before 1 November.

| Run | Arguments after `check` | PerNodeLogSealed | ZoneFollowers | Raft |
|---|---|---:|---:|---:|
| crash | `--size=slice --set STEALS=0 --set DROPS=0 --set FIX=FreshRepeat --set LOG_DESIGN=<design> --mode=dfs --sym` | 1,360,624 (9.4 s) | 615,676 (5.0 s) | 146,646 (1.4 s) |
| crash-drop | `--size=slice --set STEALS=0 --set FIX=FreshRepeat --set LOG_DESIGN=<design> --mode=dfs --sym` | 7,479,214 (58 s) | 3,277,596 (26 s) | 817,940 (6.2 s) |
| gonly | `--size=gonly --set FIX=FreshRepeat --set LOG_DESIGN=<design> --mode=dfs --sym` | - | 1,450,086 (8.4 s) | 4,585,056 (31 s) |
| crash-quiescence | `--size=slice --set STEALS=0 --set DROPS=0 --set FIX=FreshRepeat --set LOG_DESIGN=<design> --check=quiescence --mode=dfs --sym` | 340,826 (4.4 s) | 190,882 (2.2 s) | 34,682 (0.8 s) |
| crash-rounds-quiescence | `--size=slice --set STEALS=0 --set DROPS=0 --set FIX=FreshRepeat --set LOG_DESIGN=<design> --set ROUNDS=2 --check=quiescence --mode=dfs --sym` | - | - | 4,020,646 (59 s) |
| crash-fair | `--size=slice --set STEALS=0 --set DROPS=0 --set FIX=FreshRepeat --set LOG_DESIGN=<design> --check=fair` | 681,652 (26 s) | 381,764 (7.4 s) | 69,364 (1.4 s) |
| gonly-quiescence | `--size=gonly --set FIX=FreshRepeat --set LOG_DESIGN=<design> --check=quiescence --mode=dfs --sym` | - | 1,812,580 (20 s) | 5,934,400 (59 s) |
| gonly-fair | `--size=gonly --set FIX=FreshRepeat --set LOG_DESIGN=<design> --check=fair` | - | 3,625,160 (75 s) | - |
| gonly-old-text | `--size=gonly --set LOG_DESIGN=<design> --mode=dfs --sym` | - | 1,466,476 (7.8 s) | 4,627,352 (31 s) |
| gonly-old-text-quiescence | `--size=gonly --set LOG_DESIGN=<design> --check=quiescence --mode=dfs --sym` | - | 1,818,401 (12 s) | - |

| Run | Design | Checked | FAILS | Vacuous | Witnesses not reached |
|---|---|---|---|---|---|
| crash | all three | SC-3, SC-5b, S-1a, S-2a, S-2b, S-2c, U-1, U-3, U-4, D-HELD-SELF, D-S2d' | S-2d | SC-1a, S-1c, S-2e, S-4, LS-1 | W-SC1, W-S1c, W-S2e, W-LS1, W-EPOCH4, W-RELOAD, W-FB, W-FB-RECEIPT, W-FB-NONE, W-HELD-SELF |
| crash-drop | all three | SC-3, SC-5b, S-1a, S-2a, S-2b, S-2c, U-1, U-3, U-4, D-HELD-SELF, D-S2d' | S-2d | SC-1a, S-1c, S-2e, S-4, LS-1 | W-SC1, W-S1c, W-S2e, W-LS1, W-EPOCH4, W-RELOAD, W-FB, W-FB-RECEIPT, W-FB-NONE, W-HELD-SELF |
| gonly | ZoneFollowers, Raft | SC-1a, SC-3, SC-5b, S-1a, S-2a, S-2b, S-2c, S-4, D-HELD-SELF, D-S2d' | S-2d | S-1c, S-2e, LS-1, U-1, U-3, U-4 | W-S1c, W-S2e, W-LS1, W-U1, W-EPOCH4, W-FB, W-FB-RECEIPT, W-FB-NONE, W-HELD-SELF |
| crash-quiescence | all three | L-1, L-2, L-6, L-8, Q | - | - | - |
| crash-rounds-quiescence | Raft | L-1, L-2, L-6, L-8, Q | - | - | - |
| crash-fair | all three | L-1, L-2, L-6, L-8 | - | - | - |
| gonly-quiescence | ZoneFollowers, Raft | L-1, L-2, L-6, L-8, Q | - | - | - |
| gonly-fair | ZoneFollowers | L-1, L-2, L-6, L-8 | - | - | - |
| gonly-old-text | ZoneFollowers, Raft | SC-1a, SC-3, SC-5b, S-1a, S-2a, S-2b, S-2c, S-4, D-S2d' | S-2d, D-HELD-SELF | S-1c, S-2e, LS-1, U-1, U-3, U-4 | W-S1c, W-S2e, W-LS1, W-U1, W-EPOCH4, W-FB, W-FB-RECEIPT, W-FB-NONE |
| gonly-old-text-quiescence | ZoneFollowers | L-1, L-2, L-6, Q | L-8 | - | - |

How the names map, and the expected failures:

- **S-2d** is the old clause and fails by design (finding 2). The protocol's S-2(d) since 1 November is **D-S2d'**, and its S-2(f) is **D-HELD-SELF**. Both hold under `FIX=FreshRepeat`.
- **D-HELD-SELF and L-8** fail only under `FIX=Off`, in the old-text rows (finding 1).

## messages

Messages between actors, protocol 4.3. Each size has 2 nodes, MAX_TIME 2, and one each of crash, steal and drop.

- **slice:** 4.10's MSG slice, with actors b, g and c, two messages from b to g, and one change, from a free start.
- **o0:** `--set WORK=SendO`, one message from b to the other app's o, one change and one deploy of that app, with n1 starting as holder of every actor.
- **o0-exact:** the same with `WITNESS=exact`, which puts the witnesses' ghost state in a state's identity.
- **-quiescence:** L-4 as quiescence. **-fair:** L-4 under A-1 to A-3. L-4 under fairness at `slice` takes about 6 minutes, so it is not here; RESULTS.md has it.

| Run | Arguments after `check` | PerNodeLogSealed | ZoneFollowers | Raft |
|---|---|---:|---:|---:|
| slice | `--size=slice --set LOG_DESIGN=<design> --mode=dfs --sym` | 5,557,779 (33 s) | 4,640,927 (24 s) | 6,082,663 (37 s) |
| o0 | `--size=o0 --set WORK=SendO --set LOG_DESIGN=<design> --mode=dfs --sym` | 479,170 (3.0 s) | 343,883 (2.0 s) | 523,817 (3.2 s) |
| o0-exact | `--size=o0 --set WORK=SendO --set WITNESS=exact --set LOG_DESIGN=<design> --mode=dfs --sym` | 9,389,589 (115 s) | 3,189,992 (17 s) | 6,201,337 (41 s) |
| slice-quiescence | `--size=slice --set LOG_DESIGN=<design> --check=quiescence --mode=dfs --sym` | 11,115,558 (73 s) | 9,281,854 (55 s) | 12,165,326 (68 s) |
| o0-quiescence | `--size=o0 --set WORK=SendO --set LOG_DESIGN=<design> --check=quiescence --mode=dfs --sym` | 958,339 (5.0 s) | 687,765 (4.0 s) | 1,047,633 (5.6 s) |
| o0-fair | `--size=o0 --set WORK=SendO --set LOG_DESIGN=<design> --check=fair` | 1,329,927 (14 s) | 906,453 (10 s) | 1,429,525 (15 s) |

| Run | Design | Checked | FAILS | Vacuous | Witnesses not reached |
|---|---|---|---|---|---|
| slice | PerNodeLogSealed | M-1, M-2, M-3, M-4, M-5, S-2m | - | - | - |
| slice | ZoneFollowers, Raft | M-1, M-2, M-3, M-4, M-5, S-2m | - | - | W-E4 |
| o0 | PerNodeLogSealed | M-1, M-6, S-2m | - | M-4 (in some runs; checked in the others), M-2, M-3, M-5 | W-M4 (in some runs), W-M5 |
| o0 | ZoneFollowers | M-1, M-6, S-2m | - | M-4 (in some runs; checked in the others), M-2, M-3, M-5 | W-M4 (in some runs), W-M5, W-E4 |
| o0 | Raft | M-1, M-6, S-2m | - | M-4 (in some runs; checked in the others), M-2, M-3, M-5 | W-M5, W-E4, W-M4 (in some runs) |
| o0-exact | PerNodeLogSealed | M-1, M-4, M-6, S-2m | - | M-2, M-3, M-5 | W-M5 |
| o0-exact | ZoneFollowers, Raft | M-1, M-4, M-6, S-2m | - | M-2, M-3, M-5 | W-M5, W-E4 |
| slice-quiescence | all three | L-4 | - | - | - |
| o0-quiescence | all three | L-4 | - | - | - |
| o0-fair | all three | L-4 | - | - | - |

No property of the messages model fails at these sizes. At o0, M-2 is vacuous because no receiver gets two messages, M-3 because no `Send(C, ..)` is sent, and M-5 because no message goes to an actor of the same app.

## Stopped runs: no result

- claims gonly under PerNodeLogSealed: stopped at the 180 s limit with 21,654,007 states seen, so it is left out of the tables.
- claims crash-rounds-quiescence under ZoneFollowers: stopped at the 180 s limit with 12,668,454 states seen, so it is left out of the tables.
- 7 second runs also stopped at 180 s while other checks had the machine: barrier exact-batch (ZoneFollowers); barrier fence-held-nodrop (Raft); barrier fence-slice (ZoneFollowers); barrier fence-slice-fix (ZoneFollowers); barrier fence-held-nodrop-fix (Raft); calls d (PerNodeLogSealed, ZoneFollowers). They are not counted. Their first runs, listed above, finished in time, and barrier exact-batch ran again with `--time=600`, finishing in 258 s with the same count.
