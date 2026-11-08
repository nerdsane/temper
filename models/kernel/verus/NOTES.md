# The repair of F9 and F11, proved in Verus

1 November 2026. Every path is inside `work/scratch/verus-proof/` unless it says otherwise. The protocol is `work/scratch/kernel-model/kernel-protocol.md` (read: 3.2, 3.8, 3.10, 4.2, 4.5, 4.7, R-12, R-19, BR-0, BR-1, and section 9's two 1 November blocks); the run the repair closes is in `work/recovery/review-runs/adversarial-0.md` and `consistency-0.md`. SPEC and SETTLED were read, not edited.

## The short answer

- **Proved for any size**, with `--no-cheating`: BR-0 as restated, and BR-1 with 3.8's answeredSeq, both halves, on the model with the repair, together with everything `kernel/kernel_full_proof.rs` proves. "Any size" means any finite sets of nodes, actors and keys, any value of every constant, every log design, any app, and runs of any length. It is a proof, not a search. `kernel/kernel_f9fix_proof.rs`: 348 verified, 0 errors. Its clock-free copy, `kernel/kernel_f9fix_clockfree.rs`, also gives 348 verified, 0 errors, and so does the proof under Z3 seed 13 and under `--rlimit 2`. The witness, `kernel/kernel_f9fix_witness.rs`, gives 704 verified, 0 errors: the 348, plus 356 witness obligations.
- **The F9 change run is blocked.** Unload of c is not a step. Loaded from the snapshot by Sync instead, c's view starts past both changes. From there the only Barrier step gives change 1's own receipt, so the old run's Barrier step is not a step. The state that step reached is in no run at all, because BR-0's state form holds on every state of every run and fails there. All of this is proved in `kernel/kernel_f9fix_witness.rs`, `brun_ok`.
- **The review's finite-window run is closed.** Change 1's key is retried after its window and commits as change 2. The key's index entry then names change 2's record only, while `changes[1]` still names change 1's. The barrier for change 1 is enabled and gives change 1's receipt. This is one checked run (`fwrun_ok`). It shows the step is enabled on that run; it is not a proof of L-7.
- **Nothing else changed.** The four main files are byte-identical before and after (sha256), and they give 76, 323, 323 and 654 verified, 0 errors.
- **Two extra checks.**
  - No safety proof needs "c is never unloaded": with that guard removed, the proof still gives 348 verified, 0 errors.
  - A plant of G-CHANGE, where Barrier reads the receipt from a Change entry of the dedup index, breaks exactly one proof: BR-0's step for Barrier (347 verified, 1 error, at `lemma_c_barrier`).

## What changed in the model: exactly the repair

`kernel/kernel_f9fix_proof.rs` is a copy of `kernel/kernel_full_proof.rs`. Only these changes were made:

| Part | Protocol | In the copy |
|---|---|---|
| State | 3.2 `changes`, c only | `Folded` has `changes: Map<nat, (nat, Key, Fp)>`; `empty_fold` starts it empty |
| Fold | 3.2 `Change -> ver := ver + 1; changes[ver] := (i, r.key, r.fp)` | `apply`: a Change at position i inserts `(i, r.key, r.fp)` at `f.ver + 1`; no other record touches it. The dedup index entry is unchanged and keeps no change number (R-12) |
| Barrier step | 4.5 G-CHANGE: `loaded[n][c]` and `fold(view[n][c]).changes[v] = (i, k, f)`; answer `Receipt(c, k, f, i)` and `ChangeAnswered(v)` | `barrier(c, s, s2, n, v)` takes no key; it is `Step::Barrier(n, v)`. Its guards are Holder, G-BARRIER, c loaded, and `changes` contains v; it gives that entry's Receipt and `ChangeAnswered(v)` in one step. The old index reading (`seen[k]`, with `change_no` and `is_change_fp`) is gone. G-RECHECK belongs to FENCE's second value, which the model does not have |
| Snapshot load | 4.7: `changes` is part of the snapshot's state | Needs no step text: the snapshot state is a `Folded`, so it now carries `changes`, and `load(a)` reads it |
| c never unloaded | 4.2, OPEN-2 | `unload` has the guard `a != c.ctl` |
| answeredSeq, 3.8's meaning only | 3.8, BR-1 | BR-1 is proved in 3.8's form (`br1_seq_moves`, `br1_seq_refusals`, the same formulas the full proof stated and showed false) |
| BR-0 restated | 5.2 | `br0_step`, the step form, and `br0`, its state form (the same formula as the full proof's `br0`) |

One fact the full proof did not need is now part of `wf`, the well-formedness that `inv` already carries for every record and part. It says that a client record's fingerprint `(op, who)` names its own op, which is 3.2's definition of fp. BR-0 needs it because Request and GotClaim give a repeat receipt only for an op other than Change, and they know a repeat by its op, "which is the record's, since the fingerprints match" (4.1). It is proved inductive with the rest of `inv`, so it adds no assumption. No step changed for it.

The header of the copy says all of this at the top, and the rest of the header is the full proof's, changed only where the repair made it untrue.

## What is proved, and how

| Name | Statement | Proof |
|---|---|---|
| `br0_step(c, s, s2, step)` | BR-0 as restated, for one step. Every Receipt naming change v's record (`names_change`: a Change record at position p, with v changes up to and including it) that s2 holds and s does not is given by a step that is `Barrier(n, v)`, and s2 holds `ChangeAnswered(v, lens)` with lens being s's log lengths, the step's own stand-in for its seq. | `theorem_cinv_step` (every step), `theorem_runs_f9fix` (`br0_by_step` on every step of every run) |
| `br0(c, s)` | BR-0's state form: every Receipt naming change v's record has a `ChangeAnswered(v)` beside it | `cinv`; `theorem_runs_f9fix` |
| `br1_seq_moves(c, run)` | BR-1's moves half with 3.8's answeredSeq. Once run[i] names change v (its Receipt or `ChangeAnswered(v)`), every record put later at an actor of the app has cp >= v | `theorem_runs_f9fix` |
| `br1_seq_refusals(c, s)` | BR-1's refusals half with 3.8's answeredSeq: a refusal given after an answer named change v has version >= v | `theorem_br1_seq`, `theorem_runs_f9fix` |
| everything `kernel_full_proof.rs` proves | SC-1 to SC-6, S-1(a), S-2(a), S-3, S-6, BR-1 with 4.5's answeredSeq, M-1, M-3 for ids, M-4, M-5, U-3, U-4, E-2 existential, E-3, E-5, S-2(d)'s first clause | the full proof's own lemmas, which are unchanged apart from the three Barrier lemmas, whose receipt is now `changes[v]`'s |

How it is carried:

- A third invariant, `cinv`, is proved inductive with `inv` as a hypothesis, in the same way as `binv` and `kinv`. It has two parts: `br0`, and every Refused ghost answer's set of changes named by 3.8 lies within its set answered by Barrier.
- `lemma_c_new` lists, step by step, what each step adds to the answers:
  - The Receipts given by confirmed, Request and GotClaim name records that are not Change. For the two repeat receipts this follows from wf's fingerprint clause.
  - Barrier's Receipt names change v's own record (`lemma_change_entry`, from `lemma_fold_changes`).
  - A new Refused answer records the step's own two sets.
  - The other 40 step kinds leave the answers as they are (`lemma_keeps_answers_*`, split by protocol section).
- `lemma_named_sub` then shows that 3.8's set of answered changes is within 4.5's. So BR-1 with 3.8's meaning follows from BR-1 with 4.5's, which the full proof already proves.
- No fact of `cinv` reads a clock, and the clock-free copy proves the same results.

Readings to state:

- The model's answers are a set. A step that gives again an answer already given is not visible to it. So BR-0's step form is stated over the answers each step adds. The state form covers every answer the run holds.
- "The two answers carry one seq" is read as "given in the same step", with that step's log lengths as its time. The model has no seq field.

## Task 3: the F9 change run is now blocked

In `kernel_full_witness.rs` the change run went like this. It took the main run's first 77 states. The control holder then committed change 2 under key 0, snapshotted c at 6 (past both changes), unloaded c and loaded it from the snapshot. Barrier for change 1 then gave change 2's receipt, the record at position 5: br0 was false at state 83.

In `kernel_f9fix_witness.rs` (section "The change run, blocked"), the first 81 states are the same: w0 to w76, then b1 (the Request), b2 (Flush), b3 (StoreReceive) and b4 (Snapshot at 6). After that:

- `bblock_unload`: no Unload of c is a step, from any state.
- c can still be loaded from the snapshot, by Sync (b5). This is the route that "c is never unloaded" leaves open. c's view is then the snapshot at 6 with no records after it (`brun_logs`).
- `bf_6_only`: every Barrier step from b5 is `Barrier(0, 1)`, and it leads to b6. b6 holds change 1's own receipt, `Receipt(1, k9, (Change, 0), 4)`, read from `changes[1]` in the snapshot's state.
- `brun_bad` (with `brun_ok`):
  - No `Barrier(n, v)` takes b5 to `b7bad`, the state the old run reached: change 2's receipt with `ChangeAnswered(1)`.
  - `br0` is false at `b7bad`.
  - No state of any run is `b7bad`.
- `brun_ok`: the run to b6 is a run. `theorem_runs`, `theorem_runs_mech` and `theorem_runs_f9fix` hold on it. b6 holds no receipt naming change 2's record.

So the run is blocked twice: at Unload, by "c is never unloaded", and on the Sync route at Barrier, by G-CHANGE reading `changes`. The guard alone would not close F9; `changes` does.

## Task 4: the review's finite-window run is closed

The window run is a new section at the end of the witness (`fw0` to `fw20`, `fwrun_ok`), with its own constants:

- one node, 0;
- the control actor c = 1 as the app's only actor (and the registry actor);
- key k1 and one principal;
- WINDOW 6, SKEW 0, MAX_BATCH 1;
- CHANGES 2, as the app's rule for Change (ver < 2);
- PerNodeLogSealed, as in the review.

It differs from the review's run in two ways:

- **LEASE.** The review renews a lease of 2 between ticks. Here LEASE is 7, so one renewal at time 0 covers the run. The lease plays no part in the finding.
- **No MAX_TIME bound.** The model has none, so a request at time 6 needs no bound.

The steps:

1. Acquire and Recover of c, Renew and StoreRenew (fw1 to fw4).
2. Change 1 commits under k1 at time 0 (fw5 to fw7).
3. Six Ticks (fw8 to fw13).
4. The retry of k1 at time 6 finds k1 expired (0 + 6 <= 6), so it is not a repeat and commits as change 2 (fw14 to fw16).
5. Adopt(0, 1), Ack, and BarrierScan of c (fw17 to fw19).
6. Barrier(0, 1) (fw20).

`fwrun_ok` proves the following:

- The run is a run.
- c's log holds change 1 at position 0 and change 2 at position 1, under one key, at times 0 and 6.
- From fw16 on, every entry of c's dedup index names position 1. The only entry is k1's. So a barrier that reads change 1 from the index has nothing to read, which is the review's failure.
- `changes[1]` is (0, k1, (Change, 0)), and `changes[2]` is (1, k1, (Change, 0)).
- Barrier(0, 1) is enabled at fw19 and gives `Receipt(1, k1, (Change, 0), 0)` with `ChangeAnswered(1)`.
- BR-0 in both forms, BR-1 with both meanings, and the rest of `theorem_runs` and `theorem_runs_mech`, hold on every state.

This is one run, checked. It shows that the barrier for change 1 is enabled where it was not before. L-7 itself, a liveness property, is not proved or checked here.

## Two extra checks

- **Is the unload guard needed for safety?** `report-check/f9fix/no-unload-guard/kernel_f9fix_proof.rs` is the copy with `a != c.ctl` removed. It gives 348 verified, 0 errors. So no safety property proved here rests on "c is never unloaded"; the guard serves L-7 (argued in OPEN-2, not run).
- **Does BR-0's proof rest on G-CHANGE?** `report-check/f9fix/plant-G-CHANGE/kernel_f9fix_proof.rs` makes Barrier take its receipt from any Change entry of the dedup index, which is 4.10's plant for G-CHANGE. Only the planted step and its inv and binv proofs changed. It gives 347 verified, 1 error, at `lemma_c_barrier`, the BR-0 step for Barrier. SC-5(b), BR-1 with 4.5's meaning and everything else still verify. The counterexample run for this reading is the old change run in `kernel_full_witness.rs` (br0 false at its state 83). That run was made on a Barrier that also checked the change number inside the view, so it is the same reading with one more check.

## Nothing else changed: the four main files

The sha256 sums of `kernel/kernel_core_proof.rs`, `kernel_full_proof.rs`, `kernel_full_clockfree.rs` and `kernel_full_witness.rs` were taken before any work (`sha256-main-before.txt`) and after the batch (`out/sha256-main-after.txt`), and they are identical. The batch reran all four: 76, 323, 323 and 654 verified, 0 errors.

## Every run

Each run went through `run.sh`, which runs `timeout 1200 verus --no-cheating --num-threads 6 [args] FILE` after `source ~/.local/opt/temper-build-env.sh`. Each line below is copied from `runs.log` and gives the UTC start, the command, the result line and the time. The development runs are listed too, failed ones included. The final batch is `report-check/f9fix/run_batch.sh`; its outputs are in `report-check/f9fix/out/`.

**The final batch** (`report-check/f9fix/run_batch.sh`, one run at a time, on the final files; checksums in `out/sha256-batch.txt`):

| Check | Command (through `run.sh`) | Result line | Time |
|---|---|---|---|
| repaired proof | `./run.sh kernel/kernel_f9fix_proof.rs` | verification results:: 348 verified, 0 errors | 68.1 s |
| its clock-free copy | `./run.sh kernel/kernel_f9fix_clockfree.rs` | verification results:: 348 verified, 0 errors | 64.5 s |
| its witness (proof and witness obligations: 348 + 356) | `./run.sh kernel/kernel_f9fix_witness.rs` | verification results:: 704 verified, 0 errors | 155.4 s |
| repaired proof, Z3 seed 13 | `./run.sh kernel/kernel_f9fix_proof.rs --smt-option smt.random_seed=13` | verification results:: 348 verified, 0 errors | 56.4 s |
| repaired proof, `--rlimit 2` | `./run.sh kernel/kernel_f9fix_proof.rs --rlimit 2` | verification results:: 348 verified, 0 errors | 65.0 s |
| main: core proof | `./run.sh kernel/kernel_core_proof.rs` | verification results:: 76 verified, 0 errors | 8.1 s |
| main: full proof | `./run.sh kernel/kernel_full_proof.rs` | verification results:: 323 verified, 0 errors | 67.0 s |
| main: full clock-free | `./run.sh kernel/kernel_full_clockfree.rs` | verification results:: 323 verified, 0 errors | 56.5 s |
| main: full witness | `./run.sh kernel/kernel_full_witness.rs` | verification results:: 654 verified, 0 errors | 189.7 s |

The two extra checks, run alone: `./run.sh report-check/f9fix/no-unload-guard/kernel_f9fix_proof.rs` gave 348 verified, 0 errors (70.4 s); `./run.sh report-check/f9fix/plant-G-CHANGE/kernel_f9fix_proof.rs` gave 347 verified, 1 errors (82.4 s), with the error in `lemma_c_barrier`. The witness obligations alone (`./run.sh kernel/kernel_f9fix_witness.rs --verify-root`) last gave 356 verified, 0 errors (129.9 s).

**Every line `runs.log` holds for this work**, in order, development runs and failed ones included (`out/runs-table.md`, made by `report-check/f9fix/runs_table.py`). `run.sh` writes each command as `timeout 1200 verus --no-cheating --num-threads 6 [extra args] FILE`.

| UTC start | command | result line | time |
|---|---|---|---|
| 2026-11-01T23:22:35Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs` | no verification result line (exit 1, 7 error lines: error[E0308]: mismatched types) | 2.1 s |
| 2026-11-01T23:22:43Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs` | verification results:: 325 verified, 0 errors | 56.7 s |
| 2026-11-01T23:26:10Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs` | no verification result line (exit 1, 2 error lines: error: could not automatically infer triggers for this quantifier; use `#[trigger]` annotations to manually mark trigger) | 13.5 s |
| 2026-11-01T23:26:32Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs` | no verification result line (exit 1, 2 error lines: error: could not automatically infer triggers for this quantifier; use `#[trigger]` annotations to manually mark trigger) | 11.9 s |
| 2026-11-01T23:26:56Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs` | verification results:: 348 verified, 0 errors | 66.8 s |
| 2026-11-01T23:28:16Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs` | verification results:: 348 verified, 0 errors | 68.1 s |
| 2026-11-01T23:34:09Z | `timeout 1200 verus --no-cheating --num-threads 6 --verify-root kernel/kernel_f9fix_witness.rs` | verification results:: 316 verified, 2 errors (partial verification with `--verify-*`) | 145.5 s |
| 2026-11-01T23:37:07Z | `timeout 1200 verus --no-cheating --num-threads 6 --verify-root kernel/kernel_f9fix_witness.rs` | verification results:: 320 verified, 0 errors (partial verification with `--verify-*`) | 139.2 s |
| 2026-11-01T23:43:00Z | `timeout 1200 verus --no-cheating --num-threads 6 --verify-root kernel/kernel_f9fix_witness.rs` | no verification result line (exit 1, 10 error lines: error[E0428]: the name `xfacts_14` is defined multiple times) | 2.0 s |
| 2026-11-01T23:43:28Z | `timeout 1200 verus --no-cheating --num-threads 6 --verify-root kernel/kernel_f9fix_witness.rs` | no verification result line (exit 1, 2 error lines: error: could not automatically infer triggers for this quantifier; use `#[trigger]` annotations to manually mark trigger) | 5.7 s |
| 2026-11-01T23:43:39Z | `timeout 1200 verus --no-cheating --num-threads 6 --verify-root kernel/kernel_f9fix_witness.rs` | verification results:: 355 verified, 1 errors (partial verification with `--verify-*`) | 139.4 s |
| 2026-11-01T23:46:06Z | `timeout 1200 verus --no-cheating --num-threads 6 --verify-root kernel/kernel_f9fix_witness.rs` | verification results:: 356 verified, 0 errors (partial verification with `--verify-*`) | 129.9 s |
| 2026-11-01T23:49:41Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs` | verification results:: 348 verified, 0 errors | 68.1 s |
| 2026-11-01T23:49:58Z | `timeout 1200 verus --no-cheating --num-threads 6 report-check/f9fix/no-unload-guard/kernel_f9fix_proof.rs` | verification results:: 348 verified, 0 errors | 70.4 s |
| 2026-11-01T23:50:49Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_clockfree.rs` | verification results:: 348 verified, 0 errors | 64.5 s |
| 2026-11-01T23:51:34Z | `timeout 1200 verus --no-cheating --num-threads 6 report-check/f9fix/plant-G-CHANGE/kernel_f9fix_proof.rs` | verification results:: 347 verified, 1 errors | 82.4 s |
| 2026-11-01T23:51:53Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_witness.rs` | verification results:: 704 verified, 0 errors | 155.4 s |
| 2026-11-01T23:54:29Z | `timeout 1200 verus --no-cheating --num-threads 6 --smt-option smt.random_seed=13 kernel/kernel_f9fix_proof.rs` | verification results:: 348 verified, 0 errors | 56.4 s |
| 2026-11-01T23:55:25Z | `timeout 1200 verus --no-cheating --num-threads 6 --rlimit 2 kernel/kernel_f9fix_proof.rs` | verification results:: 348 verified, 0 errors | 65.0 s |
| 2026-11-01T23:56:30Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_core_proof.rs` | verification results:: 76 verified, 0 errors | 8.1 s |
| 2026-11-01T23:56:38Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_full_proof.rs` | verification results:: 323 verified, 0 errors | 67.0 s |
| 2026-11-01T23:57:45Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_full_clockfree.rs` | verification results:: 323 verified, 0 errors | 56.5 s |
| 2026-11-01T23:58:42Z | `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_full_witness.rs` | verification results:: 654 verified, 0 errors | 189.7 s |

One call ran Verus outside `run.sh` by mistake: `timeout 1200 verus --no-cheating --num-threads 6 kernel/kernel_f9fix_proof.rs --verify-function lemma_named_sub`. It stopped at argument parsing ("`--verify-function` option requires `--verify-only-module` or `--verify-root`"), verified nothing, and is not in `runs.log`.

No model check was run, so `kernel-model/small/run.sh` was not used.

## Not proved here, and notes

- **Liveness.** L-7 is neither proved nor checked. The window run shows only that the barrier step is enabled on one run.
- **The rest is unchanged.** Everything `kernel_full_proof.rs` lists as unproved, apart from BR-0 and BR-1 with 3.8's answeredSeq, is still unproved: U-2, the literal claim rule (F10), M-3 as stated (F7), S-2(d)'s second clause, BR-2, the ghost-send properties, second values of 2.2, and the rest. The plants, mutants and Z3 seed sweeps that REPORT.md cites were run on `kernel_full_proof.rs`. On this copy, only seed 13, `--rlimit 2` and the two checks above were run (see the table).
- **Notes for the protocol.**
  - Nothing in the repair needs to change. The proof needed one fact the text already states, a client record's fp names its op (3.2). 4.1 relies on it ("which is the record's, since the fingerprints match"), and 4.10 could name it as part of G-FP.
  - F9's run also had a route that "c is never unloaded" does not close: Sync reloads c from the snapshot. `changes` closes it. Section 9's line for "c is never unloaded" gives L-7 as its only reason, which is right.
  - BR-0 as restated is proved in a step form. The model's answers carry no seq, so "one seq" is read as "the same step".
- **SPEC.** There is no SPEC note. S-POLICY-04 and S-CLUSTER-01 ask that a change is answered only once every node that may commit or answer under it has adopted it or lost its lease. The repair works below that level and keeps it. SPEC says nothing about unloading the control actor; S-CLUSTER-06 loads an actor on a request or when it is due.

## Files

- `kernel/kernel_f9fix_proof.rs`: the proof with the repair.
- `kernel/kernel_f9fix_clockfree.rs`: its clock-free copy, made by `report-check/f9fix/make_clockfree.py`.
- `kernel/kernel_f9fix_witness.rs`: the witness, with the blocked change run (`brun_ok`) and the window run (`fwrun_ok`).
- `report-check/f9fix/`:
  - `run_batch.sh` (the final batch), `make_clockfree.py` and `runs_table.py`;
  - `no-unload-guard/` and `plant-G-CHANGE/` (the two extra checks);
  - `sha256-main-before.txt`;
  - `out/` (every output of the batch and of the extra checks, `batch.log`, `sha256-batch.txt`, `sha256-main-after.txt`, and the last development witness output).
