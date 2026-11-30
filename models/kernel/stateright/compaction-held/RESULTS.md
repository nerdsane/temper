# Results of the compaction-held model

> The first `compaction`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `compaction` or `../compaction`, it means that copy as it stood at main `12d937200`.

10 November 2026, one thread for each search, under a 10G address-space cap, by plain ssh since every run slot in the pool was taken. The searches and races ran on workspace temper-v2-10 at `0d1207904`, and the plants on temper-v2-4 at `1a7858ecf`, which has the same model source. The seconds are only a guide: both machines were shared, at loads of 30 to 50 on 16 cores. Every search below ran to its end. "holds" means the search finished with the property holding at that size; nothing here is a proof. `checks/79-models-of-the-rest` pins each word and each state count of the three check rows: `default`, `three-moves` and `races`.

## Searches

| Arguments | States | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---|---|
| `--size=default` | 23,678 | 18 | 0.3 | 7 hold | none |
| `--size=three-moves` | 598,322 | 20 | 11.6 | 7 hold | none |
| `--size=three-moves --set MAX_TIME=5 --set CRASHES=2 --set WINDOW=3` | 4,164,153 | 23 | 42.5 | 7 hold | none |

`../compaction` has 1,822 and 10,650 states at the first two. The rise is the repeat past the window, which commits again and so runs on through compaction, and the load, a step even when it takes nothing.

## Each rule taken out

`races`, each the shortest run, one thread, at `default`.

| Rule | What fails | Steps | States searched |
|---|---|---:|---:|
| `compact_behind_a_durable_snapshot` | `every_confirmed_move_reads_from_the_log_or_a_snapshot` | 6 | 864 |
| `compact_behind_the_columnar_copy` | `the_columnar_copy_holds_what_left_the_log` | 6 | 835 |
| `an_entry_stays_for_its_window` | `a_move_in_the_window_reads_from_the_log` | 7 | 1,965 |
| `a_snapshot_keeps_the_dedup_index` | `a_repeat_in_the_window_gets_its_first_receipt` | 4 | 174 |
| `one_window_for_dedup_and_history` | `a_repeat_in_the_window_gets_its_first_receipt` | 3 | 52 |
| `what_is_durable_is_what_a_crash_leaves` | `every_confirmed_move_reads_from_the_log_or_a_snapshot` | 7 | 2,206 |
| `a_wake_up_behind_the_oldest_entry` | `at_rest_nothing_outlasts_the_window_in_the_log` | 8 | 3,001 |
| `what_is_sealed_is_what_a_crash_leaves` (new) | `the_columnar_copy_holds_what_left_the_log` | 7 | 1,718 |
| `past_the_window_a_repeat_is_new` (new) | `a_repeat_past_the_window_is_treated_as_new` | 4 | 129 |
| `a_load_compacts` (new) | `a_load_compacts_what_may_go` | 8 | 3,146 |

10 rules taken out, 0 not as required.

## The second plant round's plants

`plants.py`, each plant on a scratch copy of this folder and `../small`, one thread. A full search finds what fails, and each failing property is searched again for its shortest run, which is the run shown. The round's results on `../compaction` are in `../plant-round-2/RESULTS.md`.

