# Results of the upload-held model

> The first `upload`, which this copy began beside, was retired on 13 November (decision 204 (b)): it modelled the sweep from before decision 164 (f). Where this file names `upload` or `../upload`, it means that copy as it stood at main `12d937200`.

10 November 2026, one thread for each search, under a 10G address-space cap, by plain ssh since every run slot in the pool was taken. The searches, races and shortest runs ran on workspace temper-v2-10 at `0d1207904`, and the plants on temper-v2-4 at `af2f8242e`, which has the same model source. Every search below ran to its end. "holds" means the search finished with the property holding at that size; nothing here is a proof. `checks/79-models-of-the-rest` pins each word and each state count of the four check rows.

## Which sweep holds the promise

S-READ-08 promises that a committed upload's bytes are never lost: they stay readable where they stand until the holder moves them to their name. `../upload`'s F-1 showed that a sweep reading nothing can take them when the move to the name hasn't run for a whole window. Here are both answers to it, at the same bounds (`WINDOW 2, DEADLINE 1, MAX_TIME 4, UPLOADS 2, HASHES 2, RECORDS 1, FAILURES 1, HOLDS 1`):

| Sweep | Size | States | `a_committed_uploads_bytes_are_never_swept` |
|---|---|---:|---|
| **As built**: asks each object's actor, keeps what a committed move names or what an actor that doesn't answer holds | `default` | 45,162 | **holds** |
| As built, at two records | `two-records` | 249,588 | holds |
| As built, at three uploads | `three-uploads` | 272,018 | holds |
| As built, without `an_up_actor_moves_its_bytes_inside_the_window` | `default`; `two-records` | 47,754; 267,780 | holds; holds |
| **Sesh's pause**, decision 157 item 21 (a) | `pause` | 50,462 | **FAILS** in 6 steps |
| Sesh's pause, a failure and no hold | `pause` HOLDS 0 | 14,946 | FAILS in 7 steps |
| Sesh's pause, a hold and no failure | `pause` FAILURES 0 | 15,526 | FAILS in 6 steps |
| Sesh's pause, no failure and no hold | `pause` FAILURES 0, HOLDS 0 | 4,082 | holds |
| The pause, also while held, and a window past each end | `pause-and-a-window` | 103,552 | holds |

So **the sweep as built holds the promise, and Sesh's pause, as SPEC words it, does not.** Each pause failure also fails `at_rest_every_committed_upload_stands_under_its_name`, since the bytes it took can never reach their name. The pause fails in two ways, each a shortest run:

1. **A hold.** Upload { record: 0, hash: 0, key: 0 }, CommitTheMove(0), Tick, Hold, Tick, Sweep. S-EVOLVE-15's default lets an owner or the platform hold an app: moves are refused and outside work waits until the release, the move to a name among it. No actor has failed, so the pause doesn't start, and the sweep takes bytes a committed move names. If the sweep should wait under a hold as the app's other work does, the pause has to say so, and then its release has the race below.
2. **A recovery.** Upload { record: 0, hash: 0, key: 0 }, CommitTheMove(0), Tick, Fail(0), Tick, Recover(0), Sweep. The actor fails with its move to the name still to run. The sweep pauses while it is down, as Sesh chose. It comes back past the bytes' window, the pause lifts at once, and the sweep comes before the recovered actor's move to the name. The holder runs that move promptly after a recovery, but nothing in the pause orders the two.

With neither a failure nor a hold, the pause holds. It also needs `an_up_actor_moves_its_bytes_inside_the_window`: an actor that runs moves committed bytes to their name before their window ends. Without that rule, at `pause-and-a-window`, the sweep takes a healthy actor's bytes in 5 steps (the race below). The built sweep holds without it at both sizes it ran, since it asks rather than assumes.

The pause can be mended: `pause-and-a-window` pauses while any actor has failed or the app is held, and for a window after the last recovery or release, and it holds. Taking out any one of those three parts fails the promise again (the races below, 6, 6 and 7 steps). It still assumes the timing rule, and the app still has to learn that an actor has failed, which no code does across nodes yet (records, `unit-notes/files-land.md`). The built sweep needs neither. It pays one ask per object past the window, off the answer path.

