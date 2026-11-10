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

## board

S-VERIFY-02, S-EVOLVE-03 and S-EVOLVE-10 on one node, S-CLUSTER-02's start and S-CLUSTER-01's one-node form: the pointer, the row handlers read on `ctx.board()`, the drain, an older life, the answer. The README's findings F-1 to F-4 are the author's and are not counted again. workspace-temper-v2-3, 10 November, 02:56 to 03:00 UTC, at `938ec8d04` (this branch's `61c7ebda0` plus `plants/board.py`). Each search on one thread, but `control-two-asks` and the two-deploys plant on four.

| Plant | What it removes or weakens (SPEC row) | Size | Caught by (shortest steps) |
|---|---|---|---|
| `control` | nothing | `default` | holds, 7,699 states |
| `control-restart` | nothing | `restart` | holds, 22,471 states |
| `control-two-from-one-base` | nothing | `two-from-one-base` | holds, 24,274 states; the 4 witnesses the author's RESULTS lists as not reached there (it has no moves) are not reached |
| `control-two-actors` | nothing, at a size the model has and no check runs | `two-actors` | holds, 10,369 states |
| `control-two-asks` | nothing | `two-asks` | holds, 977,774 states |
| `control-bounds-lifted-work` | lift a bound: two actors, two reads | `default` ACTORS=2 READS=2 | holds, 382,301 states |
| `control-bounds-lifted-restarts` | lift a bound: two restarts, no plant | `restart` RESTARTS=2 | **fails with no plant:** `a_position_never_goes_back_along_an_actors_log` (30), `no_move_lands_under_old_rules_after_the_answer` (32). The model's, not the protocol's: finding B-1 |
| `a-move-takes-its-bundle-at-landing` | reorder: the position read at the start, the bundle at landing (S-EVOLVE-10) | `default` | `each_move_runs_under_what_the_pointer_named` (22) |
| `drain-counts-only-moves` | rule narrowed: the drain skips open reads (S-CLUSTER-01, S-POLICY-04) | `default` | `a_read_after_the_answer_is_under_the_new_rules` (24) |
| `drain-ends-once-a-write-has-landed` | guard weakened: a handler leaves the drain once its write lands, before its reply (S-CLUSTER-01) | `default` | `a_read_after_the_answer_is_under_the_new_rules` (24) |
| `drain-ends-at-the-reply-before-the-write-lands` | guard weakened: the drain takes a reply as the end with the write still on its way ("can still land") | `default` | `no_move_lands_under_old_rules_after_the_answer` (25), `a_read_after_the_answer_is_under_the_new_rules` (26) |
| `answer-once-adopted-not-once-drained` | guard weakened: answered at adoption, before the drain passes (S-CLUSTER-01, S-EVOLVE-03) | `default` | `no_move_lands_under_old_rules_after_the_answer` (23), `a_read_after_the_answer_is_under_the_new_rules` (23) |
| `a-deploys-signal-to-its-node-is-lost` | message dropped: the deploy handler's word to its node (S-EVOLVE-03) | `default` | `the_row_catches_up_with_no_one_asking` (18) |
| `restart-loses-the-older-lifes-owner-records` | message dropped: a restart forgets which actors the old life held (S-CLUSTER-01's default) | `restart` | `no_move_lands_under_old_rules_after_the_answer` (27) |
| `the-older-life-settles-at-a-claim-before-its-snapshot` | guard weakened: the old life's actor counts as settled once claimed, before its first snapshot | `restart` | `no_move_lands_under_old_rules_after_the_answer` (30) |
| `a-handler-starts-before-its-actors-first-snapshot` | guard weakened: a handler starts on a claimed actor before its first snapshot (section 0, S-CLUSTER-02) | `restart` | `a_position_never_goes_back_along_an_actors_log` (27) |
| `a-restart-keeps-the-older-lifes-row` | step taken out: the new life serves the old row without reading the pointer (S-CLUSTER-02) | `restart` | `the_row_catches_up_with_no_one_asking` (20) |
| `writes-land-out-of-their-handlers-order` | reorder: an actor's writes land in any order (S-VERIFY-02) | `default` | `a_position_never_goes_back_along_an_actors_log` (24) |
| `the-control-actor-serves-before-its-snapshot` | guard weakened: the control actor serves before its first snapshot (section 0, S-VERIFY-02) | `restart` | `the_pointer_moves_only_from_its_parent` (11), `the_row_catches_up_with_no_one_asking` (20) |
| `a-move-replies-before-its-write-lands` | rule taken out: a reply before its write lands (S-LOG-02) | `restart` | NOT CAUGHT, explained (28,048 states) |
| `the-node-takes-a-signal-while-an-ask-is-out` | guard weakened: with an ask out, the turn still takes a signal (S-EVOLVE-03) | `default` | NOT CAUGHT, explained (7,836 states) |
| `the-node-takes-a-signal-while-an-ask-is-out-two-deploys` | the same | `two-deploys` | NOT CAUGHT, explained (202,245 states) |
| `starts-wait-while-a-deploy-is-unanswered` | step added: no handler starts from a deploy's landing to its answer, a freeze (S-EVOLVE-03, S-VERIFY-02) | `default` | **NOT CAUGHT** (5,922 states) |
| `variant-window-across-lives-restart` | not a plant: section 0's restore window kept across lives (B-1) | `restart` | holds, 22,899 states |
| `variant-window-across-lives-two-restarts` | the same, at two restarts | `restart` RESTARTS=2 | holds, 125,867 states, every witness reached |
| `variant-window-across-lives-two-restarts-without-the-window` | the same, with `a_restore_stops_at_the_first_snapshot` out | `restart` RESTARTS=2 | 4 properties fail (13 to 31), so the variant still needs the rule |

**Findings.**

- **B-1. Past one restart the model reports failures the host can't have.** With RESTARTS=2 and no plant, two properties fail. Life 0 leaves a write on the wire; life 1 stores its first snapshot of that actor; a second restart clears the per-life `Actor::snapshot` flag, so `LateLands` lands life 0's write in life 2. On section 0's host the restore takes the newest area that holds a snapshot, life 1's, so life 0's file is in no later restore. The variant in `plants/board.py` keeps, per actor and for the control actor, the newest life whose first snapshot is stored, and tags each late write with its life; it holds at two restarts with every witness reached, and still fails without the author's restore rule. So the fault is the model's bookkeeping, on the side of too many runs, not too few: nothing it holds is weakened, but a chain of two failures can't be checked with it, the same reach the barrier review found missing in `barrier-on-host`. The model needs that per-actor fact in place of the flag. In the same code, `Restart` with no tail overwrites `control.late` with `None`, which drops an older life's late control entry.
- **B-2. "No gap" has no property.** S-EVOLVE-03: the barrier "stops no new move", and "reads and moves continue across the deploy with no gap"; S-VERIFY-02: the app "serves its old hash with no gap while admission runs and across the flip". A freeze, with no handler allowed to start from a deploy's landing to its answer, passes every property and keeps every witness: `a_move_commits_while_a_deploy_waits_for_its_answer` is reached by a move that started before the landing. The model needs a property that while a deploy is unanswered, `Start` stays enabled on any actor with its first snapshot stored, a row and budget left (read through `next_state`, as `at_rest` is), or at the least a witness that a handler starts after a deploy landed and before its answer.
- `a-move-replies-before-its-write-lands` is explained: the handler leaves `open` at the reply and its write never lands, so nothing under old rules lands after the answer. "A reply only once its write is durable" is S-LOG-02, which `node-core`'s `every_ok_reply_is_durable` holds; the drain's half of the same mistake is caught (`drain-ends-at-the-reply-before-the-write-lands`).
- `the-node-takes-a-signal-while-an-ask-is-out`, at both sizes, is explained: each ask keeps its own `from_before_a_hearing` (the F-2 fix), so what was heard wanted is kept, and taking turns while an ask is out is safe. It is the guard F-2 made unnecessary.

Not run: the ties, `races`, any plant at `two-asks`, and plants at two restarts on the variant.

## How to run it

On a workspace, from a checkout of this branch:

```sh
ws-run bash -c 'ulimit -v 12000000; MEM_GB=10 python3 -I models/kernel/stateright/plant-round-2/plants.py <model> [plant ...]' plants
```

The trailing word `plants` makes `ws-run` skip the build-output seed and the compile cache. Each plant's whole printout is in `~/.local/state/plant-round-2/out/<model>/` on the workspace.