| Plant | Size | Round, on `../compaction` | Here (shortest steps) |
|---|---|---|---|
| `control` | `default` | holds, 1,822 | holds, 23,678 states |
| `control-three-moves` | `three-moves` | holds, 10,650 | holds, 598,322 states |
| `control-bounds-lifted` | `three-moves` MAX_TIME 5, CRASHES 2, WINDOW 3 | holds, 55,245 | holds, 4,164,153 states |
| `compact-behind-the-copy-on-its-way` | `default` | caught (7) | `the_columnar_copy_holds_what_left_the_log` (7) |
| `compact-behind-the-snapshot-on-its-way` | `default` | caught (7) | `every_confirmed_move_reads_from_the_log_or_a_snapshot` (7) |
| `columnar-copy-counts-at-its-start` (C-1) | `default` | **NOT CAUGHT** | `the_columnar_copy_holds_what_left_the_log` (7) |
| `snapshot-index-misses-its-newest-key` | `default` | caught (4) | `a_repeat_in_the_window_gets_its_first_receipt` (4) |
| `history-window-one-tick-short` | `default` | caught (8) | `a_move_in_the_window_reads_from_the_log` (8) |
| `dedup-keeps-keys-past-the-window` (C-2) | `default` | **NOT CAUGHT** | `a_repeat_past_the_window_is_treated_as_new` (4); the witness `a_repeat_past_the_window_is_new` goes unreached, as it should |
| `wake-up-cleared-when-nothing-to-take` | `default` | caught (9) | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `crash-loses-the-wake-up` | `default` | caught (9) | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `wake-up-set-behind-the-newest-entry` | `three-moves` | caught (9) | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `next-wake-up-skips-the-oldest-left` | `three-moves` | caught (10) | `at_rest_nothing_outlasts_the_window_in_the_log` (10) |
| `next-wake-up-set-from-before-the-compaction` | `three-moves` | not caught, explained | not caught, 654,294 states: as the round explained, it can only set the wake-up early, which costs a wake-up and no promise |
| `a-wake-up-never-fires-a-load-does` | `default` | caught (8) | `at_rest_nothing_outlasts_the_window_in_the_log` (8) |
| `a-load-never-compacts` (C-3) | `default` | **NOT CAUGHT** | `a_load_compacts_what_may_go` (8); the witness `a_load_compacts` goes unreached |
| `snapshot-counts-at-its-start` (not the round's) | `default` | on `../compaction`: only `a_repeat_in_the_window_gets_its_first_receipt` fails, and `every_confirmed_move_reads_from_the_log_or_a_snapshot` holds (4,522 states) | `every_confirmed_move_reads_from_the_log_or_a_snapshot` (7), `a_repeat_in_the_window_gets_its_first_receipt` (3) |

Each plant the round caught is caught here by the same property in the same number of steps. The three it didn't catch are caught, each by the property its finding asked for.

The shortest runs:

- **C-1**, `columnar-copy-counts-at-its-start`: Commit(0), Tick, Tick, BeginSnapshot, FinishSnapshot, BeginColumnar, CompactOnAWakeUp. The holder counts the copy at its start, and the wake-up takes entry 0 with the copy not yet sealed. No crash is needed: compaction ahead of the seal is the planted defect SPEC names for S-LOG-10.
- **C-2**, `dedup-keeps-keys-past-the-window`: Commit(0), Tick, Tick, Repeat(0). Two ticks past its commit, a repeat is answered from its first receipt.
- **C-3**, `a-load-never-compacts`: Commit(0), Tick, Tick, BeginSnapshot, FinishSnapshot, BeginColumnar, FinishColumnar, Load. Entry 0 is past its window, under the stored snapshot and in the sealed copy, and the load leaves it.
- `snapshot-counts-at-its-start`: Commit(0), Tick, Tick, BeginSnapshot, BeginColumnar, FinishColumnar, CompactOnAWakeUp; and for dedup, Commit(0), BeginSnapshot, Repeat(0).
- The others' runs are each plant's output file on the workspace (`~/.local/state/held-plants/compaction-held/out/`), and the round's caught runs are the same length.

## Not run

Any size larger than the lifted bounds above, a second actor, and anything against code, since nothing on `main` compacts.

## Plant round 3 (10 November): CR3-1, a snapshot or copy known only by the position it names

An independent round's plants `a-snapshot-names-the-length-at-its-finish` and `the-copy-names-the-length-at-its-seal` (`plants-round-3.py`, `RESULTS-round-3.md`) have the stored snapshot, or the sealed copy, name the log's length at its finish while it folded what it read at its start. Neither is caught at `default` or `three-moves`, and neither changes the reachable states (23,678 and 598,322): nothing here keeps what a write read when it began, so a snapshot or copy that names more than it holds is the same state as one begun later. S-LOG-10 lets an entry go only once a durable snapshot covers its position and the columnar copy holds it, and section 4 has each name the position it reflects. Proposed: a ghost of what each write read at its start, kept to its finish and cleared by a crash, and properties `a_stored_snapshot_holds_what_it_names` and `the_sealed_copy_holds_what_it_names`. With them in, the control holds with its own state counts and each plant is caught (RESULTS-round-3.md, run 2). Not in the model yet: changing `src/` is C-11's new-beside-old question for the lead and Sesh.

## Plant round 3's misses, closed (models-round4, 10 November)

CR3-1's ghosts and its two properties, `a_stored_snapshot_holds_what_it_names` and `the_sealed_copy_holds_what_it_names`, are in the model now (README, "From the third plant round"). Runs on workspace-temper-v2-10 through `run/ws-run` (a run slot), at the sources of `work/models-round4` da94b5b1e:

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 23,678 | 9 hold | none |
| `three-moves` | 598,322 | 9 hold | none |
| `three-moves --set MAX_TIME=5 --set CRASHES=2 --set WINDOW=3` (the own plants' `control-bounds-lifted`) | 4,164,153 | 9 hold | none |

The counts are those before: the ghosts add no state. `races`: 10 races, each as required.

Plant round 3's eleven plants, rerun by its own harness: each caught as `RESULTS-round-3.md` has it, and its two misses now caught at both sizes in 4 steps, `a-snapshot-names-the-length-at-its-finish` by `a_stored_snapshot_holds_what_it_names` and `the-copy-names-the-length-at-its-seal` by `the_sealed_copy_holds_what_it_names`. This model's own 17 plants (`plants.py`), rerun: each comes to what the table above records, `next-wake-up-set-from-before-the-compaction` still not caught, as explained.