This agrees with the recommendation in FOR-SESH-SHORT item 30: keep the sweep as built. The choice is Sesh's.

## Searches

| Arguments | States | Depth | Properties | Witnesses not reached |
|---|---:|---:|---|---|
| `--size=default` | 45,162 | 15 | 13 hold | none |
| `--size=two-records` | 249,588 | 15 | 13 hold | none |
| `--size=three-uploads` | 272,018 | 17 | 13 hold | none |
| `--size=two-records --set UPLOADS=3 --set MAX_TIME=5` | 16,838,336 | 19 | 13 hold | none |
| `--size=default --set FAILURES=2 --set HOLDS=2` | 130,050 | 19 | 13 hold | none |
| `--size=default --set DEADLINE=2 --set WINDOW=3 --set MAX_TIME=5` | 67,501 | 16 | 13 hold | none |
| `--size=default --set DEADLINE=2` | 57,378 | 15 | `a_commit_names_only_bytes_the_store_has` FAILS (5), and `at_rest_every_committed_upload_stands_under_its_name` (7): the deadline must be shorter than the window, as the README says | |
| `--size=pause` | 50,462 | 15 | 11 hold, 2 FAIL (above) | `a_sweep_passes_a_committed_uploads_bytes_still_unmoved`: a pause never meets such bytes |
| `--size=pause-and-a-window` | 103,552 | 15 | 13 hold | the same witness, for the same reason |

`../upload` has 6,034 states at `default`. The rise is the failure and the hold, and each unnamed object kept per actor.

## Each rule taken out

