# The second independent plant round

10 November 2026. This is the round `docs/MODELS.md`'s row C-11 says is still owed: plants on the `on-host` models and on the models beside the kernel's that MODELS.md marks "(new)", by agents that wrote none of them. Until now each new model's rules had been taken out only by its own author (`races`). `../plant-round/` is the first such round, on 8 November, on `on-host/log`, `on-host/timers` and `barrier-on-host`; this one follows its form.

Each plant is chosen by reading the model's README, RESULTS, source and the SPEC rows it covers, and aims at what those rows promise, not only at the rules the author lists. Each is one of five kinds: a rule taken out, a guard weakened, two steps reordered, a message dropped, a bound lifted. `plants.py` holds the harness and `plants/<model>.py` each plant as its exact edit to a scratch copy of `models/kernel/stateright`, so no model's folder changes. No model was changed by this round; what it found goes to the lead.

**How to read the tables.** A number after a property is the length of the shortest run that breaks it: the full search finds which properties fail, and each one that fails is searched again with the `small` crate's shortest-run search (`--stop=`), since Stateright's own search does not always print a shortest run. "NOT CAUGHT" means a complete search with every property holding. A stopped search or a memory cap is no result, and none is counted as a catch or a miss. A control is the model with no plant, at the size its plants use; a control with a bound lifted is "lift a bound" on the model as it stands.

**What ran.** Every run below ran on a workspace, never on the laptop, through `ws-run` (its run slots), with an address-space cap (`ulimit -v`, since `systemd-run` has no user bus there), one search thread and a 20-minute limit per search. Each section names its workspace, time and commit.

## In short

(written once every batch is in)

## compaction

S-LOG-10 (an entry leaves the log only behind a durable snapshot and the columnar copy, readable for the window, compaction on a load or a wake-up) and S-COMMIT-03's shared window. workspace-temper-v2-9, 10 November, 02:51 to 02:53 UTC, the first fourteen at `08c45d4c7` and the last two at `61c7ebda0` (they differ only by those two plants).