`races`, each the shortest run, one thread, at the size its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `a_move_runs_inside_its_deadline` | `default` | `a_commit_names_only_bytes_the_store_has` | 5 | 2,839 |
| `the_sweep_waits_out_the_window` | `default` | `a_commit_names_only_bytes_the_store_has` | 3 | 414 |
| `the_sweep_lists_only_the_unnamed_prefix` | `default` | `named_bytes_stay_readable` | 4 | 909 |
| `moved_only_after_the_naming_commit` | `default` | `what_stands_under_a_name_has_a_commit` | 2 | 88 |
| `a_sweep_a_window` | `default` | `at_most_one_sweep_a_window` | 7 | 12,138 |
| `served_only_when_a_commit_names_them` | `default` | `bytes_no_commit_names_are_never_read` | 2 | 94 |
| `a_read_finds_bytes_where_they_stand` | `default` | `a_committed_upload_can_be_read` | 2 | 70 |
| `different_bytes_under_one_key_conflict` | `default` | `one_key_names_one_thing` | 4 | 730 |
| `the_sweep_keeps_what_a_committed_move_names` (built) | `default` | `a_committed_uploads_bytes_are_never_swept` | 6 | 5,761 |
| `the_sweep_keeps_what_an_unanswering_actor_holds` (built) | `default` | the same | 6 | 5,754 |
| `the_sweep_pauses_while_an_actor_has_failed` (Sesh's) | `pause-and-a-window` | the same | 6 | 6,935 |
| `the_sweep_pauses_while_the_app_is_held` | `pause-and-a-window` | the same | 6 | 6,947 |
| `the_sweep_waits_a_window_past_a_recovery` | `pause-and-a-window` | the same | 7 | 16,164 |
| `an_up_actor_moves_its_bytes_inside_the_window` | `pause-and-a-window` | the same | 5 | 2,830 |

14 rules taken out, 0 not as required.

## The second plant round's plants

`plants.py`, each plant on a scratch copy of this folder and `../small`, one thread, at the sweep as built. A full search finds what fails, and each failing property is searched again for its shortest run, which is the length shown. On `../upload` every plant also failed the pinned `x_a_committed_uploads_bytes_are_never_swept`, so the round counted a plant caught only when something else failed. Here nothing is pinned failing at these sizes. The round's results on `../upload` are in `../plant-round-2/RESULTS.md`.

| Plant | Size | Round, on `../upload` | Here (shortest steps) |
|---|---|---|---|
| `control`, `control-two-records`, `control-three-uploads` | each named | only the pinned x | hold: 45,162, 249,588 and 272,018 states |
| `control-bounds-lifted` | `two-records` UPLOADS 3, MAX_TIME 5 | only x | holds, 16,838,336 states |
| `control-deadline-as-long-as-the-window` | `default` DEADLINE 2 | `a_commit_names_only_bytes_the_store_has` (5), expected | the same (5), expected; and the at-rest property (7) |
| `control-deadline-and-window-wider` | DEADLINE 2, WINDOW 3, MAX_TIME 5 | only x | holds, 67,501 states |
| `caller-claims-any-hash` (U-1) | `default` | caught (2) | `a_commit_names_only_bytes_the_store_has` (2), `a_commit_names_the_bytes_its_upload_stored` (2), the at-rest property (6) |
| `caller-claims-a-hash-the-store-has` (U-1) | `default` | caught (6), only by the sweep taking those bytes first | `a_commit_names_the_bytes_its_upload_stored` (3); also `a_commit_names_only_bytes_the_store_has` (6) and the at-rest property (9) |
| `caller-claims-a-hash-standing-under-its-name` (U-1) | `default` | **NOT CAUGHT** | `a_commit_names_the_bytes_its_upload_stored` (5) |
| `read-serves-bytes-of-a-move-on-its-way` | `default` | caught (2) | `bytes_no_commit_names_are_never_read` (2) |
| `second-upload-keeps-the-first-upload-time` | `default` | caught (6) | `a_commit_names_only_bytes_the_store_has` (6), the at-rest property (9) |
| `sweep-one-tick-early` | `default` | caught (4) | `a_commit_names_only_bytes_the_store_has` (4), the at-rest property (7) |
| `sweep-twice-in-a-window-by-one` | `default` | caught (7) | `at_most_one_sweep_a_window` (7) |
| `an-empty-sweep-counts` | `default` | not caught, explained | not caught, 151,240 states: as the round explained, it delays removal only within the once-a-window bound SPEC allows |
| `an-empty-sweep-counts-larger` | `two-records` UPLOADS 3, MAX_TIME 5 | not caught, explained | not caught, 48,383,716 states, every witness reached: explained, as above |
| `bytes-stored-after-the-commit` | `default` | caught (2) | `a_commit_names_only_bytes_the_store_has` (2) |
| `commit-past-its-deadline-by-one` | `default` | caught (5) | `a_commit_names_only_bytes_the_store_has` (5), the at-rest property (7) |
| `move-to-name-loses-the-copy` (U-2) | `default` | caught (5), only through a second commit of that hash | `no_other_step_loses_a_committed_uploads_bytes` (3); also `a_commit_names_only_bytes_the_store_has` (5) and the at-rest property (7) |
| `move-to-name-loses-the-copy-one-upload` (U-2) | `default` UPLOADS 1 | **NOT CAUGHT** (only x) | `no_other_step_loses_a_committed_uploads_bytes` (3), the at-rest property (7) |
| `a-move-to-its-name-is-never-run` (U-2) | `default` | **NOT CAUGHT** (only x) | `at_rest_every_committed_upload_stands_under_its_name` (3), `unnamed_bytes_do_not_stay_for_good` (6) |
| `a-move-to-its-name-is-never-run-larger` (U-2) | `two-records` UPLOADS 3, MAX_TIME 5 | **NOT CAUGHT** (only x) | the same two (3, 6) |
| `key-scoped-to-the-record` (U-3) | `two-records` | `one_key_names_one_thing` (4): the false alarm | this model's own scope now: no plant, and `control-two-records` holds |
| `key-scoped-to-the-app` | `two-records` | not the round's: `../upload`'s own app-wide key, planted here | `a_key_reused_on_another_actor_is_a_different_write` (4) |

"The at-rest property" is `at_rest_every_committed_upload_stands_under_its_name`. Each plant the round caught is caught here by the same property in the same number of steps, but `key-scoped-to-the-record`, whose catch was the false alarm U-3, and the ones the round could not tell from F-1 are each caught by the property U-1 or U-2 asked for.

The shortest runs for the findings:

- **U-1**, `caller-claims-a-hash-standing-under-its-name`: Upload { record: 0, hash: 0, key: 0 }, CommitTheMove(0), MoveToItsName { record: 0, hash: 0 }, Upload { record: 0, hash: 1, key: 1 }, CommitTheMove(0). The second upload stores bytes hashing to 1, and its move names hash 0, which stands under its name, so the store has what the commit names and only the ghost tells.
- **U-2**, `move-to-name-loses-the-copy-one-upload`: Upload { record: 0, hash: 1, key: 0 }, CommitTheMove(0), MoveToItsName { record: 0, hash: 1 }. The move deletes the unnamed copy and the named one is lost, and the step that lost it is the move, not a sweep.
- **U-2**, `a-move-to-its-name-is-never-run`: Upload { record: 0, hash: 1, key: 0 }, CommitTheMove(0), Tick. The move to the name is never offered; time stops at the window's end, since the actor owes the move, and nothing else is left to do.
- **U-3**, `key-scoped-to-the-app`: Upload { record: 0, hash: 0, key: 0 }, Upload { record: 1, hash: 0, key: 0 }, CommitTheMove(0), CommitTheMove(0). Record 1's write under key 0 is answered by record 0's commit, though a key is its actor's.

## Not run

The pause at two records or three uploads, a failure while a sweep runs (a sweep is one step here), the control actor's own failure, and anything against code. The built sweep is on `work/files-land`, not on `main`, and nothing walks this model against it.

## Plant round 3 (10 November): UR3-1 and UR3-2

An independent round's plants (`plants-round-3.py`, `RESULTS-round-3.md`) found two things this model doesn't read.

**UR3-1, a plant.** `a-sweep-records-its-cutoff-as-its-time` stores the cutoff a sweep listed to as the time it ran, so the sweep runs again a tick later, against S-READ-08's "at most once per window". It is not caught at any size: `at_most_one_sweep_a_window` reads `swept_early`, which the step sets from the same `last_sweep` its guard reads. Proposed: a ghost of when each sweep ran, set in `next_state` and read by `no_two_sweeps_in_one_window`. With it in, the control holds with its own state counts and the plant is caught in 7 steps at every size.

**UR3-2, a reading.** `unnamed_bytes_do_not_stay_for_good` is read at the size's last tick, where time can't go on, so a sweep that takes bytes a tick after their window fails it, though SPEC (removed once the window has passed, a sweep at most once a window) allows a lag up to a window. Proposed: excuse there an object whose window ends at the last tick. With that, the tick-late sweep holds at every built-sweep size and a sweep that keeps bytes for good is still caught (9 steps at `two-records`).

Not in the model yet: changing `src/` is C-11's new-beside-old question for the lead and Sesh.

## Plant round 3's misses, closed (models-round4, 10 November)

UR3-1's ghost and `no_two_sweeps_in_one_window` are in the model now (README, "From the third plant round"). Runs on workspace-temper-v2-10 through `run/ws-run` (a run slot), at the sources of `work/models-round4` da94b5b1e:

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 45,162 | 14 hold | none |
| `two-records` | 249,588 | 14 hold | none |
| `three-uploads` | 272,018 | 14 hold | none |
| `pause` | 50,462 | P-1's two fail, as pinned; 12 hold | `a_sweep_passes_a_committed_uploads_bytes_still_unmoved` |
| `pause-and-a-window` | 103,552 | 14 hold | the same |

The counts are those before: the ghost adds no state. `races`: 14 races, each as required.

Plant round 3's eight plants, rerun by its own harness: each caught where it was, and `a-sweep-records-its-cutoff-as-its-time` now caught by `no_two_sweeps_in_one_window` in 7 at all five sizes. `a-commit-goes-through-while-the-app-is-held` still holds, outside this model's promises (README). This model's own 28 plants (`plants.py`), rerun: each as the table above records, `an-empty-sweep-counts` still not caught, as explained; `an-empty-sweep-counts-larger` gave no result under this run's 8 GB address-space cap, and run again alone under 16 GB it holds over 48,383,716 states, as before.

Plant round 4 then added one more property, `a_sweep_takes_each_old_object_its_actor_lets_go` (`RESULTS-round-4.md`). With it in, at `work/models-round4` d4b16c9ef, 15 properties hold at the three built-sweep sizes and `pause-and-a-window` with the counts above, `pause` fails P-1's two as pinned, the same witnesses are unreached, and 14 races are as required. This model's own plants and plant round 3's, rerun there, come to the same results, `an-empty-sweep-counts-larger` holding over 48,383,716 states under 16 GB.