| Plant | What it removes or weakens (SPEC row) | Size | Caught by (shortest steps) |
|---|---|---|---|
| `control` | nothing | `default` | holds, 1,822 states |
| `control-three-moves` | nothing | `three-moves` | holds, 10,650 states |
| `control-bounds-lifted` | lift a bound: MAX_TIME 5, CRASHES 2, WINDOW 3 | `three-moves` | holds, 55,245 states |
| `compact-behind-the-copy-on-its-way` | guard weakened: compaction counts a columnar copy still being written as held (SPEC's planted defect for S-LOG-10) | `default` | `the_columnar_copy_holds_what_left_the_log` (7) |
| `compact-behind-the-snapshot-on-its-way` | guard weakened: compaction counts a snapshot still being written as durable (S-LOG-10) | `default` | `every_confirmed_move_reads_from_the_log_or_a_snapshot` (7) |
| `columnar-copy-counts-at-its-start` | guard weakened: the copy counts as held once its write begins, and a crash leaves that (S-LOG-10, "the columnar copy holds it") | `default` | **NOT CAUGHT** (1,656 states) |
| `snapshot-index-misses-its-newest-key` | a snapshot's dedup index drops the newest key it covers (S-COMMIT-03) | `default` | `a_repeat_in_the_window_gets_its_first_receipt` (4) |
| `history-window-one-tick-short` | bound: compaction takes an entry one tick before its window ends (S-LOG-10, S-READ-05) | `default` | `a_move_in_the_window_reads_from_the_log` (8) |
| `dedup-keeps-keys-past-the-window` | bound lifted: dedup answers a repeat from its first receipt past the window (S-COMMIT-03) | `default` | **NOT CAUGHT** (1,822 states) |
| `wake-up-cleared-when-nothing-to-take` | the author's early draft, put back: a wake-up that finds nothing yet clears itself (S-LOG-10, S-WORK-01) | `default` | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `crash-loses-the-wake-up` | message dropped: a crash loses the wake-up (S-WORK-01) | `default` | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `wake-up-set-behind-the-newest-entry` | reorder: each commit moves the wake-up to its own entry, not the oldest | `three-moves` | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `next-wake-up-skips-the-oldest-left` | reorder: after a wake-up the next is set for the entry after the oldest left | `three-moves` | `at_rest_nothing_outlasts_the_window_in_the_log` (10) |
| `next-wake-up-set-from-before-the-compaction` | reorder: the next wake-up is set from where compaction started, not where it ended | `three-moves` | NOT CAUGHT, explained (10,832 states) |
| `a-wake-up-never-fires-a-load-does` | step taken out: no wake-up fires, only loads compact (S-LOG-10, B-07) | `default` | `at_rest_nothing_outlasts_the_window_in_the_log` (8) |
| `a-load-never-compacts` | step taken out: a load does not compact, only a wake-up does (S-LOG-10) | `default` | **NOT CAUGHT** (1,822 states) |

**Findings.**

- **C-1. What the columnar copy durably holds has no ghost.** `columnar-copy-counts-at-its-start` lets a host count the copy as held from the moment its write starts; a crash then loses the write, and compaction takes entries the copy never got. `the_columnar_copy_holds_what_left_the_log` reads `columnar_to`, which is the host's own belief, so it holds. The snapshot has what the copy lacks: with `what_is_durable_is_what_a_crash_leaves` out, a crash puts `snapshot_to` back to what was stored, so the loss shows. SPEC's planted defect for S-LOG-10 is "let compaction drop log entries before the columnar copy confirms it holds them", and "confirms" is exactly what this model cannot tell from believes. The model needs a ghost `columnar_sealed_to`, set only by `FinishColumnar` and kept across a crash, read by `the_columnar_copy_holds_what_left_the_log` in place of `columnar_to`, and a rule for the copy like the snapshot's.
- **C-2. "Past the window a repeat is new" is not read.** `dedup-keeps-keys-past-the-window` answers a repeat from its first receipt forever, and nothing fails. The witness `a_repeat_past_the_window_is_new` is reached, but it reads no repeat: it is true once any entry is older than the window. MODELS.md's S-COMMIT-03 row cites "past the window a repeat is new (`compaction`'s ... witnesses)". S-COMMIT-03: "compaction keeps that index for the one 30-day window dedup shares with history reads (S-LOG-10), after which a repeat is treated as new". The model guards one side of the shared window (`one_window_for_dedup_and_history` keeps dedup from being shorter) and not the other. It needs `Repeat` enabled past the window and a property that a repeat past the window is not answered from the index (or, if Sesh reads "may apply again" as allowed rather than promised, a witness that such a repeat is taken as new, so the witness's name is true).
- **C-3. The load half of "compaction runs when an actor next loads, or by a wake-up" is unguarded.** `a-load-never-compacts` changes nothing a property reads, because `at_rest_nothing_outlasts_the_window_in_the_log` leaves loads out of what "at rest" waits for, so the wake-up alone keeps it. That is sound for an idle actor. It means a host that never compacts on a load passes; for a busy actor whose wake-up is late or lost, nothing bounds the log. If SPEC means the load trigger as a promise, the model needs a property such as "after a load, no entry both guards allow to go is still in the log". If it is only a cost, nothing is owed. For the lead to decide.
- `next-wake-up-set-from-before-the-compaction` is explained: it can only set the next wake-up for an entry at or before the oldest left, so the wake-up comes early and finds nothing more; an early wake-up costs a wake-up, not a promise. Its sibling `next-wake-up-skips-the-oldest-left`, which sets it late, is caught.

## How to run it

On a workspace, from a checkout of this branch:

```sh
ws-run bash -c 'ulimit -v 12000000; MEM_GB=10 python3 -I models/kernel/stateright/plant-round-2/plants.py <model> [plant ...]' plants
```

The trailing word `plants` makes `ws-run` skip the build-output seed and the compile cache. Each plant's whole printout is in `~/.local/state/plant-round-2/out/<model>/` on the workspace.
